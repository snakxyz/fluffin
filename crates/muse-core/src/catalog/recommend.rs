//! Recommendations for this computer. Scores use only facts the app has: how the model
//! fits, its size, how many people download it and how recent it is. No benchmark
//! numbers are used or implied, and every pick says why it was chosen.
use super::{pick, popularity, quant, LOW_BITS, Card, Catalog, ModelEntry, Pick};
use crate::compat::{Level, Machine};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub slot: &'static str,
    pub title: &'static str,
    pub card: Card,
    pub why: Vec<String>,
}

const SLOTS: &[(&str, &str)] = &[
    ("overall", "Best overall"),
    ("reasoning", "Best for reasoning"),
    ("coding", "Best for coding"),
    ("assistant", "Best general assistant"),
    ("vision", "Best for images"),
    ("fast", "Best small and fast"),
    ("low-memory", "Best for limited memory"),
    ("experimental", "Worth trying: new and trending"),
];

fn age_days(iso: Option<&str>) -> Option<i64> {
    let t = chrono::DateTime::parse_from_rfc3339(iso?).ok()?;
    Some((chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_days().max(0))
}

fn short(n: u64) -> String {
    match n {
        1_000_000.. => format!("{:.1}M", n as f64 / 1e6),
        1_000.. => format!("{:.0}K", n as f64 / 1e3),
        _ => n.to_string(),
    }
}

pub fn params_label(p: u64) -> String {
    if p >= 1_000_000_000 { format!("{:.1}B", p as f64 / 1e9).replace(".0B", "B") } else { format!("{}M", p / 1_000_000) }
}

fn suitable(e: &ModelEntry) -> bool {
    let n = e.id.to_lowercase();
    // Community edits that remove safety training stay in the catalogue but are never suggested,
    // nor are base models that do not follow instructions or draft/adapter files.
    let skip = ["abliterated", "uncensored", "nsfw", "erotic", "heretic", "-base", "draft", "lora", "-test", "roleplay", "-rp-", "mtp", "assistant-"];
    !e.gated && !e.cloud && !e.custom_code && !e.runtimes.is_empty() && !skip.iter().any(|s| n.contains(s))
}

fn score(e: &ModelEntry, p: &Pick) -> f64 {
    let fit = match p.compat.level { Level::Excellent => 1.0, Level::Good => 0.82, Level::Limited => 0.3, _ => return f64::MIN };
    let size = (p.params.unwrap_or(0) as f64 / 1e9 + 1.0).log2() / 5.0; // more parameters usually means more capable
    let age = age_days(e.created_at.as_deref().or(e.updated_at.as_deref())).unwrap_or(720) as f64;
    let fresh = (-age / 400.0).exp(); // newer generations usually do more at the same size
    3.0 * fit + 1.6 * size + 0.35 * popularity(e) + 1.2 * fresh
}

pub fn recommend(c: &Catalog, m: &Machine, ctx: u32) -> Vec<Recommendation> {
    let pool: Vec<(ModelEntry, Pick, f64)> = c
        .cache
        .read()
        .values()
        .filter(|e| suitable(e))
        .filter_map(|e| {
            let p = pick(e, m, ctx, None)?;
            p.params?;
            if quant::bits(&p.label).is_some_and(|b| b < LOW_BITS) {
                return None; // a smaller model at normal precision is the better advice
            }
            let s = score(e, &p);
            (s > f64::MIN && p.compat.disk_ok).then(|| ((**e).clone(), p, s))
        })
        .collect();
    let mut used = HashSet::new();
    let mut out = vec![];
    for (slot, title) in SLOTS {
        let is = |e: &ModelEntry, c: &str| e.categories.iter().any(|x| x == c);
        let small_mem = ((m.vram_usable.max(m.ram_usable / 2)) / 3).min(5 << 30);
        let best = pool
            .iter()
            .filter(|(e, p, _)| {
                // A handful of downloads is not evidence of anything.
                let known = popularity(e) >= 3.0;
                !used.contains(&e.family)
                    && match *slot {
                        "overall" => known && is(e, "chat"),
                        "reasoning" => known && is(e, "reasoning"),
                        "coding" => known && is(e, "coding"),
                        "assistant" => known && is(e, "chat") && !is(e, "reasoning") && !is(e, "vision"),
                        "vision" => known && is(e, "vision"),
                        "fast" => known && is(e, "chat") && p.compat.level == Level::Excellent && p.params.unwrap_or(0) <= 4_500_000_000,
                        "low-memory" => known && is(e, "chat") && p.compat.total <= small_mem,
                        _ => p.compat.level >= Level::Good && age_days(e.created_at.as_deref()).is_some_and(|d| d <= 90) && e.trending.unwrap_or(0.0) > 0.0,
                    }
            })
            .max_by(|a, b| {
                let k = |x: &(ModelEntry, Pick, f64)| match *slot {
                    "experimental" => x.0.trending.unwrap_or(0.0),
                    "fast" => popularity(&x.0) - (x.1.compat.total as f64 / (1u64 << 30) as f64) * 0.15 + age_days(x.0.created_at.as_deref()).map_or(0.0, |d| (-(d as f64) / 400.0).exp()),
                    _ => x.2,
                };
                k(a).total_cmp(&k(b)).then_with(|| b.0.key.cmp(&a.0.key))
            });
        let Some((e, p, _)) = best else { continue };
        used.insert(e.family.clone());
        let mut why = vec![p.compat.headline.clone()];
        let par = params_label(p.params.unwrap_or(0));
        why.push(match *slot {
            "fast" => format!("At {par} parameters it answers quickly and leaves memory free for other programs."),
            "low-memory" => format!("Uses about {} in total, the strongest fit under {}.", crate::util::human_bytes(p.compat.total), crate::util::human_bytes(small_mem)),
            "experimental" => "Published in the last 90 days and trending. Expect rough edges.".into(),
            _ => format!("{par} parameters: a large size that still suits your memory. Bigger models are usually more capable."),
        });
        if let Some(d) = e.downloads {
            why.push(if e.source == "ollama" { format!("{} downloads on Ollama.", short(d)) } else { format!("{} downloads on Hugging Face in the last month.", short(d)) });
        }
        out.push(Recommendation { slot, title, card: Card { entry: e.clone(), pick: Some(p.clone()), duplicates: 0 }, why });
    }
    out
}
