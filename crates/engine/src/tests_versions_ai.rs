//! What a version row says about AI (SC-034c2): the proposals a person accepted since the previous row,
//! derived from the saved revisions, and the manual pruning of kept texts (D-019 b).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use scriptcraft_doc::Pos;
use serde_json::{Value, json};
use storycraft_project::VERSIONS_WARN_BYTES;

use crate::cmd::ai::{T_DECISIONS, block_hash};
use crate::tests_project::{dir, link, project_from, run, write_story};
use crate::{CmdError, Selection, Session};

/// Record the proposal `id` (replace `from` by `to` in `para`), write the audit row of its request, accept it.
/// The prompt hash of the audit row is `block_hash(id)`.
pub(crate) fn accept_proposal(s: &mut Session, para: usize, id: &str, from: &str, to: &str) {
    let text = s.script.paras[para].text.clone();
    let start = text.find(from).unwrap();
    let block = s.script.paras[para].id.unwrap().to_string();
    let request = format!("req-{id}");
    let row = json!({
        "blockId": block, "blockHash": block_hash(&text), "start": start, "end": start + from.len(), "expected": from, "replacement": to,
        "requestId": request, "provider": "claude-cli", "model": "opus-test",
    });
    run(s, "ai.proposal.record", json!({"rows": [{"id": id, "value": row}]}));
    let audit = json!({"request_id": request, "attempt": 1, "payload_sha256": block_hash(id)});
    run(s, "ai.audit.write", json!({"rows": [{"id": format!("a-{id}"), "value": audit}]}));
    let accept = json!({
        "proposalId": id, "blockId": block, "blockHash": block_hash(&text), "start": start, "end": start + from.len(), "expected": from,
        "replacement": to,
    });
    run(s, "ai.proposal.accept", accept);
}

fn project() -> (Session, tempfile::TempDir) {
    let d = dir();
    let (s, _) = project_from(d.path(), &write_story(d.path()));
    (s, d)
}

fn rows(s: &mut Session) -> Vec<Value> {
    run(s, "version.list", json!({}))["versions"].as_array().unwrap().clone()
}

fn chips(row: &Value) -> Vec<Value> {
    row["ai"].as_array().unwrap().clone()
}

fn type_at(s: &mut Session, para: usize, text: &str) {
    let end = s.script.paras[para].text.len();
    s.sel = Selection::caret(Pos::new(para, end));
    run(s, "text.insert", json!({"text": text}));
}

#[test]
fn an_accepted_proposal_shows_provider_model_request_and_prompt_hash_on_its_version() {
    let (mut s, _d) = project();
    accept_proposal(&mut s, 1, "p1", "pours", "spills");
    run(&mut s, "file.save", json!({}));

    let listed = rows(&mut s);
    assert_eq!(listed.len(), 2);
    assert!(chips(&listed[1]).is_empty(), "the first version predates every proposal");
    let chip = &chips(&listed[0])[0];
    assert_eq!(chips(&listed[0]).len(), 1);
    assert_eq!(
        (chip["provider"].as_str(), chip["model"].as_str(), chip["requestId"].as_str()),
        (Some("claude-cli"), Some("opus-test"), Some("req-p1"))
    );
    assert_eq!(chip["promptHash"], block_hash("p1"), "the audit row is joined by request id");
    assert_eq!((chip["proposalId"].as_str(), chip["withdrawn"].as_bool(), chip["revision"].as_i64()), (Some("p1"), Some(false), Some(2)));
    assert!(chip["at"].as_i64().unwrap() > 0);

    let (first, second) = (listed[1]["id"].clone(), listed[0]["id"].clone());
    let report = run(&mut s, "version.compare", json!({"a": {"version": first}, "b": {"version": second}}));
    assert_eq!(report["ai"].as_array().unwrap().len(), 1);
    let diff = report["diffs"].as_array().unwrap().iter().find(|d| d["text"].as_str().unwrap().contains("spills")).unwrap();
    assert_eq!(diff["ai"], json!([0]), "the difference that holds the inserted text carries the proposal");
    assert!(report["diffs"].as_array().unwrap().iter().filter(|d| d["ai"].is_array()).count() == 1);
    assert_eq!(report["scenes"][0]["ai"], json!([0]), "and so does its scene");
    let reversed = run(&mut s, "version.compare", json!({"a": {"version": second}, "b": {"version": first}}));
    assert_eq!(reversed["ai"], report["ai"], "the order of the arguments changes nothing");
}

#[test]
fn a_proposal_accepted_but_not_saved_marks_the_draft_only() {
    let (mut s, _d) = project();
    let first = rows(&mut s)[0]["id"].clone();
    accept_proposal(&mut s, 1, "p1", "pours", "spills");

    assert!(chips(&rows(&mut s)[0]).is_empty(), "no saved revision holds it yet");
    let report = run(&mut s, "version.compare", json!({"a": {"version": first}}));
    assert_eq!(report["ai"].as_array().unwrap().len(), 1, "the draft holds the accepted text");
    assert_eq!(report["diffs"][0]["ai"], json!([0]));
    run(&mut s, "file.save", json!({}));
    assert!(
        run(&mut s, "version.compare", json!({"a": {"version": first}}))["ai"].as_array().unwrap().len() == 1,
        "saving moves it, not duplicates it"
    );
}

#[test]
fn an_accept_undone_before_saving_leaves_no_ai_chip() {
    let (mut s, _d) = project();
    accept_proposal(&mut s, 1, "p1", "pours", "spills");
    run(&mut s, "edit.undo", json!({}));
    type_at(&mut s, 1, " Steam rises.");
    run(&mut s, "file.save", json!({}));

    let listed = rows(&mut s);
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|r| chips(r).is_empty()), "{listed:?}");
    let report = run(&mut s, "version.compare", json!({"a": {"version": listed[1]["id"]}, "b": {"version": listed[0]["id"]}}));
    assert!(report.get("ai").is_none());
}

#[test]
fn a_refused_proposal_never_shows() {
    let (mut s, _d) = project();
    let row = json!({"blockId": s.script.paras[1].id.unwrap().to_string(), "provider": "claude-cli", "model": "opus-test", "requestId": "req-no"});
    run(&mut s, "ai.proposal.record", json!({"rows": [{"id": "no", "value": row}]}));
    run(&mut s, "ai.proposal.refuse", json!({"proposalId": "no"}));
    accept_proposal(&mut s, 1, "yes", "pours", "spills");
    run(&mut s, "file.save", json!({}));

    let shown = chips(&rows(&mut s)[0]);
    assert_eq!(shown.iter().map(|c| c["proposalId"].as_str().unwrap()).collect::<Vec<_>>(), ["yes"]);
    assert_eq!(link(&s).side_row(T_DECISIONS, "no").unwrap().unwrap()["status"], "refused", "the refusal is stored, just never shown");
}

#[test]
fn erasing_the_audit_keeps_provider_and_model() {
    let (mut s, _d) = project();
    accept_proposal(&mut s, 1, "p1", "pours", "spills");
    run(&mut s, "file.save", json!({}));
    assert_eq!(chips(&rows(&mut s)[0])[0]["promptHash"], block_hash("p1"));

    run(&mut s, "ai.audit.write", json!({"remove": ["a-p1"]}));
    let chip = chips(&rows(&mut s)[0])[0].clone();
    assert_eq!(
        (chip["provider"].as_str(), chip["model"].as_str(), chip["requestId"].as_str()),
        (Some("claude-cli"), Some("opus-test"), Some("req-p1"))
    );
    assert!(chip["promptHash"].is_null(), "the hash went with the audit row, nothing else did");
}

#[test]
fn the_audit_is_joined_by_request_id_not_by_position() {
    let (mut s, _d) = project();
    run(
        &mut s,
        "ai.audit.write",
        json!({"rows": [{"id": "a-0", "value": {"request_id": "req-other", "attempt": 1, "payload_sha256": "f".repeat(64)}}]}),
    );
    accept_proposal(&mut s, 1, "p1", "pours", "spills");
    run(&mut s, "file.save", json!({}));
    assert_eq!(chips(&rows(&mut s)[0])[0]["promptHash"], block_hash("p1"), "an audit row listed first and meant for another request is skipped");
}

#[test]
fn a_reverted_proposal_shows_as_withdrawn() {
    let (mut s, _d) = project();
    accept_proposal(&mut s, 1, "p1", "pours", "spills");
    run(&mut s, "file.save", json!({}));
    let accepted = link(&s).side_row(T_DECISIONS, "p1").unwrap().unwrap();
    let revert = json!({"table": T_DECISIONS, "id": "p1", "expect": accepted, "value": {"status": "reverted", "at": 1}});
    run(&mut s, "project.applyPatches", json!({"patches": [revert]}));
    type_at(&mut s, 1, " Steam rises.");
    run(&mut s, "file.save", json!({}));

    let listed = rows(&mut s);
    assert_eq!(listed.len(), 3);
    assert!(chips(&listed[0]).is_empty(), "the withdrawal is not a second chip");
    let chip = &chips(&listed[1])[0];
    assert_eq!((chip["proposalId"].as_str(), chip["withdrawn"].as_bool()), (Some("p1"), Some(true)));
}

fn set_filler(root: &Path, bytes: u64) {
    let folder = root.join("versions").join("zz");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::File::create(folder.join("filler")).unwrap().set_len(bytes).unwrap();
}

#[test]
fn the_warning_appears_above_200_mb_and_prunes_nothing() {
    let d = dir();
    let (mut s, root) = project_from(d.path(), &write_story(d.path()));
    type_at(&mut s, 1, " Steam rises.");
    type_at(&mut s, 3, " Late.");
    run(&mut s, "file.save", json!({}));
    let disk = run(&mut s, "version.list", json!({}))["disk"].clone();
    let base = disk["bytes"].as_u64().unwrap();
    assert_eq!((disk["warnBytes"].as_u64(), disk["over"].as_bool()), (Some(VERSIONS_WARN_BYTES), Some(false)));
    assert_eq!(VERSIONS_WARN_BYTES, 200 * 1024 * 1024);

    set_filler(&root, VERSIONS_WARN_BYTES - base);
    assert_eq!(run(&mut s, "version.list", json!({}))["disk"]["over"], false, "exactly 200 MB is not above it");
    set_filler(&root, VERSIONS_WARN_BYTES - base + 1);
    let listed = run(&mut s, "version.list", json!({}));
    assert_eq!(listed["disk"]["over"], true);
    assert_eq!(listed["versions"].as_array().unwrap().len(), 2);
    assert!(listed["versions"].as_array().unwrap().iter().all(|v| v["textKept"] == true), "the warning frees nothing by itself");
    assert_eq!(
        run(&mut s, "version.list", json!({}))["disk"]["bytes"].as_u64(),
        Some(VERSIONS_WARN_BYTES + 1),
        "and listing twice still frees nothing"
    );
}

fn two_saved_texts(s: &mut Session) -> Vec<Value> {
    type_at(s, 1, " Steam rises.");
    run(s, "file.save", json!({}));
    type_at(s, 1, " More steam.");
    run(s, "file.save", json!({}));
    rows(s)
}

#[test]
fn a_plan_is_shown_then_run_and_the_row_stays_listed_without_its_text() {
    let (mut s, _d) = project();
    let listed = two_saved_texts(&mut s);
    let (oldest, middle, newest) = (listed[2]["id"].as_i64().unwrap(), listed[1]["id"].as_i64().unwrap(), listed[0]["id"].as_i64().unwrap());

    let plan = run(&mut s, "version.planPrune", json!({"versionIds": [oldest, newest]}));
    assert_eq!(plan["plan"]["rows"], json!([oldest]));
    assert_eq!(plan["plan"]["refused"], json!([{"versionId": newest, "why": "newest"}]));
    assert!(plan["plan"]["freedBytes"].as_u64().unwrap() > 0);
    assert!(rows(&mut s).iter().all(|v| v["textKept"] == true), "planning changes nothing");

    let done = run(&mut s, "version.prune", json!({"plan": plan["plan"]}));
    assert_eq!(done["pruned"]["rows"], 1);
    assert_eq!(done["pruned"]["bytesFreed"], plan["plan"]["freedBytes"]);
    let after = rows(&mut s);
    assert_eq!(after.len(), 3, "no row goes");
    assert_eq!(after[2]["textKept"], false);
    assert_eq!((after[1]["textKept"].clone(), after[0]["textKept"].clone()), (json!(true), json!(true)));
    assert!(s.run("version.compare", &json!({"a": {"version": oldest}, "b": {"version": middle}})).is_err(), "a pruned text cannot be compared");
    assert!(s.run("version.restore", &json!({"versionId": oldest})).is_err(), "nor restored");
    assert!(matches!(s.run("version.prune", &json!({"plan": plan["plan"]})), Err(CmdError::Failed(m)) if m.contains("stale")), "a plan is run once");
}

#[test]
fn pinning_keeps_a_version_out_of_every_plan() {
    let (mut s, _d) = project();
    let listed = two_saved_texts(&mut s);
    let oldest = listed[2]["id"].as_i64().unwrap();
    let pinned = run(&mut s, "version.pin", json!({"version": oldest, "pinned": true}));
    assert_eq!(pinned["version"]["pinned"], true);
    assert_eq!(rows(&mut s)[2]["pinned"], true);
    let plan = run(&mut s, "version.planPrune", json!({"versionIds": [oldest]}));
    assert_eq!(plan["plan"]["refused"], json!([{"versionId": oldest, "why": "pinned"}]));
    run(&mut s, "version.pin", json!({"version": oldest, "pinned": false}));
    assert_eq!(run(&mut s, "version.planPrune", json!({"versionIds": [oldest]}))["plan"]["rows"], json!([oldest]));
}

#[test]
fn the_prune_commands_refuse_what_is_not_this_documents_and_stay_human_only() {
    let (mut s, _d) = project();
    assert!(matches!(s.run("version.planPrune", &json!({"versionIds": [999]})), Err(CmdError::Params(_))));
    assert!(matches!(s.run("version.planPrune", &json!({})), Err(CmdError::Params(_))));
    assert!(matches!(s.run("version.pin", &json!({"version": 999, "pinned": true})), Err(CmdError::Params(_))));
    assert!(matches!(s.run("version.pin", &json!({"version": 1})), Err(CmdError::Params(_))));
    assert!(matches!(s.run("version.prune", &json!({"plan": {"rows": [1]}})), Err(CmdError::Params(_))));
    for id in ["version.planPrune", "version.prune", "version.pin"] {
        assert!(crate::cmd::is_human_only(id), "{id}");
    }
}

fn ai_hunks(report: &Value) -> Vec<(String, Value)> {
    report["diffs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d.get("ai").is_some())
        .map(|d| (d["text"].as_str().unwrap().to_string(), d["ai"].clone()))
        .collect()
}

#[test]
fn a_human_edit_sharing_a_word_with_the_accepted_text_gets_no_chip() {
    let (mut s, _d) = project();
    let first = rows(&mut s)[0]["id"].clone();
    accept_proposal(&mut s, 1, "p1", "the coffee", "the tea");
    type_at(&mut s, 6, " by the tea");
    run(&mut s, "file.save", json!({}));
    let second = rows(&mut s)[0]["id"].clone();

    let report = run(&mut s, "version.compare", json!({"a": {"version": first}, "b": {"version": second}}));
    assert_eq!(report["diffs"].as_array().unwrap().len(), 2, "both paragraphs changed");
    assert_eq!(ai_hunks(&report), [("Mara pours the tea.".to_string(), json!([0]))], "only the accepted paragraph carries the chip");
    let tagged: Vec<_> = report["scenes"].as_array().unwrap().iter().filter(|g| g.get("ai").is_some()).collect();
    assert_eq!(tagged.len(), 1);
    assert_eq!(tagged[0]["scene"], "INT. KITCHEN - DAY");
}

#[test]
fn a_decision_recorded_without_the_paragraph_text_marks_no_hunk() {
    let (mut s, _d) = project();
    let first = rows(&mut s)[0]["id"].clone();
    let block = s.script.paras[1].id.unwrap().to_string();
    let proposal = json!({"blockId": block, "provider": "claude-cli", "model": "opus-test", "requestId": "req-old"});
    run(&mut s, "ai.proposal.record", json!({"rows": [{"id": "old", "value": proposal}]}));
    let decision = json!({"status": "accepted", "at": 1, "blockId": block, "start": 0, "end": 7, "inserted": "the tea"});
    run(&mut s, "project.applyPatches", json!({"patches": [{"table": T_DECISIONS, "id": "old", "expect": null, "value": decision}]}));
    type_at(&mut s, 1, " With the tea.");
    run(&mut s, "file.save", json!({}));
    let second = rows(&mut s)[0]["id"].clone();

    let report = run(&mut s, "version.compare", json!({"a": {"version": first}, "b": {"version": second}}));
    assert!(ai_hunks(&report).is_empty(), "no substring fallback");
    assert!(report["scenes"].as_array().unwrap().iter().all(|g| g.get("ai").is_none()));
}
