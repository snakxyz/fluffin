//! Inference engines. Each one is an adapter behind the `Runtime` trait, so new engines
//! can be added without touching chat, benchmarks or the interface.
pub mod install;
pub mod llamacpp;
pub mod ollama;
pub mod openai;

use crate::{error::*, net::net_err, settings::Settings};
use async_trait::async_trait;
use futures_util::{stream::BoxStream, StreamExt};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RuntimeStatus {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub running: bool,
    /// Installed by Muse AI and too old for some Muse models.
    pub outdated: bool,
    pub version: Option<String>,
    pub detail: String,
    pub path: Option<String>,
    /// Started by Muse AI, so Muse AI may stop it.
    pub managed: bool,
    pub can_start: bool,
    pub optional: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalModel {
    /// "<runtime>:<id>", unique across engines.
    pub reference: String,
    pub runtime: String,
    pub id: String,
    pub name: String,
    pub size: Option<u64>,
    pub quant: Option<String>,
    pub params: Option<String>,
    pub architecture: Option<String>,
    pub context_length: Option<u64>,
    pub vision: bool,
    pub chat: bool,
    pub digest: Option<String>,
    pub modified_at: Option<String>,
    pub path: Option<String>,
    pub key: Option<String>,
    pub license: Option<String>,
    pub removable: bool,
    pub managed: bool,
    /// Set when the files this entry points to are gone.
    pub missing: bool,
    /// Set when the model needs more memory than this computer has.
    pub too_big: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoadedModel {
    pub reference: String,
    pub name: String,
    pub memory: Option<u64>,
    pub vram: Option<u64>,
    pub context: Option<u64>,
    pub detail: Option<String>,
}

/// How to load a model. Two equal values mean no reload is needed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LoadOptions {
    pub context: u32,
    /// "auto", "max", "custom" or "off"
    pub offload: String,
    pub layers: u32,
    pub threads: u32,
    pub keep_minutes: u32,
}

impl LoadOptions {
    pub fn new(s: &Settings, context: Option<u32>) -> Self {
        Self {
            context: context.unwrap_or(s.default_context).clamp(512, s.max_context),
            offload: s.gpu_offload.clone(),
            layers: s.gpu_layers,
            threads: s.cpu_threads,
            keep_minutes: s.keep_loaded_minutes,
        }
    }
}

/// A model's request to use a tool.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    /// JSON text, exactly as the model wrote it.
    pub args: String,
}

#[derive(Debug, Clone, Default)]
pub struct Msg {
    pub role: String,
    pub content: String,
    /// Base64 image data without a data-URL prefix.
    pub images: Vec<String>,
    /// Tools an assistant message asked for.
    pub calls: Vec<Call>,
    /// For a message with the role "tool": the call it answers.
    pub answers: Option<Call>,
}

#[derive(Debug, Clone, Default)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Msg>,
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub max_tokens: Option<u32>,
    pub seed: Option<i64>,
    pub load: LoadOptions,
    /// Tool definitions in the format of the OpenAI interface, which all engines accept.
    pub tools: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Chunk {
    Text(String),
    Reasoning(String),
    Call(Call),
    /// How much of the conversation the engine has read before it starts to write, from 0 to 1.
    Reading(f32),
}

/// Measurements for one reply. `engine_timed` says whether the engine reported token
/// timings itself or Muse AI measured them from the stream.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatStats {
    pub load_ms: Option<f64>,
    pub ttft_ms: Option<f64>,
    pub prompt_tokens: Option<u64>,
    pub prompt_ms: Option<f64>,
    pub output_tokens: Option<u64>,
    pub output_ms: Option<f64>,
    pub tokens_per_second: Option<f64>,
    pub engine_timed: bool,
    pub finish: Option<String>,
    pub context: Option<u64>,
    pub trimmed: usize,
}

pub type OnChunk<'a> = &'a mut (dyn FnMut(Chunk) + Send);

#[async_trait]
pub trait Runtime: Send + Sync {
    fn id(&self) -> &str;
    async fn status(&self) -> RuntimeStatus;
    async fn models(&self) -> Result<Vec<LocalModel>>;
    async fn loaded(&self) -> Result<Vec<LoadedModel>>;
    /// Bring the model into memory. Returns the time it took, or None if it was already there.
    async fn load(&self, model: &str, o: &LoadOptions, cancel: &CancellationToken) -> Result<Option<f64>>;
    async fn unload(&self, model: &str) -> Result<()>;
    async fn chat(&self, req: &ChatRequest, on: OnChunk<'_>, cancel: &CancellationToken) -> Result<ChatStats>;
}

pub fn split_ref(r: &str) -> Result<(&str, &str)> {
    r.split_once(':').filter(|(a, b)| !a.is_empty() && !b.is_empty()).ok_or_else(|| Error::Invalid("Choose a model first.".into()))
}

/// Reads a streaming response line by line without splitting UTF-8 characters.
pub struct Lines {
    s: BoxStream<'static, reqwest::Result<Vec<u8>>>,
    buf: Vec<u8>,
    host: String,
    end: bool,
}

impl Lines {
    pub fn new(r: reqwest::Response) -> Self {
        let host = r.url().host_str().unwrap_or("server").to_string();
        Self { s: r.bytes_stream().map(|b| b.map(|b| b.to_vec())).boxed(), buf: vec![], host, end: false }
    }
    pub async fn next(&mut self) -> Result<Option<String>> {
        loop {
            if let Some(i) = self.buf.iter().position(|b| *b == b'\n') {
                let l: Vec<u8> = self.buf.drain(..=i).collect();
                let l = String::from_utf8_lossy(&l).trim().to_string();
                if !l.is_empty() {
                    return Ok(Some(l));
                }
                continue;
            }
            if self.end {
                let l = String::from_utf8_lossy(&std::mem::take(&mut self.buf)).trim().to_string();
                return Ok(Some(l).filter(|l| !l.is_empty()));
            }
            match self.s.next().await {
                Some(Ok(b)) => {
                    self.buf.extend(b);
                    if self.buf.len() > 32 << 20 {
                        return Err(Error::Runtime("The model server sent an oversized message.".into()));
                    }
                }
                Some(Err(e)) => return Err(net_err(&self.host, e)),
                None => self.end = true,
            }
        }
    }
}
