//! All outgoing traffic goes through here. Internet requests are limited to a fixed list
//! of hosts over HTTPS (redirects included) and are refused in local-only mode. Local
//! inference servers use a separate client that never touches a proxy.
use crate::error::*;
use parking_lot::RwLock;
use reqwest::{redirect, Client, RequestBuilder, Response};
use std::sync::Arc;
use std::time::Duration;

/// Hosts Muse AI may contact, with the reason shown in Settings > Privacy.
pub const HOSTS: &[(&str, &str)] = &[
    ("huggingface.co", "Model catalogue, model files, companion voice"),
    ("hf.co", "Hugging Face file storage (subdomains)"),
    ("ollama.com", "Ollama model library"),
    ("registry.ollama.ai", "Ollama model sizes and update checks"),
    ("api.github.com", "llama.cpp releases, Muse AI update check"),
    ("github.com", "llama.cpp and voice library downloads"),
    ("githubusercontent.com", "GitHub file storage (subdomains)"),
    ("nodejs.org", "Node.js for extensions, only when you add one"),
    ("registry.npmjs.org", "Extension packages, only when you add one"),
    ("aka.ms", "Microsoft Visual C++ runtime, only if it is missing"),
    ("download.visualstudio.microsoft.com", "Microsoft Visual C++ runtime, only if it is missing"),
];

pub fn host_allowed(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    HOSTS.iter().any(|(a, _)| h == *a || (matches!(*a, "hf.co" | "huggingface.co" | "githubusercontent.com") && h.ends_with(&format!(".{a}"))))
}

#[derive(Clone)]
pub struct Net {
    external: Client,
    local: Client,
    local_only: Arc<RwLock<bool>>,
    /// Tests point the registries at a mock server; never set by the app.
    allow_plain_loopback: bool,
}

impl Net {
    pub fn new(allow_plain_loopback: bool) -> Result<Self> {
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
        let build = |b: reqwest::ClientBuilder| b.build().map_err(|e| Error::Runtime(format!("Could not start networking: {e}")));
        Ok(Self {
            external: build(Client::builder().user_agent(concat!("MuseAI/", env!("CARGO_PKG_VERSION"))).connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(30)).redirect(policy))?,
            local: build(Client::builder().no_proxy().connect_timeout(Duration::from_secs(3)).redirect(redirect::Policy::none()))?,
            local_only: Arc::new(RwLock::new(false)),
            allow_plain_loopback,
        })
    }

    pub fn set_local_only(&self, on: bool) {
        *self.local_only.write() = on;
    }
    pub fn local_only(&self) -> bool {
        *self.local_only.read()
    }

    /// Start an internet GET after checking policy.
    pub fn get(&self, url: &str) -> Result<RequestBuilder> {
        let u = url::Url::parse(url).map_err(|e| Error::Invalid(format!("Bad address: {e}")))?;
        let host = u.host_str().unwrap_or("").to_string();
        if self.local_only() {
            return Err(Error::LocalOnly(host));
        }
        if !(self.allow_plain_loopback && crate::settings::is_loopback(url)) && (u.scheme() != "https" || !host_allowed(&host)) {
            return Err(Error::Invalid(format!("Muse AI does not download from {host}.")));
        }
        Ok(self.external.get(u))
    }

    /// Request to an inference server. Non-loopback servers are refused in local-only mode.
    pub fn server(&self, method: reqwest::Method, url: &str) -> Result<RequestBuilder> {
        if self.local_only() && !crate::settings::is_loopback(url) {
            return Err(Error::LocalOnly(host_of(url)));
        }
        Ok(self.local.request(method, url))
    }

    /// GET with retries for transient failures.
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

pub fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "server".into())
}

/// Turn a reqwest error into one short reason without echoing full URLs into logs.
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

/// Read a body with a hard size cap, for untrusted metadata.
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
