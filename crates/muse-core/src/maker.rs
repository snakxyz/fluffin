// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{error::*, extensions::{Offer, Tool}, pc, runtime::llamacpp::tie_to_app, util::*, workspaces::{Workspace, ID}};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_util::sync::CancellationToken;

pub const NAME: &str = "Files and code";
pub const RUN: &str = "run_program";
pub const SHOW: &str = "open_file";
const SHOWN: &[&str] = &["html", "htm", "txt", "md", "csv", "json", "svg", "png", "jpg", "jpeg", "gif", "webp", "pdf"];
const KNOWN: &[&str] = &["python", "node", "npm", "npx", "tsc", "csc", "dotnet", "gcc", "g++", "clang", "clang++", "rustc", "cargo", "go", "javac", "java", "make", "cmake"];
const BUILDS: &[&str] = &["npm", "npx", "tsc", "csc", "gcc", "g++", "clang", "clang++", "rustc", "javac", "make", "cmake"];
const BUILD_TIME: Duration = Duration::from_secs(600);
const OPEN_AFTER: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 20 });
const KEPT: usize = 200_000;

pub fn bench() -> Result<Workspace> {
    let home = home_dir().ok_or_else(|| Error::NotFound("Your home folder was not found.".into()))?;
    let folder = home.join("Fluffin").join("Projects");
    std::fs::create_dir_all(&folder)?;
    Ok(Workspace { name: NAME.into(), folder: folder.to_string_lossy().into_owned(), ..Default::default() })
}

pub fn prompt(w: &Workspace, own: bool) -> String {
    let have: Vec<&str> = KNOWN.iter().copied().filter(|n| find(n).is_some()).collect();
    let tools = if have.is_empty() { "No programming tools were found on this PC, so make web pages in one HTML file, which need none.".to_string() } else { format!("These programming tools are on this PC: {}.{} Use only these. For a game or something to look at, one HTML file is often best.", have.join(", "), if have.contains(&"csc") { " csc is the old C# compiler of Windows: it knows C# up to version 5 and makes .exe files." } else { "" }) };
    let place = if own { format!("You can make files and programs in {}. Give every new project a folder of its own, such as snake/index.html. Files that are already there belong to the user: change them only when asked.", w.folder) } else { String::new() };
    format!("{place} When the user asks for a file, a program, a game or a page, really make it with write_file, with the complete content. Then try it: run_program compiles it or runs it, open_file shows a page. Read the errors, correct the file and try again until it works. Never say that something works unless you ran it. At the end say in one or two sentences what you made and where it is. When the user only wants to see or understand code, answer without tools. {tools}").trim().into()
}

pub fn offers(name: &str) -> Vec<Offer> {
    let text = |d: &str| json!({"type": "string", "description": d});
    let make = |f: &str, title: &str, description: &str, props: Value, need: &[&str]| Offer {
        function: f.into(),
        extension: ID.into(),
        extension_name: name.into(),
        tool: Tool { name: f.into(), title: Some(title.into()), description: description.into(), schema: json!({"type": "object", "properties": props, "required": need}), reads: false },
    };
    vec![
        make(RUN, "Run a program", "Compile or run code. One command without a shell, such as python main.py, csc /target:winexe game.cs or ./game.exe. Nobody can type into it, unless window is true.", json!({"command": text("The command"), "folder": text("The folder to run it in, relative, such as snake"), "window": {"type": "boolean", "description": "True opens it in a window of its own, for programs the user types into"}}), &["command"]),
        make(SHOW, "Open a file", "Show a finished page, picture or text to the user.", json!({"path": text("Relative path, such as snake/index.html")}), &["path"]),
    ]
}

#[derive(Debug, Clone)]
pub struct Run {
    pub title: String,
    pub careful: bool,
    program: PathBuf,
    args: Vec<String>,
    dir: PathBuf,
    build: bool,
    window: bool,
}

pub fn file_to_show(w: &Workspace, args: &Value) -> Result<(String, String)> {
    let path = args.get("path").and_then(Value::as_str).unwrap_or_default();
    let file = w.at(path)?;
    if !file.is_file() {
        return Err(Error::NotFound(format!("There is no file {path}.")));
    }
    let end = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !SHOWN.contains(&end.as_str()) {
        return Err(Error::Invalid(format!("Only pages, pictures and texts are opened. Use {RUN} for programs.")));
    }
    Ok((format!("Open {}", w.shown(&file)?), simple(&file).to_string_lossy().into_owned()))
}

pub fn plan(w: &Workspace, args: &Value) -> Result<Run> {
    let arg = |k: &str| args.get(k).and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let mut words = split(arg("command"))?;
    if words.is_empty() {
        return Err(Error::Invalid("Say which command to run.".into()));
    }
    let folder = arg("folder").trim_matches(['/', '\\']);
    let dir = if matches!(folder, "" | ".") { w.root()? } else { w.at(folder)? };
    if !dir.is_dir() {
        return Err(Error::NotFound(format!("There is no folder {folder}. Write a file in it first.")));
    }
    if !matches!(folder, "" | ".") {
        let twice = [format!("{folder}/"), format!("./{folder}/")];
        for word in words.iter_mut() {
            let plain = word.replace('\\', "/");
            if let Some(rest) = twice.iter().find_map(|t| plain.strip_prefix(t.as_str())).filter(|r| !r.is_empty()) {
                if !dir.join(&plain).exists() && dir.join(rest).exists() {
                    *word = rest.into();
                }
            }
        }
    }
    let first = words.remove(0);
    let name = first.to_lowercase();
    let name = name.trim_end_matches(".exe").trim_end_matches(".cmd");
    let name = match name { "python3" | "py" => "python", n => n };
    let at = |f: &str| w.at(&if matches!(folder, "" | ".") { f.to_string() } else { format!("{folder}/{f}") });
    let (program, own) = if KNOWN.contains(&name) {
        (find(name).ok_or_else(|| Error::NotFound(format!("{name} is not on this PC. Tell the user that it is needed and where it comes from: {}. Nothing is installed by itself. Or make it another way, for example as one HTML file.", site(name))))?, false)
    } else {
        let here = first.trim_start_matches("./").trim_start_matches(".\\");
        let file = [here.to_string(), format!("{here}.exe")].iter().filter_map(|f| at(f).ok()).find(|f| f.is_file());
        let file = file.ok_or_else(|| Error::Invalid(format!("“{first}” cannot be run. Use one of {}, or a program that was built in this folder.", KNOWN.join(", "))))?;
        let end = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !(end == "exe" || (cfg!(unix) && end.is_empty())) {
            return Err(Error::Invalid(format!("“{first}” is not a program. Run code with its tool, such as python {here}.")));
        }
        (file, true)
    };
    let build = !own && (BUILDS.contains(&name) || (matches!(name, "cargo" | "dotnet" | "go") && !words.iter().any(|a| a == "run")));
    let shown = std::iter::once(if own { first.as_str() } else { name }).chain(words.iter().map(String::as_str)).collect::<Vec<_>>().join(" ");
    let title = format!("Run {}{}", shown.chars().take(160).collect::<String>(), if shown.chars().count() > 160 { "…" } else { "" });
    Ok(Run { careful: !own && careful(name, &words, &dir), title, program: simple(&program), args: words, dir: simple(&dir), build, window: args.get("window").and_then(Value::as_bool).unwrap_or(false) })
}

fn careful(name: &str, args: &[String], dir: &Path) -> bool {
    let first = args.iter().find(|a| !a.starts_with('-')).map(String::as_str).unwrap_or_default();
    let has = |f: &str, w: &str| std::fs::read_to_string(dir.join(f)).is_ok_and(|t| t.contains(w));
    match name {
        "python" => args.iter().any(|a| matches!(a.as_str(), "-c" | "-" | "pip" | "ensurepip") || a.starts_with("-c") || a.starts_with("-mpip")),
        "node" => args.iter().any(|a| ["-e", "-p", "--eval", "--print", "-pe"].iter().any(|b| a == b || a.starts_with(&format!("{b}=")))),
        "npm" => !matches!(first, "run" | "start" | "test") && !args.iter().any(|a| a == "-v" || a == "--version"),
        "npx" => true,
        "cargo" => !matches!(first, "build" | "run" | "test" | "check" | "new" | "init" | "") || std::fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|t| t.split("dependencies]").nth(1).is_some_and(|d| d.lines().take_while(|l| !l.trim_start().starts_with('[')).any(|l| l.contains('=')))),
        "go" => !matches!(first, "build" | "run" | "test" | "version" | "mod") || has("go.mod", "require"),
        "dotnet" => !matches!(first, "build" | "run" | "test" | "new" | "") || std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x == "csproj") && std::fs::read_to_string(e.path()).is_ok_and(|t| t.contains("PackageReference"))),
        _ => false,
    }
}

fn split(line: &str) -> Result<Vec<String>> {
    if line.len() > 2000 || line.chars().any(char::is_control) {
        return Err(Error::Invalid("Give one short command on one line. Write longer code to a file and run the file.".into()));
    }
    let (mut out, mut word, mut quote, mut any) = (vec![], String::new(), None, false);
    let mut bare = String::new();
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => (quote, any) = (Some(c), true),
            (None, c) if c.is_whitespace() => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                any = false;
            }
            (None, c) => {
                word.push(c);
                bare.push(c);
            }
        }
    }
    if quote.is_some() {
        return Err(Error::Invalid("A quotation mark is missing in the command.".into()));
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    if bare.contains(['&', '|', '<', '>', ';', '`']) {
        return Err(Error::Invalid("There is no shell here, so &&, |, > and ; do not work. Call the tool once for each command, with folder instead of cd.".into()));
    }
    Ok(out)
}

fn find(name: &str) -> Option<PathBuf> {
    if name == "csc" {
        let root = std::env::var_os("SystemRoot").filter(|_| cfg!(windows))?;
        return Some(Path::new(&root).join("Microsoft.NET\\Framework64\\v4.0.30319\\csc.exe")).filter(|p| p.is_file());
    }
    let names: &[&str] = match name { "python" => &["python", "py", "python3"], n => &[n] };
    let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    let dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).filter(|d| d.is_absolute()).collect();
    let stub = |p: &Path| cfg!(windows) && p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"));
    let files = names.iter().flat_map(|n| ends.iter().map(move |e| format!("{n}{e}")));
    files.flat_map(|f| dirs.iter().map(move |d| d.join(&f))).find(|p| p.is_file() && !stub(p))
}
fn site(name: &str) -> &'static str {
    match name {
        "python" => "python.org",
        "node" | "npm" | "npx" => "nodejs.org",
        "tsc" => "typescriptlang.org",
        "dotnet" | "csc" => "dotnet.microsoft.com",
        "rustc" | "cargo" => "rust-lang.org",
        "go" => "go.dev",
        "java" | "javac" => "adoptium.net",
        "cmake" => "cmake.org",
        _ => "winlibs.com",
    }
}
fn simple(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(r) if !r.starts_with("UNC") => PathBuf::from(r),
        _ => p.into(),
    }
}

struct Going {
    title: String,
    child: tokio::process::Child,
    group: Group,
}
impl Going {
    fn end(mut self) {
        self.group.end();
        let _ = self.child.start_kill();
    }
}
static LEFT: Mutex<Vec<Going>> = Mutex::new(vec![]);

pub fn end_all() {
    LEFT.lock().drain(..).for_each(Going::end);
}

fn drain(from: impl AsyncRead + Unpin + Send + 'static, to: Arc<Mutex<Vec<u8>>>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let (mut from, mut b) = (from, [0u8; 8192]);
        while let Ok(n @ 1..) = from.read(&mut b).await {
            let mut t = to.lock();
            t.extend_from_slice(&b[..n]);
            let over = t.len().saturating_sub(KEPT);
            t.drain(..over);
        }
    })
}

pub async fn run(r: Run, token: &CancellationToken) -> Result<(String, bool)> {
    {
        let mut left = LEFT.lock();
        let old: Vec<Going> = std::mem::take(&mut *left);
        for mut g in old {
            if g.child.try_wait().ok().flatten().is_some() {
                continue;
            }
            if r.build || g.title == r.title { g.end() } else { left.push(g) }
        }
    }
    let mut c = if r.window { window_command(&r.program) } else { quiet_command(&r.program) };
    c.args(&r.args).current_dir(&r.dir).env("PYTHONUNBUFFERED", "1").env("PYTHONUTF8", "1").env("NO_COLOR", "1");
    #[cfg(unix)]
    c.process_group(0);
    if !r.window {
        use std::process::Stdio;
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    let mut child = c.spawn().map_err(|e| Error::Runtime(format!("It did not start: {e}")))?;
    let group = Group::of(&child);
    tie_to_app(&child);
    let out = Arc::new(Mutex::new(vec![]));
    let mut readers: Vec<_> = child.stdout.take().map(|s| drain(s, out.clone())).into_iter().collect();
    readers.extend(child.stderr.take().map(|s| drain(s, out.clone())));
    let mut going = Going { title: r.title.clone(), child, group };
    let started = Instant::now();
    let limit = if r.build { BUILD_TIME } else if r.window { Duration::from_millis(1500) } else { OPEN_AFTER };
    let ended = tokio::select! {
        _ = token.cancelled() => {
            going.end();
            return Err(Error::Cancelled);
        }
        e = tokio::time::timeout(limit, going.child.wait()) => e,
    };
    let said = |out: &Mutex<Vec<u8>>| {
        let t = String::from_utf8_lossy(&out.lock()).replace("\r\n", "\n");
        let n = t.chars().count();
        let t: String = t.chars().skip(n.saturating_sub(6000)).collect();
        if t.trim().is_empty() { if r.build || r.window { "It printed nothing.".to_string() } else { "It printed nothing. If it should show a result, the code is not complete: read it, correct it and run it again.".to_string() } } else { format!("It printed:\n{}{}", if n > 6000 { "[start cut off]\n" } else { "" }, t.trim_end()) }
    };
    match ended {
        Ok(s) => {
            let s = s?;
            for h in readers {
                let _ = tokio::time::timeout(Duration::from_secs(1), h).await;
            }
            let how = match s.code() { Some(0) => "It ended without an error".into(), Some(n) => format!("It ended with error code {n}"), None => "It was ended".to_string() };
            let mut t = format!("{how} after {:.1} seconds. {}", started.elapsed().as_secs_f32(), said(&out));
            if t.contains("EOFError") {
                t += "\n[Nobody can type into it here. Run it with window set to true.]";
            }
            Ok((t, !s.success()))
        }
        Err(_) if r.build => {
            going.end();
            Ok((format!("It took longer than {} minutes and was stopped. {}", BUILD_TIME.as_secs() / 60, said(&out)), true))
        }
        Err(_) => {
            LEFT.lock().push(going);
            Ok((format!("It is running and stays open for the user until they close it or Fluffin. {}", if r.window { "It has a window of its own.".into() } else { said(&out) }), false))
        }
    }
}

fn window_command(program: &Path) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x10);
    }
    let mut c = tokio::process::Command::from(c);
    c.kill_on_drop(true);
    c
}

#[cfg(windows)]
struct Group(Option<usize>);
#[cfg(windows)]
impl Group {
    fn of(child: &tokio::process::Child) -> Self {
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        Self((|| unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            AssignProcessToJobObject(job, HANDLE(child.raw_handle()?)).ok()?;
            Some(job.0 as usize)
        })())
    }
    fn end(&self) {
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::TerminateJobObject};
        if let Some(j) = self.0 {
            let _ = unsafe { TerminateJobObject(HANDLE(j as *mut _), 1) };
        }
    }
}
#[cfg(windows)]
impl Drop for Group {
    fn drop(&mut self) {
        if let Some(j) = self.0.take() {
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(j as *mut _)) };
        }
    }
}
#[cfg(not(windows))]
struct Group(Option<u32>);
#[cfg(not(windows))]
impl Group {
    fn of(child: &tokio::process::Child) -> Self {
        Self(child.id())
    }
    fn end(&self) {
        if let Some(p) = self.0 {
            let _ = std::process::Command::new("kill").args(["-9", "--", &format!("-{p}")]).stderr(std::process::Stdio::null()).status();
        }
    }
}

const PC_WORDS: &[&str] = &["open", "close", "click", "press", "scroll", "launch", "minimi", "maximi", "screen", "desktop", "window", "tab", "tabs", "browser", "mouse", "keyboard", "pc", "computer", "laptop", "play", "pause", "volume", "mute", "google", "youtube", "spotify", "chrome", "notepad", "calculator", "download", "settings", "type", "control",
    "άνοιξ", "ανοιξ", "άνοιγ", "ανοιγ", "κλείσ", "κλεισ", "πάτα", "πατα", "πάτησ", "πατησ", "οθόνη", "οθονη", "υπολογιστ", "παράθυρ", "παραθυρ", "καρτέλ", "καρτελ", "παίξε", "παιξε",
    "öffne", "schließ", "schliess", "klick", "drück", "bildschirm", "fenster", "abre", "abrir", "cierra", "pantalla", "ventana", "pestaña", "ouvre", "ouvrir", "ferme", "clique", "écran", "fenêtre", "onglet", "apri", "chiudi", "schermo", "finestra"];
const MAKE_WORDS: &[&str] = &["file", "folder", "code", "coding", "program", "script", "app", "game", "website", "webpage", "page", "project", "compile", "build", "run", "python", "javascript", "typescript", "html", "css", "rust", "c++", "c#", "java", "exe", "debug", "bug", "software", "tool", "calculator",
    "αρχεί", "αρχει", "φάκελ", "φακελ", "κώδικ", "κωδικ", "πρόγραμμ", "προγραμμ", "παιχνίδ", "παιχνιδ", "σελίδ", "σελιδ", "εφαρμογ",
    "datei", "ordner", "programm", "spiel", "webseite", "archivo", "carpeta", "código", "programa", "juego", "página", "fichier", "dossier", "programme", "jeu", "cartella", "codice", "programma", "gioco", "pagina"];
const ASKING: &[&str] = &["what", "what's", "why", "who", "when", "where", "which", "how", "is", "are", "does", "do", "did", "explain", "tell", "τι", "γιατί", "γιατι", "πώς", "πως", "ποιος", "πότε", "ποτε", "was", "warum", "wie", "wer", "qué", "que", "por", "cómo", "quoi", "pourquoi", "comment", "che", "perché", "come"];

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !(c.is_alphanumeric() || matches!(c, '+' | '#' | '\''))).filter(|w| !w.is_empty()).map(String::from).collect()
}
fn any(text: &str, list: &[&str]) -> bool {
    words(text).iter().any(|w| list.iter().any(|l| w == l || (l.chars().count() > 3 && w.starts_with(l))))
}
pub fn wants_pc(text: &str) -> bool {
    pc::direct(text).is_some() || any(text, PC_WORDS)
}
pub fn wants_files(text: &str) -> bool {
    any(text, MAKE_WORDS)
}
pub const NUDGE: &str = "You have not done it yet, you only talked about it. Do it now with the tools: call the first tool. Write no text before the call.";
pub const NOTHING_DONE: &str = "To be honest, I did not do anything on your PC. A bigger model is better at this.";
pub const RUN_IT: &str = "You have not run it yet. Do it now: call run_program or open_file. Write no text before the call.";
pub const REPAIR: &str = "The last step failed and nothing was corrected. Read its error, then correct it and try again now with a tool call. Write no text before the call.";
pub fn unfinished(asked: &str, reply: &str, steps: &[(&str, &str)]) -> Option<&'static str> {
    let start: String = spoken(reply).chars().take(240).collect();
    let says = ["i'll ", "i will ", "i'm going to", "i am going to", "i've ", "i have ", "i created", "i made", "let me "].iter().any(|p| start.contains(p));
    if !asks_for_the_pc(asked) || reply.trim_end().ends_with('?') {
        return None;
    }
    let shown = |f: &str| f == RUN || f == SHOW;
    match steps.last() {
        None => (says || reply.contains("```")).then_some(NUDGE),
        Some((_, "failed")) => says.then_some(REPAIR),
        Some((_, "done")) if words(asked).iter().any(|w| matches!(w.as_str(), "run" | "open" | "test" | "start" | "show")) => (says && steps.iter().any(|s| s.0 == "write_file") && !steps.iter().any(|s| shown(s.0))).then_some(RUN_IT),
        _ => None,
    }
}
fn spoken(reply: &str) -> String {
    reply.rsplit("</think>").next().unwrap_or(reply).trim().to_lowercase().replace('’', "'")
}
pub fn asks_for_the_pc(text: &str) -> bool {
    let mine = ["my screen", "my pc", "my computer"].iter().any(|m| text.to_lowercase().contains(m));
    pc::direct(text).is_some() || mine || ((wants_pc(text) || wants_files(text)) && !text.contains("```") && !words(text).first().is_some_and(|w| ASKING.contains(&w.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn space() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let w = Workspace { name: "T".into(), folder: d.path().to_string_lossy().into_owned(), ..Default::default() };
        (d, w)
    }
    #[test]
    fn a_promise_is_not_work() {
        let ask = "Make a Python program that prints prime numbers, and run it.";
        assert_eq!(unfinished(ask, "I’ll create a Python program and run it.", &[]), Some(NUDGE));
        assert_eq!(unfinished(ask, "Here it is:\n```python\nprint(2)\n```", &[]), Some(NUDGE));
        assert_eq!(unfinished(ask, "I've made it.", &[("write_file", "done")]), Some(RUN_IT));
        assert_eq!(unfinished(ask, "Let me fix the path.", &[("write_file", "done"), (RUN, "failed")]), Some(REPAIR));
        for (asked, reply, steps) in [(ask, "I will do that. Which folder should I use?", vec![]), ("What is a Python program?", "I will explain it.", vec![]), ("Hello, how are you?", "I've been well!", vec![]), (ask, "I've made it and it works.", vec![("write_file", "done"), (RUN, "done")]), (ask, "I will leave it.", vec![("write_file", "refused")])] {
            assert_eq!(unfinished(asked, reply, &steps), None, "{reply}");
        }
    }
    #[test]
    fn a_folder_named_twice_is_understood() {
        let (d, w) = space();
        std::fs::create_dir(d.path().join("a")).unwrap();
        std::fs::write(d.path().join("a/x.py"), "").unwrap();
        for c in ["python a/x.py", "python ./a/x.py", "python a\\x.py", "python x.py"] {
            assert_eq!(plan(&w, &json!({"command": c, "folder": "a"})).unwrap().args, ["x.py"], "{c}");
        }
        assert_eq!(plan(&w, &json!({"command": "python a/none.py", "folder": "a"})).unwrap().args, ["a/none.py"]);
    }
    #[test]
    fn only_plain_commands_inside_the_folder() {
        let (d, w) = space();
        std::fs::create_dir(d.path().join("a")).unwrap();
        std::fs::write(d.path().join("a/x.bat"), "dir").unwrap();
        for bad in ["", "rm -rf /", "powershell dir", "cmd /c dir", "python a.py && del x", "python a.py | more", "python a.py > out", "x.bat", "../../bin/sh", "/bin/sh", "python \"a", "sh a.sh"] {
            assert!(plan(&w, &json!({"command": bad, "folder": "a"})).is_err(), "{bad}");
        }
        assert!(plan(&w, &json!({"command": "python a.py", "folder": "../.."})).is_err());
        assert!(plan(&w, &json!({"command": "python a.py", "folder": "none"})).is_err());
        assert_eq!(split(r#"python "my file.py" --x="a & b""#).unwrap(), ["python", "my file.py", "--x=a & b"]);
        assert!(file_to_show(&w, &json!({"path": "a/x.bat"})).is_err());
        std::fs::write(d.path().join("a/i.html"), "x").unwrap();
        assert_eq!(file_to_show(&w, &json!({"path": "a/i.html"})).unwrap().0, "Open a/i.html");
    }
    #[test]
    fn installs_and_loose_code_always_ask() {
        let d = tempfile::tempdir().unwrap();
        let c = |l: &str| { let mut a = split(l).unwrap(); let n = a.remove(0); careful(&n, &a, d.path()) };
        for l in ["python -c print(1)", "python -m pip install x", "npm install", "npx x", "node -e 1", "cargo add x", "cargo install x", "go get x", "dotnet add package x"] {
            assert!(c(l), "{l}");
        }
        for l in ["python main.py", "npm run build", "node a.js", "cargo build --release", "gcc a.c -o a", "dotnet run", "go build"] {
            assert!(!c(l), "{l}");
        }
        std::fs::write(d.path().join("Cargo.toml"), "[package]\nname = \"a\"\n[dependencies]\nrand = \"0.8\"\n").unwrap();
        assert!(c("cargo build"));
        std::fs::write(d.path().join("Cargo.toml"), "[package]\nname = \"a\"\n[dependencies]\n").unwrap();
        assert!(!c("cargo build"));
    }
    #[test]
    fn words_that_need_the_pc() {
        for t in ["open google", "Can you make me a snake game?", "άνοιξε το youtube", "write a python script that sorts files", "look at my screen", "mach mir ein Spiel", "compile it"] {
            assert!(asks_for_the_pc(t), "{t}");
        }
        for t in ["hello", "what is a browser", "tell me a joke", "how are you", "write a poem about rain", "translate this into French"] {
            assert!(!asks_for_the_pc(t), "{t}");
        }
        assert!(wants_files("why does my python code fail") && !wants_files("hello there") && !wants_pc("hello there"));
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn code_is_really_run_and_stopped() {
        let (d, w) = space();
        let go = |c: &str, window: bool| plan(&w, &json!({"command": c, "window": window})).unwrap();
        let t = CancellationToken::new();
        std::fs::write(d.path().join("ok.py"), "print(6 * 7)").unwrap();
        std::fs::write(d.path().join("bad.py"), "print(oops)").unwrap();
        std::fs::write(d.path().join("ask.py"), "input()").unwrap();
        std::fs::write(d.path().join("long.py"), "import time\nprint('up')\ntime.sleep(60)").unwrap();
        let (s, bad) = run(go("python ok.py", false), &t).await.unwrap();
        assert!(!bad && s.contains("42") && s.contains("without an error"), "{s}");
        let (s, bad) = run(go("python bad.py", false), &t).await.unwrap();
        assert!(bad && s.contains("NameError") && s.contains("error code 1"), "{s}");
        assert!(run(go("python ask.py", false), &t).await.unwrap().0.contains("window set to true"));
        let (s, bad) = run(go("python long.py", false), &t).await.unwrap();
        assert!(!bad && s.contains("stays open") && s.contains("up"), "{s}");
        assert_eq!(LEFT.lock().len(), 1);
        let pid = LEFT.lock()[0].child.id().unwrap();
        end_all();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z")));
        let stop = t.clone();
        tokio::spawn(async move { tokio::time::sleep(Duration::from_millis(300)).await; stop.cancel(); });
        assert!(matches!(run(go("python long.py", false), &t).await, Err(Error::Cancelled)));
        if find("gcc").is_some() {
            std::fs::write(d.path().join("a.c"), "#include <stdio.h>\nint main(){puts(\"built\");return 0;}").unwrap();
            let t = CancellationToken::new();
            assert!(!run(go("gcc a.c -o a", false), &t).await.unwrap().1);
            assert!(run(go("./a", false), &t).await.unwrap().0.contains("built"));
        }
    }
}
