//! `project.json`: the human-readable identity card of a package (ADR-003 section 8).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, invalid};
use crate::ids::validate_id;

/// Layout version this build writes and understands.
pub const FORMAT_VERSION: u32 = 1;
const FORMAT_NAME: &str = "storycraft-project";
pub(crate) const APP_NAME: &str = "storycraft";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppStamp {
    pub app: String,
    pub app_version: String,
    /// SQLite `user_version` the writer left the database at.
    pub db_user_version: u32,
}

impl AppStamp {
    pub(crate) fn current(db_user_version: u32) -> AppStamp {
        AppStamp { app: APP_NAME.into(), app_version: env!("CARGO_PKG_VERSION").into(), db_user_version }
    }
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
    pub(crate) fn new(project_id: &str, name: &str, stamp: AppStamp) -> Manifest {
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

    /// Read and check a manifest: right format name, layout not newer than this build, a path-safe project id
    /// (it names a folder under the application's recovery directory).
    pub fn read(path: &Path) -> Result<Manifest> {
        let m: Manifest = serde_json::from_slice(&std::fs::read(path)?)?;
        if m.format != FORMAT_NAME {
            return invalid(format!("not a StoryCraft manifest: {}", m.format));
        }
        if m.format_version > FORMAT_VERSION {
            return Err(Error::NewerFormat { found: m.format_version, supported: FORMAT_VERSION });
        }
        validate_id("project id", &m.project_id)?;
        Ok(m)
    }

    pub(crate) fn write(&self, path: &Path) -> Result<()> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        storycraft_fs::atomic_write(path, text.as_bytes())?;
        Ok(())
    }
}
