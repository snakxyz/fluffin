//! Every Muse model, ordered by how well it suits this computer. Only facts the app has are
//! used: how the model fits, its size, when it came out and how many people download it. A
//! model that does not fit is still listed and says so.
use super::{pick, popularity, Card, Catalog, ModelEntry, Pick};
use crate::compat::{Level, Machine};
use crate::util::human_bytes;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub slot: String,
    pub title: &'static str,
    pub card: Card,
    pub why: Vec<String>,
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

pub fn recommend(c: &Catalog, m: &Machine, ctx: u32) -> Vec<Recommendation> {
    // Several people package each model. Keep the build that fits best, then the most used one.
    let mut best = BTreeMap::<String, (ModelEntry, Pick)>::new();
    for e in c.cache.read().values().filter(|e| !e.gated && !e.cloud) {
        let Some(p) = pick(e, m, ctx, None).filter(|p| p.params.is_some()) else { continue };
        let rank = |e: &ModelEntry, p: &Pick| (p.compat.level, (popularity(e) * 1000.0) as u64, e.key.clone());
        if best.get(&e.family).is_none_or(|(be, bp)| rank(e, &p) > rank(be, bp)) {
            best.insert(e.family.clone(), ((**e).clone(), p));
        }
    }
    let mut all: Vec<_> = best.into_iter().collect();
    let born = |e: &ModelEntry| e.created_at.clone().or(e.updated_at.clone()).unwrap_or_default();
    let room = m.vram_usable + m.ram_usable;
    let server = |p: &Pick| p.compat.total > room.saturating_mul(3);
    all.sort_by(|(_, (ae, ap)), (_, (be, bp))| bp.compat.level.cmp(&ap.compat.level).then(server(ap).cmp(&server(bp))).then_with(|| born(be).cmp(&born(ae))));
    all.into_iter()
        .enumerate()
        .map(|(i, (slot, (e, p)))| {
            let title = match (i, p.compat.level) {
                _ if server(&p) => "Made for servers",
                (0, Level::Excellent | Level::Good) => "Best for this computer",
                (_, Level::Limited) => "Runs here, slowly",
                (_, Level::Excellent | Level::Good) => "Also runs here",
                _ => "Needs more memory",
            };
            let mut why = vec![p.compat.headline.clone(), format!("Takes about {} while it runs. This computer has {} for models.", human_bytes(p.compat.total), human_bytes(room))];
            if let Some(d) = e.downloads {
                why.push(format!("{} downloads on {}.", short(d), if e.source == "ollama" { "Ollama" } else { "Hugging Face in the last month" }));
            }
            Recommendation { slot, title, card: Card { entry: e, pick: Some(p), duplicates: 0 }, why }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_each_model_once_best_first() {
        let c = super::super::tests::muse();
        let r = recommend(&c, &super::super::tests::machine(), 4096);
        let names: Vec<_> = r.iter().map(|x| x.slot.as_str()).collect();
        assert_eq!(names, ["muse-glimmer-1-5", "muse-glimmer", "muse-spark-open"]);
        assert_eq!(r[2].title, "Made for servers");
        assert_eq!(r[2].card.pick.as_ref().unwrap().compat.level, Level::NotRecommended);
    }
}
