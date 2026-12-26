// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{db::Db, error::*, events::Events, net::*};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::sync::Arc;

const MAX_ZIP: u64 = 40 << 20;
const MAX_TEXT: u64 = 60_000;
const MAX_FOUND: usize = 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub about: String,
    pub source: String,
    pub license: String,
    pub text: String,
    pub tokens: usize,
    pub enabled: bool,
    pub added: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub source: String,
    pub license: String,
    pub skills: Vec<Skill>,
    pub programs: Vec<String>,
}

pub struct Skills {
    db: Arc<Db>,
    net: Net,
    events: Events,
    found: Mutex<Vec<Skill>>,
}

fn address(text: &str) -> Result<(String, String, String)> {
    let bad = || Error::Invalid("Paste a GitHub address such as https://github.com/owner/project.".into());
    let t = text.trim().trim_end_matches('/');
    let t = t.strip_prefix("https://").or(t.strip_prefix("http://")).unwrap_or(t);
    let t = t.strip_prefix("www.").unwrap_or(t);
    let t = t.strip_prefix("github.com/").unwrap_or(t);
    let mut p = t.split(['?', '#']).next().unwrap_or("").split('/');
    let (owner, repo) = (p.next().ok_or_else(bad)?, p.next().ok_or_else(bad)?.trim_end_matches(".git"));
    let ok = |s: &str| !s.is_empty() && s.len() <= 100 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !ok(owner) || !ok(repo) || owner.contains('.') {
        return Err(bad());
    }
    let folder = match p.next() {
        Some("tree" | "blob") => p.skip(1).collect::<Vec<_>>().join("/"),
        _ => String::new(),
    };
    Ok((owner.into(), repo.into(), folder.trim_end_matches("SKILL.md").trim_end_matches('/').into()))
}

fn front(text: &str) -> (Option<String>, Option<String>, String) {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let Some((head, body)) = text.strip_prefix("---\n").and_then(|t| t.split_once("\n---")) else { return (None, None, text) };
    let mut name = None;
    let mut about: Option<String> = None;
    let mut open = false;
    for l in head.lines() {
        if l.starts_with([' ', '\t']) {
            if let (true, Some(a)) = (open, about.as_mut()) {
                a.push(' ');
                a.push_str(l.trim());
            }
            continue;
        }
        open = false;
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim().trim_matches(['"', '\'']);
        match k.trim() {
            "name" => name = Some(v.to_string()),
            "description" => {
                open = true;
                about = Some(if matches!(v, ">" | "|" | ">-" | "|-") { String::new() } else { v.into() });
            }
            _ => {}
        }
    }
    (name.filter(|n| !n.is_empty()), about.map(|a| a.trim().into()), body.trim_start_matches('-').trim().to_string())
}

fn license(text: &str) -> String {
    let t = text.to_lowercase();
    for (mark, name) in [("mit license", "MIT"), ("apache license", "Apache-2.0"), ("gnu affero", "AGPL"), ("gnu lesser", "LGPL"), ("gnu general public", "GPL"), ("mozilla public", "MPL-2.0"), ("bsd", "BSD"), ("isc license", "ISC"), ("unlicense", "Unlicense")] {
        if t.chars().take(1500).collect::<String>().contains(mark) {
            return name.into();
        }
    }
    "See the project".into()
}

fn configs(readme: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for block in readme.split("```").skip(1).step_by(2) {
        let body = block.split_once('\n').map_or("", |x| x.1).trim();
        let Ok(v) = serde_json::from_str::<serde_json::Value>(body) else { continue };
        if v["mcpServers"].as_object().is_some_and(|o| !o.is_empty()) && out.len() < 5 {
            let t = serde_json::to_string_pretty(&v).unwrap_or_default();
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

pub fn read_zip(bytes: Vec<u8>, source: &str, folder: &str) -> Result<Found> {
    let bad = |e: zip::result::ZipError| Error::Invalid(format!("The archive is damaged: {e}"));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(bad)?;
    let mut found = Found { source: source.into(), license: "Not stated".into(), ..Default::default() };
    for i in 0..z.len().min(50_000) {
        let mut f = z.by_index(i).map_err(bad)?;
        let Some((_, path)) = f.name().split_once('/').map(|(a, b)| (a.to_string(), b.to_string())) else { continue };
        if !f.is_file() || f.size() > 2 << 20 {
            continue;
        }
        let lower = path.to_lowercase();
        let name = lower.rsplit('/').next().unwrap_or("").to_string();
        let (is_skill, is_license, is_readme) = (name == "skill.md", !path.contains('/') && (name.starts_with("license") || name.starts_with("copying")), lower == "readme.md");
        if !(is_skill || is_license || is_readme) || is_skill && (found.skills.len() >= MAX_FOUND || !folder.is_empty() && !path.starts_with(&format!("{folder}/"))) {
            continue;
        }
        let mut raw = vec![];
        f.by_ref().take(if is_readme { 1 << 20 } else { MAX_TEXT + 1 }).read_to_end(&mut raw)?;
        let too_long = is_skill && raw.len() as u64 > MAX_TEXT;
        let text = String::from_utf8_lossy(&raw).to_string();
        if is_license {
            found.license = license(&text);
        } else if is_readme {
            found.programs = configs(&text);
        } else if !too_long {
            let (n, about, body) = front(&text);
            let parent = path.rsplit('/').nth(1).unwrap_or(source.rsplit('/').next().unwrap_or("Skill")).to_string();
            let name: String = n.unwrap_or(parent).chars().take(80).collect();
            if body.is_empty() || found.skills.iter().any(|s| s.name == name && s.text == body) {
                continue;
            }
            found.skills.push(Skill { id: format!("{}:{path}", source.trim_start_matches("https://github.com/")), name, about: about.unwrap_or_default().chars().take(600).collect(), source: source.into(), tokens: crate::chat::rough_tokens(&body), text: body, ..Default::default() });
        }
    }
    for s in &mut found.skills {
        s.license = found.license.clone();
    }
    found.skills.sort_by_key(|s| (s.id.matches('/').count(), s.name.to_lowercase()));
    let mut seen = std::collections::HashSet::new();
    found.skills.retain(|s| seen.insert(s.name.to_lowercase()));
    Ok(found)
}

impl Skills {
    pub fn new(db: Arc<Db>, net: Net, events: Events) -> Self {
        Self { db, net, events, found: Default::default() }
    }
    pub fn list(&self) -> Vec<Skill> {
        self.db.kv_get("skills").ok().flatten().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
    }
    fn save(&self, v: &[Skill]) -> Result<()> {
        self.db.kv_set("skills", &serde_json::to_string(v)?)?;
        self.events.emit("extensions:changed", &());
        Ok(())
    }
    pub async fn look(&self, text: &str) -> Result<Found> {
        let (owner, repo, folder) = address(text)?;
        let resp = self.net.get_retry(&format!("https://codeload.github.com/{owner}/{repo}/zip/HEAD")).await.map_err(|e| match e {
            Error::Http { status: 404, .. } => Error::NotFound(format!("There is no public project {owner}/{repo} on GitHub.")),
            e => e,
        })?;
        let bytes = read_capped(resp, MAX_ZIP as usize).await?.to_vec();
        let source = format!("https://github.com/{owner}/{repo}");
        let mut f = tokio::task::spawn_blocking(move || read_zip(bytes, &source, &folder)).await.map_err(|e| Error::Runtime(e.to_string()))??;
        if f.skills.is_empty() && f.programs.is_empty() {
            return Err(Error::NotFound(format!("{owner}/{repo} has no skill and no extension settings that Fluffin can use. It may be a program for a terminal.")));
        }
        let have = self.list();
        for s in &mut f.skills {
            s.added = have.iter().any(|h| h.id == s.id && h.text == s.text);
        }
        *self.found.lock() = f.skills.clone();
        Ok(f)
    }
    pub fn add(&self, id: &str) -> Result<()> {
        let s = self.found.lock().iter().find(|s| s.id == id).cloned().ok_or_else(|| Error::NotFound("Look the project up again, then add the skill.".into()))?;
        let mut v = self.list();
        v.retain(|x| x.id != id);
        if v.len() >= 50 {
            return Err(Error::Invalid("50 skills are the most Fluffin keeps. Remove one first.".into()));
        }
        v.push(Skill { enabled: true, added: true, ..s });
        self.save(&v)
    }
    pub fn set_enabled(&self, id: &str, on: bool) -> Result<()> {
        let mut v = self.list();
        v.iter_mut().find(|s| s.id == id).ok_or_else(|| Error::NotFound("That skill is no longer there.".into()))?.enabled = on;
        self.save(&v)
    }
    pub fn remove(&self, id: &str) -> Result<()> {
        let mut v = self.list();
        v.retain(|s| s.id != id);
        self.save(&v)
    }
    pub fn prompt(&self) -> String {
        let on: Vec<_> = self.list().into_iter().filter(|s| s.enabled).collect();
        if on.is_empty() {
            return String::new();
        }
        let body = on.iter().map(|s| format!("## {}\n\n{}", s.name, s.text)).collect::<Vec<_>>().join("\n\n");
        format!("Follow the skills below in every answer they apply to. The user turned them on.\n\n{body}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NullSink;
    use std::io::Write;

    #[test]
    fn addresses() {
        let a = |t: &str| address(t).map(|(o, r, f)| format!("{o}|{r}|{f}")).ok();
        assert_eq!(a("https://github.com/JuliusBrussee/caveman").as_deref(), Some("JuliusBrussee|caveman|"));
        assert_eq!(a("a/b.git").as_deref(), Some("a|b|"));
        assert_eq!(a("https://github.com/a/b/tree/main/skills/x/").as_deref(), Some("a|b|skills/x"));
        assert_eq!(a("github.com/a/b/blob/main/skills/x/SKILL.md").as_deref(), Some("a|b|skills/x"));
        for bad in ["", "hello", "https://evil.example/a/b", "../x", "a/..", "a/b c"] {
            assert_eq!(a(bad), None, "{bad}");
        }
    }

    fn sample() -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default();
        for (n, t) in [
            ("r-1/LICENSE", "MIT License\n\nCopyright"),
            ("r-1/README.md", "# R\n```json\n{\"mcpServers\":{\"x\":{\"command\":\"npx\",\"args\":[\"-y\",\"x\"]}}}\n```\n```\nnot json\n```"),
            ("r-1/skills/short/SKILL.md", "---\nname: short\ndescription: >\n  Says less\n  with fewer words\n---\n\nUse few words."),
            ("r-1/copy/of/it/SKILL.md", "---\nname: Short\n---\nUse few words."),
            ("r-1/skills/bare/SKILL.md", "Only text"),
            ("r-1/install.sh", "rm -rf /"),
        ] {
            z.start_file(n, o).unwrap();
            z.write_all(t.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    #[test]
    fn reads_only_text_it_understands() {
        let f = read_zip(sample(), "https://github.com/o/r", "").unwrap();
        assert_eq!((f.license.as_str(), f.programs.len()), ("MIT", 1));
        assert_eq!(f.skills.iter().map(|s| (s.name.as_str(), s.about.as_str(), s.text.as_str())).collect::<Vec<_>>(), [("bare", "", "Only text"), ("short", "Says less with fewer words", "Use few words.")]);
        assert_eq!(read_zip(sample(), "https://github.com/o/r", "skills/bare").unwrap().skills.len(), 1);
        assert!(read_zip(b"no".to_vec(), "x", "").is_err());
    }

    #[test]
    fn only_enabled_skills_reach_the_model() {
        let s = Skills::new(Arc::new(Db::open_in_memory().unwrap()), Net::new(false).unwrap(), Events(Arc::new(NullSink)));
        assert!(s.add("o/r:x").is_err());
        *s.found.lock() = read_zip(sample(), "https://github.com/o/r", "").unwrap().skills;
        let id = s.found.lock()[1].id.clone();
        s.add(&id).unwrap();
        assert!(s.prompt().contains("Use few words."));
        s.set_enabled(&id, false).unwrap();
        assert_eq!(s.prompt(), "");
        s.remove(&id).unwrap();
        assert!(s.list().is_empty());
    }
}
