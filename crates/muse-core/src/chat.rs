// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{pc, skills::Skills, db::Db, memory::Memories, web::{self, Source, Web}, maker, documents::{self, Document, DocumentInfo}, error::*, events::Events, extensions::{self, Extensions, Offer}, perf::Live, runtime::*, settings::Settings, util::*, workspaces::{self, Change, Workspace, Workspaces}};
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
    pub thinking: Option<String>,
    pub plain: bool,
    pub pc: bool,
}

impl ChatParams {
    pub fn validate(mut self, max_context: u32) -> Self {
        self.system_prompt = self.system_prompt.chars().take(32_000).collect();
        self.temperature = self.temperature.filter(|t| t.is_finite()).map(|t| t.clamp(0.0, 2.0));
        self.top_p = self.top_p.filter(|t| t.is_finite()).map(|t| t.clamp(0.01, 1.0));
        self.max_tokens = self.max_tokens.filter(|m| *m > 0).map(|m| m.min(131_072));
        self.context = self.context.map(|c| c.clamp(512, max_context));
        self.thinking = self.thinking.filter(|t| matches!(t.as_str(), "none" | "quick" | "short" | "full"));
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
    pub snippet: Option<String>,
    pub workspace: Option<String>,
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
    pub status: String,
    pub created_at: String,
    pub steps: Vec<Step>,
    pub documents: Vec<DocumentInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    pub id: String,
    pub function: String,
    pub extension: String,
    pub title: String,
    pub args: String,
    pub reads: bool,
    pub state: String,
    pub result: Option<String>,
    pub at: usize,
    pub change: Option<Change>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    Once,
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
    asking: Mutex<HashMap<String, oneshot::Sender<Answer>>>,
    allowed: Mutex<HashSet<(String, String)>>,
    skills: Arc<Skills>,
    workspaces: Arc<Workspaces>,
    pub memories: Arc<Memories>,
    web: Web,
    desk: std::sync::OnceLock<Arc<dyn pc::Desk>>,
}

struct Drive {
    desk: Option<Arc<dyn pc::Desk>>,
    started: bool,
    task: bool,
    making: bool,
    seen: Option<pc::Look>,
    pictures: bool,
    fresh: Option<String>,
    direct: bool,
    small: bool,
    left: u32,
    acted: bool,
    token: CancellationToken,
    past: Vec<(String, bool)>,
}
impl Drive {
    fn stuck(&self) -> bool {
        let n = self.past.len();
        let same = n >= 3 && self.past[n - 3..].iter().all(|p| p.0 == self.past[n - 1].0 && !p.0.starts_with("Scroll"));
        same || (n >= 4 && self.past[n - 4..].iter().all(|p| !p.1))
    }
}
impl Drop for Drive {
    fn drop(&mut self) {
        if let Some(d) = self.desk.as_ref().filter(|_| self.started) {
            d.end(if self.token.is_cancelled() { pc::End::Stopped } else if self.acted { pc::End::Done } else { pc::End::Looked });
        }
    }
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
    pub state: &'a str,
    pub detail: Option<String>,
}

const CONV: &str = "id,title,model,params,created_at,updated_at,workspace";
const MSG: &str = "id,conversation_id,seq,role,content,reasoning,images,model,stats,status,created_at,steps,documents";

fn conv(r: &Row) -> rusqlite::Result<Conversation> {
    Ok(Conversation { id: r.get(0)?, title: r.get(1)?, model: r.get(2)?, params: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(), created_at: r.get(4)?, updated_at: r.get(5)?, snippet: None, workspace: r.get(6)? })
}
fn msg(r: &Row) -> rusqlite::Result<Message> {
    let j = |i| r.get::<_, Option<String>>(i);
    Ok(Message {
        id: r.get(0)?, conversation_id: r.get(1)?, seq: r.get(2)?, role: r.get(3)?, content: r.get(4)?, reasoning: r.get(5)?,
        images: j(6)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(), model: r.get(7)?,
        stats: j(8)?.and_then(|s| serde_json::from_str(&s).ok()), status: r.get(9)?, created_at: r.get(10)?,
        steps: j(11)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default(),
        documents: j(12)?.and_then(|s| serde_json::from_str::<Vec<Document>>(&s).ok()).unwrap_or_default().iter().map(DocumentInfo::from).collect(),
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

pub fn rough_tokens(s: &str) -> usize {
    let (mut ascii, mut other) = (0, 0);
    s.chars().for_each(|c| if c.is_ascii() { ascii += 1 } else { other += 1 });
    ascii / 3 + other + 4
}

const MAX_IMAGES: usize = 12;
const DOCUMENT_ROOM: u32 = 16384;

pub fn trim(msgs: &mut Vec<Msg>, context: u32, reserve: u32) -> usize {
    let budget = (context.saturating_sub(reserve.min(context / 2)).saturating_sub(64)) as usize;
    let cost = |m: &Msg| rough_tokens(&m.content) + m.calls.iter().map(|c| rough_tokens(&c.args) + 12).sum::<usize>() + m.images.iter().map(|i| if i.len() < 160_000 { 300 } else { 800 }).sum::<usize>();
    let start = usize::from(msgs.first().is_some_and(|m| m.role == "system"));
    let mut total: usize = msgs.iter().map(cost).sum();
    let mut cut = 0;
    let keep = msgs.iter().rposition(|m| m.role == "user").unwrap_or(msgs.len().saturating_sub(1)).max(start);
    while total > budget && start + cut < keep {
        total -= cost(&msgs[start + cut]);
        cut += 1;
        while start + cut < keep && msgs[start + cut].role != "user" {
            total -= cost(&msgs[start + cut]);
            cut += 1;
        }
    }
    msgs.drain(start..start + cut);
    cut
}

impl Chats {
    pub fn new(db: Arc<Db>, events: Events, settings: Arc<RwLock<Settings>>, live: Arc<Live>, extensions: Arc<Extensions>, skills: Arc<Skills>, workspaces: Arc<Workspaces>, web: Web) -> Result<Self> {
        db.lock().execute("UPDATE messages SET status='interrupted' WHERE status='streaming'", [])?;
        let memories = Arc::new(Memories::new(db.clone(), events.clone()));
        let c = Self { db, events, settings, live, active: Default::default(), extensions, asking: Default::default(), allowed: Default::default(), skills, workspaces, memories, web, desk: Default::default() };
        c.forget_temporary()?;
        Ok(c)
    }

    pub fn set_desk(&self, d: Arc<dyn pc::Desk>) {
        let _ = self.desk.set(d);
    }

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
                x.snippet = r.get::<_, Option<String>>(7)?.map(|t| snippet(&t, q));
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
        self.create_in(None, model, p)
    }
    pub fn create_in(&self, workspace: Option<String>, model: Option<String>, p: ChatParams) -> Result<Conversation> {
        let own = workspace.as_deref().map(|w| self.workspaces.get(w)).transpose()?.and_then(|w| w.model);
        let (id, now) = (new_id(), now_iso());
        let s = self.settings.read().clone();
        self.db.lock().execute(
            "INSERT INTO conversations(id,title,model,params,created_at,updated_at,workspace) VALUES(?1,'New conversation',?2,?3,?4,?4,?5)",
            params![id, model.or(own).or(s.default_model), serde_json::to_string(&p.validate(s.max_context))?, now, workspace],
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

    pub fn delete_older(&self, days: u32) -> Result<usize> {
        if days == 0 {
            return Ok(0);
        }
        let limit = (chrono::Utc::now() - chrono::Duration::days(days as i64)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let old: Vec<String> = {
            let c = self.db.lock();
            let mut q = c.prepare("SELECT id FROM conversations WHERE updated_at < ?1")?;
            let r = q.query_map([limit], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            r
        };
        for id in old.iter().filter(|i| !self.is_active(i)) {
            self.delete(id)?;
        }
        Ok(old.len())
    }
    pub fn delete_all(&self) -> Result<usize> {
        self.stop_all();
        let c = self.db.lock();
        let n = c.execute("DELETE FROM conversations", [])?;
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
            "json" => Ok(serde_json::to_string_pretty(&serde_json::json!({"app": "Fluffin", "exportedAt": now_iso(), "conversations": js}))?),
            "markdown" => Ok(md),
            _ => Err(Error::Invalid("Unknown export format.".into())),
        }
    }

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
        self.add_user_with(conv, content, images, vec![])
    }
    pub fn add_user_with(&self, conv: &str, content: &str, images: Vec<String>, docs: Vec<Document>) -> Result<Message> {
        if self.is_active(conv) {
            return Err(Error::Invalid("Wait for the current reply, or stop it first.".into()));
        }
        documents::check(&docs)?;
        if content.trim().is_empty() && images.is_empty() && docs.is_empty() {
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
        let mut m = self.insert(conv, "user", content, &images, None, "done")?;
        if !docs.is_empty() {
            self.db.lock().execute("UPDATE messages SET documents=?2 WHERE id=?1", params![m.id, serde_json::to_string(&docs)?])?;
            m.documents = docs.iter().map(DocumentInfo::from).collect();
        }
        if m.seq == 1 && c.title == "New conversation" {
            self.update(conv, Some(title_from(if content.trim().is_empty() { docs.first().map_or("", |d| d.name.as_str()) } else { content })), None, None)?;
        }
        Ok(m)
    }

    fn documents(&self, conv: &str) -> Result<Vec<Document>> {
        let c = self.db.lock();
        let mut q = c.prepare("SELECT documents FROM messages WHERE conversation_id=?1 AND documents IS NOT NULL ORDER BY seq")?;
        let rows = q.query_map([conv], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.iter().filter_map(|s| serde_json::from_str::<Vec<Document>>(s).ok()).flatten().collect())
    }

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

    fn system(&self, place: &str, p: &ChatParams, skills: &str, memory: bool) -> String {
        let own = Some(self.settings.read().instructions.clone()).filter(|i| !i.trim().is_empty()).map(|i| format!("The user's own instructions for every conversation:\n{i}")).unwrap_or_default();
        let known = if memory { self.memories.prompt() } else { String::new() };
        [place.trim(), own.as_str(), p.system_prompt.trim(), skills.trim(), known.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n")
    }
    pub fn searched(&self, conv: &str) -> Result<Option<String>> {
        let all = self.messages(conv)?;
        Ok(all.last().and_then(|m| m.steps.iter().find(|s| s.function == web::FUNCTION)).map(|s| s.args.clone()).filter(|_| self.settings.read().web_search))
    }

    pub async fn warm(&self, conv: &str, rt: Arc<dyn Runtime>, model: &str) -> Result<()> {
        let c = self.get(conv)?;
        let s = self.settings.read().clone();
        let load = LoadOptions::new(&s, c.params.context);
        let system = self.system("", &c.params, "", s.memory);
        let load = if s.use_pc && c.params.context.is_none() { LoadOptions { context: load.context.max(PC_ROOM).min(s.max_context.max(load.context)), ..load } } else { load };
        let msgs = [("system", system.as_str()), ("user", "Hi")].into_iter().filter(|m| !m.1.is_empty()).map(|(r, t)| Msg { role: r.into(), content: t.into(), ..Default::default() }).collect();
        let req = ChatRequest { model: split_ref(model)?.1.into(), messages: msgs, max_tokens: Some(1), thinking: c.params.thinking.unwrap_or(s.thinking), load, ..Default::default() };
        rt.load(&req.model, &req.load, &CancellationToken::new()).await?;
        if let Err(e) = rt.chat(&req, &mut |_| {}, &CancellationToken::new()).await {
            tracing::warn!("the first words were not prepared: {e}");
        }
        Ok(())
    }

    pub fn generate(self: &Arc<Self>, conv: &str, rt: Arc<dyn Runtime>, model: &str, web: Option<String>) -> Result<Message> {
        let c = self.get(conv)?;
        let s = self.settings.read().clone();
        let mut load = LoadOptions::new(&s, c.params.context);
        let plain = c.params.plain;
        let space = c.workspace.as_deref().filter(|_| !plain).map(|w| self.workspaces.get(w)).transpose()?;
        if let Some(w) = space.as_ref().filter(|w| w.missing) {
            return Err(Error::NotFound(format!("The folder of this workspace is not there: {}. Put it back, or choose another folder for the workspace.", w.folder)));
        }
        let mut offers = if plain { vec![] } else { self.extensions.offers() };
        let history = self.messages(conv)?;
        let recent: Vec<&Message> = history.iter().rev().take(3).collect();
        let lately = |f: &dyn Fn(&str) -> bool, tool: &dyn Fn(&Step) -> bool| recent.iter().any(|m| if m.role == "user" { f(&m.content) } else { m.steps.iter().any(tool) });
        let files = s.use_pc && lately(&maker::wants_files, &|x| x.extension == maker::NAME);
        let own = space.is_none() && files;
        let space = if own { Some(maker::bench()?) } else { space };
        let mut place = space.as_ref().filter(|_| !own).map(|w| w.prompt()).unwrap_or_default();
        if let Some(w) = space.as_ref().filter(|_| s.use_pc) {
            place = [place, maker::prompt(w, own)].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n");
        }
        let making = s.use_pc && space.is_some();
        offers.splice(0..0, space.iter().flat_map(|w| w.offers().into_iter().chain(if making { maker::offers(&w.name) } else { vec![] })));
        if s.use_pc && self.desk.get().is_some() && (c.params.pc || lately(&maker::wants_pc, &|x| x.extension == pc::NAME)) {
            offers.extend(pc::offers());
        }
        let hands = offers.iter().any(|o| o.extension == pc::ID);
        let skills = if plain { String::new() } else { self.skills.prompt() };
        let skill_tokens = if skills.is_empty() { 0 } else { rough_tokens(&skills) };
        let tools: usize = offers.iter().map(extensions::tokens).sum::<usize>() + skill_tokens;
        if tools > 0 && c.params.context.is_none() {
            load.context = load.context.max((tools as u32 + 6144).next_multiple_of(1024)).min(s.max_context.max(load.context));
        }
        if tools + 1500 > load.context as usize {
            return Err(Error::Invalid(format!("The extensions and skills that are on need about {tools} tokens, but this conversation has room for {}. Turn one off, or raise the context length in the conversation settings.", load.context)));
        }
        if s.use_pc && (plain || tools > 0) && c.params.context.is_none() {
            load.context = load.context.max(if making { MAKE_ROOM } else { PC_ROOM }).min(s.max_context.max(load.context));
        }
        let most = c.params.max_tokens.map(|m| if making { m.max(6000) } else if hands { m.max(700) } else { m });
        let docs = self.documents(conv)?;
        let reserve = most.unwrap_or(if making { 4096 } else { 1024 });
        if !docs.is_empty() && c.params.context.is_none() {
            let wanted = (documents::whole_cost(&docs) + tools + reserve as usize + 2048).min(DOCUMENT_ROOM as usize) as u32;
            load.context = load.context.max(wanted.next_multiple_of(1024)).min(s.max_context.max(load.context));
        }
        if history.last().map(|m| m.role.as_str()) != Some("user") {
            return Err(Error::Invalid("There is no message to answer.".into()));
        }
        let mut msgs: Vec<Msg> = vec![];
        let system = self.system(&place, &c.params, &skills, s.memory);
        let system = [system.as_str(), if hands { pc::PROMPT } else { "" }, if s.exact { EXACT } else { "" }].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n");
        if !system.is_empty() {
            msgs.push(Msg { role: "system".into(), content: system, ..Default::default() });
        }
        msgs.extend(history.into_iter().flat_map(|m| replay(m, !offers.is_empty())));
        let room = load.context - (tools - skill_tokens) as u32;
        let mut parts = None;
        if !docs.is_empty() {
            let free = room.saturating_sub(reserve.min(room / 2)).saturating_sub(64) as usize;
            let talk: usize = msgs.iter().map(|m| rough_tokens(&m.content)).sum();
            let last = msgs.iter_mut().rfind(|m| m.role == "user").ok_or_else(|| Error::Invalid("There is no message to answer.".into()))?;
            let shown = documents::show(&docs, &last.content, free.saturating_sub(talk).max(free / 2));
            last.content = format!("{}{}", shown.text, if last.content.trim().is_empty() { "What is this document about?" } else { &last.content });
            parts = (shown.used < shown.total).then_some((shown.used, shown.total));
        }
        let trimmed = trim(&mut msgs, room, reserve);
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
        let req = ChatRequest { model: split_ref(model)?.1.into(), messages: msgs, temperature: c.params.temperature, top_p: c.params.top_p, max_tokens: most, seed: None, thinking: c.params.thinking.clone().unwrap_or(s.thinking), load, tools: offers.iter().map(Offer::definition).collect() };
        let (me, model, first) = (self.clone(), model.to_string(), m.clone());
        tokio::spawn(async move { me.run(rt, req, offers, space, model, first, token, (trimmed, parts), web).await });
        Ok(m)
    }

    #[allow(clippy::too_many_arguments)]
    async fn run(&self, rt: Arc<dyn Runtime>, mut req: ChatRequest, offers: Vec<Offer>, space: Option<Workspace>, model: String, mut m: Message, token: CancellationToken, (trimmed, parts): (usize, Option<(usize, usize)>), web: Option<String>) {
        let state = |st: &str, detail: Option<String>| self.events.emit("model:state", &ModelState { model: &model, state: st, detail });
        if let Some(language) = web {
            state("generating", Some("Searching the web".into()));
            self.look_up(&mut m, &mut req, &language, &token).await;
        }
        state("loading", None);
        self.live.begin();
        let mut out = Buffer { text: String::new(), reasoning: String::new(), sent: (0, 0), at: Instant::now(), saved: Instant::now() };
        let (conv, id) = (m.conversation_id.clone(), m.id.clone());
        let mut total: Option<ChatStats> = None;
        let (mut round, mut nudges, mut last_push) = (0, 0, None);
        let mut drive = Drive { desk: self.desk.get().cloned(), started: false, task: false, making: false, seen: None, pictures: false, fresh: None, direct: false, small: false, left: 0, acted: false, token: token.clone(), past: vec![] };
        let hands = offers.iter().any(|o| o.extension == pc::ID);
        let rounds = if hands || offers.iter().any(|o| o.function == maker::RUN) { PC_ROUNDS } else { ROUNDS };
        let asked = self.messages(&conv).ok().and_then(|all| all.into_iter().rfind(|x| x.role == "user")).map(|x| x.content).unwrap_or_default();
        let direct = pc::direct(&asked).filter(|_| self.settings.read().use_pc && drive.desk.is_some());
        if let Some((tool, args)) = &direct {
            drive.direct = true;
            state("generating", None);
            let c = Call { id: new_id(), name: tool.to_string(), args: args.to_string(), ..Default::default() };
            let r = self.use_tool(&mut m, &pc::all_offers(), None, &c, 0, req.load.context, &token, &mut drive).await;
            out.text = match &r {
                Ok(t) => t.strip_prefix("Error: ").unwrap_or("Done.").into(),
                Err(_) => String::new(),
            };
            if r.is_err() {
                token.cancel();
            }
        } else if hands {
            drive.small = small(&*rt, &req.model).await;
        }
        let result = loop {
            if direct.is_some() {
                break if token.is_cancelled() { Err(Error::Cancelled) } else { Ok(ChatStats::default()) };
            }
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
                Err(Error::Http { detail, .. }) if !req.tools.is_empty() && detail.contains("does not support tools") => break Err(Error::Invalid(if hands || space.is_some() { "This model cannot use the PC or work with files. Choose another model." } else { "This model cannot use extensions. Turn them off, or choose another model." }.into())),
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
                let able = !req.tools.is_empty() && !token.is_cancelled() && (hands || offers.iter().any(|o| o.function == maker::RUN));
                let steps: Vec<_> = m.steps.iter().map(|s| (s.function.as_str(), s.state.as_str())).collect();
                if let Some(push) = able.then(|| maker::unfinished(&asked, &out.text[from..], &steps)).flatten() {
                    if !out.text.ends_with('\n') {
                        out.text += "\n\n";
                    }
                    if nudges < 3 && last_push != Some((push, steps.len())) {
                        (nudges, last_push) = (nudges + 1, Some((push, steps.len())));
                        req.messages.push(Msg { role: "assistant".into(), content: out.text[from..].trim().into(), ..Default::default() });
                        req.messages.push(Msg { role: "user".into(), content: push.into(), ..Default::default() });
                        continue;
                    }
                    if steps.is_empty() {
                        out.text += maker::NOTHING_DONE;
                    }
                }
                break Ok(total.take().unwrap_or_default());
            }
            let said = out.text[from..].to_string();
            if !out.text.is_empty() && !out.text.ends_with('\n') {
                out.text += "\n\n";
            }
            out.flush(&self.events, &conv, &id);
            req.messages.push(Msg { role: "assistant".into(), content: said, calls: calls.clone(), ..Default::default() });
            self.live.end();
            let mut stopped = false;
            if !drive.started && calls.iter().any(|c| c.name == pc::LOOK) {
                drive.pictures = sees(&*rt, &req.model).await;
            }
            for c in calls {
                if pc::is_tool(&c.name) {
                    for m in req.messages.iter_mut().filter(|m| m.answers.as_ref().is_some_and(|a| pc::is_tool(&a.name))) {
                        m.content = pc_line(&m.content);
                    }
                }
                let at = out.text.encode_utf16().count();
                let r = self.use_tool(&mut m, &offers, space.as_ref(), &c, at, req.load.context, &token, &mut drive).await;
                stopped |= r.is_err();
                let mut r = r.unwrap_or_default();
                if pc::is_tool(&c.name) {
                    drive.past.push((m.steps.last().map(|s| format!("{} {}", s.title, s.args)).unwrap_or_default(), !r.starts_with("Error: ")));
                    r += &pc::reminder(&asked);
                }
                req.messages.push(Msg { role: "tool".into(), content: r, answers: Some(c), ..Default::default() });
                if stopped {
                    break;
                }
            }
            self.live.begin();
            if stopped {
                break Err(Error::Cancelled);
            }
            if drive.stuck() {
                out.text += "I stopped, because I was doing the same thing again and again. Tell me the next step in other words, or choose a bigger model.";
                break Ok(total.take().unwrap_or_default());
            }
            if let Some(p) = drive.fresh.take() {
                req.messages.retain(|m| !(m.role == "user" && m.content == SCREEN));
                req.messages.push(Msg { role: "user".into(), content: SCREEN.into(), images: vec![p], ..Default::default() });
            }
            round += 1;
            if round == rounds {
                req.tools.clear();
            }
            trim(&mut req.messages, req.load.context.saturating_sub(offers.iter().map(extensions::tokens).sum::<usize>() as u32), req.max_tokens.unwrap_or(1024));
        };
        drop(drive);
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
            m.content.truncate(m.content.trim_end().len());
        }
        m.stats = result.ok().map(|mut s| {
            s.trimmed = trimmed;
            s.parts = parts;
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

    async fn look_up(&self, m: &mut Message, req: &mut ChatRequest, language: &str, token: &CancellationToken) {
        let Some(last) = req.messages.iter().rposition(|x| x.role == "user") else { return };
        let question = self.messages(&m.conversation_id).ok().and_then(|all| all.into_iter().rfind(|x| x.role == "user")).map(|x| x.content).unwrap_or_default();
        m.steps.push(Step { id: new_id(), function: web::FUNCTION.into(), title: format!("Search the web for “{}”", web::query(&question)), args: language.into(), reads: true, state: "running".into(), ..Default::default() });
        self.show_steps(m);
        let r = tokio::select! { _ = token.cancelled() => Err(Error::Cancelled), r = self.web.search(&question, language) => r };
        let step = m.steps.last_mut().expect("just added");
        let note = match r {
            Ok(found) => {
                step.state = "done".into();
                let t = web::show(&found, &chrono::Local::now().format("%-d %B %Y").to_string());
                step.sources = found;
                t
            }
            Err(e) => {
                step.state = if matches!(e, Error::Cancelled) { "stopped" } else { "failed" }.into();
                step.result = Some(e.to_string());
                "A web search for this did not work. Say so in one sentence, then answer from what you know.\n\n".into()
            }
        };
        req.messages[last].content.insert_str(0, &note);
        trim(&mut req.messages, req.load.context, req.max_tokens.unwrap_or(1024));
        self.show_steps(m);
    }

    async fn use_pc(&self, p: pc::Plan, drive: &mut Drive, token: &CancellationToken) -> Result<String> {
        let desk = drive.desk.clone().ok_or_else(|| Error::Invalid("The PC cannot be used here.".into()))?;
        if token.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if !drive.started {
            let t = token.clone();
            desk.begin(Arc::new(move || t.cancel()))?;
            drive.started = true;
        }
        let picture = drive.pictures && p.act == pc::Act::Look;
        let (d, act, stop) = (desk.clone(), p.act.clone(), token.clone());
        let direct = drive.direct;
        drive.acted |= p.act != pc::Act::Look;
        let mut work = tokio::task::spawn_blocking(move || {
            if !matches!(act, pc::Act::Open(_) | pc::Act::Tab(_)) && !d.step_aside() {
                stop.cancel();
            }
            if stop.is_cancelled() {
                return Err(Error::Cancelled);
            }
            d.act(&act, &|| stop.is_cancelled())?;
            if direct {
                return Ok(Ok(pc::Look::default()));
            }
            if act != pc::Act::Look {
                std::thread::sleep(Duration::from_millis(700));
            }
            Ok(d.look(picture))
        });
        let look = tokio::select! {
            _ = token.cancelled() => {
                let _ = tokio::time::timeout(Duration::from_secs(2), &mut work).await;
                return Err(Error::Cancelled);
            }
            r = &mut work => r.map_err(|e| Error::Runtime(e.to_string()))??
        };
        let done = if p.act == pc::Act::Look { "This is on the screen now.".to_string() } else { format!("Done: {}.", p.title) };
        match look {
            Ok(mut l) => {
                drive.fresh = l.picture.take();
                let t = format!("{done}\n{}", pc::show(&l));
                drive.seen = Some(l);
                Ok(t)
            }
            Err(e) if p.act == pc::Act::Look => Err(e),
            Err(e) => {
                drive.seen = None;
                Ok(format!("{done}\nThe screen after it could not be read: {e}"))
            }
        }
    }

    pub fn answer(&self, step: &str, a: Answer) -> Result<()> {
        let tx = self.asking.lock().remove(step).ok_or_else(|| Error::NotFound("This question is no longer open.".into()))?;
        let _ = tx.send(a);
        Ok(())
    }

    pub fn undo_change(&self, message: &str, step: &str) -> Result<Vec<Step>> {
        let gone = || Error::NotFound("This change can no longer be undone here.".into());
        let c = self.db.lock();
        let mut m = c.query_row(&format!("SELECT {MSG} FROM messages WHERE id=?1"), [message], msg).optional()?.ok_or_else(gone)?;
        drop(c);
        if self.is_active(&m.conversation_id) {
            return Err(Error::Invalid("Wait for the current reply, or stop it first.".into()));
        }
        let space = match self.get(&m.conversation_id)?.workspace {
            Some(w) => self.workspaces.get(&w)?,
            None => maker::bench()?,
        };
        let s = m.steps.iter_mut().find(|s| s.id == step && s.state == "done").ok_or_else(gone)?;
        let p = s.change.as_mut().filter(|p| !p.undone).ok_or_else(gone)?;
        space.undo(p)?;
        p.undone = true;
        s.result = Some(format!("Saved {}, but the user took this change back later.", p.path));
        self.db.lock().execute("UPDATE messages SET steps=?2 WHERE id=?1", params![m.id, steps_json(&m.steps)])?;
        Ok(m.steps)
    }

    fn show_steps(&self, m: &Message) {
        self.events.emit("chat:steps", &Steps { conversation_id: &m.conversation_id, message_id: &m.id, steps: &m.steps });
        if let Err(e) = self.db.lock().execute("UPDATE messages SET steps=?2 WHERE id=?1", params![m.id, steps_json(&m.steps)]) {
            tracing::error!("could not save a step: {e}");
        }
    }

    async fn use_tool(&self, m: &mut Message, offers: &[Offer], space: Option<&Workspace>, c: &Call, at: usize, context: u32, token: &CancellationToken, drive: &mut Drive) -> Result<String> {
        let args = if c.args.trim().is_empty() { Ok(serde_json::json!({})) } else { serde_json::from_str::<serde_json::Value>(&c.args) };
        let offer = offers.iter().find(|o| o.function == c.name);
        let i = m.steps.len();
        m.steps.push(Step {
            id: new_id(),
            function: c.name.clone(),
            extension: offer.map(|o| o.extension_name.clone()).unwrap_or_default(),
            title: offer.map(|o| o.tool.title.clone().unwrap_or_else(|| o.tool.name.replace(['_', '-'], " "))).unwrap_or_else(|| c.name.clone()),
            args: args.as_ref().ok().and_then(|a| serde_json::to_string_pretty(a).ok()).unwrap_or_else(|| c.args.clone()),
            reads: offer.is_some_and(|o| o.tool.reads),
            state: "asking".into(),
            result: None,
            at,
            ..Default::default()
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
        let space = space.filter(|_| offer.extension == workspaces::ID);
        let (mut run, mut show) = (None, None);
        if let Some(w) = space.filter(|_| !offer.tool.reads) {
            let planned = match offer.tool.name.as_str() {
                maker::RUN => maker::plan(w, &args).map(|r| {
                    m.steps[i].title = r.title.clone();
                    run = Some(r);
                }),
                maker::SHOW => maker::file_to_show(w, &args).map(|(title, file)| {
                    m.steps[i].title = title;
                    show = Some(file);
                }),
                t => w.plan(t, &args).map(|p| m.steps[i].change = Some(p)),
            };
            match planned {
                Ok(()) => {}
                Err(e) => {
                    (m.steps[i].state, m.steps[i].result) = ("failed".into(), Some(e.to_string()));
                    self.show_steps(m);
                    return Ok(format!("Error: {e}"));
                }
            }
        }
        if let Some(what) = space.filter(|_| run.is_none() && show.is_none()).and_then(|_| ["path", "text", "folder"].into_iter().find_map(|k| args.get(k)?.as_str())).filter(|w| !w.trim().is_empty()) {
            let word = match offer.tool.name.as_str() { "read_file" => "Read", "search_files" => "Search for", "list_files" => "List files in", _ => "Change" };
            m.steps[i].title = format!("{word} {}", what.trim().chars().take(120).collect::<String>());
        }
        let hands = offer.extension == pc::ID;
        let plan = if hands {
            match pc::plan(&offer.tool.name, &args, drive.seen.as_ref()) {
                Ok(p) => {
                    m.steps[i].title = p.title.clone();
                    Some(p)
                }
                Err(e) => {
                    (m.steps[i].state, m.steps[i].result) = ("failed".into(), Some(e.to_string()));
                    self.show_steps(m);
                    return Ok(format!("Error: {e}"));
                }
            }
        } else {
            None
        };
        let key = (m.conversation_id.clone(), format!("{}/{}", offer.extension, offer.tool.name));
        let allowed = match &plan {
            Some(p) => !p.careful && (drive.direct || (drive.task && drive.left > 0)),
            None if space.is_some() && !offer.tool.reads => drive.making && !run.as_ref().is_some_and(|r| r.careful),
            None => offer.tool.reads && (space.is_some() || self.allowed.lock().contains(&key)),
        };
        if !allowed {
            let (tx, rx) = oneshot::channel();
            let id = m.steps[i].id.clone();
            self.asking.lock().insert(id.clone(), tx);
            self.show_steps(m);
            let a = tokio::select! { _ = token.cancelled() => None, a = rx => a.ok() };
            self.asking.lock().remove(&id);
            match a {
                Some(Answer::Once) => {}
                Some(Answer::Chat) if hands => (drive.task, drive.left) = (true, if drive.small { 3 } else { 10 }),
                Some(Answer::Chat) if space.is_some() => drive.making = true,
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
        if hands {
            drive.left = drive.left.saturating_sub(1);
        }
        m.steps[i].state = "running".into();
        self.show_steps(m);
        let r = match (space, m.steps[i].change.as_ref()) {
            _ if plan.is_some() => self.use_pc(plan.expect("checked"), drive, token).await.map(|t| (t, false)),
            _ if run.is_some() => maker::run(run.expect("checked"), token).await,
            _ if show.is_some() => match drive.desk.clone() {
                Some(d) => {
                    let (file, t) = (show.expect("checked"), token.clone());
                    tokio::task::spawn_blocking(move || d.act(&pc::Act::Open(file), &|| t.is_cancelled())).await.map_err(|e| Error::Runtime(e.to_string())).and_then(|r| r).map(|_| ("It is open on the user's screen.".into(), false))
                }
                None => Err(Error::Invalid("Files can be opened only on Windows.".into())),
            },
            (Some(w), Some(p)) => w.apply(p).map(|_| (format!("Saved {}.", p.path), false)),
            (Some(w), None) => {
                let (w, tool) = (w.clone(), offer.tool.name.clone());
                let work = tokio::task::spawn_blocking(move || w.read(&tool, &args));
                tokio::select! { _ = token.cancelled() => Err(Error::Cancelled), r = work => r.map_err(|e| Error::Runtime(e.to_string())).and_then(|r| r).map(|t| (t, false)) }
            }
            _ => self.extensions.call(offer, args, token).await,
        };
        let (state, text) = match r {
            Ok((t, bad)) => (if bad { "failed" } else { "done" }, if t.trim().is_empty() { "Done, with nothing to report.".into() } else { t }),
            Err(Error::Cancelled) => {
                m.steps[i].state = "stopped".into();
                self.show_steps(m);
                return Err(Error::Cancelled);
            }
            Err(e) => ("failed", e.to_string()),
        };
        let context = if hands { context.max(9000) } else { context };
        let text = shorten(text, context.max(2000) as usize);
        m.steps[i].state = state.into();
        m.steps[i].result = Some(text.clone());
        self.show_steps(m);
        Ok(if state == "failed" { format!("Error: {text}") } else { text })
    }
}

const ROUNDS: usize = 15;
const PC_ROUNDS: usize = 25;
const PC_ROOM: u32 = 8192;
const MAKE_ROOM: u32 = 12288;
const SCREEN: &str = "This is a picture of the screen you just looked at.";
const EXACT: &str = "Follow the user's words exactly. Do all of what they ask and nothing they did not ask for. Keep to the form, length, language and order they name. Do not add warnings, opinions, advice or closing questions. If one part cannot be done, do the rest and say in one short sentence which part and why. Never say something was done when it was not.";

async fn small(rt: &dyn Runtime, model: &str) -> bool {
    rt.models().await.unwrap_or_default().into_iter().find(|m| split_ref(&m.reference).is_ok_and(|r| r.1 == model)).is_some_and(|m| is_small(m.params.as_deref(), m.size))
}
fn is_small(params: Option<&str>, size: Option<u64>) -> bool {
    let billions = params.and_then(|p| {
        let p = p.trim().to_uppercase();
        let n = p.trim_end_matches(|c: char| c.is_alphabetic()).trim().parse::<f64>().ok()?;
        Some(if p.ends_with('M') { n / 1000.0 } else { n })
    });
    billions.map(|b| b < 3.5).unwrap_or_else(|| size.is_some_and(|s| s < 2_000_000_000))
}

async fn sees(rt: &dyn Runtime, model: &str) -> bool {
    let dull = rt.loaded().await.unwrap_or_default().into_iter().any(|l| l.detail.is_some_and(|d| d.starts_with("Text only")));
    !dull && rt.models().await.unwrap_or_default().into_iter().any(|m| m.vision && split_ref(&m.reference).is_ok_and(|r| r.1 == model))
}
fn pc_line(t: &str) -> String {
    t.lines().next().unwrap_or_default().into()
}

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

fn replay(mut m: Message, tools: bool) -> Vec<Msg> {
    m.steps.retain(|s| s.function != web::FUNCTION);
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
        out.extend(group.iter().zip(calls).map(|(s, c)| Msg { role: "tool".into(), content: s.result.as_deref().map(|r| if pc::is_tool(&s.function) { pc_line(r) } else { r.into() }).unwrap_or_else(|| "The user did not allow this, or it was stopped.".into()), answers: Some(c), ..Default::default() }));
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
    fn no_web() -> Web {
        Web::new(crate::net::Net::new(false).unwrap(), String::new(), String::new())
    }
    fn no_skills() -> Arc<Skills> {
        Arc::new(Skills::new(Arc::new(Db::open_in_memory().unwrap()), crate::net::Net::new(false).unwrap(), Events(Arc::new(crate::events::NullSink))))
    }
    fn no_spaces() -> Arc<Workspaces> {
        Arc::new(Workspaces::new(Arc::new(Db::open_in_memory().unwrap()), none()))
    }
    fn chats() -> Arc<Chats> {
        Arc::new(Chats::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default(), none(), no_skills(), no_spaces(), no_web()).unwrap())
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
        let open = || Chats::new(Arc::new(Db::open(&p).unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default(), none(), no_skills(), no_spaces(), no_web()).unwrap();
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
        let mk = |s: &Arc<RwLock<Settings>>| Chats::new(db.clone(), Events(Arc::new(NullSink)), s.clone(), Default::default(), none(), no_skills(), no_spaces(), no_web()).unwrap();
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
        let m = Message { role: "assistant".into(), content: "😀 look\n\nFound it.".into(), steps: vec![s("a", 9, Some("1")), s("b", 9, None), s("c", 9 + 9, Some("3"))], ..Default::default() };
        let r = replay(m.clone(), true);
        let show: Vec<_> = r.iter().map(|m| (m.role.as_str(), m.content.as_str(), m.calls.len())).collect();
        assert_eq!(show, [("assistant", "😀 look", 2), ("tool", "1", 0), ("tool", "The user did not allow this, or it was stopped.", 0), ("assistant", "Found it.", 1), ("tool", "3", 0)]);
        assert_eq!(replay(m, false).len(), 1);
        let mut v = vec![Msg { role: "user".into(), content: "word ".repeat(900), ..Default::default() }];
        v.extend(r);
        v.push(Msg { role: "user".into(), content: "and now".into(), ..Default::default() });
        trim(&mut v, 1024, 256);
        assert_eq!((v.len(), v[0].content.as_str()), (1, "and now"));
    }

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
            if let Some(("say", words)) = next {
                on(Chunk::Text(words.into()));
                return Ok(ChatStats::default());
            }
            on(Chunk::Text(if next.is_some() { "Let me look." } else { "All done." }.into()));
            if let Some((tool, args)) = next {
                let name = r.tools.iter().filter_map(|t| t["function"]["name"].as_str()).find(|n| n.ends_with(tool)).unwrap_or(tool);
                on(Chunk::Call(Call { id: "same-id".into(), name: name.into(), args: args.into() }));
            }
            Ok(ChatStats { output_tokens: Some(10), output_ms: Some(100.0), ..Default::default() })
        }
    }

    #[tokio::test]
    async fn a_workspace_reads_freely_and_saves_only_after_a_yes() {
        let d = tempfile::tempdir().unwrap();
        let folder = d.path().join("notes");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("plan.md"), "Buy milk\n").unwrap();
        let db = Arc::new(Db::open_in_memory().unwrap());
        let ext = Arc::new(Extensions::new(db.clone(), crate::net::Net::new(false).unwrap(), Events(Arc::new(NullSink)), d.path().join("data/extensions")));
        let spaces = Arc::new(Workspaces::new(db.clone(), ext.clone()));
        let c = Arc::new(Chats::new(db, Events(Arc::new(NullSink)), Default::default(), Default::default(), ext, no_skills(), spaces.clone(), no_web()).unwrap());
        let w = spaces.save(Workspace { name: " My  notes ".into(), folder: folder.to_string_lossy().into(), instructions: "Be kind.".into(), model: Some("script:m".into()), ..Default::default() }).unwrap();
        assert_eq!(w.name, "My notes");
        assert!(spaces.save(Workspace { name: "x".into(), folder: "/".into(), ..Default::default() }).is_err());
        let conv = c.create_in(Some(w.id.clone()), None, Default::default()).unwrap();
        assert_eq!((conv.model.as_deref(), spaces.list().unwrap()[0].chats), (Some("script:m"), 1));
        let edit = r#"{"path":"plan.md","old_text":"milk","new_text":"bread"}"#;
        let play = |rounds: Vec<(&'static str, &'static str)>, yes: bool| {
            let (c, conv) = (c.clone(), conv.id.clone());
            async move {
                let rt = Arc::new(Script { rounds: Mutex::new(rounds.into_iter().rev().collect()), seen: Default::default() });
                c.add_user(&conv, "Go", vec![]).unwrap();
                let id = c.generate(&conv, rt.clone(), "script:m", None).unwrap().id;
                let mut asked = 0;
                while c.is_active(&conv) {
                    let open = c.asking.lock().keys().next().cloned();
                    if let Some(s) = open {
                        asked += 1;
                        c.answer(&s, if yes { Answer::Once } else { Answer::No }).unwrap();
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                let m = c.messages(&conv).unwrap().into_iter().find(|m| m.id == id).unwrap();
                let first = rt.seen.lock()[0].clone();
                (m, asked, first)
            }
        };
        let now = || std::fs::read_to_string(folder.join("plan.md")).unwrap();
        let (m, asked, first) = play(vec![("read_file", r#"{"path":"plan.md"}"#), ("edit_file", edit)], false).await;
        assert_eq!((asked, now().as_str(), m.steps[0].result.as_deref()), (1, "Buy milk\n", Some("Buy milk\n")));
        assert_eq!(m.steps[0].title, "Read plan.md");
        assert_eq!((m.steps[0].state.as_str(), m.steps[1].state.as_str()), ("done", "refused"));
        assert!(first.messages[0].content.contains("plan.md") && first.messages[0].content.contains("Be kind.") && first.tools.len() == 5);
        assert!(c.undo_change(&m.id, &m.steps[1].id).is_err());
        let (m, asked, _) = play(vec![("edit_file", edit), ("write_file", r#"{"path":"../out.md","content":"x"}"#)], true).await;
        assert_eq!((asked, now().as_str(), m.steps[1].state.as_str()), (1, "Buy bread\n", "failed"));
        assert!(!d.path().join("out.md").exists());
        assert!(c.undo_change(&m.id, &m.steps[0].id).unwrap()[0].change.as_ref().unwrap().undone);
        assert_eq!(now(), "Buy milk\n");
        assert!(c.undo_change(&m.id, &m.steps[0].id).is_err());
        spaces.remove(&w.id).unwrap();
        assert!(c.get(&conv.id).unwrap().workspace.is_none() && folder.join("plan.md").exists());
    }

    #[tokio::test]
    async fn asks_before_every_tool() {
        let d = tempfile::tempdir().unwrap();
        let x = Arc::new(Extensions::new(Arc::new(Db::open_in_memory().unwrap()), crate::net::Net::new(false).unwrap(), Events(Arc::new(NullSink)), d.path().join("x")));
        let t = serde_json::json!({"command": "node", "args": [concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake-extension.mjs"), "ok"], "env": {"FAKE_KEY": "k"}}).to_string();
        let shown: Vec<String> = x.read_custom(&t).unwrap().into_iter().map(|c| c.command).collect();
        x.add_custom(&t, &shown).await.unwrap();
        let c = Arc::new(Chats::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)), Default::default(), Default::default(), x.clone(), no_skills(), no_spaces(), no_web()).unwrap());
        let conv = c.create(Some("script:m".into()), Default::default()).unwrap().id;
        let play = |rounds: Vec<(&'static str, &'static str)>, mut answers: Vec<Answer>| {
            let (c, conv) = (c.clone(), conv.clone());
            async move {
                let rt = Arc::new(Script { rounds: Mutex::new(rounds.into_iter().rev().collect()), seen: Default::default() });
                c.add_user(&conv, "Go", vec![]).unwrap();
                let id = c.generate(&conv, rt.clone(), "script:m", None).unwrap().id;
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
        let (m, asked, _) = play(vec![("echo", "{}"), ("echo", "{}"), ("fail", "{}"), ("fail", "{}")], vec![Answer::Chat, Answer::Once, Answer::Once]).await;
        assert_eq!((asked, states(&m)), (3, ["done", "done", "failed", "failed"].map(String::from).to_vec()));
        let (m, asked, seen) = play(vec![("fail", "{}")], vec![Answer::No]).await;
        assert_eq!((asked, states(&m), m.status.as_str()), (1, vec!["refused".to_string()], "done"));
        assert!(last(&seen).contains("did not allow"));
        assert_eq!(states(&play(vec![("fail", "{}")], vec![Answer::Chat]).await.0), ["refused"]);
        let (m, _, _) = play(vec![("crash", "{}")], vec![]).await;
        assert_eq!((m.status.as_str(), states(&m)), ("stopped", vec!["stopped".to_string()]));
        let (m, asked, _) = play(vec![("rm_rf", "{}"), ("echo", "{oops"), ("echo", "[1]")], vec![]).await;
        assert_eq!((asked, states(&m)), (0, vec!["failed".to_string(); 3]));
        let (m, _, seen) = play(vec![("echo", "{}"); ROUNDS], vec![]).await;
        assert_eq!((m.steps.len(), seen.last().unwrap().tools.len(), m.status.as_str()), (ROUNDS, 0, "done"));
        x.set_enabled(&x.list().last().unwrap().id, false).await.unwrap();
        assert!(play(vec![], vec![]).await.2[0].tools.is_empty());
        x.kill_now();
    }

    #[derive(Default)]
    struct FakeDesk {
        log: Mutex<Vec<String>>,
        stop: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
        program: Mutex<String>,
    }
    impl pc::Desk for FakeDesk {
        fn begin(&self, stop: Arc<dyn Fn() + Send + Sync>) -> Result<()> {
            *self.stop.lock() = Some(stop);
            self.log.lock().push("begin".into());
            Ok(())
        }
        fn step_aside(&self) -> bool {
            true
        }
        fn end(&self, e: pc::End) {
            self.log.lock().push(format!("{e:?}"));
        }
        fn look(&self, picture: bool) -> Result<pc::Look> {
            let items = vec![pc::Item { kind: "button".into(), name: "Save".into(), x: 0, y: 0, w: 20, h: 20 }];
            Ok(pc::Look { title: "Letter".into(), program: self.program.lock().clone(), area: (0, 0, 800, 600), items, windows: vec![], picture: picture.then(|| "AAAA".into()) })
        }
        fn act(&self, a: &pc::Act, _: &dyn Fn() -> bool) -> Result<()> {
            if matches!(a, pc::Act::Keys(_)) {
                self.stop.lock().as_ref().unwrap()();
            }
            if *a != pc::Act::Look {
                self.log.lock().push(format!("{a:?}"));
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn the_pc_is_used_only_after_a_yes_and_stops_at_once() {
        let settings = Arc::new(RwLock::new(Settings::default()));
        let c = Arc::new(Chats::new(Arc::new(Db::open_in_memory().unwrap()), Events(Arc::new(NullSink)), settings.clone(), Default::default(), Arc::new(Extensions::new(Arc::new(Db::open_in_memory().unwrap()), crate::net::Net::new(false).unwrap(), Events(Arc::new(NullSink)), std::env::temp_dir().join("no-extensions"))), no_skills(), no_spaces(), no_web()).unwrap());
        let desk = Arc::new(FakeDesk::default());
        c.set_desk(desk.clone());
        let conv = c.create(Some("script:m".into()), ChatParams { pc: true, ..Default::default() }).unwrap().id;
        let play = |rounds: Vec<(&'static str, &'static str)>, mut answers: Vec<Answer>| {
            let (c, conv, desk) = (c.clone(), conv.clone(), desk.clone());
            async move {
                desk.log.lock().clear();
                let rt = Arc::new(Script { rounds: Mutex::new(rounds.into_iter().rev().collect()), seen: Default::default() });
                c.add_user(&conv, "Go", vec![]).unwrap();
                let id = c.generate(&conv, rt.clone(), "script:m", None).unwrap().id;
                let mut asked = 0;
                while c.is_active(&conv) {
                    let open = c.asking.lock().keys().next().cloned();
                    if let Some(s) = open {
                        asked += 1;
                        c.answer(&s, answers.remove(0)).unwrap();
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                let m = c.messages(&conv).unwrap().into_iter().find(|m| m.id == id).unwrap();
                let (log, seen) = (desk.log.lock().clone(), rt.seen.lock().clone());
                (m, asked, log, seen)
            }
        };
        let states = |m: &Message| m.steps.iter().map(|s| s.state.clone()).collect::<Vec<_>>();
        let click = ("click", r#"{"item":1}"#);
        let (m, asked, log, seen) = play(vec![("look_at_screen", "{}")], vec![]).await;
        assert_eq!((asked, states(&m), log.len(), seen[0].tools.len()), (0, vec!["failed".to_string()], 0, 0));

        *settings.write() = Settings { use_pc: true, exact: true, instructions: "Call me Captain.".into(), ..Default::default() };
        let (m, asked, log, seen) = play(vec![("look_at_screen", "{}"), click, ("type_text", r#"{"text":"hi"}"#)], vec![Answer::Chat]).await;
        assert_eq!((asked, states(&m)), (1, vec!["done".to_string(); 3]));
        assert_eq!(log, ["begin", "Click { x: 10, y: 10, right: false, double: false }", "Type(\"hi\")", "Done"]);
        assert_eq!(m.steps[1].title, "Click “Save” in Letter");
        assert!(seen[0].messages[0].content.contains("Call me Captain.") && seen[0].messages[0].content.contains("Windows PC") && seen[0].messages[0].content.contains("exactly"));
        let end = &seen.last().unwrap().messages;
        assert_eq!(end.iter().filter(|m| m.content.contains("1 button “Save”")).count(), 1);

        let (m, asked, log, _) = play(vec![("look_at_screen", "{}"), click], vec![Answer::Once, Answer::No]).await;
        assert_eq!((asked, states(&m), log), (2, vec!["done".into(), "refused".to_string()], ["begin", "Looked"].map(String::from).to_vec()));
        let (m, asked, log, _) = play(vec![click], vec![]).await;
        assert_eq!((asked, states(&m), log.len()), (0, vec!["failed".to_string()], 0));

        let (m, _, log, _) = play(vec![("look_at_screen", "{}"), ("press_keys", r#"{"keys":"enter"}"#), click], vec![Answer::Chat]).await;
        assert_eq!((m.status.as_str(), m.steps.len(), log.last().unwrap().as_str()), ("stopped", 2, "Stopped"));

        *desk.program.lock() = "WindowsTerminal".into();
        let (_, asked, _, _) = play(vec![("look_at_screen", "{}"), ("type_text", r#"{"text":"dir"}"#), ("type_text", r#"{"text":"cls"}"#)], vec![Answer::Chat; 3]).await;
        assert_eq!(asked, 3);

        *desk.program.lock() = "notepad".into();
        let (m, asked, _, _) = play(vec![("look_at_screen", "{}"), click, click, click, click], vec![Answer::Chat]).await;
        assert_eq!((asked, m.steps.len(), m.status.as_str()), (1, 4, "done"));
        assert!(m.content.contains("again and again"));
        let texts: Vec<&'static str> = (0..12).map(|n| &*Box::leak(format!(r#"{{"text":"{n}"}}"#).into_boxed_str())).collect();
        let (_, asked, _, _) = play(texts.iter().map(|t| ("type_text", *t)).collect(), vec![Answer::Chat; 2]).await;
        assert_eq!(asked, 2);

        c.add_user(&conv, "Bro, open Google", vec![]).unwrap();
        desk.log.lock().clear();
        let rt = Arc::new(Script { rounds: Mutex::new(vec![]), seen: Default::default() });
        let id = c.generate(&conv, rt.clone(), "script:m", None).unwrap().id;
        while c.is_active(&conv) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let m = c.messages(&conv).unwrap().into_iter().find(|m| m.id == id).unwrap();
        assert_eq!((m.content.as_str(), m.steps[0].title.as_str(), m.status.as_str(), rt.seen.lock().len()), ("Done.", "Open Google", "done", 0));
        assert_eq!(*desk.log.lock(), ["begin", "Open(\"https://www.google.com/\")", "Done"]);
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn code_is_written_run_and_corrected_after_one_yes() {
        let d = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open_in_memory().unwrap());
        let ext = Arc::new(Extensions::new(db.clone(), crate::net::Net::new(false).unwrap(), Events(Arc::new(NullSink)), "no-extensions".into()));
        let spaces = Arc::new(Workspaces::new(db.clone(), ext.clone()));
        let settings = Arc::new(RwLock::new(Settings { use_pc: true, ..Default::default() }));
        let c = Arc::new(Chats::new(db.clone(), Events(Arc::new(NullSink)), settings.clone(), Default::default(), ext, no_skills(), spaces.clone(), no_web()).unwrap());
        let w = spaces.save(Workspace { name: "Code".into(), folder: d.path().to_string_lossy().into_owned(), ..Default::default() }).unwrap();
        let conv = c.create(Some("script:m".into()), Default::default()).unwrap().id;
        db.lock().execute("UPDATE conversations SET workspace=?2 WHERE id=?1", params![conv, w.id]).unwrap();
        let play = |rounds: Vec<(&'static str, &'static str)>, mut answers: Vec<Answer>| {
            let (c, conv) = (c.clone(), conv.clone());
            async move {
                let rt = Arc::new(Script { rounds: Mutex::new(rounds.into_iter().rev().collect()), seen: Default::default() });
                c.add_user(&conv, "Make a script", vec![]).unwrap();
                let id = c.generate(&conv, rt.clone(), "script:m", None).unwrap().id;
                let mut asked = 0;
                while c.is_active(&conv) {
                    let open = c.asking.lock().keys().next().cloned();
                    if let Some(s) = open {
                        asked += 1;
                        c.answer(&s, answers.remove(0)).unwrap();
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                let seen = rt.seen.lock().clone();
                (c.messages(&conv).unwrap().into_iter().find(|m| m.id == id).unwrap(), asked, seen)
            }
        };
        let (m, asked, seen) = play(vec![("write_file", r#"{"path":"a/main.py","content":"print(1/0)"}"#), ("run_program", r#"{"command":"python main.py","folder":"a"}"#), ("edit_file", r#"{"path":"a/main.py","old_text":"1/0","new_text":"40+2"}"#), ("run_program", r#"{"command":"python main.py","folder":"a"}"#), ("run_program", r#"{"command":"python -c print(1)"}"#)], vec![Answer::Chat, Answer::No]).await;
        assert_eq!((asked, m.steps.iter().map(|s| s.state.as_str()).collect::<Vec<_>>()), (2, vec!["done", "failed", "done", "done", "refused"]));
        assert!(m.steps[1].result.as_ref().unwrap().contains("ZeroDivisionError") && m.steps[3].result.as_ref().unwrap().contains("42"));
        assert_eq!(m.steps[1].title, "Run python main.py");
        assert!(seen[0].messages[0].content.contains("really make it") && seen[0].load.context >= MAKE_ROOM);
        c.undo_change(&m.id, &m.steps[2].id).unwrap();
        assert_eq!(std::fs::read_to_string(d.path().join("a/main.py")).unwrap(), "print(1/0)");
        let promise = ("say", "I'll write the script now and run it!");
        let (m, asked, seen) = play(vec![promise, ("write_file", r#"{"path":"b.py","content":"print(2)"}"#)], vec![Answer::Once]).await;
        assert_eq!((asked, m.steps.len(), seen.len()), (1, 1, 3));
        assert_eq!(seen[1].messages.last().unwrap().content, maker::NUDGE);
        assert!(!m.content.contains(maker::NOTHING_DONE));
        let (m, _, seen) = play(vec![promise, promise], vec![]).await;
        assert_eq!((m.steps.len(), seen.len()), (0, 2));
        assert!(m.content.ends_with(maker::NOTHING_DONE));
        settings.write().use_pc = false;
        let (m, asked, _) = play(vec![("run_program", r#"{"command":"python main.py","folder":"a"}"#)], vec![]).await;
        assert_eq!((asked, m.steps[0].state.as_str()), (0, "failed"));
    }
    #[test]
    fn small_models_are_known() {
        assert!(is_small(Some("0.6B"), None) && is_small(Some("596.05M"), None) && is_small(None, Some(500_000_000)));
        assert!(!is_small(Some("4.0B"), Some(1)) && !is_small(Some("70B"), None) && !is_small(None, None));
    }

    #[test]
    fn think_tags() {
        assert_eq!(split_think("<think>\nhm\n</think>\n\n4".into(), String::new()), ("4".into(), Some("hm".into())));
        assert_eq!(split_think("a <think> b".into(), String::new()), ("a <think> b".into(), None));
        assert_eq!(split_think("<think>unfinished".into(), String::new()), (String::new(), Some("unfinished".into())));
    }
}
