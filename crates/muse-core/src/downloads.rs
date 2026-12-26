// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{catalog::*, db::Db, error::*, events::Events, gguf, installed::*, net::*, settings::Settings, util::*};
use futures_util::StreamExt;
use parking_lot::{Mutex, RwLock};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Queued,
    Downloading,
    Paused,
    Verifying,
    Completed,
    Failed,
    Cancelled,
}

impl State {
    fn active(self) -> bool {
        matches!(self, State::Downloading | State::Verifying)
    }
    fn finished(self) -> bool {
        matches!(self, State::Completed | State::Cancelled)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JobFile {
    pub path: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
    pub projector: bool,
    pub part: bool,
    pub done: bool,
    pub fetched: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Job {
    pub id: String,
    pub key: String,
    pub variant: String,
    pub name: String,
    pub creator: String,
    pub source: String,
    pub files: Vec<JobFile>,
    pub dir: String,
    pub ollama: Option<String>,
    pub license: Option<String>,
    pub categories: Vec<String>,
    pub recipe: Option<String>,
    pub total: u64,
    pub downloaded: u64,
    pub speed: f64,
    pub eta_seconds: Option<u64>,
    pub attempt: u32,
    pub state: State,
    pub error: Option<String>,
    pub verified: bool,
    pub created_at: String,
    pub finished_at: Option<String>,
}

pub struct Downloads {
    db: Arc<Db>,
    net: Net,
    events: Events,
    settings: Arc<RwLock<Settings>>,
    jobs: Mutex<Vec<Job>>,
    running: Mutex<HashMap<String, (CancellationToken, State)>>,
    rt: tokio::runtime::Handle,
}

const ATTEMPTS: u32 = 6;

impl Downloads {
    pub fn new(db: Arc<Db>, net: Net, events: Events, settings: Arc<RwLock<Settings>>) -> Result<Arc<Self>> {
        let mut jobs: Vec<Job> = db.json_rows("SELECT json FROM downloads ORDER BY created_at DESC", [])?;
        for j in jobs.iter_mut().filter(|j| j.state.active() || j.state == State::Queued) {
            j.state = State::Paused;
            j.speed = 0.0;
            j.eta_seconds = None;
            j.downloaded = bytes_on_disk(j);
        }
        let me = Arc::new(Self { db, net, events, settings, jobs: Mutex::new(jobs), running: Default::default(), rt: tokio::runtime::Handle::current() });
        for j in me.list().into_iter().filter(|j| j.state == State::Cancelled && j.error.is_some()) {
            if me.clean(&j).is_empty() {
                me.edit(&j.id, true, |j| j.error = None);
            }
        }
        Ok(me)
    }

    pub fn list(&self) -> Vec<Job> {
        self.jobs.lock().clone()
    }

    pub fn is_busy(&self, key: &str, variant: &str) -> bool {
        self.jobs.lock().iter().any(|j| j.key == key && j.variant == variant && !j.state.finished())
    }

    pub fn add(self: &Arc<Self>, mut j: Job) -> Result<Job> {
        if self.is_busy(&j.key, &j.variant) {
            return Err(Error::Invalid("This model is already in your downloads.".into()));
        }
        j.id = new_id();
        j.created_at = now_iso();
        j.state = State::Queued;
        self.jobs.lock().insert(0, j.clone());
        self.save(&j)?;
        self.events.emit("downloads:update", &j);
        self.pump();
        Ok(j)
    }

    fn save(&self, j: &Job) -> Result<()> {
        self.db.lock().execute(
            "INSERT INTO downloads VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET json=?2, status=?3",
            params![j.id, serde_json::to_string(j)?, format!("{:?}", j.state), j.created_at],
        )?;
        Ok(())
    }

    fn edit(&self, id: &str, persist: bool, f: impl FnOnce(&mut Job)) -> Option<Job> {
        let j = {
            let mut jobs = self.jobs.lock();
            let j = jobs.iter_mut().find(|j| j.id == id)?;
            f(j);
            j.clone()
        };
        if persist {
            if let Err(e) = self.save(&j) {
                tracing::error!("could not save download state: {e}");
            }
        }
        self.events.emit("downloads:update", &j);
        Some(j)
    }

    fn state_of(&self, id: &str) -> Result<State> {
        self.jobs.lock().iter().find(|j| j.id == id).map(|j| j.state).ok_or_else(|| Error::NotFound("That download no longer exists.".into()))
    }

    pub fn pump(self: &Arc<Self>) {
        let max = self.settings.read().max_parallel_downloads as usize;
        loop {
            let mut running = self.running.lock();
            if running.len() >= max {
                return;
            }
            let next = self.jobs.lock().iter().rev().find(|j| j.state == State::Queued && !running.contains_key(&j.id)).map(|j| j.id.clone());
            let Some(id) = next else { return };
            let token = CancellationToken::new();
            running.insert(id.clone(), (token.clone(), State::Paused));
            drop(running);
            let me = self.clone();
            self.rt.spawn(async move {
                me.clone().run(&id, token).await;
                while !me.settle(&id) {
                    me.finish_cancel(&id).await;
                }
                me.pump();
            });
        }
    }

    fn settle(&self, id: &str) -> bool {
        let mut running = self.running.lock();
        if running.get(id).is_some_and(|r| r.1 == State::Cancelled) && self.state_of(id).is_ok_and(|s| !s.finished()) {
            return false;
        }
        running.remove(id);
        true
    }

    pub fn pause(&self, id: &str) -> Result<()> {
        match self.state_of(id)? {
            State::Queued => {
                self.edit(id, true, |j| j.state = State::Paused);
            }
            State::Downloading => self.stop(id, State::Paused),
            _ => return Err(Error::Invalid("This download cannot be paused now.".into())),
        }
        Ok(())
    }

    pub fn resume(self: &Arc<Self>, id: &str) -> Result<()> {
        if !matches!(self.state_of(id)?, State::Paused | State::Failed) || self.running.lock().contains_key(id) {
            return Err(Error::Invalid("This download is not paused.".into()));
        }
        self.edit(id, true, |j| {
            j.state = State::Queued;
            j.error = None;
            j.attempt = 0;
        });
        self.pump();
        Ok(())
    }

    pub fn cancel(self: &Arc<Self>, id: &str) -> Result<()> {
        if self.state_of(id)?.finished() {
            return Err(Error::Invalid("This download has already ended.".into()));
        }
        let mut running = self.running.lock();
        if let Some(r) = running.get_mut(id) {
            r.1 = State::Cancelled;
            r.0.cancel();
            return Ok(());
        }
        running.insert(id.into(), (CancellationToken::new(), State::Cancelled));
        drop(running);
        let (me, id) = (self.clone(), id.to_string());
        self.rt.spawn(async move {
            me.finish_cancel(&id).await;
            me.running.lock().remove(&id);
            me.pump();
        });
        Ok(())
    }

    fn stop(&self, id: &str, to: State) {
        if let Some(r) = self.running.lock().get_mut(id) {
            r.1 = to;
            r.0.cancel();
        }
    }

    async fn finish_cancel(&self, id: &str) {
        let Ok(job) = self.job(id) else { return };
        let mut left = self.clean(&job);
        for ms in [50, 150, 400, 900, 1500] {
            if left.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(ms)).await;
            left = self.clean(&job);
        }
        if !left.is_empty() {
            tracing::warn!("download {id}: could not delete {left:?}");
        }
        self.edit(id, true, |j| {
            j.state = State::Cancelled;
            j.speed = 0.0;
            j.eta_seconds = None;
            j.error = left_message(&left);
            j.finished_at = Some(now_iso());
        });
    }

    fn clean(&self, j: &Job) -> Vec<PathBuf> {
        if j.ollama.is_some() || j.dir.is_empty() {
            return vec![];
        }
        let targets = |j: &Job| j.files.iter().filter_map(|f| target(j, f).ok()).collect::<Vec<_>>();
        let others: Vec<PathBuf> = self.jobs.lock().iter().filter(|o| o.id != j.id && !o.state.finished()).flat_map(targets).collect();
        let installed = Store(self.db.clone()).list().map(|l| l.into_iter().flat_map(|m| m.files.into_iter().chain(m.projector)).map(PathBuf::from).collect::<Vec<_>>());
        let mut left = vec![];
        let mut remove = |p: PathBuf| match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => left.push(p),
            _ => {}
        };
        for f in &j.files {
            let Ok(p) = target(j, f) else { continue };
            if others.contains(&p) {
                continue;
            }
            remove(map_path(&part(&p)));
            remove(part(&p));
            if f.fetched && installed.as_ref().is_ok_and(|l| !l.contains(&p)) {
                remove(p);
            }
        }
        for p in j.files.iter().filter_map(|f| target(j, f).ok()) {
            for d in p.ancestors().skip(1).take_while(|d| d.starts_with(&j.dir) && *d != Path::new(&j.dir)) {
                if std::fs::remove_dir(d).is_err() {
                    break;
                }
            }
        }
        if j.recipe.is_none() {
            for d in Path::new(&j.dir).ancestors().take(2) {
                if std::fs::remove_dir(d).is_err() {
                    break;
                }
            }
        }
        left
    }

    pub fn dismiss(&self, id: &str) -> Result<()> {
        if !self.state_of(id)?.finished() {
            return Err(Error::Invalid("Cancel this download first.".into()));
        }
        let j = self.job(id)?;
        if j.state == State::Cancelled && j.error.is_some() {
            if let Some(m) = left_message(&self.clean(&j)) {
                return Err(Error::Invalid(m));
            }
        }
        self.jobs.lock().retain(|j| j.id != id);
        self.db.lock().execute("DELETE FROM downloads WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn shutdown(&self) {
        for (t, _) in self.running.lock().values() {
            t.cancel();
        }
        for j in self.jobs.lock().iter_mut().filter(|j| j.state.active() || j.state == State::Queued) {
            j.state = State::Paused;
            let _ = self.save(j);
        }
    }

    async fn run(self: Arc<Self>, id: &str, token: CancellationToken) {
        let Some(job) = self.edit(id, true, |j| {
            j.state = State::Downloading;
            j.error = None;
        }) else { return };
        let mut wait = 2;
        let mut result = Err(Error::Cancelled);
        for attempt in 1..=ATTEMPTS {
            let before = self.jobs.lock().iter().find(|j| j.id == id).map(|j| j.downloaded).unwrap_or(0);
            result = if job.ollama.is_some() { self.pull(id, &token).await } else { self.fetch_all(id, &token).await };
            match &result {
                Err(e) if e.is_transient() && attempt < ATTEMPTS => {
                    let now = self.jobs.lock().iter().find(|j| j.id == id).map(|j| j.downloaded).unwrap_or(0);
                    if now > before {
                        wait = 2;
                    }
                    let msg = format!("{e}. Trying again in {wait} seconds.");
                    tracing::warn!("download {id}: {msg}");
                    self.edit(id, false, |j| {
                        j.error = Some(msg);
                        j.attempt = attempt;
                        j.speed = 0.0;
                        j.eta_seconds = None;
                    });
                    tokio::select! { _ = token.cancelled() => { result = Err(Error::Cancelled); break }, _ = tokio::time::sleep(Duration::from_secs(wait)) => {} }
                    wait = (wait * 2).min(60);
                }
                _ => break,
            }
        }
        if result.is_err() && self.running.lock().get(id).is_some_and(|r| r.1 == State::Cancelled) {
            return self.finish_cancel(id).await;
        }
        match result {
            Ok(()) => {
                let j = self.edit(id, true, |j| {
                    j.state = State::Completed;
                    j.downloaded = j.total;
                    j.speed = 0.0;
                    j.eta_seconds = None;
                    j.error = None;
                    j.finished_at = Some(now_iso());
                });
                self.events.emit("models:changed", &());
                if let Some(j) = j.filter(|_| self.settings.read().notify_downloads) {
                    self.events.notify("Model ready", &format!("{} {} is installed.", j.name, j.variant));
                }
            }
            Err(Error::Cancelled) => {
                self.edit(id, true, |j| {
                    j.state = State::Paused;
                    j.downloaded = bytes_on_disk(j);
                    j.speed = 0.0;
                    j.eta_seconds = None;
                });
            }
            Err(e) => {
                tracing::error!("download {id} failed: {e}");
                let j = self.edit(id, true, |j| {
                    j.state = State::Failed;
                    j.error = Some(e.to_string());
                    j.speed = 0.0;
                    j.eta_seconds = None;
                    if j.ollama.is_none() {
                        j.downloaded = bytes_on_disk(j);
                    }
                });
                if let Some(j) = j.filter(|_| self.settings.read().notify_downloads) {
                    self.events.notify("Download failed", &format!("{}: {e}", j.name));
                }
            }
        }
    }

    fn job(&self, id: &str) -> Result<Job> {
        self.jobs.lock().iter().find(|j| j.id == id).cloned().ok_or(Error::Cancelled)
    }

    async fn fetch_all(&self, id: &str, token: &CancellationToken) -> Result<()> {
        let job = self.job(id)?;
        let missing = job.total.saturating_sub(bytes_on_disk(&job));
        check_space(Path::new(&job.dir), missing)?;
        std::fs::create_dir_all(&job.dir)?;
        for (i, f) in job.files.iter().enumerate() {
            if f.done {
                continue;
            }
            let dest = target(&job, f)?;
            let mut fetched = f.fetched;
            if !(dest.is_file() && self.verify(&dest, f, token).await.is_ok()) {
                fetched = !dest.exists();
                if let Some(d) = dest.parent() {
                    std::fs::create_dir_all(d)?;
                }
                self.fetch(id, f, &part(&dest), token).await?;
                self.edit(id, true, |j| {
                    j.state = State::Verifying;
                    j.speed = 0.0;
                    j.eta_seconds = None;
                });
                if let Err(e) = self.verify(&part(&dest), f, token).await {
                    if !matches!(e, Error::Cancelled) {
                        let _ = std::fs::remove_file(part(&dest));
                        let _ = std::fs::remove_file(map_path(&part(&dest)));
                    }
                    return Err(e);
                }
                std::fs::rename(part(&dest), &dest)?;
            }
            self.edit(id, true, |j| {
                j.files[i].done = true;
                j.files[i].fetched = fetched;
                j.state = State::Downloading;
                j.downloaded = bytes_on_disk(j);
            });
        }
        self.install(&self.job(id)?)
    }

    async fn fetch(&self, id: &str, f: &JobFile, tmp: &Path, token: &CancellationToken) -> Result<()> {
        let mut map = Map::open(tmp, f.size);
        if map.done() == f.size && f.size > 0 {
            map.forget(tmp);
            return Ok(());
        }
        let base = self.job(id)?.files.iter().filter(|x| x.done).map(|x| x.size).sum::<u64>();
        let lines = if f.size >= SPLIT { self.settings.read().connections.max(1) as usize } else { 1 };
        let whole = lines == 1 && map.0.len() == 1 && map.0[0].start == 0;
        let first = map.next(lines);
        let Some(first) = first else { return Ok(()) };
        let from = map.0[first].pos;
        let mut rb = self.net.get_file(&f.url)?;
        if !whole || from > 0 {
            rb = rb.header("Range", format!("bytes={from}-"));
        }
        let resp = tokio::select! { _ = token.cancelled() => return Err(Error::Cancelled), r = send(rb) => r? };
        let host = resp.url().host_str().unwrap_or("server").to_string();
        let ranged = is_range(&resp, from);
        let address = resp.url().to_string();
        if !ranged {
            map = Map::fresh(f.size);
        }
        let file = tokio::fs::OpenOptions::new().create(true).write(true).truncate(!ranged).open(tmp).await?;
        if ranged {
            file.set_len(f.size).await.map_err(disk_err)?;
        }
        drop(file);
        map.save(tmp)?;
        self.edit(id, false, |j| {
            j.downloaded = base + map.done();
            j.error = None;
        });
        let start = map.done();
        let shared = Arc::new(Mutex::new(map));
        let stop = token.child_token();
        let mut work = futures_util::stream::FuturesUnordered::new();
        let first = if ranged { first } else { 0 };
        shared.lock().0[first].busy = true;
        work.push(self.segment(f, tmp, &shared, first, Some(resp), &address, &stop));
        if ranged {
            for _ in 1..lines {
                let next = shared.lock().next(lines);
                let Some(i) = next else { break };
                shared.lock().0[i].busy = true;
                work.push(self.segment(f, tmp, &shared, i, None, &address, &stop));
            }
        }
        let mut meter = Meter::new(start);
        let mut result = Ok(());
        let mut saved = Instant::now();
        let mut slow = 0;
        while !work.is_empty() {
            tokio::select! {
                r = work.next() => match r {
                    Some(Ok(())) => {
                        let next = if ranged && result.is_ok() { shared.lock().next(lines) } else { None };
                        if let Some(i) = next {
                            shared.lock().0[i].busy = true;
                            work.push(self.segment(f, tmp, &shared, i, None, &address, &stop));
                        }
                    }
                    Some(Err(Error::Http { status: 429 | 503, .. })) if !work.is_empty() && result.is_ok() && slow < lines => slow += 1,
                    Some(Err(e)) => {
                        if result.is_ok() || matches!(result, Err(Error::Cancelled)) {
                            result = Err(e);
                        }
                        stop.cancel();
                    }
                    None => break,
                },
                _ = tokio::time::sleep(Duration::from_millis(120)) => {}
            }
            let have = shared.lock().done();
            if let Some(speed) = meter.tick(have) {
                let persist = meter.persist();
                self.edit(id, persist, |j| {
                    j.downloaded = base + have;
                    j.speed = speed;
                    j.eta_seconds = (speed > 1.0).then(|| (j.total.saturating_sub(j.downloaded) as f64 / speed) as u64);
                });
            }
            if saved.elapsed() > Duration::from_secs(2) {
                saved = Instant::now();
                shared.lock().save(tmp)?;
            }
        }
        drop(work);
        let map = shared.lock();
        map.save(tmp)?;
        if token.is_cancelled() {
            return Err(Error::Cancelled);
        }
        result?;
        if map.done() != f.size {
            return Err(Error::Network { host, reason: "the connection closed early".into() });
        }
        map.forget(tmp);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn segment(&self, f: &JobFile, tmp: &Path, map: &Arc<Mutex<Map>>, i: usize, first: Option<reqwest::Response>, address: &str, stop: &CancellationToken) -> Result<()> {
        let r = self.segment_inner(f, tmp, map, i, first, address, stop).await;
        map.lock().0[i].busy = false;
        r
    }

    #[allow(clippy::too_many_arguments)]
    async fn segment_inner(&self, f: &JobFile, tmp: &Path, map: &Arc<Mutex<Map>>, i: usize, first: Option<reqwest::Response>, address: &str, stop: &CancellationToken) -> Result<()> {
        use tokio::io::AsyncSeekExt;
        let (mut pos, end) = { let m = map.lock(); (m.0[i].pos, m.0[i].end) };
        let resp = match first {
            Some(r) => r,
            None => {
                let ask = |url: &str| -> Result<_> { Ok(send(self.net.get_file(url)?.header("Range", format!("bytes={pos}-{}", end - 1)))) };
                let r = tokio::select! { _ = stop.cancelled() => return Err(Error::Cancelled), r = ask(address)? => r };
                let r = match r {
                    Err(Error::Http { status: 401 | 403 | 410, .. }) => tokio::select! { _ = stop.cancelled() => return Err(Error::Cancelled), r = ask(&f.url)? => r? },
                    r => r?,
                };
                if !is_range(&r, pos) {
                    return Err(Error::Network { host: host_of(address), reason: "the server sent the wrong part of the file".into() });
                }
                r
            }
        };
        let host = resp.url().host_str().unwrap_or("server").to_string();
        let mut file = tokio::fs::OpenOptions::new().write(true).open(tmp).await?;
        file.seek(std::io::SeekFrom::Start(pos)).await?;
        let mut body = resp.bytes_stream();
        let mut buf: Vec<u8> = Vec::with_capacity(BUFFER + (64 << 10));
        let r = loop {
            let chunk = tokio::select! { _ = stop.cancelled() => break Err(Error::Cancelled), c = body.next() => c };
            let (last, end) = match chunk {
                None => (true, map.lock().0[i].end),
                Some(Err(e)) => break Err(net_err(&host, e)),
                Some(Ok(b)) => {
                    buf.extend_from_slice(&b);
                    (false, map.lock().0[i].end)
                }
            };
            let got = pos + buf.len() as u64;
            if got > f.size {
                break Err(Error::Invalid(format!("{} is larger than the registry said.", f.path)));
            }
            let full = got >= end;
            if full {
                buf.truncate((end - pos) as usize);
            }
            if full || last || buf.len() >= BUFFER {
                if let Err(e) = file.write_all(&buf).await {
                    break Err(disk_err(e));
                }
                if let Err(e) = file.flush().await {
                    break Err(disk_err(e));
                }
                pos += buf.len() as u64;
                buf.clear();
                map.lock().0[i].pos = pos;
            }
            if full {
                break Ok(());
            }
            if last {
                break Err(Error::Network { host: host.clone(), reason: "the connection closed early".into() });
            }
        };
        if !buf.is_empty() && matches!(r, Err(Error::Cancelled | Error::Network { .. })) && file.write_all(&buf).await.is_ok() && file.flush().await.is_ok() {
            map.lock().0[i].pos = pos + buf.len() as u64;
        }
        let synced = file.sync_all().await;
        drop(file);
        r?;
        synced.map_err(disk_err)
    }

    async fn verify(&self, p: &Path, f: &JobFile, token: &CancellationToken) -> Result<()> {
        let (p, size, sum, name, token) = (p.to_path_buf(), f.size, f.sha256.clone(), f.path.clone(), token.clone());
        tokio::task::spawn_blocking(move || {
            use std::io::Read;
            if std::fs::metadata(&p)?.len() != size {
                return Err(Error::Checksum(name));
            }
            if let Some(want) = sum {
                let mut h = Sha256::new();
                let mut file = std::fs::File::open(&p)?;
                let mut buf = vec![0u8; 4 << 20];
                loop {
                    if token.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let n = file.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    h.update(&buf[..n]);
                }
                if hex::encode(h.finalize()) != want {
                    return Err(Error::Checksum(name));
                }
            }
            Ok(())
        })
        .await
        .map_err(|e| Error::Runtime(e.to_string()))?
    }

    fn install(&self, j: &Job) -> Result<()> {
        let paths = |proj: bool| j.files.iter().filter(|f| f.projector == proj).map(|f| target(j, f).map(|p| p.to_string_lossy().to_string())).collect::<Result<Vec<_>>>();
        let files = paths(false)?;
        let first = files.first().ok_or_else(|| Error::Invalid("The download has no model file.".into()))?.clone();
        let meta = gguf::read_file(Path::new(&first))?;
        let store = Store(self.db.clone());
        let old = store.find(&j.key, &j.variant)?;
        store.add(&Installed {
            id: old.map(|o| o.id).unwrap_or_else(new_id),
            key: Some(j.key.clone()),
            variant: Some(j.variant.clone()),
            name: j.name.clone(),
            creator: Some(j.creator.clone()),
            quant: crate::catalog::quant::from_filename(&first).or(meta.quant.clone()),
            path: first,
            projector: paths(true)?.into_iter().next(),
            files,
            origin: j.files.iter().map(|f| FileRef { path: f.path.clone(), size: f.size, sha256: f.sha256.clone() }).collect(),
            size: j.total,
            meta,
            license: j.license.clone(),
            recipe: j.recipe.clone(),
            categories: j.categories.clone(),
            managed: true,
            added_at: now_iso(),
        })
    }

    async fn pull(&self, id: &str, token: &CancellationToken) -> Result<()> {
        let job = self.job(id)?;
        let name = job.ollama.clone().unwrap_or_default();
        let base = self.settings.read().ollama_url.clone();
        if self.net.local_only() {
            return Err(Error::LocalOnly("ollama.com".into()));
        }
        let rb = self.net.server(reqwest::Method::POST, &format!("{base}/api/pull"))?.json(&serde_json::json!({"model": name, "stream": true}));
        let resp = tokio::select! { _ = token.cancelled() => return Err(Error::Cancelled), r = send(rb) => r? };
        let mut layers = HashMap::<String, (u64, u64)>::new();
        let mut meter = Meter::new(0);
        let mut lines = crate::runtime::Lines::new(resp);
        loop {
            let line = tokio::select! { _ = token.cancelled() => return Err(Error::Cancelled), l = lines.next() => l? };
            let Some(line) = line else { return Err(Error::Network { host: "Ollama".into(), reason: "the connection closed early".into() }) };
            let v: serde_json::Value = serde_json::from_str(&line)?;
            if let Some(e) = v["error"].as_str() {
                return Err(Error::Runtime(format!("Ollama: {e}")));
            }
            let status = v["status"].as_str().unwrap_or("");
            if status == "success" {
                return Ok(());
            }
            if let (Some(d), Some(t)) = (v["digest"].as_str(), v["total"].as_u64()) {
                layers.insert(d.into(), (t, v["completed"].as_u64().unwrap_or(0)));
                let (total, done) = layers.values().fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1));
                if let Some(speed) = meter.tick(done) {
                    let persist = meter.persist();
                    self.edit(id, persist, |j| {
                        j.total = j.total.max(total);
                        j.downloaded = done;
                        j.speed = speed;
                        j.error = None;
                        j.state = State::Downloading;
                        j.eta_seconds = (speed > 1.0).then(|| (j.total.saturating_sub(done) as f64 / speed) as u64);
                    });
                }
            } else if status.starts_with("verifying") || status.starts_with("writing") {
                self.edit(id, false, |j| j.state = State::Verifying);
            }
        }
    }
}

const SPLIT: u64 = 32 << 20;
const BUFFER: usize = 1 << 20;

fn is_range(r: &reqwest::Response, from: u64) -> bool {
    r.status().as_u16() == 206 && r.headers().get("content-range").and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with(&format!("bytes {from}-")))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Seg {
    start: u64,
    pos: u64,
    end: u64,
    #[serde(skip)]
    busy: bool,
}

struct Map(Vec<Seg>);

impl Map {
    fn fresh(size: u64) -> Self {
        Self(vec![Seg { start: 0, pos: 0, end: size, busy: false }])
    }
    fn open(tmp: &Path, size: u64) -> Self {
        let len = std::fs::metadata(tmp).map(|m| m.len()).unwrap_or(0);
        if len == 0 || len > size {
            return Self::fresh(size);
        }
        let saved: Option<Vec<Seg>> = std::fs::read(map_path(tmp)).ok().and_then(|b| serde_json::from_slice(&b).ok());
        match saved {
            Some(v) if Self::covers(&v, size) => Self(v),
            Some(_) => Self::fresh(size),
            None => Self(vec![Seg { start: 0, pos: len, end: size, busy: false }]),
        }
    }
    fn covers(v: &[Seg], size: u64) -> bool {
        let mut v: Vec<_> = v.iter().collect();
        v.sort_by_key(|s| s.start);
        v.iter().all(|s| s.start <= s.pos && s.pos <= s.end) && v.first().is_some_and(|s| s.start == 0) && v.last().is_some_and(|s| s.end == size) && v.windows(2).all(|w| w[0].end == w[1].start)
    }
    fn done(&self) -> u64 {
        self.0.iter().map(|s| s.pos - s.start).sum()
    }
    fn next(&mut self, lines: usize) -> Option<usize> {
        if let Some(i) = self.0.iter().position(|s| !s.busy && s.pos < s.end) {
            return Some(i);
        }
        if lines < 2 {
            return None;
        }
        let i = (0..self.0.len()).max_by_key(|i| self.0[*i].end - self.0[*i].pos)?;
        let s = &mut self.0[i];
        if s.end - s.pos < SPLIT / 2 {
            return None;
        }
        let mid = s.pos + (s.end - s.pos) / 2;
        let end = std::mem::replace(&mut s.end, mid);
        self.0.push(Seg { start: mid, pos: mid, end, busy: false });
        Some(self.0.len() - 1)
    }
    fn save(&self, tmp: &Path) -> Result<()> {
        if self.0.len() == 1 && std::fs::metadata(tmp).is_ok_and(|m| m.len() == self.0[0].pos) {
            self.forget(tmp);
            return Ok(());
        }
        let new = map_path(tmp).with_extension("new");
        std::fs::write(&new, serde_json::to_vec(&self.0)?).map_err(disk_err)?;
        Ok(std::fs::rename(&new, map_path(tmp))?)
    }
    fn forget(&self, tmp: &Path) {
        let _ = std::fs::remove_file(map_path(tmp));
    }
}

fn map_path(tmp: &Path) -> PathBuf {
    let mut s = tmp.as_os_str().to_owned();
    s.push(".map");
    s.into()
}

fn disk_err(e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::StorageFull { Error::Invalid("The drive is full. Free some space, then resume.".into()) } else { e.into() }
}

pub fn check_space(dir: &Path, need: u64) -> Result<()> {
    match crate::hardware::free_space(dir) {
        Some(free) if need + crate::compat::DISK_MARGIN > free => Err(Error::DiskFull { needed: human_bytes(need + crate::compat::DISK_MARGIN), free: human_bytes(free) }),
        _ => Ok(()),
    }
}

fn left_message(left: &[PathBuf]) -> Option<String> {
    let names = left.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
    (!left.is_empty()).then(|| format!("Another program is using {names}, so it is still on your drive. Close that program, then remove this entry to try again."))
}

fn part(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".part");
    s.into()
}

fn target(j: &Job, f: &JobFile) -> Result<PathBuf> {
    if j.dir.is_empty() || !Path::new(&j.dir).is_absolute() || !hf::valid_file_path(&f.path) {
        return Err(Error::Invalid(format!("Unsafe file name in this repository: {}", f.path)));
    }
    Ok(f.path.split('/').fold(PathBuf::from(&j.dir), |p, s| p.join(s)))
}

fn bytes_on_disk(j: &Job) -> u64 {
    if j.ollama.is_some() {
        return j.downloaded;
    }
    j.files
        .iter()
        .map(|f| if f.done { f.size } else { target(j, f).ok().filter(|p| part(p).is_file()).map(|p| Map::open(&part(&p), f.size).done()).unwrap_or(0) })
        .sum()
}

struct Meter {
    last: Instant,
    bytes: u64,
    speed: f64,
    saved: Instant,
}
impl Meter {
    fn new(bytes: u64) -> Self {
        Self { last: Instant::now(), bytes, speed: 0.0, saved: Instant::now() }
    }
    fn tick(&mut self, now: u64) -> Option<f64> {
        let dt = self.last.elapsed().as_secs_f64();
        if dt < 0.3 {
            return None;
        }
        let v = now.saturating_sub(self.bytes) as f64 / dt;
        self.speed = if self.speed == 0.0 { v } else { self.speed * 0.8 + v * 0.2 };
        self.last = Instant::now();
        self.bytes = now;
        Some(self.speed)
    }
    fn persist(&mut self) -> bool {
        let due = self.saved.elapsed().as_secs() >= 5;
        if due {
            self.saved = Instant::now();
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_cover_the_file() {
        let size = 1u64 << 30;
        let mut m = Map::fresh(size);
        for _ in 0..8 {
            let i = m.next(8).unwrap();
            m.0[i].busy = true;
        }
        assert_eq!(m.0.len(), 8);
        assert!(Map::covers(&m.0, size));
        for s in &mut m.0 {
            s.pos = s.end;
        }
        assert_eq!((m.done(), m.next(8)), (size, None));
    }
    #[test]
    fn bookkeeping_survives_and_distrusts_damage() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.part");
        std::fs::write(&p, vec![0u8; 100]).unwrap();
        assert_eq!(Map::open(&p, 1000).done(), 100);
        let m = Map(vec![Seg { start: 0, pos: 40, end: 50, busy: false }, Seg { start: 50, pos: 60, end: 100, busy: false }]);
        m.save(&p).unwrap();
        assert_eq!(Map::open(&p, 100).done(), 50);
        std::fs::write(map_path(&p), br#"[{"start":0,"pos":90,"end":50}]"#).unwrap();
        assert_eq!(Map::open(&p, 100).done(), 0);
    }
}
