//! Autosave outside the package (ADR-003 section 13): the payload of a save plus the revision it was built on.
//!
//! File layout: magic line, 8-byte big-endian header length, JSON header (with the length and SHA-256 of the
//! text and of the optional extra payload), the raw text bytes, then the extra bytes.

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
/// A file with an extra payload: a reader that predates the payload refuses it instead of misreading the text.
const MAGIC_EXTRA: &[u8] = b"STORYCRAFT-AUTOSAVE-2\n";

/// What an autosave holds: exactly the payload of `save`, plus where it was built from.
#[derive(Clone, Debug, PartialEq)]
pub struct AutosaveRecord {
    pub project_id: String,
    pub doc_id: String,
    pub base_revision: i64,
    pub base_sha256: Option<String>,
    pub request: SaveRequest,
    /// Opaque bytes the caller keeps beside the text (empty: none). The package never reads them.
    pub extra: Vec<u8>,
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
    #[serde(default)]
    extra_len: u64,
    #[serde(default)]
    extra_sha256: Option<String>,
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
        extra_len: rec.extra.len() as u64,
        extra_sha256: (!rec.extra.is_empty()).then(|| sha256_hex(&rec.extra)),
    })?;
    let mut bytes = Vec::with_capacity(MAGIC_EXTRA.len() + 8 + header.len() + rec.request.text.len() + rec.extra.len());
    bytes.extend_from_slice(if rec.extra.is_empty() { MAGIC } else { MAGIC_EXTRA });
    bytes.extend_from_slice(&(header.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&rec.request.text);
    bytes.extend_from_slice(&rec.extra);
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
    let (rest, has_extra) = match bytes.strip_prefix(MAGIC_EXTRA) {
        Some(r) => (r, true),
        None => (bytes.strip_prefix(MAGIC).ok_or_else(corrupt)?, false),
    };
    let (len, rest) = rest.split_at_checked(8).ok_or_else(corrupt)?;
    let len = u64::from_be_bytes(len.try_into().map_err(|_| corrupt())?);
    let len = usize::try_from(len).map_err(|_| corrupt())?;
    let (header, body) = rest.split_at_checked(len).ok_or_else(corrupt)?;
    let h: Header = serde_json::from_slice(header).map_err(|_| corrupt())?;
    let text_len = usize::try_from(h.text_len).map_err(|_| corrupt())?;
    let (text, extra) = body.split_at_checked(text_len).ok_or_else(corrupt)?;
    let extra_ok = if has_extra {
        u64::try_from(extra.len()).ok() == Some(h.extra_len) && h.extra_sha256.as_deref() == Some(sha256_hex(extra).as_str())
    } else {
        extra.is_empty() && h.extra_len == 0
    };
    if sha256_hex(text) != h.text_sha256 || !extra_ok {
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
        extra: extra.to_vec(),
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
        self.write_autosave_with(doc_id, req, &[])
    }

    /// [`Project::write_autosave`] with `extra` bytes kept beside the text and read back as `AutosaveRecord::extra`.
    /// Refused above the document text cap (`Limits::max_text_bytes`).
    pub fn write_autosave_with(&self, doc_id: &str, req: &SaveRequest, extra: &[u8]) -> Result<()> {
        self.ensure_writable()?;
        if extra.len() > self.limits.max_text_bytes {
            return Err(Error::TooLarge { what: "autosave payload", size: extra.len() as u64, max: self.limits.max_text_bytes as u64 });
        }
        let state = self.doc_state(doc_id)?;
        let rec = AutosaveRecord {
            project_id: self.project_id().to_string(),
            doc_id: doc_id.to_string(),
            base_revision: state.revision,
            base_sha256: state.text_sha256,
            request: req.clone(),
            extra: extra.to_vec(),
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
