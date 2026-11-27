//! The `.storycraft` project in a session (SC-009c): create, open, save, undo across saves,
//! autosave, external edits, collaboration refusal and the standalone-file rule.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use scriptcraft_doc::{BlockId, Pos, Script};
use serde_json::{Value, json};
use storycraft_project::{Fault, FaultMode, OpenOptions, Project, SideClass, Step};

use crate::fountain_file::Pending;
use crate::project_file::{ProjectLink, stamp_ids};
use crate::tests_identity::{ids, story};
use crate::{CmdError, Selection, Session, SideEffect};

const NIGHT: &str = "Title: Night\nAuthor: Jo\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee. /* check the mug */\n\nMARTA\nIs it morning?\n";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// `night.fountain` holding the three-scene story, in `dir`.
fn write_story(dir: &Path) -> PathBuf {
    let (bytes, _) = storycraft_fountain_src::export_fountain(&story());
    let path = dir.join("story.fountain");
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A session over a standalone file, with the app's data folder set.
fn standalone(dir: &Path, file: &Path) -> Session {
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(dir.join("data"));
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    s
}

/// A session over a new project made from `file`.
fn project_from(dir: &Path, file: &Path) -> (Session, PathBuf) {
    let mut s = standalone(dir, file);
    let root = dir.join("Story.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    (s, root)
}

fn open_project(dir: &Path, root: &Path, extra: Value) -> Result<Session, Box<(Session, CmdError)>> {
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(dir.join("data"));
    let mut v = json!({"path": root.to_str().unwrap()});
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    match s.run("file.open", &v) {
        Ok(_) => Ok(s),
        Err(e) => Err(Box::new((s, e))),
    }
}

fn reopen(dir: &Path, root: &Path) -> Session {
    open_project(dir, root, json!({})).unwrap_or_else(|b| panic!("open: {}", b.1))
}

fn link(s: &Session) -> ProjectLink {
    s.project.clone().expect("a project is open")
}

/// A read-only view of the store while the session holds it open.
fn store(root: &Path) -> Project {
    Project::open(root, &OpenOptions { read_only: true, ..Default::default() }).unwrap()
}

fn type_at(s: &mut Session, para: usize, text: &str) {
    let end = s.script.paras[para].text.len();
    s.sel = Selection::caret(Pos::new(para, end));
    run(s, "text.insert", json!({"text": text}));
}

fn delete_scene(s: &mut Session, scene: usize) {
    let (a, b) = (scene * 5, scene * 5 + 4);
    let end = s.script.paras[b].text.len();
    s.sel = Selection { anchor: Pos::new(a, 0), focus: Pos::new(b, end) };
    run(s, "text.delete", json!({}));
}

fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

fn pending(s: &Session) -> Pending {
    s.pending.clone().expect("the command stopped on a pending state")
}

#[test]
fn creating_a_project_copies_the_script_and_never_touches_the_original() {
    let d = dir();
    let src = d.path().join("origin");
    std::fs::create_dir_all(&src).unwrap();
    let file = write_story(&src);
    let (bytes, modified, before) = (std::fs::read(&file).unwrap(), std::fs::metadata(&file).unwrap().modified().unwrap(), listing(&src));

    let mut s = standalone(d.path(), &file);
    let root = d.path().join("Story.storycraft");
    let made = run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));

    assert_eq!(made["revision"], 1);
    assert_eq!(std::fs::read(root.join("scripts/story.fountain")).unwrap(), bytes, "the copy holds the original bytes");
    assert_eq!((std::fs::read(&file).unwrap(), std::fs::metadata(&file).unwrap().modified().unwrap()), (bytes.clone(), modified));
    assert_eq!(listing(&src), before, "nothing was created next to the original (DATA-010)");

    run(&mut s, "text.insert", json!({"text": "!"}));
    run(&mut s, "file.save", json!({}));
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "later saves go to the copy only");
    assert_ne!(std::fs::read(root.join("scripts/story.fountain")).unwrap(), bytes);
    assert_eq!(s.path.as_deref(), Some(root.join("scripts/story.fountain").as_path()));
}

#[test]
fn a_standalone_fountain_gets_no_metadata_unless_the_author_creates_a_project() {
    let d = dir();
    let file = d.path().join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut s = standalone(d.path(), &file);
    type_at(&mut s, 0, "!");
    run(&mut s, "file.save", json!({}));
    run(&mut s, "file.save", json!({}));
    assert_eq!(listing(d.path()), ["night.fountain"], "no sidecar, folder or temporary file next to a standalone file");
    assert!(s.project.is_none() && s.side_effects.is_none());
}

#[test]
fn the_saved_block_map_matches_the_session_ids_and_a_reopen_gives_the_same_ids() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    type_at(&mut s, 1, " again");
    run(&mut s, "file.save", json!({}));
    let live = ids(&s.script);
    let doc = link(&s).doc_id();
    let rows = store(&root).doc_state(&doc).unwrap();
    assert_eq!(rows.revision, 2);
    assert_eq!(rows.rows.iter().map(|r| r.block_id.clone()).collect::<Vec<_>>(), live.iter().map(ToString::to_string).collect::<Vec<_>>());
    assert!(rows.rows.iter().all(|r| r.fingerprint.starts_with("v1:")));
    drop(s);

    let again = reopen(d.path(), &root);
    assert_eq!(ids(&again.script), live, "the project remembered every id");
    assert!(!again.dirty);
}

#[test]
fn an_interrupted_save_is_replayed_before_the_session_sees_the_text() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let script_path = root.join("scripts/story.fountain");
    let old = std::fs::read(&script_path).unwrap();
    type_at(&mut s, 1, " NEW WORDS");
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err(), "the save died after the journal committed");
    drop(s);
    assert_eq!(std::fs::read(&script_path).unwrap(), old, "the file still holds the old text");

    let again = reopen(d.path(), &root);
    assert!(again.script.paras[1].text.ends_with("NEW WORDS"), "recovery ran first: the session read the replayed text");
    assert!(std::fs::read_to_string(&script_path).unwrap().contains("NEW WORDS"));
    assert!(link(&again).take_notes().iter().any(|n| n.contains("interrupted save was completed")));
}

#[test]
fn a_save_that_failed_after_its_journal_is_finished_by_the_retry_and_later_saves_still_work() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let script_path = root.join("scripts/story.fountain");
    type_at(&mut s, 1, " FIRST");
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err(), "the save died after the journal committed");
    assert!(s.dirty);

    run(&mut s, "file.save", json!({}));
    assert!(std::fs::read_to_string(&script_path).unwrap().contains("FIRST"), "the retry finished the interrupted save");
    assert!(!s.dirty);
    type_at(&mut s, 1, " SECOND");
    run(&mut s, "file.save", json!({}));
    assert!(std::fs::read_to_string(&script_path).unwrap().contains("FIRST SECOND"));
    assert_eq!(store(&root).doc_state(&link(&s).doc_id()).unwrap().revision, 3);
}

#[test]
fn undo_past_a_save_then_save_makes_a_new_revision_and_the_store_accepts_the_revival() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let before = ids(&s.script);
    let gone = before[7];
    delete_scene(&mut s, 1);
    run(&mut s, "file.save", json!({}));
    let doc = link(&s).doc_id();
    let t = store(&root).tombstone(&gone.to_string()).unwrap().expect("the deleted heading is retired in the store");
    assert_eq!(t.revived_at_revision, None);

    assert!(s.undo());
    run(&mut s, "file.save", json!({}));
    let p = store(&root);
    assert_eq!(p.doc_state(&doc).unwrap().revision, 3, "undo past a save is a new revision, never a rewrite");
    assert_eq!(p.tombstone(&gone.to_string()).unwrap().unwrap().revived_at_revision, Some(3));
    assert_eq!(
        p.doc_state(&doc).unwrap().rows.iter().map(|r| r.block_id.clone()).collect::<Vec<_>>(),
        ids(&s.script).iter().map(ToString::to_string).collect::<Vec<_>>()
    );
    assert_eq!(ids(&s.script), before, "the revived ids are the original ones");
    assert!(p.identity_events(&doc).unwrap().iter().any(|e| e.kind == "revived"));
}

#[test]
fn a_block_revived_by_undo_and_then_edited_gets_a_new_id_and_the_save_goes_through() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let heading = ids(&s.script)[7];
    delete_scene(&mut s, 1);
    run(&mut s, "file.save", json!({}));
    assert!(s.undo());
    type_at(&mut s, 7, " LATER");
    run(&mut s, "file.save", json!({}));

    let now = ids(&s.script)[7];
    assert_ne!(now, heading, "the retired id is never reused for other content");
    let p = store(&root);
    assert_eq!(p.tombstone(&heading.to_string()).unwrap().unwrap().revived_at_revision, None, "the old id stays retired");
    let doc = link(&s).doc_id();
    let events = p.identity_events(&doc).unwrap();
    let flagged = events.iter().find(|e| e.kind == "renewed_after_revive").expect("the renewal is on the record");
    assert_eq!(flagged.block_id.as_deref(), Some(now.to_string().as_str()));
    assert_eq!(flagged.detail["old"], heading.to_string());
}

#[test]
fn an_external_edit_between_sessions_asks_first_and_never_reassigns_an_id() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let original = ids(&s.script);
    run(&mut s, "project.close", json!({}));
    drop(s);

    let script_path = root.join("scripts/story.fountain");
    let text = std::fs::read_to_string(&script_path).unwrap();
    let edited = text.replacen(&story().paras[7].text, "A line written in another editor.", 1);
    assert_ne!(edited, text);
    std::fs::write(&script_path, &edited).unwrap();

    let (s, err) = *open_project(d.path(), &root, json!({})).err().expect("the open stops");
    let Pending::ProjectExternal { previous_copy, .. } = pending(&s) else { panic!("{err}") };
    let copy = previous_copy.expect("the clean close kept a copy of the last saved version, and the dialog can name it");
    assert_eq!(std::fs::read_to_string(copy).unwrap(), text);
    assert!(s.project.is_none(), "nothing was opened");
    assert_eq!(std::fs::read_to_string(&script_path).unwrap(), edited, "the file is untouched");

    let mut s = open_project(d.path(), &root, json!({"acceptExternal": true})).unwrap_or_else(|b| panic!("{}", b.1));
    let now = ids(&s.script);
    assert_eq!(now.len(), original.len());
    for (i, (a, b)) in original.iter().zip(&now).enumerate() {
        if i == 7 {
            assert_ne!(a, b, "the edited block did not inherit the id");
        } else {
            assert_eq!(a, b, "block {i} kept its id");
        }
    }
    let notes = link(&s).take_notes();
    assert!(notes.iter().any(|n| n.contains("1 got new ids") && n.contains("1 stored ids matched no block")), "{notes:?}");

    run(&mut s, "file.save", json!({}));
    let doc = link(&s).doc_id();
    let p = store(&root);
    assert!(p.doc_state(&doc).unwrap().rows.iter().all(|r| r.block_id != original[7].to_string()), "the old id left the block map");
    assert!(p.tombstone(&original[7].to_string()).unwrap().is_some(), "and is retired, not reused");
    assert!(p.identity_events(&doc).unwrap().iter().any(|e| e.kind == "external_unmatched"));
}

#[test]
fn an_autosave_survives_a_crash_and_is_offered_with_its_text() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    type_at(&mut s, 1, " UNSAVED");
    let written = run(&mut s, "project.autosave", json!({}));
    assert_eq!(written["written"], true);
    assert!(!d.path().join("data").read_dir().unwrap().flatten().any(|e| e.path().starts_with(&root)), "the autosave lives outside the project");
    assert!(!std::fs::read_to_string(root.join("scripts/story.fountain")).unwrap().contains("UNSAVED"));
    let want = ids(&s.script);
    drop(s);

    let mut s = reopen(d.path(), &root);
    let offer = link(&s).autosave_offer().expect("the autosave is offered after the crash");
    assert!(!offer.stale);
    assert!(!s.script.paras[1].text.contains("UNSAVED"), "nothing is applied before the author answers");
    run(&mut s, "project.restoreAutosave", json!({}));
    assert!(s.script.paras[1].text.ends_with("UNSAVED"));
    assert_eq!(ids(&s.script), want);
    assert!(s.dirty);
    run(&mut s, "file.save", json!({}));
    assert!(link(&s).autosave_offer().is_none());
    let leftovers = std::fs::read_dir(d.path().join("data/recovery"))
        .map_or(0, |r| r.flatten().map(|e| e.path().read_dir().map_or(0, Iterator::count)).sum::<usize>());
    assert_eq!(leftovers, 0, "a successful save removes the autosave");
}

fn autosave_files(dir: &Path) -> usize {
    std::fs::read_dir(dir.join("data/recovery")).map_or(0, |r| r.flatten().map(|e| e.path().read_dir().map_or(0, Iterator::count)).sum::<usize>())
}

#[test]
fn a_manual_save_keeps_an_autosave_nobody_has_answered() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    type_at(&mut s, 1, " CRASHED");
    run(&mut s, "project.autosave", json!({}));
    drop(s);

    let mut s = reopen(d.path(), &root);
    assert!(link(&s).autosave_offer().is_some());
    // "Decide later", then a manual save of the document as it opened.
    type_at(&mut s, 1, " NEW");
    run(&mut s, "file.save", json!({}));
    assert_eq!(autosave_files(d.path()), 1, "the crashed work is still on disk: nobody answered the offer");
    drop(s);

    let mut s = reopen(d.path(), &root);
    let offer = link(&s).autosave_offer().expect("still offered after the next start");
    assert!(offer.stale, "the document moved on since, and the offer says so");
    run(&mut s, "project.restoreAutosave", json!({}));
    assert!(s.script.paras[1].text.contains("CRASHED"));
}

#[test]
fn an_autosave_of_a_latin1_project_restores_text_the_file_cannot_hold() {
    let d = dir();
    let src = "INT. CAFE - JOUR\n\nLe caf\u{e9} est ferm\u{e9}.\n\nMARTA\nBonjour.\n";
    let file = d.path().join("cafe.fountain");
    std::fs::write(&file, src.chars().map(|c| c as u8).collect::<Vec<u8>>()).unwrap();
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(d.path().join("data"));
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap(), "encoding": "latin1"}));
    let root = d.path().join("Cafe.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    let last = s.script.paras.len() - 1;
    type_at(&mut s, last, " \u{20ac}");
    assert_eq!(run(&mut s, "project.autosave", json!({}))["written"], true);
    drop(s);

    let mut s = open_project(d.path(), &root, json!({"encoding": "latin1"})).unwrap_or_else(|b| panic!("open: {}", b.1));
    run(&mut s, "project.restoreAutosave", json!({}));
    let texts: Vec<&str> = s.script.paras.iter().map(|p| p.text.as_str()).collect();
    assert!(texts.iter().any(|t| t.ends_with("Bonjour. \u{20ac}")), "the recovered text is what was typed: {texts:?}");
    assert!(texts.iter().any(|t| t.contains("caf\u{e9} est ferm\u{e9}")));
}

fn note(id: &str, expect: Value, value: Value) -> Value {
    json!({"patches": [{"table": "notes", "id": id, "expect": expect, "value": value}]})
}

#[test]
fn side_store_edits_ride_undo_redo_and_the_save_as_net_patches() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let l = link(&s);
    l.declare_side_table("notes", SideClass::Author).unwrap();
    let doc = l.doc_id();

    run(&mut s, "project.applyPatches", note("n1", Value::Null, json!({"v": 1})));
    assert_eq!(l.side_row("notes", "n1").unwrap(), Some(json!({"v": 1})));
    assert!(s.dirty, "a data-only edit counts as unsaved");
    assert!(s.undo());
    assert!(l.pending_patches().is_empty(), "back at the checkpoint: nothing to save");
    assert_eq!(l.side_row("notes", "n1").unwrap(), None);
    assert!(s.redo());
    assert_eq!(l.pending_patches().len(), 1);

    let err = s.run("project.applyPatches", &note("n1", json!({"v": 99}), json!({"v": 2}))).unwrap_err();
    assert!(err.to_string().contains("changed elsewhere"), "{err}");
    assert_eq!(l.side_row("notes", "n1").unwrap(), Some(json!({"v": 1})), "a conflict moves nothing");
    assert!(
        s.run(
            "project.applyPatches",
            &note("n1", Value::Null, json!(1))
                .to_string()
                .parse::<Value>()
                .map(|mut v| {
                    v["patches"][0]["table"] = json!("undeclared");
                    v
                })
                .unwrap()
        )
        .is_err()
    );

    run(&mut s, "file.save", json!({}));
    assert_eq!(store(&root).side_row("notes", "n1").unwrap(), Some(json!({"v": 1})));
    assert!(l.pending_patches().is_empty());

    assert!(s.undo());
    run(&mut s, "file.save", json!({}));
    let p = store(&root);
    assert_eq!(p.side_row("notes", "n1").unwrap(), None, "undo past the save is saved as the inverse");
    assert_eq!(p.doc_state(&doc).unwrap().revision, 3);
    assert_eq!(p.revisions(&doc).unwrap()[2].side.patches[0].value, None);
}

struct Noop;
impl crate::SideEffects for Noop {
    fn revert(&mut self, _: &SideEffect) -> Result<(), String> {
        Ok(())
    }
    fn reapply(&mut self, _: &SideEffect) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn collaboration_and_project_data_exclude_each_other() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let err = s.run("collab.host", &json!({})).unwrap_err();
    assert!(matches!(err, CmdError::Disabled(_)), "hosting is refused while a project is open: {err}");
    let err = s.run("collab.join", &json!({"addr": "127.0.0.1:1", "key": "k"})).unwrap_err();
    assert!(matches!(err, CmdError::Disabled(_)), "so is joining: {err}");
    drop(s);

    let mut c = Session::new(Script::new());
    run(&mut c, "collab.host", json!({}));
    let err = c.run("file.open", &json!({"path": root.to_str().unwrap()})).unwrap_err();
    assert!(matches!(err, CmdError::Disabled(_)), "a project does not open during collaboration: {err}");
    c.replace_script(story());
    let again = c.run("project.create", &json!({"path": d.path().join("X.storycraft").to_str().unwrap()}));
    assert!(matches!(again, Err(CmdError::Disabled(_))));
    c.side_effects = Some(Box::new(Noop));
    let before = c.script.clone();
    let r: Result<(), crate::GroupError<String>> = c.group("data", |s| {
        s.run("text.insert", &json!({"text": "x"})).map_err(|e| e.to_string())?;
        Ok(((), Some(Arc::new(1u32) as SideEffect)))
    });
    assert!(r.is_err(), "a step with data effects is refused while collaboration is on");
    assert_eq!(c.script, before, "and the group left nothing behind");
    assert!(!c.can_undo());
}

#[test]
fn a_lossy_save_keeps_the_original_until_the_author_confirms() {
    let d = dir();
    let file = d.path().join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "title.set", json!({"field": "author", "value": "Someone"}));
    assert!(s.run("file.save", &json!({})).is_err());
    assert!(matches!(pending(&s), Pending::Fallback { .. }), "the author is asked, nothing is written");
    assert_eq!(std::fs::read_to_string(root.join("scripts/night.fountain")).unwrap(), NIGHT);

    let saved = run(&mut s, "file.save", json!({"allowLossy": true}));
    let kept = PathBuf::from(saved["pristine"].as_str().unwrap());
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), NIGHT);
    assert!(kept.starts_with(root.join("backups/pristine")));
    assert!(!std::fs::read_to_string(root.join("scripts/night.fountain")).unwrap().contains("check the mug"));
    run(&mut s, "project.close", json!({}));
    assert!(kept.exists(), "a close nobody answered is not a confirmation");

    let mut s = reopen(d.path(), &root);
    run(&mut s, "project.discardPristine", json!({}));
    assert!(!kept.exists());
}

#[test]
fn a_diverged_journal_is_reported_and_resolved_only_by_keeping_the_disk_file() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let script_path = root.join("scripts/story.fountain");
    type_at(&mut s, 1, " OURS");
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err());
    drop(s);
    std::fs::write(&script_path, "Written by someone else.\n").unwrap();

    let (s, _) = *open_project(d.path(), &root, json!({})).err().unwrap();
    assert!(matches!(pending(&s), Pending::ProjectDiverged { .. }));
    assert_eq!(std::fs::read_to_string(&script_path).unwrap(), "Written by someone else.\n");

    let s = open_project(d.path(), &root, json!({"keepDiskFile": true})).unwrap_or_else(|b| panic!("{}", b.1));
    assert_eq!(s.script.paras[0].text, "Written by someone else.");
    let notes = link(&s).take_notes();
    let copy = notes.iter().find(|n| n.contains("backups")).expect("the copy of the interrupted save is named");
    let diverged = root.join("backups/diverged");
    let kept = std::fs::read_dir(std::fs::read_dir(&diverged).unwrap().next().unwrap().unwrap().path()).unwrap().next().unwrap().unwrap().path();
    assert!(std::fs::read_to_string(kept).unwrap().contains("OURS"), "{copy}");
}

#[test]
fn keeping_the_file_on_disk_resolves_a_diverged_save_inside_the_same_session() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let (script_path, doc) = (root.join("scripts/story.fountain"), link(&s).doc_id());
    type_at(&mut s, 1, " OURS");
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err());
    type_at(&mut s, 1, " LATER");
    let theirs = "Written by someone else.\n\nAnd a second block.\n";
    std::fs::write(&script_path, theirs).unwrap();

    assert!(s.run("file.save", &json!({})).is_err());
    assert!(matches!(pending(&s), Pending::ProjectDiverged { .. }));
    assert_eq!(std::fs::read_to_string(&script_path).unwrap(), theirs, "nothing is written until the author chooses");

    let kept = run(&mut s, "file.save", json!({"keepDiskFile": true}));
    assert_eq!(std::fs::read_to_string(&script_path).unwrap(), theirs, "the disk version stays");
    assert_eq!(s.script.paras.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["Written by someone else.", "And a second block."]);
    assert!(!s.dirty && s.pending.is_none());
    let copy = PathBuf::from(kept["interruptedSave"].as_str().expect("the copy of the journaled text is reported"));
    assert!(copy.starts_with(root.join("backups/diverged")) && std::fs::read_to_string(&copy).unwrap().contains("OURS"));
    let later = PathBuf::from(kept["sessionText"].as_str().expect("edits typed after the interrupted save are kept too"));
    assert!(later.starts_with(root.join("backups/diverged")) && std::fs::read_to_string(&later).unwrap().contains("OURS LATER"));
    assert!(s.status.contains("backups"), "{}", s.status);

    type_at(&mut s, 0, " Then us.");
    let saved = run(&mut s, "file.save", json!({}));
    assert_eq!(saved["written"], true, "the next save is built on the revision the disk version was adopted at");
    assert!(std::fs::read_to_string(&script_path).unwrap().starts_with("Written by someone else. Then us."));
    assert_eq!(store(&root).doc_state(&doc).unwrap().revision, 2);
    let want = ids(&s.script);
    run(&mut s, "project.close", json!({}));
    drop(s);
    let again = reopen(d.path(), &root);
    assert_eq!(ids(&again.script), want);
    assert!(link(&again).take_notes().is_empty());
}

#[test]
fn native_only_edits_made_after_a_diverged_save_are_kept_whole_before_the_disk_file_is_reloaded() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let script_path = root.join("scripts/story.fountain");
    type_at(&mut s, 1, " OURS");
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err());
    add_native_only_data(&mut s);
    let before = s.script.clone();
    std::fs::write(&script_path, "Written by someone else.\n").unwrap();
    assert!(s.run("file.save", &json!({})).is_err());

    let kept = run(&mut s, "file.save", json!({"keepDiskFile": true}));
    assert_eq!(s.script.paras[0].text, "Written by someone else.");
    let copy = PathBuf::from(kept["sessionScript"].as_str().expect("the script of this window is kept whole"));
    assert!(copy.starts_with(root.join("backups/diverged")), "{copy:?}");
    assert!(s.status.contains(copy.to_str().unwrap()), "{}", s.status);
    let back = crate::project_file::decode_payload(&std::fs::read(&copy).unwrap()).unwrap();
    assert_eq!(back, before, "the alternate and the tag are in the copy, ids included");
}

#[test]
fn an_unreadable_script_payload_falls_back_to_the_text_and_says_so() {
    for bad in [b"not json".to_vec(), br#"{"version":99,"script":{}}"#.to_vec()] {
        let d = dir();
        let file = write_story(d.path());
        let (mut s, root) = project_from(d.path(), &file);
        type_at(&mut s, 1, " UNSAVED");
        run(&mut s, "project.autosave", json!({}));
        let (l, want) = (link(&s), ids(&s.script));
        let doc = l.doc_id();
        l.with_project(|p| {
            let f = p.read_autosave(&doc).unwrap().unwrap();
            p.write_autosave_with(&doc, &f.record.request, &bad).unwrap();
        });
        drop(l);
        drop(s);

        let mut s = reopen(d.path(), &root);
        assert!(link(&s).autosave_offer().is_some(), "the text still differs: the autosave is offered");
        assert!(link(&s).take_notes().iter().any(|n| n.contains("could not be read")));
        let r = run(&mut s, "project.restoreAutosave", json!({}));
        assert_eq!(r["exactScript"], false);
        assert!(s.script.paras[1].text.ends_with("UNSAVED"));
        assert_eq!(ids(&s.script), want, "the ids come back through the identity rows");
    }
}

#[test]
fn a_script_above_the_cap_is_left_out_of_the_autosave_and_the_text_still_comes_back() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let original = link(&s).with_project(|p| p.limits());
    link(&s).with_project(|p| {
        let mut limits = p.limits();
        limits.max_text_bytes = 500;
        p.set_limits(limits);
    });
    type_at(&mut s, 1, " UNSAVED");
    let r = run(&mut s, "project.autosave", json!({}));
    assert_eq!((r["written"].clone(), r["scriptBytes"].clone()), (json!(true), json!(0)));
    assert!(s.status.contains("too large"), "{}", s.status);
    s.status.clear();
    run(&mut s, "project.autosave", json!({}));
    assert!(s.status.is_empty(), "the message is said once, not at every periodic autosave");
    link(&s).with_project(|p| p.set_limits(original));
    let r = run(&mut s, "project.autosave", json!({}));
    assert!(r["scriptBytes"].as_u64().unwrap() > 0, "the payload is written again once the cap allows it");
    assert!(!s.status.contains("too large"), "{}", s.status);
    link(&s).with_project(|p| {
        let mut limits = p.limits();
        limits.max_text_bytes = 500;
        p.set_limits(limits);
    });
    run(&mut s, "project.autosave", json!({}));
    assert!(s.status.contains("too large"), "a payload written in between re-arms the message: {}", s.status);
    drop(s);

    let mut s = reopen(d.path(), &root);
    assert_eq!(run(&mut s, "project.restoreAutosave", json!({}))["exactScript"], false);
    assert!(s.script.paras[1].text.ends_with("UNSAVED"));
}

#[cfg(windows)]
#[test]
fn a_script_held_by_another_program_asks_to_retry_and_loses_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    let script_path = root.join("scripts/story.fountain");
    let old = std::fs::read(&script_path).unwrap();
    type_at(&mut s, 1, " BUSY");
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&script_path).unwrap();
    assert!(s.run("file.save", &json!({})).is_err());
    assert!(matches!(pending(&s), Pending::ProjectBusy { .. }));
    assert_eq!(std::fs::read(&script_path).unwrap(), old, "the original is intact");
    assert!(s.dirty, "the edit is still unsaved in the session");
    drop(held);
    run(&mut s, "file.save", json!({"retry": true}));
    assert!(std::fs::read_to_string(&script_path).unwrap().contains("BUSY"));
    assert!(!s.dirty);
}

#[test]
fn a_project_saves_into_its_own_folder_only() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, _) = project_from(d.path(), &file);
    assert!(matches!(s.run("file.saveAs", &json!({"path": d.path().join("copy.fountain").to_str().unwrap()})), Err(CmdError::Disabled(_))));
    assert!(s.run("file.save", &json!({"path": d.path().join("copy.fountain").to_str().unwrap()})).is_err());
    assert!(!d.path().join("copy.fountain").exists());
    run(&mut s, "file.exportFountain", json!({"path": d.path().join("copy.fountain").to_str().unwrap()}));
    assert!(d.path().join("copy.fountain").exists(), "exporting a copy is still fine");
}

#[test]
fn stamping_takes_the_stored_id_only_where_position_and_fingerprint_agree() {
    let mut script = Session::new(story()).script;
    let rows: Vec<_> = {
        let ids_ = ids(&script);
        script
            .paras
            .iter()
            .zip(&ids_)
            .map(|(p, id)| storycraft_project::BlockRow {
                block_id: id.to_string(),
                fingerprint: storycraft_identity::Fingerprint::of(&p.text).as_str().to_string(),
                scene_id: None,
                signature: None,
            })
            .collect()
    };
    for p in &mut script.paras {
        p.id = None;
    }
    let exact = stamp_ids(&mut script, &rows);
    assert_eq!((exact.kept, exact.fresh, exact.unmatched), (15, 0, 0));
    assert_eq!(script.paras.iter().map(|p| p.id.unwrap()).collect::<Vec<BlockId>>(), ids_of(&rows));

    let mut edited = Session::new(story()).script;
    edited.paras[7].text = "different".into();
    edited.paras.insert(3, edited.paras[3].clone());
    for p in &mut edited.paras {
        p.id = None;
    }
    let partial = stamp_ids(&mut edited, &rows);
    assert_eq!(partial.fresh, edited.paras.len() - partial.kept);
    assert!(edited.paras.iter().filter(|p| p.id.is_some()).count() == partial.kept);
    assert!(partial.unmatched >= 1, "the edited block's stored id matched nothing");
}

fn ids_of(rows: &[storycraft_project::BlockRow]) -> Vec<BlockId> {
    rows.iter().map(|r| r.block_id.parse().unwrap()).collect()
}

/// Save, letting the author confirm a lossy rewrite when the engine asks.
fn save_confirming(s: &mut Session) {
    if s.run("file.save", &json!({})).is_err() {
        assert!(matches!(pending(s), Pending::Fallback { .. }), "only a lossy rewrite may stop the save: {:?}", s.pending);
        run(s, "file.save", json!({"allowLossy": true}));
    }
}

#[test]
fn split_move_delete_then_close_and_reopen_keeps_every_id_exactly() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    // Enter after a word and its space: the first half ends in a space no file can hold.
    s.sel = Selection::caret(Pos::new(1, "Mara ".len()));
    run(&mut s, "text.enter", json!({}));
    assert_eq!(s.script.paras[1].text, "Mara ");
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));
    delete_scene(&mut s, 1);
    save_confirming(&mut s);

    let expected: Vec<BlockId> = s.script.paras.iter().filter(|p| !p.text.trim().is_empty()).map(|p| p.id.unwrap()).collect();
    let doc = link(&s).doc_id();
    run(&mut s, "project.close", json!({}));
    drop(s);

    let again = reopen(d.path(), &root);
    assert_eq!(ids(&again.script), expected, "every id that can exist in the file came back exactly");
    let notes = link(&again).take_notes();
    assert!(notes.is_empty(), "nothing changed outside StoryCraft: {notes:?}");
    let events = store(&root).identity_events(&doc).unwrap();
    assert!(events.iter().all(|e| e.kind != "external_unmatched"), "no id was orphaned by our own save");
    assert!(events.iter().any(|e| e.kind == "unwritten_blank"), "the blank leftover of the deleted scene is retired as such");
}

fn read_of(items: &[(&str, &str)]) -> Script {
    let mut s = Script::new();
    s.paras = items.iter().map(|(_, t)| scriptcraft_doc::Para::new(scriptcraft_doc::Element::Action, *t)).collect();
    s
}

#[test]
fn ids_follow_the_blocks_a_reader_gets_even_when_the_counts_differ() {
    use crate::project_file::ids_for_read as ids_for;
    let mut session = read_of(&[("a", "one"), ("b", "two"), ("c", "three"), ("d", "four"), ("e", "five")]);
    let want: Vec<BlockId> = (1..=5).map(BlockId).collect();
    for (p, id) in session.paras.iter_mut().zip(&want) {
        p.id = Some(*id);
    }
    // "two" and "three" were joined into one block, "four" lost a trailing space.
    let read = read_of(&[("a", "one"), ("x", "two three"), ("d", "four"), ("e", "five")]);
    assert_eq!(ids_for(&session, &read), vec![Some(want[0]), None, Some(want[3]), Some(want[4])]);
    // The same count with one block whose text became something else: that block loses its id, the rest keep theirs.
    let changed = read_of(&[("a", "one"), ("b", "two"), ("c", "three"), ("d", "four"), ("e", "five!")]);
    assert_eq!(ids_for(&session, &changed), vec![Some(want[0]), Some(want[1]), Some(want[2]), Some(want[3]), None]);
    // A block that moved inside the middle still matches by content (longest common run).
    let moved = read_of(&[("a", "one"), ("c", "three"), ("b", "two"), ("d", "four"), ("z", "six"), ("e", "five")]);
    let got = ids_for(&session, &moved);
    assert_eq!((got[0], got[3], got[5]), (Some(want[0]), Some(want[3]), Some(want[4])));
    assert!(got[4].is_none());
}

#[test]
fn ids_are_never_mapped_by_position_when_the_content_differs() {
    use crate::project_file::ids_for_read as ids_for;
    // A join and a split cancel out in the count and must not shift any id.
    let mut session = read_of(&[("a", "one"), ("b", "two"), ("c", ""), ("d", "three four")]);
    for (p, n) in session.paras.iter_mut().zip(1..) {
        p.id = Some(BlockId(n));
    }
    let read = read_of(&[("x", "one two"), ("y", "three"), ("z", "four")]);
    for (j, id) in ids_for(&session, &read).into_iter().enumerate() {
        if let Some(id) = id {
            let owner = session.paras.iter().find(|p| p.id == Some(id)).unwrap();
            assert_eq!(owner.text.trim(), read.paras[j].text.trim(), "id {id:?} landed on a block with other content");
        }
    }
}

/// An alternate line on the first dialogue and a production tag on the first words; the text is untouched.
fn add_native_only_data(s: &mut Session) {
    s.sel = Selection::caret(Pos::new(4, 0));
    run(s, "alt.add", json!({"text": "Good morning."}));
    run(s, "tag.add", json!({"category": "Props", "anchor": {"para": 1, "off": 0}, "focus": {"para": 1, "off": 4}}));
}

#[test]
fn an_autosave_restores_native_only_data_that_a_crash_would_have_lost() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    add_native_only_data(&mut s);
    let text_on_disk = std::fs::read(root.join("scripts/story.fountain")).unwrap();
    assert_eq!(run(&mut s, "project.autosave", json!({}))["written"], true);
    let before = s.script.clone();
    let native = storycraft_fountain_src::native_fields(&before);
    assert!((native.alternates, native.production_tags) == (1, 1), "{native:?}");
    drop(s);
    assert_eq!(std::fs::read(root.join("scripts/story.fountain")).unwrap(), text_on_disk);

    let mut s = reopen(d.path(), &root);
    let offer = link(&s).autosave_offer().expect("a native-only change is still offered after a crash");
    assert_eq!(offer.native, native, "the offer says what a .fountain save cannot keep");
    run(&mut s, "project.restoreAutosave", json!({}));
    assert_eq!(s.script, before, "content and ids are those of the session that crashed");
    assert_eq!(ids(&s.script), ids(&before));
    assert!(s.dirty);
    let e = s.run("file.save", &json!({})).unwrap_err();
    assert!(matches!(pending(&s), Pending::NativeFields { native: n, .. } if n == native), "saving still asks before dropping them: {e}");
}

#[test]
fn an_autosave_restores_revision_marks_and_every_id_after_edits_too() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "revision.mode", json!({"on": true}));
    type_at(&mut s, 1, " Again.");
    add_native_only_data(&mut s);
    s.sel = Selection::caret(Pos::new(7, 3));
    run(&mut s, "text.enter", json!({}));
    let native = storycraft_fountain_src::native_fields(&s.script);
    assert!(native.revision_marks > 0 && native.alternates == 1 && native.production_tags == 1, "{native:?}");
    run(&mut s, "project.autosave", json!({}));
    let before = s.script.clone();
    drop(s);

    let mut s = reopen(d.path(), &root);
    run(&mut s, "project.restoreAutosave", json!({}));
    assert_eq!(s.script, before);
    assert_eq!(ids(&s.script), ids(&before));
}
