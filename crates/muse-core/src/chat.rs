//! Conversations and reply generation. Everything is stored locally; the only place a
//! conversation is ever sent is the inference engine the user selected.
use crate::{db::Db, error::*, events::Events, extensions::{self, Extensions, Offer}, perf::Live, runtime::*, settings::Settings, util::*};
use parking_lot::{Mutex, RwLock};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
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
    /// Tools used while writing this reply, in order.
    pub steps: Vec<Step>,
}

/// One use of a tool inside a reply.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    pub id: String,
    /// The name the model used.
    pub function: String,
    pub extension: String,
    pub title: String,
    pub args: String,
    /// The extension says this tool changes nothing.
    pub reads: bool,
    /// asking, running, done, failed, refused or stopped
    pub state: String,
    pub result: Option<String>,
    /// Where it happened in the text, in UTF-16 units as the interface counts.
    pub at: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Once,
    /// Also the next times in this conversation, until the app closes. Only for tools that read.
    Chat,
    No,
}

pub struct Chats {
    pub db: Arc<Db>,
    pub events: Events,
    pub settings: Arc<RwLock<Settings>>,
    pub live: Arc<Live>,
    active: Mutex<HashMap<String, CancellationToken>>,
    pub extensions: Arc<Extensions>,
    /// Steps that wait for the person, by step.
    asking: Mutex<HashMap<String, oneshot::Sender<Answer>>>,
    /// Reading tools allowed for the rest of a conversation.
    allowed: Mutex<HashSet<(String, String)>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Steps<'a> {
    conversation_id: &'a str,
    message_id: &'a str,
    steps: &'a [Step],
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
const MSG: &str = "id,conversation_id,seq,role,content,reasoning,images,model,stats,status,created_at,steps";

fn conv(r: &Row) -> rusqlite::Result<Conversation> {
    Ok(Conversation { id: r.get(0)?, title: r.get(1)?, model: r.get(2)?, params: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(), created_at: r.get(4)?, updated_at: r.get(5)?, snippet: None })
}
fn msg(r: &Row) -> rusqlite::Result<Message> {
    let j = |i| r.get::<_, Option<String>>(i);
    Ok(Message {
        id: r.get(0)?, conversation_id: r.get(1)?, seq: r.get(2)?, role: r.get(3)?, content: r.get(4)?, reasoning: r.get(5)?,
        images: j(6)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(), model: r.get(7)?,
        stats: j(8)?.and_then(|s| serde_json::from_str(&s).ok()), status: r.get(9)?, created_at: r.get(10)?,
        steps: j(11)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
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
    let cost = |m: &Msg| rough_tokens(&m.content) + m.calls.iter().map(|c| rough_tokens(&c.args) + 12).sum::<usize>() + m.images.iter().map(|i| if i.len() < 160_000 { 300 } else { 800 }).sum::<usize>();
    let start = usize::from(msgs.first().is_some_and(|m| m.role == "system"));
    let mut total: usize = msgs.iter().map(cost).sum();
    let mut cut = 0;
    // The newest question and all that was done to answer it stay.
    let keep = msgs.iter().rposition(|m| m.role == "user").unwrap_or(msgs.len().saturating_sub(1)).max(start);
    while total > budget && start + cut < keep {
        total -= cost(&msgs[start + cut]);
        cut += 1;
        // Never start with an answer to a question that is gone.
        while start + cut < keep && msgs[start + cut].role != "user" {
            total -= cost(&msgs[start + cut]);
            cut += 1;
        }
    }
    msgs.drain(start..start + cut);
    cut
}

impl Chats {
    pub fn new(db: Arc<Db>, events: Events, settings: Arc<RwLock<Settings>>, live: Arc<Live>, extensions: Arc<Extensions>) -> Result<Self> {
        db.lock().execute("UPDATE messages SET status='interrupted' WHERE status='streaming'", [])?;
        let c = Self { db, events, settings, live, active: Default::default(), extensions, asking: Default::default(), allowed: Default::default() };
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
                if !x.steps.is_empty() {
                    md += &format!("*Used {}*\n\n", x.steps.iter().map(|s| format!("{}: {} ({})", s.extension, s.title, s.state)).collect::<Vec<_>>().join(", "));
                }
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
        let mut load = LoadOptions::new(&s, c.params.context);
        let offers = self.extensions.offers();
        let tools: usize = offers.iter().map(extensions::tokens).sum();
        if tools > 0 && c.params.context.is_none() {
            // Tools need room next to the conversation. A length the person set is respected.
            load.context = load.context.max((tools as u32 + 6144).next_multiple_of(1024)).min(s.max_context.max(load.context));
        }
        if tools + 1500 > load.context as usize {
            return Err(Error::Invalid(format!("The extensions that are on need about {tools} tokens, but this conversation has room for {}. Turn one off, or raise the context length in the conversation settings.", load.context)));
        }
        let history = self.messages(conv)?;
        if history.last().map(|m| m.role.as_str()) != Some("user") {
            return Err(Error::Invalid("There is no message to answer.".into()));
        }
        let mut msgs: Vec<Msg> = vec![];
        if !c.params.system_prompt.trim().is_empty() {
            msgs.push(Msg { role: "system".into(), content: c.params.system_prompt.clone(), ..Default::default() });
        }
        msgs.extend(history.into_iter().flat_map(|m| replay(m, tools > 0)));
        let trimmed = trim(&mut msgs, load.context - tools as u32, c.params.max_tokens.unwrap_or(1024));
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
        let req = ChatRequest { model: split_ref(model)?.1.into(), messages: msgs, temperature: c.params.temperature, top_p: c.params.top_p, max_tokens: c.params.max_tokens, seed: None, load, tools: offers.iter().map(Offer::definition).collect() };
        let (me, model, first) = (self.clone(), model.to_string(), m.clone());
        tokio::spawn(async move { me.run(rt, req, offers, model, first, token, trimmed).await });
        Ok(m)
    }

    #[allow(clippy::too_many_arguments)]
    async fn run(&self, rt: Arc<dyn Runtime>, mut req: ChatRequest, offers: Vec<Offer>, model: String, mut m: Message, token: CancellationToken, trimmed: usize) {
        let state = |st: &str, detail: Option<String>| self.events.emit("model:state", &ModelState { model: &model, state: st, detail });
        state("loading", None);
        self.live.begin();
        let mut out = Buffer { text: String::new(), reasoning: String::new(), sent: (0, 0), at: Instant::now(), saved: Instant::now() };
        let (conv, id) = (m.conversation_id.clone(), m.id.clone());
        let mut total: Option<ChatStats> = None;
        let mut round = 0;
        let result = loop {
            // Also between rounds: the engine may have unloaded the model while a question was open.
            let load_ms = match rt.load(&req.model, &req.load, &token).await {
                Err(e) => break Err(e),
                Ok(ms) => ms,
            };
            state("generating", None);
            let (from, mut calls) = (out.text.len(), vec![]);
            let r = {
                let mut reading = false;
                let mut on = |c: Chunk| {
                    if let Chunk::Reading(p) = c {
                        reading = p < 1.0;
                        return state("generating", reading.then(|| format!("Reading, {:.0}%", p * 100.0)));
                    }
                    if std::mem::take(&mut reading) {
                        state("generating", None);
                    }
                    self.live.token();
                    match c {
                        Chunk::Text(t) => out.text += &t,
                        Chunk::Reasoning(t) => out.reasoning += &t,
                        Chunk::Call(c) => calls.push(c),
                        Chunk::Reading(_) => {}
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
                rt.chat(&req, &mut on, &token).await
            };
            match r {
                Err(Error::Http { detail, .. }) if !req.tools.is_empty() && detail.contains("does not support tools") => break Err(Error::Invalid("This model cannot use extensions. Turn them off, or choose another model.".into())),
                Err(e) => break Err(e),
                Ok(mut s) => {
                    s.load_ms = load_ms.or(s.load_ms);
                    total = Some(match total.take() {
                        Some(t) => join_stats(t, s),
                        None => s,
                    });
                }
            }
            if calls.is_empty() {
                break Ok(total.take().unwrap_or_default());
            }
            let said = out.text[from..].to_string();
            if !out.text.is_empty() && !out.text.ends_with('\n') {
                out.text += "\n\n";
            }
            out.flush(&self.events, &conv, &id);
            req.messages.push(Msg { role: "assistant".into(), content: said, calls: calls.clone(), ..Default::default() });
            // Waiting for a person or a program is not generating.
            self.live.end();
            let mut stopped = false;
            for c in calls {
                let at = out.text.encode_utf16().count();
                let r = self.use_tool(&mut m, &offers, &c, at, req.load.context, &token).await;
                stopped |= r.is_err();
                req.messages.push(Msg { role: "tool".into(), content: r.unwrap_or_default(), answers: Some(c), ..Default::default() });
                if stopped {
                    break;
                }
            }
            self.live.begin();
            if stopped {
                break Err(Error::Cancelled);
            }
            round += 1;
            if round == ROUNDS {
                req.tools.clear(); // now it has to answer with what it has
            }
            trim(&mut req.messages, req.load.context.saturating_sub(offers.iter().map(extensions::tokens).sum::<usize>() as u32), req.max_tokens.unwrap_or(1024));
        };
        self.live.end();
        out.flush(&self.events, &m.conversation_id, &m.id);
        let (status, err) = match &result {
            Ok(_) => ("done".to_string(), None),
            Err(Error::Cancelled) => ("stopped".into(), None),
            Err(e) => (format!("error: {e}"), Some(e.to_string())),
        };
        m.status = status;
        let before = out.text.encode_utf16().count();
        (m.content, m.reasoning) = split_think(out.text, out.reasoning);
        let moved = before - m.content.encode_utf16().count();
        m.steps.iter_mut().for_each(|s| s.at = s.at.saturating_sub(moved));
        if !m.steps.is_empty() {
            m.content.truncate(m.content.trim_end().len()); // the gap left for a tool at the end
        }
        m.stats = result.ok().map(|mut s| {
            s.trimmed = trimmed;
            s
        });
        if let Err(e) = self.db.lock().execute(
            "UPDATE messages SET content=?2, reasoning=?3, stats=?4, status=?5, steps=?6 WHERE id=?1",
            params![m.id, m.content, m.reasoning, m.stats.as_ref().and_then(|s| serde_json::to_string(s).ok()), m.status, steps_json(&m.steps)],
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

    // ---- tools -----------------------------------------------------------------

    /// The person's answer to a question about a tool.
    pub fn answer(&self, step: &str, a: Answer) -> Result<()> {
        let tx = self.asking.lock().remove(step).ok_or_else(|| Error::NotFound("This question is no longer open.".into()))?;
        let _ = tx.send(a);
        Ok(())
    }

    fn show_steps(&self, m: &Message) {
        self.events.emit("chat:steps", &Steps { conversation_id: &m.conversation_id, message_id: &m.id, steps: &m.steps });
        if let Err(e) = self.db.lock().execute("UPDATE messages SET steps=?2 WHERE id=?1", params![m.id, steps_json(&m.steps)]) {
            tracing::error!("could not save a step: {e}");
        }
    }

    /// Ask, then run one tool. Gives what the model is told; an error only when the reply was stopped.
    async fn use_tool(&self, m: &mut Message, offers: &[Offer], c: &Call, at: usize, context: u32, token: &CancellationToken) -> Result<String> {
        let args = if c.args.trim().is_empty() { Ok(serde_json::json!({})) } else { serde_json::from_str::<serde_json::Value>(&c.args) };
        let offer = offers.iter().find(|o| o.function == c.name);
        let i = m.steps.len();
        m.steps.push(Step {
            // Never the engine's id: that is text from a model and could repeat.
            id: new_id(),
            function: c.name.clone(),
            extension: offer.map(|o| o.extension_name.clone()).unwrap_or_default(),
            title: offer.map(|o| o.tool.title.clone().unwrap_or_else(|| o.tool.name.replace(['_', '-'], " "))).unwrap_or_else(|| c.name.clone()),
            args: args.as_ref().ok().and_then(|a| serde_json::to_string_pretty(a).ok()).unwrap_or_else(|| c.args.clone()),
            reads: offer.is_some_and(|o| o.tool.reads),
            state: "asking".into(),
            result: None,
            at,
        });
        let (offer, args) = match (offer, args) {
            (Some(o), Ok(a)) if a.is_object() => (o, a),
            (o, _) => {
                let why = if o.is_none() { "There is no tool with this name." } else { "The arguments are not valid JSON." };
                (m.steps[i].state, m.steps[i].result) = ("failed".into(), Some(why.into()));
                self.show_steps(m);
                return Ok(format!("Error: {why}"));
            }
        };
        let key = (m.conversation_id.clone(), format!("{}/{}", offer.extension, offer.tool.name));
        let allowed = offer.tool.reads && self.allowed.lock().contains(&key);
        if !allowed {
            let (tx, rx) = oneshot::channel();
            let id = m.steps[i].id.clone();
            self.asking.lock().insert(id.clone(), tx);
            self.show_steps(m);
            let a = tokio::select! { _ = token.cancelled() => None, a = rx => a.ok() };
            self.asking.lock().remove(&id);
            match a {
                Some(Answer::Once) => {}
                Some(Answer::Chat) if offer.tool.reads => {
                    self.allowed.lock().insert(key);
                }
                Some(_) => {
                    m.steps[i].state = "refused".into();
                    self.show_steps(m);
                    return Ok("The user did not allow this. Do not try it again; answer without it or ask the user.".into());
                }
                None => {
                    m.steps[i].state = "stopped".into();
                    self.show_steps(m);
                    return Err(Error::Cancelled);
                }
            }
        }
        m.steps[i].state = "running".into();
        self.show_steps(m);
        let r = self.extensions.call(offer, args, token).await;
        let (state, text) = match r {
            Ok((t, bad)) => (if bad { "failed" } else { "done" }, if t.trim().is_empty() { "Done, with nothing to report.".into() } else { t }),
            Err(Error::Cancelled) => {
                m.steps[i].state = "stopped".into();
                self.show_steps(m);
                return Err(Error::Cancelled);
            }
            Err(e) => ("failed", e.to_string()),
        };
        // Roughly a third of the conversation's room at most, so one long page cannot push out the rest.
        let text = shorten(text, context.max(2000) as usize);
        m.steps[i].state = state.into();
        m.steps[i].result = Some(text.clone());
        self.show_steps(m);
        Ok(if state == "failed" { format!("Error: {text}") } else { text })
    }
}

/// After this many rounds of tools a reply has to end.
const ROUNDS: usize = 15;

fn steps_json(s: &[Step]) -> Option<String> {
    (!s.is_empty()).then(|| serde_json::to_string(s).ok()).flatten()
}
fn shorten(t: String, max: usize) -> String {
    let n = t.chars().count();
    if n <= max { t } else { format!("{}\n[cut here, {} more characters]", t.chars().take(max).collect::<String>(), n - max) }
}
fn join_stats(a: ChatStats, b: ChatStats) -> ChatStats {
    let add = |x: Option<f64>, y: Option<f64>| x.zip(y).map(|(x, y)| x + y).or(x).or(y);
    let (output_tokens, output_ms) = (Some(a.output_tokens.unwrap_or(0) + b.output_tokens.unwrap_or(0)).filter(|n| *n > 0), add(a.output_ms, b.output_ms));
    ChatStats {
        load_ms: add(a.load_ms, b.load_ms),
        ttft_ms: a.ttft_ms,
        prompt_ms: add(a.prompt_ms, b.prompt_ms),
        output_tokens,
        output_ms,
        tokens_per_second: output_tokens.zip(output_ms).filter(|(_, ms)| *ms > 0.0).map(|(n, ms)| n as f64 / ms * 1000.0).or(b.tokens_per_second),
        engine_timed: a.engine_timed && b.engine_timed,
        ..b
    }
}

/// A stored message as the engine needs it: text, tool requests and their results in order.
fn replay(m: Message, tools: bool) -> Vec<Msg> {
    let plain = |content: &str| Msg { role: m.role.clone(), content: content.trim_end().into(), ..Default::default() };
    if m.steps.is_empty() || !tools {
        return if m.content.is_empty() && m.images.is_empty() { vec![] } else { vec![Msg { role: m.role, content: m.content, images: m.images, ..Default::default() }] };
    }
    let text: Vec<u16> = m.content.encode_utf16().collect();
    let cut = |a: usize, b: usize| String::from_utf16_lossy(&text[a.min(text.len())..b.min(text.len())]);
    let (mut out, mut from) = (vec![], 0);
    for group in m.steps.chunk_by(|a, b| a.at == b.at) {
        let at = group[0].at.max(from);
        let calls: Vec<Call> = group.iter().map(|s| Call { id: s.id.clone(), name: s.function.clone(), args: if serde_json::from_str::<serde_json::Value>(&s.args).is_ok() { s.args.clone() } else { "{}".into() } }).collect();
        out.push(Msg { calls: calls.clone(), ..plain(&cut(from, at)) });
        out.extend(group.iter().zip(calls).map(|(s, c)| Msg { role: "tool".into(), content: s.result.clone().unwrap_or_else(|| "The user did not allow this, or it was stopped.".into()), answers: Some(c), ..Default::default() }));
        from = at;
    }
    let rest = cut(from, text.len());
    if !rest.trim().is_empty() {
        out.push(plain(&rest));
    }
    out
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

    fn none() -> Arc<Extensions> {
        Arc::new(Extensions::new(Arc::new(Db::open_in_memory().unwrap()), crate::net::Net::new(false).unwrap(), Events(Arc::new(NullSink)), "no-extensions".into()))
    }
    fn chats() -> Arc<Chats> {
        Arc::new(Chats::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default(), none()).unwrap())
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
        let open = || Chats::new(Arc::new(Db::open(&p).unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default(), none()).unwrap();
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
        let mk = |s: &Arc<RwLock<Settings>>| Chats::new(db.clone(), Events(Arc::new(NullSink)), s.clone(), Default::default(), none()).unwrap();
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
        let m = |r: &str, n: usize| Msg { role: r.into(), content: "word ".repeat(n), ..Default::default() };
        let mut v = vec![m("system", 5), m("user", 600), m("assistant", 600), m("user", 600), m("assistant", 50), m("user", 10)];
        let cut = trim(&mut v, 2048, 512);
        assert_eq!((cut, v[0].role.as_str(), v[1].role.as_str(), v.len()), (2, "system", "user", 4));
        let mut one = vec![m("user", 100_000)];
        assert_eq!((trim(&mut one, 2048, 512), one.len()), (0, 1));
    }

    #[test]
    fn replays_tools_in_order() {
        let s = |f: &str, at: usize, r: Option<&str>| Step { id: f.into(), function: f.into(), args: "{}".into(), at, result: r.map(Into::into), ..Default::default() };
        // The emoji counts as two units, as in the interface.
        let m = Message { role: "assistant".into(), content: "😀 look\n\nFound it.".into(), steps: vec![s("a", 9, Some("1")), s("b", 9, None), s("c", 9 + 9, Some("3"))], ..Default::default() };
        let r = replay(m.clone(), true);
        let show: Vec<_> = r.iter().map(|m| (m.role.as_str(), m.content.as_str(), m.calls.len())).collect();
        assert_eq!(show, [("assistant", "😀 look", 2), ("tool", "1", 0), ("tool", "The user did not allow this, or it was stopped.", 0), ("assistant", "Found it.", 1), ("tool", "3", 0)]);
        assert_eq!(replay(m, false).len(), 1);
        // Trimming never leaves a result without its question.
        let mut v = vec![Msg { role: "user".into(), content: "word ".repeat(900), ..Default::default() }];
        v.extend(r);
        v.push(Msg { role: "user".into(), content: "and now".into(), ..Default::default() });
        trim(&mut v, 1024, 256);
        assert_eq!((v.len(), v[0].content.as_str()), (1, "and now"));
    }

    /// Asks for one tool per round until the script is used up, then answers.
    struct Script {
        rounds: Mutex<Vec<(&'static str, &'static str)>>,
        seen: Mutex<Vec<ChatRequest>>,
    }
    #[async_trait::async_trait]
    impl Runtime for Script {
        fn id(&self) -> &str {
            "script"
        }
        async fn status(&self) -> RuntimeStatus {
            Default::default()
        }
        async fn models(&self) -> Result<Vec<LocalModel>> {
            Ok(vec![])
        }
        async fn loaded(&self) -> Result<Vec<LoadedModel>> {
            Ok(vec![])
        }
        async fn load(&self, _: &str, _: &LoadOptions, _: &CancellationToken) -> Result<Option<f64>> {
            Ok(None)
        }
        async fn unload(&self, _: &str) -> Result<()> {
            Ok(())
        }
        async fn chat(&self, r: &ChatRequest, on: OnChunk<'_>, _: &CancellationToken) -> Result<ChatStats> {
            self.seen.lock().push(r.clone());
            let next = self.rounds.lock().pop();
            on(Chunk::Text(if next.is_some() { "Let me look." } else { "All done." }.into()));
            if let Some((tool, args)) = next {
                let name = r.tools.iter().filter_map(|t| t["function"]["name"].as_str()).find(|n| n.ends_with(tool)).unwrap_or(tool);
                on(Chunk::Call(Call { id: "same-id".into(), name: name.into(), args: args.into() }));
            }
            Ok(ChatStats { output_tokens: Some(10), output_ms: Some(100.0), ..Default::default() })
        }
    }

    #[tokio::test]
    async fn asks_before_every_tool() {
        let d = tempfile::tempdir().unwrap();
        let x = Arc::new(Extensions::new(Arc::new(Db::open_in_memory().unwrap()), crate::net::Net::new(false).unwrap(), Events(Arc::new(NullSink)), d.path().join("x")));
        let t = serde_json::json!({"command": "node", "args": [concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-extension.mjs"), "ok"], "env": {"FAKE_KEY": "k"}}).to_string();
        let shown: Vec<String> = x.read_custom(&t).unwrap().into_iter().map(|c| c.command).collect();
        x.add_custom(&t, &shown).await.unwrap();
        let c = Arc::new(Chats::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default(), x.clone()).unwrap());
        let conv = c.create(Some("script:m".into()), Default::default()).unwrap().id;
        // Answers questions in order and counts them. An empty list stops the reply instead.
        let play = |rounds: Vec<(&'static str, &'static str)>, mut answers: Vec<Answer>| {
            let (c, conv) = (c.clone(), conv.clone());
            async move {
                let rt = Arc::new(Script { rounds: Mutex::new(rounds.into_iter().rev().collect()), seen: Default::default() });
                c.add_user(&conv, "Go", vec![]).unwrap();
                let id = c.generate(&conv, rt.clone(), "script:m").unwrap().id;
                let mut asked = 0;
                while c.is_active(&conv) {
                    let open = c.asking.lock().keys().next().cloned();
                    if let Some(s) = open {
                        asked += 1;
                        if answers.is_empty() { c.stop(&conv) } else { c.answer(&s, answers.remove(0)).unwrap() }
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                let m = c.messages(&conv).unwrap().into_iter().find(|m| m.id == id).unwrap();
                let seen = rt.seen.lock().clone();
                (m, asked, seen)
            }
        };
        let states = |m: &Message| m.steps.iter().map(|s| s.state.clone()).collect::<Vec<_>>();
        let last = |r: &[ChatRequest]| r.last().unwrap().messages.last().unwrap().content.clone();

        let (m, asked, seen) = play(vec![("echo", r#"{"text":"hi"}"#)], vec![Answer::Once]).await;
        assert_eq!((m.status.as_str(), asked, m.content.as_str()), ("done", 1, "Let me look.\n\nAll done."));
        assert_eq!((states(&m), m.steps[0].result.as_deref(), m.steps[0].at), (vec!["done".to_string()], Some("hi k"), 14));
        assert_eq!((last(&seen), seen[0].tools.len(), m.stats.unwrap().output_tokens), ("hi k".into(), 4, Some(20)));
        // "Once" really is once; "Chat" holds for a reading tool, but never for one that changes things.
        let (m, asked, _) = play(vec![("echo", "{}"), ("echo", "{}"), ("fail", "{}"), ("fail", "{}")], vec![Answer::Chat, Answer::Once, Answer::Once]).await;
        assert_eq!((asked, states(&m)), (3, ["done", "done", "failed", "failed"].map(String::from).to_vec()));
        let (m, asked, seen) = play(vec![("fail", "{}")], vec![Answer::No]).await;
        assert_eq!((asked, states(&m), m.status.as_str()), (1, vec!["refused".to_string()], "done"));
        assert!(last(&seen).contains("did not allow"));
        // For a tool that changes things, "Chat" counts as no.
        assert_eq!(states(&play(vec![("fail", "{}")], vec![Answer::Chat]).await.0), ["refused"]);
        let (m, _, _) = play(vec![("crash", "{}")], vec![]).await;
        assert_eq!((m.status.as_str(), states(&m)), ("stopped", vec!["stopped".to_string()]));
        // Made-up tools and broken arguments never reach a question.
        let (m, asked, _) = play(vec![("rm_rf", "{}"), ("echo", "{oops"), ("echo", "[1]")], vec![]).await;
        assert_eq!((asked, states(&m)), (0, vec!["failed".to_string(); 3]));
        // A model that never stops asking is made to answer.
        let (m, _, seen) = play(vec![("echo", "{}"); ROUNDS], vec![]).await;
        assert_eq!((m.steps.len(), seen.last().unwrap().tools.len(), m.status.as_str()), (ROUNDS, 0, "done"));
        // Off means the model is not even told about it.
        x.set_enabled(&x.list().last().unwrap().id, false).await.unwrap();
        assert!(play(vec![], vec![]).await.2[0].tools.is_empty());
        x.kill_now();
    }

    #[test]
    fn think_tags() {
        assert_eq!(split_think("<think>\nhm\n</think>\n\n4".into(), String::new()), ("4".into(), Some("hm".into())));
        assert_eq!(split_think("a <think> b".into(), String::new()), ("a <think> b".into(), None));
        assert_eq!(split_think("<think>unfinished".into(), String::new()), (String::new(), Some("unfinished".into())));
    }
}
