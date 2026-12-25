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
    plan_at(net, &format!("https://api.github.com/repos/{REPO}/releases"), h, dir).await
}

/// A numbered release (v1.2.0) holds no programs, only a note naming the build (b1234) that does.
/// Follow the note; without one, take the newest release that has a Windows build.
async fn plan_at(net: &Net, api: &str, h: &HardwareReport, dir: &Path) -> Result<Plan> {
    let json = |url: String| async move { Ok::<Value, Error>(serde_json::from_slice(&read_capped(net.get_retry(&url).await?, 32 << 20).await?)?) };
    let latest = json(format!("{api}/latest")).await?;
    let none = match plan_from_release(&latest, h, dir) {
        Err(e @ Error::NotFound(_)) => e,
        r => return r,
    };
    let note = latest["assets"].as_array().into_iter().flatten().find(|a| a["name"] == "nightly-tag.txt").and_then(|a| a["browser_download_url"].as_str());
    if let Some(url) = note {
        let tag = async {
            let text = String::from_utf8_lossy(&read_capped(net.get_retry(url).await?, 1024).await?).trim().to_string();
            let ok = text.strip_prefix('b').is_some_and(|n| !n.is_empty() && n.len() < 10 && n.bytes().all(|c| c.is_ascii_digit()));
            if ok { Ok(text) } else { Err(Error::Invalid("The llama.cpp build note could not be read.".into())) }
        };
        let found = match tag.await {
            Ok(t) => json(format!("{api}/tags/{t}")).await.and_then(|v| plan_from_release(&v, h, dir)),
            Err(e) => Err(e),
        };
        match found {
            Ok(p) => return Ok(p),
            Err(e) => tracing::warn!("the build named by the latest llama.cpp release cannot be used: {e}"),
        }
    }
    let list = json(format!("{api}?per_page=30")).await?;
    list.as_array().into_iter().flatten().filter(|r| r["draft"] != true).find_map(|r| plan_from_release(r, h, dir).ok()).ok_or(none)
}

#[derive(Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub step: &'static str,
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

/// Microsoft's own installer for the Visual C++ runtime. A Windows computer that never
/// had a program needing it lacks it, and llama.cpp then cannot start.
#[cfg(windows)]
pub mod vc {
    use super::*;
    use crate::{hardware::windows::vc_runtime, util::quiet_command};
    use std::time::Duration;

    const URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

    pub fn missing() -> bool {
        let sys = std::env::var_os("SystemRoot").map(|r| Path::new(&r).join("System32"));
        vc_runtime().is_none() && !sys.is_some_and(|s| ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"].iter().all(|f| s.join(f).is_file()))
    }

    /// Download the installer and accept it only with a valid signature from Microsoft.
    pub async fn fetch(net: &Net, dir: &Path) -> Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let file = dir.join(format!("vc_redist-{}.exe", crate::util::new_id()));
        let r = async {
            std::fs::write(&file, read_capped(net.get_retry(URL).await?, 64 << 20).await?)?;
            // The path travels as a variable, so nothing in it can be read as a command.
            let script = "$s = Get-AuthenticodeSignature -LiteralPath $env:MUSE_FILE; $s.Status; $s.SignerCertificate.Subject";
            let out = quiet_command(powershell()).args(["-NoProfile", "-NonInteractive", "-Command", script]).env("MUSE_FILE", &file).env_remove("PSModulePath").output().await?;
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            if signed_by_microsoft(&text) { Ok(()) } else { Err(Error::Invalid(format!("The Visual C++ runtime was not signed by Microsoft, so it was not run ({}).", text.trim()))) }
        }
        .await;
        if r.is_err() {
            let _ = std::fs::remove_file(&file);
        }
        r.map(|()| file)
    }

    /// Windows itself asks for permission before this changes the system.
    pub async fn install(net: &Net, dir: &Path) -> Result<()> {
        let file = fetch(net, dir).await?;
        let status = tokio::time::timeout(Duration::from_secs(600), quiet_command(&file).args(["/install", "/passive", "/norestart"]).status()).await;
        let _ = std::fs::remove_file(&file);
        match status.map_err(|_| Error::Runtime("The Visual C++ runtime installer did not finish.".into()))??.code() {
            // Done, a newer version is present, or done with a restart due later.
            Some(0 | 1638 | 3010) => Ok(()),
            Some(1602 | 1223) => Err(Error::Invalid("The Visual C++ runtime was not installed because permission was refused. llama.cpp needs it to start.".into())),
            c => Err(Error::Runtime(format!("The Visual C++ runtime could not be installed (code {}).", c.unwrap_or(-1)))),
        }
    }

    fn powershell() -> PathBuf {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn signed_by_microsoft(out: &str) -> bool {
    let mut l = out.lines().map(str::trim).filter(|l| !l.is_empty());
    l.next() == Some("Valid") && l.next().is_some_and(|s| s.split(", ").any(|p| p == "O=Microsoft Corporation"))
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
    /// A tiny web server: path to answer, anything else is 404.
    async fn serve(pages: Vec<(&'static str, String)>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let pages: Vec<_> = pages.into_iter().map(|(p, b)| (p, b.replace("BASE", &base))).collect();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = l.accept().await {
                let mut b = [0u8; 4096];
                let n = s.read(&mut b).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&b[..n]).split(' ').nth(1).unwrap_or("").to_string();
                let (code, body) = pages.iter().find(|(p, _)| *p == path).map_or(("404 Not Found", "{}"), |(_, b)| ("200 OK", b.as_str()));
                let _ = s.write_all(format!("HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            }
        });
        base
    }
    #[tokio::test]
    async fn a_numbered_release_leads_to_the_build_it_names() {
        let net = Net::new(true).unwrap();
        let stable = json!({"tag_name": "v1.2.0", "assets": [{"name": "nightly-tag.txt", "size": 6, "browser_download_url": "BASE/note"}]}).to_string();
        let go = |pages| async { plan_at(&net, &serve(pages).await, &hw("AMD"), Path::new("/x")).await };
        let p = go(vec![("/latest", stable.clone()), ("/note", "b1\n".into()), ("/tags/b1", release().to_string())]).await.unwrap();
        assert_eq!((p.version.as_str(), p.builds[0].id.as_str()), ("b1", "vulkan"));
        // A note that is missing or is not a build name is ignored, and the list is searched instead.
        let list = json!([{"tag_name": "v1.2.0", "assets": []}, release()]).to_string();
        for note in ["../../evil", ""] {
            let p = go(vec![("/latest", stable.clone()), ("/note", note.into()), ("/?per_page=30", list.clone())]).await.unwrap();
            assert_eq!(p.version, "b1");
        }
        assert!(matches!(go(vec![("/latest", stable), ("/?per_page=30", "[]".into())]).await, Err(Error::NotFound(_))));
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
    fn only_microsofts_signature_counts() {
        assert!(signed_by_microsoft("Valid\r\nCN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US\r\n"));
        assert!(!signed_by_microsoft("NotSigned\r\n"));
        assert!(!signed_by_microsoft("HashMismatch\r\nCN=Microsoft Corporation, O=Microsoft Corporation, C=US\r\n"));
        assert!(!signed_by_microsoft("Valid\r\nCN=O=Microsoft Corporation Fake, O=Someone, C=US\r\n"));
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
