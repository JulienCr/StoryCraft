//! Script versions in a session (SC-034b): list the kept texts of the open document, compare two of
//! them (or one with the unsaved draft), keep a named version, name one, restore one (SC-034c1).
//! Nothing here changes a saved file; old texts are read from `versions/` and never leave the session through an agent
//! (every command is `human_only`).

use std::collections::HashSet;
use std::path::Path;

use scriptcraft_doc::Script;
use serde_json::{Value, json};
use storycraft_fountain_src::{Encoding, SourceDoc};
use storycraft_project::{NewVersion, VERSIONS_DIR, VersionKind, VersionRecord};

use super::{ProjectLink, any_bytes, failed, group_error, ids_for_read};
use crate::{CmdError, CmdResult, Selection, Session};

/// One side of a comparison: the unsaved draft, a kept version, or a saved revision.
enum Side {
    Draft,
    Version(i64),
    Revision(i64),
}

impl Side {
    fn parse(v: &Value, key: &str) -> Result<Option<Side>, CmdError> {
        match v.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s == "draft" => Ok(Some(Side::Draft)),
            Some(o) => match (o.get("version").and_then(Value::as_i64), o.get("revision").and_then(Value::as_i64)) {
                (Some(id), None) => Ok(Some(Side::Version(id))),
                (None, Some(r)) => Ok(Some(Side::Revision(r))),
                _ => Err(CmdError::Params(format!("`{key}` is \"draft\", {{\"version\": id}} or {{\"revision\": n}}"))),
            },
        }
    }
}

/// A side read: its script and what to say about it.
struct Read {
    script: Script,
    meta: Value,
    /// Milliseconds since the epoch; the draft is the newest.
    at: i64,
}

fn link(s: &Session) -> Result<ProjectLink, CmdError> {
    s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))
}

fn entry(v: &VersionRecord, kept: bool) -> Value {
    json!({
        "id": v.version_id, "revision": v.revision, "kind": v.kind.as_str(), "label": v.label, "pinned": v.pinned,
        "size": v.text_size, "takenAt": v.taken_at_ms, "textKept": kept,
    })
}

/// `version.list`: every version of the open document, newest first, and the saved revisions no
/// version holds (they predate versions). `textKept` is true when the row says so and the file is there.
pub(crate) fn list(s: &mut Session, _: &Value) -> CmdResult {
    let link = link(s)?;
    let (doc, root) = (link.doc_id(), link.root());
    let (versions, revisions) =
        link.with_project(|project| Ok::<_, storycraft_project::Error>((project.versions(&doc)?, project.revisions(&doc)?))).map_err(failed)?;
    let kept: HashSet<&str> = versions.iter().map(|v| v.text_sha256.as_str()).collect();
    let mut rows: Vec<(i64, i64, i64, Value)> = versions
        .iter()
        .map(|v| (v.taken_at_ms, v.revision.unwrap_or(i64::MAX), v.version_id, entry(v, v.text_kept && has_file(&root, &v.text_sha256))))
        .collect();
    let mut previous: Option<&str> = None;
    for r in &revisions {
        let changed = previous != Some(r.text_sha256.as_str());
        previous = Some(r.text_sha256.as_str());
        if changed && !kept.contains(r.text_sha256.as_str()) {
            let row = json!({
                "id": null, "revision": r.revision, "kind": "revision", "label": null, "pinned": false,
                "size": r.text_size, "takenAt": r.created_at_ms, "textKept": has_file(&root, &r.text_sha256),
            });
            rows.push((r.created_at_ms, r.revision, 0, row));
        }
    }
    rows.sort_by_key(|a| std::cmp::Reverse((a.0, a.1, a.2)));
    let out: Vec<Value> = rows.into_iter().map(|r| r.3).collect();
    Ok(json!({"doc": doc, "revision": link.revision(), "draft": {"dirty": s.dirty}, "versions": out}))
}

/// Whether `versions/` still holds the text named `sha256` (its name is the hash of its bytes).
fn has_file(root: &Path, sha256: &str) -> bool {
    sha256.len() == 64
        && sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && root.join(VERSIONS_DIR).join(&sha256[..2]).join(sha256).is_file()
}

/// The script a stored text gives, decoded like the live file: UTF-8, then the file's own encoding.
pub(crate) fn parse_stored(bytes: &[u8], hint: Option<Encoding>) -> Result<Script, String> {
    let mut tries = vec![Encoding::Utf8];
    tries.extend(hint.filter(|e| *e != Encoding::Utf8));
    tries.push(Encoding::Windows1252);
    tries
        .iter()
        .find_map(|e| SourceDoc::open_with_encoding(bytes, *e).ok())
        .map(|d| d.script().clone())
        .ok_or_else(|| "its text cannot be read".to_string())
}

fn read_side(s: &Session, link: &ProjectLink, side: &Side) -> Result<Read, CmdError> {
    let doc = link.doc_id();
    let hint = s.source.as_ref().map(|x| x.doc.encoding());
    let stored = |label: String, kind: &str, id: Option<i64>, revision: Option<i64>, name: Option<String>, at: i64, bytes: Option<Vec<u8>>| {
        let bytes = bytes.ok_or_else(|| CmdError::Failed(format!("the text of {label} was not kept")))?;
        let script = parse_stored(&bytes, hint).map_err(|why| CmdError::Failed(format!("{label}: {why}")))?;
        let meta = json!({"kind": kind, "id": id, "revision": revision, "label": name, "takenAt": at, "paragraphs": script.paras.len()});
        Ok(Read { script, meta, at })
    };
    match side {
        Side::Draft => Ok(Read { script: s.script.clone(), meta: json!({"kind": "draft", "paragraphs": s.script.paras.len()}), at: i64::MAX }),
        Side::Version(id) => {
            let (record, bytes) = link
                .with_project(|project| {
                    let record = project.version(*id)?;
                    let bytes = match &record {
                        Some(r) if r.doc_id == doc => project.read_version_text(*id)?,
                        _ => None,
                    };
                    Ok::<_, storycraft_project::Error>((record, bytes))
                })
                .map_err(failed)?;
            let Some(r) = record.filter(|r| r.doc_id == doc) else { return Err(CmdError::Params(format!("this document has no version {id}"))) };
            stored(format!("version {id}"), r.kind.as_str(), Some(*id), r.revision, r.label.clone(), r.taken_at_ms, bytes)
        }
        Side::Revision(n) => {
            let (row, bytes) = link
                .with_project(|project| {
                    let row = project.revisions(&doc)?.into_iter().find(|r| r.revision == *n);
                    let bytes = match &row {
                        Some(r) => project.read_text(&r.text_sha256)?,
                        None => None,
                    };
                    Ok::<_, storycraft_project::Error>((row, bytes))
                })
                .map_err(failed)?;
            let Some(r) = row else { return Err(CmdError::Params(format!("this document has no revision {n}"))) };
            stored(format!("revision {n}"), "revision", None, Some(*n), None, r.created_at_ms, bytes)
        }
    }
}

/// `version.compare`: what changed from the older of two texts to the newer. The unsaved draft
/// is always the newer; `b` defaults to it.
pub(crate) fn compare(s: &mut Session, v: &Value) -> CmdResult {
    let link = link(s)?;
    let a = Side::parse(v, "a")?.ok_or_else(|| CmdError::Params("`a` is required".into()))?;
    let b = Side::parse(v, "b")?.unwrap_or(Side::Draft);
    if matches!((&a, &b), (Side::Draft, Side::Draft)) {
        return Err(CmdError::Params("a draft cannot be compared with itself".into()));
    }
    let (ra, rb) = (read_side(s, &link, &a)?, read_side(s, &link, &b)?);
    let ((older, newer), swapped) =
        if (ra.at, ra.meta["revision"].as_i64()) <= (rb.at, rb.meta["revision"].as_i64()) { ((ra, rb), false) } else { ((rb, ra), true) };
    let report = crate::compare::compare(&older.script, &newer.script);
    let mut out = serde_json::to_value(&report).map_err(failed)?;
    if let Some(o) = out.as_object_mut() {
        o.insert("older".into(), older.meta);
        o.insert("newer".into(), newer.meta);
        o.insert("swapped".into(), json!(swapped));
    }
    Ok(out)
}

/// `version.save`: keep the saved text of the document as a named, pinned version. A draft with
/// unsaved changes is saved first, through the ordinary save, with the answers it was given.
pub(crate) fn save(s: &mut Session, v: &Value) -> CmdResult {
    let link = link(s)?;
    let label = match v.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if !t.trim().is_empty() => Some(t.trim().to_string()),
        Some(_) => return Err(CmdError::Params("`label` is a non-empty string".into())),
    };
    if s.dirty || !link.pending_patches().is_empty() {
        super::save(s, v)?;
    }
    let (doc, revision, path) = (link.doc_id(), link.revision(), link.script_path());
    let made = link
        .with_project(|project| {
            let Some(row) = project.revisions(&doc)?.into_iter().find(|r| r.revision == revision) else { return Ok(None) };
            let text = match project.read_text(&row.text_sha256)? {
                Some(t) => t,
                None => std::fs::read(&path)?,
            };
            let new = NewVersion { kind: VersionKind::Manual, revision: Some(revision), label: label.as_deref(), origin: json!({}) };
            Ok::<_, storycraft_project::Error>(Some(project.record_version(&doc, &text, &new)?))
        })
        .map_err(failed)?;
    let made = made.ok_or_else(|| CmdError::Failed("nothing is saved yet".into()))?;
    Ok(json!({"version": entry(&made, true)}))
}

/// `version.label`: name a kept version, or clear its name (`label` null).
pub(crate) fn label(s: &mut Session, v: &Value) -> CmdResult {
    let link = link(s)?;
    let id = v.get("version").and_then(Value::as_i64).ok_or_else(|| CmdError::Params("`version` (integer) is required".into()))?;
    let label = match v.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.trim().to_string()).filter(|t| !t.is_empty()),
        Some(_) => return Err(CmdError::Params("`label` is a string or null".into())),
    };
    let doc = link.doc_id();
    let updated = link
        .with_project(|project| {
            match project.version(id)? {
                Some(r) if r.doc_id == doc => project.set_version_label(id, label.as_deref())?,
                _ => return Ok(None),
            }
            project.version(id)
        })
        .map_err(failed)?;
    let updated = updated.ok_or_else(|| CmdError::Params(format!("this document has no version {id}")))?;
    Ok(json!({"version": entry(&updated, updated.text_kept)}))
}

/// `version.restore`: put a kept text in the place of the session script, as one undo step. The text
/// the session holds is kept first as a pinned `before_restore` version. Nothing is written to the
/// file: the next save patches it like any edit, and meets an outside change like any save.
/// Block ids follow an outside edit's rules: unchanged blocks keep theirs, the rest are the
/// registry's to revive by equal fingerprint or mint; no note moves.
pub(crate) fn restore(s: &mut Session, v: &Value) -> CmdResult {
    let link = link(s)?;
    let id = v.get("versionId").and_then(Value::as_i64).ok_or_else(|| CmdError::Params("`versionId` (integer) is required".into()))?;
    let read = read_side(s, &link, &Side::Version(id))?;
    let src = s.source.as_ref().ok_or_else(|| CmdError::Failed("no document is open".into()))?;
    let current = any_bytes(&src.doc, &s.script);
    let doc = link.doc_id();
    let new = NewVersion { kind: VersionKind::BeforeRestore, revision: None, label: None, origin: json!({"restoredVersion": id}) };
    let made = s
        .group("Restore version", |s| {
            let made = link.with_project(|project| project.record_version(&doc, &current, &new)).map_err(|e| e.to_string())?;
            let mut next = read.script;
            next.settings = s.script.settings.clone();
            next.normalize().map_err(|e| e.to_string())?;
            let stamped = ids_for_read(&s.script, &next);
            for (para, id) in next.paras.iter_mut().zip(stamped) {
                para.id = id;
            }
            s.script = next;
            s.sel = Selection::default();
            Ok((made, None))
        })
        .map_err(|e| CmdError::Failed(group_error(e)))?;
    s.status = "Version restored".into();
    Ok(json!({"restored": read.meta, "beforeRestore": entry(&made, true)}))
}
