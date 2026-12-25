//! Optional, user-confirmed installation of the official llama.cpp build from its GitHub
//! releases. The archive must match the SHA-256 GitHub publishes, or nothing is unpacked.
use crate::{error::*, events::Events, hardware::HardwareReport, net::*, util::human_bytes};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub const REPO: &str = "ggml-org/llama.cpp";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    pub id: String,
    pub label: String,
    pub why: String,
    pub recommended: bool,
    pub size: u64,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub version: String,
    pub page: String,
    pub folder: String,
    pub builds: Vec<Build>,
}

pub fn plan_from_release(v: &Value, h: &HardwareReport, dir: &Path) -> Result<Plan> {
    let tag = v["tag_name"].as_str().filter(|t| t.len() < 40 && !t.is_empty() && !t.starts_with('.') && t.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))).ok_or_else(|| Error::Invalid("The llama.cpp release list could not be read.".into()))?;
    let arch = if h.cpu.arch == "aarch64" { "arm64" } else { "x64" };
    let assets: Vec<Asset> = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Asset {
                name: a["name"].as_str()?.into(),
                url: a["browser_download_url"].as_str().filter(|u| u.starts_with(&format!("https://github.com/{REPO}/releases/download/")))?.into(),
                size: a["size"].as_u64()?,
                sha256: a["digest"].as_str()?.strip_prefix("sha256:").filter(|d| d.len() == 64)?.to_lowercase(),
            })
        })
        .collect();
    let find = |kind: &str| assets.iter().filter(|a| a.name.starts_with("llama-") && a.name.contains(&format!("-bin-win-{kind}")) && a.name.ends_with(&format!("{arch}.zip"))).max_by(|a, b| a.name.cmp(&b.name)).cloned();
    let gpu = !h.accelerators().is_empty();
    let nv = h.accelerators().first().is_some_and(|g| g.vendor == "NVIDIA") && h.cuda_version.is_some();
    let mut builds = vec![];
    let mut add = |id: &str, label: &str, why: &str, rec: bool, a: Vec<Asset>| builds.push(Build { id: id.into(), label: label.into(), why: why.into(), recommended: rec, size: a.iter().map(|x| x.size).sum(), assets: a });
    if let Some(a) = find("vulkan") {
        add("vulkan", "GPU (Vulkan)", "Small download that works with NVIDIA, AMD and Intel graphics.", gpu, vec![a]);
    }
    if let Some(a) = find("cuda").filter(|_| nv) {
        // The matching runtime libraries ship as a second archive named after the CUDA version.
        let ver = a.name.split("-win-").nth(1).unwrap_or("").to_string();
        if let Some(rt) = assets.iter().find(|r| r.name.starts_with("cudart-") && r.name.ends_with(&ver)).cloned() {
            add("cuda", "NVIDIA (CUDA)", "Usually the fastest on NVIDIA cards. Much larger download.", false, vec![a, rt]);
        }
    }
    if let Some(a) = find("cpu") {
        add("cpu", "Processor only", "For computers without a separate graphics card.", !gpu, vec![a]);
    }
    if builds.is_empty() {
        return Err(Error::NotFound("The latest llama.cpp release has no verifiable Windows build. Try again later or choose a llama-server program yourself.".into()));
    }
    if !builds.iter().any(|b| b.recommended) {
        builds[0].recommended = true;
    }
    Ok(Plan { version: tag.into(), page: format!("https://github.com/{REPO}/releases/tag/{tag}"), folder: dir.join(tag).to_string_lossy().into(), builds })
}

pub async fn plan(net: &Net, h: &HardwareReport, dir: &Path) -> Result<Plan> {
    let r = net.get_retry(&format!("https://api.github.com/repos/{REPO}/releases/latest")).await?;
    plan_from_release(&serde_json::from_slice(&read_capped(r, 8 << 20).await?)?, h, dir)
}

#[derive(Serialize)]
struct Progress {
    done: u64,
    total: u64,
    step: &'static str,
}

/// Download, verify, unpack into a fresh folder and only then make it visible.
pub async fn install(net: &Net, ev: &Events, version: &str, b: &Build, dir: &Path, cancel: &CancellationToken) -> Result<PathBuf> {
    crate::downloads::check_space(dir, b.size * 4)?;
    std::fs::create_dir_all(dir)?;
    let staging = dir.join(format!(".staging-{}", crate::util::new_id()));
    std::fs::create_dir_all(&staging)?;
    let r = fetch_and_unpack(net, ev, b, &staging, cancel).await;
    let out = r.and_then(|()| {
        let name = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
        if find_file(&staging, name, 3).is_none() {
            return Err(Error::Invalid("The archive does not contain llama-server.".into()));
        }
        let dest = dir.join(format!("{version}-{}", b.id));
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| Error::Invalid(format!("Unload the current model first, then try again ({e}).")))?;
        }
        std::fs::rename(&staging, &dest)?;
        find_file(&dest, name, 3).ok_or_else(|| Error::Invalid("The archive does not contain llama-server.".into()))
    });
    let _ = std::fs::remove_dir_all(&staging);
    out
}

async fn fetch_and_unpack(net: &Net, ev: &Events, b: &Build, staging: &Path, cancel: &CancellationToken) -> Result<()> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let mut done = 0u64;
    let mut at = std::time::Instant::now();
    for a in &b.assets {
        let zip = staging.join("download.zip");
        let resp = send(net.get(&a.url)?).await?;
        let host = resp.url().host_str().unwrap_or("github.com").to_string();
        let mut f = tokio::fs::File::create(&zip).await?;
        let mut h = Sha256::new();
        let mut s = resp.bytes_stream();
        let mut got = 0u64;
        while let Some(c) = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), c = s.next() => c } {
            let c = c.map_err(|e| net_err(&host, e))?;
            got += c.len() as u64;
            if got > a.size {
                return Err(Error::Checksum(a.name.clone()));
            }
            h.update(&c);
            f.write_all(&c).await?;
            if at.elapsed().as_millis() > 200 {
                at = std::time::Instant::now();
                ev.emit("runtime:install", &Progress { done: done + got, total: b.size, step: "download" });
            }
        }
        f.flush().await?;
        drop(f);
        if hex::encode(h.finalize()) != a.sha256 {
            return Err(Error::Checksum(a.name.clone()));
        }
        done += got;
        ev.emit("runtime:install", &Progress { done, total: b.size, step: "unpack" });
        let (z, d) = (zip.clone(), staging.to_path_buf());
        tokio::task::spawn_blocking(move || unzip(&z, &d)).await.map_err(|e| Error::Runtime(e.to_string()))??;
        std::fs::remove_file(&zip)?;
    }
    Ok(())
}

/// Extract regular files only, refusing paths that leave the folder and archives that inflate absurdly.
pub fn unzip(zip: &Path, dest: &Path) -> Result<()> {
    let bad = |e: zip::result::ZipError| Error::Invalid(format!("The archive is damaged: {e}"));
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip)?).map_err(bad)?;
    let mut total = 0u64;
    const CAP: u64 = 6 << 30;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(bad)?;
        let name = f.enclosed_name().ok_or_else(|| Error::Invalid("The archive contains an unsafe path.".into()))?;
        if f.is_symlink() {
            return Err(Error::Invalid("The archive contains a link, which is not allowed.".into()));
        }
        let p = dest.join(name);
        if f.is_dir() {
            std::fs::create_dir_all(&p)?;
            continue;
        }
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut out = std::fs::File::create(&p)?;
        total += std::io::copy(&mut std::io::Read::take(&mut f, CAP - total + 1), &mut out)?;
        if total > CAP {
            return Err(Error::Invalid(format!("The archive unpacks to more than {}.", human_bytes(CAP))));
        }
    }
    Ok(())
}

fn find_file(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
    let p = dir.join(name);
    if p.is_file() {
        return Some(p);
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find_file(&e.path(), name, depth - 1))
}

/// Most recently installed managed build.
pub fn newest(dir: &Path, exe: &str) -> Option<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir() && !e.file_name().to_string_lossy().starts_with('.')).collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    v.iter().find_map(|e| find_file(&e.path(), exe, 3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::*;
    use serde_json::json;
    use std::io::Write;

    fn release() -> Value {
        let a = |n: &str, d: bool| json!({"name": n, "size": 10, "browser_download_url": format!("https://github.com/{REPO}/releases/download/b1/{n}"), "digest": if d { json!(format!("sha256:{}", "a".repeat(64))) } else { json!(null) }});
        json!({"tag_name":"b1","assets":[a("llama-b1-bin-win-cpu-x64.zip",true),a("llama-b1-bin-win-cpu-arm64.zip",true),a("llama-b1-bin-win-vulkan-x64.zip",true),a("llama-b1-bin-win-cuda-12.4-x64.zip",true),a("cudart-llama-bin-win-cuda-12.4-x64.zip",true),a("llama-b1-bin-ubuntu-x64.zip",true)]})
    }
    fn hw(v: &str) -> HardwareReport {
        HardwareReport { cpu: Cpu { arch: "x86_64".into(), ..Default::default() }, cuda_version: (v == "NVIDIA").then(|| "12.8".into()), gpus: if v.is_empty() { vec![] } else { vec![Gpu { vendor: v.into(), kind: "discrete".into(), vram_total: Some(8 << 30), ..Default::default() }] }, ..Default::default() }
    }
    #[test]
    fn chooses_builds_for_hardware() {
        let ids = |h| plan_from_release(&release(), &h, Path::new("/x")).unwrap().builds.into_iter().map(|b| (b.id, b.recommended, b.assets.len())).collect::<Vec<_>>();
        assert_eq!(ids(hw("")), [("vulkan".into(), false, 1), ("cpu".into(), true, 1)]);
        assert_eq!(ids(hw("NVIDIA")), [("vulkan".into(), true, 1), ("cuda".into(), false, 2), ("cpu".into(), false, 1)]);
        assert_eq!(ids(hw("AMD"))[0], ("vulkan".into(), true, 1));
    }
    #[test]
    fn refuses_unverifiable_or_foreign_assets() {
        let mut r = release();
        for a in r["assets"].as_array_mut().unwrap() {
            a["digest"] = Value::Null;
        }
        assert!(plan_from_release(&r, &hw(""), Path::new("/x")).is_err());
        let mut r = release();
        for a in r["assets"].as_array_mut().unwrap() {
            a["browser_download_url"] = json!("https://evil.com/llama.zip");
        }
        assert!(plan_from_release(&r, &hw(""), Path::new("/x")).is_err());
        assert!(plan_from_release(&json!({"tag_name":"../../x","assets":[]}), &hw(""), Path::new("/x")).is_err());
    }
    #[test]
    fn zip_slip_is_blocked() {
        let d = tempfile::tempdir().unwrap();
        let mk = |n: &str| {
            let p = d.path().join("t.zip");
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
            p
        };
        let out = d.path().join("out");
        std::fs::create_dir(&out).unwrap();
        assert!(unzip(&mk("../evil.txt"), &out).is_err());
        assert!(!d.path().join("evil.txt").exists());
        unzip(&mk("bin/llama-server"), &out).unwrap();
        assert!(find_file(&out, "llama-server", 3).is_some());
    }
}
