//! Benchmarks: the same prompts, sampling and limits for every model, measured on this
//! computer. Results are stored locally together with the settings that produced them.
use crate::{db::Db, error::*, events::Events, perf::*, runtime::*, util::*};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const PROMPTS: &[&str] = &[
    "Write a detailed explanation of how a bicycle stays upright while moving. Use several paragraphs.",
    "Describe, step by step, how rain forms, starting from water in the ocean. Use several paragraphs.",
    "Explain the differences between a list, a set and a dictionary in programming, with an example of each.",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Protocol {
    pub id: String,
    pub runs: u32,
    pub max_tokens: u32,
    pub context: u32,
    pub offload: String,
    pub layers: u32,
    pub threads: u32,
}

impl Protocol {
    pub fn new(id: &str, o: &LoadOptions) -> Result<Self> {
        let (runs, max_tokens) = match id {
            "quick" => (1, 128),
            "standard" => (3, 256),
            _ => return Err(Error::Invalid("Unknown test type.".into())),
        };
        Ok(Self { id: id.into(), runs, max_tokens, context: 4096, offload: o.offload.clone(), layers: if o.offload == "custom" { o.layers } else { 0 }, threads: o.threads })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Run {
    pub ttft_ms: Option<f64>,
    pub tokens_per_second: Option<f64>,
    pub prompt_tokens_per_second: Option<f64>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchResult {
    pub id: String,
    pub created_at: String,
    pub model: String,
    pub name: String,
    pub quant: Option<String>,
    pub runtime: String,
    pub runtime_version: Option<String>,
    pub protocol: Protocol,
    pub load_ms: Option<f64>,
    pub ttft_ms: Option<f64>,
    pub tokens_per_second: Option<f64>,
    pub prompt_tokens_per_second: Option<f64>,
    pub runs: Vec<Run>,
    /// Memory reported by the engine for this model.
    pub memory: Option<u64>,
    pub vram: Option<u64>,
    pub cpu_average: Option<f32>,
    pub gpu_average: Option<f32>,
    pub engine_timed: bool,
    pub placement: Option<String>,
    pub cpu_name: Option<String>,
    pub gpu_name: Option<String>,
    pub error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress<'a> {
    model: &'a str,
    name: &'a str,
    step: &'a str,
    done: u32,
    total: u32,
}

fn mean(v: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let x: Vec<f64> = v.flatten().collect();
    (!x.is_empty()).then(|| x.iter().sum::<f64>() / x.len() as f64)
}

pub struct Bench {
    pub db: Arc<Db>,
    pub events: Events,
    pub monitor: Arc<Monitor>,
}

impl Bench {
    pub fn list(&self) -> Result<Vec<BenchResult>> {
        self.db.json_rows("SELECT json FROM benchmarks ORDER BY created_at DESC LIMIT 500", [])
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        self.db.lock().execute("DELETE FROM benchmarks WHERE id=?1", [id])?;
        Ok(())
    }
    pub fn clear(&self) -> Result<()> {
        self.db.lock().execute("DELETE FROM benchmarks", [])?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn run(&self, rt: Arc<dyn Runtime>, m: &LocalModel, p: &Protocol, cpu: Option<String>, gpu: Option<String>, step0: u32, steps: u32, cancel: &CancellationToken) -> Result<BenchResult> {
        let say = |step: &str, i: u32| self.events.emit("bench:progress", &Progress { model: &m.reference, name: &m.name, step, done: step0 + i, total: steps });
        let load = LoadOptions { context: p.context, offload: p.offload.clone(), layers: p.layers, threads: p.threads, keep_minutes: 5 };
        let mut r = BenchResult {
            id: new_id(), created_at: now_iso(), model: m.reference.clone(), name: m.name.clone(), quant: m.quant.clone(), runtime: m.runtime.clone(), runtime_version: rt.status().await.version,
            protocol: p.clone(), load_ms: None, ttft_ms: None, tokens_per_second: None, prompt_tokens_per_second: None, runs: vec![], memory: None, vram: None, cpu_average: None, gpu_average: None,
            engine_timed: true, placement: None, cpu_name: cpu, gpu_name: gpu, error: None,
        };
        say("load", 0);
        // Start from a cold model so load times are comparable. Some servers manage this themselves.
        let _ = rt.unload(&m.id).await;
        r.load_ms = rt.load(&m.id, &load, cancel).await?;
        let _w = self.monitor.watch();
        let started = now_iso();
        for i in 0..p.runs {
            say("generate", i + 1);
            let req = ChatRequest {
                model: m.id.clone(),
                messages: vec![Msg { role: "user".into(), content: PROMPTS[i as usize % PROMPTS.len()].into(), ..Default::default() }],
                temperature: Some(0.0), top_p: Some(1.0), max_tokens: Some(p.max_tokens), seed: Some(42), load: load.clone(), ..Default::default()
            };
            self.monitor.live.begin();
            let res = rt.chat(&req, &mut |c| if !matches!(c, Chunk::Reading(_)) { self.monitor.live.token() }, cancel).await;
            self.monitor.live.end();
            let s = res?;
            r.engine_timed &= s.engine_timed;
            r.runs.push(Run {
                ttft_ms: s.ttft_ms,
                tokens_per_second: s.tokens_per_second,
                output_tokens: s.output_tokens,
                prompt_tokens_per_second: match (s.prompt_tokens, s.prompt_ms) { (Some(n), Some(d)) if d > 0.0 && n > 0 => Some(n as f64 / d * 1000.0), _ => None },
            });
        }
        r.ttft_ms = mean(r.runs.iter().map(|x| x.ttft_ms));
        r.tokens_per_second = mean(r.runs.iter().map(|x| x.tokens_per_second));
        r.prompt_tokens_per_second = mean(r.runs.iter().map(|x| x.prompt_tokens_per_second));
        if let Some(l) = rt.loaded().await.ok().and_then(|l| l.into_iter().find(|l| l.reference == m.reference)) {
            (r.memory, r.vram, r.placement) = (l.memory, l.vram, l.detail);
        }
        let h: Vec<Sample> = self.monitor.history().into_iter().filter(|s| s.at >= started).collect();
        r.cpu_average = mean(h.iter().map(|s| s.cpu.map(f64::from))).map(|v| v as f32);
        r.gpu_average = mean(h.iter().map(|s| s.gpus.first().and_then(|g| g.utilization).map(f64::from))).map(|v| v as f32);
        self.db.lock().execute("INSERT INTO benchmarks VALUES(?1,?2,?3)", params![r.id, serde_json::to_string(&r)?, r.created_at])?;
        Ok(r)
    }
}
