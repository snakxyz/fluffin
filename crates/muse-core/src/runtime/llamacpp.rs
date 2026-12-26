// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use super::{openai::OpenAi, *};
use crate::{installed::Store, net::*, util::*};
use parking_lot::{Mutex, RwLock};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

struct Server {
    child: tokio::process::Child,
    pid: Option<u32>,
    model: String,
    name: String,
    opts: LoadOptions,
    api: OpenAi,
    last_used: Instant,
    busy: usize,
    context: u32,
    cpu_fallback: bool,
    text_only: bool,
    log: Log,
}

type Log = Arc<Mutex<VecDeque<String>>>;

pub struct LlamaCpp {
    net: Net,
    settings: Arc<RwLock<Settings>>,
    store: Store,
    managed_dir: PathBuf,
    server: Mutex<Option<Server>>,
    loading: tokio::sync::Mutex<()>,
    version: Mutex<Option<(PathBuf, std::time::SystemTime, String)>>,
}

const EXE: &str = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };

impl LlamaCpp {
    pub fn new(net: Net, settings: Arc<RwLock<Settings>>, store: Store, managed_dir: PathBuf) -> Self {
        Self { net, settings, store, managed_dir, server: Default::default(), loading: Default::default(), version: Default::default() }
    }

    pub fn find_binary(&self) -> Option<PathBuf> {
        if let Some(p) = self.settings.read().llama_server_path.as_ref().map(PathBuf::from).filter(|p| p.is_file()) {
            return Some(p);
        }
        install::newest(&self.managed_dir, EXE).or_else(|| find_on_path("llama-server"))
    }

    pub fn managed_build(&self) -> Option<(u32, String)> {
        let bin = self.find_binary()?;
        let first = bin.strip_prefix(&self.managed_dir).ok()?.components().next()?;
        install::parse_folder(first.as_os_str().to_str()?).map(|(n, k)| (n, k.to_string()))
    }
    pub fn outdated(&self) -> bool {
        self.managed_build().is_some_and(|(n, _)| n < install::MIN_BUILD)
    }

    async fn version(&self, bin: &Path) -> Option<String> {
        let at = std::fs::metadata(bin).and_then(|m| m.modified()).ok()?;
        if let Some((p, t, v)) = &*self.version.lock() {
            if p == bin && *t == at {
                return Some(v.clone());
            }
        }
        let v = Self::ask_version(bin).await?;
        *self.version.lock() = Some((bin.into(), at, v.clone()));
        Some(v)
    }

    async fn ask_version(bin: &Path) -> Option<String> {
        let out = tokio::time::timeout(Duration::from_secs(10), quiet_command(bin).arg("--version").output()).await.ok()?.ok()?;
        let s = format!("{}{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
        s.lines().find_map(|l| l.trim().strip_prefix("version:")).map(|v| v.trim().to_string())
    }

    pub fn pid(&self) -> Option<u32> {
        self.server.lock().as_ref().and_then(|s| s.pid)
    }

    pub fn log_tail(&self) -> Vec<String> {
        self.server.lock().as_ref().map(|s| s.log.lock().iter().cloned().collect()).unwrap_or_default()
    }

    pub fn kill_now(&self) {
        if let Some(mut s) = self.server.lock().take() {
            let _ = s.child.start_kill();
        }
    }

    async fn stop(&self) {
        let s = self.server.lock().take();
        if let Some(mut s) = s {
            let _ = s.child.kill().await;
        }
    }

    pub async fn reap_idle(&self) -> Option<String> {
        let limit = Duration::from_secs(self.settings.read().keep_loaded_minutes as u64 * 60);
        if limit.is_zero() {
            return None;
        }
        let name = self.server.lock().as_ref().filter(|s| s.busy == 0 && s.last_used.elapsed() >= limit).map(|s| s.model.clone())?;
        let _g = self.loading.lock().await;
        self.stop().await;
        Some(name)
    }

    fn alive(&self) -> bool {
        self.server.lock().as_mut().is_some_and(|s| matches!(s.child.try_wait(), Ok(None)))
    }

    async fn spawn(&self, model: &str, o: &LoadOptions, cancel: &CancellationToken, cpu_only: bool, text_only: bool) -> Result<Server> {
        let bin = self.find_binary().ok_or_else(|| Error::NotFound("llama.cpp is not installed. Set it up in Settings > Performance.".into()))?;
        let m = self.store.get(model)?;
        if !Path::new(&m.path).is_file() {
            return Err(Error::NotFound(format!("The model file is missing: {}", m.path)));
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let key = new_id();
        let ctx = m.meta.context_length.map(|c| o.context.min(c.min(u32::MAX as u64) as u32)).unwrap_or(o.context);
        let mut c = background_command(&bin);
        c.env("LLAMA_API_KEY", &key).env("LLAMA_ARG_SWA_FULL", "1").args(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", &ctx.to_string(), "--parallel", "1", "--jinja", "--offline", "--no-ui", "--cache-reuse", "256"]).arg("-m").arg(&m.path);
        let mut opts = o.clone();
        if cpu_only {
            opts.offload = "off".into();
        }
        match opts.offload.as_str() {
            "off" => {
                c.args(["-ngl", "0", "--no-kv-offload"]);
            }
            "max" => {
                c.args(["-ngl", "all"]);
            }
            "custom" => {
                c.args(["-ngl", &o.layers.to_string()]);
            }
            _ => {}
        }
        if o.threads > 0 {
            c.args(["-t", &o.threads.to_string()]);
        }
        if let Some(p) = m.projector.as_ref().filter(|p| !text_only && Path::new(p).is_file()) {
            c.arg("--mmproj").arg(p);
            if opts.offload == "off" {
                c.arg("--no-mmproj-offload");
            }
        }
        if let Some(d) = bin.parent() {
            c.current_dir(d);
        }
        c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = c.spawn().map_err(|e| Error::Runtime(format!("llama.cpp could not be started: {e}")))?;
        tie_to_app(&child);
        let log: Log = Default::default();
        if let Some(s) = child.stderr.take() {
            drain(s, log.clone());
        }
        if let Some(s) = child.stdout.take() {
            drain(s, log.clone());
        }
        let api = OpenAi { id: "llamacpp".into(), name: "llama.cpp".into(), base: format!("http://127.0.0.1:{port}"), key: Some(key), net: self.net.clone() };
        let t = Instant::now();
        loop {
            tokio::select! {
                _ = cancel.cancelled() => { let _ = child.kill().await; return Err(Error::Cancelled) }
                _ = tokio::time::sleep(Duration::from_millis(100)) => {}
            }
            if let Some(st) = child.try_wait()? {
                tokio::time::sleep(Duration::from_millis(100)).await;
                return Err(Error::Runtime(explain(&log.lock(), &st.to_string())));
            }
            if send(self.net.server(reqwest::Method::GET, &format!("{}/health", api.base))?.timeout(Duration::from_secs(5))).await.is_ok() {
                break;
            }
            if t.elapsed() > Duration::from_secs(900) {
                let _ = child.kill().await;
                return Err(Error::Runtime("Loading took longer than 15 minutes and was stopped.".into()));
            }
        }
        Ok(Server { pid: child.id(), child, model: model.into(), name: m.name, opts: o.clone(), api, last_used: Instant::now(), busy: 0, context: ctx, cpu_fallback: cpu_only && o.offload != "off", text_only, log })
    }
}

fn drain(s: impl AsyncRead + Unpin + Send + 'static, log: Log) {
    tokio::spawn(async move {
        let mut l = BufReader::new(s).split(b'\n');
        while let Ok(Some(b)) = l.next_segment().await {
            let t = String::from_utf8_lossy(&b).trim_end().chars().take(500).collect::<String>();
            let mut g = log.lock();
            if g.len() >= 400 {
                g.pop_front();
            }
            g.push_back(t);
        }
    });
}

const OLD_VISION: &str = "This llama.cpp build is too old to see pictures with this model. Update it in Installed > Engines.";

fn explain(log: &VecDeque<String>, status: &str) -> String {
    let all = log.iter().map(|l| l.to_lowercase()).collect::<Vec<_>>().join("\n");
    if all.contains("unknown model architecture") {
        return "This version of llama.cpp does not support the model's architecture yet. Updating llama.cpp may help.".into();
    }
    if all.contains("unknown projector type") {
        return OLD_VISION.into();
    }
    if ["out of memory", "failed to allocate", "unable to allocate", "outofdevicememory", "bad_alloc"].iter().any(|s| all.contains(s)) {
        return "There was not enough memory to load the model. Try a smaller version, a shorter context or fewer GPU layers.".into();
    }
    let has = |l: &&String, w: &[&str]| { let l = l.to_lowercase(); w.iter().any(|x| l.contains(x)) };
    let line = log.iter().find(|l| has(l, &["error loading", "failed", "error:"])).or_else(|| log.iter().rev().find(|l| has(l, &["error"]))).or(log.back()).cloned().unwrap_or_default();
    let stamp = regex::Regex::new(r"^[\d.]+ [A-Z] ").unwrap();
    format!("llama.cpp stopped while loading ({status}). {}", stamp.replace(&line, "").split_whitespace().collect::<Vec<_>>().join(" "))
}

fn offload_line(log: &VecDeque<String>) -> Option<String> {
    let l = log.iter().rev().find(|l| l.contains("offloaded") && l.contains("layers to GPU"))?;
    Some(l[l.find("offloaded")?..].trim().replace("offloaded", "Offloaded"))
}

pub fn tie_to_app(_child: &tokio::process::Child) {
    #[cfg(windows)]
    {
        use std::sync::OnceLock;
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        static JOB: OnceLock<Option<usize>> = OnceLock::new();
        let job = JOB.get_or_init(|| unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(h, JobObjectExtendedLimitInformation, std::ptr::from_ref(&i).cast(), std::mem::size_of_val(&i) as u32).ok()?;
            Some(h.0 as usize)
        });
        if let (Some(j), Some(p)) = (job, _child.raw_handle()) {
            if let Err(e) = unsafe { AssignProcessToJobObject(HANDLE(*j as *mut _), HANDLE(p)) } {
                tracing::warn!("could not tie a runtime process to the app: {e}");
            }
        }
    }
}

#[async_trait]
impl Runtime for LlamaCpp {
    fn id(&self) -> &str {
        "llamacpp"
    }

    async fn status(&self) -> RuntimeStatus {
        let bin = self.find_binary();
        let version = match &bin {
            Some(b) => self.version(b).await,
            None => None,
        };
        let running = self.alive();
        RuntimeStatus {
            id: "llamacpp".into(),
            name: "llama.cpp".into(),
            installed: bin.is_some(),
            outdated: self.outdated(),
            running,
            detail: match (&bin, running) {
                (None, _) => "Not installed".into(),
                (_, true) => "A model is loaded".into(),
                _ if version.is_none() => "Found, but it did not report a version. It may be damaged or missing files.".into(),
                _ if self.outdated() => "Too old for some of the newest models. Update it.".into(),
                _ => "Ready. Starts when you load a model".into(),
            },
            version,
            managed: true,
            can_start: false,
            path: bin.map(|p| p.to_string_lossy().into()),
            optional: false,
        }
    }

    async fn models(&self) -> Result<Vec<LocalModel>> {
        Ok(self
            .store
            .list()?
            .into_iter()
            .filter(|m| m.recipe.is_none())
            .map(|m| LocalModel {
                reference: format!("llamacpp:{}", m.id),
                runtime: "llamacpp".into(),
                name: m.name,
                size: Some(m.size),
                quant: m.quant,
                params: m.meta.params.map(crate::catalog::recommend::params_label),
                architecture: m.meta.architecture,
                context_length: m.meta.context_length,
                vision: m.projector.is_some(),
                chat: true,
                modified_at: Some(m.added_at),
                missing: m.files.iter().any(|f| !Path::new(f).is_file()),
                path: Some(m.path),
                key: m.key,
                license: m.license,
                removable: true,
                managed: m.managed,
                id: m.id,
                digest: None,
                too_big: None,
                kind: None,
            })
            .collect())
    }

    async fn loaded(&self) -> Result<Vec<LoadedModel>> {
        if !self.alive() {
            return Ok(vec![]);
        }
        let g = self.server.lock();
        Ok(g.iter()
            .map(|s| LoadedModel {
                reference: format!("llamacpp:{}", s.model),
                name: s.name.clone(),
                memory: s.pid.and_then(crate::perf::process_memory),
                vram: None,
                context: Some(s.context as u64),
                detail: if s.text_only { Some("Text only. This llama.cpp build cannot read the model's picture file.".into()) } else if s.cpu_fallback { Some("The GPU could not be used, so it runs on the processor.".into()) } else { offload_line(&s.log.lock()) },
            })
            .collect())
    }

    async fn load(&self, model: &str, o: &LoadOptions, cancel: &CancellationToken) -> Result<Option<f64>> {
        let _g = self.loading.lock().await;
        let same = self.server.lock().as_ref().is_some_and(|s| s.model == model && s.opts.context >= o.context && LoadOptions { context: o.context, ..s.opts.clone() } == *o);
        if same && self.alive() {
            return Ok(None);
        }
        self.stop().await;
        let t = Instant::now();
        let mut text_only = false;
        let mut r = self.spawn(model, o, cancel, false, false).await;
        if matches!(&r, Err(Error::Runtime(why)) if why == OLD_VISION) {
            tracing::warn!("this llama.cpp build cannot read the model's picture file; loading it with text only");
            text_only = true;
            r = self.spawn(model, o, cancel, false, true).await;
        }
        let s = match r {
            Err(Error::Runtime(why)) if o.offload != "off" && !why.contains("architecture") => {
                tracing::warn!("GPU load failed, trying the processor: {why}");
                self.spawn(model, o, cancel, true, text_only).await.map_err(|e| if matches!(e, Error::Cancelled) { e } else { Error::Runtime(why) })?
            }
            r => r?,
        };
        *self.server.lock() = Some(s);
        Ok(Some(t.elapsed().as_secs_f64() * 1000.0))
    }

    async fn unload(&self, model: &str) -> Result<()> {
        let _g = self.loading.lock().await;
        if self.server.lock().as_ref().is_some_and(|s| s.model == model) {
            self.stop().await;
        }
        Ok(())
    }

    async fn chat(&self, req: &ChatRequest, on: OnChunk<'_>, cancel: &CancellationToken) -> Result<ChatStats> {
        let load_ms = self.load(&req.model, &req.load, cancel).await?;
        let (api, ctx) = {
            let mut g = self.server.lock();
            let s = g.as_mut().ok_or_else(|| Error::Runtime("The model was unloaded.".into()))?;
            if s.text_only && req.messages.iter().any(|m| !m.images.is_empty()) {
                return Err(Error::Runtime(OLD_VISION.into()));
            }
            s.busy += 1;
            (OpenAi { id: s.api.id.clone(), name: s.api.name.clone(), base: s.api.base.clone(), key: s.api.key.clone(), net: s.api.net.clone() }, s.context)
        };
        struct Busy<'a>(&'a LlamaCpp);
        impl Drop for Busy<'_> {
            fn drop(&mut self) {
                if let Some(s) = self.0.server.lock().as_mut() {
                    s.busy = s.busy.saturating_sub(1);
                    s.last_used = Instant::now();
                }
            }
        }
        let _b = Busy(self);
        let mut st = match api.answer_only(req, on, cancel).await? {
            Some(s) => s,
            None => api.stream(req, on, cancel).await?,
        };
        st.load_ms = load_ms;
        st.context = Some(ctx as u64);
        Ok(st)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readable_errors() {
        let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<VecDeque<_>>();
        assert!(explain(&l(&["llama_model_load: error loading model: unknown model architecture: 'x'"]), "1").contains("architecture"));
        assert_eq!(explain(&l(&["mtmd_get_memory_usage: error: load_hparams: unknown projector type: muse-glimmer-1.5"]), "exit code: 1"), OLD_VISION);
        assert!(explain(&l(&["ggml_vulkan: Device memory allocation failed: ErrorOutOfDeviceMemory"]), "1").contains("not enough memory"));
        assert!(explain(&l(&["error: bad thing", "bye"]), "exit code: 1").contains("bad thing"));
        assert_eq!(offload_line(&l(&["load_tensors: offloaded 17/33 layers to GPU"])).unwrap(), "Offloaded 17/33 layers to GPU");
    }
}
