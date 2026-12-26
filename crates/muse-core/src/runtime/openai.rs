// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use super::*;
use crate::net::*;
use reqwest::Method;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub struct OpenAi {
    pub id: String,
    pub name: String,
    pub base: String,
    pub key: Option<String>,
    pub net: Net,
}

const HANDS_OVER: &str = "<|start|>assistant";
const NO_THOUGHTS: &str = " to=self<|message|><|eom|><|start|>assistant to=user<|message|>";
const THINKS_ALOUD: &str = "# Valid recipients: \"self\"";

impl OpenAi {
    fn req(&self, m: Method, p: &str) -> Result<reqwest::RequestBuilder> {
        let rb = self.net.server(m, &format!("{}{p}", self.base))?;
        Ok(match &self.key {
            Some(k) => rb.bearer_auth(k),
            None => rb,
        })
    }

    pub async fn list(&self) -> Result<Vec<String>> {
        let v: Value = serde_json::from_slice(&read_capped(send(self.req(Method::GET, "/v1/models")?.timeout(Duration::from_secs(3))).await?, 4 << 20).await?)?;
        Ok(v["data"].as_array().ok_or_else(|| Error::Runtime("The server did not send a model list.".into()))?.iter().filter_map(|m| m["id"].as_str().map(String::from)).collect())
    }

    pub async fn answer_only(&self, req: &ChatRequest, on: OnChunk<'_>, cancel: &CancellationToken) -> Result<Option<ChatStats>> {
        if req.thinking != "none" || !req.tools.is_empty() || req.messages.iter().any(|m| !m.images.is_empty() || !m.calls.is_empty() || m.answers.is_some()) {
            return Ok(None);
        }
        let msgs: Vec<Value> = req.messages.iter().map(|m| json!({"role": m.role, "content": m.content})).collect();
        let ask = self.req(Method::POST, "/apply-template")?.timeout(Duration::from_secs(10)).json(&json!({"messages": msgs, "chat_template_kwargs": {"enable_thinking": false, "reasoning_effort": "low"}}));
        let sent = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = send(ask) => r };
        let Ok(resp) = sent else { return Ok(None) };
        let v: Value = serde_json::from_slice(&read_capped(resp, 16 << 20).await?)?;
        let Some(prompt) = v["prompt"].as_str().filter(|p| p.ends_with(HANDS_OVER) && p.contains(THINKS_ALOUD)) else { return Ok(None) };
        let mut body = json!({"prompt": format!("{prompt}{NO_THOUGHTS}"), "stream": true, "cache_prompt": true, "stop": ["<|eot|>", "<|start|>"]});
        for (k, v) in [("temperature", req.temperature.map(|x| json!(x))), ("top_p", req.top_p.map(|x| json!(x))), ("n_predict", req.max_tokens.map(|x| json!(x))), ("seed", req.seed.map(|x| json!(x)))] {
            if let Some(v) = v {
                body[k] = v;
            }
        }
        let t = Instant::now();
        let resp = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = send(self.req(Method::POST, "/completion")?.json(&body)) => r? };
        let mut lines = Lines::new(resp);
        let mut st = ChatStats::default();
        loop {
            let l = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), l = lines.next() => l? };
            let l = l.ok_or_else(|| Error::Runtime("The model server closed the connection before finishing. It may have run out of memory.".into()))?;
            let Some(d) = l.strip_prefix("data:").map(str::trim).filter(|d| *d != "[DONE]") else { continue };
            let v: Value = serde_json::from_str(d)?;
            if let Some(m) = v["error"]["message"].as_str() {
                return Err(Error::Runtime(m.into()));
            }
            if let Some(s) = v["content"].as_str().filter(|s| !s.is_empty()) {
                st.ttft_ms.get_or_insert(t.elapsed().as_secs_f64() * 1000.0);
                on(Chunk::Text(s.into()));
            }
            if v["stop"].as_bool() == Some(true) {
                let tm = &v["timings"];
                st.engine_timed = tm["predicted_per_second"].is_number();
                st.tokens_per_second = tm["predicted_per_second"].as_f64();
                st.output_ms = tm["predicted_ms"].as_f64();
                st.prompt_ms = tm["prompt_ms"].as_f64();
                st.output_tokens = tm["predicted_n"].as_u64();
                st.prompt_tokens = v["tokens_evaluated"].as_u64();
                st.finish = Some(if v["stop_type"] == "limit" { "length" } else { "stop" }.into());
                return Ok(Some(st));
            }
        }
    }

    pub async fn stream(&self, req: &ChatRequest, on: OnChunk<'_>, cancel: &CancellationToken) -> Result<ChatStats> {
        let msgs: Vec<Value> = req
            .messages
            .iter()
            .map(|m| {
                if let Some(c) = &m.answers {
                    return json!({"role": m.role, "tool_call_id": c.id, "content": m.content});
                }
                if !m.calls.is_empty() {
                    let calls: Vec<Value> = m.calls.iter().map(|c| json!({"id": c.id, "type": "function", "function": {"name": c.name, "arguments": c.args}})).collect();
                    return json!({"role": m.role, "content": m.content, "tool_calls": calls});
                }
                if m.images.is_empty() {
                    return json!({"role": m.role, "content": m.content});
                }
                let mut parts = vec![json!({"type": "text", "text": m.content})];
                parts.extend(m.images.iter().map(|i| json!({"type": "image_url", "image_url": {"url": format!("data:{};base64,{i}", image_mime(i))}})));
                json!({"role": m.role, "content": parts})
            })
            .collect();
        let mut body = json!({"model": req.model, "messages": msgs, "stream": true, "stream_options": {"include_usage": true}});
        for (k, v) in [("temperature", req.temperature.map(|x| json!(x))), ("top_p", req.top_p.map(|x| json!(x))), ("max_tokens", req.max_tokens.map(|x| json!(x))), ("seed", req.seed.map(|x| json!(x)))] {
            if let Some(v) = v {
                body[k] = v;
            }
        }
        if self.id == "llamacpp" {
            body["return_progress"] = json!(true);
        }
        let kwargs = match req.thinking.as_str() {
            "none" | "quick" => Some(json!({"enable_thinking": false, "reasoning_effort": "low"})),
            "short" => Some(json!({"enable_thinking": true, "reasoning_effort": "medium"})),
            _ => None,
        };
        if let (Some(k), "llamacpp") = (kwargs, self.id.as_str()) {
            body["chat_template_kwargs"] = k;
        }
        if !req.tools.is_empty() {
            body["tools"] = json!(req.tools);
        }
        let mut calls: Vec<(u64, Call)> = vec![];
        let t = Instant::now();
        let ask = |body: &Value| -> Result<_> { Ok(send(self.req(Method::POST, "/v1/chat/completions")?.json(body))) };
        let resp = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = ask(&body)? => r };
        let resp = match resp {
            Err(Error::Http { status: 400 | 500, .. }) if body.get("chat_template_kwargs").is_some() => {
                body.as_object_mut().map(|o| o.remove("chat_template_kwargs"));
                tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = ask(&body)? => r? }
            }
            r => r?,
        };
        let mut lines = Lines::new(resp);
        let mut st = ChatStats::default();
        let (mut first, mut last) = (None::<Instant>, t);
        loop {
            let l = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), l = lines.next() => l? };
            let Some(l) = l else {
                if st.finish.is_none() {
                    return Err(Error::Runtime("The model server closed the connection before finishing. It may have run out of memory.".into()));
                }
                break;
            };
            let Some(d) = l.strip_prefix("data:").map(str::trim) else {
                if let Ok(v) = serde_json::from_str::<Value>(l.strip_prefix("error:").unwrap_or(&l)) {
                    if let Some(m) = v["error"]["message"].as_str().or(v["message"].as_str()) {
                        return Err(Error::Runtime(m.into()));
                    }
                }
                continue;
            };
            if d == "[DONE]" {
                break;
            }
            let v: Value = serde_json::from_str(d)?;
            if let Some(m) = v["error"]["message"].as_str().or(v["error"].as_str()) {
                if m.contains("does not match the expected") {
                    if first.is_some() && calls.is_empty() {
                        st.finish = Some("length".into());
                        break;
                    }
                    return Err(Error::Runtime("The model used up the whole reply with hidden thoughts, or wrote something the engine cannot read. Try again, or raise the maximum reply length in the conversation settings.".into()));
                }
                return Err(Error::Runtime(m.into()));
            }
            let pp = &v["prompt_progress"];
            if let (Some(all), Some(done)) = (pp["total"].as_f64().filter(|t| *t > 0.0), pp["processed"].as_f64()) {
                on(Chunk::Reading((done / all).clamp(0.0, 1.0) as f32));
            }
            let c = &v["choices"][0];
            let delta = &c["delta"];
            for (s, reasoning) in [(delta["reasoning_content"].as_str().or(delta["reasoning"].as_str()), true), (delta["content"].as_str(), false)] {
                if let Some(s) = s.filter(|s| !s.is_empty()) {
                    last = Instant::now();
                    first.get_or_insert(last);
                    on(if reasoning { Chunk::Reasoning(s.into()) } else { Chunk::Text(s.into()) });
                }
            }
            for x in delta["tool_calls"].as_array().into_iter().flatten() {
                last = Instant::now();
                first.get_or_insert(last);
                let i = x["index"].as_u64().unwrap_or(0);
                let at = calls.iter().position(|c| c.0 == i).unwrap_or_else(|| {
                    calls.push((i, Call::default()));
                    calls.len() - 1
                });
                let call = &mut calls[at].1;
                let add = |to: &mut String, v: &Value| to.push_str(v.as_str().unwrap_or(""));
                if call.id.is_empty() {
                    add(&mut call.id, &x["id"]);
                }
                add(&mut call.name, &x["function"]["name"]);
                add(&mut call.args, &x["function"]["arguments"]);
            }
            if let Some(f) = c["finish_reason"].as_str() {
                st.finish = Some(f.into());
            }
            if let Some(n) = v["usage"]["completion_tokens"].as_u64() {
                st.output_tokens = Some(n);
                st.prompt_tokens = v["usage"]["prompt_tokens"].as_u64();
            }
            let tm = &v["timings"];
            if let Some(ps) = tm["predicted_per_second"].as_f64() {
                st.engine_timed = true;
                st.tokens_per_second = Some(ps);
                st.output_ms = tm["predicted_ms"].as_f64();
                st.prompt_ms = tm["prompt_ms"].as_f64();
                st.output_tokens = tm["predicted_n"].as_u64().or(st.output_tokens);
                st.prompt_tokens = tm["prompt_n"].as_u64().map(|p| p + tm["cache_n"].as_u64().unwrap_or(0)).or(st.prompt_tokens);
            }
        }
        for (_, mut c) in calls {
            if c.id.is_empty() {
                c.id = crate::util::new_id();
            }
            on(Chunk::Call(c));
        }
        st.ttft_ms = first.map(|f| (f - t).as_secs_f64() * 1000.0);
        if let (false, Some(n), Some(f)) = (st.engine_timed, st.output_tokens, first) {
            let secs = (last - f).as_secs_f64();
            if n > 1 && secs > 0.0 {
                st.output_ms = Some(secs * 1000.0);
                st.tokens_per_second = Some((n - 1) as f64 / secs);
            }
        }
        Ok(st)
    }
}

pub fn image_mime(b64: &str) -> &'static str {
    match b64.get(..4) {
        Some("/9j/") => "image/jpeg",
        Some("UklG") => "image/webp",
        Some("R0lG") => "image/gif",
        _ => "image/png",
    }
}

#[async_trait]
impl Runtime for OpenAi {
    fn id(&self) -> &str {
        &self.id
    }
    async fn status(&self) -> RuntimeStatus {
        let r = self.list().await;
        RuntimeStatus { outdated: false,
            id: self.id.clone(),
            name: self.name.clone(),
            installed: r.is_ok(),
            running: r.is_ok(),
            detail: match &r {
                Ok(m) => format!("Connected, {} model{}", m.len(), if m.len() == 1 { "" } else { "s" }),
                Err(e @ Error::LocalOnly(_)) => e.to_string(),
                Err(_) => format!("No server answering at {}", self.base),
            },
            optional: true,
            ..Default::default()
        }
    }
    async fn models(&self) -> Result<Vec<LocalModel>> {
        Ok(self.list().await?.into_iter().map(|m| LocalModel { reference: format!("{}:{m}", self.id), runtime: self.id.clone(), chat: !m.to_lowercase().contains("embed"), name: m.clone(), id: m, ..Default::default() }).collect())
    }
    async fn loaded(&self) -> Result<Vec<LoadedModel>> {
        Ok(vec![])
    }
    async fn load(&self, _: &str, _: &LoadOptions, _: &CancellationToken) -> Result<Option<f64>> {
        Ok(None)
    }
    async fn unload(&self, _: &str) -> Result<()> {
        Err(Error::Invalid(format!("{} manages its own memory. Unload the model there.", self.name)))
    }
    async fn chat(&self, req: &ChatRequest, on: OnChunk<'_>, cancel: &CancellationToken) -> Result<ChatStats> {
        self.stream(req, on, cancel).await
    }
}
