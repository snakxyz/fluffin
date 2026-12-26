// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
pub mod classify;
pub mod hf;
pub mod ollama;
pub mod quant;
pub mod recommend;

use crate::{compat::*, db::Db, error::*, events::Events, gguf::GgufMeta, media::{evaluate_media, recipe_for_repo}, net::Net, util::now_iso};
use classify::LicenseClass;
use futures_util::{stream, StreamExt};
use parking_lot::{Mutex, RwLock};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{atomic::*, Arc};
use std::time::Instant;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModelEntry {
    pub key: String,
    pub source: String,
    pub id: String,
    pub name: String,
    pub creator: String,
    pub base_model: Option<String>,
    pub description: String,
    pub params: Option<u64>,
    pub params_published: bool,
    pub active_params: Option<u64>,
    pub architecture: Option<String>,
    pub context_length: Option<u64>,
    pub license: Option<String>,
    pub license_class: LicenseClass,
    pub gated: bool,
    pub cloud: bool,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub trending: Option<f64>,
    pub updated_at: Option<String>,
    pub created_at: Option<String>,
    pub task: Option<String>,
    pub categories: Vec<String>,
    pub capabilities: Vec<String>,
    pub format: String,
    pub runtimes: Vec<String>,
    pub family: String,
    pub url: String,
    pub custom_code: bool,
    pub projector: bool,
    pub quants: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileRef {
    pub path: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub id: String,
    pub label: String,
    pub quant: Option<String>,
    pub bits: Option<f64>,
    pub size: Option<u64>,
    pub size_exact: bool,
    pub files: Vec<FileRef>,
    pub params: Option<u64>,
    #[serde(skip_deserializing)]
    pub compat: Option<Compat>,
}

pub struct Page {
    pub items: Vec<ModelEntry>,
    pub next: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartFile {
    pub role: String,
    pub repo: String,
    #[serde(flatten)]
    pub file: FileRef,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedDetail {
    variants: Vec<Variant>,
    projector: Option<FileRef>,
    #[serde(default)]
    parts: Vec<PartFile>,
    header: Option<GgufMeta>,
    summary: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDetail {
    pub entry: ModelEntry,
    pub variants: Vec<Variant>,
    pub projector: Option<FileRef>,
    pub parts: Vec<PartFile>,
    pub header: Option<GgufMeta>,
    pub summary: Option<String>,
    pub recommended: Option<String>,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Query {
    pub text: String,
    pub sort: String,
    pub category: Option<String>,
    pub source: Option<String>,
    pub format: Option<String>,
    pub quant: Option<String>,
    pub license_class: Option<LicenseClass>,
    pub license: Option<String>,
    pub fits: Option<String>,
    pub level: Option<Level>,
    pub free_only: bool,
    pub runnable_only: bool,
    pub show_duplicates: bool,
    pub page: usize,
    pub page_size: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub label: String,
    pub size: Option<u64>,
    pub params: Option<u64>,
    pub compat: Compat,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    #[serde(flatten)]
    pub entry: ModelEntry,
    pub pick: Option<Pick>,
    pub duplicates: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    pub items: Vec<Card>,
    pub total: usize,
    pub page: usize,
    pub pages: usize,
    pub licenses: Vec<(String, usize)>,
    pub quants: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStatus {
    pub id: String,
    pub name: String,
    pub ok: Option<bool>,
    pub error: Option<String>,
    pub checked_at: Option<String>,
    pub models: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub refreshing: bool,
    pub done: usize,
    pub steps: usize,
    pub models: usize,
    pub can_load_more: bool,
    pub refreshed_at: Option<String>,
    pub sources: Vec<SourceStatus>,
}

const HF_FEEDS: &[(&str, &[(&str, &str)], u32)] = &[
    ("gguf-popular", &[("filter", "gguf"), ("sort", "downloads"), ("direction", "-1")], 200),
    ("gguf-trending", &[("filter", "gguf"), ("sort", "trendingScore"), ("direction", "-1")], 100),
    ("gguf-recent", &[("filter", "gguf"), ("sort", "lastModified"), ("direction", "-1")], 60),
    ("gguf-chat", &[("filter", "gguf"), ("pipeline_tag", "text-generation"), ("sort", "downloads"), ("direction", "-1")], 100),
    ("gguf-vision", &[("filter", "gguf"), ("pipeline_tag", "image-text-to-text"), ("sort", "downloads"), ("direction", "-1")], 100),
    ("gguf-coding", &[("filter", "gguf"), ("search", "coder"), ("sort", "downloads"), ("direction", "-1")], 60),
    ("gguf-reasoning", &[("filter", "gguf"), ("search", "reasoning"), ("sort", "downloads"), ("direction", "-1")], 60),
    ("gguf-math", &[("filter", "gguf"), ("search", "math"), ("sort", "downloads"), ("direction", "-1")], 30),
    ("gguf-image", &[("filter", "gguf"), ("pipeline_tag", "text-to-image"), ("sort", "downloads"), ("direction", "-1")], 80),
    ("gguf-video", &[("filter", "gguf"), ("pipeline_tag", "text-to-video"), ("sort", "downloads"), ("direction", "-1")], 60),
    ("gguf-video-from-image", &[("filter", "gguf"), ("pipeline_tag", "image-to-video"), ("sort", "downloads"), ("direction", "-1")], 60),
    ("gguf-translation", &[("filter", "gguf"), ("pipeline_tag", "translation"), ("sort", "downloads"), ("direction", "-1")], 40),
    ("muse", &[("author", "meta-models"), ("search", "muse-"), ("sort", "downloads"), ("direction", "-1")], 50),
    ("muse-builds", &[("search", "muse-"), ("filter", "gguf"), ("sort", "downloads"), ("direction", "-1")], 60),
    ("embedding", &[("pipeline_tag", "feature-extraction"), ("sort", "downloads"), ("direction", "-1")], 50),
    ("similarity", &[("pipeline_tag", "sentence-similarity"), ("sort", "downloads"), ("direction", "-1")], 50),
    ("speech", &[("pipeline_tag", "automatic-speech-recognition"), ("sort", "downloads"), ("direction", "-1")], 50),
    ("tts", &[("pipeline_tag", "text-to-speech"), ("sort", "downloads"), ("direction", "-1")], 50),
    ("translation", &[("pipeline_tag", "translation"), ("sort", "downloads"), ("direction", "-1")], 40),
    ("image", &[("pipeline_tag", "text-to-image"), ("sort", "downloads"), ("direction", "-1")], 80),
    ("video", &[("pipeline_tag", "text-to-video"), ("sort", "downloads"), ("direction", "-1")], 60),
];

pub struct Catalog {
    db: Arc<Db>,
    pub hf: hf::Hf,
    pub ollama: ollama::OllamaLibrary,
    events: Events,
    cache: RwLock<HashMap<String, Arc<ModelEntry>>>,
    refreshing: AtomicBool,
    progress: (AtomicUsize, AtomicUsize),
    searched: Mutex<HashMap<String, Instant>>,
}

pub struct Endpoints {
    pub hf: String,
    pub ollama_site: String,
    pub ollama_registry: String,
    pub github: String,
    pub web: String,
    pub wiki: String,
}
impl Default for Endpoints {
    fn default() -> Self {
        Self { hf: "https://huggingface.co".into(), ollama_site: "https://ollama.com".into(), ollama_registry: "https://registry.ollama.ai".into(), github: "https://api.github.com".into(), web: "https://html.duckduckgo.com/html/".into(), wiki: "https://{lang}.wikipedia.org".into() }
    }
}

impl Catalog {
    pub fn new(db: Arc<Db>, net: Net, events: Events, e: Endpoints) -> Result<Self> {
        let rows: Vec<ModelEntry> = db.json_rows("SELECT json FROM catalog", [])?;
        Ok(Self {
            db,
            hf: hf::Hf { net: net.clone(), base: e.hf },
            ollama: ollama::OllamaLibrary { net, site: e.ollama_site, registry: e.ollama_registry },
            events,
            cache: RwLock::new(rows.into_iter().map(|m| (m.key.clone(), Arc::new(m))).collect()),
            refreshing: AtomicBool::new(false),
            progress: Default::default(),
            searched: Default::default(),
        })
    }

    pub fn len(&self) -> usize {
        self.cache.read().len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn get(&self, key: &str) -> Option<ModelEntry> {
        self.cache.read().get(key).map(|m| (**m).clone())
    }

    pub fn upsert(&self, items: Vec<ModelEntry>) -> Result<usize> {
        let now = now_iso();
        {
            let mut c = self.db.lock();
            let tx = c.transaction()?;
            for m in &items {
                tx.execute(
                    "INSERT INTO catalog VALUES(?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET json=?3, fetched_at=?4",
                    params![m.key, m.source, serde_json::to_string(m)?, now],
                )?;
            }
            tx.commit()?;
        }
        let mut cache = self.cache.write();
        let before = cache.len();
        for m in items {
            cache.insert(m.key.clone(), Arc::new(m));
        }
        Ok(cache.len() - before)
    }

    fn feeds(&self) -> Vec<(String, String)> {
        let mut f: Vec<_> = HF_FEEDS.iter().map(|(id, q, n)| (format!("hf:{id}"), self.hf.feed_url(q, *n))).collect();
        f.push(("ollama:library".into(), self.ollama.library_url()));
        f
    }

    async fn fetch(&self, id: &str, url: &str) -> Result<usize> {
        let r = if id.starts_with("ollama") { self.ollama.page(url).await } else { self.hf.page(url).await };
        let (next, err, out) = match r {
            Ok(p) => {
                let n = p.items.len();
                self.upsert(p.items)?;
                (p.next, None, Ok(n))
            }
            Err(e) => {
                tracing::warn!("catalogue feed {id}: {e}");
                (Some(url.to_string()), Some(e.to_string()), Err(e))
            }
        };
        self.db.lock().execute(
            "INSERT INTO catalog_feeds(id,next_cursor,refreshed_at,error,exhausted) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(id) DO UPDATE SET next_cursor=?2, refreshed_at=CASE WHEN ?4 IS NULL THEN ?3 ELSE refreshed_at END, error=?4, exhausted=?5",
            params![id, next, if err.is_none() { Some(now_iso()) } else { None }, err, next.is_none()],
        )?;
        out
    }

    async fn run(&self, jobs: Vec<(String, String)>) -> Result<Status> {
        if self.refreshing.swap(true, Ordering::SeqCst) {
            return self.status();
        }
        struct Reset<'a>(&'a AtomicBool);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let reset = Reset(&self.refreshing);
        self.progress.0.store(0, Ordering::SeqCst);
        self.progress.1.store(jobs.len(), Ordering::SeqCst);
        self.events.emit("catalog:status", &self.status()?);
        stream::iter(jobs)
            .for_each_concurrent(4, |(id, url)| async move {
                let _ = self.fetch(&id, &url).await;
                self.progress.0.fetch_add(1, Ordering::SeqCst);
                if let Ok(s) = self.status() {
                    self.events.emit("catalog:status", &s);
                }
            })
            .await;
        drop(reset);
        let s = self.status()?;
        self.events.emit("catalog:status", &s);
        Ok(s)
    }

    pub async fn refresh(&self, max_age_hours: u32) -> Result<Status> {
        let fresh: HashSet<String> = {
            let c = self.db.lock();
            let mut st = c.prepare("SELECT id FROM catalog_feeds WHERE error IS NULL AND refreshed_at > ?1")?;
            let cut = (chrono::Utc::now() - chrono::Duration::hours(max_age_hours as i64)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
            let ids = st.query_map([cut], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
            ids
        };
        let jobs: Vec<_> = self.feeds().into_iter().filter(|(id, _)| max_age_hours == 0 || !fresh.contains(id)).collect();
        if jobs.is_empty() {
            return self.status();
        }
        let r = self.run(jobs).await;
        self.prune()?;
        r
    }

    pub async fn load_more(&self) -> Result<Status> {
        let jobs: Vec<(String, String)> = {
            let c = self.db.lock();
            let mut st = c.prepare("SELECT id, next_cursor FROM catalog_feeds WHERE next_cursor IS NOT NULL")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
            v
        };
        self.run(jobs).await
    }

    pub async fn search_online(&self, text: &str) -> Result<usize> {
        let q: String = text.trim().chars().take(100).collect();
        if q.len() < 2 {
            return Ok(0);
        }
        let key = q.to_lowercase();
        if self.searched.lock().get(&key).is_some_and(|t| t.elapsed().as_secs() < 900) {
            return Ok(0);
        }
        let g = self.hf.feed_url(&[("search", &q), ("filter", "gguf"), ("sort", "downloads"), ("direction", "-1")], 100);
        let a = self.hf.feed_url(&[("search", &q), ("sort", "downloads"), ("direction", "-1")], 30);
        let o = self.ollama.search_url(&q);
        let (g, a, o) = tokio::join!(self.hf.page(&g), self.hf.page(&a), self.ollama.page(&o));
        let mut added = 0;
        let mut err = None;
        let mut ok = false;
        for r in [g, a, o] {
            match r {
                Ok(p) => {
                    ok = true;
                    added += self.upsert(p.items)?;
                }
                Err(e) => err = Some(e),
            }
        }
        match err {
            Some(e) if !ok => Err(e),
            _ => {
                self.searched.lock().insert(key, Instant::now());
                Ok(added)
            }
        }
    }

    fn prune(&self) -> Result<()> {
        let cut = (chrono::Utc::now() - chrono::Duration::days(90)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let c = self.db.lock();
        let gone: Vec<String> = {
            let mut st = c.prepare("SELECT key FROM catalog WHERE fetched_at < ?1")?;
            let v = st.query_map([&cut], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
            v
        };
        c.execute("DELETE FROM catalog WHERE fetched_at < ?1", [&cut])?;
        c.execute("DELETE FROM catalog_details WHERE fetched_at < ?1", [&cut])?;
        drop(c);
        let mut cache = self.cache.write();
        gone.iter().for_each(|k| {
            cache.remove(k);
        });
        Ok(())
    }

    pub fn clear(&self) -> Result<()> {
        self.db.lock().execute_batch("DELETE FROM catalog; DELETE FROM catalog_details; DELETE FROM catalog_feeds;")?;
        self.cache.write().clear();
        self.searched.lock().clear();
        Ok(())
    }

    pub fn status(&self) -> Result<Status> {
        let rows: Vec<(String, Option<String>, Option<String>, Option<String>)> = {
            let c = self.db.lock();
            let mut st = c.prepare("SELECT id, next_cursor, refreshed_at, error FROM catalog_feeds")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<_, _>>()?;
            v
        };
        let mut counts = HashMap::<String, usize>::new();
        for m in self.cache.read().values() {
            *counts.entry(m.source.clone()).or_default() += 1;
        }
        let src = |prefix: &str, id: &str, name: &str| {
            let mine: Vec<_> = rows.iter().filter(|r| r.0.starts_with(prefix)).collect();
            let error = mine.iter().find_map(|r| r.3.clone());
            SourceStatus {
                id: id.into(),
                name: name.into(),
                ok: if mine.is_empty() { None } else { Some(mine.iter().any(|r| r.3.is_none())) },
                error,
                checked_at: mine.iter().filter_map(|r| r.2.clone()).max(),
                models: counts.get(id).copied().unwrap_or(0),
            }
        };
        Ok(Status {
            refreshing: self.refreshing.load(Ordering::SeqCst),
            done: self.progress.0.load(Ordering::SeqCst),
            steps: self.progress.1.load(Ordering::SeqCst),
            models: self.len(),
            can_load_more: rows.iter().any(|r| r.1.is_some()),
            refreshed_at: rows.iter().filter_map(|r| r.2.clone()).max(),
            sources: vec![src("hf:", "huggingface", "Hugging Face Hub"), src("ollama:", "ollama", "Ollama library")],
        })
    }

    pub fn query(&self, q: &Query, m: &Machine, ctx: u32) -> QueryResult {
        let words: Vec<String> = q.text.to_lowercase().split_whitespace().map(String::from).collect();
        let all: Vec<Arc<ModelEntry>> = self.cache.read().values().cloned().collect();
        let hit = |e: &ModelEntry| {
            let hay = format!("{} {} {} {} {}", e.id, e.creator, e.base_model.as_deref().unwrap_or(""), e.categories.join(" "), e.architecture.as_deref().unwrap_or("")).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        };
        let mut licenses = BTreeMap::<String, usize>::new();
        let mut quants = BTreeMap::<String, usize>::new();
        let mut cards: Vec<Card> = vec![];
        for e in all.iter().filter(|e| hit(e)) {
            if q.category.as_ref().is_some_and(|c| !e.categories.contains(c))
                || q.source.as_ref().is_some_and(|s| *s != e.source)
                || q.format.as_ref().is_some_and(|f| *f != e.format)
                || q.runnable_only && e.runtimes.is_empty()
                || q.free_only && (e.cloud || e.gated)
                || q.license_class.is_some_and(|l| l != e.license_class)
            {
                continue;
            }
            if e.source == "huggingface" {
                *licenses.entry(e.license.clone().unwrap_or_else(|| "unknown".into())).or_default() += 1;
                for x in &e.quants {
                    *quants.entry(x.clone()).or_default() += 1;
                }
            }
            if q.license.as_ref().is_some_and(|l| l != e.license.as_deref().unwrap_or("unknown")) || q.quant.as_ref().is_some_and(|x| e.source != "huggingface" || !e.quants.contains(x)) {
                continue;
            }
            let pick = pick(e, m, ctx, q.quant.as_deref());
            let lvl = pick.as_ref().map(|p| p.compat.level).unwrap_or(Level::Unknown);
            if q.level.is_some_and(|l| lvl < l) {
                continue;
            }
            let mode_ok = match q.fits.as_deref() {
                Some("gpu") => pick.as_ref().is_some_and(|p| p.compat.mode == "gpu"),
                Some("cpu") => {
                    let cpu = Machine { vram_total: 0, vram_usable: 0, gpu_name: None, gpu_count: 0, ..m.clone() };
                    self::pick(e, &cpu, ctx, q.quant.as_deref()).is_some_and(|p| p.compat.level >= Level::Good)
                }
                _ => true,
            };
            if mode_ok {
                cards.push(Card { entry: (**e).clone(), pick, duplicates: 0 });
            }
        }
        let level = |c: &Card| c.pick.as_ref().map(|p| p.compat.level).unwrap_or(Level::Unknown);
        let size = |c: &Card| c.pick.as_ref().and_then(|p| p.size);
        cards.sort_by(|a, b| {
            let pop = popularity(&b.entry).total_cmp(&popularity(&a.entry));
            match q.sort.as_str() {
                "popular" => pop,
                "updated" => b.entry.updated_at.cmp(&a.entry.updated_at),
                "trending" => b.entry.trending.unwrap_or(-1.0).total_cmp(&a.entry.trending.unwrap_or(-1.0)).then(pop),
                "smallest" => size(a).unwrap_or(u64::MAX).cmp(&size(b).unwrap_or(u64::MAX)),
                "largest" => size(b).unwrap_or(0).cmp(&size(a).unwrap_or(0)),
                _ => level(b).cmp(&level(a)).then_with(|| recommend::original(&b.entry).cmp(&recommend::original(&a.entry))).then(pop),
            }
            .then_with(|| a.entry.key.cmp(&b.entry.key))
        });
        if !q.show_duplicates {
            let mut best = HashMap::<String, (f64, String, usize)>::new();
            for c in &cards {
                let p = popularity(&c.entry);
                let e = best.entry(c.entry.family.clone()).or_insert((f64::MIN, String::new(), 0));
                e.2 += 1;
                if p > e.0 {
                    (e.0, e.1) = (p, c.entry.key.clone());
                }
            }
            cards.retain(|c| best[&c.entry.family].1 == c.entry.key);
            for c in &mut cards {
                c.duplicates = best[&c.entry.family].2 - 1;
            }
        }
        let size = q.page_size.clamp(1, 100);
        let total = cards.len();
        let pages = total.div_ceil(size).max(1);
        let page = q.page.min(pages - 1);
        let top = |m: BTreeMap<String, usize>| {
            let mut v: Vec<_> = m.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            v.truncate(60);
            v
        };
        QueryResult { items: cards.into_iter().skip(page * size).take(size).collect(), total, page, pages, licenses: top(licenses), quants: top(quants) }
    }

    pub async fn detail(&self, key: &str, m: &Machine, ctx: u32, force: bool) -> Result<ModelDetail> {
        let mut entry = match self.get(key) {
            Some(e) => e,
            None => {
                let id = key.strip_prefix("hf:").ok_or_else(|| Error::NotFound("This model is no longer in the catalogue. Refresh and try again.".into()))?;
                let e = self.hf.model(id).await?;
                self.upsert(vec![e.clone()])?;
                e
            }
        };
        let cached: Option<(String, String)> =
            self.db.lock().query_row("SELECT json, fetched_at FROM catalog_details WHERE key=?1", [key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let cut = (chrono::Utc::now() - chrono::Duration::hours(12)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let parsed = cached.and_then(|(j, at)| serde_json::from_str::<CachedDetail>(&j).ok().map(|d| (d, at)));
        let (mut d, at) = match parsed {
            Some((d, at)) if at > cut && !force => (d, at),
            old => match self.fetch_detail(&entry).await {
                Ok(d) => {
                    let at = now_iso();
                    self.db.lock().execute("INSERT INTO catalog_details VALUES(?1,?2,?3) ON CONFLICT(key) DO UPDATE SET json=?2, fetched_at=?3", params![key, serde_json::to_string(&d)?, at])?;
                    (d, at)
                }
                Err(e) => match old {
                    Some(o) if !force => o,
                    _ => return Err(e),
                },
            },
        };
        if let Some(h) = &d.header {
            entry.context_length = h.context_length.or(entry.context_length);
            entry.architecture = h.architecture.clone().or(entry.architecture);
        }
        let recipe = recipe_for_repo(&entry.id);
        let proj = d.projector.as_ref().map(|p| p.size).unwrap_or(0);
        for v in &mut d.variants {
            if let Some(r) = recipe {
                let sizes: Vec<u64> = d.parts.iter().map(|p| p.file.size).collect();
                v.compat = Some(rate_precision(evaluate_media(r, v.size.unwrap_or(0), &sizes, true, true, m), v.bits.unwrap_or(4.9)));
                continue;
            }
            let bits = v.bits.or_else(|| Some(v.size.filter(|_| v.size_exact)? as f64 * 8.0 / v.params.or(entry.params)? as f64)).unwrap_or(4.9);
            v.compat = Some(rate_precision(evaluate(
                &ModelNeeds {
                    file_size: v.size.map(|s| s + proj),
                    size_exact: v.size_exact,
                    params: v.params.or(entry.params),
                    active_params: entry.active_params,
                    context: ctx,
                    max_context: entry.context_length,
                    kv_per_token: d.header.as_ref().and_then(|h| h.kv_bytes_per_token()),
                    needs_download: true,
                },
                m,
            ), bits));
        }
        let recommended = best_index(d.variants.iter().map(|v| (v.bits.unwrap_or(4.9), v.params.unwrap_or(0), v.compat.as_ref().unwrap())), entry.source == "ollama").map(|i| d.variants[i].id.clone());
        Ok(ModelDetail { entry, variants: d.variants, projector: d.projector, parts: d.parts, header: d.header, summary: d.summary, recommended, fetched_at: at })
    }

    async fn fetch_detail(&self, e: &ModelEntry) -> Result<CachedDetail> {
        if e.source == "ollama" {
            if e.cloud {
                return Ok(CachedDetail { variants: vec![], projector: None, parts: vec![], header: None, summary: Some(e.description.clone()) });
            }
            let mut tags = self.ollama.tags(&e.id).await?;
            tags.truncate(48);
            let sizes: Vec<Option<u64>> = stream::iter(tags.clone())
                .map(|t| async move { self.ollama.manifest(&format!("{}:{t}", e.id)).await.map(|m| m.size).ok() })
                .buffered(8)
                .collect()
                .await;
            let mut variants: Vec<Variant> = tags.iter().zip(sizes).map(|(t, s)| ollama::variant(t, s, e.params)).collect();
            variants.sort_by_key(|v| v.size.unwrap_or(u64::MAX));
            return Ok(CachedDetail { variants, projector: None, parts: vec![], header: None, summary: Some(e.description.clone()) });
        }
        let (files, summary) = tokio::join!(self.hf.files(&e.id), self.hf.summary(&e.id));
        let files = files?;
        if let Some(r) = recipe_for_repo(&e.id) {
            let variants = hf::variants(&files).0.into_iter().filter(|v| !r.parts.iter().any(|p| v.files.iter().any(|f| f.path == p.path))).collect();
            let mut parts = vec![];
            for p in r.parts {
                let there = if p.repo == e.id { files.clone() } else { self.hf.files(p.repo).await? };
                let file = there.into_iter().find(|f| f.path == p.path).ok_or_else(|| Error::NotFound(format!("{} no longer offers a file this model needs.", p.repo)))?;
                parts.push(PartFile { role: p.role.into(), repo: p.repo.into(), file });
            }
            return Ok(CachedDetail { variants, projector: None, parts, header: None, summary: summary.ok().flatten() });
        }
        let (variants, projector) = hf::variants(&files);
        let header = match variants.first().and_then(|v| v.files.first()) {
            Some(f) if !e.gated => self.hf.header(&e.id, &f.path).await.map_err(|x| tracing::info!("no remote header for {}: {x}", e.id)).ok(),
            _ => None,
        };
        Ok(CachedDetail { variants, projector, parts: vec![], header, summary: summary.ok().flatten() })
    }
}

pub fn popularity(e: &ModelEntry) -> f64 {
    let d = e.downloads.unwrap_or(0) as f64;
    (if e.source == "ollama" { d / 24.0 } else { d } + 1.0).log10()
}

pub const LOW_BITS: f64 = 3.9;

fn rate_precision(mut c: Compat, bits: f64) -> Compat {
    if bits < LOW_BITS && c.level > Level::NotRecommended {
        c.level = match c.level { Level::Excellent => Level::Good, Level::Good => Level::Limited, _ => Level::NotRecommended };
        c.reasons.push(crate::compat::Reason { tone: "warn", text: format!("Heavily compressed, to about {bits:.0} bits per number. Results are noticeably weaker than from a 4-bit version.") });
    }
    c
}

fn best_index<'a>(it: impl Iterator<Item = (f64, u64, &'a Compat)>, by_params: bool) -> Option<usize> {
    it.enumerate()
        .filter(|(_, (_, _, c))| c.level != Level::Unknown)
        .max_by(|(_, (ab, ap, a)), (_, (bb, bp, b))| {
            let rank = |l: Level| if by_params && l == Level::Good { Level::Excellent } else { l };
            let taste = |b: f64| if (3.9..=6.8).contains(&b) { b } else if b < 3.9 { b - 10.0 } else { 3.5 - b / 10.0 };
            let (ra, rb) = (rank(a.level), rank(b.level));
            let ord = ra.cmp(&rb);
            if ra <= Level::Limited && rb <= Level::Limited {
                return ord.then((*ab >= 3.9).cmp(&(*bb >= 3.9))).then(b.total.cmp(&a.total));
            }
            ord.then(if by_params { ap.cmp(bp) } else { std::cmp::Ordering::Equal }).then(taste(*ab).total_cmp(&taste(*bb)))
        })
        .map(|(i, _)| i)
}

pub fn pick(e: &ModelEntry, m: &Machine, ctx: u32, quant_filter: Option<&str>) -> Option<Pick> {
    if e.cloud || e.runtimes.is_empty() {
        return None;
    }
    let recipe = recipe_for_repo(&e.id);
    let mut opts: Vec<(String, f64, Option<u64>)> = if e.source == "ollama" {
        e.quants.iter().map(|s| (s.clone(), 4.89, quant::params_from_name(s))).collect()
    } else {
        e.quants.iter().filter(|q| quant_filter.is_none_or(|f| f == q.as_str())).filter_map(|q| Some((q.clone(), quant::bits(q)?, e.params))).collect()
    };
    if opts.is_empty() {
        opts.push(("Standard".into(), 4.89, e.params));
    }
    let evald: Vec<(String, f64, Option<u64>, Option<u64>, Compat)> = opts
        .into_iter()
        .map(|(l, b, p)| {
            if let Some(r) = recipe {
                let main = r.main_size(b);
                let sizes: Vec<u64> = r.parts.iter().map(|p| p.size).collect();
                let c = rate_precision(evaluate_media(r, main, &sizes, false, true, m), b);
                return (l, b, Some(r.params), Some(main + r.parts_size()), c);
            }
            let size = p.map(|p| (p as f64 * b / 8.0) as u64);
            let c = evaluate(&ModelNeeds { file_size: size, params: p, active_params: e.active_params, context: ctx, max_context: e.context_length, needs_download: true, ..Default::default() }, m);
            let c = rate_precision(c, b);
            (l, b, p, size, c)
        })
        .collect();
    let i = best_index(evald.iter().map(|x| (x.1, x.2.unwrap_or(0), &x.4)), e.source == "ollama").unwrap_or(0);
    evald.into_iter().nth(i).map(|(label, _, params, size, compat)| Pick { label, size, params, compat })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::events::NullSink;

    pub fn machine() -> Machine {
        Machine { vram_total: 12 << 30, vram_usable: 11 << 30, gpu_name: Some("T".into()), gpu_count: 1, ram_total: 32 << 30, ram_usable: 29 << 30, ram_available: 20 << 30, avx2: true, disk_free: Some(500 << 30) }
    }
    pub fn entry(id: &str, p: f64, dl: u64, cat: &str) -> ModelEntry {
        ModelEntry {
            key: format!("hf:{id}"), source: "huggingface".into(), id: id.into(), name: id.into(), params: Some((p * 1e9) as u64), downloads: Some(dl), categories: vec![cat.into()], format: "gguf".into(),
            runtimes: vec!["llamacpp".into()], family: classify::family_key(id), quants: ["Q2_K", "Q4_K_M", "Q6_K", "Q8_0", "F16"].map(String::from).to_vec(), license: Some("mit".into()), license_class: LicenseClass::OpenSource,
            updated_at: Some("2026-01-01T00:00:00Z".into()), ..Default::default()
        }
    }
    pub fn cat() -> Catalog {
        let c = Catalog::new(Arc::new(Db::open_in_memory().unwrap()), Net::new(false).unwrap(), Events(Arc::new(NullSink)), Endpoints::default()).unwrap();
        c.upsert(vec![entry("a/Small-3B-GGUF", 3.0, 100, "chat"), entry("b/Small-3B-GGUF", 3.0, 900, "chat"), entry("a/Coder-14B-GGUF", 14.0, 500, "coding"), entry("a/Huge-400B-GGUF", 400.0, 9000, "chat"),
            ModelEntry { cloud: true, runtimes: vec![], family: "x".into(), ..entry("a/Hosted", 1.0, 1, "chat") }]).unwrap();
        c
    }
    fn ids(c: &Catalog, q: Query) -> Vec<String> {
        c.query(&Query { page_size: 24, ..q }, &machine(), 4096).items.into_iter().map(|c| c.entry.id).collect()
    }

    #[test]
    fn filters_sorting_and_duplicates() {
        let c = cat();
        assert_eq!(ids(&c, Query { sort: "popular".into(), ..Default::default() })[0], "a/Huge-400B-GGUF");
        let rec = ids(&c, Query::default());
        assert_eq!(rec[0], "b/Small-3B-GGUF", "best fit first; the more downloaded duplicate is kept");
        assert!(!rec.contains(&"a/Small-3B-GGUF".to_string()));
        assert_eq!(ids(&c, Query { show_duplicates: true, text: "small".into(), ..Default::default() }).len(), 2);
        assert_eq!(ids(&c, Query { category: Some("coding".into()), ..Default::default() }), ["a/Coder-14B-GGUF"]);
        assert!(!ids(&c, Query { level: Some(Level::Good), ..Default::default() }).contains(&"a/Huge-400B-GGUF".to_string()));
        assert!(!ids(&c, Query { free_only: true, ..Default::default() }).contains(&"a/Hosted".to_string()));
        assert_eq!(ids(&c, Query { fits: Some("cpu".into()), ..Default::default() }), ["b/Small-3B-GGUF"]);
        assert_eq!(ids(&c, Query { sort: "smallest".into(), runnable_only: true, ..Default::default() })[0], "b/Small-3B-GGUF");
        assert!(ids(&c, Query { quant: Some("IQ1_S".into()), ..Default::default() }).is_empty());
    }

    #[test]
    fn paging_is_stable_and_bounded() {
        let c = cat();
        let q = |page| c.query(&Query { page, page_size: 2, ..Default::default() }, &machine(), 4096);
        assert_eq!((q(0).pages, q(0).items.len(), q(1).items.len()), (2, 2, 2));
        assert_eq!(q(99).page, 1);
    }

    #[test]
    fn picks_sensible_quant() {
        let p = pick(&entry("a/x-3B", 3.0, 1, "chat"), &machine(), 4096, None).unwrap();
        assert_eq!(p.label, "Q6_K");
        assert_eq!(pick(&entry("a/x-14B", 14.0, 1, "chat"), &machine(), 4096, None).unwrap().label, "Q4_K_M");
        assert_eq!(pick(&entry("a/x-400B", 400.0, 1, "chat"), &machine(), 4096, None).unwrap().compat.level, Level::NotRecommended);
    }

    #[test]
    fn survives_restart() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let mk = || Catalog::new(db.clone(), Net::new(false).unwrap(), Events(Arc::new(NullSink)), Endpoints::default()).unwrap();
        mk().upsert(vec![entry("unsloth/Muse-b", 1.0, 1, "chat")]).unwrap();
        assert_eq!(mk().len(), 1);
        mk().upsert(vec![entry("unsloth/Muse-b", 1.0, 2, "chat")]).unwrap();
        assert_eq!((mk().len(), mk().get("hf:unsloth/Muse-b").unwrap().downloads), (1, Some(2)));
    }
}
