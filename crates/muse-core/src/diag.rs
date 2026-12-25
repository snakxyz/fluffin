//! Local log files. They hold technical events only: never prompts, replies or keys.
//! Nothing is sent anywhere.
use crate::error::*;
use parking_lot::Mutex;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX: u64 = 2 << 20;

struct Rotating {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

impl Write for Rotating {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.size + b.len() as u64 > MAX {
            self.file = None; // Windows cannot rename an open file
            let _ = std::fs::rename(&self.path, self.path.with_extension("old.log"));
            self.size = 0;
        }
        if self.file.is_none() {
            self.file = Some(OpenOptions::new().create(true).append(true).open(&self.path)?);
        }
        if let Some(f) = &mut self.file {
            f.write_all(b)?;
        }
        self.size += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.as_mut().map_or(Ok(()), |f| f.flush())
    }
}

struct Shared(&'static Mutex<Rotating>);
impl Write for Shared {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.lock().flush()
    }
}

pub fn init(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("muse.log");
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let w: &'static Mutex<Rotating> = Box::leak(Box::new(Mutex::new(Rotating { path, file: None, size })));
    let filter = tracing_subscriber::EnvFilter::new("warn,muse_core=info,muse_ai=info");
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(move || Shared(w)).try_init();
    std::panic::set_hook(Box::new(|p| tracing::error!("internal error: {p}")));
    Ok(())
}

pub fn tail(dir: &Path, lines: usize) -> Result<Vec<String>> {
    let s = match std::fs::read(dir.join("muse.log")) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let v: Vec<&str> = s.lines().collect();
    Ok(v[v.len().saturating_sub(lines)..].iter().map(|l| redact(l)).collect())
}

/// Replace the user's home folder, which usually contains their name.
pub fn redact(s: &str) -> String {
    match crate::util::home_dir().map(|h| h.to_string_lossy().to_string()).filter(|h| h.len() > 3) {
        Some(h) => s.replace(&h.replace('\\', "\\\\"), "~").replace(&h, "~"),
        None => s.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotates_and_redacts() {
        let d = tempfile::tempdir().unwrap();
        let mut r = Rotating { path: d.path().join("muse.log"), file: None, size: 0 };
        let line = vec![b'x'; 1 << 20];
        for _ in 0..5 {
            r.write_all(&line).unwrap();
        }
        assert!(std::fs::metadata(d.path().join("muse.log")).unwrap().len() <= MAX);
        assert!(d.path().join("muse.old.log").exists());
        let h = crate::util::home_dir().unwrap();
        if h.to_string_lossy().len() > 3 {
            assert_eq!(redact(&format!("{}/x", h.display())), "~/x");
        }
    }
}
