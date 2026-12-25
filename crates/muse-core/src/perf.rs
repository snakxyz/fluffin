//! Live telemetry. Samples only while something is watching (the Performance page or a
//! benchmark), so an idle app does no work. Missing sensors stay `None`.
use crate::{events::Events, hardware::*, util::now_iso};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{atomic::*, Arc};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GpuSample {
    pub name: String,
    pub utilization: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub temperature: Option<u32>,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sample {
    pub at: String,
    pub cpu: Option<f32>,
    pub ram_used: Option<u64>,
    pub ram_total: Option<u64>,
    pub gpus: Vec<GpuSample>,
    /// Pieces of text received per second from the engine during the last second.
    pub speed: Option<f64>,
}

/// Counts streamed pieces so the monitor can show speed while a reply is written.
#[derive(Default)]
pub struct Live {
    marks: Mutex<VecDeque<Instant>>,
    active: AtomicUsize,
}
impl Live {
    pub fn begin(&self) {
        self.active.fetch_add(1, Ordering::Relaxed);
    }
    pub fn end(&self) {
        self.active.fetch_sub(1, Ordering::Relaxed);
    }
    pub fn token(&self) {
        let mut m = self.marks.lock();
        m.push_back(Instant::now());
        while m.len() > 4000 {
            m.pop_front();
        }
    }
    pub fn rate(&self) -> Option<f64> {
        if self.active.load(Ordering::Relaxed) == 0 {
            return None;
        }
        let mut m = self.marks.lock();
        while m.front().is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            m.pop_front();
        }
        let first = m.front()?.elapsed().as_secs_f64();
        (m.len() > 2 && first > 0.1).then(|| (m.len() - 1) as f64 / first)
    }
}

pub struct Monitor {
    events: Events,
    pub live: Arc<Live>,
    watchers: AtomicUsize,
    running: AtomicBool,
    history: Mutex<VecDeque<Sample>>,
    gpus: Mutex<Vec<Gpu>>,
}

pub struct Watch(Arc<Monitor>);
impl Drop for Watch {
    fn drop(&mut self) {
        self.0.watchers.fetch_sub(1, Ordering::SeqCst);
    }
}

struct Sources {
    sys: Option<sysinfo::System>,
    nv: Option<Nvidia>,
    pdh: Option<GpuCounters>,
}

impl Sources {
    fn open() -> Self {
        let mut sys = sysinfo::System::new().ok();
        if let Some(s) = &mut sys {
            s.refresh_cpu_usage(); // the first reading is only a baseline
        }
        Self { sys, nv: Nvidia::open(), pdh: GpuCounters::open() }
    }
    fn sample(&mut self, known: &[Gpu], live: &Live) -> Sample {
        let (mut cpu, mut mem) = (None, Memory::default());
        if let Some(s) = &mut self.sys {
            s.refresh_cpu_usage();
            cpu = Some(s.global_cpu_usage()).filter(|v| v.is_finite());
            mem = read_memory(s);
        }
        let mut gpus: Vec<GpuSample> = self
            .nv
            .iter()
            .flat_map(|n| n.gpus())
            .map(|g| GpuSample { name: g.name, utilization: g.utilization, vram_used: g.vram_used, vram_total: g.vram_total, temperature: g.temperature, source: g.source })
            .collect();
        if gpus.is_empty() {
            // Windows counters are totals per machine, so they are shown for the main GPU only.
            if let Some(g) = known.iter().max_by_key(|g| g.vram_total) {
                let (u, m) = self.pdh.as_mut().map(|p| p.sample()).unwrap_or_default();
                gpus.push(GpuSample { name: g.name.clone(), utilization: u, vram_used: m, vram_total: g.vram_total, temperature: None, source: if u.is_some() { "Windows counters".into() } else { String::new() } });
            }
        }
        let some = |v: u64| Some(v).filter(|v| *v > 0);
        Sample { at: now_iso(), cpu, ram_used: some(mem.used), ram_total: some(mem.total), gpus, speed: live.rate() }
    }
}

impl Monitor {
    pub fn new(events: Events) -> Arc<Self> {
        Arc::new(Self { events, live: Default::default(), watchers: AtomicUsize::new(0), running: AtomicBool::new(false), history: Default::default(), gpus: Default::default() })
    }
    pub fn set_gpus(&self, g: Vec<Gpu>) {
        *self.gpus.lock() = g;
    }
    pub fn history(&self) -> Vec<Sample> {
        self.history.lock().iter().cloned().collect()
    }
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Keep sampling while the returned guard lives.
    pub fn watch(self: &Arc<Self>) -> Watch {
        self.watchers.fetch_add(1, Ordering::SeqCst);
        if !self.running.swap(true, Ordering::SeqCst) {
            let me = self.clone();
            std::thread::Builder::new().name("muse-monitor".into()).spawn(move || me.work()).map_err(|e| tracing::error!("monitor: {e}")).ok();
        }
        Watch(self.clone())
    }

    fn work(&self) {
        let mut src = Sources::open();
        let mut idle = 0;
        // A gap in time would draw a misleading line, so every session starts empty.
        self.history.lock().clear();
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            idle = if self.watchers.load(Ordering::SeqCst) == 0 { idle + 1 } else { 0 };
            if idle >= 3 {
                self.running.store(false, Ordering::SeqCst);
                // Someone may have started watching between the check and the store.
                if self.watchers.load(Ordering::SeqCst) == 0 || self.running.swap(true, Ordering::SeqCst) {
                    return;
                }
                idle = 0;
            }
            let known = self.gpus.lock().clone();
            let s = src.sample(&known, &self.live);
            {
                let mut h = self.history.lock();
                h.push_back(s.clone());
                if h.len() > 300 {
                    h.pop_front();
                }
            }
            self.events.emit("perf:sample", &s);
        }
    }
}

/// Resident memory of one process.
pub fn process_memory(pid: u32) -> Option<u64> {
    let mut s = sysinfo::System::new().ok()?;
    let p = sysinfo::Pid::from_u32(pid);
    s.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[p]), true);
    s.process(p).map(|p| p.memory()).filter(|m| *m > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NullSink;
    #[test]
    fn samples_only_while_watched() {
        let m = Monitor::new(Events(Arc::new(NullSink)));
        assert!(!m.is_running());
        let w = m.watch();
        std::thread::sleep(Duration::from_millis(2300));
        let h = m.history();
        assert!(!h.is_empty());
        let s = h.last().unwrap();
        assert!((0.0..=100.0).contains(&s.cpu.unwrap()) && s.ram_used.unwrap() < s.ram_total.unwrap());
        assert!(s.speed.is_none() && s.gpus.iter().all(|g| g.temperature.is_none_or(|t| t > 0)));
        drop(w);
        std::thread::sleep(Duration::from_millis(4300));
        assert!(!m.is_running(), "stops when nobody watches");
        assert!(process_memory(std::process::id()).unwrap() > 1 << 20);
    }
    #[test]
    fn live_rate_needs_an_active_reply() {
        let l = Live::default();
        l.token();
        assert!(l.rate().is_none());
        l.begin();
        let t = Instant::now();
        for _ in 0..10 {
            l.token();
            std::thread::sleep(Duration::from_millis(20));
        }
        let r = l.rate().unwrap();
        // Sleeps last longer on a busy machine, so compare with the time that really passed.
        // The token before the reply counts as the start: 10 more followed it.
        let real = 10.0 / t.elapsed().as_secs_f64();
        assert!((r / real - 1.0).abs() < 0.2, "{r}, expected about {real}");
        l.end();
        assert!(l.rate().is_none());
    }
}
