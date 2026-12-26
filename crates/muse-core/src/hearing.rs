// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{error::*, events::Events, extensions::download, net::*, runtime::{install, llamacpp::tie_to_app}, util::*};
use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const MODEL: (&str, u64, &str) = ("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin", 59_707_625, "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898");
const PROGRAM_SIZE: u64 = 8 << 20;
const MAX_WAV: usize = 16_000 * 2 * 90;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HearingStatus {
    pub ready: bool,
    pub download: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Heard {
    pub text: String,
    pub language: String,
}

struct Server {
    child: tokio::process::Child,
    url: String,
}

pub struct Hearing {
    net: Net,
    events: Events,
    programs: PathBuf,
    dir: PathBuf,
    server: tokio::sync::Mutex<Option<Server>>,
}

const EXE: &str = if cfg!(windows) { "whisper-server.exe" } else { "whisper-server" };

impl Hearing {
    pub fn new(net: Net, events: Events, programs: PathBuf, dir: PathBuf) -> Self {
        Self { net, events, programs, dir, server: Default::default() }
    }
    fn program(&self) -> Option<PathBuf> {
        install::newest(&self.programs, EXE).or_else(|| find_on_path("whisper-server"))
    }
    fn model(&self) -> PathBuf {
        self.dir.join("ggml-base-q5_1.bin")
    }
    fn has_model(&self) -> bool {
        std::fs::metadata(self.model()).is_ok_and(|m| m.len() == MODEL.1)
    }
    pub fn status(&self) -> HearingStatus {
        let (p, m) = (self.program().is_some(), self.has_model());
        HearingStatus { ready: p && m, download: if p { 0 } else { PROGRAM_SIZE } + if m { 0 } else { MODEL.1 } }
    }
    pub async fn fetch_model(&self, cancel: &CancellationToken) -> Result<()> {
        if self.has_model() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        crate::downloads::check_space(&self.dir, MODEL.1)?;
        let tmp = self.dir.join("ggml-base-q5_1.part");
        let r = download(&self.net, MODEL.0, MODEL.1, MODEL.2, &tmp, cancel, &mut |done| self.events.emit("runtime:install", &install::Progress { id: "whisper", done, total: MODEL.1, step: "download" })).await;
        if let Err(e) = r {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(std::fs::rename(&tmp, self.model())?)
    }

    pub async fn start(&self) -> Result<()> {
        let mut g = self.server.lock().await;
        if g.as_mut().is_some_and(|s| matches!(s.child.try_wait(), Ok(None))) {
            return Ok(());
        }
        let bin = self.program().filter(|_| self.has_model()).ok_or_else(|| Error::NotFound("Hearing is not set up yet.".into()))?;
        let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let path = format!("/{}", new_id());
        let threads = (std::thread::available_parallelism().map_or(4, |n| n.get()) / 2).clamp(2, 8);
        let mut c = background_command(&bin);
        c.args(["--host", "127.0.0.1", "--port", &port.to_string(), "--inference-path", &path, "-l", "auto", "-t", &threads.to_string(), "-sns"]).arg("-m").arg(self.model());
        if let Some(d) = bin.parent() {
            c.current_dir(d);
        }
        c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        let mut child = c.spawn().map_err(|e| Error::Runtime(format!("The hearing program could not be started: {e}")))?;
        tie_to_app(&child);
        let base = format!("http://127.0.0.1:{port}");
        let t = Instant::now();
        loop {
            tokio::time::sleep(Duration::from_millis(80)).await;
            if let Some(s) = child.try_wait()? {
                return Err(Error::Runtime(format!("The hearing program stopped while starting ({s}).")));
            }
            if self.net.server(reqwest::Method::GET, &format!("{base}/"))?.timeout(Duration::from_secs(2)).send().await.is_ok() {
                break;
            }
            if t.elapsed() > Duration::from_secs(60) {
                let _ = child.kill().await;
                return Err(Error::Runtime("The hearing program did not start.".into()));
            }
        }
        *g = Some(Server { child, url: format!("{base}{path}") });
        Ok(())
    }

    pub async fn stop(&self) {
        if let Some(mut s) = self.server.lock().await.take() {
            let _ = s.child.kill().await;
        }
    }
    pub fn kill_now(&self) {
        if let Ok(mut g) = self.server.try_lock() {
            if let Some(mut s) = g.take() {
                let _ = s.child.start_kill();
            }
        }
    }

    pub async fn hear(&self, wav: Vec<u8>) -> Result<Heard> {
        if wav.len() < 1000 || wav.len() > MAX_WAV || !wav.starts_with(b"RIFF") {
            return Err(Error::Invalid("That recording cannot be used.".into()));
        }
        self.start().await?;
        let url = self.server.lock().await.as_ref().map(|s| s.url.clone()).ok_or_else(|| Error::Runtime("Hearing was turned off.".into()))?;
        let mark = format!("muse{}", new_id().replace('-', ""));
        let mut body = vec![];
        let seconds = wav.len() as f64 / 32000.0;
        let window = ((seconds * 50.0) as u32 + 128).clamp(512, 1500).next_multiple_of(64).min(1500).to_string();
        for (k, v) in [("response_format", "verbose_json"), ("temperature", "0.0"), ("language", "auto"), ("audio_ctx", window.as_str())] {
            body.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes());
        }
        body.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n").bytes());
        body.extend(wav);
        body.extend(format!("\r\n--{mark}--\r\n").bytes());
        let rb = self.net.server(reqwest::Method::POST, &url)?.header("Content-Type", format!("multipart/form-data; boundary={mark}")).body(body).timeout(Duration::from_secs(60));
        let v: serde_json::Value = serde_json::from_slice(&read_capped(send(rb).await?, 4 << 20).await?)?;
        if let Some(e) = v["error"].as_str() {
            return Err(Error::Runtime(e.into()));
        }
        Ok(Heard { text: clean(v["text"].as_str().unwrap_or("")), language: v["language"].as_str().or(v["detected_language"].as_str()).unwrap_or("").into() })
    }
}

fn clean(t: &str) -> String {
    static NOISE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"\[[^\]]*\]|\([^)]*\)|\*[^*]*\*|♪").unwrap());
    let t = NOISE.replace_all(t, " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let bare = t.to_lowercase();
    let bare = bare.trim_matches(|c: char| !c.is_alphanumeric());
    if bare.is_empty() || matches!(bare, "you" | "thank you for watching" | "thanks for watching" | "subtitles by the amara.org community") { String::new() } else { t }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noise_is_not_speech() {
        assert_eq!(clean(" [BLANK_AUDIO] "), "");
        assert_eq!(clean("(music playing)"), "");
        assert_eq!(clean(" Thanks for watching!"), "");
        assert_eq!(clean(" Hello [noise] there.\n How are you?"), "Hello there. How are you?");
    }
}
