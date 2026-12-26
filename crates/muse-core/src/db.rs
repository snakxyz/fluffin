// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::error::*;
use parking_lot::{Mutex, MutexGuard};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub struct Db(Mutex<Connection>);

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE catalog (
  key TEXT PRIMARY KEY, source TEXT NOT NULL, json TEXT NOT NULL, fetched_at TEXT NOT NULL
);
CREATE TABLE catalog_feeds (
  id TEXT PRIMARY KEY, next_cursor TEXT, refreshed_at TEXT, error TEXT, exhausted INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE catalog_details (key TEXT PRIMARY KEY, json TEXT NOT NULL, fetched_at TEXT NOT NULL);
CREATE TABLE downloads (
  id TEXT PRIMARY KEY, json TEXT NOT NULL, status TEXT NOT NULL, created_at TEXT NOT NULL
);
CREATE TABLE installed (id TEXT PRIMARY KEY, json TEXT NOT NULL, path TEXT NOT NULL UNIQUE, added_at TEXT NOT NULL);
CREATE TABLE conversations (
  id TEXT PRIMARY KEY, title TEXT NOT NULL, model TEXT, params TEXT NOT NULL,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE TABLE messages (
  id TEXT PRIMARY KEY, conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL, reasoning TEXT, images TEXT,
  model TEXT, stats TEXT, status TEXT NOT NULL, created_at TEXT NOT NULL
);
CREATE INDEX messages_conv ON messages(conversation_id, seq);
CREATE TABLE benchmarks (id TEXT PRIMARY KEY, json TEXT NOT NULL, created_at TEXT NOT NULL);
"#, "ALTER TABLE messages ADD COLUMN steps TEXT;", "CREATE TABLE creations (id TEXT PRIMARY KEY, json TEXT NOT NULL, created_at TEXT NOT NULL);",
    "CREATE TABLE workspaces (id TEXT PRIMARY KEY, json TEXT NOT NULL, created_at TEXT NOT NULL); ALTER TABLE conversations ADD COLUMN workspace TEXT; CREATE INDEX conversations_workspace ON conversations(workspace);",
    "ALTER TABLE messages ADD COLUMN documents TEXT;",
    "CREATE TABLE reminders (id TEXT PRIMARY KEY, text TEXT NOT NULL, at INTEGER NOT NULL, repeat TEXT NOT NULL, ringing INTEGER NOT NULL DEFAULT 0); CREATE INDEX reminders_at ON reminders(at);",
    "CREATE TABLE memories (id TEXT PRIMARY KEY, text TEXT NOT NULL, created_at TEXT NOT NULL);"];

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }
    fn init(mut c: Connection) -> Result<Self> {
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON; PRAGMA busy_timeout=5000; PRAGMA trusted_schema=OFF;")?;
        let v: usize = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        if v > MIGRATIONS.len() {
            return Err(Error::Invalid("This data was created by a newer version of Fluffin. Update the app to open it.".into()));
        }
        for (i, m) in MIGRATIONS.iter().enumerate().skip(v) {
            let tx = c.transaction()?;
            tx.execute_batch(m)?;
            tx.execute_batch(&format!("PRAGMA user_version={}", i + 1))?;
            tx.commit()?;
        }
        Ok(Self(Mutex::new(c)))
    }
    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.0.lock()
    }
    pub fn kv_get(&self, k: &str) -> Result<Option<String>> {
        Ok(self.lock().query_row("SELECT value FROM kv WHERE key=?1", [k], |r| r.get(0)).optional()?)
    }
    pub fn kv_set(&self, k: &str, v: &str) -> Result<()> {
        self.lock().execute("INSERT INTO kv VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", params![k, v])?;
        Ok(())
    }
    pub fn json_rows<T: serde::de::DeserializeOwned>(&self, sql: &str, p: impl rusqlite::Params) -> Result<Vec<T>> {
        let c = self.lock();
        let mut st = c.prepare(sql)?;
        let rows = st.query_map(p, |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows.iter().filter_map(|s| serde_json::from_str(s).map_err(|e| tracing::warn!("skipped unreadable row: {e}")).ok()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrates_once_and_reopens() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("muse.db");
        Db::open(&p).unwrap().kv_set("a", "1").unwrap();
        assert_eq!(Db::open(&p).unwrap().kv_get("a").unwrap().as_deref(), Some("1"));
    }
    #[test]
    fn refuses_newer_schema() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("muse.db");
        Db::open(&p).unwrap().lock().execute_batch("PRAGMA user_version=99").unwrap();
        assert!(Db::open(&p).is_err());
    }
}
