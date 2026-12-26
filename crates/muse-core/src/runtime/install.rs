// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{error::*, events::Events, hardware::HardwareReport, net::*, util::human_bytes};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub const REPO: &str = "ggml-org/llama.cpp";

pub struct Program {
    pub id: &'static str,
    pub name: &'static str,
    pub repo: &'static str,
    pub asset: &'static str,
    pub exe: &'static str,
    pub folder: &'static str,
    pub simple: bool,
}
pub const LLAMA: Program = Program { id: "llamacpp", name: "llama.cpp", repo: REPO, asset: "llama-", exe: "llama-server", folder: "llama.cpp", simple: false };
pub const PICTURES: Program = Program { id: "sdcpp", name: "stable-diffusion.cpp", repo: "leejet/stable-diffusion.cpp", asset: "sd-", exe: "sd-cli", folder: "stable-diffusion.cpp", simple: false };
pub const HEARING: Program = Program { id: "whisper", name: "whisper.cpp", repo: "ggml-org/whisper.cpp", asset: "whisper-bin-", exe: "whisper-server", folder: "whisper.cpp", simple: true };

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

pub fn plan_from_release(prog: &Program, v: &Value, h: &HardwareReport, dir: &Path) -> Result<Plan> {
    let repo = prog.repo;
    let tag = v["tag_name"].as_str().filter(|t| t.len() < 40 && !t.is_empty() && !t.starts_with('.') && t.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))).ok_or_else(|| Error::Invalid(format!("The {} release list could not be read.", prog.name)))?;
    let arch = if h.cpu.arch == "aarch64" { "arm64" } else { "x64" };
    let assets: Vec<Asset> = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Asset {
                name: a["name"].as_str()?.into(),
                url: a["browser_download_url"].as_str().filter(|u| u.starts_with(&format!("https://github.com/{repo}/releases/download/")))?.into(),
                size: a["size"].as_u64()?,
                sha256: a["digest"].as_str()?.strip_prefix("sha256:").filter(|d| d.len() == 64)?.to_lowercase(),
            })
        })
        .collect();
    let find = |kind: &str| assets.iter().filter(|a| a.name.starts_with(prog.asset) && a.name.contains(&format!("-bin-win-{kind}")) && a.name.ends_with(&format!("{arch}.zip"))).max_by(|a, b| a.name.cmp(&b.name)).cloned();
    let gpu = !h.accelerators().is_empty();
    let nv = h.accelerators().first().is_some_and(|g| g.vendor == "NVIDIA") && h.cuda_version.is_some();
    let mut builds = vec![];
    let mut add = |id: &str, label: &str, why: &str, rec: bool, a: Vec<Asset>| builds.push(Build { id: id.into(), label: label.into(), why: why.into(), recommended: rec, size: a.iter().map(|x| x.size).sum(), assets: a });
    if prog.simple {
        if let Some(a) = assets.iter().find(|a| a.name == format!("{}{arch}.zip", prog.asset)).cloned() {
            add("cpu", "Processor", "Small and quick enough for speech.", true, vec![a]);
        }
    }
    if let Some(a) = find("vulkan") {
        add("vulkan", "GPU (Vulkan)", "Small download that works with NVIDIA, AMD and Intel graphics.", gpu, vec![a]);
    }
    if let Some(a) = find("cuda").filter(|_| nv) {
        let ver = a.name.split("-win-").nth(1).unwrap_or("").to_string();
        if let Some(rt) = assets.iter().find(|r| r.name.starts_with("cudart-") && (r.name.ends_with(&ver) || ver.starts_with("cuda12-") && r.name.contains("-cu12-"))).cloned() {
            add("cuda", "NVIDIA (CUDA)", "Usually the fastest on NVIDIA cards. Much larger download.", false, vec![a, rt]);
        }
    }
    if let Some(a) = find("cpu") {
        add("cpu", "Processor only", "For computers without a separate graphics card.", !gpu, vec![a]);
    }
    if builds.is_empty() {
        return Err(Error::NotFound(format!("The latest {} release has no verifiable Windows build. Try again later.", prog.name)));
    }
    if !builds.iter().any(|b| b.recommended) {
        builds[0].recommended = true;
    }
    Ok(Plan { version: tag.into(), page: format!("https://github.com/{repo}/releases/tag/{tag}"), folder: dir.join(tag).to_string_lossy().into(), builds })
}

pub async fn plan(prog: &Program, net: &Net, h: &HardwareReport, dir: &Path) -> Result<Plan> {
    plan_at(prog, net, &format!("https://api.github.com/repos/{}/releases", prog.repo), h, dir).await
}

async fn plan_at(prog: &Program, net: &Net, api: &str, h: &HardwareReport, dir: &Path) -> Result<Plan> {
    let list: Value = serde_json::from_slice(&read_capped(net.get_retry(&format!("{api}?per_page=30")).await?, 32 << 20).await?)?;
    let none = Error::NotFound(format!("No recent {} release has a verifiable Windows build. Try again later.", prog.name));
    list.as_array().into_iter().flatten().filter(|r| r["draft"] != true).find_map(|r| plan_from_release(prog, r, h, dir).ok()).ok_or(none)
}

pub const MIN_BUILD: u32 = 13550;

pub fn parse_folder(name: &str) -> Option<(u32, &str)> {
    let (n, kind) = name.strip_prefix('b')?.split_once('-')?;
    Some((n.parse().ok()?, kind))
}

#[derive(Serialize)]
pub struct Progress {
    pub id: &'static str,
    pub done: u64,
    pub total: u64,
    pub step: &'static str,
}

pub async fn install(prog: &Program, net: &Net, ev: &Events, version: &str, b: &Build, dir: &Path, cancel: &CancellationToken) -> Result<PathBuf> {
    crate::downloads::check_space(dir, b.size * 4)?;
    std::fs::create_dir_all(dir)?;
    let staging = dir.join(format!(".staging-{}", crate::util::new_id()));
    std::fs::create_dir_all(&staging)?;
    let r = fetch_and_unpack(prog.id, net, ev, b, &staging, cancel).await;
    let out = r.and_then(|()| {
        let name = &if cfg!(windows) { format!("{}.exe", prog.exe) } else { prog.exe.to_string() };
        if find_file(&staging, name, 3).is_none() {
            return Err(Error::Invalid(format!("The archive does not contain {}.", prog.exe)));
        }
        let dest = dir.join(format!("{version}-{}", b.id));
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| Error::Invalid(format!("Unload the current model first, then try again ({e}).")))?;
        }
        std::fs::rename(&staging, &dest)?;
        find_file(&dest, name, 3).ok_or_else(|| Error::Invalid(format!("The archive does not contain {}.", prog.exe)))
    });
    let _ = std::fs::remove_dir_all(&staging);
    out
}

pub async fn fetch(net: &Net, a: &Asset, to: &Path, cancel: &CancellationToken, on: &mut (dyn FnMut(u64) + Send)) -> Result<()> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let mut at = std::time::Instant::now();
    let resp = send(net.get(&a.url)?).await?;
    let host = resp.url().host_str().unwrap_or("github.com").to_string();
    let mut f = tokio::fs::File::create(to).await?;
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
            on(got);
        }
    }
    f.flush().await?;
    f.sync_all().await?;
    drop(f);
    if hex::encode(h.finalize()) != a.sha256 {
        return Err(Error::Checksum(a.name.clone()));
    }
    on(got);
    Ok(())
}

async fn fetch_and_unpack(id: &'static str, net: &Net, ev: &Events, b: &Build, staging: &Path, cancel: &CancellationToken) -> Result<()> {
    let mut done = 0u64;
    for a in &b.assets {
        let zip = staging.join("download.zip");
        fetch(net, a, &zip, cancel, &mut |got| ev.emit("runtime:install", &Progress { id, done: done + got, total: b.size, step: "download" })).await?;
        done += a.size;
        ev.emit("runtime:install", &Progress { id, done, total: b.size, step: "unpack" });
        let (z, d) = (zip.clone(), staging.to_path_buf());
        tokio::task::spawn_blocking(move || unzip(&z, &d)).await.map_err(|e| Error::Runtime(e.to_string()))??;
        std::fs::remove_file(&zip)?;
    }
    Ok(())
}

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

    pub async fn fetch(net: &Net, dir: &Path) -> Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let file = dir.join(format!("vc_redist-{}.exe", crate::util::new_id()));
        let r = async {
            std::fs::write(&file, read_capped(net.get_retry(URL).await?, 64 << 20).await?)?;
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

    pub async fn install(net: &Net, dir: &Path) -> Result<()> {
        let file = fetch(net, dir).await?;
        let status = tokio::time::timeout(Duration::from_secs(600), quiet_command(&file).args(["/install", "/passive", "/norestart"]).status()).await;
        let _ = std::fs::remove_file(&file);
        match status.map_err(|_| Error::Runtime("The Visual C++ runtime installer did not finish.".into()))??.code() {
            Some(0 | 1638 | 3010) => Ok(()),
            Some(1602 | 1223) => Err(Error::Invalid("The Visual C++ runtime was not installed because permission was refused. Fluffin needs it to run models.".into())),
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

pub fn find_file(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
    let p = dir.join(name);
    if p.is_file() {
        return Some(p);
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find_file(&e.path(), name, depth - 1))
}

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
    async fn takes_the_newest_release_that_has_programs() {
        let net = Net::new(true).unwrap();
        let go = |list: Value| { let net = &net; async move { plan_at(&LLAMA, net, &serve(vec![("/?per_page=30", list.to_string())]).await, &hw("AMD"), Path::new("/x")).await } };
        let mut draft = release();
        (draft["draft"], draft["tag_name"]) = (json!(true), json!("b3"));
        let mut old = release();
        old["tag_name"] = json!("b0");
        let p = go(json!([{"tag_name": "v1.2.0", "assets": [{"name": "nightly-tag.txt", "size": 6, "browser_download_url": "x"}]}, draft, release(), old])).await.unwrap();
        assert_eq!((p.version.as_str(), p.builds[0].id.as_str()), ("b1", "vulkan"));
        assert!(matches!(go(json!([])).await, Err(Error::NotFound(_))));
    }
    #[test]
    fn reads_build_folders() {
        assert_eq!(parse_folder("b13368-vulkan"), Some((13368, "vulkan")));
        assert_eq!((parse_folder("models"), parse_folder("bx-cpu"), parse_folder(".staging-1")), (None, None, None));
    }
    #[test]
    fn chooses_builds_for_hardware() {
        let ids = |h| plan_from_release(&LLAMA, &release(), &h, Path::new("/x")).unwrap().builds.into_iter().map(|b| (b.id, b.recommended, b.assets.len())).collect::<Vec<_>>();
        assert_eq!(ids(hw("")), [("vulkan".into(), false, 1), ("cpu".into(), true, 1)]);
        assert_eq!(ids(hw("NVIDIA")), [("vulkan".into(), true, 1), ("cuda".into(), false, 2), ("cpu".into(), false, 1)]);
        assert_eq!(ids(hw("AMD"))[0], ("vulkan".into(), true, 1));
    }
    #[test]
    fn finds_the_other_programs() {
        let a = |p: &Program, n: &str| json!({"name": n, "size": 10, "browser_download_url": format!("https://github.com/{}/releases/download/t/{n}", p.repo), "digest": format!("sha256:{}", "a".repeat(64))});
        let sd = json!({"tag_name":"master-6446e84","assets":(["sd-master-6446e84-bin-win-cpu-x64.zip","sd-master-6446e84-bin-win-vulkan-x64.zip","sd-master-6446e84-bin-win-cuda12-x64.zip","cudart-sd-bin-win-cu12-x64.zip","sd-master-6446e84-bin-win-rocm-7.1-x64.zip"].map(|n| a(&PICTURES, n)))});
        let p = plan_from_release(&PICTURES, &sd, &hw("NVIDIA"), Path::new("/x")).unwrap();
        assert_eq!(p.builds.iter().map(|b| (b.id.as_str(), b.assets.len(), b.recommended)).collect::<Vec<_>>(), [("vulkan", 1, true), ("cuda", 2, false), ("cpu", 1, false)]);
        let w = json!({"tag_name":"v1.9.6","assets":(["whisper-bin-Win32.zip","whisper-bin-x64.zip","whisper-blas-bin-x64.zip","whisper-cublas-12.4.0-bin-x64.zip"].map(|n| a(&HEARING, n)))});
        let p = plan_from_release(&HEARING, &w, &hw("NVIDIA"), Path::new("/x")).unwrap();
        assert_eq!((p.builds.len(), p.builds[0].assets[0].name.as_str()), (1, "whisper-bin-x64.zip"));
    }
    #[test]
    fn refuses_unverifiable_or_foreign_assets() {
        let mut r = release();
        for a in r["assets"].as_array_mut().unwrap() {
            a["digest"] = Value::Null;
        }
        assert!(plan_from_release(&LLAMA, &r, &hw(""), Path::new("/x")).is_err());
        let mut r = release();
        for a in r["assets"].as_array_mut().unwrap() {
            a["browser_download_url"] = json!("https://evil.com/llama.zip");
        }
        assert!(plan_from_release(&LLAMA, &r, &hw(""), Path::new("/x")).is_err());
        assert!(plan_from_release(&LLAMA, &json!({"tag_name":"../../x","assets":[]}), &hw(""), Path::new("/x")).is_err());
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
