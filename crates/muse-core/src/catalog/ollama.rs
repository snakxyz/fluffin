//! Ollama model library. Ollama has no documented catalogue API, so the public library
//! page is read for discovery; sizes and digests come from its registry protocol.
//! If the page layout changes, parsing yields nothing and the app reports it instead of
//! showing wrong data.
use super::{classify, quant, ModelEntry, Page, Variant};
use crate::{error::*, net::*};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub struct OllamaLibrary {
    pub net: Net,
    pub site: String,
    pub registry: String,
}

pub fn valid_name(s: &str) -> bool {
    let (n, t) = s.split_once(':').unwrap_or((s, "latest"));
    let ok = |p: &str| !p.is_empty() && p.len() <= 128 && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let parts: Vec<_> = n.split('/').collect();
    parts.len() <= 3 && parts.iter().all(|p| ok(p)) && ok(t)
}

impl OllamaLibrary {
    /// Every model in the library, on one page.
    pub fn library_url(&self) -> String {
        format!("{}/library", self.site)
    }
    pub fn search_url(&self, q: &str) -> String {
        let mut u = url::Url::parse(&format!("{}/search", self.site)).expect("static base url");
        u.query_pairs_mut().append_pair("q", q);
        u.into()
    }

    pub async fn page(&self, url: &str) -> Result<Page> {
        let body = read_capped(self.net.get_retry(url).await?, 16 << 20).await?;
        let html = String::from_utf8_lossy(&body);
        let items = parse_library(&html, &self.site);
        if items.is_empty() && !html.contains("No models found") {
            return Err(Error::Invalid("The Ollama library page has changed and could not be read.".into()));
        }
        Ok(Page { items, next: None })
    }

    pub async fn tags(&self, name: &str) -> Result<Vec<String>> {
        if !valid_name(name) {
            return Err(Error::Invalid("That is not a valid Ollama model name.".into()));
        }
        let path = if name.contains('/') { name.to_string() } else { format!("library/{name}") };
        let b = read_capped(self.net.get_retry(&format!("{}/{path}/tags", self.site)).await?, 16 << 20).await?;
        Ok(parse_tags(&String::from_utf8_lossy(&b), &path))
    }

    /// (download size, manifest digest, layers of interest) from the registry.
    pub async fn manifest(&self, name: &str) -> Result<Manifest> {
        if !valid_name(name) {
            return Err(Error::Invalid("That is not a valid Ollama model name.".into()));
        }
        let (n, t) = name.split_once(':').unwrap_or((name, "latest"));
        let path = if n.contains('/') { n.to_string() } else { format!("library/{n}") };
        let url = format!("{}/v2/{path}/manifests/{t}", self.registry);
        let rb = self.net.get(&url)?.header("Accept", "application/vnd.docker.distribution.manifest.v2+json").timeout(std::time::Duration::from_secs(20));
        parse_manifest(&read_capped(send(rb).await?, 1 << 20).await?)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub size: u64,
    pub digest: String,
    pub vision: bool,
}

pub fn parse_manifest(b: &[u8]) -> Result<Manifest> {
    let v: Value = serde_json::from_slice(b)?;
    let layers = v["layers"].as_array().ok_or_else(|| Error::Invalid("The Ollama registry sent an unexpected answer.".into()))?;
    Ok(Manifest {
        size: layers.iter().filter_map(|l| l["size"].as_u64()).sum::<u64>() + v["config"]["size"].as_u64().unwrap_or(0),
        digest: hex::encode(Sha256::digest(b)),
        vision: layers.iter().any(|l| l["mediaType"].as_str().is_some_and(|m| m.ends_with("image.projector"))),
    })
}

fn text(s: &str) -> String {
    let t = Regex::new(r"<[^>]*>").unwrap().replace_all(s, " ").to_string();
    t.replace("&#39;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse_count(s: &str) -> Option<u64> {
    let s = s.trim().replace(',', "");
    let (n, m) = match s.chars().last()? {
        'K' => (&s[..s.len() - 1], 1e3),
        'M' => (&s[..s.len() - 1], 1e6),
        'B' => (&s[..s.len() - 1], 1e9),
        _ => (s.as_str(), 1.0),
    };
    n.trim().parse::<f64>().ok().map(|n| (n * m) as u64)
}

/// "3 weeks ago" -> an ISO date, precise only to the unit given.
fn relative_date(s: &str, now: chrono::DateTime<chrono::Utc>) -> Option<String> {
    let s = s.to_lowercase();
    if s == "yesterday" {
        return Some((now - chrono::Duration::days(1)).to_rfc3339());
    }
    let mut w = s.split_whitespace();
    let n = match w.next()? { "a" | "an" => 1, x => x.parse::<i64>().ok()? };
    let days = match w.next()?.trim_end_matches('s') { "minute" | "hour" => 0, "day" => 1, "week" => 7, "month" => 30, "year" => 365, _ => return None };
    Some((now - chrono::Duration::days(n.checked_mul(days)?.min(20_000))).to_rfc3339())
}

const ABILITIES: &[&str] = &["tools", "vision", "thinking", "embedding", "audio", "cloud"];

pub fn parse_library(html: &str, site: &str) -> Vec<ModelEntry> {
    let href = Regex::new(r#"<a href="/(library/)?([A-Za-z0-9._/-]+)""#).unwrap();
    let span = Regex::new(r"(?s)<span\b[^>]*>([^<]*)</span>").unwrap();
    let size = Regex::new(r"^(?:e?\d+(?:\.\d+)?|\d+x\d+(?:\.\d+)?)[mbt]$").unwrap();
    let date = Regex::new(r#"title="([A-Z][a-z]{2} \d{1,2}, \d{4} \d{1,2}:\d{2} [AP]M) UTC""#).unwrap();
    let desc = Regex::new(r#"(?s)<p class="[^"]*break-words[^"]*"[^>]*>(.*?)</p>"#).unwrap();
    let now = chrono::Utc::now();
    html.split("<li")
        .skip(1)
                .filter_map(|b| {
            let c = href.captures(b)?;
            let id = c[2].to_string();
            if !valid_name(&id) {
                return None;
            }
            // Read by meaning rather than by styling: labels are sizes, known abilities, or
            // numbers next to the words "Pulls" and "Updated".
            let labels: Vec<String> = span.captures_iter(b).map(|c| text(&c[1].replace("&nbsp;", " "))).filter(|s| !s.is_empty()).collect();
            let pulls = labels.windows(2).find(|w| w[1] == "Pulls").and_then(|w| parse_count(&w[0]))?;
            let updated = date
                .captures(b)
                .and_then(|c| chrono::NaiveDateTime::parse_from_str(&c[1], "%b %d, %Y %I:%M %p").ok())
                .map(|d| d.and_utc().to_rfc3339())
                .or_else(|| labels.windows(2).find(|w| w[0] == "Updated").and_then(|w| relative_date(&w[1], now)));
            let caps: Vec<String> = labels.iter().map(|l| l.to_lowercase()).filter(|l| ABILITIES.contains(&l.as_str())).collect();
            // Sizes are lower case, unlike counts such as "32.2M".
            let sizes: Vec<String> = labels.iter().filter(|l| size.is_match(l)).cloned().collect();
            let has = |c: &str| caps.iter().any(|x| x == c);
            // Cloud-only models list no local sizes.
            let cloud = has("cloud") && sizes.is_empty();
            let params = sizes.iter().filter_map(|s| quant::params_from_name(s)).min();
            let mut tags = caps.clone();
            tags.retain(|t| t != "tools");
            let task = if has("embedding") { Some("feature-extraction") } else if has("vision") { Some("image-text-to-text") } else { None };
            let mut categories = classify::categories(task, &tags, &id);
            if has("thinking") && !categories.iter().any(|c| c == "reasoning") {
                categories.push("reasoning".into());
            }
            Some(ModelEntry {
                key: format!("ollama:{id}"),
                source: "ollama".into(),
                name: id.clone(),
                creator: if let Some((u, _)) = id.split_once('/') { u.into() } else { "Ollama library".into() },
                description: desc.captures(b).map(|c| text(&c[1])).filter(|s| !s.is_empty()).unwrap_or_else(|| "The publisher has not described this model.".into()),
                params,
                active_params: None,
                license_class: classify::LicenseClass::Unknown,
                downloads: Some(pulls),
                updated_at: updated,
                runtimes: if cloud || has("embedding") { vec![] } else { vec!["ollama".into()] },
                categories,
                capabilities: caps.into_iter().filter(|c| c != "cloud").collect(),
                format: "ollama".into(),
                family: format!("ollama-{id}"),
                url: format!("{site}/{}{id}", c.get(1).map(|m| m.as_str()).unwrap_or("")),
                cloud,
                quants: sizes,
                id,
                ..Default::default()
            })
        })
        .collect()
}

pub fn parse_tags(html: &str, path: &str) -> Vec<String> {
    let re = Regex::new(&format!(r#"href="/{}:([A-Za-z0-9._-]+)""#, regex::escape(path))).unwrap();
    let mut out: Vec<String> = vec![];
    for c in re.captures_iter(html) {
        let t = c[1].to_string();
        if !out.contains(&t) && !t.ends_with("-cloud") && t != "cloud" {
            out.push(t);
        }
    }
    out
}

pub fn variant(tag: &str, size: Option<u64>, base_params: Option<u64>) -> Variant {
    let q = quant::from_filename(tag);
    let params = quant::params_from_name(tag).or(base_params);
    // Library defaults without a quantisation in the tag are normally Q4_K_M; say it is an estimate.
    let est = params.and_then(|p| quant::estimate_size(p, q.as_deref().unwrap_or("Q4_K_M")));
    Variant { id: tag.into(), label: tag.into(), bits: q.as_deref().and_then(quant::bits), quant: q, size: size.or(est), size_exact: size.is_some(), files: vec![], params, compat: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Cut down from the real page (December 2026).
    const PAGE: &str = r#"<html><ul><li class="nav"><a href="/blog">Blog</a></li><li  class="flex"> <a href="/library/gemma4" class="group"><div title="gemma4"><h2><span class="truncate">gemma4</span></h2>
      <p class="max-w-lg break-words text-md">Frontier-level performance at each size &amp; more.</p></div>
      <span  class="bg-indigo-50">vision</span><span  class="bg-cyan-50">cloud</span><span  class="x">e2b</span><span  class="x">31b</span>
      <span class="flex items-center"><svg></svg><span >32.2M</span><span class="hidden">&nbsp;Pulls</span></span><span class="flex"><span >51</span><span>&nbsp;Tags</span></span>
      <span class="flex" title="Oct 12, 2026 10:18 PM UTC"><span class="hidden">Updated&nbsp;</span><span >2 months ago</span></span></a></li>
      <li><a href="/library/big-cloud"><p class="break-words">Hosted.</p><span class="c">cloud</span><span >12.1K</span><span>&nbsp;Pulls</span></a></li></ul>"#;

    #[test]
    fn library_page() {
        let m = parse_library(PAGE, "https://ollama.com");
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].id.as_str(), m[0].downloads, m[0].cloud), ("gemma4", Some(32_200_000), false));
        assert_eq!(m[0].quants, ["e2b", "31b"]);
        assert_eq!(m[0].categories, ["vision", "chat"]);
        assert!(m[0].description.ends_with("size & more."));
        assert!(m[0].updated_at.as_deref().unwrap().starts_with("2026-10-12T22:18"));
        assert_eq!(m[0].capabilities, ["vision"]);
        assert!(m[1].cloud && m[1].runtimes.is_empty());
        assert!(parse_library("<html>redesigned</html>", "x").is_empty());
    }
    #[test]
    fn tags_and_manifest() {
        let t = parse_tags(r#"<a href="/library/gemma3:4b"></a><a href="/library/gemma3:4b"></a><a href="/library/gemma3:4b-it-q8_0"></a><a href="/library/gemma3:27b-cloud"></a><a href="/library/other:1b">"#, "library/gemma3");
        assert_eq!(t, ["4b", "4b-it-q8_0"]);
        let v = variant("4b-it-q8_0", None, None);
        assert_eq!((v.quant.as_deref(), v.params, v.size_exact), (Some("Q8_0"), Some(4_000_000_000), false));
        let m = parse_manifest(br#"{"config":{"size":10},"layers":[{"mediaType":"application/vnd.ollama.image.model","size":100},{"mediaType":"application/vnd.ollama.image.projector","size":5}]}"#).unwrap();
        assert_eq!((m.size, m.vision, m.digest.len()), (115, true, 64));
        assert!(parse_manifest(b"{}").is_err());
    }
    #[test]
    fn names() {
        for ok in ["llama3.2:1b", "user/model:tag", "hf.co/a/b:Q4_K_M"] { assert!(valid_name(ok), "{ok}"); }
        for bad in ["../x", "a b", "a:b:c", "", "a/b/c/d", "a;rm"] { assert!(!valid_name(bad), "{bad}"); }
    }
}
