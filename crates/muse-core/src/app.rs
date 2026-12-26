// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{
    backup::{self, Summary}, bench::*, catalog::{recommend::*, *}, chat::*, compat::*, db::Db, diag, downloads::*, error::*, events::*, hardware::{self, HardwareReport}, installed::*, net::Net, perf::*,
    runtime::{install, llamacpp::LlamaCpp, ollama::Ollama, openai::OpenAi, *},
    settings::{self, Settings}, update::{self, UpdateInfo}, util::*,
};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub struct Paths {
    pub data: PathBuf,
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
    pub skills: Arc<crate::skills::Skills>,
    pub hearing: Arc<crate::hearing::Hearing>,
    pub media: Arc<crate::media::Media>,
    pub monitor: Arc<Monitor>,
    pub bench: Arc<Bench>,
    hardware: RwLock<Option<HardwareReport>>,
    watch: Mutex<Option<Watch>>,
    bench_token: Mutex<Option<CancellationToken>>,
    install_token: Mutex<Option<CancellationToken>>,
    install_plan: Mutex<Option<install::Plan>>,
    pub voice: crate::voice::Voice,
    pub extensions: Arc<crate::extensions::Extensions>,
    pub workspaces: Arc<crate::workspaces::Workspaces>,
    pub reminders: crate::reminders::Reminders,
    github: String,
    update_token: Mutex<Option<CancellationToken>>,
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
    pub parts: Vec<(String, String, u64)>,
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

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SendRequest {
    pub conversation_id: String,
    pub content: String,
    pub images: Vec<String>,
    pub documents: Vec<crate::documents::Document>,
    pub quoted: bool,
    pub web: Option<String>,
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

impl Muse {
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
        net.set_proxy(&s.proxy)?;
        let settings = Arc::new(RwLock::new(s));
        let monitor = Monitor::new(events.clone());
        let hw: Option<HardwareReport> = db.kv_get("hardware")?.and_then(|j| serde_json::from_str(&j).ok());
        if let Some(h) = &hw {
            monitor.set_gpus(h.gpus.clone());
        }
        let extensions = Arc::new(crate::extensions::Extensions::new(db.clone(), net.clone(), events.clone(), paths.data.join("extensions")));
        let skills = Arc::new(crate::skills::Skills::new(db.clone(), net.clone(), events.clone()));
        let workspaces = Arc::new(crate::workspaces::Workspaces::new(db.clone(), extensions.clone()));
        let web = crate::web::Web::new(net.clone(), endpoints.web.clone(), endpoints.wiki.clone());
        let github = endpoints.github.clone();
        crate::update::clean(&paths.data.join("updates"));
        let me = Arc::new(Self {
            github,
            update_token: Default::default(),
            workspaces: workspaces.clone(),
            reminders: crate::reminders::Reminders::new(db.clone(), events.clone()),
            catalog: Arc::new(Catalog::new(db.clone(), net.clone(), events.clone(), endpoints)?),
            downloads: Downloads::new(db.clone(), net.clone(), events.clone(), settings.clone())?,
            ollama: Arc::new(Ollama::new(net.clone(), settings.clone())),
            llama: Arc::new(LlamaCpp::new(net.clone(), settings.clone(), Store(db.clone()), paths.data.join("runtimes").join("llama.cpp"))),
            chats: Arc::new(Chats::new(db.clone(), events.clone(), settings.clone(), monitor.live.clone(), extensions.clone(), skills.clone(), workspaces.clone(), web)?),
            hearing: Arc::new(crate::hearing::Hearing::new(net.clone(), events.clone(), paths.data.join("runtimes").join(install::HEARING.folder), paths.data.join("hearing"))),
            skills,
            bench: Arc::new(Bench { db: db.clone(), events: events.clone(), monitor: monitor.clone() }),
            media: Arc::new(crate::media::Media::new(db.clone(), events.clone(), settings.clone(), paths.data.join("runtimes").join(install::PICTURES.folder), paths.data.join("creations"))),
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
        let w = Arc::downgrade(&me);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let Some(m) = w.upgrade() else { return };
                if let Err(e) = m.reminders.ring(chrono::Utc::now()) {
                    tracing::error!("reminders could not be checked: {e}");
                }
            }
        });
        let w = Arc::downgrade(&me);
        tokio::spawn(async move {
            let mut n = 0u32;
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let Some(m) = w.upgrade() else { return };
                if let Some(id) = m.llama.reap_idle().await {
                    m.events.emit("model:state", &ModelState { model: &format!("llamacpp:{id}"), state: "offline", detail: None });
                }
                if n % 720 == 0 {
                    let days = m.settings.read().delete_after_days;
                    if m.chats.delete_older(days).is_ok_and(|n| n > 0) {
                        m.events.emit("chats:changed", &());
                    }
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
        crate::maker::end_all();
        self.downloads.shutdown();
        self.llama.kill_now();
        self.ollama.kill_now();
        self.extensions.kill_now();
        self.media.cancel();
        self.hearing.kill_now();
        let _ = self.chats.forget_temporary();
        if self.settings.read().clear_on_exit {
            let _ = self.chats.delete_all();
            let _ = self.media.delete_all();
            let _ = self.chats.memories.clear();
        }
    }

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
        if s.proxy != old.proxy {
            self.net.set_proxy(&s.proxy)?;
        }
        settings::save(&self.db, &s)?;
        self.net.set_local_only(s.local_only);
        *self.settings.write() = s.clone();
        self.downloads.pump();
        self.events.emit("settings:changed", &s);
        Ok(s)
    }

    pub fn search(&self, q: &Query, ctx: Option<u32>) -> QueryResult {
        self.catalog.query(q, &self.machine(), self.context(ctx))
    }
    pub fn recommendations(&self) -> Vec<Recommendation> {
        if self.hardware().is_none() { vec![] } else { recommend(&self.catalog, &self.machine(), self.context(None)) }
    }
    pub fn best_for(&self, purpose: &str) -> Vec<Recommendation> {
        if self.hardware().is_none() { vec![] } else { best_for(&self.catalog, &self.machine(), self.context(None), purpose) }
    }
    pub async fn detail(&self, key: &str, ctx: Option<u32>, force: bool) -> Result<ModelDetail> {
        self.catalog.detail(key, &self.machine(), self.context(ctx), force).await
    }

    pub async fn plan_download(&self, key: &str, variant: &str, ctx: Option<u32>) -> Result<DownloadPlan> {
        let d = self.detail(key, ctx, false).await?;
        let v = d.variants.iter().find(|v| v.id == variant).ok_or_else(|| Error::NotFound("That version is no longer offered. Refresh the model page.".into()))?;
        let e = &d.entry;
        let ollama = e.source == "ollama";
        let installed = if ollama { self.ollama.models().await.unwrap_or_default().iter().any(|m| m.id == format!("{}:{variant}", e.id)) } else { Store(self.db.clone()).find(key, variant)?.is_some() };
        let blocked = if e.cloud {
            Some("This is a cloud service, not a model you can download.".to_string())
        } else if e.gated {
            Some("The publisher requires you to accept their terms on Hugging Face first. Fluffin does not sign in on your behalf; download the file from the model page, then import it.".into())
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
            files: v.files.len().max(1) + d.projector.is_some() as usize + d.parts.len(),
            size: v.size.map(|x| x + d.projector.as_ref().map(|p| p.size).unwrap_or(0) + d.parts.iter().map(|p| p.file.size).sum::<u64>()),
            parts: d.parts.iter().map(|p| (p.role.clone(), p.repo.clone(), p.file.size)).collect(),
            free: hardware::free_space(Path::new(&s.models_dir)),
            projector_size: d.projector.as_ref().map(|p| p.size),
            verifiable: ollama || v.files.iter().chain(d.projector.iter()).chain(d.parts.iter().map(|p| &p.file)).all(|f| f.sha256.is_some()),
            compat: v.compat.clone(),
            installed,
            downloading: self.downloads.is_busy(key, variant),
            blocked,
        })
    }

    fn model_dir(&self, s: &Settings, id: &str) -> PathBuf {
        id.split('/').fold(PathBuf::from(&s.models_dir), |p, x| p.join(x))
    }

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
        } else if let Some(r) = crate::media::recipe_for_repo(&e.id) {
            j.recipe = Some(r.id.into());
            j.dir = self.settings.read().models_dir.clone();
            let own = v.files.iter().map(|f| (e.id.as_str(), f, false));
            for (repo, f, part) in own.chain(d.parts.iter().map(|p| (p.repo.as_str(), &p.file, true))) {
                j.files.push(JobFile { path: format!("{repo}/{}", f.path), url: self.catalog.hf.file_url(repo, &f.path)?, size: f.size, sha256: f.sha256.clone(), part, ..Default::default() });
            }
        } else {
            j.dir = self.model_dir(&self.settings.read(), &e.id).to_string_lossy().into();
            for (f, projector) in v.files.iter().map(|f| (f, false)).chain(d.projector.iter().map(|f| (f, true))) {
                j.files.push(JobFile { path: f.path.clone(), url: self.catalog.hf.file_url(&e.id, &f.path)?, size: f.size, sha256: f.sha256.clone(), projector, ..Default::default() });
            }
        }
        self.downloads.add(j)
    }

    fn extras(&self) -> Vec<Arc<dyn Runtime>> {
        let s = self.settings.read();
        let mk = |id: &str, name: &str, base: &str| Arc::new(OpenAi { id: id.into(), name: name.into(), base: base.into(), key: None, net: self.net.clone() }) as Arc<dyn Runtime>;
        std::iter::once(mk("lmstudio", "LM Studio", &s.lmstudio_url)).chain(s.custom_servers.iter().map(|c| mk(&format!("custom-{}", c.id), &c.name, &c.url))).collect()
    }
    pub fn runtimes(&self) -> Vec<Arc<dyn Runtime>> {
        let mut v: Vec<Arc<dyn Runtime>> = vec![self.ollama.clone(), self.llama.clone(), self.media.clone()];
        v.extend(self.extras());
        v
    }
    pub fn runtime(&self, id: &str) -> Result<Arc<dyn Runtime>> {
        self.runtimes().into_iter().find(|r| r.id() == id).ok_or_else(|| Error::NotFound("The program that runs this model is no longer configured.".into()))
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
            crate::media::ID => Store(self.db.clone()).remove(id)?,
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
        let p = install::plan(&install::LLAMA, &self.net, &h, &self.paths.data.join("runtimes").join("llama.cpp")).await?;
        *self.install_plan.lock() = Some(p.clone());
        Ok(p)
    }
    pub async fn install_llama(&self, version: &str, build: &str) -> Result<()> {
        let p = self.install_plan.lock().clone().filter(|p| p.version == version).ok_or_else(|| Error::Invalid("Review the installation again.".into()))?;
        let b = p.builds.iter().find(|b| b.id == build).ok_or_else(|| Error::NotFound("That build is not available.".into()))?;
        let t = CancellationToken::new();
        if self.install_token.lock().replace(t.clone()).is_some_and(|o| !o.is_cancelled()) {
            return Err(Error::Invalid("An installation is already running.".into()));
        }
        let r = install::install(&install::LLAMA, &self.net, &self.events, &p.version, b, &self.paths.data.join("runtimes").join("llama.cpp"), &t).await;
        *self.install_token.lock() = None;
        r.map(|p| tracing::info!("installed llama.cpp at {}", p.display()))
    }
    pub async fn setup_engine(&self) -> Result<()> {
        let old = self.llama.managed_build();
        if self.llama.find_binary().is_some() && !self.llama.outdated() {
            return Ok(());
        }
        if !cfg!(windows) {
            return Err(Error::Invalid("Automatic setup is only available on Windows. Choose a llama-server program in Settings.".into()));
        }
        let step = |step| self.events.emit("runtime:install", &install::Progress { id: "llamacpp", done: 0, total: 0, step });
        step("plan");
        let plan = self.plan_llama().await?;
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
                let _ = std::fs::remove_dir_all(dir.join(&new));
            }
            return Err(Error::Runtime("llama.cpp was installed but does not start. Try another build in Installed > Engines.".into()));
        }
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name != new && install::parse_folder(&name).is_some() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        Ok(())
    }
    pub async fn setup_program(&self, prog: &'static install::Program) -> Result<()> {
        let dir = self.paths.data.join("runtimes").join(prog.folder);
        let exe = if cfg!(windows) { format!("{}.exe", prog.exe) } else { prog.exe.to_string() };
        if install::newest(&dir, &exe).is_some() || find_on_path(prog.exe).is_some() {
            return Ok(());
        }
        if !cfg!(windows) {
            return Err(Error::Invalid(format!("Automatic setup is only available on Windows. Put {} on your PATH.", prog.exe)));
        }
        let t = CancellationToken::new();
        {
            let mut g = self.install_token.lock();
            if g.is_some() {
                return Err(Error::Invalid("Another program is being set up. Try again when it is done.".into()));
            }
            *g = Some(t.clone());
        }
        let r = async {
            let step = |step| self.events.emit("runtime:install", &install::Progress { id: prog.id, done: 0, total: 0, step });
            step("plan");
            let h = self.hardware().unwrap_or_default();
            let plan = install::plan(prog, &self.net, &h, &dir).await?;
            let build = plan.builds.iter().find(|b| b.recommended).or(plan.builds.first()).ok_or_else(|| Error::NotFound(format!("No {} build fits this computer.", prog.name)))?;
            #[cfg(windows)]
            if install::vc::missing() {
                step("runtime");
                install::vc::install(&self.net, &self.paths.data.join("runtimes")).await?;
            }
            install::install(prog, &self.net, &self.events, &plan.version, build, &dir, &t).await.map(|_| ())
        }
        .await;
        *self.install_token.lock() = None;
        r
    }
    pub fn media_models(&self) -> Result<Vec<crate::media::MediaModel>> {
        self.media.models(&self.machine())
    }
    pub async fn setup_hearing(&self) -> Result<()> {
        self.setup_program(&install::HEARING).await?;
        let t = CancellationToken::new();
        *self.install_token.lock() = Some(t.clone());
        let r = self.hearing.fetch_model(&t).await;
        *self.install_token.lock() = None;
        r
    }
    pub async fn make(&self, q: crate::media::MakeRequest) -> Result<crate::media::Creation> {
        self.setup_program(&install::PICTURES).await?;
        for l in self.llama.loaded().await.unwrap_or_default() {
            self.unload_model(&l.reference).await?;
        }
        self.media.make(q).await
    }
    pub fn cancel_install(&self) {
        if let Some(t) = &*self.install_token.lock() {
            t.cancel();
        }
    }

    pub fn send(&self, r: SendRequest) -> Result<(Message, Message)> {
        let (rt, model) = self.chat_model(&r.conversation_id)?;
        let s = self.settings.read().clone();
        if r.web.is_some() && !s.web_search {
            return Err(Error::Invalid("Web search is off. Turn it on in Settings first.".into()));
        }
        let u = self.chats.add_user_with(&r.conversation_id, &r.content, r.images, r.documents)?;
        if s.memory && !r.quoted {
            if let Err(e) = self.chats.memories.learn(&r.content, !s.save_history) {
                tracing::warn!("nothing was remembered: {e}");
            }
        }
        Ok((u, self.chats.generate(&r.conversation_id, rt, &model, r.web)?))
    }
    pub async fn warm(&self, conv: &str) -> Result<()> {
        let (rt, model) = self.chat_model(conv)?;
        self.chats.warm(conv, rt, &model).await
    }
    pub fn regenerate(&self, conv: &str) -> Result<Message> {
        let (rt, model) = self.chat_model(conv)?;
        let web = self.chats.searched(conv)?;
        self.chats.drop_last_reply(conv)?;
        self.chats.generate(conv, rt, &model, web)
    }
    pub fn edit_message(&self, id: &str, content: &str) -> Result<Message> {
        let conv = self.chats.edit_user(id, content)?;
        let (rt, model) = self.chat_model(&conv)?;
        self.chats.generate(&conv, rt, &model, None)
    }
    fn chat_model(&self, conv: &str) -> Result<(Arc<dyn Runtime>, String)> {
        let m = self.chats.get(conv)?.model.ok_or_else(|| Error::Invalid("Choose a model first.".into()))?;
        Ok((self.runtime(split_ref(&m)?.0)?, m))
    }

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

    pub async fn check_update(&self) -> Result<UpdateInfo> {
        Ok(update::look(&self.net, &self.github).await?.info)
    }
    pub async fn download_update(&self) -> Result<PathBuf> {
        let t = CancellationToken::new();
        {
            let mut g = self.update_token.lock();
            if g.is_some() {
                return Err(Error::Invalid("The new version is already being downloaded.".into()));
            }
            *g = Some(t.clone());
        }
        let r = update::download(&self.net, &self.events, &self.github, &self.paths.data.join("updates"), &t).await;
        *self.update_token.lock() = None;
        r
    }
    pub fn cancel_update(&self) {
        if let Some(t) = &*self.update_token.lock() {
            t.cancel();
        }
    }

    pub fn save_backup(&self, to: &Path) -> Result<Summary> {
        backup::save(&self.db, &self.settings.read().clone(), to)
    }
    pub fn restore_backup(&self, from: &Path) -> Result<(Summary, Settings)> {
        let now = self.settings.read().clone();
        let r = backup::restore(&self.db, &now, from)?;
        for e in ["chats:changed", "memories:changed", "reminders:changed", "extensions:changed", "workspaces:changed"] {
            self.events.emit(e, &());
        }
        Ok(r)
    }

    pub async fn diagnostics(&self) -> Result<String> {
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let s = self.settings.read().clone();
        let v = serde_json::json!({
            "app": {"name": "Fluffin", "version": VERSION, "createdAt": now_iso()},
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
    let bad = |e: std::io::Error| Error::Invalid(format!("Fluffin cannot save files in that folder: {e}"));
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
