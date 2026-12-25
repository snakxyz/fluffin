//! Compatibility engine. Turns a hardware report and a model's memory needs into one of
//! four levels plus the reasons for it. Everything here is an estimate made before
//! loading; the interface says so.
use crate::{gguf::GgufMeta, hardware::HardwareReport, settings::Settings, util::human_bytes};
use serde::{Deserialize, Serialize};

const GB: f64 = 1073741824.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Not enough published data to judge.
    Unknown,
    NotRecommended,
    Limited,
    Good,
    Excellent,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reason {
    /// "good", "warn", "bad" or "info"
    pub tone: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct ModelNeeds {
    /// Size of all weight files, including a vision projector.
    pub file_size: Option<u64>,
    /// True when file_size came from the registry rather than from parameters x bits.
    pub size_exact: bool,
    pub params: Option<u64>,
    pub active_params: Option<u64>,
    pub context: u32,
    pub max_context: Option<u64>,
    /// Exact cache size per token when the file header was read.
    pub kv_per_token: Option<f64>,
    pub needs_download: bool,
}

impl ModelNeeds {
    pub fn from_header(m: &GgufMeta, file_size: u64, context: u32) -> Self {
        Self {
            file_size: Some(file_size),
            size_exact: true,
            params: m.params,
            active_params: match (m.params, m.expert_used, m.expert_count) {
                (Some(p), Some(u), Some(c)) if c > u && u > 0 => Some(p / c * u),
                _ => None,
            },
            context,
            max_context: m.context_length,
            kv_per_token: m.kv_bytes_per_token(),
            needs_download: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compat {
    pub level: Level,
    pub headline: String,
    pub reasons: Vec<Reason>,
    /// "gpu", "hybrid", "cpu" or "none"
    pub mode: &'static str,
    pub weights: u64,
    pub kv_cache: u64,
    pub overhead: u64,
    pub total: u64,
    pub on_gpu: u64,
    pub on_ram: u64,
    pub vram_usable: u64,
    pub ram_usable: u64,
    pub ram_available_now: u64,
    pub disk_needed: u64,
    pub disk_free: Option<u64>,
    pub disk_ok: bool,
    pub context: u32,
    pub size_exact: bool,
    pub kv_exact: bool,
}

/// The parts of the machine that matter, separated so tests can describe any PC.
#[derive(Debug, Clone, Default)]
pub struct Machine {
    pub vram_total: u64,
    pub vram_usable: u64,
    pub gpu_name: Option<String>,
    pub gpu_count: usize,
    pub ram_total: u64,
    pub ram_usable: u64,
    pub ram_available: u64,
    pub avx2: bool,
    pub disk_free: Option<u64>,
}

impl Machine {
    pub fn new(h: &HardwareReport, s: &Settings, disk_free: Option<u64>) -> Self {
        let acc = h.accelerators();
        let backend = h.backends.iter().any(|b| b.id != "cpu" && b.available);
        let on = backend && s.gpu_offload != "off" && !acc.is_empty();
        let vram = if on { h.vram_total() } else { 0 };
        Self {
            vram_total: vram,
            vram_usable: vram.saturating_sub((s.vram_reserve_gb * GB) as u64),
            gpu_name: on.then(|| acc[0].name.clone()),
            gpu_count: if on { acc.len() } else { 0 },
            ram_total: h.memory.total,
            ram_usable: h.memory.total.saturating_sub((s.ram_reserve_gb * GB) as u64),
            ram_available: h.memory.available,
            avx2: h.has_feature("AVX2") || h.has_feature("NEON"),
            disk_free,
        }
    }
}

/// Typical f16 cache per token by model size, fitted to published Llama and Qwen
/// configurations (1B: 32-50 KB, 8B: 128 KB, 70B: 320 KB). Replaced by the exact value
/// once a file header has been read.
fn typical_kv_per_token(params: u64) -> f64 {
    131072.0 * (params as f64 / 8e9).powf(0.45)
}

pub fn evaluate(n: &ModelNeeds, m: &Machine) -> Compat {
    let mut c = Compat {
        level: Level::Unknown, headline: String::new(), reasons: vec![], mode: "none", weights: 0, kv_cache: 0, overhead: 0, total: 0,
        on_gpu: 0, on_ram: 0, vram_usable: m.vram_usable, ram_usable: m.ram_usable, ram_available_now: m.ram_available,
        disk_needed: 0, disk_free: m.disk_free, disk_ok: true, context: n.context, size_exact: n.size_exact, kv_exact: n.kv_per_token.is_some(),
    };
    let mut why = |tone, text: String| c.reasons.push(Reason { tone, text });
    let Some(weights) = n.file_size.filter(|s| *s > 0) else {
        c.headline = "Not enough information: the registry does not publish this model's size.".into();
        why("info", "Open the model to load its file list.".into());
        return c;
    };
    if m.ram_total == 0 {
        c.headline = "Scan your hardware to see how this model fits.".into();
        return c;
    }
    let params = n.params.unwrap_or((weights as f64 * 8.0 / 4.9) as u64);
    let kv = (n.kv_per_token.unwrap_or_else(|| typical_kv_per_token(params)) * n.context as f64) as u64;
    // Compute buffers grow with model size: about 0.3 GB for small models, 1-2 GB for very large ones.
    let overhead = (0.3 * GB + weights as f64 * 0.03).min(2.0 * GB) as u64;
    let total = weights + kv + overhead;
    (c.weights, c.kv_cache, c.overhead, c.total) = (weights, kv, overhead, total);

    // Work done per token follows the active experts, which decides how slow CPU parts feel.
    let active = n.active_params.map(|a| a as f64 / params as f64).unwrap_or(1.0).clamp(0.05, 1.0);
    let touched_gb = weights as f64 * active / GB;

    let on_gpu = total.min(m.vram_usable);
    let on_ram = total - on_gpu;
    let gpu = m.gpu_name.as_deref().unwrap_or("GPU");
    let several = if m.gpu_count > 1 { format!(" across {} GPUs", m.gpu_count) } else { String::new() };

    if m.vram_usable > 0 && on_ram == 0 {
        (c.mode, c.on_gpu) = ("gpu", total);
        let used = total as f64 / m.vram_usable as f64;
        if used <= 0.92 {
            c.level = Level::Excellent;
            c.headline = "Your GPU has sufficient dedicated memory for this version.".into();
        } else {
            c.level = Level::Good;
            c.headline = "Fits in GPU memory, with little room to spare.".into();
        }
        why("good", format!("Needs about {} of the {} usable on {gpu}{several}.", human_bytes(total), human_bytes(m.vram_usable)));
    } else if total > m.vram_usable + m.ram_usable {
        c.level = Level::NotRecommended;
        c.on_gpu = on_gpu;
        c.on_ram = on_ram;
        c.headline = "Needs more memory than this computer has.".into();
        why("bad", format!("Needs about {}, and {} is usable (GPU and system memory together).", human_bytes(total), human_bytes(m.vram_usable + m.ram_usable)));
    } else {
        let share = on_gpu as f64 / total as f64;
        // Offloading a sliver is not worth the transfer overhead.
        let hybrid = share >= 0.15;
        let ram_need = if hybrid { on_ram } else { total };
        if !hybrid && total > m.ram_usable {
            c.level = Level::NotRecommended;
            c.on_ram = total;
            c.headline = "Needs more system memory than this computer has.".into();
            why("bad", format!("Needs about {}, and {} of system memory is usable.", human_bytes(total), human_bytes(m.ram_usable)));
        } else {
            (c.mode, c.on_gpu, c.on_ram) = if hybrid { ("hybrid", on_gpu, on_ram) } else { ("cpu", 0, total) };
            let ram_share = ram_need as f64 / m.ram_usable.max(1) as f64;
            let slow_gb = if hybrid { touched_gb * (1.0 - share) } else { touched_gb };
            c.level = if !m.avx2 {
                Level::Limited
            } else if !hybrid && slow_gb <= 1.6 && ram_share <= 0.6 {
                Level::Excellent
            } else if (hybrid && slow_gb <= 5.0 || slow_gb <= 5.5) && ram_share <= 0.8 {
                Level::Good
            } else if hybrid && share >= 0.6 && ram_share <= 0.8 {
                Level::Good
            } else {
                Level::Limited
            };
            if hybrid {
                c.headline = if c.level == Level::Good { "Runs with part of the model in system memory." } else { "Most of the model runs from system memory, so expect slow replies." }.into();
                why(if c.level == Level::Good { "info" } else { "warn" }, format!("About {:.0}% fits on {gpu}{several}; the remaining {} uses system memory.", share * 100.0, human_bytes(on_ram)));
            } else {
                c.headline = match c.level {
                    Level::Excellent => "Small enough to run comfortably on your processor.",
                    Level::Good => "Runs on your processor at a moderate speed.",
                    _ => "Runs on your processor only, so expect slow replies.",
                }
                .into();
                why(
                    if c.level >= Level::Good { "info" } else { "warn" },
                    if m.vram_usable == 0 { "No graphics memory is available for models, so the processor does all the work.".into() } else { format!("Too little of it fits on {gpu} to help.") },
                );
                why("info", format!("Needs about {} of {} usable system memory.", human_bytes(total), human_bytes(m.ram_usable)));
            }
            if ram_share > 0.8 {
                why("warn", "It would take most of your system memory, so other programs may slow down.".into());
            }
            if !m.avx2 {
                why("warn", "Your processor has no AVX2, which makes processor inference slow.".into());
            }
            if active < 1.0 {
                why("info", format!("Mixture-of-experts model: only about {:.0}% of it is used per word, which helps speed.", active * 100.0));
            }
        }
    }
    if c.on_ram > m.ram_available && c.level > Level::NotRecommended {
        c.reasons.push(Reason { tone: "warn", text: format!("Only {} of system memory is free right now. Close other programs before loading it.", human_bytes(m.ram_available)) });
    }
    if let Some(max) = n.max_context.filter(|x| (*x as u32) < n.context && *x > 0) {
        c.reasons.push(Reason { tone: "warn", text: format!("This model supports at most {max} tokens of context.") });
    }
    if n.needs_download {
        c.disk_needed = weights;
        if let Some(f) = m.disk_free {
            c.disk_ok = weights + DISK_MARGIN <= f;
            if !c.disk_ok {
                c.level = Level::NotRecommended;
                c.headline = "Not enough free disk space.".into();
                c.reasons.insert(0, Reason { tone: "bad", text: format!("The download is {} and {} is free in your model folder.", human_bytes(weights), human_bytes(f)) });
            }
        }
    }
    if !c.size_exact {
        c.reasons.push(Reason { tone: "info", text: "Size is estimated from parameters and quantisation.".into() });
    }
    c
}

/// Keep this much space free after a download so Windows stays healthy.
pub const DISK_MARGIN: u64 = 1 << 30;

#[cfg(test)]
mod tests {
    use super::*;
    fn pc(vram: f64, ram: f64) -> Machine {
        let g = |x: f64| (x * GB) as u64;
        Machine {
            vram_total: g(vram), vram_usable: g((vram - 0.8).max(0.0)), gpu_name: (vram > 0.0).then(|| "Test GPU".into()), gpu_count: (vram > 0.0) as usize,
            ram_total: g(ram), ram_usable: g(ram - 3.0), ram_available: g(ram * 0.7), avx2: true, disk_free: Some(g(500.0)),
        }
    }
    fn model(params_b: f64, bits: f64, ctx: u32) -> ModelNeeds {
        ModelNeeds { file_size: Some((params_b * 1e9 * bits / 8.0) as u64), size_exact: true, params: Some((params_b * 1e9) as u64), context: ctx, needs_download: true, ..Default::default() }
    }
    fn lv(n: ModelNeeds, m: &Machine) -> Level {
        evaluate(&n, m).level
    }

    #[test]
    fn typical_machines() {
        use Level::*;
        assert_eq!(lv(model(8.0, 4.9, 4096), &pc(12.0, 32.0)), Excellent);
        assert_eq!(lv(model(14.0, 4.9, 4096), &pc(8.0, 32.0)), Good); // partial offload
        assert_eq!(lv(model(70.0, 4.9, 4096), &pc(12.0, 64.0)), Limited);
        assert_eq!(lv(model(70.0, 4.9, 4096), &pc(12.0, 32.0)), NotRecommended);
        assert_eq!(lv(model(1.0, 4.9, 4096), &pc(0.0, 16.0)), Excellent);
        assert_eq!(lv(model(7.0, 4.9, 4096), &pc(0.0, 16.0)), Good);
        assert_eq!(lv(model(14.0, 4.9, 4096), &pc(0.0, 16.0)), Limited);
        assert_eq!(lv(model(32.0, 4.9, 4096), &pc(0.0, 16.0)), NotRecommended);
    }

    #[test]
    fn quantisation_and_context_change_the_result() {
        let m = pc(8.0, 32.0);
        assert!(lv(model(8.0, 4.9, 4096), &m) > lv(model(8.0, 16.0, 4096), &m));
        assert!(lv(model(8.0, 4.9, 4096), &m) > lv(model(8.0, 4.9, 131072), &m));
    }

    #[test]
    fn more_memory_is_never_worse() {
        for p in [0.5, 1.0, 3.0, 8.0, 14.0, 32.0, 70.0] {
            let mut last = Level::Unknown;
            for v in [0.0, 6.0, 8.0, 12.0, 16.0, 24.0, 48.0, 96.0] {
                let l = lv(model(p, 4.9, 4096), &pc(v, 32.0));
                // A small model on the CPU may rate "excellent" where a hybrid split does not exist.
                assert!(l >= last || p <= 3.0, "{p}B dropped to {l:?} at {v} GB");
                last = last.max(l);
            }
        }
    }

    #[test]
    fn every_level_has_a_reason_and_bytes_add_up() {
        for p in [1.0, 8.0, 32.0, 200.0] {
            for v in [0.0, 8.0, 24.0] {
                let c = evaluate(&model(p, 4.9, 8192), &pc(v, 32.0));
                assert!(!c.headline.is_empty() && !c.reasons.is_empty());
                assert_eq!(c.weights + c.kv_cache + c.overhead, c.total);
                assert_eq!(c.on_gpu + c.on_ram, c.total);
            }
        }
    }

    #[test]
    fn disk_and_unknowns() {
        let mut m = pc(24.0, 64.0);
        m.disk_free = Some(2 << 30);
        let c = evaluate(&model(8.0, 4.9, 4096), &m);
        assert!(!c.disk_ok && c.level == Level::NotRecommended);
        assert_eq!(evaluate(&ModelNeeds::default(), &m).level, Level::Unknown);
        assert_eq!(lv(model(8.0, 4.9, 4096), &Machine::default()), Level::Unknown);
    }

    #[test]
    fn moe_is_friendlier_on_cpu() {
        let m = pc(0.0, 32.0);
        let dense = model(30.0, 4.9, 4096);
        let moe = ModelNeeds { active_params: Some(3_000_000_000), ..dense.clone() };
        assert!(lv(moe, &m) > lv(dense, &m));
    }
}
