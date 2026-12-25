//! `Muse` ties the modules together. The desktop shell only calls methods on this type.
use crate::{
    bench::*, catalog::{recommend::*, *}, chat::*, compat::*, db::Db, diag, downloads::*, error::*, events::*, hardware::{self, HardwareReport}, installed::*, net::Net, perf::*,
    runtime::{install, llamacpp::LlamaCpp, ollama::Ollama, openai::OpenAi, *},
    settings::{self, Settings}, util::*,
};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct Paths {
    /// Database, logs and managed runtimes.
    pub data: PathBuf,
    /// Used until the user chooses a model folder.
    pub default_models: PathBuf,
}

pub struct Muse {
    pub paths: Paths,
    pub db: Arc<Db>,
    pub events: Events,
    pub net: Net,
    pub settings: Arc<RwLock<Settings>>,
    pub catalog: Arc<Catalog>,
    pub downloads: Arc<Downloads>,
    pub ollama: Arc<Ollama>,
    pub llama: Arc<LlamaCpp>,
    pub chats: Arc<Chats>,
    pub monitor: Arc<Monitor>,
    pub bench: Arc<Bench>,
    hardware: RwLock<Option<HardwareReport>>,
    watch: Mutex<Option<Watch>>,
    bench_token: Mutex<Option<CancellationToken>>,
    install_token: Mutex<Option<CancellationToken>>,
    install_plan: Mutex<Option<install::Plan>>,
    pub voice: crate::voice::Voice,
    pub extensions: Arc<crate::extensions::Extensions>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadPlan {
    pub key: String,
    pub variant: String,
    pub name: String,
    pub license: Option<String>,
    pub url: String,
    pub folder: String,
    pub files: usize,
    pub size: Option<u64>,
    pub free: Option<u64>,
    pub projector_size: Option<u64>,
    /// Published checksums exist for every file.
    pub verifiable: bool,
    pub compat: Option<Compat>,
    pub installed: bool,
    pub downloading: bool,
    pub blocked: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModels {
    pub models: Vec<LocalModel>,
    pub loaded: Vec<LoadedModel>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub configured: bool,
    pub current: String,
    pub latest: Option<String>,
    pub newer: bool,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendRequest {
    pub conversation_id: String,
    pub content: String,
    #[serde(default)]
    pub images: Vec<String>,
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

impl Muse {
    /// Must be called inside a Tokio runtime.
    pub fn new(paths: Paths, sink: Arc<dyn EventSink>, endpoints: Endpoints, test_net: bool) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&paths.data)?;
        let db = Arc::new(Db::open(&paths.data.join("muse.db"))?);
        let events = Events(sink);
        let mut s = settings::load(&db);
        if s.models_dir.is_empty() {
            s.models_dir = paths.default_models.to_string_lossy().into();
        }
        let net = Net::new(test_net)?;
        net.set_local_only(s.local_only);
        let settings = Arc::new(RwLock::new(s));
        let monitor = Monitor::new(events.clone());
        let hw: Option<HardwareReport> = db.kv_get("hardware")?.and_then(|j| serde_json::from_str(&j).ok());
        if let Some(h) = &hw {
            monitor.set_gpus(h.gpus.clone());
        }
        let extensions = Arc::new(crate::extensions::Extensions::new(db.clone(), net.clone(), events.clone(), paths.data.join("extensions")));
        let me = Arc::new(Self {
            catalog: Arc::new(Catalog::new(db.clone(), net.clone(), events.clone(), endpoints)?),
            downloads: Downloads::new(db.clone(), net.clone(), events.clone(), settings.clone())?,
            ollama: Arc::new(Ollama::new(net.clone(), settings.clone())),
            llama: Arc::new(LlamaCpp::new(net.clone(), settings.clone(), Store(db.clone()), paths.data.join("runtimes").join("llama.cpp"))),
            chats: Arc::new(Chats::new(db.clone(), events.clone(), settings.clone(), monitor.live.clone(), extensions.clone())?),
            bench: Arc::new(Bench { db: db.clone(), events: events.clone(), monitor: monitor.clone() }),
            monitor,
            hardware: RwLock::new(hw),
            watch: Default::default(),
            bench_token: Default::default(),
            install_token: Default::default(),
            voice: crate::voice::Voice::new(net.clone(), events.clone(), paths.data.join("voice")),
            install_plan: Default::default(),
            extensions,
            paths, db, events, net, settings,
        });
        // Housekeeping: idle unload and periodic catalogue refresh.
        let w = Arc::downgrade(&me);
        tokio::spawn(async move {
            let mut n = 0u32;
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let Some(m) = w.upgrade() else { return };
                if let Some(id) = m.llama.reap_idle().await {
                    m.events.emit("model:state", &ModelState { model: &format!("llamacpp:{id}"), state: "offline", detail: None });
                }
                n += 1;
                if n % 360 == 0 {
                    m.auto_refresh().await;
                }
            }
        });
        Ok(me)
    }

    pub async fn auto_refresh(&self) {
        let (h, local) = { let s = self.settings.read(); (s.auto_refresh_hours, s.local_only) };
        if h > 0 && !local {
            let _ = self.catalog.refresh(h).await;
        }
    }

    pub fn shutdown(&self) {
        self.chats.stop_all();
        self.downloads.shutdown();
        self.llama.kill_now();
        self.ollama.kill_now();
        self.extensions.kill_now();
        let _ = self.chats.forget_temporary();
    }

    // ---- hardware --------------------------------------------------------------

    pub fn hardware(&self) -> Option<HardwareReport> {
        self.hardware.read().clone()
    }

    pub async fn scan(self: &Arc<Self>, pace: Duration) -> Result<HardwareReport> {
        let ev = self.events.clone();
        let r = tokio::task::spawn_blocking(move || hardware::scan(&ev, pace)).await.map_err(|e| Error::Runtime(format!("The hardware scan failed: {e}")))?;
        self.db.kv_set("hardware", &serde_json::to_string(&r)?)?;
        self.monitor.set_gpus(r.gpus.clone());
        *self.hardware.write() = Some(r.clone());
        Ok(r)
    }

    /// Free memory and disk change constantly, so they are read fresh every time.
    pub fn machine(&self) -> Machine {
        let s = self.settings.read().clone();
        let Some(mut h) = self.hardware() else { return Machine::default() };
        let m = hardware::memory_now();
        if m.total > 0 {
            h.memory = m;
        }
        Machine::new(&h, &s, hardware::free_space(Path::new(&s.models_dir)))
    }

    fn context(&self, c: Option<u32>) -> u32 {
        let s = self.settings.read();
        c.unwrap_or(s.default_context).clamp(512, 1_048_576)
    }

    // ---- settings --------------------------------------------------------------

    pub fn set_settings(&self, s: Settings) -> Result<Settings> {
        let mut s = s.validate()?;
        if s.models_dir.is_empty() {
            s.models_dir = self.paths.default_models.to_string_lossy().into();
        }
        let old = self.settings.read().clone();
        if s.models_dir != old.models_dir {
            check_writable(Path::new(&s.models_dir))?;
        }
        if let Some(p) = s.llama_server_path.as_ref().filter(|p| old.llama_server_path.as_ref() != Some(p)) {
            if !Path::new(p).is_file() {
                return Err(Error::NotFound("That llama-server program does not exist.".into()));
            }
        }
        settings::save(&self.db, &s)?;
        self.net.set_local_only(s.local_only);
        *self.settings.write() = s.clone();
        self.downloads.pump();
        self.events.emit("settings:changed", &s);
        Ok(s)
    }

    // ---- catalogue -------------------------------------------------------------

    pub fn search(&self, q: &Query, ctx: Option<u32>) -> QueryResult {
        self.catalog.query(q, &self.machine(), self.context(ctx))
    }
    pub fn recommendations(&self) -> Vec<Recommendation> {
        if self.hardware().is_none() { vec![] } else { recommend(&self.catalog, &self.machine(), self.context(None)) }
    }
    pub async fn detail(&self, key: &str, ctx: Option<u32>, force: bool) -> Result<ModelDetail> {
        self.catalog.detail(key, &self.machine(), self.context(ctx), force).await
    }

    // ---- downloads -------------------------------------------------------------

    pub async fn plan_download(&self, key: &str, variant: &str, ctx: Option<u32>) -> Result<DownloadPlan> {
        let d = self.detail(key, ctx, false).await?;
        let v = d.variants.iter().find(|v| v.id == variant).ok_or_else(|| Error::NotFound("That version is no longer offered. Refresh the model page.".into()))?;
        let e = &d.entry;
        let ollama = e.source == "ollama";
        let installed = if ollama { self.ollama.models().await.unwrap_or_default().iter().any(|m| m.id == format!("{}:{variant}", e.id)) } else { Store(self.db.clone()).find(key, variant)?.is_some() };
        let blocked = if e.cloud {
            Some("This is a cloud service, not a model you can download.".to_string())
        } else if e.gated {
            Some("The publisher requires you to accept their terms on Hugging Face first. Muse AI does not sign in on your behalf; download the file from the model page, then import it.".into())
        } else if ollama && !self.ollama.status().await.running {
            Some("This model is stored by Ollama, so Ollama must be running.".into())
        } else if v.size.is_none() {
            Some("The registry did not report the size of this version.".into())
        } else {
            v.compat.as_ref().filter(|c| !c.disk_ok).map(|_| "There is not enough free disk space.".into())
        };
        let s = self.settings.read().clone();
        Ok(DownloadPlan {
            key: key.into(),
            variant: variant.into(),
            name: e.name.clone(),
            license: e.license.clone(),
            url: e.url.clone(),
            folder: if ollama { "Ollama's own model folder".into() } else { self.model_dir(&s, &e.id).to_string_lossy().into() },
            files: v.files.len().max(1) + d.projector.is_some() as usize,
            size: v.size.map(|x| x + d.projector.as_ref().map(|p| p.size).unwrap_or(0)),
            free: hardware::free_space(Path::new(&s.models_dir)),
            projector_size: d.projector.as_ref().map(|p| p.size),
            verifiable: ollama || v.files.iter().chain(d.projector.iter()).all(|f| f.sha256.is_some()),
            compat: v.compat.clone(),
            installed,
            downloading: self.downloads.is_busy(key, variant),
            blocked,
        })
    }

    fn model_dir(&self, s: &Settings, id: &str) -> PathBuf {
        id.split('/').fold(PathBuf::from(&s.models_dir), |p, x| p.join(x))
    }

    /// `confirmed_bytes` must equal the size shown in the confirmation dialog, so nothing
    /// can start (or grow) without the user having seen it.
    pub async fn start_download(&self, key: &str, variant: &str, confirmed_bytes: u64) -> Result<Job> {
        let p = self.plan_download(key, variant, None).await?;
        if let Some(b) = p.blocked {
            return Err(Error::Invalid(b));
        }
        if p.size != Some(confirmed_bytes) {
            return Err(Error::Invalid("The size of this model has changed. Review the download again.".into()));
        }
        let d = self.detail(key, None, false).await?;
        let v = d.variants.iter().find(|v| v.id == variant).ok_or_else(|| Error::NotFound("That version is no longer offered.".into()))?;
        let e = &d.entry;
        let mut j = Job {
            key: key.into(), variant: variant.into(), name: e.name.clone(), creator: e.creator.clone(), source: e.source.clone(), license: e.license.clone(), categories: e.categories.clone(), total: confirmed_bytes, verified: p.verifiable, ..Default::default()
        };
        if e.source == "ollama" {
            j.ollama = Some(format!("{}:{variant}", e.id));
        } else {
            j.dir = self.model_dir(&self.settings.read(), &e.id).to_string_lossy().into();
            for (f, projector) in v.files.iter().map(|f| (f, false)).chain(d.projector.iter().map(|f| (f, true))) {
                j.files.push(JobFile { path: f.path.clone(), url: self.catalog.hf.file_url(&e.id, &f.path)?, size: f.size, sha256: f.sha256.clone(), projector, done: false, fetched: false });
            }
        }
        self.downloads.add(j)
    }

    // ---- runtimes and local models ----------------------------------------------

    fn extras(&self) -> Vec<Arc<dyn Runtime>> {
        let s = self.settings.read();
        let mk = |id: &str, name: &str, base: &str| Arc::new(OpenAi { id: id.into(), name: name.into(), base: base.into(), key: None, net: self.net.clone() }) as Arc<dyn Runtime>;
        std::iter::once(mk("lmstudio", "LM Studio", &s.lmstudio_url)).chain(s.custom_servers.iter().map(|c| mk(&format!("custom-{}", c.id), &c.name, &c.url))).collect()
    }
    pub fn runtimes(&self) -> Vec<Arc<dyn Runtime>> {
        let mut v: Vec<Arc<dyn Runtime>> = vec![self.ollama.clone(), self.llama.clone()];
        v.extend(self.extras());
        v
    }
    pub fn runtime(&self, id: &str) -> Result<Arc<dyn Runtime>> {
        self.runtimes().into_iter().find(|r| r.id() == id).ok_or_else(|| Error::NotFound("The engine for this model is no longer configured.".into()))
    }
    pub async fn runtime_status(&self) -> Vec<RuntimeStatus> {
        futures_util::future::join_all(self.runtimes().iter().map(|r| r.status())).await
    }

    pub async fn local_models(&self) -> LocalModels {
        let rts = self.runtimes();
        let all = futures_util::future::join_all(rts.iter().map(|r| async move {
            let (m, l) = tokio::join!(r.models(), r.loaded());
            (r.id().to_string(), m, l)
        }))
        .await;
        let mut out = LocalModels::default();
        for (id, m, l) in all {
            match m {
                Ok(m) => out.models.extend(m),
                // An engine that is not running is a normal state, shown elsewhere.
                Err(Error::Network { .. } | Error::LocalOnly(_)) => {}
                Err(e) => out.errors.push(format!("{id}: {e}")),
            }
            out.loaded.extend(l.unwrap_or_default());
        }
        if let (Some(h), Ok(have)) = (self.hardware(), Store(self.db.clone()).list()) {
            let s = self.settings.read().clone();
            let pc = Machine::new(&h, &s, None);
            for m in out.models.iter_mut().filter(|m| m.runtime == "llamacpp") {
                let Some(i) = have.iter().find(|i| i.id == m.id) else { continue };
                let c = evaluate(&ModelNeeds::from_header(&i.meta, i.size, s.default_context), &pc);
                if c.level == Level::NotRecommended {
                    m.too_big = Some(format!("It needs about {} and this computer has {} for models. Windows would have to use the disk as memory, which makes the whole computer slow.", human_bytes(c.total), human_bytes(c.vram_usable + c.ram_usable)));
                }
            }
        }
        out
    }

    pub async fn load_model(&self, reference: &str, ctx: Option<u32>) -> Result<()> {
        let (r, id) = split_ref(reference)?;
        let rt = self.runtime(r)?;
        let o = LoadOptions::new(&self.settings.read(), ctx);
        let st = |state: &str, detail| self.events.emit("model:state", &ModelState { model: reference, state, detail });
        st("loading", None);
        match rt.load(id, &o, &CancellationToken::new()).await {
            Ok(_) => { st("ready", None); Ok(()) }
            Err(e) => { st("error", Some(e.to_string())); Err(e) }
        }
    }
    pub async fn unload_model(&self, reference: &str) -> Result<()> {
        let (r, id) = split_ref(reference)?;
        let st = |state: &str| self.events.emit("model:state", &ModelState { model: reference, state, detail: None });
        st("unloading");
        let res = self.runtime(r)?.unload(id).await;
        st("offline");
        res
    }
    pub async fn remove_model(&self, reference: &str) -> Result<u64> {
        let (r, id) = split_ref(reference)?;
        let freed = match r {
            "llamacpp" => {
                self.llama.unload(id).await?;
                Store(self.db.clone()).remove(id)?
            }
            "ollama" => {
                let size = self.ollama.models().await?.into_iter().find(|m| m.id == id).and_then(|m| m.size).unwrap_or(0);
                self.ollama.delete(id).await?;
                size
            }
            _ => return Err(Error::Invalid("Remove this model in the program that manages it.".into())),
        };
        if self.settings.read().default_model.as_deref() == Some(reference) {
            let s = Settings { default_model: None, ..self.settings.read().clone() };
            self.set_settings(s)?;
        }
        self.events.emit("models:changed", &());
        Ok(freed)
    }
    pub fn import_model(&self, path: &Path) -> Result<Installed> {
        let m = Store(self.db.clone()).import(path)?;
        self.events.emit("models:changed", &());
        Ok(m)
    }

    /// True when the registry now serves different files for an installed model.
    pub async fn has_update(&self, reference: &str) -> Result<bool> {
        let (r, id) = split_ref(reference)?;
        match r {
            "llamacpp" => {
                let m = Store(self.db.clone()).get(id)?;
                let repo = m.key.as_deref().and_then(|k| k.strip_prefix("hf:")).ok_or_else(|| Error::Invalid("Imported files have no online source to check.".into()))?;
                let now = self.catalog.hf.files(repo).await?;
                Ok(m.origin.iter().any(|o| now.iter().find(|f| f.path == o.path).is_some_and(|f| f.sha256.is_some() && f.sha256 != o.sha256)))
            }
            "ollama" => {
                let have = self.ollama.models().await?.into_iter().find(|m| m.id == id).and_then(|m| m.digest).ok_or_else(|| Error::NotFound("That model is not installed.".into()))?;
                Ok(self.catalog.ollama.manifest(id).await?.digest != have.trim_start_matches("sha256:"))
            }
            _ => Err(Error::Invalid("Updates are handled by the program that manages this model.".into())),
        }
    }

    pub async fn plan_llama(&self) -> Result<install::Plan> {
        let h = self.hardware().ok_or_else(|| Error::Invalid("Scan your hardware first.".into()))?;
        let p = install::plan(&self.net, &h, &self.paths.data.join("runtimes").join("llama.cpp")).await?;
        *self.install_plan.lock() = Some(p.clone());
        Ok(p)
    }
    /// Installs a build from the plan the user was just shown; the interface can only name it.
    pub async fn install_llama(&self, version: &str, build: &str) -> Result<()> {
        let p = self.install_plan.lock().clone().filter(|p| p.version == version).ok_or_else(|| Error::Invalid("Review the installation again.".into()))?;
        let b = p.builds.iter().find(|b| b.id == build).ok_or_else(|| Error::NotFound("That build is not available.".into()))?;
        let t = CancellationToken::new();
        if self.install_token.lock().replace(t.clone()).is_some_and(|o| !o.is_cancelled()) {
            return Err(Error::Invalid("An installation is already running.".into()));
        }
        let r = install::install(&self.net, &self.events, &p.version, b, &self.paths.data.join("runtimes").join("llama.cpp"), &t).await;
        *self.install_token.lock() = None;
        r.map(|p| tracing::info!("installed llama.cpp at {}", p.display()))
    }
    /// Get llama.cpp ready without further questions: choose the build for this hardware, add the
    /// Microsoft runtime if Windows lacks it, install, and check that the engine starts.
    pub async fn setup_engine(&self) -> Result<()> {
        let old = self.llama.managed_build();
        if self.llama.find_binary().is_some() && !self.llama.outdated() {
            return Ok(());
        }
        if !cfg!(windows) {
            return Err(Error::Invalid("Automatic setup is only available on Windows. Choose a llama-server program in Settings.".into()));
        }
        let step = |step| self.events.emit("runtime:install", &install::Progress { done: 0, total: 0, step });
        step("plan");
        let plan = self.plan_llama().await?;
        // An update keeps the kind of build that is in use.
        let build = plan.builds.iter().find(|b| old.as_ref().is_some_and(|(_, k)| *k == b.id)).or(plan.builds.iter().find(|b| b.recommended)).or(plan.builds.first()).ok_or_else(|| Error::NotFound("No llama.cpp build fits this computer.".into()))?;
        #[cfg(windows)]
        if install::vc::missing() {
            step("runtime");
            install::vc::install(&self.net, &self.paths.data.join("runtimes")).await?;
        }
        self.install_llama(&plan.version, &build.id).await?;
        step("check");
        let dir = self.paths.data.join("runtimes").join("llama.cpp");
        let new = format!("{}-{}", plan.version, build.id);
        let s = self.llama.status().await;
        if s.version.is_none() {
            if old.is_some() {
                // The build that worked before takes over again.
                let _ = std::fs::remove_dir_all(dir.join(&new));
            }
            return Err(Error::Runtime("llama.cpp was installed but does not start. Try another build in Installed > Engines.".into()));
        }
        // Builds this app installed earlier are no longer used. One that still runs stays until next time.
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name != new && install::parse_folder(&name).is_some() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        Ok(())
    }
    pub fn cancel_install(&self) {
        if let Some(t) = &*self.install_token.lock() {
            t.cancel();
        }
    }

    // ---- chat ------------------------------------------------------------------

    pub fn send(&self, r: SendRequest) -> Result<(Message, Message)> {
        let (rt, model) = self.chat_model(&r.conversation_id)?;
        let u = self.chats.add_user(&r.conversation_id, &r.content, r.images)?;
        Ok((u, self.chats.generate(&r.conversation_id, rt, &model)?))
    }
    pub fn regenerate(&self, conv: &str) -> Result<Message> {
        let (rt, model) = self.chat_model(conv)?;
        self.chats.drop_last_reply(conv)?;
        self.chats.generate(conv, rt, &model)
    }
    pub fn edit_message(&self, id: &str, content: &str) -> Result<Message> {
        let conv = self.chats.edit_user(id, content)?;
        let (rt, model) = self.chat_model(&conv)?;
        self.chats.generate(&conv, rt, &model)
    }
    fn chat_model(&self, conv: &str) -> Result<(Arc<dyn Runtime>, String)> {
        let m = self.chats.get(conv)?.model.ok_or_else(|| Error::Invalid("Choose a model first.".into()))?;
        Ok((self.runtime(split_ref(&m)?.0)?, m))
    }

    // ---- performance -------------------------------------------------------------

    pub fn watch_performance(&self, on: bool) -> Vec<Sample> {
        let mut w = self.watch.lock();
        if on && w.is_none() {
            *w = Some(self.monitor.watch());
        } else if !on {
            *w = None;
        }
        self.monitor.history()
    }

    pub async fn run_benchmark(&self, refs: Vec<String>, protocol: &str) -> Result<Vec<BenchResult>> {
        if refs.is_empty() || refs.len() > 10 {
            return Err(Error::Invalid("Choose between 1 and 10 models.".into()));
        }
        if !self.chats.active_ids().is_empty() {
            return Err(Error::Invalid("Wait for the current reply to finish; it would distort the results.".into()));
        }
        let t = CancellationToken::new();
        {
            let mut g = self.bench_token.lock();
            if g.is_some() {
                return Err(Error::Invalid("A benchmark is already running.".into()));
            }
            *g = Some(t.clone());
        }
        let r = self.bench_all(refs, protocol, &t).await;
        *self.bench_token.lock() = None;
        self.events.emit("bench:progress", &());
        r
    }
    async fn bench_all(&self, refs: Vec<String>, protocol: &str, t: &CancellationToken) -> Result<Vec<BenchResult>> {
        let o = LoadOptions::new(&self.settings.read(), None);
        let p = Protocol::new(protocol, &o)?;
        let models = self.local_models().await.models;
        let hw = self.hardware();
        let gpu = hw.as_ref().and_then(|h| h.accelerators().first().map(|g| g.name.clone()));
        let cpu = hw.and_then(|h| h.cpu.model);
        // Free memory from other models first, or the first test would run under pressure.
        for rt in self.runtimes() {
            for l in rt.loaded().await.unwrap_or_default() {
                let _ = rt.unload(split_ref(&l.reference)?.1).await;
            }
        }
        let mut out = vec![];
        let steps = refs.len() as u32 * (p.runs + 1);
        for (i, r) in refs.iter().enumerate() {
            let m = models.iter().find(|m| m.reference == *r).ok_or_else(|| Error::NotFound(format!("{r} is not installed.")))?;
            let rt = self.runtime(&m.runtime)?;
            let res = self.bench.run(rt.clone(), m, &p, cpu.clone(), gpu.clone(), i as u32 * (p.runs + 1), steps, t).await;
            let _ = rt.unload(&m.id).await;
            out.push(res?);
        }
        Ok(out)
    }
    pub fn cancel_benchmark(&self) {
        if let Some(t) = &*self.bench_token.lock() {
            t.cancel();
        }
    }

    // ---- application -------------------------------------------------------------

    pub async fn check_update(&self) -> Result<UpdateInfo> {
        let repo = self.settings.read().update_repo.clone();
        let mut u = UpdateInfo { configured: !repo.is_empty(), current: VERSION.into(), latest: None, newer: false, url: None };
        if repo.is_empty() {
            return Ok(u);
        }
        let r = self.net.get_retry(&format!("https://api.github.com/repos/{repo}/releases/latest")).await?;
        let v: serde_json::Value = serde_json::from_slice(&crate::net::read_capped(r, 4 << 20).await?)?;
        u.latest = v["tag_name"].as_str().map(|t| t.trim_start_matches('v').to_string());
        u.newer = u.latest.as_deref().is_some_and(|l| is_newer(l, VERSION));
        u.url = v["html_url"].as_str().filter(|x| x.starts_with("https://github.com/")).map(String::from);
        Ok(u)
    }

    /// Technical report for troubleshooting. Contains no conversations and no user name.
    pub async fn diagnostics(&self) -> Result<String> {
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let s = self.settings.read().clone();
        let v = serde_json::json!({
            "app": {"name": "Muse AI", "version": VERSION, "createdAt": now_iso()},
            "hardware": self.hardware(),
            "runtimes": self.runtime_status().await,
            "settings": s,
            "catalogue": self.catalog.status()?,
            "models": self.local_models().await.models.iter().map(|m| serde_json::json!({"name": m.name, "runtime": m.runtime, "quant": m.quant, "size": m.size, "architecture": m.architecture, "missing": m.missing})).collect::<Vec<_>>(),
            "database": {"bytes": size(&self.paths.data.join("muse.db"))},
            "engineLog": self.llama.log_tail(),
            "log": diag::tail(&self.logs_dir(), 200)?,
        });
        Ok(diag::redact(&serde_json::to_string_pretty(&v)?))
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.paths.data.join("logs")
    }
}

pub fn is_newer(a: &str, b: &str) -> bool {
    let p = |s: &str| s.split(['.', '-', '+']).take(3).map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    p(a) > p(b)
}

fn check_writable(d: &Path) -> Result<()> {
    let bad = |e: std::io::Error| Error::Invalid(format!("Muse AI cannot save files in that folder: {e}"));
    std::fs::create_dir_all(d).map_err(bad)?;
    let t = d.join(format!(".muse-{}", new_id()));
    std::fs::write(&t, b"").map_err(bad)?;
    std::fs::remove_file(&t).map_err(bad)
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::is_newer("1.10.0", "1.9.9") && !super::is_newer("1.0.0", "1.0.0") && !super::is_newer("junk", "1.0.0"));
    }
}
