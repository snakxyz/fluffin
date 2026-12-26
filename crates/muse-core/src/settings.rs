// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::{db::Db, error::*};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomServer {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub animation: String,
    pub ui_scale: f64,
    pub models_dir: String,
    pub default_model: Option<String>,
    pub default_runtime: String,
    pub auto_refresh_hours: u32,
    pub max_parallel_downloads: u32,
    pub notify_downloads: bool,
    pub gpu_offload: String,
    pub gpu_layers: u32,
    pub cpu_threads: u32,
    pub default_context: u32,
    pub max_context: u32,
    pub ram_reserve_gb: f64,
    pub vram_reserve_gb: f64,
    pub keep_loaded_minutes: u32,
    pub ollama_url: String,
    pub llama_server_path: Option<String>,
    pub lmstudio_url: String,
    pub custom_servers: Vec<CustomServer>,
    pub local_only: bool,
    pub save_history: bool,
    pub hide_from_capture: bool,
    pub blur_unfocused: bool,
    pub delete_after_days: u32,
    pub clear_on_exit: bool,
    pub strip_metadata: bool,
    pub proxy: String,
    pub thinking: String,
    pub connections: u32,
    pub welcome: bool,
    pub auto_setup: bool,
    pub companion: bool,
    pub read_aloud: bool,
    pub simple: bool,
    pub pombo_key: Option<String>,
    pub talk_key: Option<String>,
    pub stay: bool,
    pub say_reminders: bool,
    pub fur: String,
    pub hat: String,
    pub voice_mood: String,
    pub call_model: Option<String>,
    pub voice: String,
    pub voice_speed: f64,
    pub voice_volume: f64,
    pub check_updates: bool,
    pub text_key: Option<String>,
    pub memory: bool,
    pub web_search: bool,
    pub use_pc: bool,
    pub exact: bool,
    pub instructions: String,
    pub playful: bool,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            animation: "full".into(),
            ui_scale: 1.0,
            models_dir: String::new(),
            default_model: None,
            default_runtime: "auto".into(),
            auto_refresh_hours: 24,
            max_parallel_downloads: 2,
            notify_downloads: true,
            gpu_offload: "auto".into(),
            gpu_layers: 20,
            cpu_threads: 0,
            default_context: 4096,
            max_context: 32768,
            ram_reserve_gb: 3.0,
            vram_reserve_gb: 0.8,
            keep_loaded_minutes: 10,
            ollama_url: "http://127.0.0.1:11434".into(),
            llama_server_path: None,
            lmstudio_url: "http://127.0.0.1:1234".into(),
            custom_servers: vec![],
            local_only: false,
            save_history: true,
            hide_from_capture: false,
            blur_unfocused: false,
            delete_after_days: 0,
            clear_on_exit: false,
            strip_metadata: true,
            proxy: String::new(),
            thinking: "quick".into(),
            connections: 8,
            welcome: true,
            auto_setup: true,
            companion: true,
            read_aloud: false,
            simple: true,
            pombo_key: Some("Ctrl+Shift+Space".into()),
            talk_key: None,
            stay: false,
            say_reminders: true,
            fur: "honey".into(),
            hat: "none".into(),
            voice_mood: "natural".into(),
            call_model: None,
            voice: "pombo".into(),
            voice_speed: 1.05,
            voice_volume: 0.9,
            check_updates: false,
            text_key: Some("Ctrl+Shift+KeyE".into()),
            memory: true,
            web_search: false,
            use_pc: false,
            exact: false,
            instructions: String::new(),
            playful: true,
            onboarded: false,
        }
    }
}

fn one_of(v: &mut String, allowed: &[&str]) {
    if !allowed.contains(&v.as_str()) {
        *v = allowed[0].into();
    }
}

pub fn clean_server_url(s: &str) -> Result<String> {
    let bad = |why: &str| Error::Invalid(format!("\"{s}\" is not a usable server address: {why}"));
    let u = url::Url::parse(s.trim()).map_err(|e| bad(&e.to_string()))?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err(bad("it must start with http:// or https://"));
    }
    if u.host_str().is_none() || !u.username().is_empty() || u.password().is_some() {
        return Err(bad("it needs a host and must not contain a username or password"));
    }
    if u.query().is_some() || u.fragment().is_some() {
        return Err(bad("remove everything after ? or #"));
    }
    let s = u.as_str().trim_end_matches('/');
    Ok(s.strip_suffix("/v1").unwrap_or(s).to_string())
}

pub fn clean_proxy(s: &str) -> Result<String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let bad = || Error::Invalid("A proxy looks like socks5h://127.0.0.1:9050 or http://127.0.0.1:8080.".into());
    let u = url::Url::parse(s).map_err(|_| bad())?;
    if !matches!(u.scheme(), "socks5" | "socks5h" | "http" | "https") || u.host_str().is_none_or(str::is_empty) || u.port_or_known_default().is_none() || u.query().is_some() || u.fragment().is_some() || !matches!(u.path(), "" | "/") {
        return Err(bad());
    }
    Ok(s.trim_end_matches('/').replacen("socks5://", "socks5h://", 1))
}

pub fn is_loopback(url: &str) -> bool {
    match url::Url::parse(url).ok().as_ref().and_then(|u| u.host()) {
        Some(url::Host::Ipv4(a)) => a.is_loopback(),
        Some(url::Host::Ipv6(a)) => a.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

impl Settings {
    pub fn validate(mut self) -> Result<Self> {
        one_of(&mut self.theme, &["dark", "light", "system"]);
        one_of(&mut self.animation, &["full", "reduced", "off"]);
        one_of(&mut self.gpu_offload, &["auto", "max", "custom", "off"]);
        one_of(&mut self.fur, &["honey", "peach", "rose", "lilac", "sky", "mint", "snow", "coal"]);
        one_of(&mut self.hat, &["none", "beanie", "party", "top", "crown", "flower", "bow", "headphones", "chef", "cowboy", "wizard", "santa"]);
        one_of(&mut self.voice_mood, &["natural", "lively", "gentle"]);
        one_of(&mut self.thinking, &["quick", "short", "full"]);
        self.connections = self.connections.clamp(1, 16);
        self.delete_after_days = self.delete_after_days.min(3650);
        self.instructions = self.instructions.trim().chars().filter(|c| *c == '\n' || !c.is_control()).take(4000).collect();
        self.proxy = clean_proxy(&self.proxy)?;
        one_of(&mut self.default_runtime, &["auto", "ollama", "llamacpp"]);
        one_of(&mut self.voice, &["pombo", "F1", "F2", "F3", "F4", "F5", "M1", "M2", "M3", "M4", "M5"]);
        self.voice_speed = if self.voice_speed.is_finite() { self.voice_speed.clamp(0.8, 1.3) } else { 1.05 };
        self.voice_volume = if self.voice_volume.is_finite() { self.voice_volume.clamp(0.0, 1.0) } else { 0.9 };
        self.ui_scale = if self.ui_scale.is_finite() { self.ui_scale.clamp(0.8, 1.5) } else { 1.0 };
        self.auto_refresh_hours = self.auto_refresh_hours.min(24 * 30);
        self.max_parallel_downloads = self.max_parallel_downloads.clamp(1, 4);
        self.gpu_layers = self.gpu_layers.min(999);
        self.cpu_threads = self.cpu_threads.min(256);
        self.max_context = self.max_context.clamp(2048, 1_048_576);
        self.default_context = self.default_context.clamp(512, self.max_context);
        self.ram_reserve_gb = if self.ram_reserve_gb.is_finite() { self.ram_reserve_gb.clamp(1.0, 64.0) } else { 3.0 };
        self.vram_reserve_gb = if self.vram_reserve_gb.is_finite() { self.vram_reserve_gb.clamp(0.0, 16.0) } else { 0.8 };
        self.keep_loaded_minutes = self.keep_loaded_minutes.min(24 * 60);
        self.ollama_url = clean_server_url(&self.ollama_url)?;
        self.lmstudio_url = clean_server_url(&self.lmstudio_url)?;
        if self.custom_servers.len() > 10 {
            return Err(Error::Invalid("At most 10 custom servers are supported.".into()));
        }
        for s in &mut self.custom_servers {
            s.url = clean_server_url(&s.url)?;
            s.name = s.name.trim().chars().take(60).collect();
            if s.name.is_empty() {
                s.name = s.url.clone();
            }
            if s.id.is_empty() || !s.id.chars().all(|c| c.is_ascii_alphanumeric()) {
                s.id = crate::util::new_id()[..8].into();
            }
        }
        if !self.models_dir.is_empty() && !PathBuf::from(&self.models_dir).is_absolute() {
            return Err(Error::Invalid("The model folder must be a full path.".into()));
        }
        self.llama_server_path = self.llama_server_path.filter(|p| !p.trim().is_empty());
        if let Some(p) = &self.llama_server_path {
            check_llama_server_path(p)?;
        }
        Ok(self)
    }
}

pub fn check_llama_server_path(p: &str) -> Result<()> {
    let path = PathBuf::from(p);
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ok = if cfg!(windows) { name == "llama-server.exe" } else { name == "llama-server" };
    if !path.is_absolute() || !ok {
        return Err(Error::Invalid("Choose the llama-server program from a llama.cpp release.".into()));
    }
    Ok(())
}

fn own_voice(db: &Db, mut s: Settings) -> Settings {
    if !matches!(db.kv_get("own-voice"), Ok(None)) {
        return s;
    }
    s.voice = "pombo".into();
    if let Err(e) = save(db, &s).and_then(|_| db.kv_set("own-voice", "1")) {
        tracing::warn!("the new voice was not saved: {e}");
    }
    s
}
pub fn load(db: &Db) -> Settings {
    let raw: Option<String> = db.kv_get("settings").ok().flatten();
    if raw.is_none() {
        let _ = db.kv_set("own-voice", "1");
    }
    raw.and_then(|s| serde_json::from_str::<Settings>(&s).map_err(|e| tracing::warn!("settings unreadable: {e}")).ok())
        .and_then(|s| s.validate().map_err(|e| tracing::warn!("settings invalid: {e}")).ok())
        .map(|s| own_voice(db, s))
        .unwrap_or_default()
}

pub fn save(db: &Db, s: &Settings) -> Result<()> {
    db.kv_set("settings", &serde_json::to_string(s)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn his_own_voice_comes_once_and_a_later_choice_stays() {
        let db = Db::open_in_memory().unwrap();
        save(&db, &Settings { voice: "F2".into(), hat: "crown".into(), ..Default::default() }).unwrap();
        let s = load(&db);
        assert_eq!((s.voice.as_str(), s.hat.as_str()), ("pombo", "crown"));
        save(&db, &Settings { voice: "F4".into(), ..s }).unwrap();
        assert_eq!(load(&db).voice, "F4");
        let new = Db::open_in_memory().unwrap();
        assert_eq!(load(&new).voice, "pombo");
        save(&new, &Settings { voice: "F1".into(), ..Default::default() }).unwrap();
        assert_eq!(load(&new).voice, "F1");
    }
    #[test]
    fn clamps_and_rejects() {
        let s = Settings { theme: "neon".into(), ui_scale: 99.0, max_parallel_downloads: 0, default_context: 9_999_999, ..Default::default() }.validate().unwrap();
        assert_eq!((s.theme.as_str(), s.ui_scale, s.max_parallel_downloads), ("dark", 1.5, 1));
        assert_eq!(s.default_context, s.max_context);
        assert!(Settings { ollama_url: "file:///etc/passwd".into(), ..Default::default() }.validate().is_err());
        assert!(Settings { ollama_url: "http://u:p@host".into(), ..Default::default() }.validate().is_err());
        assert!(Settings { llama_server_path: Some("C:\\Windows\\System32\\cmd.exe".into()), ..Default::default() }.validate().is_err());
        assert!(Settings { models_dir: "relative/dir".into(), ..Default::default() }.validate().is_err());
    }
    #[test]
    fn proxies() {
        assert_eq!(clean_proxy(" socks5://127.0.0.1:9050/ ").unwrap(), "socks5h://127.0.0.1:9050");
        assert_eq!(clean_proxy("").unwrap(), "");
        for bad in ["127.0.0.1:9050", "ftp://a:1", "socks5h://", "http://a:1/x", "javascript:1"] {
            assert!(clean_proxy(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn loopback() {
        assert!(is_loopback("http://127.0.0.1:1") && is_loopback("http://localhost:1") && is_loopback("http://[::1]:1"));
        assert!(!is_loopback("http://localhost.evil.com") && !is_loopback("http://192.168.1.2"));
        assert_eq!(clean_server_url("http://localhost:1234/v1/").unwrap(), "http://localhost:1234");
    }
    #[test]
    fn persists_and_survives_unknown_fields() {
        let db = Db::open_in_memory().unwrap();
        save(&db, &Settings { theme: "light".into(), ..Default::default() }).unwrap();
        assert_eq!(load(&db).theme, "light");
        db.kv_set("settings", r#"{"theme":"system","someFutureField":1}"#).unwrap();
        assert_eq!(load(&db).theme, "system");
        db.kv_set("settings", "not json").unwrap();
        assert_eq!(load(&db), Settings::default());
    }
}
