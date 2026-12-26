// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{app::{is_newer, VERSION}, error::*, events::Events, net::{read_capped, Net}, runtime::install};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub const REPO: &str = "repositories/1512445376";
pub const FILE: &str = "Fluffin-setup.exe";
const LARGEST: u64 = 300 << 20;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: Option<String>,
    pub newer: bool,
    pub url: Option<String>,
    pub notes: String,
    pub size: Option<u64>,
}

pub struct Offer {
    pub info: UpdateInfo,
    asset: Option<install::Asset>,
}

pub async fn look(net: &Net, github: &str) -> Result<Offer> {
    let mut info = UpdateInfo { current: VERSION.into(), ..Default::default() };
    let r = match net.get_retry(&format!("{github}/{REPO}/releases/latest")).await {
        Err(Error::Http { status: 404, .. }) => return Ok(Offer { info, asset: None }),
        r => r?,
    };
    let v: serde_json::Value = serde_json::from_slice(&read_capped(r, 4 << 20).await?)?;
    info.latest = v["tag_name"].as_str().map(|t| t.trim_start_matches('v').to_string());
    info.newer = info.latest.as_deref().is_some_and(|l| is_newer(l, VERSION));
    info.url = v["html_url"].as_str().filter(|x| x.starts_with("https://github.com/")).map(String::from);
    info.notes = v["body"].as_str().unwrap_or_default().chars().take(4000).collect();
    let asset = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == FILE).and_then(|a| read_asset(a, github));
    info.size = asset.as_ref().map(|a| a.size);
    Ok(Offer { info, asset })
}

fn read_asset(a: &serde_json::Value, github: &str) -> Option<install::Asset> {
    let url = a["browser_download_url"].as_str()?;
    let own = if github == "https://api.github.com" { url.strip_prefix("https://github.com/").and_then(|p| p.split_once('/')).is_some_and(|(_, p)| p.starts_with("fluffin-releases/releases/download/")) } else { url.starts_with(&format!("{github}/")) };
    let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    let size = a["size"].as_u64().filter(|s| (1..=LARGEST).contains(s))?;
    (own && sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())).then(|| install::Asset { name: FILE.into(), url: url.into(), size, sha256 })
}

pub async fn download(net: &Net, ev: &Events, github: &str, dir: &Path, cancel: &CancellationToken) -> Result<PathBuf> {
    let o = look(net, github).await?;
    if !o.info.newer {
        return Err(Error::Invalid("This is already the latest version.".into()));
    }
    let a = o.asset.ok_or_else(|| Error::NotFound("The new version has no installer that can be checked. Get it from its web page.".into()))?;
    crate::downloads::check_space(dir, a.size * 4)?;
    clean(dir);
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!("{FILE}.part"));
    let r = install::fetch(net, &a, &part, cancel, &mut |done| ev.emit("update:progress", &Progress { done, total: a.size })).await;
    if let Err(e) = r {
        clean(dir);
        return Err(e);
    }
    let file = dir.join(FILE);
    std::fs::rename(&part, &file)?;
    Ok(file)
}

pub fn clean(dir: &Path) {
    for f in [FILE.to_string(), format!("{FILE}.part")] {
        let _ = std::fs::remove_file(dir.join(f));
    }
}

#[derive(Serialize)]
struct Progress {
    done: u64,
    total: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_checked_files_from_our_own_project_are_used() {
        let api = "https://api.github.com";
        let a = |url: &str, digest: serde_json::Value, size: u64| read_asset(&serde_json::json!({"name": FILE, "browser_download_url": url, "digest": digest, "size": size}), api);
        let (good, sha) = (format!("https://github.com/owner/fluffin-releases/releases/download/v2/{FILE}"), serde_json::json!(format!("sha256:{}", "a".repeat(64))));
        assert!(a(&good, sha.clone(), 9).is_some());
        assert!(a("https://github.com/someone/else/releases/download/v2/x.exe", sha.clone(), 9).is_none());
        assert!(a(&good, serde_json::Value::Null, 9).is_none() && a(&good, "sha256:zz".into(), 9).is_none());
        assert!(a(&good, sha, LARGEST + 1).is_none());
    }
}
