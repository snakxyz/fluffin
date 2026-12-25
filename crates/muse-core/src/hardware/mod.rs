//! Read-only hardware detection. Nothing here needs administrator rights and nothing
//! reads user files. Values that cannot be determined are `None` and shown as "Unknown".
mod nvidia;
#[cfg(not(windows))]
mod other;
#[cfg(windows)]
pub(crate) mod windows;
#[cfg(not(windows))]
use other as platform;
#[cfg(windows)]
use self::windows as platform;

use crate::events::Events;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

pub use nvidia::Nvidia;
pub use platform::GpuCounters;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cpu {
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub arch: String,
    pub physical_cores: Option<u32>,
    pub logical_cores: Option<u32>,
    pub max_mhz: Option<u64>,
    pub current_mhz: Option<u64>,
    pub features: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Gpu {
    pub index: u32,
    pub vendor: String,
    pub name: String,
    /// "discrete", "integrated" or "unknown"
    pub kind: String,
    pub vram_total: Option<u64>,
    pub vram_used: Option<u64>,
    pub shared_total: Option<u64>,
    pub driver: Option<String>,
    pub utilization: Option<f32>,
    pub temperature: Option<u32>,
    /// Which local API supplied the data.
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Backend {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
    pub used: u64,
    pub percent: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Drive {
    pub mount: String,
    pub name: String,
    pub total: u64,
    pub free: u64,
    pub kind: Option<String>,
    pub file_system: String,
    pub removable: bool,
    pub recommended: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Dependency {
    pub name: String,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Os {
    pub name: Option<String>,
    pub version: Option<String>,
    pub build: Option<String>,
    pub arch: String,
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HardwareReport {
    pub scanned_at: String,
    pub duration_ms: u64,
    pub cpu: Cpu,
    pub gpus: Vec<Gpu>,
    pub backends: Vec<Backend>,
    pub cuda_version: Option<String>,
    pub memory: Memory,
    pub drives: Vec<Drive>,
    pub os: Os,
    pub notes: Vec<String>,
}

impl HardwareReport {
    /// GPUs worth offloading to: a discrete card with at least 2 GB of its own memory.
    pub fn accelerators(&self) -> Vec<&Gpu> {
        let usable: Vec<&Gpu> = self.gpus.iter().filter(|g| g.kind != "integrated" && g.vram_total.unwrap_or(0) >= 2 << 30).collect();
        // Different vendors need different backends and cannot share one model, so use the vendor with the most memory.
        let sum = |v: &str| usable.iter().filter(|g| g.vendor == v).filter_map(|g| g.vram_total).sum::<u64>();
        match usable.iter().max_by_key(|g| sum(&g.vendor)).map(|g| g.vendor.clone()) {
            Some(v) => usable.into_iter().filter(|g| g.vendor == v).collect(),
            None => vec![],
        }
    }
    pub fn vram_total(&self) -> u64 {
        self.accelerators().iter().filter_map(|g| g.vram_total).sum()
    }
    pub fn has_feature(&self, f: &str) -> bool {
        self.cpu.features.iter().any(|x| x == f)
    }
}

pub fn vendor_name(id: u32) -> &'static str {
    match id {
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x5143 => "Qualcomm",
        0x1414 => "Microsoft",
        _ => "Unknown",
    }
}

/// Integrated GPUs borrow system RAM and report only a small dedicated carve-out.
pub fn classify_gpu(vendor: &str, name: &str, dedicated: Option<u64>) -> String {
    let n = name.to_lowercase();
    let has = |xs: &[&str]| xs.iter().any(|x| n.contains(x));
    match vendor {
        "NVIDIA" => "discrete",
        "Intel" if has(&["arc(tm) a", "arc a", "arc(tm) b", "arc b", "arc(tm) pro", "arc pro"]) => "discrete",
        "Intel" | "Qualcomm" => "integrated",
        "AMD" if has(&["radeon rx", "radeon pro w", "instinct", "radeon vii"]) => "discrete",
        "AMD" if n.contains("radeon(tm) graphics") || n.contains("radeon graphics") || has(&["780m", "760m", "680m", "660m", "890m", "880m", "8060s", "8050s"]) => "integrated",
        _ => match dedicated {
            Some(d) if d < 1 << 30 => "integrated",
            _ => "unknown",
        },
    }
    .into()
}

pub fn cpu_features() -> Vec<String> {
    #[allow(unused_mut)]
    let mut f: Vec<String> = vec![];
    #[cfg(target_arch = "x86_64")]
    {
        macro_rules! probe { ($($n:tt => $l:expr),*) => { $(if std::is_x86_feature_detected!($n) { f.push($l.into()); })* } }
        probe!("sse4.2" => "SSE4.2", "avx" => "AVX", "avx2" => "AVX2", "fma" => "FMA", "f16c" => "F16C",
               "avx512f" => "AVX-512", "avx512vnni" => "AVX-512 VNNI", "avxvnni" => "AVX-VNNI");
    }
    #[cfg(target_arch = "aarch64")]
    f.push("NEON".into());
    f
}

fn detect_cpu() -> Cpu {
    use sysinfo::{CpuRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing().with_frequency()))
        .map_err(|e| tracing::warn!("processor details unavailable: {e}"))
        .ok();
    let cpus = sys.as_ref().map(|s| s.cpus()).unwrap_or(&[]);
    let c0 = cpus.first();
    let text = |v: &str| Some(v.trim().to_string()).filter(|v| !v.is_empty());
    let vendor = c0.and_then(|c| text(c.vendor_id())).map(|v| match v.as_str() {
        "GenuineIntel" => "Intel".into(),
        "AuthenticAMD" => "AMD".into(),
        _ => v,
    });
    let (max, cur) = platform::cpu_clock();
    let sys_max = cpus.iter().map(|c| c.frequency()).max().filter(|f| *f > 0);
    Cpu {
        vendor,
        model: c0.and_then(|c| text(c.brand())),
        arch: std::env::consts::ARCH.into(),
        physical_cores: System::physical_core_count().ok().map(|n| n as u32),
        logical_cores: Some(cpus.len() as u32).filter(|n| *n > 0),
        max_mhz: max,
        current_mhz: cur.or(sys_max),
        features: cpu_features(),
    }
}

/// All zeros when the operating system refuses to answer; the interface shows that as "Unknown".
pub fn memory_now() -> Memory {
    match sysinfo::System::new() {
        Ok(mut s) => read_memory(&mut s),
        Err(e) => {
            tracing::warn!("memory details unavailable: {e}");
            Memory::default()
        }
    }
}

fn disks() -> Option<sysinfo::Disks> {
    sysinfo::Disks::new_with_refreshed_list().map_err(|e| tracing::warn!("drive details unavailable: {e}")).ok()
}

pub fn read_memory(s: &mut sysinfo::System) -> Memory {
    s.refresh_memory();
    let (total, available) = (s.total_memory(), s.available_memory());
    let used = total.saturating_sub(available);
    Memory { total, available, used, percent: if total > 0 { used as f32 / total as f32 * 100.0 } else { 0.0 } }
}

pub fn detect_drives() -> Vec<Drive> {
    let Some(disks) = disks() else { return vec![] };
    let mut out: Vec<Drive> = vec![];
    for d in disks.iter() {
        let mount = d.mount_point().to_string_lossy().to_string();
        let fs = d.file_system().to_string_lossy().to_string();
        if d.total_space() < 1 << 30 || d.is_read_only() || matches!(fs.as_str(), "overlay" | "tmpfs" | "squashfs") && mount != "/" {
            continue;
        }
        // The same volume can be mounted more than once; list it once.
        if !cfg!(windows) && out.iter().any(|o| o.name == d.name().to_string_lossy() && o.total == d.total_space()) {
            continue;
        }
        out.push(Drive {
            name: d.name().to_string_lossy().trim().to_string(),
            total: d.total_space(),
            free: d.available_space(),
            kind: match d.kind() {
                sysinfo::DiskKind::SSD => Some("SSD".into()),
                sysinfo::DiskKind::HDD => Some("HDD".into()),
                _ => None,
            },
            file_system: fs,
            removable: d.is_removable(),
            recommended: false,
            mount,
        });
    }
    if let Some(i) = recommend_drive(&out) {
        out[i].recommended = true;
    }
    out
}

/// Prefer fixed SSDs (models load faster), then the most free space. FAT32 cannot hold files over 4 GB.
pub fn recommend_drive(d: &[Drive]) -> Option<usize> {
    let score = |x: &Drive| {
        let speed = match x.kind.as_deref() { Some("SSD") => 2.0, Some("HDD") => 1.0, _ => 1.4 };
        speed * (x.free as f64 / (1u64 << 30) as f64).min(500.0)
    };
    d.iter()
        .enumerate()
        .filter(|(_, x)| !x.removable && x.free > 5 << 30 && !x.file_system.eq_ignore_ascii_case("fat32"))
        .max_by(|a, b| score(a.1).total_cmp(&score(b.1)))
        .map(|(i, _)| i)
}

pub fn free_space(path: &Path) -> Option<u64> {
    // The folder may not exist yet: ask about its closest existing ancestor.
    let p = path.ancestors().find(|p| p.exists())?.canonicalize().ok()?;
    let clean = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    disks()?
        .iter()
        .filter(|d| {
            let m = d.mount_point().to_string_lossy();
            if cfg!(windows) { clean.to_lowercase().starts_with(&m.to_lowercase()) } else { Path::new(&clean).starts_with(&*m) }
        })
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

fn merge_nvidia(gpus: &mut Vec<Gpu>, nv: Vec<Gpu>) {
    let mut pool: Vec<usize> = gpus.iter().enumerate().filter(|(_, g)| g.vendor == "NVIDIA").map(|(i, _)| i).collect();
    for n in nv {
        let same = |a: &str, b: &str| a.to_lowercase().replace("nvidia ", "") == b.to_lowercase().replace("nvidia ", "");
        match pool.iter().position(|&i| same(&gpus[i].name, &n.name)).map(|p| pool.remove(p)) {
            Some(i) => {
                let g = &mut gpus[i];
                g.vram_total = n.vram_total.or(g.vram_total);
                g.vram_used = n.vram_used;
                g.driver = n.driver.or(g.driver.take());
                g.utilization = n.utilization;
                g.temperature = n.temperature;
                g.source = format!("{} + {}", g.source, n.source);
            }
            None => gpus.push(n),
        }
    }
    for (i, g) in gpus.iter_mut().enumerate() {
        g.index = i as u32;
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Stage<'a, T: Serialize> {
    index: usize,
    id: &'a str,
    state: &'a str,
    data: Option<T>,
}

/// Full scan. Runs on a blocking thread and reports each stage as it finishes.
/// `pace` keeps very fast stages on screen long enough to read; pass zero to disable.
pub fn scan(events: &Events, pace: Duration) -> HardwareReport {
    let t0 = Instant::now();
    let mut r = HardwareReport { scanned_at: crate::util::now_iso(), ..Default::default() };
    fn stage<T: Serialize + Clone>(ev: &Events, pace: Duration, index: usize, id: &str, f: impl FnOnce() -> T) -> T {
        ev.emit("hardware:stage", &Stage::<T> { index, id, state: "running", data: None });
        let t = Instant::now();
        let out = f();
        std::thread::sleep(pace.saturating_sub(t.elapsed()));
        ev.emit("hardware:stage", &Stage { index, id, state: "done", data: Some(out.clone()) });
        out
    }
    r.cpu = stage(events, pace, 0, "cpu", detect_cpu);
    let nv = Nvidia::open();
    r.gpus = stage(events, pace, 1, "gpu", || {
        let mut g = platform::gpus();
        let from_nv = match &nv {
            Some(n) => n.gpus(),
            None => nvidia::from_smi(),
        };
        merge_nvidia(&mut g, from_nv);
        g
    });
    // Second pass for cards whose memory the first method could not read.
    r.gpus = stage(events, pace, 2, "vram", || {
        let mut g = r.gpus.clone();
        for x in &mut g {
            if x.vram_total.is_none() {
                x.vram_total = platform::vram_fallback(&x.name);
            }
            x.kind = classify_gpu(&x.vendor, &x.name, x.vram_total);
        }
        g
    });
    r.memory = stage(events, pace, 3, "memory", memory_now);
    r.drives = stage(events, pace, 4, "storage", detect_drives);
    r.cuda_version = nv.as_ref().and_then(|n| n.cuda_version());
    r.backends = stage(events, pace, 5, "acceleration", || backends(&r));
    r.os = platform::os();
    if r.gpus.iter().any(|g| g.vram_total.is_none()) {
        r.notes.push("The memory size of at least one GPU could not be read, so it is not counted in recommendations.".into());
    }
    if r.gpus.is_empty() {
        r.notes.push("No physical graphics card was found. Models will run on the processor.".into());
    }
    r.duration_ms = t0.elapsed().as_millis() as u64;
    r
}

fn backends(r: &HardwareReport) -> Vec<Backend> {
    let vulkan = platform::has_library("vulkan");
    let nv = r.gpus.iter().any(|g| g.vendor == "NVIDIA");
    let mut out = vec![Backend {
        id: "cuda".into(),
        name: "CUDA".into(),
        available: nv && r.cuda_version.is_some(),
        detail: match (&r.cuda_version, nv) {
            (Some(v), true) => format!("Driver supports CUDA {v}"),
            (None, true) => "NVIDIA card found, but the driver did not report CUDA support. Updating the driver may help.".into(),
            _ => "Needs an NVIDIA graphics card".into(),
        },
    }];
    let hip = platform::has_library("rocm");
    if r.gpus.iter().any(|g| g.vendor == "AMD") {
        out.push(Backend { id: "rocm".into(), name: "ROCm / HIP".into(), available: hip, detail: if hip { "AMD HIP runtime found" } else { "AMD HIP runtime not found" }.into() });
    }
    let real_gpu = !r.gpus.is_empty();
    out.push(Backend {
        id: "vulkan".into(),
        name: "Vulkan".into(),
        available: vulkan && real_gpu,
        detail: match (vulkan, real_gpu) {
            (true, true) => "Vulkan loader installed; works with NVIDIA, AMD and Intel".into(),
            (true, false) => "Vulkan loader installed, but no physical GPU was found".into(),
            _ => "Vulkan loader not found. Graphics drivers normally install it.".into(),
        },
    });
    let avx2 = r.has_feature("AVX2");
    out.push(Backend {
        id: "cpu".into(),
        name: "Processor".into(),
        available: true,
        detail: if avx2 { "AVX2 available for faster processor inference" } else { "No AVX2: processor inference will be slow" }.into(),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::*;
    use std::sync::Arc;

    #[test]
    fn scan_reports_real_values_and_all_stages() {
        #[derive(Default)]
        struct Rec(parking_lot::Mutex<Vec<String>>);
        impl EventSink for Rec {
            fn emit(&self, _: &str, v: serde_json::Value) {
                self.0.lock().push(format!("{}:{}", v["id"].as_str().unwrap(), v["state"].as_str().unwrap()));
            }
        }
        let rec = Arc::new(Rec::default());
        let r = scan(&Events(rec.clone()), Duration::ZERO);
        println!("{}", serde_json::to_string_pretty(&r).unwrap());
        assert_eq!(rec.0.lock().len(), 12);
        assert!(r.memory.total > 1 << 28 && r.memory.used <= r.memory.total);
        assert_eq!(r.cpu.logical_cores.unwrap() as usize, std::thread::available_parallelism().unwrap().get());
        assert!(r.gpus.iter().all(|g| !g.name.is_empty()));
        assert!(r.drives.iter().all(|d| d.free <= d.total));
        assert!(r.backends.iter().any(|b| b.id == "cpu" && b.available));
    }

    #[test]
    fn gpu_kinds() {
        assert_eq!(classify_gpu("NVIDIA", "NVIDIA GeForce RTX 4070", None), "discrete");
        assert_eq!(classify_gpu("Intel", "Intel(R) UHD Graphics 770", Some(128 << 20)), "integrated");
        assert_eq!(classify_gpu("Intel", "Intel(R) Arc(TM) A770 Graphics", None), "discrete");
        assert_eq!(classify_gpu("Intel", "Intel(R) Arc(TM) Graphics", None), "integrated");
        assert_eq!(classify_gpu("AMD", "AMD Radeon RX 7800 XT", None), "discrete");
        assert_eq!(classify_gpu("AMD", "AMD Radeon(TM) Graphics", Some(512 << 20)), "integrated");
    }

    #[test]
    fn accelerators_do_not_mix_vendors() {
        let g = |v: &str, gb: u64| Gpu { vendor: v.into(), kind: "discrete".into(), vram_total: Some(gb << 30), ..Default::default() };
        let r = HardwareReport { gpus: vec![g("NVIDIA", 8), g("NVIDIA", 8), g("AMD", 12), g("NVIDIA", 1)], ..Default::default() };
        assert_eq!(r.vram_total(), 16 << 30);
    }

    #[test]
    fn nvidia_merge_keeps_two_identical_cards() {
        let g = |s: &str| Gpu { vendor: "NVIDIA".into(), name: "NVIDIA GeForce RTX 3090".into(), source: s.into(), ..Default::default() };
        let mut a = vec![g("DXGI"), g("DXGI")];
        merge_nvidia(&mut a, vec![Gpu { vram_total: Some(24 << 30), ..g("NVML") }, Gpu { vram_total: Some(24 << 30), ..g("NVML") }]);
        assert_eq!(a.len(), 2);
        assert!(a.iter().all(|x| x.vram_total == Some(24 << 30)));
    }

    #[test]
    fn drive_choice() {
        let d = |k: &str, free: u64, fs: &str, rm| Drive { kind: Some(k.into()), free: free << 30, file_system: fs.into(), removable: rm, ..Default::default() };
        assert_eq!(recommend_drive(&[d("HDD", 300, "NTFS", false), d("SSD", 200, "NTFS", false), d("SSD", 900, "exFAT", true)]), Some(1));
        assert_eq!(recommend_drive(&[d("SSD", 2, "NTFS", false), d("SSD", 100, "FAT32", false)]), None);
    }
}
