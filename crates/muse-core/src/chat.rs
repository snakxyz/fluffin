//! Conversations and reply generation. Everything is stored locally; the only place a
//! conversation is ever sent is the inference engine the user selected.
use crate::{db::Db, error::*, events::Events, perf::Live, runtime::*, settings::Settings, util::*};
use parking_lot::{Mutex, RwLock};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatParams {
    pub system_prompt: String,
    pub temperature: Option<f32>,
    pub top_p: Option<f32>,
    pub max_tokens: Option<u32>,
    pub context: Option<u32>,
}

impl ChatParams {
    pub fn validate(mut self, max_context: u32) -> Self {
        self.system_prompt = self.system_prompt.chars().take(32_000).collect();
        self.temperature = self.temperature.filter(|t| t.is_finite()).map(|t| t.clamp(0.0, 2.0));
        self.top_p = self.top_p.filter(|t| t.is_finite()).map(|t| t.clamp(0.01, 1.0));
        self.max_tokens = self.max_tokens.filter(|m| *m > 0).map(|m| m.min(131_072));
        self.context = self.context.map(|c| c.clamp(512, max_context));
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    pub params: ChatParams,
    pub created_at: String,
    pub updated_at: String,
    /// Matching text when listed by a search.
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub seq: i64,
    pub role: String,
    pub content: String,
    pub reasoning: Option<String>,
    pub images: Vec<String>,
    pub model: Option<String>,
    pub stats: Option<ChatStats>,
    /// "done", "streaming", "stopped", "interrupted" or "error: ..."
    pub status: String,
    pub created_at: String,
}

pub struct Chats {
    pub db: Arc<Db>,
    pub events: Events,
    pub settings: Arc<RwLock<Settings>>,
    pub live: Arc<Live>,
    active: Mutex<HashMap<String, CancellationToken>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Delta<'a> {
    conversation_id: &'a str,
    message_id: &'a str,
    text: &'a str,
    reasoning: &'a str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelState<'a> {
    pub model: &'a str,
    /// loading, ready, generating, unloading, offline or error
    pub state: &'a str,
    pub detail: Option<String>,
}

const CONV: &str = "id,title,model,params,created_at,updated_at";
const MSG: &str = "id,conversation_id,seq,role,content,reasoning,images,model,stats,status,created_at";

fn conv(r: &Row) -> rusqlite::Result<Conversation> {
    Ok(Conversation { id: r.get(0)?, title: r.get(1)?, model: r.get(2)?, params: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(), created_at: r.get(4)?, updated_at: r.get(5)?, snippet: None })
}
fn msg(r: &Row) -> rusqlite::Result<Message> {
    let j = |i| r.get::<_, Option<String>>(i);
    Ok(Message {
        id: r.get(0)?, conversation_id: r.get(1)?, seq: r.get(2)?, role: r.get(3)?, content: r.get(4)?, reasoning: r.get(5)?,
        images: j(6)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(), model: r.get(7)?,
        stats: j(8)?.and_then(|s| serde_json::from_str(&s).ok()), status: r.get(9)?, created_at: r.get(10)?,
    })
}

pub fn title_from(text: &str) -> String {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= 48 {
        return if t.is_empty() { "New conversation".into() } else { t };
    }
    let cut: String = t.chars().take(48).collect();
    format!("{}…", cut.rsplit_once(' ').map(|x| x.0).filter(|x| x.len() > 20).unwrap_or(&cut))
}

/// Rough token count, deliberately on the high side for non-Latin text.
pub fn rough_tokens(s: &str) -> usize {
    let (mut ascii, mut other) = (0, 0);
    s.chars().for_each(|c| if c.is_ascii() { ascii += 1 } else { other += 1 });
    ascii / 3 + other + 4
}

/// Eight pictures from a video and a few more.
const MAX_IMAGES: usize = 12;

/// Drop the oldest turns when a conversation no longer fits, keeping the system prompt
/// and the newest message. Returns how many messages were left out.
pub fn trim(msgs: &mut Vec<Msg>, context: u32, reserve: u32) -> usize {
    let budget = (context.saturating_sub(reserve.min(context / 2)).saturating_sub(64)) as usize;
    // The small pictures taken from a video cost far less than a photo.
    let cost = |m: &Msg| rough_tokens(&m.content) + m.images.iter().map(|i| if i.len() < 160_000 { 300 } else { 800 }).sum::<usize>();
    let start = usize::from(msgs.first().is_some_and(|m| m.role == "system"));
    let mut total: usize = msgs.iter().map(cost).sum();
    let mut cut = 0;
    while total > budget && msgs.len() - start - cut > 1 {
        total -= cost(&msgs[start + cut]);
        cut += 1;
        // Never start with an answer to a question that is gone.
        while msgs.len() - start - cut > 1 && msgs[start + cut].role == "assistant" {
            total -= cost(&msgs[start + cut]);
            cut += 1;
        }
    }
    msgs.drain(start..start + cut);
    cut
}

impl Chats {
    pub fn new(db: Arc<Db>, events: Events, settings: Arc<RwLock<Settings>>, live: Arc<Live>) -> Result<Self> {
        db.lock().execute("UPDATE messages SET status='interrupted' WHERE status='streaming'", [])?;
        let c = Self { db, events, settings, live, active: Default::default() };
        c.forget_temporary()?;
        Ok(c)
    }

    /// Conversations started while "keep history" was off are not kept between sessions.
    pub fn forget_temporary(&self) -> Result<()> {
        let c = self.db.lock();
        let ids: Option<String> = c.query_row("SELECT value FROM kv WHERE key='temporary_conversations'", [], |r| r.get(0)).optional()?;
        for id in ids.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default() {
            c.execute("DELETE FROM conversations WHERE id=?1", [id])?;
        }
        c.execute("DELETE FROM kv WHERE key='temporary_conversations'", [])?;
        Ok(())
    }

    pub fn list(&self, search: &str) -> Result<Vec<Conversation>> {
        let c = self.db.lock();
        let q = search.trim();
        if q.is_empty() {
            let mut st = c.prepare(&format!("SELECT {CONV} FROM conversations ORDER BY updated_at DESC LIMIT 1000"))?;
            let v = st.query_map([], conv)?.collect::<std::result::Result<_, _>>()?;
            return Ok(v);
        }
        let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut st = c.prepare(&format!(
            "SELECT {CONV}, (SELECT content FROM messages m WHERE m.conversation_id=c.id AND m.content LIKE ?1 ESCAPE '\\' ORDER BY seq LIMIT 1) hit
             FROM conversations c WHERE title LIKE ?1 ESCAPE '\\' OR hit IS NOT NULL ORDER BY updated_at DESC LIMIT 200"
        ))?;
        let v = st
            .query_map([like], |r| {
                let mut x = conv(r)?;
                x.snippet = r.get::<_, Option<String>>(6)?.map(|t| snippet(&t, q));
                Ok(x)
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(v)
    }

    pub fn get(&self, id: &str) -> Result<Conversation> {
        self.db.lock().query_row(&format!("SELECT {CONV} FROM conversations WHERE id=?1"), [id], conv).optional()?.ok_or_else(|| Error::NotFound("That conversation no longer exists.".into()))
    }

    pub fn messages(&self, id: &str) -> Result<Vec<Message>> {
        let c = self.db.lock();
        let mut st = c.prepare(&format!("SELECT {MSG} FROM messages WHERE conversation_id=?1 ORDER BY seq"))?;
        let v = st.query_map([id], msg)?.collect::<std::result::Result<_, _>>()?;
        Ok(v)
    }

    pub fn create(&self, model: Option<String>, p: ChatParams) -> Result<Conversation> {
        let (id, now) = (new_id(), now_iso());
        let s = self.settings.read().clone();
        self.db.lock().execute(
            "INSERT INTO conversations VALUES(?1,'New conversation',?2,?3,?4,?4)",
            params![id, model.or(s.default_model), serde_json::to_string(&p.validate(s.max_context))?, now],
        )?;
        if !s.save_history {
            let mut ids: Vec<String> = self.db.kv_get("temporary_conversations")?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
            ids.push(id.clone());
            self.db.kv_set("temporary_conversations", &serde_json::to_string(&ids)?)?;
        }
        self.get(&id)
    }

    pub fn update(&self, id: &str, title: Option<String>, model: Option<String>, p: Option<ChatParams>) -> Result<Conversation> {
        let mut c = self.get(id)?;
        if let Some(t) = title {
            let t: String = t.trim().chars().take(120).collect();
            if t.is_empty() {
                return Err(Error::Invalid("A conversation needs a name.".into()));
            }
            c.title = t;
        }
        if let Some(m) = model {
            split_ref(&m)?;
            c.model = Some(m);
        }
        if let Some(p) = p {
            c.params = p.validate(self.settings.read().max_context);
        }
        self.db.lock().execute("UPDATE conversations SET title=?2, model=?3, params=?4 WHERE id=?1", params![id, c.title, c.model, serde_json::to_string(&c.params)?])?;
        Ok(c)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.stop(id);
        self.db.lock().execute("DELETE FROM conversations WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn delete_all(&self) -> Result<usize> {
        self.stop_all();
        let c = self.db.lock();
        let n = c.execute("DELETE FROM conversations", [])?;
        // Also drop the deleted text from the write-ahead log and free pages.
        c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
        Ok(n)
    }

    pub fn export(&self, id: Option<&str>, format: &str) -> Result<String> {
        let convs = match id {
            Some(i) => vec![self.get(i)?],
            None => self.list("")?,
        };
        let mut md = String::new();
        let mut js = vec![];
        for c in convs {
            let m = self.messages(&c.id)?;
            if format == "json" {
                js.push(serde_json::json!({"conversation": c, "messages": m}));
                continue;
            }
            md += &format!("# {}\n\n", c.title);
            for x in m {
                let who = if x.role == "user" { "You".to_string() } else { x.model.as_deref().map(|r| r.split_once(':').map(|p| p.1).unwrap_or(r).to_string()).unwrap_or("Assistant".into()) };
                md += &format!("**{who}** ({})\n\n{}\n\n", x.created_at, x.content);
            }
        }
        match format {
            "json" => Ok(serde_json::to_string_pretty(&serde_json::json!({"app": "Muse AI", "exportedAt": now_iso(), "conversations": js}))?),
            "markdown" => Ok(md),
            _ => Err(Error::Invalid("Unknown export format.".into())),
        }
    }

    // ---- messages --------------------------------------------------------------

    fn insert(&self, conv: &str, role: &str, content: &str, images: &[String], model: Option<&str>, status: &str) -> Result<Message> {
        let (id, now) = (new_id(), now_iso());
        let c = self.db.lock();
        c.execute(
            "INSERT INTO messages(id,conversation_id,seq,role,content,images,model,status,created_at) VALUES(?1,?2,(SELECT COALESCE(MAX(seq),0)+1 FROM messages WHERE conversation_id=?2),?3,?4,?5,?6,?7,?8)",
            params![id, conv, role, content, if images.is_empty() { None } else { Some(serde_json::to_string(images)?) }, model, status, now],
        )?;
        c.execute("UPDATE conversations SET updated_at=?2 WHERE id=?1", params![conv, now])?;
        Ok(c.query_row(&format!("SELECT {MSG} FROM messages WHERE id=?1"), [id], msg)?)
    }

    pub fn add_user(&self, conv: &str, content: &str, images: Vec<String>) -> Result<Message> {
        if self.is_active(conv) {
            return Err(Error::Invalid("Wait for the current reply, or stop it first.".into()));
        }
        if content.trim().is_empty() && images.is_empty() {
            return Err(Error::Invalid("Write a message first.".into()));
        }
        if content.len() > 2_000_000 {
            return Err(Error::Invalid("That message is too long.".into()));
        }
        let b64 = |s: &String| s.len() <= 16 << 20 && !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b));
        if images.len() > MAX_IMAGES || !images.iter().all(b64) {
            return Err(Error::Invalid(format!("Attach up to {MAX_IMAGES} images of at most 12 MB each.")));
        }
        let c = self.get(conv)?;
        let m = self.insert(conv, "user", content, &images, None, "done")?;
        if m.seq == 1 && c.title == "New conversation" {
            self.update(conv, Some(title_from(content)), None, None)?;
        }
        Ok(m)
    }

    /// Replace a user message and drop everything after it.
    pub fn edit_user(&self, id: &str, content: &str) -> Result<String> {
        let c = self.db.lock();
        let (conv, seq): (String, i64) = c
            .query_row("SELECT conversation_id, seq FROM messages WHERE id=?1 AND role='user'", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?
            .ok_or_else(|| Error::NotFound("That message no longer exists.".into()))?;
        if content.trim().is_empty() || content.len() > 2_000_000 {
            return Err(Error::Invalid("Write a message first.".into()));
        }
        if self.active.lock().contains_key(&conv) {
            return Err(Error::Invalid("Wait for the current reply, or stop it first.".into()));
        }
        c.execute("DELETE FROM messages WHERE conversation_id=?1 AND seq>?2", params![conv, seq])?;
        c.execute("UPDATE messages SET content=?2 WHERE id=?1", params![id, content])?;
        Ok(conv)
    }

    /// Remove replies after the last user message so it can be answered again.
    pub fn drop_last_reply(&self, conv: &str) -> Result<()> {
        if self.is_active(conv) {
            return Err(Error::Invalid("Wait for the current reply, or stop it first.".into()));
        }
        self.db.lock().execute("DELETE FROM messages WHERE conversation_id=?1 AND seq>(SELECT MAX(seq) FROM messages WHERE conversation_id=?1 AND role='user')", [conv])?;
        Ok(())
    }

    pub fn is_active(&self, conv: &str) -> bool {
        self.active.lock().contains_key(conv)
    }
    pub fn active_ids(&self) -> Vec<String> {
        self.active.lock().keys().cloned().collect()
    }
    pub fn stop(&self, conv: &str) {
        if let Some(t) = self.active.lock().get(conv) {
            t.cancel();
        }
    }
    pub fn stop_all(&self) {
        self.active.lock().values().for_each(|t| t.cancel());
    }

    /// Start a reply to the newest message. Returns the placeholder message right away;
    /// text arrives as `chat:delta` events and the final message as `chat:done`.
    pub fn generate(self: &Arc<Self>, conv: &str, rt: Arc<dyn Runtime>, model: &str) -> Result<Message> {
        let c = self.get(conv)?;
        let s = self.settings.read().clone();
        let load = LoadOptions::new(&s, c.params.context);
        let history = self.messages(conv)?;
        if history.last().map(|m| m.role.as_str()) != Some("user") {
            return Err(Error::Invalid("There is no message to answer.".into()));
        }
        let mut msgs: Vec<Msg> = vec![];
        if !c.params.system_prompt.trim().is_empty() {
            msgs.push(Msg { role: "system".into(), content: c.params.system_prompt.clone(), images: vec![] });
        }
        msgs.extend(history.into_iter().filter(|m| !m.content.is_empty() || !m.images.is_empty()).map(|m| Msg { role: m.role, content: m.content, images: m.images }));
        let trimmed = trim(&mut msgs, load.context, c.params.max_tokens.unwrap_or(1024));
        let token = CancellationToken::new();
        {
            let mut a = self.active.lock();
            if a.contains_key(conv) {
                return Err(Error::Invalid("Wait for the current reply, or stop it first.".into()));
            }
            a.insert(conv.into(), token.clone());
        }
        let m = match self.insert(conv, "assistant", "", &[], Some(model), "streaming") {
            Ok(m) => m,
            Err(e) => {
                self.active.lock().remove(conv);
                return Err(e);
            }
        };
        let req = ChatRequest { model: split_ref(model)?.1.into(), messages: msgs, temperature: c.params.temperature, top_p: c.params.top_p, max_tokens: c.params.max_tokens, seed: None, load };
        let (me, model, first) = (self.clone(), model.to_string(), m.clone());
        tokio::spawn(async move { me.run(rt, req, model, first, token, trimmed).await });
        Ok(m)
    }

    async fn run(&self, rt: Arc<dyn Runtime>, req: ChatRequest, model: String, mut m: Message, token: CancellationToken, trimmed: usize) {
        let state = |st: &str, detail: Option<String>| self.events.emit("model:state", &ModelState { model: &model, state: st, detail });
        state("loading", None);
        self.live.begin();
        let mut out = Buffer { text: String::new(), reasoning: String::new(), sent: (0, 0), at: Instant::now(), saved: Instant::now() };
        let result = match rt.load(&req.model, &req.load, &token).await {
            Err(e) => Err(e),
            Ok(load_ms) => {
                state("generating", None);
                let (conv, id) = (m.conversation_id.clone(), m.id.clone());
                let mut on = |c: Chunk| {
                    self.live.token();
                    match c {
                        Chunk::Text(t) => out.text += &t,
                        Chunk::Reasoning(t) => out.reasoning += &t,
                    }
                    // About 30 updates a second is smooth and keeps the interface light.
                    if out.at.elapsed() > Duration::from_millis(33) {
                        out.flush(&self.events, &conv, &id);
                    }
                    if out.saved.elapsed() > Duration::from_secs(3) {
                        out.saved = Instant::now();
                        let _ = self.db.lock().execute("UPDATE messages SET content=?2, reasoning=?3 WHERE id=?1", params![id, out.text, out.reasoning]);
                    }
                };
                rt.chat(&req, &mut on, &token).await.map(|mut s| {
                    s.load_ms = load_ms.or(s.load_ms);
                    s
                })
            }
        };
        self.live.end();
        out.flush(&self.events, &m.conversation_id, &m.id);
        let (status, err) = match &result {
            Ok(_) => ("done".to_string(), None),
            Err(Error::Cancelled) => ("stopped".into(), None),
            Err(e) => (format!("error: {e}"), Some(e.to_string())),
        };
        m.status = status;
        (m.content, m.reasoning) = split_think(out.text, out.reasoning);
        m.stats = result.ok().map(|mut s| {
            s.trimmed = trimmed;
            s
        });
        if let Err(e) = self.db.lock().execute(
            "UPDATE messages SET content=?2, reasoning=?3, stats=?4, status=?5 WHERE id=?1",
            params![m.id, m.content, m.reasoning, m.stats.as_ref().and_then(|s| serde_json::to_string(s).ok()), m.status],
        ) {
            tracing::error!("could not save a reply: {e}");
        }
        self.active.lock().remove(&m.conversation_id);
        match err {
            Some(e) => {
                tracing::error!("generation failed: {e}");
                state("error", Some(e));
            }
            None => state("ready", None),
        }
        self.events.emit("chat:done", &m);
    }
}

struct Buffer {
    text: String,
    reasoning: String,
    sent: (usize, usize),
    at: Instant,
    saved: Instant,
}
impl Buffer {
    fn flush(&mut self, ev: &Events, conv: &str, id: &str) {
        let (a, b) = self.sent;
        if a < self.text.len() || b < self.reasoning.len() {
            ev.emit("chat:delta", &Delta { conversation_id: conv, message_id: id, text: &self.text[a..], reasoning: &self.reasoning[b..] });
            self.sent = (self.text.len(), self.reasoning.len());
        }
        self.at = Instant::now();
    }
}

/// Some engines leave `<think>` blocks in the text. Store them as reasoning instead.
pub fn split_think(text: String, reasoning: String) -> (String, Option<String>) {
    if reasoning.is_empty() {
        if let Some(rest) = text.trim_start().strip_prefix("<think>") {
            let (r, t) = rest.split_once("</think>").unwrap_or((rest, ""));
            return (t.trim_start().into(), Some(r.trim().to_string()).filter(|r| !r.is_empty()));
        }
    }
    (text, Some(reasoning).filter(|r| !r.trim().is_empty()))
}

fn snippet(text: &str, q: &str) -> String {
    let t: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    let low: String = t.iter().collect::<String>().to_lowercase();
    let at = low.find(&q.to_lowercase()).map(|b| low[..b].chars().count()).unwrap_or(0);
    let s = at.saturating_sub(30).min(t.len());
    let body: String = t[s..].iter().take(110).collect();
    format!("{}{body}{}", if s > 0 { "…" } else { "" }, if t.len() > s + 110 { "…" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NullSink;

    fn chats() -> Arc<Chats> {
        Arc::new(Chats::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default()).unwrap())
    }

    #[test]
    fn history_search_edit_delete() {
        let c = chats();
        let a = c.create(Some("ollama:x".into()), Default::default()).unwrap();
        c.create(None, Default::default()).unwrap();
        let m = c.add_user(&a.id, "Explain 100% of Rust lifetimes", vec![]).unwrap();
        assert_eq!(c.get(&a.id).unwrap().title, "Explain 100% of Rust lifetimes");
        c.insert(&a.id, "assistant", "They describe borrows.", &[], Some("ollama:x"), "done").unwrap();
        c.add_user(&a.id, "More", vec![]).unwrap();
        assert_eq!(c.list("BORROWS").unwrap().len(), 1);
        assert!(c.list("borrows").unwrap()[0].snippet.as_deref().unwrap().contains("borrows"));
        assert_eq!(c.list("100%").unwrap().len(), 1);
        assert_eq!(c.list("zzz_").unwrap().len(), 0);
        c.edit_user(&m.id, "Explain traits").unwrap();
        assert_eq!(c.messages(&a.id).unwrap().iter().map(|m| m.content.as_str()).collect::<Vec<_>>(), ["Explain traits"]);
        assert!(c.export(Some(&a.id), "markdown").unwrap().contains("Explain traits"));
        assert!(c.export(None, "json").unwrap().contains("\"conversations\""));
        c.delete(&a.id).unwrap();
        assert!(c.messages(&a.id).unwrap().is_empty() && c.get(&a.id).is_err());
        assert_eq!(c.delete_all().unwrap(), 1);
    }

    #[test]
    fn survives_restart_and_marks_interrupted() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("m.db");
        let open = || Chats::new(Arc::new(Db::open(&p).unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default()).unwrap();
        let id = {
            let c = open();
            let v = c.create(None, ChatParams { temperature: Some(9.0), ..Default::default() }).unwrap();
            c.add_user(&v.id, "hi", vec!["aGk=".into()]).unwrap();
            c.insert(&v.id, "assistant", "par", &[], None, "streaming").unwrap();
            v.id
        };
        let c = open();
        let m = c.messages(&id).unwrap();
        assert_eq!((m[0].images.len(), m[1].status.as_str(), m[1].content.as_str()), (1, "interrupted", "par"));
        assert_eq!(c.get(&id).unwrap().params.temperature, Some(2.0));
    }

    #[test]
    fn temporary_conversations_vanish() {
        let db = Arc::new(Db::open_in_memory().unwrap());
        let s = Arc::new(RwLock::new(Settings { save_history: false, ..Default::default() }));
        let mk = |s: &Arc<RwLock<Settings>>| Chats::new(db.clone(), Events(Arc::new(NullSink)), s.clone(), Default::default()).unwrap();
        mk(&s).create(None, Default::default()).unwrap();
        s.write().save_history = true;
        let c = db.lock().query_row("SELECT count(*) FROM conversations", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(c, 1);
        assert!(mk(&s).list("").unwrap().is_empty());
    }

    #[test]
    fn rejects_bad_input() {
        let c = chats();
        let v = c.create(None, Default::default()).unwrap();
        assert!(c.add_user(&v.id, "  ", vec![]).is_err());
        assert!(c.add_user(&v.id, "x", vec!["not base64!".into()]).is_err());
        assert!(c.add_user("nope", "x", vec![]).is_err());
        assert!(c.update(&v.id, Some(" ".into()), None, None).is_err());
        assert!(c.update(&v.id, None, Some("nocolon".into()), None).is_err());
    }

    #[test]
    fn trimming_keeps_system_and_newest() {
        let m = |r: &str, n: usize| Msg { role: r.into(), content: "word ".repeat(n), images: vec![] };
        let mut v = vec![m("system", 5), m("user", 600), m("assistant", 600), m("user", 600), m("assistant", 50), m("user", 10)];
        let cut = trim(&mut v, 2048, 512);
        assert_eq!((cut, v[0].role.as_str(), v[1].role.as_str(), v.len()), (2, "system", "user", 4));
        let mut one = vec![m("user", 100_000)];
        assert_eq!((trim(&mut one, 2048, 512), one.len()), (0, 1));
    }

    #[test]
    fn think_tags() {
        assert_eq!(split_think("<think>\nhm\n</think>\n\n4".into(), String::new()), ("4".into(), Some("hm".into())));
        assert_eq!(split_think("a <think> b".into(), String::new()), ("a <think> b".into(), None));
        assert_eq!(split_think("<think>unfinished".into(), String::new()), (String::new(), Some("unfinished".into())));
    }
}
