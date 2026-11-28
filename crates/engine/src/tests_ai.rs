//! AI storage and decisions (SC-019c): accepting is one undo step on the exact block, refusing leaves the text,
//! and the rows live where ADR-004 and ADR-005 say.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};

use crate::cmd::ai::{T_AUDIT, T_DECISIONS, T_POLICY, T_PROPOSALS, block_hash, is_stale};
use crate::tests_project::{dir, link, project_from, run, write_story};
use crate::{CmdError, Session};

/// The action paragraph "Mara pours the coffee." (index 1), its id and a proposal row replacing "pours".
fn proposal(s: &Session) -> (usize, Value) {
    let para = 1;
    let text = &s.script.paras[para].text;
    let start = text.find("pours").unwrap();
    let row = json!({
        "blockId": s.script.paras[para].id.unwrap().to_string(), "blockHash": block_hash(text), "start": start, "end": start + 5,
        "expected": "pours", "replacement": "spills",
    });
    (para, row)
}

fn record(s: &mut Session, id: &str) -> (usize, Value) {
    let (para, row) = proposal(s);
    run(s, "ai.proposal.record", json!({"rows": [{"id": id, "value": row}]}));
    (para, row)
}

fn accept_params(s: &Session, id: &str, row: &Value) -> Value {
    let text = &s.script.paras[1].text;
    json!({"proposalId": id, "blockId": row["blockId"], "blockHash": block_hash(text), "start": row["start"], "end": row["end"],
        "expected": row["expected"], "replacement": row["replacement"]})
}

fn text(s: &Session) -> String {
    s.script.paras[1].text.clone()
}

#[test]
fn accepting_is_one_undo_step_and_undo_brings_back_the_text_and_the_pending_state() {
    let d = dir();
    let (mut s, _) = project_from(d.path(), &write_story(d.path()));
    let before = text(&s);
    let (_, row) = record(&mut s, "r1-1");
    assert!(link(&s).side_row(T_DECISIONS, "r1-1").unwrap().is_none(), "recording a proposal decides nothing");
    assert_eq!(text(&s), before, "recording a proposal never touches the text");
    let steps = s.undo_depth();
    let p = accept_params(&s, "r1-1", &row);
    run(&mut s, "ai.proposal.accept", p);
    assert_eq!(text(&s), "Mara spills the coffee.");
    assert_eq!(s.undo_depth(), steps + 1, "text and decision row are ONE step");
    let decision = link(&s).side_row(T_DECISIONS, "r1-1").unwrap().unwrap();
    assert_eq!(decision["status"], "accepted");
    assert_eq!(decision["inserted"], "spills");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(text(&s), before);
    assert!(link(&s).side_row(T_DECISIONS, "r1-1").unwrap().is_none(), "undo makes the proposal pending again");
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(text(&s), "Mara spills the coffee.");
    assert!(link(&s).side_row(T_DECISIONS, "r1-1").unwrap().is_some());
}

#[test]
fn a_changed_block_refuses_the_accept_and_applies_nothing() {
    let d = dir();
    let (mut s, _) = project_from(d.path(), &write_story(d.path()));
    let (_, row) = record(&mut s, "r1-1");
    let p = accept_params(&s, "r1-1", &row);
    run(&mut s, "caret.set", json!({"para": 1, "off": 0}));
    run(&mut s, "text.insert", json!({"text": "Quietly. "}));
    let edited = text(&s);
    let steps = s.undo_depth();
    let err = s.run("ai.proposal.accept", &p).unwrap_err();
    assert!(is_stale(&err), "{err}");
    assert_eq!(text(&s), edited, "nothing applied");
    assert_eq!(s.undo_depth(), steps, "no step pushed");
    assert!(link(&s).side_row(T_DECISIONS, "r1-1").unwrap().is_none());
}

#[test]
fn a_stale_hash_is_refused_even_when_the_passage_itself_is_unchanged() {
    let d = dir();
    let (mut s, _) = project_from(d.path(), &write_story(d.path()));
    let (_, row) = record(&mut s, "r1-1");
    let mut p = accept_params(&s, "r1-1", &row);
    p["blockHash"] = json!(block_hash("another text"));
    assert!(is_stale(&s.run("ai.proposal.accept", &p).unwrap_err()));
    assert_eq!(text(&s), "Mara pours the coffee.");
}

#[test]
fn an_anchor_that_is_not_the_proposals_own_is_refused() {
    let d = dir();
    let (mut s, _) = project_from(d.path(), &write_story(d.path()));
    let (_, row) = record(&mut s, "r1-1");
    let mut p = accept_params(&s, "r1-1", &row);
    p["replacement"] = json!("drops");
    assert!(matches!(s.run("ai.proposal.accept", &p), Err(CmdError::Params(_))));
    assert_eq!(text(&s), "Mara pours the coffee.");
}

#[test]
fn refusing_leaves_the_text_and_is_one_undoable_record() {
    let d = dir();
    let (mut s, _) = project_from(d.path(), &write_story(d.path()));
    let before = text(&s);
    record(&mut s, "r1-1");
    let steps = s.undo_depth();
    run(&mut s, "ai.proposal.refuse", json!({"proposalId": "r1-1"}));
    assert_eq!(text(&s), before);
    assert_eq!(link(&s).side_row(T_DECISIONS, "r1-1").unwrap().unwrap()["status"], "refused");
    assert_eq!(s.undo_depth(), steps + 1);
    run(&mut s, "edit.undo", json!({}));
    assert!(link(&s).side_row(T_DECISIONS, "r1-1").unwrap().is_none());
    assert_eq!(text(&s), before);
}

#[test]
fn a_proposal_is_decided_once_and_an_unknown_one_is_refused() {
    let d = dir();
    let (mut s, _) = project_from(d.path(), &write_story(d.path()));
    let (_, row) = record(&mut s, "r1-1");
    run(&mut s, "ai.proposal.refuse", json!({"proposalId": "r1-1"}));
    let p = accept_params(&s, "r1-1", &row);
    assert!(s.run("ai.proposal.accept", &p).is_err(), "a refused proposal cannot be accepted");
    assert!(s.run("ai.proposal.refuse", &json!({"proposalId": "nope-1"})).is_err());
}

#[test]
fn the_machine_rows_are_inserted_once_and_never_updated() {
    let d = dir();
    let (mut s, _) = project_from(d.path(), &write_story(d.path()));
    let (_, row) = record(&mut s, "r1-1");
    let again = run(&mut s, "ai.proposal.record", json!({"rows": [{"id": "r1-1", "value": {"blockId": "x"}}]}));
    assert_eq!(again["added"], 0);
    assert_eq!(link(&s).side_row(T_PROPOSALS, "r1-1").unwrap().unwrap(), row, "the first row stands");
}

#[test]
fn audit_and_ceiling_are_written_at_once_without_a_step_or_the_dirty_mark() {
    let d = dir();
    let (mut s, root) = project_from(d.path(), &write_story(d.path()));
    let steps = s.undo_depth();
    assert!(!s.dirty);
    run(&mut s, "ai.audit.write", json!({"rows": [{"id": "a0000001", "value": {"result": "Sent"}}]}));
    run(&mut s, "ai.audit.write", json!({"rows": [{"id": "a0000001", "value": {"result": "Done"}}]}));
    run(&mut s, "ai.ceiling.set", json!({"ceiling": "local_only"}));
    assert!(s.run("ai.ceiling.set", &json!({"ceiling": "everything"})).is_err());
    assert_eq!((s.undo_depth(), s.dirty), (steps, false));
    run(&mut s, "project.close", json!({"discardAutosave": true}));
    let r = storycraft_project::Project::open(&root, &storycraft_project::OpenOptions::default()).unwrap();
    assert_eq!(r.side_row(T_AUDIT, "a0000001").unwrap().unwrap()["result"], "Done", "durable, and the owner may replace its row");
    assert_eq!(r.side_row(T_POLICY, "project").unwrap().unwrap()["ceiling"], "local_only");
}

#[test]
fn the_log_tables_of_the_project_crate_are_the_audit_and_the_ceiling() {
    assert_eq!(storycraft_project::LOG_TABLES, [T_AUDIT, T_POLICY]);
    assert!(!storycraft_project::LOG_TABLES.contains(&T_PROPOSALS), "proposals stay insert-only");
}

#[test]
fn every_ai_write_command_is_for_the_person_at_the_keyboard() {
    for id in ["ai.proposal.record", "ai.proposal.accept", "ai.proposal.refuse", "ai.audit.write", "ai.ceiling.set"] {
        assert!(crate::cmd::is_human_only(id), "{id}");
    }
}

#[test]
fn the_decision_survives_a_save_and_a_reopen() {
    let d = dir();
    let (mut s, root) = project_from(d.path(), &write_story(d.path()));
    let (_, row) = record(&mut s, "r1-1");
    let p = accept_params(&s, "r1-1", &row);
    run(&mut s, "ai.proposal.accept", p);
    run(&mut s, "project.save", json!({"allowLossy": true}));
    run(&mut s, "project.close", json!({"discardAutosave": true}));
    let mut t = Session::new(scriptcraft_doc::Script::new());
    t.autosave_dir = Some(d.path().join("data"));
    run(&mut t, "file.open", json!({"path": root.to_str().unwrap()}));
    assert_eq!(link(&t).side_row(T_DECISIONS, "r1-1").unwrap().unwrap()["status"], "accepted");
    assert_eq!(t.script.paras[1].text, "Mara spills the coffee.");
}
