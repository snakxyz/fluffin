//! Tests against real engines and real registries. Ignored by default because they need
//! programs or a network. Run with, for example:
//!   MUSE_LLAMA_SERVER=/path/llama-server MUSE_GGUF=/path/model.gguf cargo test --test live -- --ignored llamacpp
use muse_core::{app::*, catalog::*, chat::*, downloads::State, events::*, settings::*};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn open(dir: &Path) -> Arc<Muse> {
    Muse::new(Paths { data: dir.join("data"), default_models: dir.join("models") }, Arc::new(NullSink), Endpoints::default(), false).unwrap()
}

async fn ask(m: &Arc<Muse>, model: &str, q: &str, max: u32) -> Message {
    let c = m.chats.create(Some(model.into()), ChatParams { temperature: Some(0.0), max_tokens: Some(max), ..Default::default() }).unwrap();
    m.send(SendRequest { conversation_id: c.id.clone(), content: q.into(), images: vec![] }).unwrap();
    while m.chats.is_active(&c.id) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let r = m.chats.messages(&c.id).unwrap().pop().unwrap();
    println!("{model}: [{}] {:?}\n{:?}", r.status, r.content, r.stats);
    r
}

fn with_llama(m: &Arc<Muse>) {
    if let Ok(p) = std::env::var("MUSE_LLAMA_SERVER") {
        let s = Settings { llama_server_path: Some(p), ..m.settings.read().clone() };
        m.set_settings(s).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MUSE_LLAMA_SERVER and MUSE_GGUF"]
async fn llamacpp_real_inference() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    with_llama(&m);
    let i = m.import_model(Path::new(&std::env::var("MUSE_GGUF").unwrap())).unwrap();
    let r = format!("llamacpp:{}", i.id);
    let a = ask(&m, &r, "What is the capital of France? Answer with one word.", 24).await;
    assert_eq!(a.status, "done");
    let s = a.stats.unwrap();
    assert!(s.engine_timed && s.tokens_per_second.unwrap() > 0.0 && s.load_ms.unwrap() > 0.0 && s.ttft_ms.unwrap() > 0.0);
    let loaded = m.local_models().await.loaded;
    assert!(loaded[0].memory.unwrap() > 1 << 20, "{loaded:?}");
    let b = m.run_benchmark(vec![r.clone()], "quick").await.unwrap();
    println!("{:?}", b[0]);
    assert!(b[0].tokens_per_second.unwrap() > 0.0 && b[0].load_ms.unwrap() > 0.0);
    assert!(m.local_models().await.loaded.is_empty(), "benchmark cleans up");
    m.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a program file"]
async fn llamacpp_damaged_model_explains_itself() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    with_llama(&m);
    let src = std::fs::read(std::env::var("MUSE_GGUF").unwrap()).unwrap();
    let f = d.path().join("cut-Q4_K_M.gguf");
    std::fs::write(&f, &src[..src.len() * 9 / 10]).unwrap();
    let i = m.import_model(&f).unwrap();
    let a = ask(&m, &format!("llamacpp:{}", i.id), "hi", 8).await;
    assert!(a.status.starts_with("error: "), "{}", a.status);
}

async fn finish(m: &Muse, id: &str) {
    loop {
        let s = m.downloads.list().into_iter().find(|x| x.id == id).unwrap();
        assert_ne!(s.state, State::Failed, "{:?}", s.error);
        if s.state == State::Completed {
            assert!(s.verified);
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Set OLLAMA_MODELS to an empty folder first, so nothing on this computer is touched.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet, and ollama on PATH that is not running"]
async fn ollama_download_and_chat() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    m.ollama.start().await.unwrap();
    m.scan(Duration::ZERO).await.unwrap();
    m.catalog.refresh(0).await.unwrap();
    // The Muse models are too large for a test, so a tiny one is added the way a user could: outside the app.
    assert!(m.plan_download("ollama:smollm2", "135m", None).await.is_err(), "the app itself only offers Muse models");
    assert!(m.plan_download("ollama:muse-glimmer-1.5", "30b", None).await.unwrap().size.unwrap() > 10 << 30);
    assert!(std::process::Command::new("ollama").args(["pull", "smollm2:135m"]).status().unwrap().success());
    let r = "ollama:smollm2:135m";
    assert!(!m.has_update(r).await.unwrap());
    let a = ask(&m, r, "What is the capital of France?", 32).await;
    assert_eq!(a.status, "done");
    assert!(a.content.contains("Paris"));
    assert!(m.local_models().await.loaded.iter().any(|l| l.reference == r && l.memory.unwrap() > 0));
    let b = m.run_benchmark(vec![r.into()], "quick").await.unwrap();
    println!("{:?}", b[0]);
    m.unload_model(r).await.unwrap();
    assert!(m.local_models().await.loaded.is_empty());
    m.remove_model(r).await.unwrap();
    assert!(m.local_models().await.models.is_empty());
    m.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet"]
async fn registries_real_catalogue() {
    let d = tempfile::tempdir().unwrap();
    let dir = std::env::var("MUSE_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| d.path().into());
    let m = open(&dir);
    // A folder with a saved report shows the ratings another computer would get.
    if m.hardware().is_none() {
        m.scan(Duration::ZERO).await.unwrap();
    }
    let s = m.catalog.refresh(0).await.unwrap();
    println!("{s:?}");
    assert!(s.sources.iter().all(|x| x.ok == Some(true) && x.error.is_none()), "{:?}", s.sources);
    assert!((3..60).contains(&s.models), "{}", s.models);
    assert!(m.recommendations().len() >= 3);
    let all = m.search(&Query { page_size: 60, show_duplicates: true, ..Default::default() }, None).items;
    let official: Vec<_> = all.iter().filter(|c| c.entry.creator == "meta-models").collect();
    println!("official: {:?}", official.iter().map(|c| (&c.entry.name, !c.entry.runtimes.is_empty())).collect::<Vec<_>>());
    assert!(official.len() >= 14, "{}", official.len());
    let q = m.search(&Query { page_size: 8, runnable_only: true, ..Default::default() }, None);
    for c in &q.items {
        println!("{} | {:?} {:?} ctx {:?} {:?} dl {:?} | {:?}", c.entry.id, c.entry.params, c.entry.architecture, c.entry.context_length, c.entry.license, c.entry.downloads, c.pick.as_ref().map(|p| (&p.label, p.size, p.compat.level)));
    }
    for r in m.recommendations() {
        println!("{}: {} {:?} {:?}", r.title, r.card.entry.id, r.card.pick.as_ref().map(|p| (&p.label, p.compat.level)), r.why);
    }
    for key in ["hf:meta-models/Muse-Glimmer-1.5-30B-GGUF", "ollama:muse-glimmer-1.5"] {
        let x = m.detail(key, None, false).await.unwrap();
        println!("{key}: {} versions, header {:?}, summary {:?}", x.variants.len(), x.header, x.summary);
        for v in x.variants.iter().take(4) {
            println!("   {} {:?} exact {} {:?}", v.label, v.size, v.size_exact, v.compat.as_ref().map(|c| c.level));
        }
        assert!(!x.variants.is_empty() && x.variants.iter().any(|v| v.size_exact));
    }
    // MUSE_DUMP=/file.json saves real answers for looking at the interface in a browser.
    if let Some(f) = std::env::var_os("MUSE_DUMP") {
        let mut details = serde_json::Map::new();
        for r in m.recommendations() {
            let k = r.card.entry.key.clone();
            details.insert(k.clone(), serde_json::to_value(m.detail(&k, None, false).await.unwrap()).unwrap());
        }
        let page = m.search(&Query { page_size: 60, show_duplicates: true, ..Default::default() }, None);
        let v = serde_json::json!({"hardware": m.hardware(), "catalog": m.catalog.status().unwrap(), "query": page, "recommendations": m.recommendations(), "details": details});
        std::fs::write(f, v.to_string()).unwrap();
    }
}

/// The whole promise in one test: find, confirm, download, verify, load, chat, restart.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet and MUSE_LLAMA_SERVER"]
async fn journey_download_and_chat() {
    let d = tempfile::tempdir().unwrap();
    // MUSE_DIR keeps the 12 GB download for the next test.
    let dir = std::env::var("MUSE_DIR").map(std::path::PathBuf::from).unwrap_or_else(|_| d.path().into());
    let (key, var) = ("hf:unsloth/Muse-Glimmer-1.5-30B-GGUF", "Muse-Glimmer-1.5-30B-UD-IQ2_XXS.gguf");
    let conv = {
        let m = open(&dir);
        with_llama(&m);
        m.scan(Duration::ZERO).await.unwrap();
        if m.local_models().await.models.is_empty() {
            let p = m.plan_download(key, var, None).await.unwrap();
            println!("{p:?}");
            let j = m.start_download(key, var, p.size.unwrap()).await.unwrap();
            // Interrupt it part way, then continue from the same byte.
            while m.downloads.list()[0].downloaded < 4 << 20 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            m.downloads.pause(&j.id).unwrap();
            tokio::time::sleep(Duration::from_millis(400)).await;
            let half = m.downloads.list()[0].clone();
            println!("paused at {} of {}", half.downloaded, half.total);
            assert!(half.state == State::Paused && half.downloaded > 0 && half.downloaded < half.total);
            m.downloads.resume(&j.id).unwrap();
            finish(&m, &j.id).await;
        }
        let r = m.local_models().await.models.into_iter().find(|x| x.runtime == "llamacpp").unwrap().reference;
        assert!(!m.has_update(&r).await.unwrap());
        let a = ask(&m, &r, "What is the capital of France? Answer in one word.", 60).await;
        // The model thinks first, and a computer without a large graphics card may not get further.
        assert!(a.content.contains("Paris") || a.reasoning.as_ref().is_some_and(|r| r.contains("Paris")), "{a:?}");
        m.shutdown();
        a.conversation_id
    };
    let m = open(&dir);
    let kept = m.chats.messages(&conv).unwrap().remove(1);
    assert!(kept.content.contains("Paris") || kept.reasoning.is_some_and(|r| r.contains("Paris")), "history survives a restart");
}

/// Pictures taken from a video, in order, reach a model that can see.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MUSE_VISION (a GGUF next to its mmproj) and MUSE_FRAMES (a folder of base64 JPEG files)"]
async fn llamacpp_sees_a_video() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    with_llama(&m);
    let i = m.import_model(Path::new(&std::env::var("MUSE_VISION").unwrap())).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(std::env::var("MUSE_FRAMES").unwrap()).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    let images: Vec<String> = files.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect();
    assert_eq!(images.len(), 8);
    let model = format!("llamacpp:{}", i.id);
    let c = m.chats.create(Some(model), ChatParams { temperature: Some(0.0), max_tokens: Some(60), context: Some(8192), ..Default::default() }).unwrap();
    m.send(SendRequest { conversation_id: c.id.clone(), content: "[Video test.webm, 0:04 long: 8 pictures in order]\nWhat colour is the picture?".into(), images }).unwrap();
    while m.chats.is_active(&c.id) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = m.chats.messages(&c.id).unwrap().pop().unwrap();
    println!("[{}] {:?}\n{:?}", r.status, r.content, r.stats);
    assert_eq!(r.status, "done");
    assert!(r.content.to_lowercase().contains("red"), "{}", r.content);
    m.shutdown();
}

/// The real Muse model with its picture file: a new engine reads both, an old one still chats.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a real Muse model (MUSE_REAL), MUSE_ENGINE and MUSE_PNG"]
async fn a_real_muse_model_answers() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    let old = std::env::var("MUSE_OLD").is_ok();
    let mut s = m.settings.read().clone();
    s.llama_server_path = Some(std::env::var("MUSE_ENGINE").unwrap());
    m.set_settings(s).unwrap();
    let i = m.import_model(Path::new(&std::env::var("MUSE_REAL").unwrap())).unwrap();
    assert!(i.projector.is_some());
    let model = format!("llamacpp:{}", i.id);
    let c = m.chats.create(Some(model), ChatParams { temperature: Some(0.0), max_tokens: Some(600), context: Some(2048), ..Default::default() }).unwrap();
    let png = std::fs::read_to_string(std::env::var("MUSE_PNG").unwrap()).unwrap();
    for (q, images, want) in [("What is the capital of France? One word.", vec![], "paris"), ("What colour is this picture? One word.", vec![png], "red")] {
        let sees = !images.is_empty();
        m.send(SendRequest { conversation_id: c.id.clone(), content: q.into(), images }).unwrap();
        while m.chats.is_active(&c.id) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let r = m.chats.messages(&c.id).unwrap().pop().unwrap();
        println!("[{}] {:?} thought {:?}\n{:?}\n{:?}", r.status, r.content, r.reasoning, r.stats, m.local_models().await.loaded);
        if old && sees {
            assert!(r.status.contains("too old"), "{}", r.status);
        } else {
            assert_eq!(r.status, "done");
            assert!(r.content.to_lowercase().contains(want), "{}", r.content);
        }
    }
    m.shutdown();
}

/// What a new user gets: nothing installed, one click, a working engine.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet"]
async fn setup_installs_a_working_engine() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    m.scan(Duration::ZERO).await.unwrap();
    m.setup_engine().await.unwrap();
    let bin = m.llama.find_binary().unwrap();
    assert!(bin.starts_with(d.path()), "{bin:?}");
    println!("installed {bin:?}");
    assert!(m.llama.managed_build().unwrap().0 >= muse_core::runtime::install::MIN_BUILD);
    // An engine from an earlier version of the app is replaced, and only then removed.
    let dir = d.path().join("data").join("runtimes").join("llama.cpp");
    let now = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    std::fs::rename(&now, dir.join("b13368-cpu")).unwrap();
    assert!(m.llama.outdated());
    m.setup_engine().await.unwrap();
    assert!(!m.llama.outdated() && !dir.join("b13368-cpu").exists());
    // The runtime installer is fetched and its signature checked even where the runtime is present.
    let vc = muse_core::runtime::install::vc::fetch(&m.net, d.path()).await.unwrap();
    println!("runtime installer {} bytes, missing here: {}", std::fs::metadata(vc).unwrap().len(), muse_core::runtime::install::vc::missing());
    if let Ok(p) = std::env::var("MUSE_GGUF") {
        let i = m.import_model(Path::new(&p)).unwrap();
        let a = ask(&m, &format!("llamacpp:{}", i.id), "What is the capital of France?", 32).await;
        assert_eq!(a.status, "done");
        assert!(a.content.contains("Paris"), "{}", a.content);
    }
    m.shutdown();
}

/// The companion's voice: on Windows it is installed the way a user gets it. Elsewhere MUSE_VOICE
/// names a folder that already has the files. MUSE_WAV keeps what it said.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet, or MUSE_VOICE"]
async fn voice_speaks() {
    let d = tempfile::tempdir().unwrap();
    let dir = std::env::var("MUSE_VOICE").map(std::path::PathBuf::from).unwrap_or_else(|_| d.path().join("voice"));
    let v = muse_core::voice::Voice::new(muse_core::net::Net::new(false).unwrap(), muse_core::events::Events(Arc::new(muse_core::events::NullSink)), dir);
    if !v.status().installed {
        assert!(v.speak("Hello there.", "F2", "en", 1.0).await.is_err(), "nothing is downloaded without asking");
        let t = Instant::now();
        v.install().await.unwrap();
        println!("installed in {:?}", t.elapsed());
    }
    let mut all = vec![];
    for (text, voice, lang) in [("Hello! I am so happy you are here. What should we make today?", "F2", "en"), ("Τι κάνεις σήμερα; Χαίρομαι πολύ που σε βλέπω.", "M4", "el")] {
        let t = Instant::now();
        let b = v.speak(text, voice, lang, 1.0).await.unwrap();
        let s: Vec<f32> = b.chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
        let (secs, rms) = (s.len() as f32 / 44100.0, (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt());
        println!("{lang} {voice}: {secs:.1} s of speech in {:?}, loudness {rms:.3}", t.elapsed());
        assert!((1.5..9.0).contains(&secs) && rms > 0.02, "{secs} {rms}");
        all.extend(b);
    }
    assert!(v.speak("Hi there", "F9", "en", 1.0).await.is_err() && v.speak("Hi there", "F2", "xx", 1.0).await.is_err() && v.speak("...", "F2", "en", 1.0).await.is_err());
    if let Ok(p) = std::env::var("MUSE_WAV") {
        let n = all.len() as u32;
        let mut w = [b"RIFF".as_slice(), &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &1u16.to_le_bytes(), &44100u32.to_le_bytes(), &88200u32.to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &n.to_le_bytes()].concat();
        w.extend(all);
        std::fs::write(p, w).unwrap();
    }
}
