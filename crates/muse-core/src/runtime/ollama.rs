// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use super::*;
use crate::{net::*, util::*};
use parking_lot::{Mutex, RwLock};
use reqwest::Method;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Ollama {
    pub net: Net,
    pub settings: Arc<RwLock<Settings>>,
    child: Mutex<Option<tokio::process::Child>>,
}

fn keep_alive(minutes: u32) -> Value {
    if minutes == 0 { json!(-1) } else { json!(format!("{minutes}m")) }
}

impl Ollama {
    pub fn new(net: Net, settings: Arc<RwLock<Settings>>) -> Self {
        Self { net, settings, child: Default::default() }
    }
    fn url(&self, p: &str) -> String {
        format!("{}{p}", self.settings.read().ollama_url)
    }
    async fn json(&self, m: Method, p: &str, body: Option<Value>, secs: u64) -> Result<Value> {
        let mut rb = self.net.server(m, &self.url(p))?.timeout(Duration::from_secs(secs));
        if let Some(b) = body {
            rb = rb.json(&b);
        }
        let b = read_capped(send(rb).await?, 32 << 20).await?;
        if b.is_empty() { Ok(Value::Null) } else { Ok(serde_json::from_slice(&b)?) }
    }

    pub fn find_binary() -> Option<PathBuf> {
        let mut c: Vec<PathBuf> = vec![];
        if cfg!(windows) {
            for (v, p) in [("LOCALAPPDATA", r"Programs\Ollama\ollama.exe"), ("ProgramFiles", r"Ollama\ollama.exe")] {
                if let Some(d) = std::env::var_os(v) {
                    c.push(PathBuf::from(d).join(p));
                }
            }
        }
        c.into_iter().find(|p| p.is_file()).or_else(|| find_on_path("ollama"))
    }

    pub async fn start(&self) -> Result<()> {
        if self.version().await.is_ok() {
            return Ok(());
        }
        if !crate::settings::is_loopback(&self.settings.read().ollama_url) {
            return Err(Error::Invalid("The configured Ollama server is on another computer, so it must be started there.".into()));
        }
        let bin = Self::find_binary().ok_or_else(|| Error::NotFound("Ollama is not installed.".into()))?;
        let host = self.settings.read().ollama_url.clone();
        let child = quiet_command(&bin)
            .arg("serve")
            .env("OLLAMA_HOST", host)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| Error::Runtime(format!("Ollama could not be started: {e}")))?;
        crate::runtime::llamacpp::tie_to_app(&child);
        *self.child.lock() = Some(child);
        for _ in 0..60 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if self.version().await.is_ok() {
                return Ok(());
            }
            if let Some(Ok(Some(st))) = self.child.lock().as_mut().map(|c| c.try_wait()) {
                return Err(Error::Runtime(format!("Ollama stopped right after starting ({st}).")));
            }
        }
        Err(Error::Runtime("Ollama did not answer within 15 seconds.".into()))
    }

    pub async fn stop(&self) -> Result<()> {
        let c = self.child.lock().take();
        match c {
            Some(mut c) => {
                let _ = c.kill().await;
                Ok(())
            }
            None => Err(Error::Invalid("Ollama was not started by Fluffin. Quit it from its icon in the notification area.".into())),
        }
    }
    pub fn kill_now(&self) {
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.start_kill();
        }
    }

    pub async fn version(&self) -> Result<String> {
        let v = self.json(Method::GET, "/api/version", None, 3).await?;
        v["version"].as_str().map(String::from).ok_or_else(|| Error::Runtime("A different program is using the Ollama address.".into()))
    }

    pub async fn delete(&self, name: &str) -> Result<()> {
        if !crate::catalog::ollama::valid_name(name) {
            return Err(Error::Invalid("That is not a valid model name.".into()));
        }
        self.json(Method::DELETE, "/api/delete", Some(json!({"model": name})), 60).await.map(|_| ())
    }

    pub async fn show(&self, name: &str) -> Result<Value> {
        self.json(Method::POST, "/api/show", Some(json!({"model": name})), 15).await
    }

    fn options(o: &LoadOptions) -> Value {
        let mut v = json!({"num_ctx": o.context});
        match o.offload.as_str() {
            "off" => v["num_gpu"] = json!(0),
            "max" => v["num_gpu"] = json!(999),
            "custom" => v["num_gpu"] = json!(o.layers),
            _ => {}
        }
        if o.threads > 0 {
            v["num_thread"] = json!(o.threads);
        }
        v
    }
}

fn is_cloud(m: &Value) -> bool {
    let set = |k: &str| m[k].as_str().is_some_and(|s| !s.is_empty());
    set("remote_host") || set("remote_model") || m["name"].as_str().is_some_and(|n| n.ends_with("-cloud") || n.ends_with(":cloud"))
}

pub fn parse_models(v: &Value) -> Vec<LocalModel> {
    v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| !is_cloud(m))
        .filter_map(|m| {
            let name = m["name"].as_str()?;
            let d = &m["details"];
            let caps: Option<Vec<&str>> = m["capabilities"].as_array().map(|a| a.iter().filter_map(|c| c.as_str()).collect());
            let fam = d["families"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>()).unwrap_or_default();
            let has = |c: &str| caps.as_ref().map(|x| x.contains(&c));
            Some(LocalModel {
                reference: format!("ollama:{name}"),
                runtime: "ollama".into(),
                id: name.into(),
                name: name.trim_end_matches(":latest").into(),
                size: m["size"].as_u64(),
                quant: d["quantization_level"].as_str().filter(|s| !s.is_empty() && *s != "unknown").map(String::from),
                params: d["parameter_size"].as_str().filter(|s| !s.is_empty()).map(String::from),
                architecture: d["family"].as_str().filter(|s| !s.is_empty()).map(String::from),
                context_length: d["context_length"].as_u64(),
                vision: has("vision").unwrap_or_else(|| fam.contains(&"clip") || fam.contains(&"mllama")),
                chat: has("completion").unwrap_or_else(|| !fam.iter().any(|f| f.contains("bert"))),
                digest: m["digest"].as_str().map(String::from),
                modified_at: m["modified_at"].as_str().map(String::from),
                key: Some(format!("ollama:{}", name.split(':').next().unwrap_or(name))),
                removable: true,
                ..Default::default()
            })
        })
        .collect()
}

#[async_trait]
impl Runtime for Ollama {
    fn id(&self) -> &str {
        "ollama"
    }

    async fn status(&self) -> RuntimeStatus {
        let bin = Self::find_binary();
        let ver = self.version().await;
        let running = ver.is_ok();
        let managed = self.child.lock().as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
        RuntimeStatus { outdated: false,
            id: "ollama".into(),
            name: "Ollama".into(),
            installed: running || bin.is_some(),
            running,
            detail: match (&ver, &bin) {
                (Ok(_), _) if managed => "Running, started by Fluffin".into(),
                (Ok(_), _) => "Running".into(),
                (_, Some(_)) => "Installed, not running".into(),
                (Err(Error::Runtime(m)), _) => m.clone(),
                _ => "Not installed".into(),
            },
            version: ver.ok(),
            can_start: !running && bin.is_some(),
            path: bin.map(|p| p.to_string_lossy().into()),
            managed,
            optional: false,
        }
    }

    async fn models(&self) -> Result<Vec<LocalModel>> {
        let mut list = parse_models(&self.json(Method::GET, "/api/tags", None, 10).await?);
        let extra = futures_util::future::join_all(list.iter().map(|m| self.show(&m.id))).await;
        for (m, e) in list.iter_mut().zip(extra) {
            let Ok(v) = e else { continue };
            if let Some(info) = v["model_info"].as_object() {
                m.context_length = info.iter().find(|(k, _)| k.ends_with(".context_length")).and_then(|(_, v)| v.as_u64()).or(m.context_length);
            }
            if let Some(c) = v["capabilities"].as_array() {
                let has = |x: &str| c.iter().any(|c| c == x);
                m.vision = has("vision");
                m.chat = has("completion");
            }
            m.license = v["license"].as_str().and_then(|l| l.lines().map(str::trim).find(|l| !l.is_empty()).map(|l| l.chars().take(80).collect()));
        }
        Ok(list)
    }

    async fn loaded(&self) -> Result<Vec<LoadedModel>> {
        let v = self.json(Method::GET, "/api/ps", None, 5).await?;
        Ok(v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let n = m["name"].as_str()?;
                Some(LoadedModel {
                    reference: format!("ollama:{n}"),
                    name: n.into(),
                    memory: m["size"].as_u64(),
                    vram: m["size_vram"].as_u64(),
                    context: m["context_length"].as_u64(),
                    detail: None,
                })
            })
            .collect())
    }

    async fn load(&self, model: &str, o: &LoadOptions, cancel: &CancellationToken) -> Result<Option<f64>> {
        let was = self.loaded().await.unwrap_or_default().iter().any(|l| l.name == model && l.context.is_none_or(|c| c == o.context as u64));
        let t = Instant::now();
        let body = json!({"model": model, "stream": false, "keep_alive": keep_alive(o.keep_minutes), "options": Self::options(o)});
        tokio::select! {
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            r = self.json(Method::POST, "/api/generate", Some(body), 900) => { r?; }
        }
        Ok((!was).then(|| t.elapsed().as_secs_f64() * 1000.0))
    }

    async fn unload(&self, model: &str) -> Result<()> {
        self.json(Method::POST, "/api/generate", Some(json!({"model": model, "keep_alive": 0, "stream": false})), 30).await?;
        for _ in 0..40 {
            if !self.loaded().await?.iter().any(|l| l.name == model) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Ok(())
    }

    async fn chat(&self, req: &ChatRequest, on: OnChunk<'_>, cancel: &CancellationToken) -> Result<ChatStats> {
        let mut opt = Self::options(&req.load);
        for (k, v) in [("temperature", req.temperature.map(|x| json!(x))), ("top_p", req.top_p.map(|x| json!(x))), ("num_predict", req.max_tokens.map(|x| json!(x))), ("seed", req.seed.map(|x| json!(x)))] {
            if let Some(v) = v {
                opt[k] = v;
            }
        }
        let msgs: Vec<Value> = req
            .messages
            .iter()
            .map(|m| {
                let mut v = json!({"role": m.role, "content": m.content});
                if !m.images.is_empty() {
                    v["images"] = json!(m.images);
                }
                if let Some(c) = &m.answers {
                    v["tool_name"] = json!(c.name);
                }
                if !m.calls.is_empty() {
                    v["tool_calls"] = m.calls.iter().map(|c| json!({"function": {"name": c.name, "arguments": serde_json::from_str::<Value>(&c.args).unwrap_or(json!({}))}})).collect();
                }
                v
            })
            .collect();
        let mut body = json!({"model": req.model, "messages": msgs, "stream": true, "keep_alive": keep_alive(req.load.keep_minutes), "options": opt});
        if !req.tools.is_empty() {
            body["tools"] = json!(req.tools);
        }
        if matches!(req.thinking.as_str(), "none" | "quick") {
            body["think"] = json!(false);
        }
        let t = Instant::now();
        let ask = |body: &Value| -> Result<_> { Ok(send(self.net.server(Method::POST, &self.url("/api/chat"))?.json(body))) };
        let resp = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = ask(&body)? => r };
        let resp = match resp {
            Err(Error::Http { status: 400, .. }) if body.get("think").is_some() => {
                body.as_object_mut().map(|o| o.remove("think"));
                tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = ask(&body)? => r? }
            }
            r => r?,
        };
        let mut lines = Lines::new(resp);
        let mut st = ChatStats { context: Some(req.load.context as u64), engine_timed: true, ..Default::default() };
        loop {
            let l = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), l = lines.next() => l? };
            let Some(l) = l else { return Err(Error::Runtime("Ollama closed the connection before finishing. It may have run out of memory.".into())) };
            let v: Value = serde_json::from_str(&l)?;
            if let Some(e) = v["error"].as_str() {
                return Err(Error::Runtime(format!("Ollama: {e}")));
            }
            for (k, reasoning) in [("thinking", true), ("content", false)] {
                if let Some(s) = v["message"][k].as_str().filter(|s| !s.is_empty()) {
                    st.ttft_ms.get_or_insert_with(|| t.elapsed().as_secs_f64() * 1000.0);
                    on(if reasoning { Chunk::Reasoning(s.into()) } else { Chunk::Text(s.into()) });
                }
            }
            for c in v["message"]["tool_calls"].as_array().into_iter().flatten() {
                let f = &c["function"];
                on(Chunk::Call(Call { id: crate::util::new_id(), name: f["name"].as_str().unwrap_or("").into(), args: f["arguments"].to_string() }));
            }
            if v["done"] == true {
                let ms = |k: &str| v[k].as_f64().map(|n| n / 1e6);
                st.prompt_tokens = v["prompt_eval_count"].as_u64();
                st.prompt_ms = ms("prompt_eval_duration");
                st.output_tokens = v["eval_count"].as_u64();
                st.output_ms = ms("eval_duration");
                st.tokens_per_second = match (st.output_tokens, st.output_ms) { (Some(n), Some(d)) if d > 0.0 => Some(n as f64 / d * 1000.0), _ => None };
                st.finish = v["done_reason"].as_str().map(String::from);
                return Ok(st);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hides_cloud_models_and_reads_details() {
        let v = json!({"models":[
            {"name":"llama3.2:1b","size":1321098329u64,"digest":"baf6","details":{"family":"llama","families":["llama"],"parameter_size":"1.2B","quantization_level":"Q8_0"}},
            {"name":"nomic-embed-text:latest","details":{"family":"nomic-bert","families":["nomic-bert"]}},
            {"name":"gpt-oss:120b-cloud","size":384},{"name":"x:latest","remote_host":"https://ollama.com:443","remote_model":"x"}]});
        let m = parse_models(&v);
        assert_eq!(m.iter().map(|m| (m.name.as_str(), m.chat)).collect::<Vec<_>>(), [("llama3.2:1b", true), ("nomic-embed-text", false)]);
        assert!(parse_models(&json!({})).is_empty());
    }
    #[test]
    fn offload_options() {
        let o = |s: &str| LoadOptions { context: 4096, offload: s.into(), layers: 7, threads: 0, keep_minutes: 5 };
        assert_eq!(Ollama::options(&o("auto")), json!({"num_ctx":4096}));
        assert_eq!(Ollama::options(&o("off"))["num_gpu"], 0);
        assert_eq!(Ollama::options(&o("custom"))["num_gpu"], 7);
    }
}
