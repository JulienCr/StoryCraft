//! Pristine copies: the original bytes of a file, kept before a save that loses information.
//!
//! Layout: `<root>/<sha256 of the canonical path>/original.fountain` plus `origin.json` (the path
//! and hash, so the copy can be found and removed later). The copy has a stable name and is never
//! replaced: a second lossy save would capture a file that is already normalized.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::durable::{WriteError, atomic_write, sha256_hex};

const COPY: &str = "original.fountain";
const SIDECAR: &str = "origin.json";

/// Where the pristine copies of one machine live.
#[derive(Clone, Debug)]
pub struct PristineStore {
    root: PathBuf,
}

/// The outcome of [`PristineStore::keep`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub path: PathBuf,
    /// False when an earlier copy was already there and was left alone.
    pub created: bool,
}

/// A copy found by [`PristineStore::list`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PristineEntry {
    pub dir: PathBuf,
    pub copy: PathBuf,
    /// The path of the file it was taken from, from the sidecar.
    pub original_path: Option<String>,
    pub bytes: u64,
}

impl PristineStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        PristineStore { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of `original`'s copies.
    pub fn dir_for(&self, original: &Path) -> PathBuf {
        let canonical = fs::canonicalize(original).or_else(|_| std::path::absolute(original)).unwrap_or_else(|_| original.to_path_buf());
        self.root.join(sha256_hex(canonical.to_string_lossy().as_bytes()))
    }

    /// Where [`PristineStore::keep`] puts the original of `original`.
    pub fn original_path(&self, original: &Path) -> PathBuf {
        self.dir_for(original).join(COPY)
    }

    /// Keep `bytes` as the original of `original`, unless a copy exists already.
    pub fn keep(&self, original: &Path, bytes: &[u8]) -> Result<Kept, WriteError> {
        let dir = self.dir_for(original);
        let copy = dir.join(COPY);
        let created = !copy.exists();
        self.ensure_dir(&dir)?;
        if created {
            atomic_write(&copy, bytes)?;
        }
        let sidecar = dir.join(SIDECAR);
        if !sidecar.exists() {
            let on_disk = fs::read(&copy).unwrap_or_default();
            let origin = serde_json::json!({"path": original.display().to_string(), "sha256": sha256_hex(&on_disk), "bytes": on_disk.len()});
            atomic_write(&sidecar, origin.to_string().as_bytes())?;
        }
        Ok(Kept { path: copy, created })
    }

    /// Keep what another program wrote over the file we had open, before it is overwritten.
    /// The name carries the content hash, so the same bytes are stored once.
    pub fn keep_external(&self, original: &Path, bytes: &[u8]) -> Result<PathBuf, WriteError> {
        let dir = self.dir_for(original);
        self.ensure_dir(&dir)?;
        let copy = self.external_path(original, bytes);
        if !copy.exists() {
            atomic_write(&copy, bytes)?;
        }
        Ok(copy)
    }

    /// Where [`PristineStore::keep_external`] would put `bytes`, without writing anything.
    pub fn external_path(&self, original: &Path, bytes: &[u8]) -> PathBuf {
        self.dir_for(original).join(format!("external-{}.fountain", &sha256_hex(bytes)[..16]))
    }

    /// Every original kept so far.
    pub fn list(&self) -> io::Result<Vec<PristineEntry>> {
        let rd = match fs::read_dir(&self.root) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut out = Vec::new();
        for entry in rd.flatten() {
            let dir = entry.path();
            let copy = dir.join(COPY);
            let Ok(meta) = fs::metadata(&copy) else { continue };
            let original_path = fs::read(dir.join(SIDECAR))
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .and_then(|v| v.get("path").and_then(|p| p.as_str()).map(str::to_string));
            out.push(PristineEntry { dir, copy, original_path, bytes: meta.len() });
        }
        out.sort_by(|a, b| a.dir.cmp(&b.dir));
        Ok(out)
    }

    /// Remove every copy kept for `original`. Returns whether there was one.
    pub fn discard(&self, original: &Path) -> io::Result<bool> {
        let dir = self.dir_for(original);
        match fs::remove_dir_all(&dir) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn ensure_dir(&self, dir: &Path) -> Result<(), WriteError> {
        fs::create_dir_all(dir).map_err(|source| WriteError::Io { path: dir.to_path_buf(), source })
    }
}
