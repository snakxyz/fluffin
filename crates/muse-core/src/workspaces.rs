// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{db::Db, error::*, extensions::{Extensions, Offer, Tool}, util::*};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

pub const ID: &str = "workspace";
const MAX_TEXT: u64 = 256 << 10;
const PAGE: usize = 6000;
const LISTED: usize = 200;
const SCANNED: usize = 20_000;
const SKIP: &[&str] = &[".git", ".svn", ".hg", "node_modules", "target", "dist", "build", "__pycache__", ".venv", "venv", ".idea", ".vs", "$recycle.bin", "system volume information"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub instructions: String,
    pub model: Option<String>,
    pub created_at: String,
    #[serde(skip_deserializing)]
    pub missing: bool,
    #[serde(skip_deserializing)]
    pub chats: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
    pub undone: bool,
}

pub struct Workspaces {
    db: Arc<Db>,
    extensions: Arc<Extensions>,
}

impl Workspaces {
    pub fn new(db: Arc<Db>, extensions: Arc<Extensions>) -> Self {
        Self { db, extensions }
    }

    pub fn list(&self) -> Result<Vec<Workspace>> {
        let rows: Vec<(String, usize)> = {
            let c = self.db.lock();
            let mut st = c.prepare("SELECT json, (SELECT COUNT(*) FROM conversations c WHERE c.workspace=w.id) FROM workspaces w ORDER BY COALESCE((SELECT MAX(updated_at) FROM conversations c WHERE c.workspace=w.id), w.created_at) DESC")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize)))?.collect::<std::result::Result<_, _>>()?;
            v
        };
        rows.into_iter()
            .map(|(j, chats)| {
                let w: Workspace = serde_json::from_str(&j)?;
                Ok(Workspace { missing: !Path::new(&w.folder).is_dir(), chats, ..w })
            })
            .collect()
    }

    pub fn get(&self, id: &str) -> Result<Workspace> {
        let j: Option<String> = self.db.lock().query_row("SELECT json FROM workspaces WHERE id=?1", [id], |r| r.get(0)).optional()?;
        let w: Workspace = serde_json::from_str(&j.ok_or_else(|| Error::NotFound("That workspace no longer exists.".into()))?)?;
        Ok(Workspace { missing: !Path::new(&w.folder).is_dir(), ..w })
    }

    pub fn save(&self, mut w: Workspace) -> Result<Workspace> {
        w.name = w.name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
        if w.name.is_empty() {
            return Err(Error::Invalid("A workspace needs a name.".into()));
        }
        w.instructions = w.instructions.chars().take(16_000).collect();
        if let Some(m) = &w.model {
            crate::runtime::split_ref(m)?;
        }
        let old = if w.id.is_empty() { None } else { Some(self.get(&w.id)?) };
        if old.as_ref().is_none_or(|o| o.folder != w.folder) {
            w.folder = self.extensions.check_folder(&w.folder)?;
        }
        match old {
            Some(o) => {
                w.created_at = o.created_at;
                self.db.lock().execute("UPDATE workspaces SET json=?2 WHERE id=?1", params![w.id, serde_json::to_string(&w)?])?;
            }
            None => {
                (w.id, w.created_at) = (new_id(), now_iso());
                self.db.lock().execute("INSERT INTO workspaces(id,json,created_at) VALUES(?1,?2,?3)", params![w.id, serde_json::to_string(&w)?, w.created_at])?;
            }
        }
        self.get(&w.id)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let mut c = self.db.lock();
        let tx = c.transaction()?;
        tx.execute("UPDATE conversations SET workspace=NULL WHERE workspace=?1", [id])?;
        tx.execute("DELETE FROM workspaces WHERE id=?1", [id])?;
        tx.commit()?;
        Ok(())
    }
}

impl Workspace {
    pub fn prompt(&self) -> String {
        let mut top: Vec<String> = std::fs::read_dir(&self.folder).into_iter().flatten().flatten().filter(|e| !skipped(&e.file_name().to_string_lossy())).map(|e| e.file_name().to_string_lossy().into_owned() + if e.path().is_dir() { "/" } else { "" }).collect();
        top.sort();
        let more = if top.len() > 40 { " and more" } else { "" };
        top.truncate(40);
        let holds = if top.is_empty() { "The folder is empty.".into() } else { format!("The folder holds: {}{more}.", top.join(", ")) };
        let rules = "You can read and change text files in this folder with your tools, and nothing outside it. Paths are relative to the folder, such as notes/plan.md. Read a file before you talk about it or change it. The user sees every change and decides whether it is saved, so call the tool instead of asking first. Never say that a file was changed unless the tool said that it was saved. You cannot delete files.";
        [format!("You are working in the workspace \"{}\", a folder on this computer. {rules} {holds}", self.name), self.instructions.trim().into()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    pub fn offers(&self) -> Vec<Offer> {
        let text = |d: &str| json!({"type": "string", "description": d});
        let make = |name: &str, title: &str, description: &str, props: Value, need: &[&str], reads: bool| Offer {
            function: name.into(),
            extension: ID.into(),
            extension_name: self.name.clone(),
            tool: Tool { name: name.into(), title: Some(title.into()), description: description.into(), schema: json!({"type": "object", "properties": props, "required": need}), reads },
        };
        vec![
            make("list_files", "List files", "List the files in the workspace, or in one folder of it.", json!({"folder": text("Leave out for the whole workspace")}), &[], true),
            make("search_files", "Search files", "Find the lines that contain a text, in all files of the workspace.", json!({"text": text("The text to find")}), &["text"], true),
            make("read_file", "Read a file", "Read a text file.", json!({"path": text("Relative path"), "from_line": {"type": "integer", "description": "First line to read, for long files"}}), &["path"], true),
            make("edit_file", "Change a file", "Replace one piece of text in a file. The old text must be copied exactly and occur once.", json!({"path": text("Relative path"), "old_text": text("Exact text that is in the file now"), "new_text": text("What to put in its place")}), &["path", "old_text", "new_text"], false),
            make("write_file", "Write a file", "Create a new text file, or replace all of an existing one.", json!({"path": text("Relative path"), "content": text("The whole content")}), &["path", "content"], false),
        ]
    }

    pub fn read(&self, tool: &str, args: &Value) -> Result<String> {
        let arg = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or_default();
        match tool {
            "list_files" => {
                let from = if matches!(arg("folder").trim(), "" | "." | "/" | "./") { self.root()? } else { self.at(arg("folder"))? };
                if !from.is_dir() {
                    return Err(Error::NotFound("There is no such folder in the workspace.".into()));
                }
                let (files, cut) = self.walk(&from, LISTED)?;
                let mut out: Vec<String> = files.iter().map(|(p, size)| format!("{p} ({})", if *size < 1024 { format!("{size} bytes") } else { format!("{} KB", size / 1024) })).collect();
                if cut {
                    out.push(format!("[only the first {LISTED} files are shown; list one folder to see more]"));
                }
                Ok(if out.is_empty() { "No files here.".into() } else { out.join("\n") })
            }
            "search_files" => {
                let want = arg("text").trim().to_lowercase();
                if want.is_empty() {
                    return Err(Error::Invalid("Say which text to find.".into()));
                }
                let root = self.root()?;
                let mut out = vec![];
                let (files, cut) = self.walk(&root, SCANNED)?;
                'all: for (p, size) in files {
                    if size > MAX_TEXT {
                        continue;
                    }
                    let Ok(t) = self.at(&p).and_then(|f| text_of(&f)) else { continue };
                    for (n, l) in t.lines().enumerate().filter(|(_, l)| l.to_lowercase().contains(&want)) {
                        out.push(format!("{p}:{}: {}", n + 1, l.trim().chars().take(200).collect::<String>()));
                        if out.len() == 60 {
                            out.push("[more matches are not shown]".into());
                            break 'all;
                        }
                    }
                }
                if cut {
                    out.push(format!("[only the first {SCANNED} files were searched]"));
                }
                Ok(if out.is_empty() { "Nothing found.".into() } else { out.join("\n") })
            }
            "read_file" => {
                let t = text_of(&self.at(arg("path"))?)?;
                let from = args.get("from_line").and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())).unwrap_or(1).max(1) as usize;
                let lines: Vec<&str> = t.lines().collect();
                let (mut out, mut at) = (String::new(), from - 1);
                while at < lines.len() && (out.is_empty() || out.len() + lines[at].len() < PAGE) {
                    out += lines[at];
                    out.push('\n');
                    at += 1;
                }
                if at < lines.len() {
                    out += &format!("[line {} of {}; read on with from_line {}]", at, lines.len(), at + 1);
                }
                Ok(if out.is_empty() { "The file is empty here.".into() } else { out })
            }
            _ => Err(Error::Invalid("There is no tool with this name.".into())),
        }
    }

    pub fn plan(&self, tool: &str, args: &Value) -> Result<Change> {
        let arg = |k: &str| args.get(k).and_then(Value::as_str).ok_or_else(|| Error::Invalid(format!("\"{k}\" is missing.")));
        let file = self.at(arg("path")?)?;
        let path = self.shown(&file)?;
        if path.split('/').any(|c| c.eq_ignore_ascii_case(".git")) {
            return Err(Error::Invalid("Files inside .git cannot be changed.".into()));
        }
        if file.is_dir() {
            return Err(Error::Invalid("That is a folder, not a file.".into()));
        }
        let before = if file.exists() { Some(text_of(&file)?) } else { None };
        let lines = |t: &str| t.replace("\r\n", "\n");
        let mut after = match tool {
            "write_file" => lines(arg("content")?),
            "edit_file" => {
                let now = lines(before.as_deref().ok_or_else(|| Error::NotFound(format!("There is no file {path}.")))?);
                let (old, new) = (lines(arg("old_text")?), lines(arg("new_text")?));
                match if old.is_empty() { 0 } else { now.matches(&old).count() } {
                    0 => return Err(Error::Invalid("The old text is not in the file. Read the file and copy the text exactly.".into())),
                    1 => now.replacen(&old, &new, 1),
                    n => return Err(Error::Invalid(format!("The old text occurs {n} times. Copy more lines around it, so that it occurs once."))),
                }
            }
            _ => return Err(Error::Invalid("There is no tool with this name.".into())),
        };
        if let Some(b) = &before {
            if b.contains("\r\n") {
                after = after.replace('\n', "\r\n");
            }
            if b.starts_with('\u{feff}') && !after.starts_with('\u{feff}') {
                after.insert(0, '\u{feff}');
            }
        }
        if after.len() as u64 > MAX_TEXT {
            return Err(Error::Invalid("That is too long for one file here. The limit is 256 KB.".into()));
        }
        if before.as_deref() == Some(after.as_str()) {
            return Err(Error::Invalid("This would not change anything in the file.".into()));
        }
        Ok(Change { path, before, after, undone: false })
    }

    pub fn apply(&self, c: &Change) -> Result<()> {
        self.swap(&c.path, c.before.as_deref(), Some(&c.after))
    }
    pub fn undo(&self, c: &Change) -> Result<()> {
        self.swap(&c.path, Some(&c.after), c.before.as_deref())
    }

    fn swap(&self, path: &str, from: Option<&str>, to: Option<&str>) -> Result<()> {
        let file = self.at(path)?;
        let now = if file.exists() { Some(text_of(&file)?) } else { None };
        if now.as_deref() != from {
            return Err(Error::Invalid(format!("{path} was changed by something else in the meantime, so it was left as it is.")));
        }
        let Some(to) = to else { return Ok(std::fs::remove_file(&file)?) };
        let dir = file.parent().ok_or_else(outside)?;
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{}.tmp", new_id()));
        let r = (|| {
            std::fs::write(&tmp, to)?;
            if let Ok(m) = std::fs::metadata(&file) {
                if m.permissions().readonly() {
                    return Err(Error::Invalid(format!("{path} is read-only.")));
                }
                std::fs::set_permissions(&tmp, m.permissions())?;
            }
            Ok(std::fs::rename(&tmp, &file)?)
        })();
        if r.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        r
    }

    pub fn root(&self) -> Result<PathBuf> {
        Path::new(&self.folder).canonicalize().ok().filter(|p| p.is_dir()).ok_or_else(|| Error::NotFound(format!("The folder of this workspace is not there: {}", self.folder)))
    }

    pub fn at(&self, path: &str) -> Result<PathBuf> {
        let root = self.root()?;
        let given = path.trim().replace('\\', "/");
        let own = self.folder.replace('\\', "/");
        let inner = given.strip_prefix(own.trim_end_matches('/')).filter(|r| r.starts_with('/')).map(|r| r.trim_start_matches('/')).unwrap_or(&given);
        let mut to = root.clone();
        let mut any = false;
        for c in Path::new(inner).components() {
            match c {
                Component::CurDir => {}
                Component::Normal(n) if good(&n.to_string_lossy()) => {
                    to.push(n);
                    any = true;
                }
                _ => return Err(outside()),
            }
        }
        if !any {
            return Err(Error::Invalid("Give the path of a file in the workspace.".into()));
        }
        let mut known = to.as_path();
        while known.symlink_metadata().is_err() {
            known = known.parent().ok_or_else(outside)?;
        }
        if !known.canonicalize().is_ok_and(|k| k.starts_with(&root)) {
            return Err(outside());
        }
        Ok(to)
    }

    pub fn shown(&self, file: &Path) -> Result<String> {
        let root = self.root()?;
        Ok(file.strip_prefix(&root).map_err(|_| outside())?.to_string_lossy().replace('\\', "/"))
    }

    fn walk(&self, from: &Path, max: usize) -> Result<(Vec<(String, u64)>, bool)> {
        let (mut open, mut out) = (vec![from.to_path_buf()], vec![]);
        while let Some(d) = open.pop() {
            let mut here: Vec<_> = std::fs::read_dir(&d).into_iter().flatten().flatten().collect();
            here.sort_by_key(|e| e.file_name());
            let mut inner = vec![];
            for e in here {
                let Ok(t) = e.file_type() else { continue };
                if t.is_dir() && !skipped(&e.file_name().to_string_lossy()) {
                    inner.push(e.path());
                } else if t.is_file() {
                    if out.len() == max {
                        return Ok((out, true));
                    }
                    out.push((self.shown(&e.path())?, e.metadata().map(|m| m.len()).unwrap_or(0)));
                }
            }
            open.extend(inner.into_iter().rev());
        }
        Ok((out, false))
    }
}

fn outside() -> Error {
    Error::Invalid("That path is not inside the workspace folder.".into())
}
fn skipped(name: &str) -> bool {
    SKIP.contains(&name.to_lowercase().as_str())
}
fn good(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.chars().count() == 4 && !stem.ends_with(|c: char| c.is_ascii_alphabetic()));
    !device && !name.ends_with([' ', '.']) && !name.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c))
}
fn text_of(p: &Path) -> Result<String> {
    if !p.is_file() {
        return Err(Error::NotFound("There is no such file in the workspace.".into()));
    }
    if p.metadata()?.len() > MAX_TEXT {
        return Err(Error::Invalid("This file is larger than 256 KB, which is too much for a model to read here.".into()));
    }
    String::from_utf8(std::fs::read(p)?).ok().filter(|t| !t.contains('\0')).ok_or_else(|| Error::Invalid("This is not a plain text file, so it cannot be read here.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let w = d.path().join("game");
        std::fs::create_dir_all(w.join("src/deep")).unwrap();
        std::fs::create_dir_all(w.join("node_modules/x")).unwrap();
        std::fs::write(d.path().join("secret.txt"), "private").unwrap();
        std::fs::write(w.join("src/main.py"), "speed = 1\r\nprint(speed)\r\n").unwrap();
        std::fs::write(w.join("node_modules/x/a.js"), "speed").unwrap();
        std::fs::write(w.join("logo.png"), [0u8, 159, 146]).unwrap();
        let folder = w.to_string_lossy().into_owned();
        (d, Workspace { id: "w".into(), name: "My game".into(), folder, ..Default::default() })
    }

    #[test]
    fn nothing_outside_the_folder_can_be_reached() {
        let (d, w) = made();
        let outer = d.path().join("secret.txt").to_string_lossy().into_owned();
        for p in ["../secret.txt", "src/../../secret.txt", "..\\secret.txt", "/etc/passwd", "C:\\Windows\\win.ini", "C:secret", "src/main.py:hidden", "NUL", "com1.txt", "a. ", "", ".", outer.as_str(), "\\\\server\\share\\x"] {
            assert!(w.read("read_file", &json!({"path": p})).is_err(), "{p} was read");
            assert!(w.plan("write_file", &json!({"path": p, "content": "x"})).is_err(), "{p} could be written");
        }
        assert!(w.read("list_files", &json!({"folder": ".."})).is_err());
        assert!(w.plan("write_file", &json!({"path": ".git/hooks/pre-commit", "content": "x"})).is_err());
        assert_eq!(std::fs::read_to_string(d.path().join("secret.txt")).unwrap(), "private");
    }

    #[cfg(unix)]
    #[test]
    fn links_that_lead_out_are_refused() {
        let (d, w) = made();
        let root = Path::new(&w.folder);
        std::os::unix::fs::symlink(d.path(), root.join("out")).unwrap();
        std::os::unix::fs::symlink(d.path().join("new.txt"), root.join("later.txt")).unwrap();
        assert!(w.read("read_file", &json!({"path": "out/secret.txt"})).is_err());
        assert!(w.plan("write_file", &json!({"path": "out/new/file.txt", "content": "x"})).is_err());
        assert!(w.plan("write_file", &json!({"path": "later.txt", "content": "x"})).is_err());
        assert!(!w.read("list_files", &json!({})).unwrap().contains("secret"));
        assert_eq!(w.read("search_files", &json!({"text": "private"})).unwrap(), "Nothing found.");
    }

    #[test]
    fn files_are_listed_searched_and_read() {
        let (_d, w) = made();
        let l = w.read("list_files", &json!({})).unwrap();
        assert!(l.contains("src/main.py") && l.contains("logo.png") && !l.contains("node_modules"));
        assert_eq!(w.read("search_files", &json!({"text": "SPEED ="})).unwrap(), "src/main.py:1: speed = 1");
        let full = format!("{}/src/main.py", w.folder);
        for p in ["src/main.py", "./src\\main.py", full.as_str()] {
            assert_eq!(w.read("read_file", &json!({"path": p})).unwrap(), "speed = 1\nprint(speed)\n");
        }
        assert!(w.read("read_file", &json!({"path": "logo.png"})).unwrap_err().to_string().contains("plain text"));
        std::fs::write(Path::new(&w.folder).join("long.txt"), "0123456789\n".repeat(2000)).unwrap();
        let first = w.read("read_file", &json!({"path": "long.txt"})).unwrap();
        assert!(first.len() < PAGE + 200 && first.contains("read on with from_line"));
        assert_eq!(w.read("read_file", &json!({"path": "long.txt", "from_line": 2000})).unwrap(), "0123456789\n");
    }

    #[test]
    fn a_change_is_planned_saved_and_taken_back() {
        let (_d, w) = made();
        let file = Path::new(&w.folder).join("src/main.py");
        let c = w.plan("edit_file", &json!({"path": "src/main.py", "old_text": "speed = 1\n", "new_text": "speed = 2\n"})).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "speed = 1\r\nprint(speed)\r\n");
        w.apply(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "speed = 2\r\nprint(speed)\r\n");
        w.undo(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "speed = 1\r\nprint(speed)\r\n");
        std::fs::write(&file, "mine").unwrap();
        assert!(w.apply(&c).is_err() && w.undo(&c).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine");
        assert!(w.plan("edit_file", &json!({"path": "src/main.py", "old_text": "nope", "new_text": "x"})).is_err());
        let n = w.plan("write_file", &json!({"path": "notes/new.md", "content": "hi"})).unwrap();
        assert!(n.before.is_none());
        w.apply(&n).unwrap();
        assert_eq!(w.read("read_file", &json!({"path": "notes/new.md"})).unwrap(), "hi\n");
        w.undo(&n).unwrap();
        assert!(!Path::new(&w.folder).join("notes/new.md").exists());
        assert!(std::fs::read_dir(Path::new(&w.folder).join("notes")).unwrap().next().is_none());
    }
}
