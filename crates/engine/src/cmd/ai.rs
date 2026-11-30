//! AI assistant storage and decisions (ADR-005 decisions 9, 11 and 13). The engine knows rows and anchors, not
//! providers: it never depends on `storycraft-ai`. Every command here is for the person at the keyboard.
//!
//! Tables: `ai_proposals` (machine, insert-only), `ai_decisions` (author: a row means accepted or refused, no row
//! means pending), `ai_audit` and `ai_policy` (machine logs written at once, never an undo step).
//! The browser build has no project package: these commands are not registered there.

use crate::CommandSpec;

#[cfg(target_arch = "wasm32")]
pub fn specs() -> Vec<CommandSpec> {
    Vec::new()
}

/// The AI tables and who writes each.
#[cfg(not(target_arch = "wasm32"))]
pub const TABLES: [(&str, storycraft_project::SideClass); 4] = [
    (T_PROPOSALS, storycraft_project::SideClass::Machine),
    (T_DECISIONS, storycraft_project::SideClass::Author),
    (T_AUDIT, storycraft_project::SideClass::Machine),
    (T_POLICY, storycraft_project::SideClass::Machine),
];

pub const T_PROPOSALS: &str = "ai_proposals";
pub const T_DECISIONS: &str = "ai_decisions";
pub const T_AUDIT: &str = "ai_audit";
pub const T_POLICY: &str = "ai_policy";
/// The one row of `ai_policy`.
pub const POLICY_ROW: &str = "project";

#[cfg(not(target_arch = "wasm32"))]
pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("ai.proposal.record", "Record AI Proposals", "Tools", record)
            .params(r#"{"rows": [{"id": string, "value": object}]} (inserted once, never updated)"#)
            .pure()
            .human_only(),
        CommandSpec::new("ai.proposal.accept", "Accept AI Proposal", "Edit", accept)
            .params(r#"{"proposalId": string, "blockId": string, "blockHash": sha256 hex of the whole block text, "start": n, "end": n, "expected": string, "replacement": string, "rebased": bool} (one undo step; refused with `stale:` when the block changed)"#)
            .pure()
            .human_only(),
        CommandSpec::new("ai.proposal.refuse", "Refuse AI Proposal", "Edit", refuse)
            .params(r#"{"proposalId": string} (one undo step; the text is not touched)"#)
            .pure()
            .human_only(),
        CommandSpec::new("ai.audit.write", "Write AI Audit", "Tools", audit)
            .params(r#"{"rows": [{"id": string, "value": object}], "remove": [string]} (written at once, no undo step)"#)
            .pure()
            .human_only(),
        CommandSpec::new("ai.ceiling.set", "Set Project AI Mode", "Tools", ceiling)
            .params(r#"{"ceiling": "off"|"local_only"|"allowed"} (written at once, no undo step)"#)
            .pure()
            .human_only(),
    ]
}

#[cfg(not(target_arch = "wasm32"))]
use {
    crate::project_file::{ProjectLink, apply_group, refuse_in_collab},
    crate::{CmdError, CmdResult, Session, p},
    scriptcraft_doc::BlockId,
    serde_json::{Value, json},
    sha2::{Digest, Sha256},
    storycraft_project::SidePatch,
};

#[cfg(not(target_arch = "wasm32"))]
fn link_of(s: &Session) -> Result<ProjectLink, CmdError> {
    s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))
}

#[cfg(not(target_arch = "wasm32"))]
fn failed(e: impl ToString) -> CmdError {
    CmdError::Failed(e.to_string())
}

/// Lowercase hex SHA-256 of a block's text: the staleness hash of ADR-005 decision 11.7.
#[cfg(not(target_arch = "wasm32"))]
pub fn block_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn rows_of(v: &Value) -> Result<Vec<(String, Value)>, CmdError> {
    let rows = v.get("rows").and_then(Value::as_array).ok_or_else(|| CmdError::Params("`rows` ([{id, value}]) is required".into()))?;
    rows.iter()
        .map(|r| match (r.get("id").and_then(Value::as_str), r.get("value")) {
            (Some(id), Some(value)) if value.is_object() => Ok((id.to_string(), value.clone())),
            _ => Err(CmdError::Params("each row needs a string `id` and an object `value`".into())),
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn record(s: &mut Session, v: &Value) -> CmdResult {
    let link = link_of(s)?;
    let rows = rows_of(v)?;
    let mut added = 0;
    for (id, value) in &rows {
        if link.with_project(|pr| pr.add_machine_row(T_PROPOSALS, id, value)).map_err(failed)? {
            added += 1;
        }
    }
    Ok(json!({"added": added}))
}

#[cfg(not(target_arch = "wasm32"))]
fn audit(s: &mut Session, v: &Value) -> CmdResult {
    let link = link_of(s)?;
    let rows = if v.get("rows").is_some() { rows_of(v)? } else { Vec::new() };
    let remove: Vec<String> =
        v.get("remove").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    link.with_project(|pr| {
        for (id, value) in &rows {
            pr.put_log_row(T_AUDIT, id, value)?;
        }
        for id in &remove {
            pr.remove_log_row(T_AUDIT, id)?;
        }
        Ok::<(), storycraft_project::Error>(())
    })
    .map_err(failed)?;
    Ok(json!({"written": rows.len(), "removed": remove.len()}))
}

#[cfg(not(target_arch = "wasm32"))]
fn ceiling(s: &mut Session, v: &Value) -> CmdResult {
    let link = link_of(s)?;
    let value = p::req_str(v, "ceiling")?;
    if !matches!(value, "off" | "local_only" | "allowed") {
        return Err(CmdError::Params("`ceiling` must be \"off\", \"local_only\" or \"allowed\"".into()));
    }
    link.with_project(|pr| pr.put_log_row(T_POLICY, POLICY_ROW, &json!({"ceiling": value}))).map_err(failed)?;
    Ok(json!({"ceiling": value}))
}

/// The proposal row `id`, which a decision may refer to only once it exists and has no decision yet.
#[cfg(not(target_arch = "wasm32"))]
fn undecided(link: &ProjectLink, id: &str) -> Result<Value, CmdError> {
    storycraft_project::ids::validate_row_id(id).map_err(|e| CmdError::Params(e.to_string()))?;
    let row = link.side_row(T_PROPOSALS, id).map_err(failed)?.ok_or_else(|| CmdError::Failed(format!("no proposal `{id}`")))?;
    if link.side_row(T_DECISIONS, id).map_err(failed)?.is_some() {
        return Err(CmdError::Failed(format!("the proposal `{id}` is already decided")));
    }
    Ok(row)
}

#[cfg(not(target_arch = "wasm32"))]
fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// `ai.proposal.accept`: the text edit and the decision row as ONE undo step, only on the exact block the
/// proposal was made on. Any mismatch applies nothing.
#[cfg(not(target_arch = "wasm32"))]
fn accept(s: &mut Session, v: &Value) -> CmdResult {
    refuse_in_collab(s)?;
    let link = link_of(s)?;
    let id = p::req_str(v, "proposalId")?;
    let row = undecided(&link, id)?;
    let block: BlockId = p::req_str(v, "blockId")?.parse().map_err(|_| CmdError::Params("`blockId` is not a block id".into()))?;
    let (start, end) = (p::req_usize(v, "start")?, p::req_usize(v, "end")?);
    let (expected, replacement) = (p::req_str(v, "expected")?, p::req_str(v, "replacement")?);
    let same = |key: &str, given: &str| row.get(key).and_then(Value::as_str) == Some(given);
    if !same("blockId", p::req_str(v, "blockId")?) || !same("expected", expected) || !same("replacement", replacement) {
        return Err(CmdError::Params("the anchor does not belong to this proposal".into()));
    }
    if replacement.contains(['\n', '\r']) {
        return Err(CmdError::Params("a replacement stays on one line".into()));
    }
    let stale = |why: &str| CmdError::Failed(format!("stale: {why}"));
    let para = storycraft_identity::resolve(&s.script, block).ok_or_else(|| stale("the block no longer exists"))?;
    let text = &s.script.paras[para].text;
    if block_hash(text) != p::req_str(v, "blockHash")? {
        return Err(stale("the block changed since the proposal was made"));
    }
    if text.get(start..end) != Some(expected) {
        return Err(stale("the passage no longer matches"));
    }
    let para_text = format!("{}{}{}", &text[..start], replacement, &text[end..]);
    let decision = json!({
        "status": "accepted", "at": now_secs(), "blockId": block.to_string(), "start": start, "end": start + replacement.len(),
        "expected": expected, "inserted": replacement, "paraText": para_text, "rebased": p::bool(v, "rebased").unwrap_or(false),
    });
    let patch = SidePatch { table: T_DECISIONS.into(), id: id.into(), expect: None, value: Some(decision) };
    let edit = storycraft_bible::TextEdit { para, start, end, expected: expected.into(), replacement: replacement.into() };
    apply_group(s, &link, "Accept AI proposal", vec![patch], &[edit])?;
    Ok(json!({"proposalId": id, "para": para}))
}

/// `ai.proposal.refuse`: recorded as one undo step; the script is not touched.
#[cfg(not(target_arch = "wasm32"))]
fn refuse(s: &mut Session, v: &Value) -> CmdResult {
    refuse_in_collab(s)?;
    let link = link_of(s)?;
    let id = p::req_str(v, "proposalId")?;
    undecided(&link, id)?;
    let patch = SidePatch { table: T_DECISIONS.into(), id: id.into(), expect: None, value: Some(json!({"status": "refused", "at": now_secs()})) };
    apply_group(s, &link, "Refuse AI proposal", vec![patch], &[])?;
    Ok(json!({"proposalId": id}))
}

/// Whether `e` is the refusal of an accept on a block that changed (the stale flow of ADR-005 decision 11).
#[cfg(not(target_arch = "wasm32"))]
pub fn is_stale(e: &CmdError) -> bool {
    matches!(e, CmdError::Failed(m) if m.starts_with("stale:"))
}
