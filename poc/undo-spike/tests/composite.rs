mod common;

use common::*;
use scriptcraft_doc::Script;
use serde_json::json;
use storycraft_undo_spike::*;

fn rename() -> RenameCharacter {
    RenameCharacter { character: "clara".into(), new_name: "Claire".into() }
}

fn snapshot(s: &StorySession) -> (Vec<(String, String)>, StoryState) {
    (view(&s.script), s.state.clone())
}

#[test]
fn rename_is_one_step_across_script_bible_and_notes_and_undo_redo_are_exact() {
    let (mut s, _db) = project();
    let before = snapshot(&s);
    s.apply(&rename()).expect("rename");
    let after = snapshot(&s);

    assert_eq!(s.undo_len(), 1, "two replace passes and the patches are one entry");
    assert_eq!(text_of(&s.script, "c1"), "CLAIRE");
    assert_eq!(text_of(&s.script, "a1"), "Claire enters. Marc waits.");
    assert_eq!(text_of(&s.script, "d2"), "Claire, wait.");
    let ch = s.state.get("characters", "clara").expect("row");
    assert_eq!(ch["name"], "Claire");
    assert_eq!(ch["aliases"], json!(["Clarou", "Clara"]));
    let n1 = s.state.get("notes", "n1").expect("row");
    assert_eq!((n1["start"].as_u64(), n1["end"].as_u64(), n1["quote"].as_str()), (Some(0), Some(6), Some("Claire")));
    let n2 = s.state.get("notes", "n2").expect("row");
    assert_eq!((n2["start"].as_u64(), n2["end"].as_u64(), n2["quote"].as_str()), (Some(15), Some(19), Some("Marc")));
    assert_eq!(s.state.get("notes", "n4").expect("row")["status"], "ambiguous", "an occurrence cuts the range: nothing is claimed");

    for _ in 0..3 {
        assert_eq!(s.undo(), Ok(true));
        assert_eq!(snapshot(&s), before, "undo restores the script and every store");
        assert_eq!(s.redo(), Ok(true));
        assert_eq!(snapshot(&s), after, "redo reapplies all of it");
    }
}

#[test]
fn undo_steps_interleave_with_plain_typing_in_one_chronological_stack() {
    let (mut s, _db) = project();
    let s0 = snapshot(&s);
    type_char(&mut s, "a");
    type_char(&mut s, "b");
    let s1 = snapshot(&s);
    s.apply(&rename()).expect("rename");
    let s2 = snapshot(&s);
    type_char(&mut s, "c");
    type_char(&mut s, "d");
    assert_eq!(s.undo_len(), 3, "typing before and after the action are two separate runs");

    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), s2);
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), s1, "the rename step took the bible and the notes with it");
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), s0);
    assert_eq!(s.undo(), Ok(false));
    for _ in 0..3 {
        assert_eq!(s.redo(), Ok(true));
    }
    assert_eq!(text_of(&s.script, "a2"), "Claire and Marc stand.abcd");
    assert!(s.state.get("characters", "clara").is_some_and(|c| c["name"] == "Claire"));
}

#[test]
fn a_new_edit_after_undo_drops_the_redo_steps_with_their_side_effects() {
    let (mut s, _db) = project();
    s.apply(&rename()).expect("rename");
    s.undo().expect("undo");
    assert!(s.can_redo());
    type_char(&mut s, "x");
    assert!(!s.can_redo());
    assert_eq!(s.state.get("characters", "clara").expect("row")["name"], "Clara");
}

/// Types first and last: the two ends where a group meets a typing run.
struct TypeThenTag;

impl StoryCraftAction for TypeThenTag {
    fn label(&self) -> &'static str {
        "Type, replace, type"
    }
    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError> {
        Ok(Plan {
            script_steps: vec![
                ScriptStep::InsertText { block: "a2".into(), at: 0, text: ">".into() },
                ScriptStep::ReplaceAll { find: "stand".into(), with: "sit".into() },
                ScriptStep::InsertText { block: "a2".into(), at: 0, text: "<".into() },
            ],
            patches: vec![state.patch("cards", "h2", Some(json!({"synopsis": "tagged"})))],
            impacts: vec![],
            base_sha: sha(&script_text(script)),
        })
    }
}

#[test]
fn a_group_started_right_after_typing_does_not_swallow_the_typing_step() {
    let (mut s, _db) = project();
    let s0 = snapshot(&s);
    type_char(&mut s, "x");
    let typed = snapshot(&s);
    s.apply(&TypeThenTag).expect("action");
    assert_eq!(s.undo_len(), 2);
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), typed, "one undo reverts the action only");
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), s0);
}

#[test]
fn typing_right_after_a_group_starts_a_new_step_instead_of_joining_it() {
    let (mut s, _db) = project();
    s.apply(&TypeThenTag).expect("action");
    let tagged = snapshot(&s);
    type_char(&mut s, "y");
    assert_eq!(s.undo_len(), 2);
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), tagged);
}

#[test]
fn a_failed_group_after_typing_leaves_the_typing_step_alone() {
    let (mut s, _db) = project();
    let s0 = snapshot(&s);
    type_char(&mut s, "x");
    let typed = snapshot(&s);
    s.fault = Some((Phase::AfterScriptStep(1), FaultKind::Error));
    assert_eq!(s.apply(&TypeThenTag), Err(ActionError::Injected(Phase::AfterScriptStep(1))));
    assert_eq!(snapshot(&s), typed);
    assert_eq!(s.undo_len(), 1);
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), s0, "the typing step is still one whole step");
}

#[test]
fn a_failure_at_any_point_rolls_back_every_store() {
    let phases = [Phase::AfterScriptStep(0), Phase::AfterScriptStep(1), Phase::BeforeSide, Phase::AfterSide];
    for phase in phases {
        for kind in [FaultKind::Error, FaultKind::Panic] {
            let (mut s, _db) = project();
            type_char(&mut s, "x");
            s.undo().expect("undo");
            let before = snapshot(&s);
            let events = s.registry.events.clone();
            s.fault = Some((phase, kind));
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.apply(&rename())));
            let r = r.expect("a panic inside an action never escapes");
            assert!(r.is_err(), "{phase:?} {kind:?}");
            assert_eq!(snapshot(&s), before, "{phase:?} {kind:?}: script and stores as before");
            assert!(s.state.pending().is_empty(), "{phase:?} {kind:?}");
            assert_eq!(s.undo_len(), 0, "{phase:?} {kind:?}: no entry");
            assert!(s.can_redo(), "{phase:?} {kind:?}: a failed action leaves the redo stack alone");
            assert_eq!(s.registry.events, events);
        }
    }
}

#[test]
fn a_row_changed_between_preview_and_apply_is_a_conflict_and_changes_nothing() {
    let (mut s, _db) = project();
    let plan = s.preview(&rename()).expect("plan");
    let other = s.state.patch("characters", "clara", Some(json!({"name": "Clara", "aliases": []})));
    s.state.apply(&[other], false).expect("someone else wrote the row");
    let before = snapshot(&s);
    assert!(matches!(s.apply_plan(plan, "Rename"), Err(ActionError::Conflict(_))));
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.undo_len(), 0);
}

#[test]
fn undo_does_not_erase_what_a_machine_writer_appended_meanwhile() {
    let (mut s, _db) = project();
    let before = snapshot(&s);
    s.apply(&rename()).expect("rename");
    let appended = s.state.patch("proposals", "p9", Some(json!({"status": "pending"})));
    s.state.apply(&[appended], false).expect("the AI pipeline appends a row");
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(s.state.get("proposals", "p9"), Some(&json!({"status": "pending"})), "the appended row survives the undo");
    assert_eq!(s.state.get("characters", "clara").expect("row")["name"], "Clara", "the renamed rows are back");
    assert!(before.1.get("proposals", "p9").is_none(), "restoring a whole-state snapshot would have dropped the row");
}

#[test]
fn an_undo_entry_weighs_what_the_action_touched_not_what_the_store_holds() {
    let (mut s, _db) = project();
    let bulk: Vec<Patch> = (0..10_000).map(|i| s.state.patch("bulk", &format!("r{i}"), Some(json!({"text": "x".repeat(150), "n": i})))).collect();
    s.state.apply(&bulk, false).expect("bulk rows");
    let plan = s.preview(&rename()).expect("plan");
    let entry = serde_json::to_vec(&(&plan.patches, inverse_all(&plan.patches))).expect("json").len();
    let store = serde_json::to_vec(s.state.all_rows()).expect("json").len();
    eprintln!("undo entry: {entry} bytes for {} patches; whole store: {store} bytes", plan.patches.len());
    assert!(entry < 4096, "{entry}");
    assert!(store > 100 * entry, "{store} vs {entry}");
}

#[test]
fn a_script_edited_between_preview_and_apply_makes_the_plan_stale() {
    let (mut s, _db) = project();
    let plan = s.preview(&rename()).expect("plan");
    type_char(&mut s, "x");
    let before = snapshot(&s);
    assert_eq!(s.apply_plan(plan, "Rename"), Err(ActionError::StalePlan));
    assert_eq!(snapshot(&s), before);
}

#[test]
fn an_undo_whose_rows_were_changed_elsewhere_is_refused_and_moves_nothing() {
    let (mut s, _db) = project();
    s.apply(&rename()).expect("rename");
    let after = snapshot(&s);
    let tamper = s.state.patch("characters", "clara", Some(json!({"name": "Other", "aliases": []})));
    s.state.apply(std::slice::from_ref(&tamper), false).expect("tamper");
    let tampered = snapshot(&s);
    assert!(matches!(s.undo(), Err(UndoError::Conflict(_))));
    assert_eq!(snapshot(&s), tampered, "script and stores untouched");
    assert!(s.can_undo() && !s.can_redo());
    s.state.apply(&[tamper.inverse()], false).expect("restore");
    assert_eq!(snapshot(&s), after);
    assert_eq!(s.undo(), Ok(true));
}

struct Bump(u64);

impl StoryCraftAction for Bump {
    fn label(&self) -> &'static str {
        "Bump"
    }
    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError> {
        Ok(Plan {
            script_steps: vec![],
            patches: vec![state.patch("counters", "n", Some(json!(self.0)))],
            impacts: vec![],
            base_sha: sha(&script_text(script)),
        })
    }
}

#[test]
fn a_side_only_action_is_an_undo_step_and_the_cap_trims_the_oldest_with_their_effects() {
    let (mut s, _db) = project();
    for i in 1..=505 {
        s.apply(&Bump(i)).expect("bump");
    }
    assert_eq!(s.undo_len(), UNDO_LIMIT);
    while s.undo().expect("undo") {}
    assert_eq!(s.state.get("counters", "n"), Some(&json!(5)), "the five oldest steps are beyond the cap");
    while s.redo().expect("redo") {}
    assert_eq!(s.state.get("counters", "n"), Some(&json!(505)));
}

#[test]
fn deleting_a_scene_then_undoing_revives_the_ids_and_the_card_and_never_untombstones_by_hand() {
    let (mut s, _db) = project();
    let before = snapshot(&s);
    s.apply(&DeleteScene { heading: "h2".into() }).expect("delete");
    assert!(s.registry.is_tombstoned("h2") && s.registry.is_tombstoned("a2"));
    assert!(s.state.get("cards", "h2").is_none());
    assert!(s.registry.consistent_with(&s.script));

    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), before);
    assert!(!s.registry.is_tombstoned("h2") && !s.registry.is_tombstoned("a2"));
    assert!(s.registry.consistent_with(&s.script));
    assert_eq!(s.registry.events.iter().filter(|e| matches!(e, Event::Revived(_))).count(), 2);

    assert_eq!(s.redo(), Ok(true));
    assert!(s.registry.is_tombstoned("a2"), "redo tombstones again; the journal keeps growing");
    assert!(s.registry.events.len() >= 6);
}

#[test]
fn an_aborted_scene_deletion_leaves_no_tombstone_behind() {
    let (mut s, _db) = project();
    s.fault = Some((Phase::BeforeSide, FaultKind::Error));
    assert!(s.apply(&DeleteScene { heading: "h2".into() }).is_err());
    assert!(s.registry.events.is_empty(), "the registry only sees committed states");
    assert!(!s.registry.is_tombstoned("h2"));
}

fn proposal(state: &StoryState) -> Vec<Patch> {
    vec![state.patch(
        "proposals",
        "p1",
        Some(json!({"block": "d2", "start": 0, "end": 5, "expect": "Clara", "with": "Claire!", "status": "pending",
                    "fact": {"id": "f1", "text": "Marc calls her Claire"}})),
    )]
}

#[test]
fn accepting_a_proposal_is_one_step_and_its_undo_restores_text_fact_and_status() {
    let (mut s, _db) = project();
    let seed = proposal(&s.state);
    s.state.apply(&seed, false).expect("proposal stored by the AI pipeline");
    s.state.mark_checkpoint();
    let before = snapshot(&s);

    s.apply(&AcceptProposal { proposal: "p1".into() }).expect("accept");
    assert_eq!(text_of(&s.script, "d2"), "Claire!, wait.");
    assert_eq!(s.state.get("proposals", "p1").expect("row")["status"], "accepted");
    assert_eq!(s.state.get("facts", "f1").expect("row")["status"], "canonical");
    assert_eq!(s.undo_len(), 1);

    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), before, "text bit for bit, proposal pending again, fact gone");
    s.apply(&AcceptProposal { proposal: "p1".into() }).expect("the proposal is not stale after an exact undo");
}

#[test]
fn a_proposal_whose_passage_changed_is_refused_and_nothing_moves() {
    let (mut s, _db) = project();
    let seed = proposal(&s.state);
    s.state.apply(&seed, false).expect("proposal");
    s.edit("Type Text", false, |sc| {
        let i = block_index(sc, "d2")?;
        sc.insert_text(scriptcraft_doc::Pos::new(i, 0), "Oh ").map(|_| ()).map_err(|e| e.to_string())
    })
    .expect("edit");
    let before = snapshot(&s);
    assert!(matches!(s.apply(&AcceptProposal { proposal: "p1".into() }), Err(ActionError::Invalid(m)) if m.contains("stale")));
    assert_eq!(snapshot(&s), before);
}

struct WriteTwice;

impl StoryCraftAction for WriteTwice {
    fn label(&self) -> &'static str {
        "Write twice"
    }
    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError> {
        let first = state.patch("counters", "n", Some(json!(2)));
        let second = Patch { expect: first.value.clone(), value: Some(json!(3)), ..first.clone() };
        Ok(Plan { script_steps: vec![], patches: vec![first, second], impacts: vec![], base_sha: sha(&script_text(script)) })
    }
}

#[test]
fn the_inverse_of_an_action_that_writes_a_row_twice_runs_backwards() {
    let (mut s, _db) = project();
    let before = snapshot(&s);
    s.apply(&WriteTwice).expect("action");
    assert_eq!(s.state.get("counters", "n"), Some(&json!(3)));
    assert_eq!(s.undo(), Ok(true));
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.redo(), Ok(true));
    assert_eq!(s.state.get("counters", "n"), Some(&json!(3)));
}

#[test]
fn renaming_an_uppercase_name_into_a_longer_one_does_not_rewrite_the_replacement() {
    let sc = script();
    let mut db = ProjectDb::create(&script_text(&sc));
    db.seed(&[StoryState::default().patch("characters", "clara", Some(json!({"name": "CLARA", "aliases": []})))]);
    let mut s = StorySession::new(sc, db.load_state(), db.revision());
    s.apply(&RenameCharacter { character: "clara".into(), new_name: "CLARABEL".into() }).expect("rename");
    assert_eq!(text_of(&s.script, "c1"), "CLARABEL");
    assert_eq!(s.state.get("characters", "clara").expect("row")["name"], "CLARABEL");
}
