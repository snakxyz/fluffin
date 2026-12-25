//! Extensions: small programs that give a model tools, spoken to over the Model Context
//! Protocol (stdin and stdout, one JSON message per line).
//!
//! An extension is somebody else's program and runs with the user's rights, so:
//! nothing is added without the user agreeing, ready-made ones come from fixed versions with
//! known checksums, no shell is involved, and `chat.rs` asks before a tool is used.
use crate::{db::Db, error::*, events::Events, net::*, runtime::{install, llamacpp::tie_to_app}, util::*};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

/// Node.js runs the ready-made extensions. Only downloaded when the computer has none.
const NODE: (&str, u64, &str) = ("https://nodejs.org/dist/v26.15.1/node-v26.15.1-win-x64.zip", 41_382_715, "d2547f11d5f9b9d227c73ae32ce7c47ea9acfdf1fe77421268909c5e0c37de1e");
const NODE_DIR: &str = "node-v26.15.1-win-x64";
/// Older ones cannot run every ready-made extension.
const NODE_MIN: u32 = 20;
const START: Duration = Duration::from_secs(60);
const CALL: Duration = Duration::from_secs(180);
const MAX_LINE: u64 = 32 << 20;

struct Ready {
    id: &'static str,
    name: &'static str,
    maker: &'static str,
    about: &'static str,
    url: &'static str,
    license: &'static str,
    /// Bytes npm downloads, measured once and rounded up.
    size: u64,
    online: bool,
    folder: bool,
    entry: &'static str,
    args: &'static [&'static str],
    /// Only these are offered to the model: every tool costs room in the conversation.
    tools: &'static [&'static str],
    package: &'static str,
    lock: &'static str,
}
macro_rules! package {
    ($id:literal) => {
        (include_str!(concat!("../extensions/", $id, "/package.json")), include_str!(concat!("../extensions/", $id, "/package-lock.json")))
    };
}
const READY: &[Ready] = &[
    Ready {
        id: "files", name: "Files", maker: "the Model Context Protocol project", about: "Finds, reads and writes files in one folder you choose.",
        url: "https://github.com/modelcontextprotocol/servers", license: "MIT and Apache-2.0", size: 6 << 20, online: false, folder: true,
        entry: "@modelcontextprotocol/server-filesystem/dist/index.js", args: &[],
        tools: &["list_directory", "read_text_file", "search_files", "get_file_info", "write_file", "edit_file", "create_directory", "move_file"],
        package: package!("files").0, lock: package!("files").1,
    },
    Ready {
        id: "browser", name: "Browser", maker: "Microsoft", about: "Opens web pages in a separate Edge window, reads them, clicks and types.",
        url: "https://github.com/microsoft/playwright-mcp", license: "Apache-2.0", size: 6 << 20, online: true, folder: false,
        entry: "@playwright/mcp/cli.js", args: &["--browser", "msedge", "--isolated"],
        tools: &["browser_navigate", "browser_snapshot", "browser_click", "browser_type", "browser_press_key", "browser_select_option", "browser_navigate_back", "browser_wait_for"],
        package: package!("browser").0, lock: package!("browser").1,
    },
    Ready {
        id: "memory", name: "Memory", maker: "the Model Context Protocol project", about: "Remembers facts between conversations, in a file on this computer.",
        url: "https://github.com/modelcontextprotocol/servers", license: "MIT and Apache-2.0", size: 5 << 20, online: false, folder: false,
        entry: "@modelcontextprotocol/server-memory/dist/index.js", args: &[],
        tools: &["create_entities", "create_relations", "add_observations", "delete_entities", "search_nodes", "read_graph"],
        package: package!("memory").0, lock: package!("memory").1,
    },
    Ready {
        id: "docs", name: "Code documentation", maker: "Upstash", about: "Looks up current documentation for programming libraries on context7.com.",
        url: "https://github.com/upstash/context7", license: "MIT", size: 14 << 20, online: true, folder: false,
        entry: "@upstash/context7-mcp/dist/index.js", args: &[], tools: &[],
        package: package!("docs").0, lock: package!("docs").1,
    },
];
fn ready(id: &str) -> Option<&'static Ready> {
    READY.iter().find(|r| r.id == id)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tool {
    pub name: String,
    pub title: Option<String>,
    pub description: String,
    pub schema: Value,
    /// The extension says that this tool changes nothing.
    pub reads: bool,
}

/// An added extension as it is stored. `env` can hold keys, so its values never leave the core.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    id: String,
    name: String,
    /// Empty for ready-made ones, which are described by `READY`.
    command: String,
    args: Vec<String>,
    /// Values are protected with the Windows account, see `protect`.
    env: BTreeMap<String, String>,
    folder: Option<String>,
    enabled: bool,
    tools: Vec<Tool>,
}

/// What the interface shows.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub maker: Option<&'static str>,
    pub about: Option<&'static str>,
    pub url: Option<&'static str>,
    pub license: Option<&'static str>,
    pub added: bool,
    pub enabled: bool,
    pub running: bool,
    /// Can use the internet. Always true for programs the user added, as Muse AI cannot know.
    pub online: bool,
    pub needs_folder: bool,
    pub folder: Option<String>,
    /// The exact program and arguments, for ones the user added.
    pub command: Option<String>,
    pub secrets: Vec<String>,
    pub tools: Vec<Tool>,
    /// Room its tools take in every conversation.
    pub tokens: usize,
    /// Bytes still to download, Node.js included.
    pub download: u64,
    pub error: Option<String>,
}

/// One program from a pasted configuration, shown before it may run.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Custom {
    pub name: String,
    pub command: String,
    pub secrets: Vec<String>,
    /// Bytes of Node.js that have to be downloaded first.
    pub download: u64,
    #[serde(skip)]
    program: (String, Vec<String>, BTreeMap<String, String>),
}

/// A tool as the model sees it.
#[derive(Debug, Clone)]
pub struct Offer {
    /// The name the model uses, unique over all extensions.
    pub function: String,
    pub extension: String,
    pub extension_name: String,
    pub tool: Tool,
}
impl Offer {
    pub fn definition(&self) -> Value {
        json!({"type": "function", "function": {"name": self.function, "description": self.tool.description, "parameters": self.tool.schema}})
    }
}

pub struct Extensions {
    db: Arc<Db>,
    net: Net,
    events: Events,
    dir: PathBuf,
    running: Mutex<HashMap<String, Arc<Client>>>,
    errors: Mutex<HashMap<String, String>>,
    /// One at a time: adding, starting and removing.
    work: tokio::sync::Mutex<()>,
    adding: Mutex<Option<CancellationToken>>,
    /// Major versions of the Node.js programs found on PATH.
    versions: Mutex<HashMap<PathBuf, u32>>,
}

#[derive(Serialize)]
struct Progress<'a> {
    id: &'a str,
    step: &'a str,
    done: u64,
    total: u64,
}

impl Extensions {
    pub fn new(db: Arc<Db>, net: Net, events: Events, dir: PathBuf) -> Self {
        Self { db, net, events, dir, running: Default::default(), errors: Default::default(), work: Default::default(), adding: Default::default(), versions: Default::default() }
    }

    fn load(&self) -> Vec<Entry> {
        self.db.kv_get("extensions").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
    }
    fn save(&self, v: &[Entry]) -> Result<()> {
        self.db.kv_set("extensions", &serde_json::to_string(v)?)?;
        self.events.emit("extensions:changed", &());
        Ok(())
    }
    fn change(&self, id: &str, f: impl FnOnce(&mut Entry)) -> Result<()> {
        let mut v = self.load();
        f(v.iter_mut().find(|e| e.id == id).ok_or_else(gone)?);
        self.save(&v)
    }

    pub fn list(&self) -> Vec<Extension> {
        let (added, node) = (self.load(), if self.node().is_some() { 0 } else { NODE.1 });
        let of = |r: Option<&'static Ready>, e: Option<&Entry>| {
            let id = r.map(|r| r.id.to_string()).or(e.map(|e| e.id.clone())).unwrap_or_default();
            Extension {
                name: r.map(|r| r.name.to_string()).or(e.map(|e| e.name.clone())).unwrap_or_default(),
                maker: r.map(|r| r.maker),
                about: r.map(|r| r.about),
                url: r.map(|r| r.url),
                license: r.map(|r| r.license),
                added: e.is_some(),
                enabled: e.is_some_and(|e| e.enabled),
                running: self.running.lock().get(&id).is_some_and(|c| c.alive()),
                online: r.is_none_or(|r| r.online),
                needs_folder: r.is_some_and(|r| r.folder),
                folder: e.and_then(|e| e.folder.clone()),
                command: e.filter(|_| r.is_none()).map(|e| line(&e.command, &e.args)),
                secrets: e.map(|e| e.env.keys().cloned().collect()).unwrap_or_default(),
                tokens: e.map(|e| offers(e).iter().map(tokens).sum()).unwrap_or(0),
                tools: e.map(|e| e.tools.clone()).unwrap_or_default(),
                download: if e.is_some() { 0 } else { node + r.map(|r| r.size).unwrap_or(0) },
                error: self.errors.lock().get(&id).cloned(),
                id,
            }
        };
        READY.iter().map(|r| of(Some(r), added.iter().find(|e| e.id == r.id))).chain(added.iter().filter(|e| ready(&e.id).is_none()).map(|e| of(None, Some(e)))).collect()
    }

    // ---- adding and removing -----------------------------------------------------

    /// Add a ready-made extension. The interface has shown what it does and its download first.
    pub async fn add(&self, id: &str, folder: Option<String>) -> Result<()> {
        let r = ready(id).ok_or_else(gone)?;
        let folder = match (r.folder, folder) {
            (true, Some(f)) => Some(self.check_folder(&f)?),
            (true, None) => return Err(Error::Invalid("Choose the folder this extension may use.".into())),
            _ => None,
        };
        let e = Entry { id: id.into(), name: r.name.into(), folder, enabled: true, ..Default::default() };
        self.adding(id, |t| async move {
            let node = self.ensure_node(id, &t).await?;
            self.fetch_package(r, &node, &t).await?;
            self.try_and_keep(vec![e], &t).await
        })
        .await
    }

    /// Read a pasted configuration in the format other apps use, without running anything.
    pub fn read_custom(&self, text: &str) -> Result<Vec<Custom>> {
        let v = parse_config(text)?;
        let node = if self.node().is_some() { 0 } else { NODE.1 };
        Ok(v.into_iter()
            .map(|(name, command, args, env)| Custom { command: line(&command, &args), secrets: env.keys().cloned().collect(), download: if is_node(&command) { node } else { 0 }, name, program: (command, args, env) })
            .collect())
    }
    /// Add the programs in a configuration. `confirmed` is what the person was shown and agreed to.
    pub async fn add_custom(&self, text: &str, confirmed: &[String]) -> Result<()> {
        let found = self.read_custom(text)?;
        if found.iter().map(|c| &c.command).ne(confirmed.iter()) {
            return Err(Error::Invalid("This is not the program you confirmed. Check it again.".into()));
        }
        let mut new = vec![];
        for c in &found {
            let (command, args, env) = c.program.clone();
            let env = env.into_iter().map(|(k, v)| Ok((k, protect(&v)?))).collect::<Result<_>>()?;
            new.push(Entry { id: new_id(), name: c.name.clone(), command, args, env, enabled: true, ..Default::default() });
        }
        self.adding("custom", |t| async move {
            if found.iter().any(|c| c.download > 0) {
                self.ensure_node("custom", &t).await?;
            }
            self.try_and_keep(new, &t).await
        })
        .await
    }
    async fn adding<F: std::future::Future<Output = Result<()>>>(&self, id: &str, f: impl FnOnce(CancellationToken) -> F) -> Result<()> {
        let t = CancellationToken::new();
        {
            let mut g = self.adding.lock();
            if g.is_some() {
                return Err(Error::Invalid("Another extension is being added.".into()));
            }
            *g = Some(t.clone());
        }
        self.errors.lock().remove(id);
        let r = async {
            let _g = self.work.lock().await;
            f(t).await
        }
        .await;
        *self.adding.lock() = None;
        r
    }
    pub fn cancel_add(&self) {
        if let Some(t) = &*self.adding.lock() {
            t.cancel();
        }
    }
    /// Start each one and ask for its tools. Only ones that work are kept.
    async fn try_and_keep(&self, new: Vec<Entry>, cancel: &CancellationToken) -> Result<()> {
        for mut e in new {
            self.step(&e.id, "Starting", 0, 0);
            self.stop(&e.id).await;
            let c = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), c = self.start(&e) => c? };
            e.tools = c.tools.clone();
            let mut all = self.load();
            all.retain(|x| x.id != e.id);
            self.running.lock().insert(e.id.clone(), c);
            all.push(e);
            self.save(&all)?;
        }
        Ok(())
    }

    pub async fn set_enabled(&self, id: &str, on: bool) -> Result<()> {
        self.errors.lock().remove(id);
        self.change(id, |e| e.enabled = on)?;
        if !on {
            self.stop(id).await;
        }
        Ok(())
    }
    pub async fn set_folder(&self, id: &str, folder: &str) -> Result<()> {
        if !ready(id).is_some_and(|r| r.folder) {
            return Err(gone());
        }
        let f = self.check_folder(folder)?;
        self.change(id, |e| e.folder = Some(f))?;
        self.stop(id).await; // it starts again with the new folder
        Ok(())
    }
    /// Forget an extension and delete its program. What it stored for the user (Memory's file) stays.
    pub async fn remove(&self, id: &str) -> Result<()> {
        if self.adding.lock().is_some() {
            return Err(Error::Invalid("Wait until the extension has been added.".into()));
        }
        let _g = self.work.lock().await;
        self.stop(id).await;
        self.errors.lock().remove(id);
        let mut v = self.load();
        v.retain(|e| e.id != id);
        self.save(&v)?;
        if let Some(r) = ready(id) {
            let _ = std::fs::remove_dir_all(self.dir.join(r.id));
        }
        Ok(())
    }

    /// The folder must exist and must not be so wide that it holds the system or Muse AI's own data.
    fn check_folder(&self, f: &str) -> Result<String> {
        let p = Path::new(f);
        if !p.is_absolute() || !p.is_dir() {
            return Err(Error::NotFound("That folder does not exist.".into()));
        }
        let real = p.canonicalize()?;
        let holds = |inner: &Path| inner.canonicalize().is_ok_and(|i| i.starts_with(&real));
        let own = self.dir.parent().unwrap_or(&self.dir);
        let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
        if real.parent().is_none() || holds(own) || own.canonicalize().is_ok_and(|o| real.starts_with(o)) || windows.is_some_and(|w| holds(&w) || w.canonicalize().is_ok_and(|w| real.starts_with(w))) || home_dir().is_some_and(|h| holds(&h)) {
            return Err(Error::Invalid("That folder is too wide: it holds system files, your whole account or Muse AI's own data. Choose a smaller one, such as a folder in Documents.".into()));
        }
        Ok(f.into())
    }

    // ---- programs --------------------------------------------------------------

    fn step(&self, id: &str, step: &str, done: u64, total: u64) {
        self.events.emit("extensions:adding", &Progress { id, step, done, total });
    }

    /// Node.js and the folder with npm's own scripts: ours first, then one on PATH.
    fn node(&self) -> Option<(PathBuf, PathBuf)> {
        let exe = if cfg!(windows) { "node.exe" } else { "node" };
        let npm = |bin: &Path| [bin.join("node_modules/npm/bin"), bin.join("../lib/node_modules/npm/bin")].into_iter().find(|d| d.join("npm-cli.js").is_file());
        let own = self.dir.join(NODE_DIR);
        if own.join(exe).is_file() {
            return npm(&own).map(|n| (own.join(exe), n));
        }
        let p = find_on_path("node")?;
        let major = *self.versions.lock().entry(p.clone()).or_insert_with(|| {
            let out = quiet_command(&p).as_std_mut().arg("--version").output();
            out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().trim_start_matches('v').split('.').next()?.parse().ok()).unwrap_or(0)
        });
        // On Windows the resolved path would get a prefix that Node.js does not accept.
        let dir = if cfg!(windows) { p.clone() } else { p.canonicalize().ok()? }.parent()?.to_path_buf();
        (major >= NODE_MIN).then(|| npm(&dir).map(|n| (p, n)))?
    }
    async fn ensure_node(&self, id: &str, cancel: &CancellationToken) -> Result<(PathBuf, PathBuf)> {
        if let Some(n) = self.node() {
            return Ok(n);
        }
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Err(Error::NotFound(format!("This extension needs Node.js {NODE_MIN} or newer.")));
        }
        crate::downloads::check_space(&self.dir, 400 << 20)?;
        std::fs::create_dir_all(&self.dir)?;
        let (zip, tmp) = (self.dir.join(".node.zip"), self.dir.join(format!(".node-{}", new_id())));
        let r = async {
            download(&self.net, NODE.0, NODE.1, NODE.2, &zip, cancel, &mut |d| self.step(id, "Downloading Node.js", d, NODE.1)).await?;
            self.step(id, "Unpacking Node.js", 0, 0);
            let (z, t, to) = (zip.clone(), tmp.clone(), self.dir.join(NODE_DIR));
            tokio::task::spawn_blocking(move || -> Result<()> {
                install::unzip(&z, &t)?;
                Ok(std::fs::rename(t.join(NODE_DIR), to)?)
            })
            .await
            .map_err(|e| Error::Runtime(e.to_string()))?
        }
        .await;
        let _ = std::fs::remove_file(&zip);
        let _ = std::fs::remove_dir_all(&tmp);
        r?;
        self.node().ok_or_else(|| Error::Runtime("Node.js was downloaded but cannot be found.".into()))
    }

    /// `npm ci` installs exactly the versions in our lock file and checks the checksum of each.
    /// Install scripts of packages are never run.
    async fn fetch_package(&self, r: &Ready, node: &(PathBuf, PathBuf), cancel: &CancellationToken) -> Result<()> {
        if self.net.local_only() {
            return Err(Error::LocalOnly("registry.npmjs.org".into()));
        }
        self.step(r.id, "Downloading the extension", 0, 0);
        self.stop(r.id).await;
        let dir = self.dir.join(r.id);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("package.json"), r.package)?;
        std::fs::write(dir.join("package-lock.json"), r.lock)?;
        let mut c = quiet_command(&node.0);
        c.arg(node.1.join("npm-cli.js")).args(["ci", "--ignore-scripts", "--no-audit", "--no-fund", "--no-update-notifier", "--loglevel=error", "--registry=https://registry.npmjs.org/"]).arg("--cache").arg(self.dir.join(".npm"));
        c.current_dir(&dir).stdin(std::process::Stdio::null());
        let out = tokio::select! {
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            o = tokio::time::timeout(Duration::from_secs(600), c.output()) => o.map_err(|_| Error::Runtime("Downloading the extension took too long.".into()))??,
        };
        let _ = std::fs::remove_dir_all(self.dir.join(".npm"));
        if !out.status.success() {
            let why: String = String::from_utf8_lossy(&out.stderr).lines().filter(|l| l.contains("npm error")).take(3).collect::<Vec<_>>().join(" ").replace("npm error ", "").chars().take(400).collect();
            return Err(Error::Runtime(format!("The extension could not be downloaded. {why}")));
        }
        Ok(())
    }

    /// The program, arguments and variables for an extension.
    fn program(&self, e: &Entry) -> Result<tokio::process::Command> {
        std::fs::create_dir_all(&self.dir)?;
        let mut c;
        if let Some(r) = ready(&e.id) {
            let (node, _) = self.node().ok_or_else(no_node)?;
            c = quiet_command(node);
            c.arg(self.dir.join(r.id).join("node_modules").join(r.entry)).args(r.args).args(&e.folder);
            c.env("MEMORY_FILE_PATH", self.dir.join("memory.jsonl"));
        } else if is_node(&e.command) {
            let (node, npm) = self.node().ok_or_else(no_node)?;
            let mut path = vec![node.parent().map(PathBuf::from).unwrap_or_default()];
            path.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
            c = quiet_command(node);
            if let Some(cli) = ["npx", "npm"].iter().find(|n| stem(&e.command) == **n) {
                c.arg(npm.join(format!("{cli}-cli.js")));
            }
            c.args(&e.args);
            if let Ok(p) = std::env::join_paths(path) {
                c.env("PATH", p);
            }
        } else {
            let p = Path::new(&e.command);
            let found = if p.is_absolute() { Some(p.to_path_buf()).filter(|p| p.is_file()) } else { find_on_path(&e.command) };
            c = quiet_command(found.ok_or_else(|| Error::NotFound(format!("“{}” is not installed on this computer.", e.command)))?);
            c.args(&e.args);
        }
        for (k, v) in &e.env {
            c.env(k, reveal(v)?);
        }
        c.current_dir(&self.dir);
        Ok(c)
    }
    async fn start(&self, e: &Entry) -> Result<Arc<Client>> {
        if self.net.local_only() && ready(&e.id).is_none_or(|r| r.online) {
            return Err(Error::Invalid(format!("Local-only mode is on, and {} can use the internet.", e.name)));
        }
        let only = ready(&e.id).map(|r| r.tools).unwrap_or(&[]);
        let c = tokio::time::timeout(START, Client::start(self.program(e)?, only)).await.map_err(|_| Error::Runtime(format!("{} did not start in time.", e.name)))?;
        c.map(Arc::new).map_err(|x| Error::Runtime(format!("{} did not start. {x}", e.name)))
    }
    async fn stop(&self, id: &str) {
        let c = self.running.lock().remove(id);
        if let Some(c) = c {
            c.stop().await;
        }
    }
    pub fn kill_now(&self) {
        self.running.lock().drain().for_each(|(_, c)| c.kill());
    }

    // ---- for conversations -------------------------------------------------------

    /// Every tool of the extensions that are on. Nothing is started for this.
    pub fn offers(&self) -> Vec<Offer> {
        let local = self.net.local_only();
        self.load().iter().filter(|e| e.enabled && !(local && ready(&e.id).is_none_or(|r| r.online))).flat_map(offers).collect()
    }
    /// Use a tool, after `chat.rs` has asked. Starts the extension when it is not running.
    /// The result says whether the tool itself reported a problem.
    pub async fn call(&self, o: &Offer, args: Value, cancel: &CancellationToken) -> Result<(String, bool)> {
        let ready = self.running.lock().get(&o.extension).filter(|c| c.alive()).cloned();
        let c = match ready {
            Some(c) => c,
            None => {
                let _g = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), g = self.work.lock() => g };
                let e = self.load().into_iter().find(|e| e.id == o.extension && e.enabled).ok_or_else(gone)?;
                let r = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = self.start(&e) => r };
                let c = r.inspect_err(|x| {
                    self.errors.lock().insert(e.id.clone(), x.to_string());
                })?;
                self.errors.lock().remove(&e.id);
                self.running.lock().insert(e.id.clone(), c.clone());
                self.change(&e.id, |x| x.tools = c.tools.clone())?;
                c
            }
        };
        c.call(&o.tool.name, args, cancel).await
    }
}

fn gone() -> Error {
    Error::NotFound("That extension is no longer there.".into())
}
fn no_node() -> Error {
    Error::NotFound("Node.js is missing. Remove the extension and add it again.".into())
}
fn stem(command: &str) -> String {
    let c = command.to_ascii_lowercase();
    [".cmd", ".exe"].iter().find_map(|x| c.strip_suffix(x)).unwrap_or(&c).into()
}
/// Programs that come with Node.js, for which Muse AI can use its own copy.
fn is_node(command: &str) -> bool {
    matches!(stem(command).as_str(), "node" | "npx" | "npm")
}
/// The command as one readable line. Only for showing: it never goes through a shell.
fn line(command: &str, args: &[String]) -> String {
    std::iter::once(command).chain(args.iter().map(String::as_str)).map(|a| if a.is_empty() || a.contains(char::is_whitespace) { format!("\"{a}\"") } else { a.into() }).collect::<Vec<_>>().join(" ")
}

type Program = (String, String, Vec<String>, BTreeMap<String, String>);
/// Accepts `{"mcpServers": {...}}`, the inner object, or one server.
fn parse_config(text: &str) -> Result<Vec<Program>> {
    let bad = |m: &str| Error::Invalid(m.into());
    if text.len() > 64_000 {
        return Err(bad("That is too long for a configuration."));
    }
    let v: Value = serde_json::from_str(text.trim()).map_err(|_| bad("This is not a configuration in JSON. Copy the whole block from the extension's page, with its outer braces."))?;
    let v = v.get("mcpServers").or(v.get("servers")).cloned().unwrap_or(v);
    let named = if v.get("command").is_some_and(Value::is_string) { json!({"My extension": v}) } else { v };
    let mut out = vec![];
    for (name, s) in named.as_object().ok_or_else(|| bad("No extension was found in this text."))? {
        if s.get("url").is_some() {
            return Err(bad("This extension runs on a web server. Muse AI can only use ones that run on this computer."));
        }
        let command = s["command"].as_str().map(str::trim).filter(|c| !c.is_empty()).ok_or_else(|| bad("The configuration does not say which program to run."))?;
        // A bare name is looked up on PATH; a relative path would depend on the current folder.
        if !Path::new(command).is_absolute() && command.contains(['/', '\\']) {
            return Err(bad("Give the full path of the program."));
        }
        let strings = |v: &Value| -> Result<Vec<String>> { v.as_array().map(|a| a.iter().map(|x| x.as_str().map(String::from).ok_or_else(|| bad("Every argument must be text."))).collect()).unwrap_or(Ok(vec![])) };
        let mut env = BTreeMap::new();
        for (k, v) in s["env"].as_object().into_iter().flatten() {
            if k.is_empty() || k.contains(['=', '\0']) {
                return Err(bad("A variable in the configuration has no valid name."));
            }
            env.insert(k.clone(), v.as_str().map(String::from).unwrap_or_else(|| v.to_string()));
        }
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        out.push((if name.is_empty() { "My extension".into() } else { name }, command.into(), strings(&s["args"])?, env));
    }
    if out.is_empty() || out.len() > 10 {
        return Err(bad("Add between 1 and 10 extensions at once."));
    }
    Ok(out)
}

fn slug(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}
fn offers(e: &Entry) -> Vec<Offer> {
    let mut seen = HashSet::new();
    let prefix: String = slug(&if ready(&e.id).is_some() { e.id.clone() } else { format!("{}_{}", e.name.chars().take(16).collect::<String>(), e.id.chars().take(4).collect::<String>()) });
    e.tools
        .iter()
        .map(|t| {
            // Engines allow 64 letters, digits, _ and - in a name.
            let mut f: String = format!("{prefix}__{}", slug(&t.name)).chars().take(60).collect();
            while !seen.insert(f.clone()) {
                f = format!("{}_{}", f.chars().take(56).collect::<String>(), seen.len());
            }
            Offer { function: f, extension: e.id.clone(), extension_name: e.name.clone(), tool: t.clone() }
        })
        .collect()
}
pub fn tokens(o: &Offer) -> usize {
    crate::chat::rough_tokens(&o.definition().to_string())
}

/// Download one file and keep it only when its size and checksum match.
async fn download(net: &Net, url: &str, size: u64, sha: &str, to: &Path, cancel: &CancellationToken, on: &mut (dyn FnMut(u64) + Send)) -> Result<()> {
    use futures_util::StreamExt;
    use sha2::{Digest, Sha256};
    let resp = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), r = net.get_retry(url) => r? };
    let mut f = tokio::fs::File::create(to).await?;
    let (mut s, mut h, mut got, mut at) = (resp.bytes_stream(), Sha256::new(), 0u64, std::time::Instant::now());
    while let Some(c) = tokio::select! { _ = cancel.cancelled() => return Err(Error::Cancelled), c = s.next() => c } {
        let c = c.map_err(|e| net_err(&host_of(url), e))?;
        got += c.len() as u64;
        if got > size {
            return Err(Error::Checksum(url.into()));
        }
        h.update(&c);
        f.write_all(&c).await?;
        if at.elapsed().as_millis() > 150 {
            at = std::time::Instant::now();
            on(got);
        }
    }
    f.flush().await?;
    if got != size || hex::encode(h.finalize()) != sha {
        return Err(Error::Checksum(url.into()));
    }
    Ok(())
}

// ---- keys ------------------------------------------------------------------------

/// Encrypt a value so that only this Windows account can read it.
#[cfg(windows)]
fn protect(v: &str) -> Result<String> {
    Ok(format!("dpapi:{}", hex::encode(dpapi(v.as_bytes(), true)?)))
}
/// Only Windows is supported. Elsewhere, where the app is developed, the value is stored as it is.
#[cfg(not(windows))]
fn protect(v: &str) -> Result<String> {
    Ok(format!("plain:{v}"))
}
fn reveal(v: &str) -> Result<String> {
    if let Some(p) = v.strip_prefix("plain:") {
        return Ok(p.into());
    }
    #[cfg(windows)]
    if let Some(b) = v.strip_prefix("dpapi:").and_then(|h| hex::decode(h).ok()) {
        return String::from_utf8(dpapi(&b, false)?).map_err(|_| Error::Invalid("A stored key cannot be read. Add the extension again.".into()));
    }
    Err(Error::Invalid("A stored key cannot be read. Add the extension again.".into()))
}
#[cfg(windows)]
fn dpapi(data: &[u8], lock: bool) -> Result<Vec<u8>> {
    use windows::Win32::{Foundation::{LocalFree, HLOCAL}, Security::Cryptography::*};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `input` points at `data`, which outlives the call and is only read. On success the
    // system returns a buffer of `cbData` bytes that is copied once and then freed once.
    unsafe {
        let r = if lock { CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) } else { CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        r.map_err(|_| Error::Invalid("Windows could not protect or read a stored key. Add the extension again.".into()))?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(v)
    }
}

// ---- protocol --------------------------------------------------------------------

type Waiting = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<Result<Value>>>>>>;

/// One running extension.
struct Client {
    child: Mutex<Option<tokio::process::Child>>,
    stdin: Arc<tokio::sync::Mutex<Option<tokio::process::ChildStdin>>>,
    /// Requests without an answer yet. `None` once the program has ended.
    waiting: Waiting,
    next: AtomicU64,
    said: Arc<Mutex<VecDeque<String>>>,
    tools: Vec<Tool>,
}

impl Client {
    async fn start(mut c: tokio::process::Command, only: &[&str]) -> Result<Self> {
        use std::process::Stdio;
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = c.spawn().map_err(|e| Error::Runtime(format!("The program could not be started: {e}")))?;
        tie_to_app(&child);
        let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else { return Err(Error::Runtime("The program has no input or output.".into())) };
        let stdin = Arc::new(tokio::sync::Mutex::new(Some(stdin)));
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let said: Arc<Mutex<VecDeque<String>>> = Default::default();
        let log = said.clone();
        let errors = tokio::spawn(async move {
            let mut r = BufReader::new(stderr);
            while let Ok(Some(l)) = read_line(&mut r).await {
                let mut g = log.lock();
                if g.len() == 8 {
                    g.pop_front();
                }
                g.push_back(l.chars().take(300).collect());
            }
        });
        let (w, i) = (waiting.clone(), stdin.clone());
        tokio::spawn(async move {
            let mut r = BufReader::new(stdout);
            // Lines that are not JSON are stray prints; the protocol says to ignore them.
            while let Ok(Some(l)) = read_line(&mut r).await {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                if let (Some(m), Some(id)) = (v["method"].as_str(), v.get("id").filter(|i| !i.is_null())) {
                    // The extension asks us something. We only answer that we are here.
                    let a = if m == "ping" { json!({"jsonrpc": "2.0", "id": id, "result": {}}) } else { json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "Not supported"}}) };
                    let _ = write(&i, &a).await;
                } else if let Some(tx) = v["id"].as_u64().and_then(|id| w.lock().as_mut()?.remove(&id)) {
                    let _ = tx.send(match v.get("error").filter(|e| !e.is_null()) {
                        Some(e) => Err(Error::Runtime(e["message"].as_str().unwrap_or("The extension reported a problem.").chars().take(600).collect())),
                        None => Ok(v["result"].clone()),
                    });
                }
            }
            let _ = tokio::time::timeout(Duration::from_millis(500), errors).await;
            *w.lock() = None; // dropping the senders wakes everyone who still waits
        });
        let mut me = Self { child: Mutex::new(Some(child)), stdin, waiting, next: AtomicU64::new(1), said, tools: vec![] };
        me.ask("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "Muse AI", "version": env!("CARGO_PKG_VERSION")}})).await?;
        write(&me.stdin, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await?;
        let mut cursor = Value::Null;
        for _ in 0..20 {
            let v = me.ask("tools/list", if cursor.is_null() { json!({}) } else { json!({"cursor": cursor}) }).await?;
            me.tools.extend(v["tools"].as_array().into_iter().flatten().filter_map(tool).filter(|t| only.is_empty() || only.contains(&t.name.as_str())));
            cursor = v["nextCursor"].clone();
            if cursor.is_null() {
                break;
            }
        }
        me.tools.truncate(64);
        if me.tools.is_empty() {
            return Err(Error::Runtime("It offers no tools.".into()));
        }
        Ok(me)
    }

    fn alive(&self) -> bool {
        self.waiting.lock().is_some()
    }
    async fn send(&self, method: &str, params: Value) -> Result<(u64, oneshot::Receiver<Result<Value>>)> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.waiting.lock().as_mut().ok_or_else(|| self.ended())?.insert(id, tx);
        if write(&self.stdin, &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).await.is_err() {
            return Err(self.ended());
        }
        Ok((id, rx))
    }
    async fn ask(&self, method: &str, params: Value) -> Result<Value> {
        let (_, rx) = self.send(method, params).await?;
        rx.await.unwrap_or_else(|_| Err(self.ended()))
    }
    async fn call(&self, tool: &str, args: Value, cancel: &CancellationToken) -> Result<(String, bool)> {
        let (id, rx) = self.send("tools/call", json!({"name": tool, "arguments": args})).await?;
        let stop = |e| async move {
            if let Some(w) = self.waiting.lock().as_mut() {
                w.remove(&id);
            }
            let _ = write(&self.stdin, &json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}})).await;
            Err(e)
        };
        let v = tokio::select! {
            _ = cancel.cancelled() => return stop(Error::Cancelled).await,
            _ = tokio::time::sleep(CALL) => return stop(Error::Runtime("The extension took longer than three minutes.".into())).await,
            r = rx => r.unwrap_or_else(|_| Err(self.ended()))?,
        };
        Ok((text(&v), v["isError"] == true))
    }
    fn ended(&self) -> Error {
        let said = self.said.lock();
        let why = said.iter().rev().find(|l| l.to_lowercase().contains("error")).or(said.back()).cloned();
        Error::Runtime(format!("The extension's program ended.{}", why.map(|w| format!(" It said: {w}")).unwrap_or_default()))
    }
    /// Closing its input asks it to end; after two seconds it is ended.
    async fn stop(&self) {
        self.stdin.lock().await.take();
        let child = self.child.lock().take();
        if let Some(mut c) = child {
            if tokio::time::timeout(Duration::from_secs(2), c.wait()).await.is_err() {
                let _ = c.kill().await;
            }
        }
        *self.waiting.lock() = None;
    }
    fn kill(&self) {
        if let Some(mut c) = self.child.lock().take() {
            let _ = c.start_kill();
        }
    }
}

async fn write(to: &tokio::sync::Mutex<Option<tokio::process::ChildStdin>>, v: &Value) -> Result<()> {
    let mut g = to.lock().await;
    let i = g.as_mut().ok_or_else(|| Error::Runtime("The extension is not running.".into()))?;
    i.write_all(format!("{v}\n").as_bytes()).await?;
    Ok(i.flush().await?)
}
/// A line of text, with a limit so that a broken program cannot fill the memory.
async fn read_line<R: tokio::io::AsyncRead + Unpin>(r: &mut BufReader<R>) -> Result<Option<String>> {
    let mut b = vec![];
    let n = r.take(MAX_LINE).read_until(b'\n', &mut b).await?;
    if n as u64 == MAX_LINE {
        return Err(Error::Runtime("The extension sent an oversized message.".into()));
    }
    Ok((n > 0).then(|| String::from_utf8_lossy(&b).trim().to_string()))
}
fn tool(v: &Value) -> Option<Tool> {
    let name = v["name"].as_str().filter(|n| !n.is_empty() && n.len() <= 128)?;
    let mut schema = v["inputSchema"].clone();
    match schema.as_object_mut() {
        Some(o) => {
            o.remove("$schema");
        }
        None => schema = json!({"type": "object", "properties": {}}),
    }
    let a = &v["annotations"];
    let title = v["title"].as_str().or(a["title"].as_str()).map(|t| t.chars().filter(|c| !c.is_control()).take(80).collect());
    Some(Tool { name: name.into(), title, description: v["description"].as_str().unwrap_or("").chars().take(1000).collect(), schema, reads: a["readOnlyHint"] == true })
}
/// The parts of a result a text model can use.
fn text(v: &Value) -> String {
    let mut out: Vec<String> = v["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| match c["type"].as_str()? {
            "text" => c["text"].as_str().map(String::from),
            "resource" => c["resource"]["text"].as_str().map(String::from),
            "resource_link" => c["uri"].as_str().map(String::from),
            other => Some(format!("[{other}, which cannot be shown here]")),
        })
        .collect();
    if out.is_empty() && !v["structuredContent"].is_null() {
        out.push(v["structuredContent"].to_string());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NullSink;

    pub fn make(dir: &Path) -> Extensions {
        Extensions::new(Arc::new(Db::open_in_memory().unwrap()), Net::new(false).unwrap(), Events(Arc::new(NullSink)), dir.join("extensions"))
    }
    fn fake(mode: &str) -> String {
        json!({"mcpServers": {"Fake": {"command": "node", "args": [concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-extension.mjs"), mode], "env": {"FAKE_KEY": "s3cret"}}}}).to_string()
    }
    async fn add(x: &Extensions, mode: &str) -> Result<()> {
        let t = fake(mode);
        let c = x.read_custom(&t)?;
        x.add_custom(&t, &c.iter().map(|c| c.command.clone()).collect::<Vec<_>>()).await
    }

    #[test]
    fn reads_configurations() {
        let one = |t: &str| parse_config(t).map(|v| v[0].clone());
        let (n, c, a, e) = one(r#"{"mcpServers":{"time":{"command":"uvx","args":["mcp-server-time"],"env":{"TZ":"UTC","N":1}}}}"#).unwrap();
        assert_eq!((n.as_str(), c.as_str(), a, e["N"].as_str()), ("time", "uvx", vec!["mcp-server-time".to_string()], "1"));
        assert_eq!(one(r#"{"command":"npx","args":["-y","x"]}"#).unwrap().0, "My extension");
        assert_eq!(one(r#"{"a b":{"command":"npx"}}"#).unwrap().0, "a b");
        for bad in ["hello", "{}", "[]", r#"{"x":{"url":"https://x.com/mcp"}}"#, r#"{"x":{"args":[]}}"#, r#"{"x":{"command":"..\\evil.exe"}}"#, r#"{"x":{"command":"./x"}}"#, r#"{"x":{"command":"a","args":[1]}}"#, r#"{"x":{"command":"a","env":{"A=B":"1"}}}"#] {
            assert!(parse_config(bad).is_err(), "{bad}");
        }
        assert_eq!(line("npx", &["-y".into(), "a b".into()]), "npx -y \"a b\"");
        assert!(is_node("NPX.cmd") && is_node("node") && !is_node("nodemon"));
    }

    #[test]
    fn keys_are_protected_and_never_shown() {
        let p = protect("s3cret").unwrap();
        assert_eq!(reveal(&p).unwrap(), "s3cret");
        if cfg!(windows) {
            assert!(p.starts_with("dpapi:") && !p.contains(&hex::encode("s3cret")));
        }
        assert!(reveal("junk").is_err());
    }

    #[test]
    fn function_names_are_valid_and_unique() {
        let t = |n: &str| Tool { name: n.into(), ..Default::default() };
        let e = Entry { id: "abcdef".into(), name: "Μου εργαλείο!".into(), tools: vec![t("a.b"), t("a b"), t(&"x".repeat(120)), t(&format!("{}y", "x".repeat(119)))], ..Default::default() };
        let f: Vec<_> = offers(&e).into_iter().map(|o| o.function).collect();
        assert_eq!(f.iter().collect::<HashSet<_>>().len(), 4);
        assert!(f.iter().all(|n| n.len() <= 64 && n.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))), "{f:?}");
    }

    #[test]
    fn locks_pin_every_package() {
        for r in READY {
            let v: Value = serde_json::from_str(r.lock).unwrap();
            for (k, p) in v["packages"].as_object().unwrap().iter().filter(|(k, _)| !k.is_empty()) {
                assert!(p["integrity"].as_str().unwrap().starts_with("sha512-") && p["resolved"].as_str().unwrap().starts_with("https://registry.npmjs.org/"), "{} {k}", r.id);
            }
        }
    }

    #[test]
    fn wide_folders_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let x = make(&d.path().join("data"));
        let sub = d.path().join("notes");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(d.path().join("data/extensions")).unwrap();
        assert!(x.check_folder(sub.to_str().unwrap()).is_ok());
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        for bad in [root.to_string(), d.path().to_string_lossy().into(), d.path().join("data").to_string_lossy().into(), home_dir().unwrap().to_string_lossy().into(), "notes".into(), sub.join("no").to_string_lossy().into()] {
            assert!(x.check_folder(&bad).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn adds_calls_and_removes() {
        let d = tempfile::tempdir().unwrap();
        let x = make(d.path());
        assert!(x.add_custom(&fake("ok"), &["something else".into()]).await.is_err());
        add(&x, "ok").await.unwrap();
        let e = x.list().into_iter().find(|e| e.maker.is_none()).unwrap();
        assert!(e.added && e.running && e.enabled && e.online && e.tokens > 0);
        assert_eq!((e.secrets.as_slice(), e.tools.len()), (["FAKE_KEY".to_string()].as_slice(), 4));
        assert!(!serde_json::to_string(&x.list()).unwrap().contains("s3cret"));
        let (o, t) = (x.offers(), CancellationToken::new());
        let by = |n: &str| o.iter().find(|o| o.tool.name == n).unwrap();
        assert!(by("echo").tool.reads && !by("fail").tool.reads);
        assert_eq!(x.call(by("echo"), json!({"text": "γειά"}), &t).await.unwrap(), ("γειά s3cret".into(), false));
        assert_eq!(x.call(by("fail"), json!({}), &t).await.unwrap(), ("no luck".into(), true));
        // A call that never ends can be stopped, and the extension still works after it.
        let (c, w) = (t.child_token(), by("wait"));
        let (r, ()) = tokio::join!(x.call(w, json!({}), &c), async { tokio::time::sleep(Duration::from_millis(100)).await; c.cancel() });
        assert!(matches!(r, Err(Error::Cancelled)));
        assert!(x.call(by("echo"), json!({"text": "a"}), &t).await.is_ok());
        // A crash is reported with its reason, and the next call starts it again.
        assert!(x.call(by("crash"), json!({}), &t).await.unwrap_err().to_string().contains("error: boom"));
        assert!(!x.list().iter().any(|e| e.running));
        assert!(x.call(by("echo"), json!({"text": "b"}), &t).await.is_ok());
        x.set_enabled(&e.id, false).await.unwrap();
        assert!(x.offers().is_empty() && !x.list().iter().any(|e| e.running));
        assert!(x.call(by("echo"), json!({}), &t).await.is_err());
        x.remove(&e.id).await.unwrap();
        assert!(x.list().iter().all(|e| !e.added));
    }

    #[tokio::test]
    async fn broken_ones_are_not_kept() {
        let d = tempfile::tempdir().unwrap();
        let x = make(d.path());
        for (mode, why) in [("exit", "error: no licence"), ("empty", "no tools")] {
            let e = add(&x, mode).await.unwrap_err().to_string();
            assert!(e.contains(why), "{e}");
        }
        let t = r#"{"x":{"command":"surely-not-a-program"}}"#;
        assert!(x.add_custom(t, &["surely-not-a-program".into()]).await.unwrap_err().to_string().contains("not installed"));
        assert!(x.list().iter().all(|e| !e.added));
    }

    #[tokio::test]
    async fn local_only_mode_keeps_online_ones_off() {
        let d = tempfile::tempdir().unwrap();
        let x = make(d.path());
        add(&x, "ok").await.unwrap();
        x.net.set_local_only(true);
        assert!(x.offers().is_empty());
        assert!(add(&x, "ok").await.is_err());
        assert!(matches!(x.add("docs", None).await, Err(Error::LocalOnly(_) | Error::NotFound(_))));
    }

    /// Downloads the real ready-made extensions. Set MUSE_EXTENSIONS=1 to run it.
    #[tokio::test]
    async fn ready_made_ones_work() {
        if std::env::var_os("MUSE_EXTENSIONS").is_none() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let x = make(&d.path().join("data"));
        let notes = d.path().join("notes");
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::write(notes.join("shopping.txt"), "3 lemons").unwrap();
        x.add("files", Some(notes.to_string_lossy().into())).await.unwrap();
        for id in ["memory", "browser", "docs"] {
            x.add(id, None).await.unwrap();
        }
        for e in x.list() {
            println!("{}: {} tools, {} tokens", e.name, e.tools.len(), e.tokens);
            assert!(e.running && (e.id == "docs" || e.tools.len() == ready(&e.id).unwrap().tools.len()), "{}", e.id);
        }
        let (o, t) = (x.offers(), CancellationToken::new());
        let by = |n: &str| o.iter().find(|o| o.tool.name == n).unwrap();
        let path = |n: &str| json!({"path": notes.join(n)});
        assert!(x.call(by("read_text_file"), path("shopping.txt"), &t).await.unwrap().0.contains("3 lemons"));
        let mut w = path("new.txt");
        w["content"] = "made by a tool".into();
        assert!(!x.call(by("write_file"), w, &t).await.unwrap().1);
        assert_eq!(std::fs::read_to_string(notes.join("new.txt")).unwrap(), "made by a tool");
        // Outside its folder it can do nothing.
        assert!(x.call(by("read_text_file"), json!({"path": d.path().join("data/muse.db")}), &t).await.unwrap().1);
        assert!(!x.call(by("create_entities"), json!({"entities": [{"name": "User", "entityType": "person", "observations": ["likes tea"]}]}), &t).await.unwrap().1);
        assert!(x.call(by("search_nodes"), json!({"query": "tea"}), &t).await.unwrap().0.contains("likes tea"));
        // Only real Windows has Edge.
        if cfg!(windows) {
            let (r, bad) = x.call(by("browser_navigate"), json!({"url": "https://example.com"}), &t).await.unwrap();
            println!("{r}");
            assert!(!bad && r.contains("Example Domain"), "{r}");
        }
        x.remove("memory").await.unwrap();
        assert!(d.path().join("data/extensions/memory.jsonl").is_file() && !d.path().join("data/extensions/memory").exists());
    }
}
