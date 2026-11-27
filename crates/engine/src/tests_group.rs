//! Undo groups, side effects carried by undo steps, and the history cap (ADR-004).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use scriptcraft_doc::{BlockId, Script};
use serde_json::{Value, json};
use storycraft_identity::{EventKind, Revival};

use crate::tests_identity::{ids, story};
use crate::{GroupError, Selection, Session, SideEffect, SideEffects};
use scriptcraft_doc::Pos;

type Log = Arc<Mutex<Vec<String>>>;

struct Recorder {
    log: Log,
    refuse: Arc<Mutex<bool>>,
}

impl Recorder {
    fn step(&self, what: &str, e: &SideEffect) -> Result<(), String> {
        if *self.refuse.lock().unwrap() {
            return Err("refused".into());
        }
        self.log.lock().unwrap().push(format!("{what} {}", e.downcast_ref::<u32>().unwrap()));
        Ok(())
    }
}

impl SideEffects for Recorder {
    fn revert(&mut self, e: &SideEffect) -> Result<(), String> {
        self.step("revert", e)
    }
    fn reapply(&mut self, e: &SideEffect) -> Result<(), String> {
        self.step("reapply", e)
    }
}

fn session() -> (Session, Log, Arc<Mutex<bool>>) {
    let mut s = Session::new(Script::new());
    let log = Log::default();
    let refuse = Arc::new(Mutex::new(false));
    s.side_effects = Some(Box::new(Recorder { log: log.clone(), refuse: refuse.clone() }));
    (s, log, refuse)
}

fn type_text(s: &mut Session, t: &str) {
    s.run("text.insert", &json!({"text": t})).unwrap();
}

fn text(s: &Session) -> String {
    s.script.paras.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("|")
}

fn texts(s: &Session) -> Vec<String> {
    s.script.paras.iter().map(|p| p.text.clone()).collect()
}

fn effect(n: u32) -> Option<SideEffect> {
    Some(Arc::new(n))
}

fn run(s: &mut Session, id: &str, v: Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"));
}

fn caret(s: &mut Session, para: usize, off: usize) {
    s.sel = Selection::caret(Pos::new(para, off));
}

/// A session over three scenes of five blocks.
fn story_session() -> Session {
    Session::new(story())
}

fn kinds_since(s: &Session, from: usize) -> Vec<EventKind> {
    s.identity_events()[from..].iter().map(|e| e.kind.clone()).collect()
}

fn select_scene(s: &mut Session, scene: usize) {
    let (a, b) = (scene * 5, scene * 5 + 4);
    let end = s.script.paras[b].text.len();
    s.sel = Selection { anchor: Pos::new(a, 0), focus: Pos::new(b, end) };
}

fn assert_no_live_id_is_retired(s: &Session) {
    let v = ids(&s.script);
    let set: std::collections::HashSet<_> = v.iter().collect();
    assert_eq!(set.len(), v.len(), "ids are unique");
    for id in v {
        assert!(!s.identity.is_retired(id), "a live id is never retired: {id}");
    }
}

// ---- groups and side effects ----

#[test]
fn a_group_is_one_undo_step_that_carries_its_side_effect() {
    let (mut s, log, _) = session();
    let start = text(&s);
    s.begin_group();
    type_text(&mut s, "a");
    s.run("text.enter", &json!({})).unwrap();
    type_text(&mut s, "b");
    s.commit_group("Compose", effect(7));
    assert_eq!(s.history_len(), 1);
    let done = text(&s);
    assert!(s.undo());
    assert_eq!(text(&s), start);
    assert!(s.redo());
    assert_eq!(text(&s), done);
    assert_eq!(*log.lock().unwrap(), ["revert 7", "reapply 7"]);
}

#[test]
fn a_group_that_leaves_the_script_alone_is_still_an_undo_step() {
    let (mut s, log, _) = session();
    s.begin_group();
    s.commit_group("Side only", effect(1));
    assert_eq!(s.history_len(), 1);
    assert!(s.dirty);
    assert!(s.undo());
    assert_eq!(*log.lock().unwrap(), ["revert 1"]);
}

#[test]
fn an_aborted_group_leaves_script_selection_dirty_flag_and_redo_as_they_were() {
    let (mut s, _, _) = session();
    type_text(&mut s, "a");
    s.run("caret.docEnd", &json!({})).unwrap();
    type_text(&mut s, "b");
    assert!(s.undo());
    s.dirty = false;
    let (start, sel) = (text(&s), s.sel);
    s.begin_group();
    type_text(&mut s, "zzz");
    s.run("text.enter", &json!({})).unwrap();
    s.abort_group();
    assert_eq!((text(&s), s.sel, s.dirty), (start, sel, false));
    assert!(s.can_redo(), "a failed group keeps the redo steps");
    assert_eq!(s.history_len(), 1);
}

#[test]
fn a_refused_undo_or_redo_moves_nothing() {
    let (mut s, log, refuse) = session();
    s.begin_group();
    type_text(&mut s, "a");
    s.commit_group("Compose", effect(3));
    let done = text(&s);
    *refuse.lock().unwrap() = true;
    assert!(!s.undo());
    assert_eq!((text(&s), s.history_len(), s.status.as_str()), (done.clone(), 1, "refused"));
    *refuse.lock().unwrap() = false;
    assert!(s.undo());
    *refuse.lock().unwrap() = true;
    assert!(!s.redo());
    assert!(s.can_redo() && text(&s) != done);
    assert_eq!(*log.lock().unwrap(), ["revert 3"]);
}

#[test]
fn typing_never_merges_across_a_group_boundary() {
    let (mut s, _, _) = session();
    type_text(&mut s, "x");
    s.begin_group();
    type_text(&mut s, "y");
    s.commit_group("Compose", effect(1));
    type_text(&mut s, "z");
    assert_eq!(s.history_len(), 3);
    assert!(s.undo());
    assert!(s.undo());
    assert_eq!(text(&s), "X", "the first paragraph is a scene heading, uppercased");
}

#[test]
fn a_group_at_the_cap_keeps_every_older_step_but_the_oldest() {
    let (mut s, _, _) = session();
    for _ in 0..500 {
        type_text(&mut s, "a");
        s.run("caret.docEnd", &json!({})).unwrap();
    }
    assert_eq!(s.history_len(), 500);
    s.begin_group();
    type_text(&mut s, "b");
    s.run("text.enter", &json!({})).unwrap();
    s.run("caret.docEnd", &json!({})).unwrap();
    type_text(&mut s, "c");
    s.commit_group("Compose", effect(1));
    assert_eq!(s.history_len(), 500, "one new step, the oldest dropped, none lost inside the group");
    assert!(s.undo());
    assert_eq!(s.script.paras.iter().map(|p| p.text.len()).sum::<usize>(), 500);
}

#[test]
fn a_step_with_a_side_effect_is_refused_when_nothing_can_run_it() {
    let (mut s, log, _) = session();
    s.begin_group();
    type_text(&mut s, "a");
    s.commit_group("Compose", effect(5));
    let done = text(&s);
    s.side_effects = None;
    assert!(!s.undo());
    assert_eq!((text(&s), s.history_len()), (done.clone(), 1), "the script did not move alone");
    assert!(!s.status.is_empty());
    s.side_effects = Some(Box::new(Recorder { log: log.clone(), refuse: Arc::default() }));
    assert!(s.undo());
    assert_ne!(text(&s), done);
    s.side_effects = None;
    assert!(!s.redo(), "redo is refused the same way");
    assert!(s.can_redo());
}

#[test]
fn a_refused_undo_leaves_the_identity_registry_alone() {
    let mut s = story_session();
    let (log, refuse) = (Log::default(), Arc::new(Mutex::new(false)));
    s.side_effects = Some(Box::new(Recorder { log, refuse: refuse.clone() }));
    s.begin_group();
    select_scene(&mut s, 1);
    run(&mut s, "text.delete", json!({}));
    s.commit_group("Delete scene", effect(1));
    let (events, now) = (s.identity_events().len(), ids(&s.script));
    *refuse.lock().unwrap() = true;
    assert!(!s.undo());
    assert_eq!((s.identity_events().len(), ids(&s.script)), (events, now), "nothing moved, nothing logged");
}

#[test]
fn undo_and_redo_wait_for_the_open_group_and_groups_do_not_nest() {
    let (mut s, _, _) = session();
    type_text(&mut s, "a");
    s.run("caret.docEnd", &json!({})).unwrap();
    type_text(&mut s, "b");
    assert!(s.undo());
    assert!(s.begin_group());
    type_text(&mut s, "c");
    let inside = text(&s);
    assert!(!s.undo() && !s.redo(), "history does not move under an open group");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(text(&s), inside);
    assert!(!s.begin_group(), "the open group is kept");
    s.commit_group("Compose", None);
    assert_eq!(text(&s), inside, "the nested begin did not reset the group");
    assert!(s.undo());
}

#[test]
fn replacing_the_script_drops_an_open_group() {
    let (mut s, _, _) = session();
    s.begin_group();
    type_text(&mut s, "a");
    s.replace_script(Script::new());
    s.commit_group("Late", effect(1));
    assert_eq!(s.history_len(), 0, "a commit with no group is ignored");
    type_text(&mut s, "b");
    assert_eq!(s.history_len(), 1, "commands record steps again");
}

#[test]
fn group_closure_commits_on_success_and_aborts_on_error_or_panic() {
    let (mut s, log, _) = session();
    type_text(&mut s, "x");
    let start = text(&s);

    let out = s.group("Compose", |s| -> Result<_, String> {
        type_text(s, "y");
        Ok((42, effect(9)))
    });
    assert_eq!(out, Ok(42));
    assert!(s.undo());
    assert_eq!(*log.lock().unwrap(), ["revert 9"]);
    assert!(s.redo());

    let done = text(&s);
    let out = s.group("Compose", |s| -> Result<((), Option<SideEffect>), String> {
        type_text(s, "zzz");
        Err("no".into())
    });
    assert_eq!(out, Err(GroupError::Failed("no".to_string())));
    assert_eq!(text(&s), done);

    let out = s.group("Compose", |s| -> Result<((), Option<SideEffect>), String> {
        type_text(s, "zzz");
        panic!("boom");
    });
    assert_eq!(out, Err(GroupError::Panicked));
    assert_eq!(text(&s), done);
    assert!(s.begin_group(), "no group is left open");
    s.abort_group();
    assert_eq!(s.history_len(), 2, "the typed step and the committed group, nothing from the failures");
    assert_ne!(start, done);
}

#[test]
fn a_group_inside_a_group_is_refused() {
    let (mut s, _, _) = session();
    s.begin_group();
    let out = s.group("Inner", |_| -> Result<((), Option<SideEffect>), ()> { Ok(((), None)) });
    assert_eq!(out, Err(GroupError::Open));
    s.abort_group();
}

// ---- identity inside groups ----

#[test]
fn the_identity_observer_is_deferred_inside_a_group_and_runs_once_at_commit() {
    let mut s = story_session();
    let before = ids(&s.script);
    let n = s.identity_events().len();
    s.begin_group();
    caret(&mut s, 1, 6);
    run(&mut s, "text.enter", json!({}));
    caret(&mut s, 6, 6);
    run(&mut s, "text.enter", json!({}));
    assert_eq!(s.identity_events().len(), n, "no event while the group is open");
    s.commit_group("Compose", None);
    assert_no_live_id_is_retired(&s);
    let ev = kinds_since(&s, n);
    assert_eq!(ev.iter().filter(|e| matches!(e, EventKind::Split { .. })).count(), 2, "{ev:?}");
    assert_eq!(s.script.paras.len(), before.len() + 2);
    assert!(before.iter().all(|id| ids(&s.script).contains(id)), "a split keeps the original id on one half");
}

#[test]
fn a_split_and_a_scene_move_in_one_group_are_one_step_that_restores_exact_ids() {
    let mut s = story_session();
    let before = ids(&s.script);
    let (events, history) = (s.identity_events().len(), s.history_len());
    s.begin_group();
    caret(&mut s, 1, 6);
    run(&mut s, "text.enter", json!({}));
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));
    s.commit_group("Compose", None);
    assert_eq!(s.history_len(), history + 1);
    assert_no_live_id_is_retired(&s);
    let after = ids(&s.script);
    assert_ne!(after, before);
    assert_eq!(after.len(), before.len() + 1);

    assert!(s.undo());
    assert_eq!(ids(&s.script), before, "undo restores the exact ids of the whole group");
    assert_no_live_id_is_retired(&s);
    assert!(s.redo());
    assert_eq!(ids(&s.script), after, "redo restores the exact ids too");
    assert!(s.undo() && s.redo() && s.undo());
    assert_eq!(ids(&s.script), before);
    assert!(s.identity_events().len() > events);
}

#[test]
fn an_aborted_group_leaves_no_tombstone_and_no_event() {
    let mut s = story_session();
    let before = ids(&s.script);
    let n = s.identity_events().len();
    s.begin_group();
    select_scene(&mut s, 1);
    run(&mut s, "text.delete", json!({}));
    caret(&mut s, 1, 6);
    run(&mut s, "text.enter", json!({}));
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));
    s.abort_group();
    assert_eq!(ids(&s.script), before);
    assert_eq!(s.identity_events().len(), n, "the registry never heard of the group");
    assert!(before.iter().all(|id| !s.identity.is_retired(*id)), "no stray tombstone");
    assert!(s.identity.attention().next().is_none());
    caret(&mut s, 1, 3);
    run(&mut s, "text.enter", json!({}));
    assert_no_live_id_is_retired(&s);
}

#[test]
fn a_group_that_fails_inside_leaves_the_registry_and_the_script_for_abort_to_restore() {
    let mut s = story_session();
    let before = ids(&s.script);
    let script = s.script.clone();
    let n = s.identity_events().len();
    s.begin_group();
    caret(&mut s, 1, 6);
    run(&mut s, "text.enter", json!({}));
    assert!(s.run("edit.replaceAll", &json!({"find": 7})).is_err(), "a bad parameter fails the command");
    s.abort_group();
    assert!(s.script.same_content(&script));
    assert_eq!((ids(&s.script), s.identity_events().len()), (before, n));
}

#[test]
fn undoing_a_group_that_deleted_a_scene_revives_its_ids_and_redo_retires_them_again() {
    let mut s = story_session();
    let before = ids(&s.script);
    s.begin_group();
    select_scene(&mut s, 1);
    run(&mut s, "text.delete", json!({}));
    s.commit_group("Delete scene", None);
    let after = ids(&s.script);
    assert!(s.identity.is_retired(before[6]), "the deleted body is retired at commit");
    let n = s.identity_events().len();

    assert!(s.undo());
    assert_eq!(ids(&s.script), before);
    assert!(!s.identity.is_retired(before[6]));
    assert!(
        kinds_since(&s, n).iter().any(|e| matches!(e, EventKind::Revived { id, how: Revival::History } if *id == before[6])),
        "revived with the history cause, whatever the content"
    );
    let n = s.identity_events().len();
    assert!(s.redo());
    assert_eq!(ids(&s.script), after);
    assert!(s.identity.is_retired(before[6]));
    assert!(kinds_since(&s, n).iter().any(|e| matches!(e, EventKind::Deleted { id } if *id == before[6])));
    assert_no_live_id_is_retired(&s);
}

#[test]
fn undoing_a_group_after_an_earlier_deletion_was_undone_keeps_every_id_exact() {
    let mut s = story_session();
    let origin = ids(&s.script);
    select_scene(&mut s, 2);
    run(&mut s, "text.delete", json!({}));
    let deleted = ids(&s.script);
    s.begin_group();
    caret(&mut s, 1, 6);
    run(&mut s, "text.enter", json!({}));
    run(&mut s, "scene.move", json!({"from": 0, "to": 1}));
    s.commit_group("Compose", None);
    let composed = ids(&s.script);

    assert!(s.undo());
    assert_eq!(ids(&s.script), deleted);
    assert!(s.undo(), "the deletion is revived across the group's own undo");
    assert_eq!(ids(&s.script), origin);
    assert!(!s.identity.is_retired(origin[12]));
    assert!(s.redo() && s.redo());
    assert_eq!(ids(&s.script), composed);
    assert_no_live_id_is_retired(&s);
    let all: Vec<BlockId> = ids(&s.script);
    for id in &origin {
        assert!(all.contains(id) || s.identity.knows(*id), "{id} is live or still known");
    }
}

#[test]
fn a_group_that_changes_nothing_in_the_script_logs_nothing() {
    let mut s = story_session();
    let n = s.identity_events().len();
    s.begin_group();
    caret(&mut s, 1, 6);
    run(&mut s, "text.enter", json!({}));
    run(&mut s, "text.backspace", json!({}));
    s.commit_group("Compose", effect(1));
    assert_eq!(texts(&s), texts(&story_session()));
    assert_eq!(kinds_since(&s, n), []);
    assert_no_live_id_is_retired(&s);
}

// ---- the cap and the side effect ----

#[test]
fn the_cap_drops_the_oldest_step_with_its_effect_and_keeps_the_rest_exact() {
    let (mut s, log, _) = session();
    for i in 0..505u32 {
        s.begin_group();
        s.commit_group("Side only", effect(i));
    }
    assert_eq!(s.history_len(), 500);
    for _ in 0..500 {
        assert!(s.undo());
    }
    assert!(!s.undo());
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 500);
    assert_eq!(log[0], "revert 504");
    assert_eq!(log[499], "revert 5", "the five oldest lost their effect with their step");
}

#[test]
fn history_marks_stay_valid_when_the_cap_drops_steps_under_them() {
    let mut s = Session::new(Script::new());
    for _ in 0..500 {
        type_text(&mut s, "a");
        s.run("caret.docEnd", &json!({})).unwrap();
    }
    let mark = s.history_mark();
    for _ in 0..3 {
        run(&mut s, "text.enter", json!({}));
    }
    assert!(s.history_mark() > mark, "pushing at the cap still moves the mark");
    s.squash_history(mark, "Three");
    assert_eq!(s.undo_label(), Some("Three"));
    assert_eq!(s.history_mark(), mark + 1);
    s.rollback_history(mark);
    assert_eq!(s.history_mark(), mark);
}

/// Issue #37: `squash_history` read a position the cap made stale.
#[test]
fn dictation_is_one_undo_step_when_the_history_is_full() {
    for prefill in [10, 499, 500, 520] {
        let mut s = Session::new(Script::new());
        for _ in 0..prefill {
            s.run("text.insert", &json!({"text": "a"})).unwrap();
            s.run("caret.docEnd", &json!({})).unwrap();
        }
        let before = texts(&s);
        s.run("dictation.insert", &json!({"text": "hello new paragraph world"})).unwrap();
        assert_ne!(texts(&s), before);
        assert!(s.undo());
        assert_eq!(texts(&s), before, "prefill {prefill}: one undo takes the whole dictation back");
    }
}
