//! Settings: a single validated document stored in SQLite. Every field is clamped on
//! the way in, so a hand-edited or outdated database cannot put the app in a bad state.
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
    // Appearance
    pub theme: String,
    pub animation: String,
    pub ui_scale: f64,
    // Models
    pub models_dir: String,
    pub default_model: Option<String>,
    pub default_runtime: String,
    pub auto_refresh_hours: u32,
    pub max_parallel_downloads: u32,
    pub notify_downloads: bool,
    // Performance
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
    // Privacy
    pub local_only: bool,
    pub save_history: bool,
    // Application
    /// Install the engine without asking when it is missing.
    pub auto_setup: bool,
    /// Show the furry companion.
    pub companion: bool,
    /// Read replies aloud.
    pub voice_on: bool,
    pub voice: String,
    pub voice_speed: f64,
    pub voice_volume: f64,
    pub update_repo: String,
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
            auto_setup: true,
            companion: true,
            voice_on: false,
            voice: "F2".into(),
            voice_speed: 1.05,
            voice_volume: 0.9,
            update_repo: option_env!("MUSE_UPDATE_REPO").unwrap_or("").into(),
            onboarded: false,
        }
    }
}

fn one_of(v: &mut String, allowed: &[&str]) {
    if !allowed.contains(&v.as_str()) {
        *v = allowed[0].into();
    }
}

/// Accept only a plain http(s) origin: no credentials, query or fragment.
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
        one_of(&mut self.default_runtime, &["auto", "ollama", "llamacpp"]);
        one_of(&mut self.voice, &["F2", "F1", "F3", "F4", "F5", "M1", "M2", "M3", "M4", "M5"]);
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
        self.update_repo = self.update_repo.trim().to_string();
        if !self.update_repo.is_empty() && !crate::catalog::hf::valid_repo_id(&self.update_repo) {
            return Err(Error::Invalid("The update repository must look like owner/name.".into()));
        }
        Ok(self)
    }
}

/// Only a file actually named llama-server may be configured as the runtime, so the
/// setting cannot be used to launch an arbitrary program.
pub fn check_llama_server_path(p: &str) -> Result<()> {
    let path = PathBuf::from(p);
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ok = if cfg!(windows) { name == "llama-server.exe" } else { name == "llama-server" };
    if !path.is_absolute() || !ok {
        return Err(Error::Invalid("Choose the llama-server program from a llama.cpp release.".into()));
    }
    Ok(())
}

pub fn load(db: &Db) -> Settings {
    let raw: Option<String> = db.kv_get("settings").ok().flatten();
    raw.and_then(|s| serde_json::from_str::<Settings>(&s).map_err(|e| tracing::warn!("settings unreadable: {e}")).ok())
        .and_then(|s| s.validate().map_err(|e| tracing::warn!("settings invalid: {e}")).ok())
        .unwrap_or_default()
}

pub fn save(db: &Db, s: &Settings) -> Result<()> {
    db.kv_set("settings", &serde_json::to_string(s)?)
}

#[cfg(test)]
mod tests {
    use super::*;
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
