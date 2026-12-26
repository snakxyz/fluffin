// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{compat::*, db::Db, error::*, events::Events, installed::*, runtime::{install, llamacpp::tie_to_app, *}, settings::Settings, util::*};
use async_trait::async_trait;
use parking_lot::{Mutex, RwLock};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

pub const ID: &str = "sdcpp";

pub struct Part {
    pub role: &'static str,
    pub flag: &'static str,
    pub repo: &'static str,
    pub path: &'static str,
    pub size: u64,
}

pub struct Recipe {
    pub id: &'static str,
    pub kind: &'static str,
    pub repos: &'static [&'static str],
    pub main_flag: &'static str,
    pub params: u64,
    pub fixed_size: Option<u64>,
    pub license: &'static str,
    pub parts: &'static [Part],
    pub width: u32,
    pub height: u32,
    pub multiple: u32,
    pub steps: u32,
    pub args: &'static [&'static str],
    pub work: u64,
    pub rank: u8,
}

const MB: u64 = 1 << 20;
const QWEN3_4B: Part = Part { role: "Text reader", flag: "--llm", repo: "unsloth/Qwen3-4B-GGUF", path: "Qwen3-4B-Q4_K_M.gguf", size: 2382 * MB };
const UMT5: Part = Part { role: "Text reader", flag: "--t5xxl", repo: "city96/umt5-xxl-encoder-gguf", path: "umt5-xxl-encoder-Q4_K_M.gguf", size: 3486 * MB };

pub const RECIPES: &[Recipe] = &[
    Recipe {
        id: "sd15", kind: "image", repos: &["second-state/stable-diffusion-v1-5-GGUF"], main_flag: "-m", params: 1_066_000_000, fixed_size: Some(1494 * MB), license: "creativeml-openrail-m",
        parts: &[], width: 512, height: 512, multiple: 64, steps: 20, args: &["--cfg-scale", "7.5"], work: 700 * MB, rank: 1,
    },
    Recipe {
        id: "klein-4b", kind: "image", repos: &["leejet/FLUX.2-klein-4B-GGUF", "unsloth/FLUX.2-klein-4B-GGUF"], main_flag: "--diffusion-model", params: 3_876_000_000, fixed_size: None, license: "apache-2.0",
        parts: &[QWEN3_4B, Part { role: "Picture decoder", flag: "--vae", repo: "Comfy-Org/flux2-klein-4B", path: "split_files/vae/flux2-vae.safetensors", size: 321 * MB }],
        width: 1024, height: 1024, multiple: 16, steps: 4, args: &["--cfg-scale", "1", "--sampling-method", "euler"], work: 1400 * MB, rank: 3,
    },
    Recipe {
        id: "z-image-turbo", kind: "image", repos: &["leejet/Z-Image-Turbo-GGUF", "unsloth/Z-Image-Turbo-GGUF"], main_flag: "--diffusion-model", params: 6_155_000_000, fixed_size: None, license: "apache-2.0",
        parts: &[QWEN3_4B, Part { role: "Picture decoder", flag: "--vae", repo: "Comfy-Org/z_image_turbo", path: "split_files/vae/ae.safetensors", size: 320 * MB }],
        width: 1024, height: 1024, multiple: 16, steps: 8, args: &["--cfg-scale", "1", "--sampling-method", "euler"], work: 1500 * MB, rank: 4,
    },
    Recipe {
        id: "qwen-image-21-turbo", kind: "image", repos: &["unsloth/Qwen-Image-2.1-Turbo-GGUF"], main_flag: "--diffusion-model", params: 7_100_000_000, fixed_size: None, license: "other",
        parts: &[
            Part { role: "Text reader", flag: "--llm", repo: "Qwen/Qwen3-VL-8B-Instruct-GGUF", path: "Qwen3VL-8B-Instruct-Q4_K_M.gguf", size: 4795 * MB },
            Part { role: "Picture decoder", flag: "--vae", repo: "Comfy-Org/Qwen-Image-2.1", path: "vae/qwen_image_2.1_vae_bf16.safetensors", size: 644 * MB },
        ],
        width: 1024, height: 1024, multiple: 32, steps: 8, args: &["--cfg-scale", "1", "--sampling-method", "euler", "--sigmas", "qwen-image-2.1-turbo"], work: 1800 * MB, rank: 5,
    },
    Recipe {
        id: "wan21-1b", kind: "video", repos: &["samuelchristlie/Wan2.1-T2V-1.3B-GGUF"], main_flag: "--diffusion-model", params: 1_419_000_000, fixed_size: None, license: "apache-2.0",
        parts: &[UMT5, Part { role: "Video decoder", flag: "--vae", repo: "Comfy-Org/Wan_2.1_ComfyUI_repackaged", path: "split_files/vae/wan_2.1_vae.safetensors", size: 242 * MB }],
        width: 832, height: 480, multiple: 16, steps: 25, args: &["--cfg-scale", "6", "--sampling-method", "euler", "--flow-shift", "8"], work: 2400 * MB, rank: 1,
    },
    Recipe {
        id: "wan22-5b", kind: "video", repos: &["QuantStack/Wan2.2-TI2V-5B-GGUF", "unsloth/Wan2.2-TI2V-5B-GGUF"], main_flag: "--diffusion-model", params: 5_000_000_000, fixed_size: None, license: "apache-2.0",
        parts: &[UMT5, Part { role: "Video decoder", flag: "--vae", repo: "QuantStack/Wan2.2-TI2V-5B-GGUF", path: "VAE/Wan2.2_VAE.safetensors", size: 1344 * MB }],
        width: 1280, height: 704, multiple: 32, steps: 25, args: &["--cfg-scale", "5", "--sampling-method", "euler", "--flow-shift", "5"], work: 3000 * MB, rank: 2,
    },
];

pub fn recipe_for_repo(repo: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|r| r.repos.iter().any(|x| x.eq_ignore_ascii_case(repo)))
}
pub fn recipe(id: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|r| r.id == id)
}
impl Recipe {
    pub fn fps(&self) -> u32 {
        if self.id == "wan22-5b" { 24 } else { 16 }
    }
    pub fn main_size(&self, bits: f64) -> u64 {
        self.fixed_size.unwrap_or((self.params as f64 * bits / 8.0) as u64)
    }
    pub fn parts_size(&self) -> u64 {
        self.parts.iter().map(|p| p.size).sum()
    }
}

pub fn evaluate_media(r: &Recipe, main: u64, parts: &[u64], exact: bool, needs_download: bool, m: &Machine) -> Compat {
    let weights = main + parts.iter().sum::<u64>();
    let largest = parts.iter().copied().max().unwrap_or(0).max(main);
    let what = if r.kind == "video" { "video" } else { "picture" };
    let total = weights + r.work;
    let peak = largest + r.work;
    let mut c = Compat {
        level: Level::Unknown, headline: String::new(), reasons: vec![], mode: "none", weights, kv_cache: 0, overhead: r.work, total,
        on_gpu: 0, on_ram: total, vram_usable: m.vram_usable, ram_usable: m.ram_usable, ram_available_now: m.ram_available,
        disk_needed: if needs_download { weights } else { 0 }, disk_free: m.disk_free, disk_ok: true, context: 0, size_exact: exact, kv_exact: true,
    };
    let mut why = |tone, text: String| c.reasons.push(Reason { tone, text });
    if m.ram_total == 0 {
        c.headline = "Scan your hardware to see how this model fits.".into();
        return c;
    }
    let gpu = m.gpu_name.as_deref().unwrap_or("your graphics card");
    if weights > m.ram_usable + m.vram_usable {
        c.level = Level::NotRecommended;
        c.headline = "Needs more memory than this computer has.".into();
        why("bad", format!("Its files take {}, and {} is usable.", human_bytes(weights), human_bytes(m.ram_usable + m.vram_usable)));
    } else if m.vram_usable == 0 {
        c.mode = "cpu";
        if r.kind == "video" {
            c.level = Level::NotRecommended;
            c.headline = "Making videos needs a graphics card.".into();
            why("bad", "The processor alone would need hours for a few seconds of video.".into());
        } else {
            c.level = Level::Limited;
            c.headline = "Works without a graphics card, but one picture takes many minutes.".into();
            why("warn", "No graphics memory is available for models, so the processor does all the work.".into());
        }
    } else {
        c.mode = if total <= m.vram_usable { "gpu" } else { "hybrid" };
        c.on_gpu = total.min(m.vram_usable);
        c.on_ram = total - c.on_gpu;
        let share = m.vram_usable as f64 / peak as f64;
        if share >= 1.0 {
            c.level = if r.kind == "video" && share < 1.6 { Level::Good } else { Level::Excellent };
            c.headline = format!("Fits {gpu} while it makes a {what}.");
            why("good", format!("Its parts take turns in graphics memory. The largest needs about {} of the {} usable.", human_bytes(peak), human_bytes(m.vram_usable)));
        } else {
            c.level = if share >= 0.6 && r.kind == "image" { Level::Good } else { Level::Limited };
            c.headline = format!("Runs in pieces on {gpu}, so each {what} takes longer.");
            why("warn", format!("Its largest part needs about {}, and {} of graphics memory is usable.", human_bytes(peak), human_bytes(m.vram_usable)));
        }
    }
    if needs_download {
        if let Some(f) = m.disk_free {
            c.disk_ok = weights + DISK_MARGIN <= f;
            if !c.disk_ok {
                c.level = Level::NotRecommended;
                c.headline = "Not enough free disk space.".into();
                c.reasons.insert(0, Reason { tone: "bad", text: format!("The download is {} and {} is free in your model folder.", human_bytes(weights), human_bytes(f)) });
            }
        }
    }
    if !exact {
        c.reasons.push(Reason { tone: "info", text: "Size is estimated until you open the model.".into() });
    }
    c
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Creation {
    pub id: String,
    pub kind: String,
    pub prompt: String,
    pub model: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub seed: i64,
    pub seconds: f64,
    pub file: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MakeRequest {
    pub model: String,
    pub prompt: String,
    pub avoid: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub steps: Option<u32>,
    pub seconds: Option<f32>,
    pub seed: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MakeProgress {
    pub id: String,
    pub stage: &'static str,
    pub step: u32,
    pub steps: u32,
    pub eta_seconds: Option<u64>,
    pub preview: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaModel {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub size: u64,
    pub quant: Option<String>,
    pub width: u32,
    pub height: u32,
    pub multiple: u32,
    pub steps: u32,
    pub missing: bool,
    pub compat: Compat,
}

pub struct Media {
    db: Arc<Db>,
    events: Events,
    settings: Arc<RwLock<Settings>>,
    managed_dir: PathBuf,
    out_dir: PathBuf,
    current: Mutex<Option<(MakeProgress, CancellationToken)>>,
}

const EXE: &str = if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" };
const WAN_AVOID: &str = "色调艳丽，过曝，静态，细节模糊不清，字幕，风格，作品，画作，画面，静止，整体发灰，最差质量，低质量，JPEG压缩残留，丑陋的，残缺的，多余的手指，画得不好的手部，画得不好的脸部，畸形的，毁容的，形态畸形的肢体，手指融合，静止不动的画面，杂乱的背景，三条腿，背景人很多，倒着走";

impl Media {
    pub fn new(db: Arc<Db>, events: Events, settings: Arc<RwLock<Settings>>, managed_dir: PathBuf, out_dir: PathBuf) -> Self {
        for e in std::fs::read_dir(&out_dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".work-")) {
            let _ = std::fs::remove_file(e.path());
        }
        Self { db, events, settings, managed_dir, out_dir, current: Default::default() }
    }

    pub fn find_binary(&self) -> Option<PathBuf> {
        install::newest(&self.managed_dir, EXE).or_else(|| find_on_path("sd-cli"))
    }

    pub fn models(&self, m: &Machine) -> Result<Vec<MediaModel>> {
        Ok(Store(self.db.clone())
            .list()?
            .into_iter()
            .filter_map(|i| {
                let r = recipe(i.recipe.as_deref()?)?;
                let sizes: Vec<u64> = i.origin.iter().map(|o| o.size).collect();
                let compat = evaluate_media(r, sizes.first().copied().unwrap_or(i.size), sizes.get(1..).unwrap_or(&[]), true, false, m);
                Some(MediaModel { missing: i.files.iter().any(|f| !Path::new(f).is_file()), id: i.id, name: i.name, kind: r.kind.into(), size: i.size, quant: i.quant, width: r.width, height: r.height, multiple: r.multiple, steps: r.steps, compat })
            })
            .collect())
    }

    pub fn progress(&self) -> Option<MakeProgress> {
        self.current.lock().as_ref().map(|c| c.0.clone())
    }
    pub fn cancel(&self) {
        if let Some((_, t)) = &*self.current.lock() {
            t.cancel();
        }
    }
    pub fn busy(&self) -> bool {
        self.current.lock().is_some()
    }

    pub fn list(&self) -> Result<Vec<Creation>> {
        self.db.json_rows("SELECT json FROM creations ORDER BY created_at DESC", [])
    }
    fn get(&self, id: &str) -> Result<Creation> {
        self.db.json_rows("SELECT json FROM creations WHERE id=?1", [id])?.pop().ok_or_else(|| Error::NotFound("That creation no longer exists.".into()))
    }
    pub fn file(&self, id: &str) -> Result<PathBuf> {
        let c = self.get(id)?;
        let p = self.out_dir.join(&c.file);
        if c.file.contains(['/', '\\']) || !p.is_file() {
            return Err(Error::NotFound("The file of this creation is gone.".into()));
        }
        Ok(p)
    }
    pub fn preview(&self) -> Result<Vec<u8>> {
        let id = self.progress().map(|p| p.id).ok_or_else(|| Error::NotFound("Nothing is being made.".into()))?;
        Ok(std::fs::read(self.out_dir.join(format!(".work-{id}-preview.png")))?)
    }
    pub fn delete(&self, id: &str) -> Result<()> {
        if let Ok(p) = self.file(id) {
            std::fs::remove_file(p)?;
        }
        self.db.lock().execute("DELETE FROM creations WHERE id=?1", [id])?;
        self.events.emit("creations:changed", &());
        Ok(())
    }
    pub fn delete_all(&self) -> Result<()> {
        for c in self.list()? {
            self.delete(&c.id)?;
        }
        Ok(())
    }

    pub async fn make(&self, q: MakeRequest) -> Result<Creation> {
        let prompt = q.prompt.trim().chars().take(4000).collect::<String>();
        if prompt.is_empty() {
            return Err(Error::Invalid("Describe what you want to see.".into()));
        }
        let m = Store(self.db.clone()).get(&q.model)?;
        let r = m.recipe.as_deref().and_then(recipe).ok_or_else(|| Error::Invalid("This model cannot make pictures or videos.".into()))?;
        if let Some(f) = m.files.iter().find(|f| !Path::new(f).is_file()) {
            return Err(Error::NotFound(format!("A file of this model is missing: {f}")));
        }
        let bin = self.find_binary().ok_or_else(|| Error::NotFound("The picture and video program is not installed yet.".into()))?;
        std::fs::create_dir_all(&self.out_dir)?;
        let id = new_id();
        let token = CancellationToken::new();
        let snap = |v: Option<u32>, d: u32| v.unwrap_or(d).clamp(256, 1536) / r.multiple * r.multiple;
        let (w, h) = (snap(q.width, r.width), snap(q.height, r.height));
        let steps = q.steps.unwrap_or(r.steps).clamp(1, 60);
        let seed = q.seed.filter(|s| *s >= 0).unwrap_or_else(|| (uuid::Uuid::new_v4().as_u128() % (i32::MAX as u128)) as i64);
        {
            let mut g = self.current.lock();
            if g.is_some() {
                return Err(Error::Invalid("Something is already being made. Wait for it, or stop it first.".into()));
            }
            *g = Some((MakeProgress { id: id.clone(), stage: "starting", steps, ..Default::default() }, token.clone()));
        }
        let video = r.kind == "video";
        let ext = if video { "webm" } else { "png" };
        let out = self.out_dir.join(format!(".work-{id}.{ext}"));
        let preview = self.out_dir.join(format!(".work-{id}-preview.png"));
        let mut c = background_command(&bin);
        if video {
            let frames = ((q.seconds.unwrap_or(2.0).clamp(0.3, 5.0) * r.fps() as f32) as u32 / 4 * 4 + 1).to_string();
            c.args(["-M", "vid_gen", "--fps", &r.fps().to_string(), "--video-frames", &frames]);
        } else {
            c.args(["--preview", "proj", "--preview-interval", "1", "--preview-path"]).arg(&preview);
        }
        c.arg(r.main_flag).arg(&m.path);
        for (p, f) in r.parts.iter().zip(m.files.iter().skip(1)) {
            c.arg(p.flag).arg(f);
        }
        c.args(r.args).args(["-W", &w.to_string(), "-H", &h.to_string(), "--steps", &steps.to_string(), "--seed", &seed.to_string(), "--vae-tiling", "--mmap"]);
        c.args(["--flash-attn", "off,diffusion=on"]);
        c.arg("--prompt").arg(&prompt);
        let mut avoid: String = q.avoid.trim().chars().take(2000).collect();
        if video {
            avoid = if avoid.is_empty() { WAN_AVOID.into() } else { format!("{avoid}, {WAN_AVOID}") };
        }
        if !avoid.is_empty() {
            c.arg("--negative-prompt").arg(&avoid);
        }
        let s = self.settings.read().clone();
        if s.gpu_offload == "off" {
            c.args(["--backend", "cpu"]);
        }
        if s.cpu_threads > 0 {
            c.args(["--threads", &s.cpu_threads.to_string()]);
        }
        if s.strip_metadata {
            c.arg("--disable-image-metadata");
        }
        c.arg("-o").arg(&out);
        if let Some(d) = bin.parent() {
            c.current_dir(d);
        }
        let t = Instant::now();
        let r2 = self.run(c, &token, &preview).await;
        let done = r2.and_then(|()| if std::fs::metadata(&out).is_ok_and(|m| m.len() > 0) { Ok(()) } else { Err(Error::Runtime("The program ended without a result.".into())) });
        let _ = std::fs::remove_file(&preview);
        *self.current.lock() = None;
        let end = done.and_then(|()| {
            let file = format!("{id}.{ext}");
            std::fs::rename(&out, self.out_dir.join(&file))?;
            let c = Creation { id, kind: r.kind.into(), prompt, model: m.name.clone(), width: w, height: h, steps, seed, seconds: t.elapsed().as_secs_f64(), file, created_at: now_iso() };
            self.db.lock().execute("INSERT INTO creations VALUES(?1,?2,?3)", params![c.id, serde_json::to_string(&c)?, c.created_at])?;
            Ok(c)
        });
        let _ = std::fs::remove_file(&out);
        self.events.emit("creations:changed", &());
        end
    }

    async fn run(&self, mut c: tokio::process::Command, token: &CancellationToken, preview: &Path) -> Result<()> {
        c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = c.spawn().map_err(|e| Error::Runtime(format!("The picture program could not be started: {e}")))?;
        tie_to_app(&child);
        let log: Arc<Mutex<VecDeque<String>>> = Default::default();
        let seen: Arc<Mutex<Seen>> = Default::default();
        let mut readers = vec![];
        if let Some(s) = child.stdout.take() {
            readers.push(tokio::spawn(read_lines(s, log.clone(), seen.clone())));
        }
        if let Some(s) = child.stderr.take() {
            readers.push(tokio::spawn(read_lines(s, log.clone(), seen.clone())));
        }
        let mut at = None;
        let mut shown = 0;
        let status = loop {
            tokio::select! {
                _ = token.cancelled() => { let _ = child.kill().await; return Err(Error::Cancelled) }
                s = child.wait() => break s?,
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
            let time = std::fs::metadata(preview).and_then(|m| m.modified()).ok();
            if time.is_some() && time != at {
                at = time;
                shown += 1;
            }
            let s = seen.lock().clone();
            let p = self.current.lock().as_mut().map(|(p, _)| {
                (p.stage, p.step, p.preview) = (s.stage, s.step.min(p.steps), shown);
                p.eta_seconds = s.started.filter(|_| s.step > 0 && s.stage == "drawing").map(|t| (t.elapsed().as_secs_f64() / s.step as f64 * p.steps.saturating_sub(s.step) as f64) as u64);
                p.clone()
            });
            if let Some(p) = p {
                self.events.emit("creations:progress", &p);
            }
        };
        for r in readers {
            let _ = tokio::time::timeout(Duration::from_secs(2), r).await;
        }
        if status.success() {
            return Ok(());
        }
        let log = log.lock();
        tracing::warn!("sd-cli failed ({status}): {}", log.iter().rev().take(12).rev().cloned().collect::<Vec<_>>().join(" | "));
        Err(Error::Runtime(explain(&log, &status.to_string())))
    }
}

#[derive(Clone)]
struct Seen {
    stage: &'static str,
    step: u32,
    started: Option<Instant>,
}
impl Default for Seen {
    fn default() -> Self {
        Self { stage: "loading", step: 0, started: None }
    }
}

fn understand(line: &str, s: &mut Seen) {
    static STEP: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"\|\s*(\d+)/(\d+) - .*(?:s/it|it/s|first step)").unwrap());
    let l = line.to_lowercase();
    if let Some(c) = STEP.captures(line) {
        let n: u32 = c[1].parse().unwrap_or(0);
        if s.stage != "finishing" {
            if s.started.is_none() {
                s.started = Some(Instant::now());
            }
            (s.stage, s.step) = ("drawing", n);
        }
    } else if l.contains("sampling using") || l.contains("generating image") || l.contains("generating video") {
        if s.stage != "finishing" {
            s.stage = "drawing";
        }
    } else if l.contains("sampling completed") || l.contains("decoding") {
        s.stage = "finishing";
    }
}

async fn read_lines(mut s: impl tokio::io::AsyncRead + Unpin, log: Arc<Mutex<VecDeque<String>>>, seen: Arc<Mutex<Seen>>) {
    let mut buf = [0u8; 8192];
    let mut cur = String::new();
    while let Ok(n @ 1..) = s.read(&mut buf).await {
        for ch in String::from_utf8_lossy(&buf[..n]).chars() {
            if ch == '\n' || ch == '\r' {
                let l = cur.trim().to_string();
                cur.clear();
                if l.is_empty() {
                    continue;
                }
                understand(&l, &mut seen.lock());
                let mut g = log.lock();
                if g.len() >= 200 {
                    g.pop_front();
                }
                g.push_back(l);
            } else if cur.len() < 600 {
                cur.push(ch);
            }
        }
    }
}

fn explain(log: &VecDeque<String>, status: &str) -> String {
    let all = log.iter().map(|l| l.to_lowercase()).collect::<Vec<_>>().join("\n");
    if ["out of memory", "failed to allocate", "unable to allocate", "outofdevicememory", "bad_alloc", "not enough memory"].iter().any(|s| all.contains(s)) {
        return "There was not enough memory. Choose a smaller size, or close other programs and try again.".into();
    }
    let line = log.iter().find(|l| l.to_lowercase().contains("error")).or(log.back()).cloned().unwrap_or_default();
    format!("The picture could not be made ({status}). {}", line.chars().take(300).collect::<String>())
}

#[async_trait]
impl Runtime for Media {
    fn id(&self) -> &str {
        ID
    }
    async fn status(&self) -> RuntimeStatus {
        let bin = self.find_binary();
        RuntimeStatus {
            id: ID.into(),
            name: "stable-diffusion.cpp".into(),
            installed: bin.is_some(),
            running: self.busy(),
            detail: if bin.is_some() { "Makes pictures and videos" } else { "Added when you download a picture or video model" }.into(),
            version: bin.as_ref().and_then(|b| b.strip_prefix(&self.managed_dir).ok()?.components().next().map(|c| c.as_os_str().to_string_lossy().into())),
            path: bin.map(|p| p.to_string_lossy().into()),
            managed: true,
            optional: true,
            ..Default::default()
        }
    }
    async fn models(&self) -> Result<Vec<LocalModel>> {
        Ok(Store(self.db.clone())
            .list()?
            .into_iter()
            .filter(|m| m.recipe.is_some())
            .map(|m| LocalModel {
                reference: format!("{ID}:{}", m.id),
                runtime: ID.into(),
                name: m.name,
                size: Some(m.size),
                quant: m.quant,
                chat: false,
                modified_at: Some(m.added_at),
                missing: m.files.iter().any(|f| !Path::new(f).is_file()),
                path: Some(m.path),
                key: m.key,
                license: m.license,
                removable: true,
                managed: m.managed,
                kind: m.recipe.as_deref().and_then(recipe).map(|r| r.kind.to_string()),
                id: m.id,
                ..Default::default()
            })
            .collect())
    }
    async fn loaded(&self) -> Result<Vec<LoadedModel>> {
        Ok(vec![])
    }
    async fn load(&self, _: &str, _: &LoadOptions, _: &CancellationToken) -> Result<Option<f64>> {
        Err(Error::Invalid("Open Create to use this model.".into()))
    }
    async fn unload(&self, _: &str) -> Result<()> {
        Ok(())
    }
    async fn chat(&self, _: &ChatRequest, _: OnChunk<'_>, _: &CancellationToken) -> Result<ChatStats> {
        Err(Error::Invalid("This model makes pictures or videos. Open Create to use it.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::hf;
    fn pc(vram: u64, ram: u64) -> Machine {
        Machine { vram_total: vram << 30, vram_usable: (vram << 30).saturating_sub(800 << 20), gpu_name: (vram > 0).then(|| "Card".into()), ram_total: ram << 30, ram_usable: ram.saturating_sub(3) << 30, ram_available: ram << 29, avx2: true, disk_free: Some(500 << 30), ..Default::default() }
    }
    fn level(id: &str, m: &Machine) -> Level {
        let r = recipe(id).unwrap();
        let p: Vec<u64> = r.parts.iter().map(|p| p.size).collect();
        let c = evaluate_media(r, r.main_size(4.9), &p, true, true, m);
        assert_eq!(c.on_gpu + c.on_ram, c.total);
        c.level
    }
    #[test]
    fn rates_computers() {
        assert_eq!(level("z-image-turbo", &pc(8, 32)), Level::Excellent);
        assert_eq!(level("z-image-turbo", &pc(0, 32)), Level::Limited);
        assert_eq!(level("z-image-turbo", &pc(0, 8)), Level::NotRecommended);
        assert_eq!(level("wan22-5b", &pc(0, 64)), Level::NotRecommended);
        assert!(level("wan22-5b", &pc(12, 32)) >= Level::Good);
    }
    #[test]
    fn reads_progress() {
        let mut s = Seen::default();
        understand("  |==========>                                       | 1/4 - 3.20s/it", &mut s);
        assert_eq!((s.stage, s.step), ("drawing", 1));
        understand("sampling completed, taking 12.9s", &mut s);
        assert_eq!(s.stage, "finishing");
        understand("  |=====| 4/9 - 3.20it/s", &mut s);
        assert_eq!(s.stage, "finishing");
    }
    #[test]
    fn every_part_can_be_found() {
        for r in RECIPES {
            for p in r.parts {
                assert!(hf::valid_repo_id(p.repo) && hf::valid_file_path(p.path), "{}", p.path);
            }
            assert!(r.repos.iter().all(|x| recipe_for_repo(x).unwrap().id == r.id));
        }
    }
}
