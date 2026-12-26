// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{app::VERSION, db::Db, error::*, settings::Settings, skills::Skill, util::*};
use rusqlite::types::{Value as Sql, ValueRef};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;

pub const EXTENSION: &str = "fluffin";
const FORMAT: u32 = 1;
const LINE: u64 = 300 << 20;
const WHOLE: u64 = 16 << 30;

type Table = (&'static str, &'static [&'static str]);
const TABLES: &[Table] = &[
    ("workspaces", &["id", "json", "created_at"]),
    ("conversations", &["id", "title", "model", "params", "created_at", "updated_at", "workspace"]),
    ("messages", &["id", "conversation_id", "seq", "role", "content", "reasoning", "images", "model", "stats", "status", "created_at", "steps", "documents"]),
    ("reminders", &["id", "text", "at", "repeat", "ringing"]),
    ("memories", &["id", "text", "created_at"]),
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Summary {
    pub app: String,
    pub format: u32,
    pub version: String,
    pub created_at: String,
    pub conversations: usize,
    pub messages: usize,
    pub reminders: usize,
    pub memories: usize,
    pub workspaces: usize,
    pub skills: usize,
}
impl Summary {
    fn count(&mut self, table: &str) -> &mut usize {
        match table {
            "workspaces" => &mut self.workspaces,
            "conversations" => &mut self.conversations,
            "messages" => &mut self.messages,
            "reminders" => &mut self.reminders,
            _ => &mut self.memories,
        }
    }
}

fn damaged() -> Error {
    Error::Invalid("This file is damaged or is not a Fluffin backup.".into())
}

pub fn save(db: &Db, settings: &Settings, to: &Path) -> Result<Summary> {
    let dir = to.parent().ok_or_else(|| Error::Invalid("Choose a place for the backup.".into()))?;
    let part = dir.join(format!(".{}.part", new_id()));
    let r = write(db, settings, &part).and_then(|s| Ok(std::fs::rename(&part, to).map(|()| s)?));
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

fn write(db: &Db, settings: &Settings, to: &Path) -> Result<Summary> {
    let mut z = zip::ZipWriter::new(BufWriter::new(std::fs::File::create(to)?));
    let bad = |e: zip::result::ZipError| Error::Runtime(format!("The backup could not be written: {e}"));
    let how = zip::write::SimpleFileOptions::default().large_file(true);
    let mut sum = Summary { app: "Fluffin".into(), format: FORMAT, version: VERSION.into(), created_at: now_iso(), ..Default::default() };
    let gone: HashSet<String> = db.kv_get("temporary_conversations")?.and_then(|j| serde_json::from_str::<Vec<String>>(&j).ok()).unwrap_or_default().into_iter().collect();
    let skills: Vec<Skill> = db.kv_get("skills")?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    sum.skills = skills.len();
    {
        let mut c = db.lock();
        let c = c.transaction()?;
        for (table, cols) in TABLES {
            z.start_file(format!("{table}.jsonl"), how).map_err(bad)?;
            let mut q = c.prepare(&format!("SELECT {} FROM {table} ORDER BY rowid", cols.join(",")))?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                let mut line = Vec::with_capacity(cols.len());
                for i in 0..cols.len() {
                    line.push(match r.get_ref(i)? {
                        ValueRef::Integer(n) => Value::from(n),
                        ValueRef::Text(t) => Value::from(String::from_utf8_lossy(t).into_owned()),
                        _ => Value::Null,
                    });
                }
                let owner = match *table { "conversations" => 0, "messages" => 1, _ => usize::MAX };
                if line.get(owner).and_then(Value::as_str).is_some_and(|id| gone.contains(id)) {
                    continue;
                }
                serde_json::to_writer(&mut z, &line)?;
                z.write_all(b"\n")?;
                *sum.count(table) += 1;
            }
        }
    }
    for (name, json) in [("settings.json", serde_json::to_vec(settings)?), ("skills.json", serde_json::to_vec(&skills)?), ("about.json", serde_json::to_vec(&sum)?)] {
        z.start_file(name, how).map_err(bad)?;
        z.write_all(&json)?;
    }
    z.finish().map_err(bad)?.into_inner().map_err(|e| Error::Io(e.into_error()))?.sync_all()?;
    Ok(sum)
}

type Zip = zip::ZipArchive<BufReader<std::fs::File>>;

fn open(from: &Path) -> Result<Zip> {
    zip::ZipArchive::new(BufReader::new(std::fs::File::open(from)?)).map_err(|_| damaged())
}
fn small<T: serde::de::DeserializeOwned>(z: &mut Zip, name: &str) -> Result<T> {
    let mut b = vec![];
    z.by_name(name).map_err(|_| damaged())?.take(32 << 20).read_to_end(&mut b).map_err(|_| damaged())?;
    serde_json::from_slice(&b).map_err(|_| damaged())
}

pub fn look(from: &Path) -> Result<Summary> {
    let s: Summary = small(&mut open(from)?, "about.json")?;
    if s.app != "Fluffin" || s.format == 0 {
        return Err(damaged());
    }
    if s.format > FORMAT {
        return Err(Error::Invalid("This backup was made by a newer version of Fluffin. Update Fluffin, then try again.".into()));
    }
    Ok(s)
}

pub fn restore(db: &Db, now: &Settings, from: &Path) -> Result<(Summary, Settings)> {
    look(from)?;
    let mut z = open(from)?;
    let saved: Settings = small(&mut z, "settings.json")?;
    let skills: Vec<Skill> = small(&mut z, "skills.json")?;
    let mut sum = Summary::default();
    let mut c = db.lock();
    let tx = c.transaction()?;
    let mut new: HashSet<String> = HashSet::new();
    let mut left = WHOLE;
    for (table, cols) in TABLES {
        let mut r = BufReader::new(z.by_name(&format!("{table}.jsonl")).map_err(|_| damaged())?);
        let marks = (1..=cols.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(",");
        let mut put = tx.prepare(&format!("INSERT OR IGNORE INTO {table}({}) VALUES({marks})", cols.join(",")))?;
        let mut line = vec![];
        loop {
            line.clear();
            let n = (&mut r).take(LINE).read_until(b'\n', &mut line).map_err(|_| damaged())? as u64;
            if n == 0 {
                break;
            }
            left = left.checked_sub(n).ok_or_else(damaged)?;
            let row = check(table, cols, serde_json::from_slice(&line).map_err(|_| damaged())?)?;
            if *table == "messages" && !matches!(&row[1], Sql::Text(t) if new.contains(t)) {
                continue;
            }
            let id = match &row[0] { Sql::Text(t) => t.clone(), _ => return Err(damaged()) };
            if put.execute(rusqlite::params_from_iter(row)).map_err(|_| damaged())? > 0 {
                *sum.count(table) += 1;
                if *table == "conversations" {
                    new.insert(id);
                }
            }
        }
    }
    let mut have: Vec<Skill> = tx.query_row("SELECT value FROM kv WHERE key='skills'", [], |r| r.get::<_, String>(0)).ok().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    for s in skills {
        if !have.iter().any(|h| h.id == s.id) {
            have.push(s);
            sum.skills += 1;
        }
    }
    tx.execute("INSERT INTO kv VALUES('skills',?1) ON CONFLICT(key) DO UPDATE SET value=?1", [serde_json::to_string(&have)?])?;
    tx.commit()?;
    Ok((sum, merge(now, saved)))
}

fn check(table: &str, cols: &[&str], row: Vec<Value>) -> Result<Vec<Sql>> {
    if row.len() != cols.len() {
        return Err(damaged());
    }
    let mut out = Vec::with_capacity(row.len());
    for (v, col) in row.into_iter().zip(cols) {
        let number = matches!(*col, "seq" | "at" | "ringing");
        out.push(match v {
            Value::String(s) if *col == "id" || col.ends_with("_id") => {
                if s.is_empty() || s.len() > 64 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                    return Err(damaged());
                }
                Sql::Text(s)
            }
            Value::String(s) if *col == "role" && !matches!(s.as_str(), "user" | "assistant") => return Err(Error::Invalid(format!("This backup holds a message Fluffin does not know ({}).", s.chars().take(20).collect::<String>()))),
            Value::String(s) if *col == "status" && s == "streaming" => Sql::Text("interrupted".into()),
            Value::String(s) if !number => Sql::Text(s),
            Value::Number(n) if number => Sql::Integer(n.as_i64().ok_or_else(damaged)?),
            Value::Null => Sql::Null,
            _ => return Err(damaged()),
        });
    }
    if table == "workspaces" {
        let Sql::Text(j) = &out[1] else { return Err(damaged()) };
        serde_json::from_str::<crate::workspaces::Workspace>(j).map_err(|_| damaged())?;
    }
    Ok(out)
}

fn merge(now: &Settings, saved: Settings) -> Settings {
    let n = now.clone();
    Settings {
        models_dir: n.models_dir, llama_server_path: n.llama_server_path, default_model: n.default_model, call_model: n.call_model, default_runtime: n.default_runtime,
        gpu_offload: n.gpu_offload, gpu_layers: n.gpu_layers, cpu_threads: n.cpu_threads, ram_reserve_gb: n.ram_reserve_gb, vram_reserve_gb: n.vram_reserve_gb,
        default_context: n.default_context, max_context: n.max_context, onboarded: n.onboarded, local_only: n.local_only || saved.local_only,
        delete_after_days: n.delete_after_days, clear_on_exit: n.clear_on_exit, save_history: n.save_history, web_search: n.web_search, use_pc: n.use_pc,
        ..saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> Db {
        let db = Db::open_in_memory().unwrap();
        db.lock().execute_batch(r#"
            INSERT INTO conversations VALUES('c1','Trip','llamacpp:x','{}','2026-01-01','2026-01-02',NULL),('c2','Secret',NULL,'{}','2026-01-01','2026-01-02',NULL);
            INSERT INTO messages(id,conversation_id,seq,role,content,status,created_at) VALUES('m1','c1',1,'user','Καλημέρα "you"','done','2026-01-01'),('m2','c1',2,'assistant','half','streaming','2026-01-01'),('m3','c2',1,'user','no','done','2026-01-01');
            INSERT INTO reminders VALUES('r1','Tea',1900000000,'daily',0);
            INSERT INTO memories VALUES('k1','I love chess','2026-01-01');
            INSERT INTO kv VALUES('temporary_conversations','["c2"]');
        "#).unwrap();
        db
    }
    fn count(db: &Db, t: &str) -> i64 {
        db.lock().query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn a_backup_moves_to_a_new_computer_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.fluffin");
        let old = Settings { theme: "light".into(), fur: "mint".into(), models_dir: "C:\\old".into(), ..Default::default() };
        let s = save(&filled(), &old, &file).unwrap();
        assert_eq!((s.conversations, s.messages, s.reminders, s.memories), (1, 2, 1, 1), "chats that are not kept stay out");
        assert_eq!(look(&file).unwrap(), s);
        let db = Db::open_in_memory().unwrap();
        let here = Settings { models_dir: "D:\\new".into(), local_only: true, ..Default::default() };
        let (n, set) = restore(&db, &here, &file).unwrap();
        assert_eq!((n.conversations, n.messages, n.reminders, n.memories), (1, 2, 1, 1));
        assert_eq!((set.theme.as_str(), set.fur.as_str(), set.models_dir.as_str(), set.local_only), ("light", "mint", "D:\\new", true));
        let (text, state): (String, String) = db.lock().query_row("SELECT (SELECT content FROM messages WHERE id='m1'), (SELECT status FROM messages WHERE id='m2')", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((text.as_str(), state.as_str()), ("Καλημέρα \"you\"", "interrupted"));
        db.lock().execute_batch("UPDATE conversations SET title='Mine now'; DELETE FROM messages WHERE id='m1';").unwrap();
        let (n, _) = restore(&db, &here, &file).unwrap();
        assert_eq!((n.conversations, n.messages, count(&db, "messages")), (0, 0, 1), "a second restore changes nothing");
        assert_eq!(db.lock().query_row("SELECT title FROM conversations", [], |r| r.get::<_, String>(0)).unwrap(), "Mine now");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "no leftovers");
    }

    #[test]
    fn damaged_files_change_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bad.fluffin");
        std::fs::write(&file, "hello").unwrap();
        assert!(look(&file).is_err());
        let make = |messages: &str, format: u32| {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
            let mut put = |n: &str, t: &str| { z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(t.as_bytes()).unwrap(); };
            put("about.json", &format!(r#"{{"app":"Fluffin","format":{format}}}"#));
            put("settings.json", "{}");
            put("skills.json", "[]");
            put("workspaces.jsonl", "");
            put("conversations.jsonl", "[\"c9\",\"T\",null,\"{}\",\"a\",\"b\",null]\n");
            put("messages.jsonl", messages);
            put("reminders.jsonl", "");
            put("memories.jsonl", "");
            z.finish().unwrap();
        };
        let db = Db::open_in_memory().unwrap();
        for bad in ["[1,2]\n", "nonsense\n", "[\"m\",\"c9\",1,\"system\",\"x\",null,null,null,null,\"done\",\"a\",null,null]\n", "[\"../m\",\"c9\",1,\"user\",\"x\",null,null,null,null,\"done\",\"a\",null,null]\n"] {
            make(bad, 1);
            assert!(restore(&db, &Settings::default(), &file).is_err(), "{bad}");
            assert_eq!(count(&db, "conversations"), 0, "{bad}");
        }
        make("", 9);
        assert!(look(&file).unwrap_err().to_string().contains("newer"));
    }
}
