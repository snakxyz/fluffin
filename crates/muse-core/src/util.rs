use std::path::{Path, PathBuf};

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

pub fn human_bytes(b: u64) -> String {
    const G: f64 = 1024.0 * 1024.0 * 1024.0;
    let f = b as f64;
    if f >= G * 1024.0 {
        format!("{:.1} TB", f / G / 1024.0)
    } else if f >= G {
        format!("{:.1} GB", f / G)
    } else {
        format!("{:.0} MB", f / 1024.0 / 1024.0)
    }
}

/// A child process command that never flashes a console window on Windows and is
/// always given an argument vector, never a shell string.
pub fn quiet_command(program: impl AsRef<std::ffi::OsStr>) -> tokio::process::Command {
    command(program, 0)
}
/// The same, but other programs come first, so the computer stays usable while a model works.
pub fn background_command(program: impl AsRef<std::ffi::OsStr>) -> tokio::process::Command {
    command(program, 0x4000) // BELOW_NORMAL_PRIORITY_CLASS
}
fn command(program: impl AsRef<std::ffi::OsStr>, _flags: u32) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | _flags); // CREATE_NO_WINDOW
    }
    let mut c = tokio::process::Command::from(c);
    c.kill_on_drop(true);
    c
}

/// Find an executable on PATH without running it.
pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&file))
        .find(|p| p.is_file())
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Compare paths after resolving links, so `C:\Models\..\Windows` cannot pass for a child of `C:\Models`.
pub fn is_inside(child: &Path, parent: &Path) -> bool {
    match (child.canonicalize(), parent.canonicalize()) {
        (Ok(c), Ok(p)) => c != p && c.starts_with(p),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inside_rejects_traversal() {
        let d = tempfile::tempdir().unwrap();
        let models = d.path().join("models");
        std::fs::create_dir(&models).unwrap();
        std::fs::write(models.join("a.gguf"), b"x").unwrap();
        std::fs::write(d.path().join("secret"), b"x").unwrap();
        assert!(is_inside(&models.join("a.gguf"), &models));
        assert!(!is_inside(&models.join("../secret"), &models));
        assert!(!is_inside(&models, &models));
    }
    #[test]
    fn bytes_format() {
        assert_eq!(human_bytes(9_878_424_780), "9.2 GB");
        assert_eq!(human_bytes(5 * 1024 * 1024), "5 MB");
    }
}
