//! Models stored as files on this computer. A model appears here only after every file
//! was downloaded and verified, or after the user imported it.
use crate::{catalog::FileRef, db::Db, error::*, gguf::{self, GgufMeta}, util::*};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Installed {
    pub id: String,
    /// Catalogue key, when it came from a registry.
    pub key: Option<String>,
    pub variant: Option<String>,
    pub name: String,
    pub creator: Option<String>,
    pub quant: Option<String>,
    /// First GGUF file; the runtime finds further parts by name.
    pub path: String,
    pub projector: Option<String>,
    pub files: Vec<String>,
    /// Registry state at download time, used to detect updates.
    pub origin: Vec<FileRef>,
    pub size: u64,
    pub meta: GgufMeta,
    pub license: Option<String>,
    pub categories: Vec<String>,
    /// True when Muse AI created the files and may delete them.
    pub managed: bool,
    pub added_at: String,
}

pub struct Store(pub Arc<Db>);

impl Store {
    pub fn list(&self) -> Result<Vec<Installed>> {
        self.0.json_rows("SELECT json FROM installed ORDER BY added_at DESC", [])
    }
    pub fn get(&self, id: &str) -> Result<Installed> {
        self.0.json_rows("SELECT json FROM installed WHERE id=?1", [id])?.pop().ok_or_else(|| Error::NotFound("That model is not installed.".into()))
    }
    pub fn find(&self, key: &str, variant: &str) -> Result<Option<Installed>> {
        Ok(self.list()?.into_iter().find(|m| m.key.as_deref() == Some(key) && m.variant.as_deref() == Some(variant)))
    }
    pub fn add(&self, m: &Installed) -> Result<()> {
        self.0.lock().execute(
            "INSERT INTO installed VALUES(?1,?2,?3,?4) ON CONFLICT(path) DO UPDATE SET id=?1, json=?2, added_at=?4",
            params![m.id, serde_json::to_string(m)?, m.path, m.added_at],
        )?;
        Ok(())
    }

    /// Register files the user already has. Files stay where they are and are never deleted by Muse AI.
    pub fn import(&self, path: &Path) -> Result<Installed> {
        if !path.is_absolute() || path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("gguf")) != Some(true) {
            return Err(Error::Invalid("Choose a model file ending in .gguf.".into()));
        }
        let path = path.canonicalize().map_err(|_| Error::NotFound("That file no longer exists.".into()))?;
        let clean = PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\"));
        let meta = gguf::read_file(&clean)?;
        if meta.architecture.as_deref().is_some_and(crate::catalog::classify::is_non_chat_arch) {
            return Err(Error::Invalid(format!("This file is a \"{}\" model, which cannot be used for chat.", meta.architecture.unwrap_or_default())));
        }
        let files = split_parts(&clean)?;
        if self.list()?.iter().any(|m| m.path == clean.to_string_lossy()) {
            return Err(Error::Invalid("This model has already been added.".into()));
        }
        let stem = clean.file_stem().unwrap_or_default().to_string_lossy().to_string();
        // A projector next to the model enables images.
        let projector = clean.parent().and_then(|d| std::fs::read_dir(d).ok()).and_then(|d| {
            let c: Vec<PathBuf> = d.flatten().map(|e| e.path()).filter(|p| { let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase(); n.contains("mmproj") && n.ends_with(".gguf") }).collect();
            (c.len() == 1).then(|| c[0].to_string_lossy().to_string())
        });
        let m = Installed {
            id: new_id(),
            name: meta.name.clone().filter(|n| n.len() > 2).unwrap_or_else(|| stem.clone()),
            quant: meta.quant.clone().or_else(|| crate::catalog::quant::from_filename(&stem)),
            size: files.iter().filter_map(|f| std::fs::metadata(f).ok()).map(|m| m.len()).sum(),
            path: clean.to_string_lossy().into(),
            files: files.iter().map(|f| f.to_string_lossy().into()).collect(),
            license: meta.license.clone(),
            categories: if projector.is_some() { vec!["vision".into(), "chat".into()] } else { crate::catalog::classify::categories(None, &[], &stem) },
            projector,
            meta,
            managed: false,
            added_at: now_iso(),
            ..Default::default()
        };
        self.add(&m)?;
        Ok(m)
    }

    /// Remove a model. Only files Muse AI downloaded are deleted; imported files are left alone.
    /// Returns the bytes freed.
    pub fn remove(&self, id: &str) -> Result<u64> {
        let m = self.get(id)?;
        let mut freed = 0;
        if m.managed {
            let others: Vec<String> = self.list()?.into_iter().filter(|o| o.id != m.id).flat_map(|o| o.files.into_iter().chain(o.projector)).collect();
            for f in m.files.iter().chain(m.projector.iter()).filter(|f| !others.contains(f)) {
                let p = Path::new(f);
                if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("gguf")) != Some(true) || !p.is_absolute() {
                    return Err(Error::Invalid("Refused to delete an unexpected file.".into()));
                }
                match std::fs::metadata(p) {
                    Ok(md) => {
                        std::fs::remove_file(p).map_err(|e| Error::Invalid(format!("Could not delete {f}: {e}. Unload the model and try again.")))?;
                        freed += md.len();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
            // Tidy up now-empty repository folders; remove_dir refuses non-empty ones.
            for d in Path::new(&m.path).ancestors().skip(1).take(2) {
                if std::fs::remove_dir(d).is_err() {
                    break;
                }
            }
        }
        self.0.lock().execute("DELETE FROM installed WHERE id=?1", [id])?;
        Ok(freed)
    }
}

/// All parts of a split model, checking none are missing.
pub fn split_parts(p: &Path) -> Result<Vec<PathBuf>> {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
    let re = regex::Regex::new(r"(?i)^(.*)-(\d{5})-of-(\d{5})\.gguf$").unwrap();
    let Some(c) = re.captures(&name) else { return Ok(vec![p.into()]) };
    if &c[2] != "00001" {
        return Err(Error::Invalid(format!("This model is split into {} files. Choose the first one, ending in -00001-of-{}.gguf.", c[3].parse::<u32>().unwrap_or(0), &c[3])));
    }
    let n: u32 = c[3].parse().unwrap_or(1);
    let parts: Vec<PathBuf> = (1..=n.min(999)).map(|i| p.with_file_name(format!("{}-{i:05}-of-{}.gguf", &c[1], &c[3]))).collect();
    match parts.iter().find(|p| !p.is_file()) {
        Some(m) => Err(Error::NotFound(format!("A part of this model is missing: {}", m.file_name().unwrap_or_default().to_string_lossy()))),
        None => Ok(parts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn store() -> Store {
        Store(Arc::new(Db::open_in_memory().unwrap()))
    }
    #[test]
    fn import_validates_and_never_deletes_user_files() {
        let d = tempfile::tempdir().unwrap();
        let (good, bad) = (d.path().join("tiny-Q4_K_M.gguf"), d.path().join("fake.gguf"));
        std::fs::write(&good, gguf::tests::sample()).unwrap();
        std::fs::write(&bad, b"MZ this is not a model").unwrap();
        let s = store();
        assert!(s.import(&bad).is_err());
        assert!(s.import(Path::new("relative.gguf")).is_err());
        let m = s.import(&good).unwrap();
        assert_eq!((m.quant.as_deref(), m.managed), (Some("Q4_K_M"), false));
        assert!(s.import(&good).is_err(), "duplicates are refused");
        assert_eq!(s.remove(&m.id).unwrap(), 0);
        assert!(good.exists() && s.list().unwrap().is_empty());
    }
    #[test]
    fn managed_files_are_deleted_but_only_ggufs() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("org/repo");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.gguf");
        std::fs::write(&f, b"1234").unwrap();
        let other = d.path().join("notes.txt");
        std::fs::write(&other, b"x").unwrap();
        let s = store();
        let p = f.to_string_lossy().to_string();
        s.add(&Installed { id: "1".into(), path: p.clone(), files: vec![p], managed: true, ..Default::default() }).unwrap();
        assert_eq!(s.remove("1").unwrap(), 4);
        assert!(!dir.exists() && d.path().exists());
        let o = other.to_string_lossy().to_string();
        s.add(&Installed { id: "2".into(), path: o.clone(), files: vec![o], managed: true, ..Default::default() }).unwrap();
        assert!(s.remove("2").is_err() && other.exists());
    }
    #[test]
    fn split_models_need_every_part() {
        let d = tempfile::tempdir().unwrap();
        let p = |i| d.path().join(format!("m-{i:05}-of-00002.gguf"));
        std::fs::write(p(1), b"").unwrap();
        assert!(split_parts(&p(1)).is_err());
        std::fs::write(p(2), b"").unwrap();
        assert_eq!(split_parts(&p(1)).unwrap().len(), 2);
        assert!(split_parts(&p(2)).is_err());
    }
}
