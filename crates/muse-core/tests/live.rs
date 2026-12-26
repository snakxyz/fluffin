// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use muse_core::{app::*, catalog::*, chat::*, downloads::State, events::*, settings::*};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn open(dir: &Path) -> Arc<Muse> {
    Muse::new(Paths { data: dir.join("data"), default_models: dir.join("models") }, Arc::new(NullSink), Endpoints::default(), false).unwrap()
}

async fn ask(m: &Arc<Muse>, model: &str, q: &str, max: u32) -> Message {
    let c = m.chats.create(Some(model.into()), ChatParams { temperature: Some(0.0), max_tokens: Some(max), ..Default::default() }).unwrap();
    m.send(SendRequest { conversation_id: c.id.clone(), content: q.into(), images: vec![], ..Default::default() }).unwrap();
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

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet, and ollama on PATH that is not running"]
async fn ollama_download_and_chat() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    m.ollama.start().await.unwrap();
    m.scan(Duration::ZERO).await.unwrap();
    m.catalog.refresh(0).await.unwrap();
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

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet and MUSE_LLAMA_SERVER"]
async fn journey_download_and_chat() {
    let d = tempfile::tempdir().unwrap();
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
        assert!(a.content.contains("Paris") || a.reasoning.as_ref().is_some_and(|r| r.contains("Paris")), "{a:?}");
        m.shutdown();
        a.conversation_id
    };
    let m = open(&dir);
    let kept = m.chats.messages(&conv).unwrap().remove(1);
    assert!(kept.content.contains("Paris") || kept.reasoning.is_some_and(|r| r.contains("Paris")), "history survives a restart");
}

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
    m.send(SendRequest { conversation_id: c.id.clone(), content: "[Video test.webm, 0:04 long: 8 pictures in order]\nWhat colour is the picture?".into(), images, ..Default::default() }).unwrap();
    while m.chats.is_active(&c.id) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = m.chats.messages(&c.id).unwrap().pop().unwrap();
    println!("[{}] {:?}\n{:?}", r.status, r.content, r.stats);
    assert_eq!(r.status, "done");
    assert!(r.content.to_lowercase().contains("red"), "{}", r.content);
    m.shutdown();
}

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
        m.send(SendRequest { conversation_id: c.id.clone(), content: q.into(), images, ..Default::default() }).unwrap();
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
    let dir = d.path().join("data").join("runtimes").join("llama.cpp");
    let now = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    std::fs::rename(&now, dir.join("b13368-cpu")).unwrap();
    assert!(m.llama.outdated());
    m.setup_engine().await.unwrap();
    assert!(!m.llama.outdated() && !dir.join("b13368-cpu").exists());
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

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a recording with speech (MUSE_SPEECH), and whisper-server on PATH outside Windows"]
async fn hearing_understands_speech() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    let wav = std::fs::read(std::env::var("MUSE_SPEECH").unwrap()).unwrap();
    assert!(m.hearing.hear(wav.clone()).await.is_err(), "nothing is downloaded without asking");
    m.scan(Duration::ZERO).await.unwrap();
    m.setup_hearing().await.unwrap();
    assert!(m.hearing.status().ready);
    m.hearing.start().await.unwrap();
    for _ in 0..2 {
        let t = Instant::now();
        let h = m.hearing.hear(wav.clone()).await.unwrap();
        println!("{h:?} in {:?}", t.elapsed());
        let want = std::env::var("MUSE_HEARD").unwrap_or("happy you are here".into());
        assert!(h.text.to_lowercase().contains(&want), "{h:?}");
    }
    m.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet"]
async fn skills_come_from_github() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    for a in ["https://github.com/JuliusBrussee/caveman", "kuba-guzik/caveman-micro", "Marktechpost/Token-Saver", "GLips/Figma-Context-MCP", "rtk-ai/rtk", "anthropics/skills"] {
        match m.skills.look(a).await {
            Ok(f) => println!("{a}: {} {:?} programs {:?}", f.license, f.skills.iter().map(|s| (&s.name, s.tokens)).collect::<Vec<_>>(), f.programs),
            Err(e) => println!("{a}: {e}"),
        }
    }
    let f = m.skills.look("https://github.com/JuliusBrussee/caveman").await.unwrap();
    m.skills.add(&f.skills[0].id).unwrap();
    assert!(m.skills.prompt().contains(&f.skills[0].name));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs sd-cli on PATH outside Windows and MUSE_IMAGE_MODEL"]
async fn makes_a_picture() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    m.scan(Duration::ZERO).await.unwrap();
    m.setup_program(&muse_core::runtime::install::PICTURES).await.unwrap();
    let p = std::env::var("MUSE_IMAGE_MODEL").unwrap();
    let i = muse_core::installed::Installed { id: "sd".into(), name: "Stable Diffusion 1.5".into(), files: vec![p.clone()], path: p, recipe: Some("sd15".into()), ..Default::default() };
    muse_core::installed::Store(m.db.clone()).add(&i).unwrap();
    let t = Instant::now();
    let c = m.make(muse_core::media::MakeRequest { model: "sd".into(), prompt: "a red apple on a table, photo".into(), width: Some(256), height: Some(256), steps: Some(4), seed: Some(7), ..Default::default() }).await.unwrap();
    println!("{c:?} in {:?}", t.elapsed());
    let b = std::fs::read(m.media.file(&c.id).unwrap()).unwrap();
    assert!(b.starts_with(b"\x89PNG") && !b.windows(9).any(|w| w == b"red apple"), "no prompt is left in the file");
    if let Ok(o) = std::env::var("MUSE_PNG_OUT") {
        std::fs::write(o, b).unwrap();
    }
    m.media.delete(&c.id).unwrap();
    assert!(m.media.list().unwrap().is_empty());
    m.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs internet"]
async fn web_search_finds_sources() {
    let e = Endpoints::default();
    let w = muse_core::web::Web::new(muse_core::net::Net::new(false).unwrap(), e.web, e.wiki);
    for (q, l) in [("Who designed the Eiffel Tower?", "en"), ("Ποια είναι η πρωτεύουσα της Πορτογαλίας;", "el")] {
        let r = w.search(q, l).await.unwrap();
        for s in &r {
            println!("{} | {} | {}", s.title, s.url, s.text.chars().take(90).collect::<String>());
        }
        assert!(r.iter().all(|s| s.url.starts_with("http") && !s.title.is_empty()));
    }
}

#[cfg(windows)]
#[test]
#[ignore = "needs a text recognition language in Windows"]
fn scanned_pages_are_read() {
    let d = muse_core::documents::read("scanned.pdf", include_bytes!("files/scanned.pdf")).unwrap();
    println!("{:?}", d.pages);
    assert!(d.scanned && d.numbered && d.pages.len() == 2);
    assert!(d.pages[0].contains("lighthouse") && d.pages[1].contains("412"));
    let p = muse_core::documents::read("receipt.jpg", include_bytes!("files/receipt.jpg")).unwrap();
    println!("{:?}", p.pages);
    assert!(p.scanned && p.pages[0].contains("Bakery") && p.pages[0].contains("18.40"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MUSE_LLAMA_SERVER and MUSE_GGUF"]
async fn a_prepared_call_answers_sooner() {
    let system = "You are Pombo, a small, round, fluffy creature who lives in this computer. You are on a voice call, so answer the way people talk, in one or two short sentences without lists. ".repeat(3);
    let mut waits = vec![];
    for prepared in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let m = open(d.path());
        with_llama(&m);
        let i = m.import_model(Path::new(&std::env::var("MUSE_GGUF").unwrap())).unwrap();
        let c = m.chats.create(Some(format!("llamacpp:{}", i.id)), ChatParams { system_prompt: system.clone(), max_tokens: Some(12), plain: true, ..Default::default() }).unwrap();
        if prepared {
            m.warm(&c.id).await.unwrap();
        }
        let t = Instant::now();
        m.send(SendRequest { conversation_id: c.id.clone(), content: "Hello".into(), ..Default::default() }).unwrap();
        while m.chats.is_active(&c.id) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let r = m.chats.messages(&c.id).unwrap().pop().unwrap();
        println!("prepared {prepared}: {:?} in all, {:?}", t.elapsed(), r.stats);
        assert_eq!(r.status, "done");
        waits.push(t.elapsed());
        m.shutdown();
    }
    assert!(waits[1] < waits[0]);
}

#[cfg(windows)]
#[test]
#[ignore = "opens Notepad and types into it"]
fn the_pc_is_seen_and_used() {
    use muse_core::pc::{plan, show, windows::{act, look}, Look};
    use serde_json::json;
    let mut seen: Option<Look> = None;
    let mut run = |tool: &str, args: serde_json::Value| {
        let p = plan(tool, &args, seen.as_ref()).unwrap();
        act(&p.act, &|| false).unwrap_or_else(|e| panic!("{}: {e}", p.title));
        std::thread::sleep(Duration::from_millis(900));
        let l = look(tool == "look_at_screen").unwrap();
        println!("== {}\n{}", p.title, show(&l));
        seen = Some(l.clone());
        l
    };
    let l = run("open", json!({"what": "Notepad"}));
    assert_eq!(l.program.to_lowercase(), "notepad");
    let l = run("type_text", json!({"text": "Hello from Pombo, 25 € 🙂\nline two"}));
    assert!(show(&l).contains("Hello from Pombo"), "the typed text is not seen");
    let l = run("look_at_screen", json!({}));
    assert!(l.picture.as_ref().is_some_and(|p| p.starts_with("/9j/") && p.len() > 4000));
    let menu = l.items.iter().position(|i| i.kind == "menu" && i.name == "File").expect("no File menu") + 1;
    let l = run("click", json!({"item": menu}));
    assert!(l.items.iter().any(|i| i.name.contains("Save")), "the menu did not open");
    run("press_keys", json!({"keys": "escape"}));
    run("press_keys", json!({"keys": "escape"}));
    run("press_keys", json!({"keys": "ctrl+a"}));
    let l = run("type_text", json!({"text": "Gone"}));
    assert!(!show(&l).contains("Hello from Pombo"), "ctrl+a did not mark all");
    let l = run("open", json!({"what": "C:\\Windows\\Fonts"}));
    assert!(l.program.eq_ignore_ascii_case("explorer"));
    let l = run("switch_window", json!({"title": "Notepad"}));
    assert_eq!(l.program.to_lowercase(), "notepad");
    let _ = std::process::Command::new("taskkill").args(["/F", "/IM", "notepad.exe"]).output();
}

#[derive(Default)]
struct PaperPc(std::sync::Mutex<(bool, String, Vec<String>)>);
impl muse_core::pc::Desk for PaperPc {
    fn begin(&self, _: Arc<dyn Fn() + Send + Sync>) -> muse_core::error::Result<()> {
        Ok(())
    }
    fn step_aside(&self) -> bool {
        true
    }
    fn end(&self, _: muse_core::pc::End) {}
    fn look(&self, _: bool) -> muse_core::error::Result<muse_core::pc::Look> {
        use muse_core::pc::{Item, Look};
        let s = self.0.lock().unwrap();
        let item = |kind: &str, name: String, y: i32| Item { kind: kind.into(), name, x: 10, y, w: 80, h: 20 };
        let (title, program, items) = if s.0 {
            ("Untitled - Notepad", "Notepad", vec![item("menu", "File".into(), 10), item("menu", "Edit".into(), 40), item("field", if s.1.is_empty() { "Text editor, empty".into() } else { format!("Text editor, has: {}", s.1) }, 80)])
        } else {
            ("Weather - Google Chrome", "chrome", vec![item("tab", "Weather".into(), 10), item("field", "Address bar, has: weather.example".into(), 40), item("text", "Athens, 31 degrees, sunny".into(), 80)])
        };
        Ok(Look { title: title.into(), program: program.into(), area: (0, 0, 800, 600), items, windows: vec![title.into()], picture: None })
    }
    fn act(&self, a: &muse_core::pc::Act, _: &dyn Fn() -> bool) -> muse_core::error::Result<()> {
        use muse_core::pc::Act;
        let mut s = self.0.lock().unwrap();
        s.2.push(format!("{a:?}"));
        match a {
            Act::Open(w) if w.to_lowercase().contains("notepad") => s.0 = true,
            Act::Type(t) if s.0 => s.1 += t,
            _ => {}
        }
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MUSE_LLAMA_SERVER and MUSE_GGUF"]
async fn a_real_model_uses_a_simulated_pc() {
    let d = tempfile::tempdir().unwrap();
    let m = open(d.path());
    with_llama(&m);
    let desk = Arc::new(PaperPc::default());
    m.chats.set_desk(desk.clone());
    let s = Settings { use_pc: true, exact: true, ..m.settings.read().clone() };
    m.set_settings(s).unwrap();
    let i = m.import_model(Path::new(&std::env::var("MUSE_GGUF").unwrap())).unwrap();
    let mut good = vec![];
    for (q, want) in [("Hello!", ""), ("What is on my screen right now?", "31"), ("Open Notepad and write exactly: three lemons", "three lemons")] {
        let c = m.chats.create(Some(format!("llamacpp:{}", i.id)), ChatParams { temperature: Some(0.0), max_tokens: Some(400), pc: true, ..Default::default() }).unwrap();
        let t = Instant::now();
        m.send(SendRequest { conversation_id: c.id.clone(), content: q.into(), ..Default::default() }).unwrap();
        while m.chats.is_active(&c.id) {
            let open = m.chats.messages(&c.id).unwrap().pop().unwrap().steps.into_iter().find(|s| s.state == "asking");
            if let Some(s) = open {
                let _ = m.chats.answer(&s.id, Answer::Chat);
            }
            if t.elapsed() > Duration::from_secs(100) {
                m.chats.stop(&c.id);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let r = m.chats.messages(&c.id).unwrap().pop().unwrap();
        let steps: Vec<_> = r.steps.iter().map(|s| format!("{} [{}]", s.title, s.state)).collect();
        println!("## {q} ({:?})\n{steps:?}\n{:?} {}", t.elapsed(), r.content, r.status);
        let paper = desk.0.lock().unwrap().1.clone();
        good.push(match want { "" => r.steps.is_empty(), "31" => r.content.contains(want), w => paper == w });
    }
    println!("greets without tools, reads the screen, writes in Notepad: {good:?}");
    m.shutdown();
    assert!(good.iter().all(|g| *g));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MUSE_LLAMA_SERVER and MUSE_GGUF"]
async fn a_real_model_writes_and_runs_code_in_a_call() {
    let d = tempfile::tempdir().unwrap();
    std::env::set_var("HOME", d.path());
    let m = open(d.path());
    with_llama(&m);
    let s = Settings { use_pc: true, ..m.settings.read().clone() };
    m.set_settings(s).unwrap();
    let i = m.import_model(Path::new(&std::env::var("MUSE_GGUF").unwrap())).unwrap();
    let manner = "You are Pombo, a small, warm, playful friend on a voice call. Answer in one to three short sentences, without lists, code or symbols.";
    let c = m.chats.create(Some(format!("llamacpp:{}", i.id)), ChatParams { system_prompt: manner.into(), temperature: Some(0.0), max_tokens: Some(260), thinking: Some("none".into()), plain: true, ..Default::default() }).unwrap();
    let t = Instant::now();
    m.warm(&c.id).await.unwrap();
    println!("ready after {:?}", t.elapsed());
    let mut said = vec![];
    for q in ["Hello, how are you?", "Make a Python program in the folder primes that prints the first ten prime numbers, and run it."] {
        let t = Instant::now();
        m.send(SendRequest { conversation_id: c.id.clone(), content: q.into(), ..Default::default() }).unwrap();
        while m.chats.is_active(&c.id) {
            if let Some(s) = m.chats.messages(&c.id).unwrap().pop().unwrap().steps.into_iter().find(|s| s.state == "asking") {
                let _ = m.chats.answer(&s.id, Answer::Chat);
            }
            if t.elapsed() > Duration::from_secs(420) {
                m.chats.stop(&c.id);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let r = m.chats.messages(&c.id).unwrap().pop().unwrap();
        println!("## {q} ({:?}) {}\n{}", t.elapsed(), r.status, r.content);
        for s in &r.steps {
            println!("- {} [{}] {:?}", s.title, s.state, s.result);
        }
        said.push(r);
    }
    m.shutdown();
    assert!(said[0].steps.is_empty() && said[0].status == "done");
    assert!(said[1].steps.iter().any(|s| s.function == "run_program" && s.state == "done" && s.result.as_deref().is_some_and(|r| r.contains("29"))));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MUSE_VOICE and VOICE_OUT"]
async fn voice_samples() {
    let v = muse_core::voice::Voice::new(muse_core::net::Net::new(false).unwrap(), muse_core::events::Events(Arc::new(muse_core::events::NullSink)), std::env::var("MUSE_VOICE").unwrap().into());
    let out = std::path::PathBuf::from(std::env::var("VOICE_OUT").unwrap());
    let text = "Hi, I'm Pombo! I missed you. Shall we make something fun together?";
    for job in std::env::var("VOICE_JOBS").unwrap().split(',') {
        let (voice, size) = job.split_once(':').unwrap();
        let size: f32 = size.parse().unwrap();
        std::fs::write(out.join(format!("{voice}-{size}.raw")), v.speak(text, voice, "en", 1.05 / size).await.unwrap()).unwrap();
    }
}
