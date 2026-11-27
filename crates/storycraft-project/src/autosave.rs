//! Autosave outside the package (ADR-003 section 13): the payload of a save plus the revision it was built on.
//!
//! File layout: magic line, 8-byte big-endian header length, JSON header (with the text's length and SHA-256), then the raw text bytes.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use storycraft_fs::{atomic_write, sha256_hex};

use crate::error::{Error, Result, invalid};
use crate::identity::IdentityRows;
use crate::ids::validate_id;
use crate::project::Project;
use crate::save::SaveRequest;
use crate::side::SideEffects;

const MAGIC: &[u8] = b"STORYCRAFT-AUTOSAVE-1\n";

/// What an autosave holds: exactly the payload of `save`, plus where it was built from.
#[derive(Clone, Debug, PartialEq)]
pub struct AutosaveRecord {
    pub project_id: String,
    pub doc_id: String,
    pub base_revision: i64,
    pub base_sha256: Option<String>,
    pub request: SaveRequest,
}

/// An autosave read back, with whether the document moved on since it was written.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundAutosave {
    pub record: AutosaveRecord,
    /// The document's revision or hash differs from the autosave's base: offer it with a warning.
    pub stale: bool,
}

#[derive(Serialize, Deserialize)]
struct Header {
    project_id: String,
    doc_id: String,
    base_revision: i64,
    base_sha256: Option<String>,
    identity: IdentityRows,
    side: SideEffects,
    text_len: u64,
    text_sha256: String,
}

/// `<data_dir>/recovery/<project_id>/<doc_id>.autosave`
pub fn path(data_dir: &Path, project_id: &str, doc_id: &str) -> PathBuf {
    data_dir.join("recovery").join(project_id).join(format!("{doc_id}.autosave"))
}

pub fn write(data_dir: &Path, rec: &AutosaveRecord) -> Result<()> {
    validate_id("project id", &rec.project_id)?;
    validate_id("document id", &rec.doc_id)?;
    let header = serde_json::to_vec(&Header {
        project_id: rec.project_id.clone(),
        doc_id: rec.doc_id.clone(),
        base_revision: rec.base_revision,
        base_sha256: rec.base_sha256.clone(),
        identity: rec.request.identity.clone(),
        side: rec.request.side.clone(),
        text_len: rec.request.text.len() as u64,
        text_sha256: sha256_hex(&rec.request.text),
    })?;
    let mut bytes = Vec::with_capacity(MAGIC.len() + 8 + header.len() + rec.request.text.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&(header.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&rec.request.text);
    let dest = path(data_dir, &rec.project_id, &rec.doc_id);
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    atomic_write(&dest, &bytes)?;
    Ok(())
}

/// Read an autosave; `None` when there is none, `Corrupt` when the file is not a whole autosave.
pub fn read(data_dir: &Path, project_id: &str, doc_id: &str) -> Result<Option<AutosaveRecord>> {
    validate_id("project id", project_id)?;
    validate_id("document id", doc_id)?;
    let bytes = match std::fs::read(path(data_dir, project_id, doc_id)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let corrupt = || Error::Corrupt("autosave file is truncated or not an autosave".into());
    let rest = bytes.strip_prefix(MAGIC).ok_or_else(corrupt)?;
    let (len, rest) = rest.split_at_checked(8).ok_or_else(corrupt)?;
    let len = u64::from_be_bytes(len.try_into().map_err(|_| corrupt())?);
    let len = usize::try_from(len).map_err(|_| corrupt())?;
    let (header, text) = rest.split_at_checked(len).ok_or_else(corrupt)?;
    let h: Header = serde_json::from_slice(header).map_err(|_| corrupt())?;
    if u64::try_from(text.len()).ok() != Some(h.text_len) || sha256_hex(text) != h.text_sha256 {
        return Err(corrupt());
    }
    if h.project_id != project_id || h.doc_id != doc_id {
        return invalid("autosave belongs to another project or document");
    }
    Ok(Some(AutosaveRecord {
        project_id: h.project_id,
        doc_id: h.doc_id,
        base_revision: h.base_revision,
        base_sha256: h.base_sha256,
        request: SaveRequest { text: text.to_vec(), identity: h.identity, side: h.side },
    }))
}

/// Remove an autosave. Returns whether there was one.
pub fn remove(data_dir: &Path, project_id: &str, doc_id: &str) -> Result<bool> {
    validate_id("project id", project_id)?;
    validate_id("document id", doc_id)?;
    match std::fs::remove_file(path(data_dir, project_id, doc_id)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

impl Project {
    fn autosave_root(&self) -> Result<&Path> {
        self.autosave_dir.as_deref().map_or_else(|| invalid("no autosave directory set: call set_autosave_dir first"), Ok)
    }

    /// Write the autosave of `doc_id`, built on the document's current revision.
    pub fn write_autosave(&self, doc_id: &str, req: &SaveRequest) -> Result<()> {
        self.ensure_writable()?;
        let state = self.doc_state(doc_id)?;
        let rec = AutosaveRecord {
            project_id: self.project_id().to_string(),
            doc_id: doc_id.to_string(),
            base_revision: state.revision,
            base_sha256: state.text_sha256,
            request: req.clone(),
        };
        write(self.autosave_root()?, &rec)
    }

    /// The autosave of `doc_id`, if any, and whether it is stale against the document now.
    pub fn read_autosave(&self, doc_id: &str) -> Result<Option<FoundAutosave>> {
        let Some(record) = read(self.autosave_root()?, self.project_id(), doc_id)? else { return Ok(None) };
        let state = self.doc_state(doc_id)?;
        let stale = record.base_revision != state.revision || record.base_sha256 != state.text_sha256;
        Ok(Some(FoundAutosave { record, stale }))
    }

    pub fn discard_autosave(&self, doc_id: &str) -> Result<bool> {
        self.ensure_writable()?;
        remove(self.autosave_root()?, self.project_id(), doc_id)
    }
}
