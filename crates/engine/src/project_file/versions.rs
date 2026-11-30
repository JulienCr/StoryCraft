//! Script versions in a session (SC-034b): list the kept texts of the open document, compare two of
//! them (or one with the unsaved draft), keep a named version, name one, restore one (SC-034c1).
//! Nothing here changes a saved file; old texts are read from `versions/` and never leave the session through an agent
//! (every command is `human_only`).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use scriptcraft_doc::Script;
use serde_json::{Value, json};
use storycraft_fountain_src::{Encoding, SourceDoc};
use storycraft_project::{NewVersion, Project, PrunePlan, RevisionRecord, SidePatch, VERSIONS_DIR, VERSIONS_WARN_BYTES, VersionKind, VersionRecord};

use super::{ProjectLink, any_bytes, failed, group_error, ids_for_read};
use crate::cmd::ai::{T_AUDIT, T_DECISIONS, T_PROPOSALS};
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
/// Each row says which AI proposals a person accepted since the previous row (`ai`), and the answer
/// carries the weight of `versions/` (`disk`) for the warning of D-019 b.
pub(crate) fn list(s: &mut Session, _: &Value) -> CmdResult {
    let link = link(s)?;
    let (doc, root) = (link.doc_id(), link.root());
    let (versions, revisions, accepted, disk) = link
        .with_project(|project| {
            let (versions, revisions) = (project.versions(&doc)?, project.revisions(&doc)?);
            let accepted = accepted_proposals(project, &revisions, &[])?;
            Ok::<_, storycraft_project::Error>((versions, revisions, accepted, disk_report(project)))
        })
        .map_err(failed)?;
    let kept: HashSet<&str> = versions.iter().map(|v| v.text_sha256.as_str()).collect();
    let mut rows: Vec<(i64, i64, i64, Option<i64>, Value)> = versions
        .iter()
        .map(|v| (v.taken_at_ms, v.revision.unwrap_or(i64::MAX), v.version_id, v.revision, entry(v, v.text_kept && has_file(&root, &v.text_sha256))))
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
            rows.push((r.created_at_ms, r.revision, 0, Some(r.revision), row));
        }
    }
    rows.sort_by_key(|a| std::cmp::Reverse((a.0, a.1, a.2)));
    let listed: BTreeSet<i64> = rows.iter().filter_map(|r| r.3).collect();
    let out: Vec<Value> = rows
        .into_iter()
        .map(|(.., revision, mut row)| {
            let before = revision.and_then(|r| listed.range(..r).next_back().copied()).unwrap_or(0);
            let chips: Vec<Value> =
                revision.map_or_else(Vec::new, |r| accepted.iter().filter(|a| a.revision > before && a.revision <= r).map(Accepted::json).collect());
            row["ai"] = Value::Array(chips);
            row
        })
        .collect();
    Ok(json!({"doc": doc, "revision": link.revision(), "draft": {"dirty": s.dirty}, "versions": out, "disk": disk}))
}

/// The weight of `versions/` and whether it is past the point where the panel offers to free space.
fn disk_report(project: &Project) -> Value {
    let bytes = project.versions_disk_bytes();
    json!({"bytes": bytes, "warnBytes": VERSIONS_WARN_BYTES, "over": bytes > VERSIONS_WARN_BYTES})
}

/// An AI proposal a person accepted, as the saved revisions record it.
struct Accepted {
    proposal: String,
    revision: i64,
    /// Unix seconds of the acceptance.
    at: i64,
    /// The whole paragraph right after the edit; empty for a decision recorded without it.
    para_text: String,
    /// An agent took the acceptance back in a later revision (`proposal.revert`).
    withdrawn: bool,
    provider: Option<String>,
    model: Option<String>,
    request_id: Option<String>,
    prompt_hash: Option<String>,
}

impl Accepted {
    fn json(&self) -> Value {
        json!({
            "proposalId": self.proposal, "revision": self.revision, "at": self.at, "withdrawn": self.withdrawn, "provider": self.provider,
            "model": self.model, "requestId": self.request_id, "promptHash": self.prompt_hash,
        })
    }
}

fn status_of(patch: &SidePatch) -> Option<&str> {
    patch.value.as_ref()?.get("status")?.as_str()
}

/// The proposals the saved revisions show accepted, with `unsaved` patches counted as one more revision
/// after the last. The proposal row gives provider and model; the audit row of its request, found by
/// `request_id`, gives the prompt hash. An audit that was erased leaves the hash out and nothing else.
fn accepted_proposals(project: &Project, revisions: &[RevisionRecord], unsaved: &[SidePatch]) -> Result<Vec<Accepted>, storycraft_project::Error> {
    let next = revisions.last().map_or(1, |r| r.revision + 1);
    let patches: Vec<(i64, &SidePatch)> = revisions
        .iter()
        .flat_map(|r| r.side.patches.iter().map(move |p| (r.revision, p)))
        .chain(unsaved.iter().map(|p| (next, p)))
        .filter(|(_, p)| p.table == T_DECISIONS)
        .collect();
    let mut out: Vec<Accepted> = Vec::new();
    for (revision, p) in &patches {
        if status_of(p) != Some("accepted") {
            continue;
        }
        let value = p.value.as_ref();
        out.push(Accepted {
            proposal: p.id.clone(),
            revision: *revision,
            at: value.and_then(|v| v.get("at")).and_then(Value::as_i64).unwrap_or(0),
            para_text: value.and_then(|v| v.get("paraText")).and_then(Value::as_str).unwrap_or_default().to_string(),
            withdrawn: false,
            provider: None,
            model: None,
            request_id: None,
            prompt_hash: None,
        });
    }
    for (revision, p) in &patches {
        if status_of(p) == Some("reverted") {
            out.iter_mut().filter(|a| a.proposal == p.id && a.revision <= *revision).for_each(|a| a.withdrawn = true);
        }
    }
    if out.is_empty() {
        return Ok(out);
    }
    let mut audit: BTreeMap<String, (i64, String)> = BTreeMap::new();
    for (_, row) in project.side_rows(T_AUDIT)? {
        let (Some(request), Some(hash)) = (row.get("request_id").and_then(Value::as_str), row.get("payload_sha256").and_then(Value::as_str)) else {
            continue;
        };
        let attempt = row.get("attempt").and_then(Value::as_i64).unwrap_or(0);
        if audit.get(request).is_none_or(|(seen, _)| *seen < attempt) {
            audit.insert(request.to_string(), (attempt, hash.to_string()));
        }
    }
    for a in &mut out {
        let row = project.side_row(T_PROPOSALS, &a.proposal)?;
        let text = |key: &str| row.as_ref().and_then(|v| v.get(key)).and_then(Value::as_str).map(str::to_string);
        (a.provider, a.model, a.request_id) = (text("provider"), text("model"), text("requestId"));
        a.prompt_hash = a.request_id.as_ref().and_then(|r| audit.get(r)).map(|(_, hash)| hash.clone());
    }
    Ok(out)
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
    let accepted = accepted_between(&link, &older, &newer)?;
    mark_ai(&mut out, &accepted);
    if let Some(o) = out.as_object_mut() {
        o.insert("older".into(), older.meta);
        o.insert("newer".into(), newer.meta);
        o.insert("swapped".into(), json!(swapped));
    }
    Ok(out)
}

/// The revision a side stands at: its own, the draft past every saved one, and for a session text that
/// was never saved the last revision saved before it was taken.
fn revision_of(side: &Read, revisions: &[RevisionRecord]) -> i64 {
    match (side.meta["revision"].as_i64(), side.meta["kind"].as_str()) {
        (Some(r), _) => r,
        (None, Some("draft")) => i64::MAX,
        _ => revisions.iter().filter(|r| r.created_at_ms <= side.at).map(|r| r.revision).max().unwrap_or(0),
    }
}

/// The proposals accepted after the older side and up to the newer one (the unsaved ones too, for the draft).
fn accepted_between(link: &ProjectLink, older: &Read, newer: &Read) -> Result<Vec<Accepted>, CmdError> {
    let (doc, pending) = (link.doc_id(), link.pending_patches());
    let (revisions, all) = link
        .with_project(|project| {
            let revisions = project.revisions(&doc)?;
            let all = accepted_proposals(project, &revisions, &pending)?;
            Ok::<_, storycraft_project::Error>((revisions, all))
        })
        .map_err(failed)?;
    let (from, to) = (revision_of(older, &revisions), revision_of(newer, &revisions));
    Ok(all.into_iter().filter(|a| a.revision > from && a.revision <= to).collect())
}

/// Put the accepted proposals in a report: `ai` lists them, and each difference and each scene says
/// which of them (by position) its paragraph is: the text of a paragraph must equal the one the acceptance left.
fn mark_ai(report: &mut Value, accepted: &[Accepted]) {
    if accepted.is_empty() {
        return;
    }
    let mut per_diff: Vec<Vec<usize>> = Vec::new();
    for d in report["diffs"].as_array().into_iter().flatten() {
        let text = d["text"].as_str().unwrap_or_default();
        let held = d["kind"] != "removed" && !text.is_empty();
        per_diff.push(accepted.iter().enumerate().filter(|(_, a)| held && !a.para_text.is_empty() && text == a.para_text).map(|(i, _)| i).collect());
    }
    if let Some(diffs) = report["diffs"].as_array_mut() {
        for (d, hits) in diffs.iter_mut().zip(&per_diff) {
            if !hits.is_empty() {
                d["ai"] = json!(hits);
            }
        }
    }
    if let Some(groups) = report["scenes"].as_array_mut() {
        for g in groups {
            let (first, count) = (g["first"].as_u64().unwrap_or(0) as usize, g["count"].as_u64().unwrap_or(0) as usize);
            let union: BTreeSet<usize> = per_diff.iter().skip(first).take(count).flatten().copied().collect();
            if !union.is_empty() {
                g["ai"] = json!(union);
            }
        }
    }
    report["ai"] = Value::Array(accepted.iter().map(Accepted::json).collect());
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

/// The ids of `version_ids` (`key`), each of which must be a version of this document.
fn own_versions(link: &ProjectLink, ids: &[i64]) -> Result<(), CmdError> {
    let doc = link.doc_id();
    let foreign = link
        .with_project(|project| {
            let mut foreign = None;
            for id in ids {
                if project.version(*id)?.is_none_or(|r| r.doc_id != doc) {
                    foreign = Some(*id);
                    break;
                }
            }
            Ok::<_, storycraft_project::Error>(foreign)
        })
        .map_err(failed)?;
    match foreign {
        Some(id) => Err(CmdError::Params(format!("this document has no version {id}"))),
        None => Ok(()),
    }
}

/// `version.planPrune`: what freeing the text of the given versions would do. Reads only.
pub(crate) fn plan_prune(s: &mut Session, v: &Value) -> CmdResult {
    let link = link(s)?;
    let ids: Vec<i64> = match v.get("versionIds").and_then(Value::as_array) {
        Some(a) => a.iter().map(|x| x.as_i64().ok_or_else(|| CmdError::Params("`versionIds` holds integers".into()))).collect::<Result<_, _>>()?,
        None => return Err(CmdError::Params("`versionIds` (array of integers) is required".into())),
    };
    own_versions(&link, &ids)?;
    let plan = link.with_project(|project| project.plan_prune(&ids)).map_err(failed)?;
    Ok(json!({"plan": plan}))
}

/// `version.prune`: free the text of the versions of a plan `version.planPrune` returned and that still holds.
/// Not an undo step: the texts are gone. The rows, their revisions and the AI trace stay.
pub(crate) fn prune(s: &mut Session, v: &Value) -> CmdResult {
    let link = link(s)?;
    let plan: PrunePlan = serde_json::from_value(v.get("plan").cloned().unwrap_or(Value::Null))
        .map_err(|_| CmdError::Params("`plan` is the plan `version.planPrune` returned".into()))?;
    own_versions(&link, &plan.requested)?;
    let (report, disk) = link
        .with_project(|project| {
            let report = project.prune(&plan)?;
            Ok::<_, storycraft_project::Error>((report, disk_report(project)))
        })
        .map_err(failed)?;
    Ok(json!({"pruned": report, "disk": disk}))
}

/// `version.pin`: keep a version out of pruning, or release it.
pub(crate) fn pin(s: &mut Session, v: &Value) -> CmdResult {
    let link = link(s)?;
    let id = v.get("version").and_then(Value::as_i64).ok_or_else(|| CmdError::Params("`version` (integer) is required".into()))?;
    let pinned = v.get("pinned").and_then(Value::as_bool).ok_or_else(|| CmdError::Params("`pinned` (boolean) is required".into()))?;
    own_versions(&link, &[id])?;
    let updated = link
        .with_project(|project| {
            project.set_version_pinned(id, pinned)?;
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
