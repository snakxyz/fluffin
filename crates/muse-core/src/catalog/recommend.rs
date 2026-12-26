// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use super::{pick, popularity, quant, Card, Catalog, ModelEntry, Pick, LOW_BITS};
use crate::compat::{Level, Machine};
use crate::media::recipe_for_repo;
use crate::util::human_bytes;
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
    ("chat", "Chatting"),
    ("fast", "Quick answers"),
    ("coding", "Coding"),
    ("reasoning", "Hard questions"),
    ("vision", "Reading pictures"),
    ("image", "Making pictures"),
    ("video", "Making videos"),
    ("writing", "Writing and translation"),
];

fn age_days(iso: Option<&str>) -> Option<i64> {
    let t = chrono::DateTime::parse_from_rfc3339(iso?).ok()?;
    Some((chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_days().max(0))
}

fn short(n: u64) -> String {
    match n {
        1_000_000.. => format!("{:.1}M", n as f64 / 1e6),
        10_000.. => format!("{}K", n / 1000),
        _ => n.to_string(),
    }
}

pub fn params_label(p: u64) -> String {
    if p >= 1_000_000_000 { format!("{:.1}B", p as f64 / 1e9).replace(".0B", "B") } else { format!("{}M", p / 1_000_000) }
}

fn suitable(e: &ModelEntry) -> bool {
    let n = e.id.to_lowercase();
    let skip = ["abliterated", "uncensored", "nsfw", "erotic", "heretic", "-base", "draft", "dflash", "lora", "-test", "roleplay", "-rp-", "mtp", "assistant-"];
    !e.gated && !e.cloud && !e.custom_code && !e.runtimes.is_empty() && !skip.iter().any(|s| n.contains(s))
}

const LABS: &[&str] = &[
    "qwen", "google", "meta-llama", "meta-models", "mistralai", "microsoft", "deepseek-ai", "openai", "nvidia", "zai-org", "thudm", "ibm-granite", "huggingfacetb", "liquidai", "xiaomimimo",
    "moonshotai", "minimaxai", "tencent", "baidu", "bytedance-seed", "allenai", "cohereforai", "coherelabs", "tiiuae", "openbmb", "opengvlab", "lgai-exaone", "internlm", "stepfun-ai", "inclusionai",
];

pub(super) fn original(e: &ModelEntry) -> bool {
    if e.source == "ollama" {
        return !e.id.contains('/');
    }
    let lab = |id: &str| id.split('/').next().is_some_and(|o| LABS.contains(&o.to_lowercase().as_str()));
    lab(&e.id) || e.base_model.as_deref().is_some_and(|b| lab(b) && super::classify::family_key(b) == e.family)
}

fn score(e: &ModelEntry, p: &Pick, slot: &str) -> f64 {
    let fit = match p.compat.level {
        Level::Excellent => 1.0,
        Level::Good => 0.72,
        Level::Limited => 0.3,
        _ => return f64::MIN,
    };
    if let Some(r) = recipe_for_repo(&e.id) {
        return 3.0 * fit + 0.35 * r.rank as f64 + 0.02 * popularity(e);
    }
    let size = (p.params.unwrap_or(0) as f64 / 1e9 + 1.0).log2() / 5.0;
    let fresh = age_days(e.created_at.as_deref().or(e.updated_at.as_deref())).map_or(0.15, |d| (-(d as f64) / 400.0).exp());
    let known = if original(e) { 1.3 } else { 0.0 };
    if slot == "fast" {
        return known + popularity(e) + 1.5 * fresh - (p.compat.total as f64 / (1u64 << 30) as f64) * 0.15;
    }
    known + 3.0 * fit + 1.6 * size + 0.35 * popularity(e) + 1.2 * fresh
}

fn belongs(e: &ModelEntry, p: &Pick, slot: &str) -> bool {
    let is = |c: &str| e.categories.iter().any(|x| x == c);
    let known = popularity(e) >= 3.0;
    match slot {
        "image" | "video" => is(slot),
        "fast" => known && is("chat") && p.compat.level == Level::Excellent && p.params.unwrap_or(0) <= 4_500_000_000,
        "writing" => known && (is("specialised") || is("chat") && !is("reasoning")),
        s => known && is(s),
    }
}

fn pool(c: &Catalog, m: &Machine, ctx: u32) -> Vec<(ModelEntry, Pick)> {
    c.cache
        .read()
        .values()
        .filter(|e| suitable(e))
        .filter_map(|e| {
            let p = pick(e, m, ctx, None)?;
            p.params?;
            if quant::bits(&p.label).is_some_and(|b| b < LOW_BITS) || !p.compat.disk_ok || p.compat.level <= Level::NotRecommended {
                return None;
            }
            Some(((**e).clone(), p))
        })
        .collect()
}

fn explain(e: &ModelEntry, p: &Pick) -> Vec<String> {
    let mut why = vec![p.compat.headline.clone()];
    if recipe_for_repo(&e.id).is_some() {
        why.push(format!("The download is about {}, with everything it needs.", human_bytes(p.size.unwrap_or(p.compat.weights))));
    } else {
        why.push(format!("{} parameters, and about {} of memory while it runs.", params_label(p.params.unwrap_or(0)), human_bytes(p.compat.total)));
    }
    if let Some(d) = e.downloads {
        why.push(format!("{} downloads on {}.", short(d), if e.source == "ollama" { "Ollama" } else { "Hugging Face in the last month" }));
    }
    why
}

fn ranked<'a>(pool: &'a [(ModelEntry, Pick)], slot: &str) -> Vec<&'a (ModelEntry, Pick)> {
    let mut v: Vec<_> = pool.iter().filter(|(e, p)| belongs(e, p, slot)).collect();
    v.sort_by(|a, b| score(&b.0, &b.1, slot).total_cmp(&score(&a.0, &a.1, slot)).then_with(|| a.0.key.cmp(&b.0.key)));
    let mut seen = HashSet::new();
    v.retain(|(e, _)| seen.insert(recipe_for_repo(&e.id).map_or(e.family.clone(), |r| r.id.into())));
    v
}

fn build(slot: &(&'static str, &'static str), x: &(ModelEntry, Pick)) -> Recommendation {
    Recommendation { slot: slot.0, title: slot.1, why: explain(&x.0, &x.1), card: Card { entry: x.0.clone(), pick: Some(x.1.clone()), duplicates: 0 } }
}

pub fn recommend(c: &Catalog, m: &Machine, ctx: u32) -> Vec<Recommendation> {
    let pool = pool(c, m, ctx);
    let mut used = HashSet::new();
    SLOTS
        .iter()
        .filter_map(|s| {
            let v = ranked(&pool, s.0);
            let x = v.iter().find(|x| !used.contains(&x.0.family)).or(v.first())?;
            used.insert(x.0.family.clone());
            Some(build(s, x))
        })
        .collect()
}

pub fn best_for(c: &Catalog, m: &Machine, ctx: u32, purpose: &str) -> Vec<Recommendation> {
    let Some(s) = SLOTS.iter().find(|s| s.0 == purpose) else { return vec![] };
    ranked(&pool(c, m, ctx), s.0).into_iter().take(3).map(|x| build(s, x)).collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{entry, machine};
    use super::*;

    fn cat() -> Catalog {
        let c = super::super::tests::cat();
        c.clear().unwrap();
        let mut klein = entry("leejet/FLUX.2-klein-4B-GGUF", 3.9, 300_000, "image");
        klein.runtimes = vec!["sdcpp".into()];
        let mut wan = entry("QuantStack/Wan2.2-TI2V-5B-GGUF", 5.0, 900_000, "video");
        wan.runtimes = vec!["sdcpp".into()];
        c.upsert(vec![
            entry("a/Chat-8B-GGUF", 8.0, 900_000, "chat"), entry("a/Tiny-2B-GGUF", 2.0, 900_000, "chat"), entry("a/Code-9B-GGUF", 9.0, 50_000, "coding"), entry("a/Chat-9B-Uncensored-GGUF", 9.0, 9_000_000, "chat"),
            entry("a/Unknown-8B-GGUF", 8.0, 5, "chat"), entry("a/Huge-400B-GGUF", 400.0, 9_000_000, "chat"), klein, wan,
        ]).unwrap();
        c
    }
    #[test]
    fn answers_each_purpose() {
        let c = cat();
        let top = |p: &str| best_for(&c, &machine(), 4096, p).into_iter().map(|r| r.card.entry.id).collect::<Vec<_>>();
        assert_eq!(top("chat"), ["a/Chat-8B-GGUF", "a/Tiny-2B-GGUF"]);
        assert_eq!(top("fast"), ["a/Tiny-2B-GGUF"]);
        assert_eq!(top("coding"), ["a/Code-9B-GGUF"]);
        assert_eq!(top("image"), ["leejet/FLUX.2-klein-4B-GGUF"]);
        assert_eq!(top("video"), ["QuantStack/Wan2.2-TI2V-5B-GGUF"]);
        assert!(top("nonsense").is_empty());
    }
    #[test]
    fn the_original_beats_a_remix() {
        let c = super::super::tests::cat();
        c.clear().unwrap();
        let mut plain = entry("unsloth/Qwen3.5-9B-GGUF", 9.0, 400_000, "coding");
        plain.base_model = Some("Qwen/Qwen3.5-9B".into());
        let mut remix = entry("someone/Qwen3.5-9B-Remix-GGUF", 9.0, 2_000_000, "coding");
        remix.base_model = plain.base_model.clone();
        c.upsert(vec![remix, plain]).unwrap();
        assert_eq!(best_for(&c, &machine(), 4096, "coding")[0].card.entry.id, "unsloth/Qwen3.5-9B-GGUF");
    }
    #[test]
    fn no_video_without_a_graphics_card() {
        let m = Machine { vram_total: 0, vram_usable: 0, gpu_name: None, gpu_count: 0, ..machine() };
        assert!(best_for(&cat(), &m, 4096, "video").is_empty());
        let slots: Vec<_> = recommend(&cat(), &m, 4096).iter().map(|r| r.slot).collect();
        assert!(slots.contains(&"chat") && slots.contains(&"image") && !slots.contains(&"video"));
    }
}
