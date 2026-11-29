//! Kept script texts (SC-034, ADR-003 amendment 1): every saved text, deflated, in `versions/<2 hex>/<sha256>`.
//!
//! The name is the SHA-256 of the exact bytes the document had, so a revision joins its text through
//! `revisions.text_sha256` and equal texts share one file. A blob lands durably before the row that
//! names it. Nothing here deletes a text or a row: retention is a later, explicit decision (H2).

use std::io::{Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde_json::Value;
use storycraft_fs::sha256_hex;

use crate::cas;
use crate::error::{Error, Result, invalid};
use crate::ids::validate_id;
use crate::project::Project;

/// Folder of the blobs, next to `assets/` and never under `backups/` (which may be erased).
pub const VERSIONS_DIR: &str = "versions";

const CODEC: &str = "full-deflate";
const MAGIC: [u8; 3] = *b"SCV";
const METHOD_DEFLATE: u8 = 1;
const LEVEL: u32 = 6;
const MAX_LABEL_CHARS: usize = 200;
const MAX_ORIGIN_BYTES: usize = 4096;

/// Why a text was kept. `Checkpoint` rows come from saves; the others from author or agent actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VersionKind {
    /// Taken by every save that changes the text.
    Checkpoint,
    /// "Save a version": a named snapshot, pinned.
    Manual,
    /// The text just before an AI proposal was accepted.
    BeforeAi,
    /// The session text just before a restore replaced it, pinned.
    BeforeRestore,
    /// An external edit adopted as the new baseline, pinned.
    External,
}

impl VersionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            VersionKind::Checkpoint => "checkpoint",
            VersionKind::Manual => "manual",
            VersionKind::BeforeAi => "before_ai",
            VersionKind::BeforeRestore => "before_restore",
            VersionKind::External => "external",
        }
    }

    fn parse(s: &str) -> Option<VersionKind> {
        [VersionKind::Checkpoint, VersionKind::Manual, VersionKind::BeforeAi, VersionKind::BeforeRestore, VersionKind::External]
            .into_iter()
            .find(|k| k.as_str() == s)
    }

    /// Whether a version of this kind is born pinned (never a candidate for thinning).
    pub fn pinned_by_default(self) -> bool {
        matches!(self, VersionKind::Manual | VersionKind::BeforeRestore | VersionKind::External)
    }
}

/// One row of `script_versions`.
#[derive(Clone, Debug, PartialEq)]
pub struct VersionRecord {
    pub version_id: i64,
    pub doc_id: String,
    /// The saved revision whose text this is; `None` for a session text that was never saved.
    pub revision: Option<i64>,
    pub kind: VersionKind,
    pub label: Option<String>,
    pub pinned: bool,
    pub text_sha256: String,
    pub text_size: u64,
    pub codec: String,
    pub taken_at_ms: i64,
    /// Ids only, never content: `{"proposal_id": ...}` for `BeforeAi`.
    pub origin: Value,
    /// `false` once retention removed the text; the row and its revision stay.
    pub text_kept: bool,
}

/// What an action asks to keep: see [`Project::record_version`].
#[derive(Clone, Debug)]
pub struct NewVersion<'a> {
    pub kind: VersionKind,
    pub revision: Option<i64>,
    pub label: Option<&'a str>,
    pub origin: Value,
}

/// A kept text that fails the integrity check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VersionProblem {
    Missing { sha256: String },
    Corrupt { sha256: String, reason: String },
    HashMismatch { sha256: String, found: String },
}

fn encode(text: &[u8]) -> Result<Vec<u8>> {
    let mut head = Vec::with_capacity(text.len() / 3 + 16);
    head.extend_from_slice(&MAGIC);
    head.push(METHOD_DEFLATE);
    let mut enc = DeflateEncoder::new(head, Compression::new(LEVEL));
    enc.write_all(text)?;
    Ok(enc.finish()?)
}

/// Inflate a blob, refusing anything that is not ours or grows past `max` bytes.
fn decode(blob: &[u8], max: usize) -> std::result::Result<Vec<u8>, String> {
    let Some(&[m0, m1, m2, method]) = blob.first_chunk::<4>() else { return Err("shorter than its header".into()) };
    if [m0, m1, m2] != MAGIC {
        return Err("not a version blob".into());
    }
    if method != METHOD_DEFLATE {
        return Err(format!("unknown method {method}"));
    }
    let mut out = Vec::new();
    DeflateDecoder::new(blob.get(4..).unwrap_or_default()).take(max as u64 + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() > max {
        return Err(format!("inflates past the {max} byte cap"));
    }
    Ok(out)
}

/// A blob file, read whole only when its size can still be ours.
enum Blob {
    Missing,
    TooBig(u64),
    Bytes(Vec<u8>),
}

/// Deflate never grows a text by more than a few bytes per 64 KiB; this bound is far above that.
fn blob_bound(max_text: usize) -> u64 {
    max_text as u64 + max_text as u64 / 64 + 1024
}

fn read_blob(path: &Path, max_text: usize) -> Result<Blob> {
    let len = match std::fs::metadata(path) {
        Ok(md) => md.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Blob::Missing),
        Err(e) => return Err(e.into()),
    };
    if len > blob_bound(max_text) {
        return Ok(Blob::TooBig(len));
    }
    match std::fs::read(path) {
        Ok(bytes) => Ok(Blob::Bytes(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Blob::Missing),
        Err(e) => Err(e.into()),
    }
}

/// Keep `text` under its hash unless a sound copy is already there. Idempotent: recovery replays it.
pub(crate) fn write_blob(root: &Path, sha256: &str, text: &[u8], max: usize) -> Result<()> {
    let dest = cas::path(root, VERSIONS_DIR, sha256)?;
    let sound = matches!(read_blob(&dest, max)?, Blob::Bytes(b) if decode(&b, max).is_ok_and(|t| sha256_hex(&t) == sha256));
    if !sound {
        cas::write(&dest, &encode(text)?)?;
    }
    Ok(())
}

/// The checkpoint of a saved revision; a replay or a rebuild that meets it again changes nothing.
pub(crate) fn insert_checkpoint(conn: &Connection, doc_id: &str, revision: i64, sha256: &str, size: usize, taken_at_ms: i64) -> Result<usize> {
    Ok(conn.execute(
        "INSERT OR IGNORE INTO script_versions(doc_id, revision, kind, pinned, text_sha256, text_size, codec, taken_at_ms) \
         VALUES (?1, ?2, 'checkpoint', 0, ?3, ?4, ?5, ?6)",
        params![doc_id, revision, sha256, size as i64, CODEC, taken_at_ms],
    )?)
}

const COLUMNS: &str = "version_id, doc_id, revision, kind, label, pinned, text_sha256, text_size, codec, taken_at_ms, origin_json, text_kept";

fn from_row(r: &Row<'_>) -> rusqlite::Result<VersionRecord> {
    let kind: String = r.get(3)?;
    let origin: String = r.get(10)?;
    let bad = |what: &str, v: &str| rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, format!("{what} {v:?}").into());
    Ok(VersionRecord {
        version_id: r.get(0)?,
        doc_id: r.get(1)?,
        revision: r.get(2)?,
        kind: VersionKind::parse(&kind).ok_or_else(|| bad("unknown version kind", &kind))?,
        label: r.get(4)?,
        pinned: r.get::<_, i64>(5)? != 0,
        text_sha256: r.get(6)?,
        text_size: r.get::<_, i64>(7)? as u64,
        codec: r.get(8)?,
        taken_at_ms: r.get(9)?,
        origin: serde_json::from_str(&origin).map_err(|_| bad("unreadable origin", &origin))?,
        text_kept: r.get::<_, i64>(11)? != 0,
    })
}

impl Project {
    /// Every kept version of a document, oldest first (by id: ids are never reused).
    pub fn versions(&self, doc_id: &str) -> Result<Vec<VersionRecord>> {
        let mut stmt = self.conn.prepare(&format!("SELECT {COLUMNS} FROM script_versions WHERE doc_id = ?1 ORDER BY version_id"))?;
        Ok(stmt.query_map([doc_id], from_row)?.collect::<std::result::Result<_, _>>()?)
    }

    pub fn version(&self, version_id: i64) -> Result<Option<VersionRecord>> {
        Ok(self.conn.query_row(&format!("SELECT {COLUMNS} FROM script_versions WHERE version_id = ?1"), [version_id], from_row).optional()?)
    }

    /// The exact bytes of a kept text, `None` when the row says it is gone or its file is missing.
    /// A file that fails its hash is an error, never a silent substitute.
    pub fn read_version_text(&self, version_id: i64) -> Result<Option<Vec<u8>>> {
        match self.version(version_id)? {
            Some(v) if v.text_kept => self.read_text(&v.text_sha256),
            Some(_) => Ok(None),
            None => invalid(format!("unknown version {version_id}")),
        }
    }

    /// The kept text whose hash is `sha256` (a `revisions.text_sha256`), `None` when no file holds it.
    pub fn read_text(&self, sha256: &str) -> Result<Option<Vec<u8>>> {
        let blob = match read_blob(&cas::path(&self.root, VERSIONS_DIR, sha256)?, self.limits.max_text_bytes)? {
            Blob::Bytes(b) => b,
            Blob::Missing => return Ok(None),
            Blob::TooBig(len) => return invalid(format!("version text {sha256}: {len} bytes on disk is more than a text can deflate to")),
        };
        let text = decode(&blob, self.limits.max_text_bytes).map_err(|e| Error::Invalid(format!("version text {sha256}: {e}")))?;
        let found = sha256_hex(&text);
        if found != sha256 {
            return invalid(format!("version text {sha256} holds bytes that hash to {found}"));
        }
        Ok(Some(text))
    }

    /// Keep `text` as a version of `doc_id` for an action: not a `Checkpoint`, which only saves take.
    /// The blob lands first, then the row. Pinning follows the kind.
    pub fn record_version(&mut self, doc_id: &str, text: &[u8], new: &NewVersion<'_>) -> Result<VersionRecord> {
        self.ensure_writable()?;
        validate_id("document id", doc_id)?;
        if new.kind == VersionKind::Checkpoint {
            return invalid("a checkpoint is taken by a save, not recorded by hand");
        }
        if text.len() > self.limits.max_text_bytes {
            return Err(Error::TooLarge { what: "version text", size: text.len() as u64, max: self.limits.max_text_bytes as u64 });
        }
        validate_label(new.label)?;
        let origin = new.origin.to_string();
        if origin.len() > MAX_ORIGIN_BYTES {
            return Err(Error::TooLarge { what: "version origin", size: origin.len() as u64, max: MAX_ORIGIN_BYTES as u64 });
        }
        let doc = self.doc_row(doc_id)?;
        let sha = sha256_hex(text);
        if let Some(r) = new.revision {
            let saved: Option<String> = self
                .conn
                .query_row("SELECT text_sha256 FROM revisions WHERE doc_id = ?1 AND revision = ?2", params![doc_id, r], |row| row.get(0))
                .optional()?;
            match saved {
                Some(s) if r <= doc.revision && s == sha => {}
                Some(_) if r <= doc.revision => return invalid(format!("the text is not the one saved as revision {r} of document {doc_id}")),
                _ => return invalid(format!("document {doc_id} has no saved revision {r}")),
            }
        }
        write_blob(&self.root, &sha, text, self.limits.max_text_bytes)?;
        self.conn.execute(
            "INSERT INTO script_versions(doc_id, revision, kind, label, pinned, text_sha256, text_size, codec, taken_at_ms, origin_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                doc_id,
                new.revision,
                new.kind.as_str(),
                new.label,
                new.kind.pinned_by_default(),
                sha,
                text.len() as i64,
                CODEC,
                crate::now_ms(),
                origin
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.version(id)?.ok_or_else(|| Error::Invalid("version row vanished after insert".into()))
    }

    /// Name a version, or clear its name. The only free-text edit a version allows.
    pub fn set_version_label(&mut self, version_id: i64, label: Option<&str>) -> Result<()> {
        self.ensure_writable()?;
        validate_label(label)?;
        if self.conn.execute("UPDATE script_versions SET label = ?1 WHERE version_id = ?2", params![label, version_id])? != 1 {
            return invalid(format!("unknown version {version_id}"));
        }
        Ok(())
    }

    /// Re-read every kept text and compare with its name (on demand, like [`Project::verify_assets`]).
    pub fn verify_versions(&self) -> Result<Vec<VersionProblem>> {
        let mut stmt = self.conn.prepare("SELECT DISTINCT text_sha256 FROM script_versions WHERE text_kept = 1 ORDER BY text_sha256")?;
        let shas: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        let mut problems = Vec::new();
        for sha256 in shas {
            let path = match cas::path(&self.root, VERSIONS_DIR, &sha256) {
                Ok(p) => p,
                Err(e) => {
                    problems.push(VersionProblem::Corrupt { sha256, reason: e.to_string() });
                    continue;
                }
            };
            match read_blob(&path, self.limits.max_text_bytes)? {
                Blob::Bytes(blob) => match decode(&blob, self.limits.max_text_bytes) {
                    Ok(text) if sha256_hex(&text) == sha256 => {}
                    Ok(text) => problems.push(VersionProblem::HashMismatch { found: sha256_hex(&text), sha256 }),
                    Err(reason) => problems.push(VersionProblem::Corrupt { sha256, reason }),
                },
                Blob::TooBig(len) => {
                    problems.push(VersionProblem::Corrupt { sha256, reason: format!("{len} bytes on disk is more than a text can deflate to") })
                }
                Blob::Missing => problems.push(VersionProblem::Missing { sha256 }),
            }
        }
        Ok(problems)
    }

    /// Re-create the checkpoints of a database that lost its index (a restored older snapshot): every
    /// saved revision whose text differs from its parent's and whose file is in `versions/` gets its
    /// row back. Manual labels and pins are not recoverable. Returns the rows added.
    pub fn rebuild_versions_index(&mut self) -> Result<usize> {
        self.ensure_writable()?;
        let rows: Vec<(String, i64, String, i64, i64)> = {
            let mut stmt =
                self.conn.prepare("SELECT doc_id, revision, text_sha256, text_size, created_at_ms FROM revisions ORDER BY doc_id, revision")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<std::result::Result<_, _>>()?
        };
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (mut added, mut previous): (usize, Option<(String, String)>) = (0, None);
        for (doc_id, revision, sha, size, at) in rows {
            let changed = previous.as_ref().is_none_or(|(d, s)| *d != doc_id || *s != sha);
            if changed && cas::path(&self.root, VERSIONS_DIR, &sha).is_ok_and(|p| p.is_file()) {
                added += insert_checkpoint(&tx, &doc_id, revision, &sha, size as usize, at)?;
            }
            previous = Some((doc_id, sha));
        }
        tx.commit()?;
        Ok(added)
    }
}

fn validate_label(label: Option<&str>) -> Result<()> {
    match label {
        Some(l) if l.is_empty() || l.chars().count() > MAX_LABEL_CHARS || l.chars().any(char::is_control) => {
            invalid(format!("a version label is 1 to {MAX_LABEL_CHARS} characters without control characters"))
        }
        _ => Ok(()),
    }
}
