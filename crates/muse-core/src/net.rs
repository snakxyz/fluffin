// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::error::*;
use parking_lot::{Mutex, RwLock};
use reqwest::{redirect, Client, RequestBuilder, Response};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

pub const HOSTS: &[(&str, &str)] = &[
    ("huggingface.co", "Model list, model files, voice and hearing files"),
    ("hf.co", "Hugging Face file storage (subdomains)"),
    ("ollama.com", "Ollama model library"),
    ("registry.ollama.ai", "Ollama model sizes and update checks"),
    ("api.github.com", "New versions of Fluffin and of the programs that run models"),
    ("github.com", "New versions of Fluffin, the programs that run models, and extensions"),
    ("githubusercontent.com", "GitHub file storage (subdomains)"),
    ("nodejs.org", "Node.js for extensions, only when you add one"),
    ("registry.npmjs.org", "Extension packages, only when you add one"),
    ("html.duckduckgo.com", "Web search, only when you turn it on"),
    ("wikipedia.org", "Web search, only when you turn it on (subdomains)"),
    ("codeload.github.com", "Skills you add from GitHub"),
    ("aka.ms", "Microsoft Visual C++ runtime, only if it is missing"),
    ("download.visualstudio.microsoft.com", "Microsoft Visual C++ runtime, only if it is missing"),
];

pub fn host_allowed(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    HOSTS.iter().any(|(a, _)| h == *a || (matches!(*a, "hf.co" | "huggingface.co" | "wikipedia.org" | "githubusercontent.com") && h.ends_with(&format!(".{a}"))))
}

#[derive(Clone)]
pub struct Net {
    external: Arc<RwLock<(Client, Client)>>,
    seen: Arc<Mutex<VecDeque<Contact>>>,
    local: Client,
    local_only: Arc<RwLock<bool>>,
    allow_plain_loopback: bool,
}

impl Net {
    pub fn new(allow_plain_loopback: bool) -> Result<Self> {
        Ok(Self {
            external: Arc::new(RwLock::new(clients(allow_plain_loopback, "")?)),
            seen: Default::default(),
            local: client(Client::builder().no_proxy().connect_timeout(Duration::from_secs(3)).redirect(redirect::Policy::none()))?,
            local_only: Arc::new(RwLock::new(false)),
            allow_plain_loopback,
        })
    }

    pub fn set_proxy(&self, proxy: &str) -> Result<()> {
        *self.external.write() = clients(self.allow_plain_loopback, proxy)?;
        Ok(())
    }

    pub fn contacts(&self) -> Vec<Contact> {
        self.seen.lock().iter().rev().cloned().collect()
    }
    pub fn forget_contacts(&self) {
        self.seen.lock().clear();
    }

    pub fn set_local_only(&self, on: bool) {
        *self.local_only.write() = on;
    }
    pub fn local_only(&self) -> bool {
        *self.local_only.read()
    }

    pub fn get(&self, url: &str) -> Result<RequestBuilder> {
        self.request(url, false)
    }
    pub fn get_file(&self, url: &str) -> Result<RequestBuilder> {
        self.request(url, true)
    }
    fn request(&self, url: &str, file: bool) -> Result<RequestBuilder> {
        let u = url::Url::parse(url).map_err(|e| Error::Invalid(format!("Bad address: {e}")))?;
        let host = u.host_str().unwrap_or("").to_string();
        if self.local_only() {
            return Err(Error::LocalOnly(host));
        }
        if !(self.allow_plain_loopback && crate::settings::is_loopback(url)) && (u.scheme() != "https" || !host_allowed(&host)) {
            return Err(Error::Invalid(format!("Fluffin does not download from {host}.")));
        }
        self.note(&host);
        let c = self.external.read();
        Ok(if file { c.1.get(u) } else { c.0.get(u) })
    }

    fn note(&self, host: &str) {
        let why = HOSTS.iter().find(|(h, _)| host == *h || host.ends_with(&format!(".{h}"))).map_or("", |x| x.1);
        let mut s = self.seen.lock();
        if let Some(last) = s.back_mut().filter(|c| c.host == host) {
            last.times += 1;
            last.at = crate::util::now_iso();
            return;
        }
        if s.len() >= 200 {
            s.pop_front();
        }
        s.push_back(Contact { host: host.into(), why, times: 1, at: crate::util::now_iso() });
    }

    pub fn server(&self, method: reqwest::Method, url: &str) -> Result<RequestBuilder> {
        if self.local_only() && !crate::settings::is_loopback(url) {
            return Err(Error::LocalOnly(host_of(url)));
        }
        Ok(self.local.request(method, url))
    }

    pub async fn get_retry(&self, url: &str) -> Result<Response> {
        let mut wait = 500;
        for attempt in 0.. {
            match send(self.get(url)?.timeout(Duration::from_secs(40))).await {
                Err(e) if e.is_transient() && attempt < 2 => {
                    tracing::warn!("retrying {}: {e}", host_of(url));
                    tokio::time::sleep(Duration::from_millis(wait)).await;
                    wait *= 3;
                }
                r => return r,
            }
        }
        unreachable!()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub host: String,
    pub why: &'static str,
    pub times: u32,
    pub at: String,
}

fn client(b: reqwest::ClientBuilder) -> Result<Client> {
    b.build().map_err(|e| Error::Runtime(format!("Could not start networking: {e}")))
}

fn clients(allow_plain_loopback: bool, proxy: &str) -> Result<(Client, Client)> {
    let base = || -> Result<reqwest::ClientBuilder> {
        let policy = redirect::Policy::custom(move |a| {
            let u = a.url();
            let host = u.host_str().unwrap_or("").to_string();
            let loop_ok = allow_plain_loopback && crate::settings::is_loopback(u.as_str());
            if a.previous().len() > 8 {
                a.error("too many redirects")
            } else if loop_ok || (u.scheme() == "https" && host_allowed(&host)) {
                a.follow()
            } else {
                a.error(format!("redirect to an unexpected host ({host}) was blocked"))
            }
        });
        let mut b = Client::builder().user_agent("Fluffin").connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(30)).redirect(policy);
        if !proxy.is_empty() {
            b = b.proxy(reqwest::Proxy::all(proxy).map_err(|_| Error::Invalid("That proxy address cannot be used.".into()))?);
        }
        Ok(b)
    };
    Ok((client(base()?)?, client(base()?.http1_only().tcp_nodelay(true).pool_max_idle_per_host(32))?))
}

pub fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "server".into())
}

pub fn net_err(host: &str, e: reqwest::Error) -> Error {
    use std::error::Error as _;
    let e = e.without_url();
    let mut reason = if e.is_timeout() { "the connection timed out".to_string() } else { e.to_string() };
    let mut src = e.source();
    while let Some(s) = src {
        reason = s.to_string();
        src = s.source();
    }
    Error::Network { host: host.into(), reason }
}

pub async fn send(rb: RequestBuilder) -> Result<Response> {
    let (client, req) = rb.build_split();
    let req = req.map_err(|e| Error::Invalid(format!("Bad request: {}", e.without_url())))?;
    let host = req.url().host_str().unwrap_or("server").to_string();
    let resp = client.execute(req).await.map_err(|e| net_err(&host, e))?;
    if resp.status().is_success() {
        return Ok(resp);
    }
    let status = resp.status().as_u16();
    let body = resp.text().await.unwrap_or_default();
    let msg = serde_json::from_str::<serde_json::Value>(&body).ok().and_then(|v| {
        let e = &v["error"];
        e.as_str().or(e["message"].as_str()).map(|s| s.chars().take(400).collect::<String>())
    });
    Err(Error::Http { host, status, detail: msg.map(|m| format!(": {m}")).unwrap_or_default() })
}

pub async fn read_capped(resp: Response, cap: usize) -> Result<Vec<u8>> {
    use futures_util::StreamExt;
    let host = resp.url().host_str().unwrap_or("server").to_string();
    let mut out = Vec::new();
    let mut s = resp.bytes_stream();
    while let Some(chunk) = s.next().await {
        let chunk = chunk.map_err(|e| net_err(&host, e))?;
        if out.len() + chunk.len() > cap {
            return Err(Error::Invalid(format!("{host} sent more data than expected.")));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allowlist() {
        for ok in ["huggingface.co", "cas-bridge.xethub.hf.co", "cdn-lfs.hf.co", "objects.githubusercontent.com"] {
            assert!(host_allowed(ok), "{ok}");
        }
        for bad in ["evil.com", "huggingface.co.evil.com", "xhf.co", "sub.ollama.com"] {
            assert!(!host_allowed(bad), "{bad}");
        }
    }
    #[test]
    fn contacts_are_listed_once_in_a_row() {
        let n = Net::new(false).unwrap();
        for u in ["https://huggingface.co/a", "https://huggingface.co/b", "https://ollama.com/x"] {
            let _ = n.get(u).unwrap();
        }
        let _ = n.get("https://evil.example/");
        let c = n.contacts();
        assert_eq!(c.iter().map(|c| (c.host.as_str(), c.times)).collect::<Vec<_>>(), [("ollama.com", 1), ("huggingface.co", 2)]);
        n.forget_contacts();
        assert!(n.contacts().is_empty());
        assert!(n.set_proxy("socks5h://127.0.0.1:9050").is_ok());
    }
    #[test]
    fn policy() {
        let n = Net::new(false).unwrap();
        assert!(n.get("https://huggingface.co/api/models").is_ok());
        assert!(n.get("http://huggingface.co/").is_err());
        assert!(n.get("https://example.com/").is_err());
        assert!(n.get("http://127.0.0.1/").is_err());
        n.set_local_only(true);
        assert!(matches!(n.get("https://huggingface.co/"), Err(Error::LocalOnly(_))));
        assert!(n.server(reqwest::Method::GET, "http://127.0.0.1:11434/api/tags").is_ok());
        assert!(matches!(n.server(reqwest::Method::GET, "http://10.0.0.5:8080/"), Err(Error::LocalOnly(_))));
    }
}
