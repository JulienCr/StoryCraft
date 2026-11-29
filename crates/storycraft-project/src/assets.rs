//! Content-addressed assets (ADR-003 section 14, DATA-012): `assets/<2 hex>/<sha256>`, no extension.

use std::path::PathBuf;

use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use storycraft_fs::sha256_hex;

use crate::cas;
use crate::error::{Error, Result, invalid};
use crate::ids::{is_sha256_hex, validate_mime};
use crate::project::Project;

const MAX_NAME_LEN: usize = 255;
const MAX_PROVENANCE_BYTES: usize = 4096;

/// What the importer knows about an asset; a name given by the user is data, never a path.
#[derive(Clone, Debug)]
pub struct AssetMeta<'a> {
    pub mime: &'a str,
    pub original_name: Option<&'a str>,
    /// Where it came from (a file name, a URL, a tool): free JSON, small, never an absolute local path.
    pub provenance: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AssetInfo {
    pub sha256: String,
    pub size: u64,
    pub mime: String,
    pub original_name: Option<String>,
    pub imported_at_ms: i64,
    pub provenance: Value,
    /// Package-relative, forward slashes.
    pub rel_path: String,
}

/// A stored asset that fails the integrity check (ARCH-052).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetProblem {
    Missing { sha256: String },
    HashMismatch { sha256: String, found: String },
}

const DIR: &str = "assets";

fn rel_path(sha: &str) -> Result<String> {
    cas::rel_path(DIR, sha)
}

impl Project {
    /// Import `bytes`: the file first (durable), the database row after, so a crash leaves at worst
    /// an orphan file. Importing the same bytes again returns the existing asset.
    pub fn import_asset(&mut self, bytes: &[u8], meta: &AssetMeta<'_>) -> Result<AssetInfo> {
        self.ensure_writable()?;
        validate_mime(meta.mime)?;
        if let Some(n) = meta.original_name
            && (n.is_empty() || n.len() > MAX_NAME_LEN || n.chars().any(char::is_control))
        {
            return invalid("asset name must be 1 to 255 bytes without control characters");
        }
        let provenance = meta.provenance.to_string();
        if provenance.len() > MAX_PROVENANCE_BYTES {
            return Err(Error::TooLarge { what: "asset provenance", size: provenance.len() as u64, max: MAX_PROVENANCE_BYTES as u64 });
        }
        if bytes.len() > self.limits.max_asset_bytes {
            return Err(Error::TooLarge { what: "asset", size: bytes.len() as u64, max: self.limits.max_asset_bytes as u64 });
        }
        let sha = sha256_hex(bytes);
        let dest = cas::path(&self.root, DIR, &sha)?;
        if !cas::holds(&dest, |existing| existing == bytes) {
            cas::write(&dest, bytes)?;
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO assets(sha256, size, mime, original_name, imported_at_ms, provenance_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![sha, bytes.len() as i64, meta.mime, meta.original_name, crate::now_ms(), provenance],
        )?;
        self.asset(&sha)?.ok_or_else(|| Error::Invalid("asset row vanished after import".into()))
    }

    pub fn asset(&self, sha256: &str) -> Result<Option<AssetInfo>> {
        if !is_sha256_hex(sha256) {
            return invalid(format!("{sha256:?} is not a lowercase hex SHA-256"));
        }
        let row = self
            .conn
            .query_row("SELECT sha256, size, mime, original_name, imported_at_ms, provenance_json FROM assets WHERE sha256 = ?1", [sha256], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get::<_, String>(5)?))
            })
            .optional()?;
        let Some((sha256, size, mime, original_name, imported_at_ms, prov)) = row else { return Ok(None) };
        let rel = rel_path(&sha256)?;
        Ok(Some(AssetInfo {
            sha256,
            size: size as u64,
            mime,
            original_name,
            imported_at_ms,
            provenance: serde_json::from_str(&prov)?,
            rel_path: rel,
        }))
    }

    /// Absolute path of an asset file; the hash is validated, so no caller text ever reaches the path.
    pub fn asset_path(&self, sha256: &str) -> Result<PathBuf> {
        if !is_sha256_hex(sha256) {
            return invalid(format!("{sha256:?} is not a lowercase hex SHA-256"));
        }
        cas::path(&self.root, DIR, sha256)
    }

    /// Re-hash every asset and compare with its name (on demand, ARCH-052).
    pub fn verify_assets(&self) -> Result<Vec<AssetProblem>> {
        let mut stmt = self.conn.prepare("SELECT sha256 FROM assets ORDER BY sha256")?;
        let shas: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        let mut problems = Vec::new();
        for sha256 in shas {
            let Ok(path) = cas::path(&self.root, DIR, &sha256) else {
                problems.push(AssetProblem::Missing { sha256 });
                continue;
            };
            match std::fs::read(path) {
                Ok(bytes) => {
                    let found = sha256_hex(&bytes);
                    if found != sha256 {
                        problems.push(AssetProblem::HashMismatch { sha256, found });
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => problems.push(AssetProblem::Missing { sha256 }),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(problems)
    }
}
