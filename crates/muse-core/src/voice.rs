// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{error::*, events::Events, net::*, runtime::install, util::new_id};
use ort::{environment::Environment, session::Session, value::Tensor};
use parking_lot::Mutex;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use unicode_normalization::UnicodeNormalization;

const REPO: &str = "https://huggingface.co/Supertone/supertonic-3/resolve/3cadd1ee6394adea1bd021217a0e650ede09a323";
pub const LICENSE_URL: &str = "https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE";
const FILES: &[(&str, u64, &str)] = &[
    ("onnx/duration_predictor.onnx", 3700147, "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db"),
    ("onnx/text_encoder.onnx", 36416150, "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff"),
    ("onnx/tts.json", 8253, "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09"),
    ("onnx/unicode_indexer.json", 277676, "9bf7346e43883a81f8645c81224f786d43c5b57f3641f6e7671a7d6c493cb24f"),
    ("onnx/vector_estimator.onnx", 256534781, "883ac868ea0275ef0e991524dc64f16b3c0376efd7c320af6b53f5b780d7c61c"),
    ("onnx/vocoder.onnx", 101424195, "085de76dd8e8d5836d6ca66826601f615939218f90e519f70ee8a36ed2a4c4ba"),
    ("voice_styles/F1.json", 292046, "bbdec6ee00231c2c742ad05483df5334cab3b52fda3ba38e6a07059c4563dbc2"),
    ("voice_styles/F2.json", 292423, "7c722c6a72707b1a77f035d67f0d1351ba187738e06f7683e8c72b1df3477fc6"),
    ("voice_styles/F3.json", 290794, "12f6ef2573baa2defa1128069cb59f203e3ab67c92af77b42df8a0e3a2f7c6ab"),
    ("voice_styles/F4.json", 291808, "c2fa764c1225a76dfc3e2c73e8aa4f70d9ee48793860eb34c295fff01c2e032b"),
    ("voice_styles/F5.json", 291479, "45966e73316415626cf41a7d1c6f3b4c70dbc1ba2bee5c1978ef0ce33244fc8d"),
    ("voice_styles/M1.json", 291748, "e35604687f5d23694b8e91593a93eec0e4eca6c0b02bb8ed69139ab2ea6b0a5b"),
    ("voice_styles/M2.json", 292055, "b76cbf62bac707c710cf0ae5aba5e31eea1a6339a9734bfae33ab98499534a50"),
    ("voice_styles/M3.json", 290198, "ea1ac35ccb91b0d7ecad533a2fbd0eec10c91513d8951e3b25fbba99954e159b"),
    ("voice_styles/M4.json", 291522, "ca8eefad4fcd989c9379032ff3e50738adc547eeb5e221b82593a6d7b3bac303"),
    ("voice_styles/M5.json", 291469, "dd22b92740314321f8ae11c5e87f8dd60d060f15dd3a632b5adf77f471f77af2"),
];
const RUNTIME: (&str, u64, &str) = ("https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-win-x64-1.31.1.zip", 82_929_944, "5869e26bb25314375f2d5ef1877e3ea06b1543d6c710e6e4a1ec2f7177ab4b2c");
const LIB: &str = if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" };

pub const VOICES: &[&str] = &["F1", "F2", "F3", "F4", "F5", "M1", "M2", "M3", "M4", "M5"];
const LANGS: &[&str] = &["en", "ko", "ja", "ar", "bg", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hi", "hr", "hu", "id", "it", "lt", "lv", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "tr", "uk", "vi"];
const RATE: usize = 44_100;
const CHUNK: usize = 512 * 6;
const DIM: usize = 24 * 6;
const STEPS: usize = 8;
const IDLE: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    pub installed: bool,
    pub supported: bool,
    pub size: u64,
    pub folder: String,
    pub license: &'static str,
}
#[derive(Serialize)]
struct Progress {
    done: u64,
    total: u64,
}

pub struct Voice {
    net: Net,
    events: Events,
    dir: PathBuf,
    engine: Arc<Mutex<Option<Engine>>>,
    install: Mutex<Option<CancellationToken>>,
}

impl Voice {
    pub fn new(net: Net, events: Events, dir: PathBuf) -> Self {
        Self { net, events, dir, engine: Default::default(), install: Default::default() }
    }
    fn has(&self, file: &str, size: u64) -> bool {
        std::fs::metadata(self.dir.join(file)).is_ok_and(|m| m.is_file() && m.len() == size)
    }
    fn missing(&self) -> Vec<&'static (&'static str, u64, &'static str)> {
        FILES.iter().filter(|f| !self.has(f.0, f.1)).collect()
    }
    pub fn status(&self) -> VoiceStatus {
        let lib = self.dir.join(LIB).is_file();
        let left: u64 = self.missing().iter().map(|f| f.1).sum::<u64>() + if lib { 0 } else { RUNTIME.1 };
        VoiceStatus { installed: left == 0, supported: lib || cfg!(all(windows, target_arch = "x86_64")), size: left, folder: self.dir.to_string_lossy().into(), license: LICENSE_URL }
    }

    pub async fn install(&self) -> Result<()> {
        if !self.status().supported {
            return Err(Error::Invalid("The voice is only available on 64-bit Windows.".into()));
        }
        let t = CancellationToken::new();
        {
            let mut g = self.install.lock();
            if g.is_some() {
                return Err(Error::Invalid("The voice is already being downloaded.".into()));
            }
            *g = Some(t.clone());
        }
        let r = self.fetch(&t).await;
        *self.install.lock() = None;
        r
    }
    pub fn cancel_install(&self) {
        if let Some(t) = &*self.install.lock() {
            t.cancel();
        }
    }
    pub fn remove(&self) -> Result<()> {
        if self.install.lock().is_some() {
            return Err(Error::Invalid("The voice is being downloaded.".into()));
        }
        *self.engine.lock() = None;
        for (f, ..) in FILES {
            match std::fs::remove_file(self.dir.join(f)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }
    async fn fetch(&self, cancel: &CancellationToken) -> Result<()> {
        let total = self.status().size;
        crate::downloads::check_space(&self.dir, total + (100 << 20))?;
        #[cfg(windows)]
        if install::vc::missing() {
            install::vc::install(&self.net, &self.dir).await?;
        }
        let mut done = 0;
        if !self.dir.join(LIB).is_file() {
            let zip = self.dir.join(".runtime.zip");
            self.file(RUNTIME.0, RUNTIME.1, RUNTIME.2, &zip, &mut done, total, cancel).await?;
            let (tmp, dir) = (self.dir.join(format!(".runtime-{}", new_id())), self.dir.clone());
            tokio::task::spawn_blocking(move || {
                let r = install::unzip(&zip, &tmp).and_then(|()| {
                    let lib = install::find_file(&tmp, LIB, 3).ok_or_else(|| Error::Invalid("The archive does not contain ONNX Runtime.".into()))?;
                    for n in ["LICENSE", "ThirdPartyNotices.txt"] {
                        if let Some(p) = install::find_file(&tmp, n, 2) {
                            std::fs::rename(p, dir.join(format!("onnxruntime-{n}")))?;
                        }
                    }
                    Ok(std::fs::rename(lib, dir.join(LIB))?)
                });
                let _ = std::fs::remove_dir_all(&tmp);
                let _ = std::fs::remove_file(&zip);
                r
            })
            .await
            .map_err(|e| Error::Runtime(e.to_string()))??;
        }
        for (path, size, sha) in self.missing() {
            self.file(&format!("{REPO}/{path}"), *size, sha, &self.dir.join(path), &mut done, total, cancel).await?;
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    async fn file(&self, url: &str, size: u64, sha: &str, to: &Path, done: &mut u64, total: u64, cancel: &CancellationToken) -> Result<()> {
        use futures_util::StreamExt;
        use tokio::io::AsyncWriteExt;
        std::fs::create_dir_all(to.parent().unwrap_or(&self.dir))?;
        let tmp = to.with_extension("part");
        let r = async {
            let resp = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = self.net.get_retry(url) => r? };
            let host = host_of(url);
            let mut f = tokio::fs::File::create(&tmp).await?;
            let (mut s, mut h, mut got, mut at) = (resp.bytes_stream(), Sha256::new(), 0u64, Instant::now());
            while let Some(c) = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), c = s.next() => c } {
                let c = c.map_err(|e| net_err(&host, e))?;
                got += c.len() as u64;
                if got > size {
                    return Err(Error::Checksum(url.into()));
                }
                h.update(&c);
                f.write_all(&c).await?;
                if at.elapsed().as_millis() > 150 {
                    at = Instant::now();
                    self.events.emit("voice:install", &Progress { done: *done + got, total });
                }
            }
            f.flush().await?;
            if hex::encode(h.finalize()) != sha {
                return Err(Error::Checksum(url.into()));
            }
            Ok(())
        }
        .await;
        if let Err(e) = r {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        std::fs::rename(&tmp, to)?;
        *done += size;
        self.events.emit("voice:install", &Progress { done: *done, total });
        Ok(())
    }

    pub async fn speak(&self, text: &str, voice: &str, lang: &str, speed: f32) -> Result<Vec<u8>> {
        let voice = VOICES.iter().find(|v| **v == voice).ok_or_else(|| Error::Invalid("Unknown voice.".into()))?;
        let lang = LANGS.iter().find(|l| **l == lang).ok_or_else(|| Error::Invalid("The voice cannot read this language.".into()))?;
        if text.chars().count() > 600 || !text.chars().any(char::is_alphanumeric) {
            return Err(Error::Invalid("There is nothing to read, or too much at once.".into()));
        }
        if !self.status().installed {
            return Err(Error::NotFound("The voice is not installed.".into()));
        }
        let (engine, dir, text, speed) = (self.engine.clone(), self.dir.clone(), prepare(text, lang), speed.clamp(0.66, 1.4));
        let out = tokio::task::spawn_blocking(move || {
            let mut g = engine.lock();
            if g.is_none() {
                *g = Some(Engine::open(&dir)?);
            }
            let e = g.as_mut().unwrap();
            let r = e.say(&dir, &text, voice, speed);
            e.used = Instant::now();
            r
        })
        .await
        .map_err(|e| Error::Runtime(format!("The voice stopped: {e}")))??;
        let engine = self.engine.clone();
        tokio::spawn(async move {
            tokio::time::sleep(IDLE + Duration::from_secs(1)).await;
            if let Some(mut g) = engine.try_lock() {
                if g.as_ref().is_some_and(|e| e.used.elapsed() >= IDLE) {
                    *g = None;
                }
            }
        });
        Ok(out)
    }
}

fn prepare(text: &str, lang: &str) -> String {
    let mut t = String::with_capacity(text.len() + 16);
    for c in text.nfkd() {
        match c {
            '\u{2010}'..='\u{2015}' => t.push('-'),
            '\u{201c}' | '\u{201d}' | '«' | '»' | '„' => t.push('"'),
            '\u{2018}' | '\u{2019}' | '´' | '`' => t.push('\''),
            '_' | '[' | ']' | '|' | '/' | '#' | '\\' | '<' | '>' | '~' | '^' | '*' | '{' | '}' => t.push(' '),
            '@' => t.push_str(" at "),
            c if c.is_control() => t.push(' '),
            c => t.push(c),
        }
    }
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    for p in [",", ".", "!", "?", ";", ":"] {
        t = t.replace(&format!(" {p}"), p);
    }
    if !t.ends_with(['.', '!', '?', ';', ':', ',', '"', '\'', ')', '…', '。']) {
        t.push('.');
    }
    format!("<{lang}>{t}</{lang}>")
}

struct Style {
    name: &'static str,
    ttl: (Vec<usize>, Vec<f32>),
    dp: (Vec<usize>, Vec<f32>),
}
struct Engine {
    duration: Session,
    encoder: Session,
    estimator: Session,
    vocoder: Session,
    index: Vec<i64>,
    style: Option<Style>,
    used: Instant,
}

fn bad(e: impl std::fmt::Display) -> Error {
    Error::Runtime(format!("The voice could not be used: {e}"))
}

impl Engine {
    fn open(dir: &Path) -> Result<Self> {
        static ENV: Mutex<Option<&'static Environment>> = Mutex::new(None);
        let mut env = ENV.lock();
        if env.is_none() {
            let e = ort::init_from(dir.join(LIB)).map_err(bad)?.with_telemetry(false).build().map_err(bad)?;
            *env = Some(Box::leak(Box::new(e)));
        }
        let env = env.unwrap();
        let threads = (std::thread::available_parallelism().map_or(4, |n| n.get()) / 2).clamp(1, 6);
        let open = |n: &str| -> Result<Session> { Session::builder(env).map_err(bad)?.with_intra_threads(threads).map_err(bad)?.commit_from_file(dir.join("onnx").join(n)).map_err(bad) };
        Ok(Self {
            duration: open("duration_predictor.onnx")?,
            encoder: open("text_encoder.onnx")?,
            estimator: open("vector_estimator.onnx")?,
            vocoder: open("vocoder.onnx")?,
            index: serde_json::from_slice(&std::fs::read(dir.join("onnx").join("unicode_indexer.json"))?)?,
            style: None,
            used: Instant::now(),
        })
    }

    fn style(&mut self, dir: &Path, name: &'static str) -> Result<()> {
        if self.style.as_ref().is_some_and(|s| s.name == name) {
            return Ok(());
        }
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("voice_styles").join(format!("{name}.json")))?)?;
        let part = |k: &str| -> Result<(Vec<usize>, Vec<f32>)> {
            let dims: Vec<usize> = serde_json::from_value(v[k]["dims"].clone())?;
            let data: Vec<Vec<Vec<f32>>> = serde_json::from_value(v[k]["data"].clone())?;
            Ok((dims, data.into_iter().flatten().flatten().collect()))
        };
        self.style = Some(Style { name, ttl: part("style_ttl")?, dp: part("style_dp")? });
        Ok(())
    }

    fn say(&mut self, dir: &Path, text: &str, voice: &'static str, speed: f32) -> Result<Vec<u8>> {
        self.style(dir, voice)?;
        let st = self.style.as_ref().unwrap();
        let ids: Vec<i64> = text.chars().map(|c| self.index.get(c as usize).copied().unwrap_or(-1)).filter(|i| *i >= 0).collect();
        let n = ids.len();
        let ids = Tensor::from_array(([1, n], ids)).map_err(bad)?;
        let mask = Tensor::from_array(([1, 1, n], vec![1f32; n])).map_err(bad)?;
        let ttl = Tensor::from_array(st.ttl.clone()).map_err(bad)?;
        let dp = Tensor::from_array(st.dp.clone()).map_err(bad)?;
        let secs = {
            let o = self.duration.run(ort::inputs! { "text_ids" => &ids, "style_dp" => &dp, "text_mask" => &mask }).map_err(bad)?;
            let s = o["duration"].try_extract_tensor::<f32>().map_err(bad)?.1.first().copied().unwrap_or(0.0);
            s / speed
        };
        if !(0.05..=90.0).contains(&secs) {
            return Err(bad("the length of the sentence could not be estimated"));
        }
        let emb = {
            let o = self.encoder.run(ort::inputs! { "text_ids" => &ids, "style_ttl" => &ttl, "text_mask" => &mask }).map_err(bad)?;
            let (shape, data) = o["text_emb"].try_extract_tensor::<f32>().map_err(bad)?;
            Tensor::from_array((shape.iter().map(|d| *d as usize).collect::<Vec<_>>(), data.to_vec())).map_err(bad)?
        };
        let samples = (secs * RATE as f32) as usize;
        let len = samples.div_ceil(CHUNK);
        let lat_mask = Tensor::from_array(([1, 1, len], vec![1f32; len])).map_err(bad)?;
        let total = Tensor::from_array(([1], vec![STEPS as f32])).map_err(bad)?;
        let mut x = noise(DIM * len);
        for i in 0..STEPS {
            let step = Tensor::from_array(([1], vec![i as f32])).map_err(bad)?;
            let now = Tensor::from_array(([1, DIM, len], x)).map_err(bad)?;
            let o = self
                .estimator
                .run(ort::inputs! { "noisy_latent" => &now, "text_emb" => &emb, "style_ttl" => &ttl, "latent_mask" => &lat_mask, "text_mask" => &mask, "current_step" => &step, "total_step" => &total })
                .map_err(bad)?;
            x = o["denoised_latent"].try_extract_tensor::<f32>().map_err(bad)?.1.to_vec();
        }
        let x = Tensor::from_array(([1, DIM, len], x)).map_err(bad)?;
        let o = self.vocoder.run(ort::inputs! { "latent" => &x }).map_err(bad)?;
        let wav = o["wav_tts"].try_extract_tensor::<f32>().map_err(bad)?.1;
        Ok(pcm(&tidy(&wav[..samples.min(wav.len())])))
    }
}

fn tidy(wav: &[f32]) -> Vec<f32> {
    const FRAME: usize = RATE / 100;
    let k = 1.0 - std::f32::consts::TAU * 70.0 / RATE as f32;
    let (mut px, mut py) = (0.0f32, 0.0f32);
    let mut out: Vec<f32> = wav
        .iter()
        .map(|&x| {
            py = k * (py + x - px);
            px = x;
            py
        })
        .collect();
    let rms: Vec<f32> = out.chunks(FRAME).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let floor = (rms.iter().copied().fold(0.0, f32::max) * 0.02).max(0.0015);
    let loud: Vec<bool> = rms.iter().map(|r| *r > floor).collect();
    let (Some(first), Some(last)) = (loud.iter().position(|l| *l), loud.iter().rposition(|l| *l)) else { return out };
    let near = |i: usize| loud[i.saturating_sub(5)..(i + 3).min(loud.len())].iter().any(|l| *l);
    let step = 1.0 / (RATE as f32 * 0.03);
    let mut g = 0.0f32;
    for (i, v) in out.iter_mut().enumerate() {
        let want = if near(i / FRAME) { 1.0 } else { 0.0 };
        g += (want - g).clamp(-step, step * 3.0);
        *v *= g * g * (3.0 - 2.0 * g);
    }
    let (from, to) = (first.saturating_sub(3) * FRAME, ((last + 11) * FRAME).min(out.len()));
    out[from..to].to_vec()
}

fn pcm(wav: &[f32]) -> Vec<u8> {
    let fade = RATE / 200;
    let n = wav.len();
    wav.iter()
        .enumerate()
        .flat_map(|(i, v)| {
            let g = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
            (((v * g).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()
        })
        .collect()
}

fn noise(n: usize) -> Vec<f32> {
    let mut s = uuid::Uuid::new_v4().as_u128() as u64 | 1;
    let mut unit = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        ((s >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    (0..n).map(|_| ((-2.0 * unit().ln()).sqrt() * (std::f64::consts::TAU * unit()).cos()) as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prepares_text() {
        assert_eq!(prepare("Hi  there \u{2014} it\u{2019}s <b>me</b>", "en"), "<en>Hi there - it's b me b.</en>");
        assert_eq!(prepare("Really ?", "en"), "<en>Really?</en>");
    }
    #[test]
    fn noise_is_normal() {
        let v = noise(20_000);
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32;
        assert!(mean.abs() < 0.03 && (var - 1.0).abs() < 0.05, "{mean} {var}");
    }
    #[test]
    fn no_tone_is_left_around_the_words() {
        let tone = |i: usize| (i as f32 * 860.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.002;
        let word = |i: usize| (i as f32 * 200.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.3;
        let s: Vec<f32> = (0..RATE * 2).map(|i| tone(i) + if (RATE / 2..RATE).contains(&i) { word(i) } else { 0.0 }).collect();
        let t = tidy(&s);
        assert!((0.5..0.7).contains(&(t.len() as f32 / RATE as f32)), "{}", t.len());
        assert!(t[t.len() - RATE / 50..].iter().all(|v| v.abs() < 1e-4));
        assert!(t[RATE / 10..RATE / 10 + 400].iter().any(|v| *v > 0.28));
    }
    #[test]
    fn sound_fades_at_both_ends() {
        let b = pcm(&[1.0; 1000]);
        let s: Vec<i16> = b.chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!((s.len(), s[0], s[999], s[500]), (1000, 0, 0, 32767));
    }
}
