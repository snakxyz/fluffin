// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use muse_core::{app::*, catalog::*, chat::*, downloads::*, events::*, runtime::*, settings::*};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{atomic::*, Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct World {
    file: Vec<u8>,
    published_sha: String,
    cuts: Mutex<Vec<usize>>,
    ranges: Mutex<Vec<String>>,
    slow: AtomicBool,
    listing_hits: AtomicUsize,
    fail_listing: AtomicBool,
    bodies: Mutex<Vec<(String, Value)>>,
    base: Mutex<String>,
    release: Mutex<Value>,
    web_down: AtomicBool,
}

fn gguf_file() -> Vec<u8> {
    let mut b = b"GGUF".to_vec();
    let s = |b: &mut Vec<u8>, t: &str| {
        b.extend((t.len() as u64).to_le_bytes());
        b.extend(t.as_bytes());
    };
    b.extend(3u32.to_le_bytes());
    b.extend(0u64.to_le_bytes());
    b.extend(1u64.to_le_bytes());
    s(&mut b, "general.architecture");
    b.extend(8u32.to_le_bytes());
    s(&mut b, "llama");
    b.extend((0..3_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8));
    b
}

async fn serve(w: Arc<World>) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let (mut c, _) = l.accept().await.unwrap();
            let w = w.clone();
            tokio::spawn(async move {
                let mut buf = vec![];
                let mut t = [0u8; 65536];
                let head_end = loop {
                    let n = c.read(&mut t).await.unwrap_or(0);
                    if n == 0 { return; }
                    buf.extend(&t[..n]);
                    if let Some(i) = buf.windows(4).position(|x| x == b"\r\n\r\n") { break i + 4; }
                };
                let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                let hdr = |k: &str| head.lines().find_map(|l| l.to_lowercase().strip_prefix(&format!("{k}: ")).map(String::from));
                let len: usize = hdr("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
                while buf.len() < head_end + len {
                    let n = c.read(&mut t).await.unwrap_or(0);
                    if n == 0 { return; }
                    buf.extend(&t[..n]);
                }
                let body: Value = serde_json::from_slice(&buf[head_end..]).unwrap_or(Value::Null);
                let mut rl = head.lines().next().unwrap().split(' ');
                let (method, path) = (rl.next().unwrap().to_string(), rl.next().unwrap().to_string());
                w.bodies.lock().unwrap().push((path.clone(), body.clone()));
                route(&w, &method, &path, hdr("range"), body, &mut c).await;
                let _ = c.shutdown().await;
            });
        }
    });
    base
}

async fn reply(c: &mut tokio::net::TcpStream, status: &str, extra: &str, body: &[u8]) {
    let _ = c.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n", body.len()).as_bytes()).await;
    let _ = c.write_all(body).await;
}

async fn route(w: &World, method: &str, path: &str, range: Option<String>, body: Value, c: &mut tokio::net::TcpStream) {
    let ok = |v: Value| v.to_string().into_bytes();
    let model = |id: &str| json!({"id": id, "tags": ["gguf", "license:mit"], "pipeline_tag": "text-generation", "downloads": 5000, "gguf": {"total": 1_000_000_000u64, "architecture": "llama", "context_length": 8192}, "siblings": [{"rfilename": "m-Q4_K_M.gguf"}]});
    if path.starts_with("/api/models?") {
        w.listing_hits.fetch_add(1, Ordering::SeqCst);
        if w.fail_listing.load(Ordering::SeqCst) {
            return reply(c, "404 Not Found", "", b"{\"error\":\"gone\"}").await;
        }
        return reply(c, "200 OK", "", &ok(json!([model("unsloth/Muse-First-1B-GGUF"), model("unsloth/Other-1B-GGUF"), model("someone/Muse-First-1B-GGUF"), {"bad": 1}]))).await;
    }
    if path.contains("/tree/main") {
        return reply(c, "200 OK", "", &ok(json!([
            {"type": "file", "path": "m-Q4_K_M.gguf", "size": w.file.len(), "lfs": {"oid": w.published_sha, "size": w.file.len()}},
            {"type": "file", "path": "../evil-Q8_0.gguf", "size": 5}]))).await;
    }
    if path.ends_with("README.md") {
        return reply(c, "200 OK", "", b"# T\n\nThis is a tiny model used to check that downloads behave properly.\n").await;
    }
    if path.contains("/resolve/main/") {
        w.ranges.lock().unwrap().push(range.clone().unwrap_or_default());
        let from: usize = range.as_ref().and_then(|r| r.strip_prefix("bytes=")?.split('-').next()?.parse().ok()).unwrap_or(0);
        let to: usize = range.as_ref().and_then(|r| r.split('-').nth(1)?.parse::<usize>().ok()).map(|t| t + 1).unwrap_or(w.file.len()).min(w.file.len());
        let part = &w.file[from..to];
        let (st, ex) = if range.is_some() { ("206 Partial Content", format!("Content-Range: bytes {from}-{}/{}\r\n", to - 1, w.file.len())) } else { ("200 OK", String::new()) };
        let _ = c.write_all(format!("HTTP/1.1 {st}\r\nContent-Length: {}\r\nConnection: close\r\n{ex}\r\n", part.len()).as_bytes()).await;
        let probe = range.as_deref() == Some("bytes=0-524287");
        let cut = if probe { None } else { w.cuts.lock().unwrap().pop() };
        let part = &part[..cut.unwrap_or(part.len()).min(part.len())];
        for ch in part.chunks(100_000) {
            if c.write_all(ch).await.is_err() { return; }
            if w.slow.load(Ordering::SeqCst) && !probe { tokio::time::sleep(Duration::from_millis(100)).await; }
        }
        return;
    }
    if path.starts_with("/html/?q=") {
        if w.web_down.load(Ordering::SeqCst) {
            return reply(c, "200 OK", "", b"<html>are you a robot</html>").await;
        }
        return reply(c, "200 OK", "", br#"<a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fbridge.example%2F">Bridge <b>facts</b></a><a class="result__snippet" href="x">It opened in 1932.</a>"#).await;
    }
    if path.starts_with("/en/w/api.php") {
        if w.web_down.load(Ordering::SeqCst) {
            return reply(c, "403 Forbidden", "", b"").await;
        }
        return reply(c, "200 OK", "", &ok(json!({"query": {"pages": [{"index": 1, "title": "Bridge", "fullurl": "https://en.wikipedia.org/wiki/Bridge", "extract": "A bridge spans an obstacle."}]}}))).await;
    }
    if path == "/repos/Fluffin/fluffin-releases/releases/latest" {
        let v = w.release.lock().unwrap().clone();
        return if v.is_null() { reply(c, "404 Not Found", "", b"{}").await } else { reply(c, "200 OK", "", &ok(v)).await };
    }
    if path == "/setup.exe" {
        return reply(c, "200 OK", "", b"new version").await;
    }
    match (method, path) {
        (_, "/api/version") => reply(c, "200 OK", "", b"{\"version\":\"9.9.9\"}").await,
        (_, "/api/tags") => reply(c, "200 OK", "", &ok(json!({"models": [{"name": "tiny:1b", "size": 7, "digest": "d", "details": {"family": "llama", "families": ["llama"]}}]}))).await,
        (_, "/api/ps") => reply(c, "200 OK", "", b"{\"models\":[]}").await,
        (_, "/api/show") => reply(c, "200 OK", "", &ok(json!({"capabilities": ["completion"], "model_info": {"llama.context_length": 4096}}))).await,
        (_, "/api/generate") => reply(c, "200 OK", "", b"{\"done\":true}").await,
        (_, "/api/chat") => {
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").await;
            let last = body["messages"].as_array().and_then(|m| m.last()).map(|m| m["content"].to_string()).unwrap_or_default();
            if last.contains("crash") {
                let _ = c.write_all(b"{\"message\":{\"content\":\"par\"},\"done\":false}\n{\"error\":\"model runner has unexpectedly stopped\"}\n").await;
                return;
            }
            let n = if last.contains("long") { 200 } else { 3 };
            for i in 0..n {
                let l = format!("{{\"message\":{{\"content\":\"é{i} \"}},\"done\":false}}\n").into_bytes();
                let cut = l.iter().position(|b| *b == 0xC3).unwrap() + 1;
                if c.write_all(&l[..cut]).await.is_err() { return; }
                let _ = c.flush().await;
                tokio::time::sleep(Duration::from_millis(10)).await;
                if c.write_all(&l[cut..]).await.is_err() { return; }
            }
            let _ = c.write_all(b"{\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":11,\"eval_count\":30,\"eval_duration\":2000000000,\"prompt_eval_duration\":100000000}\n").await;
        }
        ("GET", "/v1/models") => reply(c, "200 OK", "", &ok(json!({"data": [{"id": "lm-model"}]}))).await,
        (_, "/apply-template") => {
            let plain = body["messages"].to_string().contains("ordinary");
            let end = "<|start|>user<|message|>Hello<|eot|><|start|>assistant";
            reply(c, "200 OK", "", &ok(json!({"prompt": if plain { "<|im_start|>assistant\n".to_string() } else { format!("# Valid recipients: \"self\", \"user\".{end}") }}))).await
        }
        (_, "/completion") => {
            let s = "data: {\"content\":\"Hello \",\"stop\":false}\n\ndata: {\"content\":\"you!\",\"stop\":false}\n\ndata: {\"content\":\"\",\"stop\":true,\"stop_type\":\"word\",\"tokens_evaluated\":9,\"timings\":{\"predicted_per_second\":20.0,\"predicted_n\":3,\"predicted_ms\":150.0}}\n\n";
            reply(c, "200 OK", "Content-Type: text/event-stream\r\n", s.as_bytes()).await
        }
        (_, "/v1/chat/completions") if body["messages"].to_string().contains("thinks too long") => {
            reply(c, "200 OK", "Content-Type: text/event-stream\r\n", b"data: {\"error\":{\"code\":500,\"message\":\"The model produced output that does not match the expected peg-native format\"}}\n\n").await
        }
        (_, "/v1/chat/completions") => {
            let s = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hm\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2},\"timings\":{\"predicted_per_second\":42.0,\"predicted_ms\":47.0,\"predicted_n\":2,\"prompt_n\":3,\"prompt_ms\":5.0}}\n\ndata: [DONE]\n\n";
            reply(c, "200 OK", "Content-Type: text/event-stream\r\n", s.as_bytes()).await
        }
        _ => reply(c, "404 Not Found", "", b"").await,
    }
}

#[derive(Default)]
struct Rec(Mutex<Vec<(String, Value)>>);
impl EventSink for Rec {
    fn emit(&self, e: &str, v: Value) {
        self.0.lock().unwrap().push((e.into(), v));
    }
}

struct Env {
    w: Arc<World>,
    m: Arc<Muse>,
    ev: Arc<Rec>,
    dir: tempfile::TempDir,
    base: String,
}

fn open(dir: &std::path::Path, base: &str, ev: Arc<Rec>) -> Arc<Muse> {
    let e = Endpoints { hf: base.into(), ollama_site: format!("{base}/no-such-site"), ollama_registry: base.into(), github: base.into(), web: format!("{base}/html/"), wiki: format!("{base}/{{lang}}") };
    Muse::new(Paths { data: dir.join("data"), default_models: dir.join("models") }, ev, e, true).unwrap()
}

async fn env(f: impl FnOnce(&mut World)) -> Env {
    let file = gguf_file();
    let mut w = World { published_sha: hex::encode(Sha256::digest(&file)), file, ..Default::default() };
    f(&mut w);
    let w = Arc::new(w);
    let base = serve(w.clone()).await;
    *w.base.lock().unwrap() = base.clone();
    let (dir, ev) = (tempfile::tempdir().unwrap(), Arc::new(Rec::default()));
    let m = open(dir.path(), &base, ev.clone());
    let s = Settings { ollama_url: base.clone(), lmstudio_url: base.clone(), ..m.settings.read().clone() };
    m.set_settings(s).unwrap();
    Env { w, m, ev, dir, base }
}

const KEY: &str = "hf:unsloth/Muse-First-1B-GGUF";
const VAR: &str = "m-Q4_K_M.gguf";

async fn start(e: &Env) -> Job {
    e.m.scan(Duration::ZERO).await.unwrap();
    e.m.catalog.refresh(0).await.unwrap();
    let p = e.m.plan_download(KEY, VAR, None).await.unwrap();
    assert!(p.blocked.is_none() && p.verifiable, "{p:?}");
    e.m.start_download(KEY, VAR, p.size.unwrap()).await.unwrap()
}

async fn wait(m: &Muse, id: &str, want: State) -> Job {
    for _ in 0..600 {
        let j = m.downloads.list().into_iter().find(|j| j.id == id).unwrap();
        if j.state == want {
            return j;
        }
        assert!(!(j.state == State::Failed && want != State::Failed), "failed: {:?}", j.error);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never reached {want:?}: {:?}", m.downloads.list());
}

#[tokio::test(flavor = "multi_thread")]
async fn catalogue_refresh_pages_and_caches() {
    let e = env(|_| {}).await;
    let s = e.m.catalog.refresh(24).await.unwrap();
    assert_eq!(s.models, 3, "malformed entries are skipped, duplicates merged");
    assert_eq!(s.sources[0].ok, Some(true));
    assert_eq!(s.sources[1].ok, Some(false), "a broken registry is reported, not hidden");
    let hits = e.w.listing_hits.load(Ordering::SeqCst);
    e.m.catalog.refresh(24).await.unwrap();
    assert_eq!(e.w.listing_hits.load(Ordering::SeqCst), hits, "fresh data is not fetched again");
    e.w.fail_listing.store(true, Ordering::SeqCst);
    let s = e.m.catalog.refresh(0).await.unwrap();
    assert_eq!((s.models, s.sources[0].ok), (3, Some(false)), "cached models survive an outage");
}

#[tokio::test(flavor = "multi_thread")]
async fn download_survives_cut_connections() {
    let e = env(|w| w.cuts = Mutex::new(vec![1_200_000, 700_000])).await;
    let j = start(&e).await;
    let j = wait(&e.m, &j.id, State::Completed).await;
    assert!(j.verified && j.downloaded == j.total);
    let r = e.w.ranges.lock().unwrap().clone();
    assert!(r.iter().any(|x| x.starts_with("bytes=700000-")), "resumed instead of restarting: {r:?}");
    let models = e.m.local_models().await.models;
    let m = models.iter().find(|m| m.runtime == "llamacpp").unwrap();
    assert_eq!(std::fs::read(m.path.as_ref().unwrap()).unwrap(), e.w.file);
    assert!(e.m.plan_download(KEY, VAR, None).await.unwrap().installed);
    assert_eq!(e.m.remove_model(&m.reference).await.unwrap(), e.w.file.len() as u64);
    assert!(!e.dir.path().join("models/org").exists());
}

fn big(w: &mut World) {
    let filler: Vec<u8> = (0..60_000_000u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    w.file.extend(filler);
    w.published_sha = hex::encode(Sha256::digest(&w.file));
}

#[tokio::test(flavor = "multi_thread")]
async fn big_files_use_several_connections() {
    let e = env(|w| {
        big(w);
        w.cuts = Mutex::new(vec![2_000_000, 900_000]);
    }).await;
    let j = start(&e).await;
    wait(&e.m, &j.id, State::Completed).await;
    let r = e.w.ranges.lock().unwrap().clone();
    let starts: std::collections::HashSet<_> = r.iter().filter(|x| x.as_str() != "bytes=0-524287").map(|x| x.split('-').next().unwrap().to_string()).collect();
    assert!(starts.len() >= 4, "{r:?}");
    let model = e.dir.path().join("models/unsloth/Muse-First-1B-GGUF").join(VAR);
    assert!(std::fs::read(&model).unwrap() == e.w.file);
    assert!(!model.with_extension("gguf.part.map").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn several_connections_pause_and_resume() {
    let e = env(|w| {
        big(w);
        w.slow = AtomicBool::new(true);
    }).await;
    let j = start(&e).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    e.m.downloads.pause(&j.id).unwrap();
    let have = wait(&e.m, &j.id, State::Paused).await.downloaded;
    assert!(have > 1_000_000 && have < j.total, "{have}");
    let m = open(e.dir.path(), &e.base, e.ev.clone());
    assert_eq!(m.downloads.list()[0].downloaded, have, "what was saved is known after a restart");
    e.w.slow.store(false, Ordering::SeqCst);
    m.downloads.resume(&j.id).unwrap();
    wait(&m, &j.id, State::Completed).await;
    assert!(std::fs::read(e.dir.path().join("models/unsloth/Muse-First-1B-GGUF").join(VAR)).unwrap() == e.w.file);
}

#[tokio::test(flavor = "multi_thread")]
async fn corrupted_download_is_rejected() {
    let e = env(|w| w.published_sha = "0".repeat(64)).await;
    let j = start(&e).await;
    let j = wait(&e.m, &j.id, State::Failed).await;
    assert!(j.error.unwrap().contains("Checksum"));
    assert!(e.m.local_models().await.models.iter().all(|m| m.runtime != "llamacpp"));
    assert!(!e.dir.path().join("models/unsloth/Muse-First-1B-GGUF").join(format!("{VAR}.part")).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn pause_restart_resume_and_cancel() {
    let e = env(|w| w.slow = AtomicBool::new(true)).await;
    let j = start(&e).await;
    assert!(e.m.start_download(KEY, VAR, j.total).await.is_err(), "no duplicate downloads");
    tokio::time::sleep(Duration::from_millis(900)).await;
    e.m.downloads.pause(&j.id).unwrap();
    let p = wait(&e.m, &j.id, State::Paused).await;
    assert!(p.downloaded > 0 && p.downloaded < p.total);
    let tmp = e.dir.path().join("models/unsloth/Muse-First-1B-GGUF").join(format!("{VAR}.part"));
    assert!(tmp.exists());
    e.m.shutdown();
    let m2 = open(e.dir.path(), &e.base, e.ev.clone());
    let j2 = m2.downloads.list().pop().unwrap();
    assert_eq!((j2.state, j2.downloaded), (State::Paused, std::fs::metadata(&tmp).unwrap().len()));
    e.w.slow.store(false, Ordering::SeqCst);
    m2.downloads.resume(&j.id).unwrap();
    wait(&m2, &j.id, State::Completed).await;
    let id = m2.local_models().await.models.into_iter().find(|m| m.runtime == "llamacpp").unwrap().reference;
    m2.remove_model(&id).await.unwrap();
    e.w.slow.store(true, Ordering::SeqCst);
    let j = m2.start_download(KEY, VAR, j.total).await.unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    m2.downloads.cancel(&j.id).unwrap();
    wait(&m2, &j.id, State::Cancelled).await;
    assert!(!tmp.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_right_after_a_pause_is_not_lost() {
    let e = env(|w| w.slow = AtomicBool::new(true)).await;
    let mut j = start(&e).await;
    for _ in 0..12 {
        tokio::time::sleep(Duration::from_millis(60)).await;
        e.m.downloads.pause(&j.id).unwrap();
        while e.m.downloads.list().iter().any(|x| x.id == j.id && x.state != State::Paused) {
            std::hint::spin_loop();
        }
        e.m.downloads.cancel(&j.id).unwrap();
        wait(&e.m, &j.id, State::Cancelled).await;
        j = e.m.start_download(KEY, VAR, j.total).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_reports_files_it_cannot_delete() {
    let e = env(|w| w.slow = AtomicBool::new(true)).await;
    let j = start(&e).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    e.m.downloads.pause(&j.id).unwrap();
    wait(&e.m, &j.id, State::Paused).await;
    let tmp = e.dir.path().join("models/unsloth/Muse-First-1B-GGUF").join(format!("{VAR}.part"));
    std::fs::remove_file(&tmp).unwrap();
    std::fs::create_dir(&tmp).unwrap();
    e.m.downloads.cancel(&j.id).unwrap();
    assert!(e.m.downloads.resume(&j.id).is_err(), "not while its files are being removed");
    let c = wait(&e.m, &j.id, State::Cancelled).await;
    assert!(c.error.unwrap().contains(VAR));
    assert!(e.m.downloads.dismiss(&j.id).is_err(), "stays listed while the file is there");
    std::fs::remove_dir(&tmp).unwrap();
    std::fs::write(&tmp, b"left over").unwrap();
    let m2 = open(e.dir.path(), &e.base, e.ev.clone());
    assert!(!tmp.exists());
    assert_eq!(m2.downloads.list()[0].error, None);
    m2.downloads.dismiss(&j.id).unwrap();
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn cancel_waits_for_a_locked_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let e = env(|w| w.slow = AtomicBool::new(true)).await;
    let j = start(&e).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    e.m.downloads.pause(&j.id).unwrap();
    wait(&e.m, &j.id, State::Paused).await;
    let tmp = e.dir.path().join("models/unsloth/Muse-First-1B-GGUF").join(format!("{VAR}.part"));
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&tmp).unwrap();
    e.m.downloads.cancel(&j.id).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(tmp.exists());
    drop(held);
    let c = wait(&e.m, &j.id, State::Cancelled).await;
    assert!(c.error.is_none() && !tmp.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn consent_and_local_only_are_enforced() {
    let e = env(|_| {}).await;
    e.m.scan(Duration::ZERO).await.unwrap();
    e.m.catalog.refresh(0).await.unwrap();
    assert!(e.m.start_download(KEY, VAR, 1).await.unwrap_err().to_string().contains("size"));
    assert!(e.m.start_download(KEY, "../evil-Q8_0.gguf", 5).await.is_err());
    let s = Settings { local_only: true, ..e.m.settings.read().clone() };
    e.m.set_settings(s).unwrap();
    let hits = e.w.bodies.lock().unwrap().len();
    assert!(e.m.catalog.refresh(0).await.unwrap().sources.iter().all(|s| s.ok == Some(false)));
    assert_eq!(e.w.bodies.lock().unwrap().len(), hits, "no request left the app");
}

async fn finish(e: &Env, conv: &str) -> Message {
    for _ in 0..400 {
        if !e.m.chats.is_active(conv) {
            return e.m.chats.messages(conv).unwrap().pop().unwrap();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("reply never finished")
}

#[tokio::test(flavor = "multi_thread")]
async fn ollama_chat_streams_stops_and_reports_errors() {
    let e = env(|_| {}).await;
    let local = e.m.local_models().await;
    assert!(local.models.iter().any(|m| m.reference == "ollama:tiny:1b" && m.context_length == Some(4096)));
    assert!(local.models.iter().any(|m| m.reference == "lmstudio:lm-model"));
    let c = e.m.chats.create(Some("ollama:tiny:1b".into()), ChatParams { system_prompt: "Be brief".into(), temperature: Some(0.5), ..Default::default() }).unwrap();
    let send = |t: &str| e.m.send(SendRequest { conversation_id: c.id.clone(), content: t.into(), images: vec![], ..Default::default() });
    send("hello").unwrap();
    assert!(send("again").is_err(), "one reply at a time");
    let r = finish(&e, &c.id).await;
    assert_eq!((r.content.as_str(), r.status.as_str()), ("é0 é1 é2 ", "done"));
    assert_eq!(r.stats.as_ref().unwrap().tokens_per_second, Some(15.0));
    let sent = e.w.bodies.lock().unwrap().iter().rev().find(|b| b.0 == "/api/chat").unwrap().1.clone();
    assert_eq!((sent["messages"][0]["role"].as_str(), sent["options"]["temperature"].as_f64(), sent["options"]["num_ctx"].as_u64()), (Some("system"), Some(0.5), Some(4096)));
    let deltas: String = e.ev.0.lock().unwrap().iter().filter(|x| x.0 == "chat:delta").map(|x| x.1["text"].as_str().unwrap().to_string()).collect();
    assert_eq!(deltas, r.content, "events add up to the stored reply");

    e.m.regenerate(&c.id).unwrap();
    finish(&e, &c.id).await;
    assert_eq!(e.m.chats.messages(&c.id).unwrap().len(), 2);

    send("long").unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    e.m.chats.stop(&c.id);
    let r = finish(&e, &c.id).await;
    assert!(r.status == "stopped" && !r.content.is_empty());

    send("crash").unwrap();
    let r = finish(&e, &c.id).await;
    assert!(r.status.contains("unexpectedly stopped") && r.content == "par");
}

#[tokio::test(flavor = "multi_thread")]
async fn openai_compatible_stream() {
    let e = env(|_| {}).await;
    let rt = e.m.runtime("lmstudio").unwrap();
    let mut got = vec![];
    let req = ChatRequest { model: "lm-model".into(), messages: vec![Msg { role: "user".into(), content: "x".into(), images: vec!["/9j/AAAA".into()], ..Default::default() }], temperature: None, top_p: None, max_tokens: None, seed: None, load: LoadOptions::new(&Settings::default(), None), ..Default::default() };
    let s = rt.chat(&req, &mut |c| got.push(c), &CancellationToken::new()).await.unwrap();
    assert_eq!(got, [Chunk::Reasoning("hm".into()), Chunk::Text("Hi".into())]);
    assert_eq!((s.tokens_per_second, s.output_tokens, s.engine_timed), (Some(42.0), Some(2), true));
    let b = e.w.bodies.lock().unwrap().iter().rev().find(|b| b.0 == "/v1/chat/completions").unwrap().1.clone();
    assert!(b["messages"][0]["content"][1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_runtimes_are_reported_plainly() {
    let e = env(|_| {}).await;
    let s = Settings { ollama_url: "http://127.0.0.1:9".into(), lmstudio_url: "http://127.0.0.1:9".into(), ..e.m.settings.read().clone() };
    e.m.set_settings(s).unwrap();
    for st in e.m.runtime_status().await {
        assert!(!st.running && !st.detail.is_empty());
    }
    assert!(e.m.local_models().await.errors.is_empty());
    let d = e.m.diagnostics().await.unwrap();
    assert!(d.contains("\"hardware\"") && !d.contains("Be brief"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_skips_hidden_thoughts_where_the_model_always_writes_them() {
    let e = env(|_| {}).await;
    let api = openai::OpenAi { id: "llamacpp".into(), name: "t".into(), base: e.base.clone(), key: None, net: muse_core::net::Net::new(true).unwrap() };
    let ask = |t: &str, thinking: &str| ChatRequest { messages: vec![Msg { role: "user".into(), content: t.into(), ..Default::default() }], thinking: thinking.into(), max_tokens: Some(50), ..Default::default() };
    let never = CancellationToken::new();
    let mut said = String::new();
    let st = api.answer_only(&ask("Hello", "none"), &mut |c| if let Chunk::Text(t) = c { said += &t }, &never).await.unwrap().unwrap();
    assert_eq!((said.as_str(), st.finish.as_deref(), st.tokens_per_second, st.prompt_tokens), ("Hello you!", Some("stop"), Some(20.0), Some(9)));
    let b = e.w.bodies.lock().unwrap().last().unwrap().1.clone();
    assert!(b["prompt"].as_str().unwrap().ends_with("<|start|>assistant to=self<|message|><|eom|><|start|>assistant to=user<|message|>") && b["n_predict"] == 50);
    assert!(api.answer_only(&ask("Hello", "quick"), &mut |_| {}, &never).await.unwrap().is_none());
    assert!(api.answer_only(&ask("ordinary", "none"), &mut |_| {}, &never).await.unwrap().is_none());
    let err = api.stream(&ask("thinks too long", "quick"), &mut |_| {}, &never).await.unwrap_err().to_string();
    assert!(err.contains("hidden thoughts"), "{err}");
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_is_shown_to_the_model_and_can_be_switched_off() {
    let e = env(|_| {}).await;
    let chat = || e.m.chats.create(Some("ollama:tiny:1b".into()), ChatParams { system_prompt: "Be brief".into(), ..Default::default() }).unwrap().id;
    let system = || e.w.bodies.lock().unwrap().iter().rev().find(|b| b.0 == "/api/chat").unwrap().1["messages"][0]["content"].as_str().unwrap().to_string();
    let say = |id: &str, t: &str, quoted: bool| e.m.send(SendRequest { conversation_id: id.into(), content: t.into(), quoted, ..Default::default() }).unwrap();
    let a = chat();
    say(&a, "I love chess.", false);
    finish(&e, &a).await;
    say(&a, "Explain this: I hate rain", true);
    finish(&e, &a).await;
    let b = chat();
    say(&b, "hello", false);
    finish(&e, &b).await;
    assert!(system().starts_with("Be brief") && system().contains("- I love chess") && !system().contains("rain"));
    assert!(e.ev.0.lock().unwrap().iter().any(|x| x.0 == "memories:learned"));
    let s = Settings { memory: false, ..e.m.settings.read().clone() };
    e.m.set_settings(s).unwrap();
    say(&b, "I love tea", false);
    finish(&e, &b).await;
    assert_eq!(system(), "Be brief");
    assert_eq!(e.m.chats.memories.list().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn web_search_is_asked_for_shows_sources_and_can_fail() {
    let e = env(|_| {}).await;
    let c = e.m.chats.create(Some("ollama:tiny:1b".into()), Default::default()).unwrap().id;
    let ask = |t: &str| e.m.send(SendRequest { conversation_id: c.clone(), content: t.into(), web: Some("en-US".into()), ..Default::default() });
    assert!(ask("When did the bridge open?").is_err(), "off until turned on");
    let s = Settings { web_search: true, ..e.m.settings.read().clone() };
    e.m.set_settings(s).unwrap();
    ask("When did the bridge open?").unwrap();
    let r = finish(&e, &c).await;
    assert_eq!(r.status, "done");
    assert_eq!((r.steps.len(), r.steps[0].state.as_str()), (1, "done"));
    assert_eq!(r.steps[0].sources.iter().map(|s| s.url.as_str()).collect::<Vec<_>>(), ["https://en.wikipedia.org/wiki/Bridge", "https://bridge.example/"]);
    let sent = || e.w.bodies.lock().unwrap().iter().rev().find(|b| b.0 == "/api/chat").unwrap().1["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
    assert!(sent().contains("It opened in 1932.") && sent().ends_with("When did the bridge open?"));
    assert_eq!(e.m.chats.messages(&c).unwrap()[0].content, "When did the bridge open?");
    e.w.web_down.store(true, Ordering::SeqCst);
    e.m.regenerate(&c).unwrap();
    let r = finish(&e, &c).await;
    assert_eq!((r.status.as_str(), r.steps[0].state.as_str()), ("done", "failed"), "searches again, and answers without it");
    assert!(sent().contains("did not work"));
}

#[tokio::test(flavor = "multi_thread")]
async fn updates_are_offered_checked_and_downloaded() {
    let e = env(|_| {}).await;
    let u = e.m.check_update().await.unwrap();
    assert!(!u.newer && u.latest.is_none(), "nothing published yet");
    let release = |tag: &str, sha: String| json!({"tag_name": tag, "html_url": "https://github.com/x/y/releases/1", "body": "Better.", "assets": [{"name": "Fluffin-setup.exe", "size": 11, "digest": format!("sha256:{sha}"), "browser_download_url": format!("{}/setup.exe", e.base)}]});
    let good = hex::encode(Sha256::digest(b"new version"));
    *e.w.release.lock().unwrap() = release("v0.9.0", good.clone());
    assert!(!e.m.check_update().await.unwrap().newer && e.m.download_update().await.is_err());
    *e.w.release.lock().unwrap() = release("v99.0.0", "0".repeat(64));
    let u = e.m.check_update().await.unwrap();
    assert!(u.newer && u.size == Some(11) && u.notes == "Better.");
    assert!(matches!(e.m.download_update().await, Err(muse_core::error::Error::Checksum(_))));
    let dir = e.dir.path().join("data/updates");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "a wrong file is not kept");
    *e.w.release.lock().unwrap() = release("v99.0.0", good);
    let f = e.m.download_update().await.unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), b"new version");
    assert!(e.ev.0.lock().unwrap().iter().any(|x| x.0 == "update:progress"));
}
