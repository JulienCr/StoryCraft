//! `project.json`: the human-readable identity card of a package.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Error, Result, atomic_write};

/// Layout version this build writes and understands.
pub const FORMAT_VERSION: u32 = 1;
const FORMAT_NAME: &str = "storycraft-project";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppStamp {
    pub app: String,
    pub app_version: String,
    /// SQLite `user_version` the writer left the database at.
    pub db_user_version: u32,
}

/// `sha256` and `size` are checkpoint hints refreshed at clean points; the database is authoritative.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ManifestDoc {
    pub doc_id: String,
    pub path: String,
    pub sha256: Option<String>,
    pub size: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub project_id: String,
    pub name: String,
    pub created_by: AppStamp,
    pub last_written_by: AppStamp,
    pub documents: Vec<ManifestDoc>,
    /// Fields written by a newer minor version, kept verbatim on rewrite.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Manifest {
    pub fn new(project_id: &str, name: &str, stamp: AppStamp) -> Manifest {
        Manifest {
            format: FORMAT_NAME.into(),
            format_version: FORMAT_VERSION,
            project_id: project_id.into(),
            name: name.into(),
            created_by: stamp.clone(),
            last_written_by: stamp,
            documents: Vec::new(),
            extra: BTreeMap::new(),
        }
    }

    pub fn read(path: &Path) -> Result<Manifest> {
        let m: Manifest = serde_json::from_slice(&std::fs::read(path)?)?;
        if m.format != FORMAT_NAME {
            return Err(Error::Invalid(format!("not a StoryCraft manifest: {}", m.format)));
        }
        if m.format_version > FORMAT_VERSION {
            return Err(Error::NewerFormat { found: m.format_version, supported: FORMAT_VERSION });
        }
        Ok(m)
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        atomic_write(path, text.as_bytes())?;
        Ok(())
    }
}
