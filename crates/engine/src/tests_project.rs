//! The `.storycraft` project in a session (SC-009c): create, open, save, undo across saves,
//! autosave, external edits, collaboration refusal and the standalone-file rule.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use scriptcraft_doc::{BlockId, Pos, Script};
use serde_json::{Value, json};
use storycraft_identity::Fingerprint;
use storycraft_project::{Fault, FaultMode, OpenOptions, Project, SideClass, Step};

use crate::fountain_file::Pending;
use crate::project_file::{ProjectLink, stamp_ids};
use crate::tests_identity::{ids, story};
use crate::{CmdError, Selection, Session, SideEffect};

const NIGHT: &str = "Title: Night\nAuthor: Jo\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee. /* check the mug */\n\nMARTA\nIs it morning?\n";

pub(crate) fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

pub(crate) fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// `night.fountain` holding the three-scene story, in `dir`.
pub(crate) fn write_story(dir: &Path) -> PathBuf {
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
pub(crate) fn project_from(dir: &Path, file: &Path) -> (Session, PathBuf) {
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

pub(crate) fn link(s: &Session) -> ProjectLink {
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

/// A session whose save was interrupted after the journal committed, then found the file replaced by `theirs`.
fn diverged_session(d: &Path, theirs: &str) -> (Session, PathBuf, PathBuf) {
    diverged_session_after(d, theirs, |_| {})
}

/// `diverged_session` where `before` edits the script first, so the interrupted save carries those edits too.
fn diverged_session_after(d: &Path, theirs: &str, before: impl FnOnce(&mut Session)) -> (Session, PathBuf, PathBuf) {
    let file = write_story(d);
    let (mut s, root) = project_from(d, &file);
    let script_path = root.join("scripts/story.fountain");
    before(&mut s);
    type_at(&mut s, 1, " OURS");
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err());
    std::fs::write(&script_path, theirs).unwrap();
    assert!(s.run("file.save", &json!({})).is_err());
    assert!(matches!(pending(&s), Pending::ProjectDiverged { .. }));
    (s, root, script_path)
}

fn diverged_copies(root: &Path, doc: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(root.join("backups/diverged").join(doc))
        .map(|d| d.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap_or_default())).collect())
        .unwrap_or_default();
    out.sort();
    out
}

#[test]
fn restoring_the_journaled_text_over_a_diverged_file_keeps_the_disk_version_as_a_copy() {
    let d = dir();
    let theirs = "Written by someone else.

And a second block.
";
    let (mut s, root, script_path) = diverged_session(d.path(), theirs);
    let (doc, want_ids) = (link(&s).doc_id(), ids(&s.script));

    let done = run(&mut s, "file.save", json!({"restoreJournaledText": true}));
    let disk = std::fs::read_to_string(&script_path).unwrap();
    assert!(disk.contains("OURS") && !disk.contains("someone else"), "the journaled text is on disk: {disk:?}");
    let copy = PathBuf::from(done["diskCopy"].as_str().expect("the copy of the replaced file is reported"));
    assert!(copy.starts_with(root.join("backups/diverged")) && std::fs::read_to_string(&copy).unwrap() == theirs);
    assert!(s.status.contains(copy.to_str().unwrap()), "{}", s.status);
    assert_eq!(ids(&s.script), want_ids, "the blocks keep their ids");
    assert!(s.script.paras.iter().any(|p| p.text.contains("OURS")));
    assert!(!s.dirty && s.pending.is_none());
    assert!(store(&root).pending_save(&doc).unwrap().is_none(), "the journal is released");
    assert!(diverged_copies(&root, &doc).iter().any(|(_, t)| t.contains("OURS")), "the journaled text stays in backups too");

    type_at(&mut s, 0, " More.");
    assert_eq!(run(&mut s, "file.save", json!({}))["written"], true, "the next save goes through");
}

#[test]
fn a_link_made_since_the_interrupted_save_to_a_block_the_restored_text_lacks_is_listed_as_dangling() {
    let d = dir();
    let (mut s, root, _) = diverged_session(
        d.path(),
        "Written by someone else.
",
    );
    let doc = link(&s).doc_id();
    s.sel = Selection::caret(Pos::new(1, s.script.paras[1].text.len()));
    run(&mut s, "text.enter", json!({}));
    type_at(&mut s, 2, "Typed after the interrupted save.");
    let newer = s.script.paras[2].id.expect("the new block has an id in the session");
    run(&mut s, "project.applyPatches", json!({"patches": [fact("f-9", newer)]}));

    let done = run(&mut s, "file.save", json!({"restoreJournaledText": true}));
    let kept = std::fs::read_to_string(done["sessionText"].as_str().expect("the new block is kept in a copy")).unwrap();
    assert!(kept.contains("Typed after the interrupted save."));
    assert!(!s.script.paras.iter().any(|p| p.text.contains("Typed after")), "the window shows the restored text");
    assert!(store(&root).doc_state(&doc).unwrap().rows.iter().all(|r| r.block_id != newer.to_string()), "the id is not in the stored text");
    assert!(store(&root).side_row("bible_fact", "f-9").unwrap().is_some(), "the link the author made is kept");
    assert_eq!(dangling_rows(&review(&mut s)), [("unknown".to_string(), "f-9".to_string())], "and listed, not silently pointing nowhere");
    assert!(link(&s).pending_patches().is_empty());
    type_at(&mut s, 0, " More.");
    assert_eq!(run(&mut s, "file.save", json!({}))["written"], true);
}

#[test]
fn a_retried_restore_keeps_what_was_typed_after_the_failed_write_and_what_is_still_to_save() {
    let d = dir();
    let (mut s, root, script_path) = diverged_session(
        d.path(),
        "Written by someone else.
",
    );
    let doc = link(&s).doc_id();
    let crash = storycraft_fs::fault::crash_after_on(storycraft_fs::Stage::TempSynced, "story.fountain");
    assert!(s.run("file.save", &json!({"restoreJournaledText": true})).is_err());
    drop(crash);
    type_at(&mut s, 1, " AFTER");
    let id = s.script.paras[1].id.unwrap();
    run(&mut s, "project.applyPatches", json!({"patches": [fact("f-7", id)]}));

    let done = run(&mut s, "file.save", json!({}));
    assert!(std::fs::read_to_string(&script_path).unwrap().contains("OURS"));
    let kept = done["sessionText"].as_str().expect("the edits typed after the failed write are kept");
    assert!(std::fs::read_to_string(kept).unwrap().contains("OURS AFTER"));
    assert!(diverged_copies(&root, &doc).iter().any(|(_, t)| t.contains("OURS AFTER")));
    assert_eq!(link(&s).pending_patches().len(), 1, "the row made since is still to be saved");
    assert!(s.dirty, "so the window is not clean");
}

#[test]
fn identity_events_made_after_a_restore_are_saved_even_when_the_restored_save_carried_some() {
    let d = dir();
    let (mut s, root, _) = diverged_session_after(
        d.path(),
        "Written by someone else.
",
        |s| {
            s.sel = Selection::caret(Pos::new(1, "Mara ".len()));
            run(s, "text.enter", json!({}));
        },
    );
    let doc = link(&s).doc_id();
    run(&mut s, "file.save", json!({"restoreJournaledText": true}));
    let splits = |root: &Path| store(root).identity_events(&doc).unwrap().iter().filter(|e| e.kind == "split").count();
    let before = splits(&root);
    assert!(before > 0, "the restored save carried the first split");

    s.sel = Selection::caret(Pos::new(1, 1));
    run(&mut s, "text.enter", json!({}));
    run(&mut s, "file.save", json!({}));
    assert_eq!(splits(&root), before + 1, "the split typed after the restore is in the identity journal");
}

#[test]
fn a_restore_that_failed_before_its_journal_is_still_a_restore_when_retried() {
    let d = dir();
    let (mut s, root, script_path) = diverged_session(
        d.path(),
        "Written by someone else.
",
    );
    let doc = link(&s).doc_id();
    let want = ids(&s.script);
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalBeforeCommit, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({"restoreJournaledText": true})).is_err());
    assert!(store(&root).pending_save(&doc).unwrap().is_none(), "nothing was journaled");
    type_at(&mut s, 1, " AFTER");

    let done = run(&mut s, "file.save", json!({}));
    assert_eq!(done["outcome"], "restoredJournaledText");
    let disk = std::fs::read_to_string(&script_path).unwrap();
    assert!(disk.contains("OURS") && !disk.contains("AFTER"), "the interrupted save's text is on disk, not the session's: {disk:?}");
    assert!(diverged_copies(&root, &doc).iter().any(|(_, t)| t.contains("OURS AFTER")), "what was typed since is kept");
    assert!(s.script.paras[1].text.contains("OURS") && !s.script.paras[1].text.contains("AFTER"));
    assert_eq!(ids(&s.script), want);
}

#[test]
fn restoring_the_journaled_text_keeps_the_edits_typed_since_the_interrupted_save() {
    let d = dir();
    let (mut s, root, _) = diverged_session(
        d.path(),
        "Written by someone else.
",
    );
    let doc = link(&s).doc_id();
    type_at(&mut s, 1, " LATER");
    let want = ids(&s.script);

    let done = run(&mut s, "file.save", json!({"restoreJournaledText": true}));
    let kept = PathBuf::from(done["sessionText"].as_str().expect("the edits typed since are kept"));
    assert!(kept.starts_with(root.join("backups/diverged").join(&doc)) && kept.extension().is_some_and(|e| e == "fountain"));
    assert!(std::fs::read_to_string(&kept).unwrap().contains("OURS LATER"));
    assert!(s.status.contains(kept.to_str().unwrap()), "{}", s.status);
    assert_eq!(ids(&s.script), want, "every block comes back with its journal-time id, the reworded one included");
    let stored: Vec<String> = store(&root).doc_state(&doc).unwrap().rows.iter().map(|r| r.block_id.clone()).collect();
    assert_eq!(stored, want.iter().map(ToString::to_string).collect::<Vec<_>>(), "the project stores those ids");
}

#[test]
fn a_restore_whose_write_failed_is_finished_by_the_retry_and_shows_the_restored_text() {
    let d = dir();
    let (mut s, root, script_path) = diverged_session(
        d.path(),
        "Written by someone else.
",
    );
    type_at(&mut s, 1, " LATER");
    let want = ids(&s.script);

    let crash = storycraft_fs::fault::crash_after_on(storycraft_fs::Stage::TempSynced, "story.fountain");
    assert!(s.run("file.save", &json!({"restoreJournaledText": true})).is_err());
    drop(crash);
    let done = run(&mut s, "file.save", json!({}));
    assert_eq!(done["outcome"], "restoredJournaledText");
    assert!(std::fs::read_to_string(&script_path).unwrap().contains("OURS"));
    assert!(s.script.paras[1].text.contains("OURS") && !s.script.paras[1].text.contains("LATER"), "the window shows the restored text");
    assert!(!s.dirty);
    assert_eq!(ids(&s.script), want);
    assert!(root.join("backups/diverged").is_dir());
}

#[test]
fn restoring_the_journaled_text_leaves_an_unanswered_autosave_offered() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    type_at(&mut s, 1, " CRASHED");
    run(&mut s, "project.autosave", json!({}));
    drop(s);
    let mut s = reopen(d.path(), &root);
    assert!(link(&s).autosave_offer().is_some());
    type_at(&mut s, 1, " OURS");
    link(&s).with_project(|p| p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error })));
    assert!(s.run("file.save", &json!({})).is_err());
    std::fs::write(
        root.join("scripts/story.fountain"),
        "Written by someone else.
",
    )
    .unwrap();
    assert!(s.run("file.save", &json!({})).is_err());

    run(&mut s, "file.save", json!({"restoreJournaledText": true}));
    assert_eq!(autosave_files(d.path()), 1, "the crashed work is still on disk: nobody answered the offer");
    assert!(link(&s).autosave_offer().is_some());
}

#[test]
fn a_disk_copy_that_cannot_be_kept_stops_the_restore_before_anything_changes() {
    let d = dir();
    let theirs = "Written by someone else.
";
    let (mut s, root, script_path) = diverged_session(d.path(), theirs);
    let doc = link(&s).doc_id();
    std::fs::create_dir_all(root.join("backups/diverged")).unwrap();
    std::fs::write(root.join("backups/diverged").join(&doc), "in the way").unwrap();

    assert!(s.run("file.save", &json!({"restoreJournaledText": true})).is_err());
    assert_eq!(std::fs::read_to_string(&script_path).unwrap(), theirs, "the disk file is unchanged");
    assert_eq!(store(&root).pending_save(&doc).unwrap().map(|p| p.state), Some("diverged".to_string()), "the journal is still pending");
}

#[test]
fn a_failed_write_while_restoring_the_journaled_text_leaves_the_disk_file_and_its_copy() {
    let d = dir();
    let theirs = "Written by someone else.
";
    let (mut s, root, script_path) = diverged_session(d.path(), theirs);
    let doc = link(&s).doc_id();

    let crash = storycraft_fs::fault::crash_after_on(storycraft_fs::Stage::TempSynced, "story.fountain");
    assert!(s.run("file.save", &json!({"restoreJournaledText": true})).is_err());
    drop(crash);
    assert_eq!(std::fs::read_to_string(&script_path).unwrap(), theirs, "the disk file is intact");
    assert!(diverged_copies(&root, &doc).iter().any(|(_, t)| t == theirs), "its copy is kept");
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

/// A script of `texts` whose blocks carry the ids 1, 2, 3, ...
fn identified(texts: &[String]) -> Script {
    let mut s = read_of(&texts.iter().map(|t| ("", t.as_str())).collect::<Vec<_>>());
    for (p, n) in s.paras.iter_mut().zip(1..) {
        p.id = Some(BlockId(n));
    }
    s
}

fn paragraphs(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix} {i}")).collect()
}

#[test]
fn two_distant_edits_in_a_long_script_keep_every_other_id() {
    use crate::project_file::ids_for_read as ids_for;
    let old = paragraphs("Paragraph", 5_000);
    let session = identified(&old);
    let want = |i: usize| Some(BlockId(i as u128 + 1));

    let mut edited = old.clone();
    edited[100].push_str(" (revised)");
    edited[4_900].push_str(" (revised)");
    let got = ids_for(&session, &read_of(&edited.iter().map(|t| ("", t.as_str())).collect::<Vec<_>>()));
    let lost: Vec<usize> = got.iter().enumerate().filter(|(i, g)| **g != want(*i)).map(|(i, _)| i).collect();
    assert!(lost == [100, 4_900], "{} blocks lost their id; only the two edited ones should", lost.len());
    assert!(got[100].is_none() && got[4_900].is_none());

    // One block gains a neighbour and another is gone: the counts differ and the ranks shift.
    let mut shifted = old.clone();
    shifted.insert(101, "A new line".into());
    shifted.remove(4_901);
    let got = ids_for(&session, &read_of(&shifted.iter().map(|t| ("", t.as_str())).collect::<Vec<_>>()));
    assert!(got[101].is_none(), "the new block has no id");
    for (j, t) in shifted.iter().enumerate().filter(|(j, _)| *j != 101) {
        let i: usize = t.strip_prefix("Paragraph ").unwrap().parse().unwrap();
        assert_eq!(got[j], want(i), "block {j} keeps the id of its old self");
    }
}

#[test]
fn texts_with_nothing_in_common_never_share_an_id_and_the_search_gives_up_in_bounded_time() {
    use crate::project_file::ids_for_read as ids_for;
    let session = identified(&paragraphs("Alpha", 12_000));
    let read = read_of(&paragraphs("Beta", 12_000).iter().map(|t| ("", t.as_str())).collect::<Vec<_>>());
    let started = std::time::Instant::now();
    let got = ids_for(&session, &read);
    assert!(started.elapsed() < std::time::Duration::from_secs(30), "the work is bounded: {:?}", started.elapsed());
    assert_eq!(got.len(), 12_000);
    assert!(got.iter().all(Option::is_none), "no id moves onto a text that is not its own");

    // One block comes back among unrelated ones: whatever the search finds, an id only lands on its own text.
    let mut mixed = paragraphs("Beta", 12_000);
    mixed[6_000] = "Alpha 6000".into();
    let got = ids_for(&session, &read_of(&mixed.iter().map(|t| ("", t.as_str())).collect::<Vec<_>>()));
    for (j, id) in got.iter().enumerate() {
        if let Some(id) = id {
            assert_eq!(session.paras[id.0 as usize - 1].text, mixed[j], "id {id:?} landed on a block with other content");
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

// ---- SC-005b: reconciling block identity when the script changed outside StoryCraft ----

const A1: &str = "Clara coupe des oignons sous la lumière crue du néon, sans lever les yeux.";
const A1_EDITED: &str = "Clara coupe des oignons sous la lumière crue du néon blafard, sans lever les yeux.";
const A2: &str = "Marc range les assiettes une par une, en comptant les fêlures de la faïence.";
const A2_EDITED: &str = "Marc range les assiettes une par une, en comptant les fêlures de la faïence blanche.";
const A3: &str = "Un chien aboie quelque part dehors pendant que la pluie tombe sur les toits.";
const D1: &str = "Tu viens ? On t'attend depuis une heure déjà.";

/// Three scenes of 6, 4 and 4 blocks; the first dialogue carries a note.
fn probe_text() -> String {
    format!(
        "INT. CUISINE - JOUR\n\n{A1}\n\nCLARA\n{D1} [[check the timing]]\n\nMARC\nOui, j'arrive dans une minute.\n\n\
         INT. SALON - JOUR\n\n{A2}\n\nMARC\nTu as vu l'heure qu'il est ?\n\n\
         INT. CAVE - JOUR\n\n{A3}\n\nCLARA\nPersonne ne répond ici.\n"
    )
}

/// A closed project over `probe_text()` with a bible fact on the first scene and one on the last.
struct Probe {
    root: PathBuf,
    ids: Vec<BlockId>,
    doc: String,
}

fn fact(id: &str, scene: BlockId) -> Value {
    json!({"table": "bible_fact", "id": id, "expect": null, "value": {"id": id, "subject": {"kind": "character", "id": "clara"},
        "predicate": "eyes", "value": "green", "source": {"scene": scene.to_string()}}})
}

fn probe_project(dir: &Path) -> Probe {
    let file = dir.join("probe.fountain");
    std::fs::write(&file, probe_text()).unwrap();
    let (mut s, root) = project_from(dir, &file);
    let ids = ids(&s.script);
    assert_eq!(ids.len(), 14);
    run(&mut s, "project.applyPatches", json!({"patches": [fact("f-1", ids[0]), fact("f-2", ids[10])]}));
    run(&mut s, "file.save", json!({}));
    let doc = link(&s).doc_id();
    run(&mut s, "project.close", json!({}));
    Probe { root, ids, doc }
}

fn edit_script(root: &Path, f: impl FnOnce(String) -> String) {
    let path = root.join("scripts/probe.fountain");
    let before = std::fs::read_to_string(&path).unwrap();
    let after = f(before.clone());
    assert_ne!(before, after, "the edit changed nothing");
    std::fs::write(&path, after).unwrap();
}

fn open_changed(dir: &Path, root: &Path) -> Session {
    open_project(dir, root, json!({"acceptExternal": true})).unwrap_or_else(|b| panic!("open: {}", b.1))
}

fn review(s: &mut Session) -> Value {
    run(s, "project.identityReview", json!({}))
}

fn count(v: &Value, key: &str) -> usize {
    v["counts"][key].as_u64().unwrap() as usize
}

fn items(v: &Value, key: &str) -> Vec<Value> {
    v[key].as_array().unwrap().clone()
}

#[test]
fn an_outside_edit_never_moves_an_id_onto_a_look_alike_and_unchanged_blocks_keep_theirs() {
    let d = dir();
    let p = probe_project(d.path());
    let reworded = D1.replace("une heure déjà", "une heure et demie déjà");
    edit_script(&p.root, |t| {
        t.replace(D1, &reworded).replacen("INT. SALON - JOUR", "Une ligne toute neuve s'intercale ici.\n\nINT. SALON - JOUR", 1)
    });
    let mut s = open_changed(d.path(), &p.root);
    let now = ids(&s.script);
    assert_eq!(now.len(), 15);

    // Every unchanged block keeps its id, on both sides of the inserted line.
    for old in (0..14).filter(|&i| i != 3) {
        let new = if old < 6 { old } else { old + 1 };
        assert_eq!(now[new], p.ids[old], "block {old} (now {new}) lost its id");
    }
    assert!(!p.ids.contains(&now[6]), "the inserted line is a new block");
    // The reworded line keeps its id or waits for the author: no other block ever takes it.
    let r = review(&mut s);
    let waiting = items(&r, "pending").iter().any(|i| i["old"] == p.ids[3].to_string());
    assert!(now[3] == p.ids[3] || waiting, "the reworded line has neither its id nor a place in the review: {r}");
    assert_eq!(
        now.iter().filter(|id| **id == p.ids[3]).count(),
        usize::from(now[3] == p.ids[3]),
        "the id of the reworded line sits on another block"
    );
    assert_eq!(s.script.paras[3].notes.len(), 1, "the note still hangs on its line");
    assert!(link(&s).take_notes().iter().any(|n| n.contains("changed outside StoryCraft")));
}

#[test]
fn a_verbatim_duplicate_pasted_elsewhere_does_not_take_the_original_id() {
    let d = dir();
    let p = probe_project(d.path());
    edit_script(&p.root, |t| t.replacen(&format!("{A3}\n\n"), &format!("{A3}\n\n{A2}\n\n"), 1));
    let s = open_changed(d.path(), &p.root);
    let now = ids(&s.script);
    assert_eq!(now.len(), 15);
    let copy = now.iter().position(|id| !p.ids.contains(id)).expect("the copy is a new block");
    assert_eq!(s.script.paras[copy].text, A2);
    assert_eq!(copy, 12);
    assert_eq!(now[7], p.ids[7], "the original keeps its id");
    assert_eq!(now.iter().filter(|id| **id == p.ids[7]).count(), 1);
}

#[test]
fn a_block_deleted_outside_is_retired_as_deleted_and_the_links_that_hung_on_it_are_listed() {
    let d = dir();
    let p = probe_project(d.path());
    edit_script(&p.root, |t| t.split("INT. CAVE - JOUR").next().unwrap().to_string());
    let mut s = open_changed(d.path(), &p.root);
    assert_eq!(s.script.paras.len(), 10);
    let r = review(&mut s);
    let dangling = items(&r, "dangling");
    let gone = dangling.iter().find(|g| g["old"] == p.ids[10].to_string()).unwrap_or_else(|| panic!("the deleted scene is not listed: {r}"));
    assert_eq!(
        (gone["why"].as_str(), gone["links"][0]["row"].as_str(), gone["links"][0]["table"].as_str()),
        (Some("deleted"), Some("f-2"), Some("bible_fact"))
    );
    assert!(dangling.iter().all(|g| g["links"].as_array().unwrap().iter().all(|l| l["row"] != "f-1")), "the first scene is still there");

    run(&mut s, "file.save", json!({}));
    let st = store(&p.root);
    let t = st.tombstone(&p.ids[10].to_string()).unwrap().expect("the heading is retired");
    assert_eq!(t.reason, storycraft_project::RetireReason::Deleted);
    assert!(
        st.identity_events(&p.doc).unwrap().iter().any(|e| e.kind == "external_unmatched" && e.block_id.as_deref() == Some(&p.ids[10].to_string()))
    );
    let recorded = st.side_rows("identity_review").unwrap();
    assert!(recorded.iter().any(|(_, v)| v["kind"] == "deleted" && v["old"] == p.ids[10].to_string()), "{recorded:?}");
    assert!(recorded.iter().all(|(id, _)| id.starts_with("2:")), "the rows name the revision the file diverged from: {recorded:?}");
}

/// CUISINE with its first action edited and a verbatim copy of the original next to it.
fn edit_into_twins(root: &Path) {
    edit_script(root, |t| t.replacen(&format!("{A1}\n\n"), &format!("{A1_EDITED}\n\n{A1}\n\n"), 1));
}

#[test]
fn an_ambiguity_that_carries_a_link_is_listed_with_its_text_and_its_links_and_assigns_no_old_id() {
    let d = dir();
    let p = probe_project(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    let now = ids(&s.script);
    assert!(now[1] != p.ids[1] && now[2] != p.ids[1], "neither twin silently takes the old id");
    let r = review(&mut s);
    let pending = items(&r, "pending");
    assert_eq!(pending.len(), 1, "{r}");
    let item = &pending[0];
    assert_eq!(item["old"], p.ids[1].to_string());
    assert_eq!(item["oldText"], A1, "the copy of the last saved version gives the old text");
    assert_eq!(item["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(item["candidates"][0]["text"], A1_EDITED);
    let l = &item["links"][0];
    assert_eq!(
        (l["table"].as_str(), l["row"].as_str(), l["via"].as_str(), l["label"].as_str()),
        (Some("bible_fact"), Some("f-1"), Some("scene"), Some("eyes: green"))
    );
    assert_eq!((count(&r, "pending"), count(&r, "others")), (1, 0));
}

#[test]
fn an_ambiguity_that_carries_no_link_is_counted_and_not_listed() {
    let d = dir();
    let p = probe_project(d.path());
    edit_script(&p.root, |t| t.replacen(&format!("{A2}\n\n"), &format!("{A2_EDITED}\n\n{A2}\n\n"), 1));
    let mut s = open_changed(d.path(), &p.root);
    let r = review(&mut s);
    assert!(items(&r, "pending").is_empty(), "{r}");
    assert_eq!((count(&r, "pending"), count(&r, "others")), (0, 1));
    assert!(!ids(&s.script).contains(&p.ids[7]), "it simply received a new id");
}

#[test]
fn confirming_the_same_block_keeps_the_old_id_is_one_undo_step_and_survives_the_save() {
    let d = dir();
    let p = probe_project(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    let minted = s.script.paras[1].id.unwrap();
    let events = s.identity_events().len();
    let old = p.ids[1];
    let answer = json!({"old": old.to_string(), "same": true, "candidate": minted.to_string()});

    run(&mut s, "project.confirmBlock", answer.clone());
    assert_eq!(s.script.paras[1].id, Some(old), "the id changed in the session at once");
    assert_eq!(link(&s).pending_patches().len(), 1);
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "resolved")), (0, 1));
    assert!(s.dirty);
    let attention: Vec<_> = s.identity_events()[events..].iter().filter(|e| e.kind.needs_attention()).collect();
    assert!(attention.is_empty(), "the registry took the id without a complaint: {attention:?}");

    assert!(s.undo(), "one step undoes it");
    assert_eq!(s.script.paras[1].id, Some(minted), "the id goes back to the one minted at open");
    assert!(link(&s).pending_patches().is_empty(), "no answer is left to save");
    assert_eq!(link(&s).side_row("identity_correspondence", &old.to_string()).unwrap(), None);
    assert_eq!(count(&review(&mut s), "pending"), 1);
    assert!(s.redo());
    assert_eq!(s.script.paras[1].id, Some(old));

    run(&mut s, "file.save", json!({}));
    let saved = ids(&s.script);
    let st = store(&p.root);
    let row = st.side_row("identity_correspondence", &old.to_string()).unwrap().expect("the answer is persisted with the save");
    assert_eq!((row["decision"].as_str(), row["fingerprint"].as_str()), (Some("same"), Some(Fingerprint::of(A1_EDITED).as_str())));
    let rows = st.doc_state(&p.doc).unwrap().rows;
    assert_eq!(rows.iter().filter(|r| r.block_id == old.to_string()).count(), 1);
    assert!(st.tombstone(&old.to_string()).unwrap().is_none(), "the old id was never retired");
    assert!(st.side_rows("identity_review").unwrap().iter().any(|(_, v)| v["kind"] == "ambiguous" && v["old"] == old.to_string()));
    drop(st);
    run(&mut s, "project.close", json!({}));
    drop(s);

    let mut again = reopen(d.path(), &p.root);
    assert_eq!(ids(&again.script), saved);
    let r = review(&mut again);
    assert_eq!((count(&r, "pending"), count(&r, "others")), (0, 0));
}

#[test]
fn an_answer_not_saved_yet_comes_back_with_the_autosave_after_a_crash() {
    let d = dir();
    let p = probe_project(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    let minted = s.script.paras[1].id.unwrap();
    run(&mut s, "project.confirmBlock", json!({"old": p.ids[1].to_string(), "same": true, "candidate": minted.to_string()}));
    run(&mut s, "project.autosave", json!({}));
    drop(s);

    let mut s = reopen(d.path(), &p.root);
    assert_eq!(count(&review(&mut s), "pending"), 1, "the file still differs from the saved blocks: the question is asked again");
    run(&mut s, "project.restoreAutosave", json!({}));
    assert_eq!(s.script.paras[1].id, Some(p.ids[1]), "the autosave brings the answer back");
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "resolved")), (0, 1), "{r}");
    run(&mut s, "file.save", json!({}));
    assert!(store(&p.root).side_row("identity_correspondence", &p.ids[1].to_string()).unwrap().is_some());
}

/// The store as an author's answer next to a still open ambiguity would leave it: written by hand, because
/// the real flow saves the answer and resolves the ambiguity together.
fn answer_beside_an_open_ambiguity(p: &Probe, answered: &str) {
    let mut pr = Project::open(&p.root, &OpenOptions::default()).unwrap();
    pr.recover().unwrap();
    let state = pr.doc_state(&p.doc).unwrap();
    let open = pr.ambiguities(&p.doc).unwrap();
    assert!(open.iter().any(|a| !a.resolved && a.old_block_id.as_deref() == Some(&p.ids[1].to_string())), "a real open ambiguity: {open:?}");
    let value = json!({"decision": "same", "fingerprint": Fingerprint::of(answered).as_str()});
    let patch = storycraft_project::SidePatch { table: "identity_correspondence".into(), id: p.ids[1].to_string(), expect: None, value: Some(value) };
    let rows = storycraft_project::IdentityRows { blocks: state.rows, ambiguities: open, ..Default::default() };
    let bytes = std::fs::read(p.root.join("scripts/probe.fountain")).unwrap();
    let req = storycraft_project::SaveRequest::new(bytes, rows).with_patches(vec![patch]);
    pr.save(&p.doc, state.revision, &req, &storycraft_project::SaveOptions::default()).unwrap();
}

/// Twins in the first scene, saved without an answer: the old block keeps its row and its ambiguity stays open.
fn saved_with_an_open_ambiguity(dir: &Path) -> Probe {
    let p = probe_project(dir);
    edit_into_twins(&p.root);
    let mut s = open_changed(dir, &p.root);
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    p
}

fn insert_a_line_before_the_second_scene(root: &Path) {
    edit_script(root, |t| t.replacen("INT. SALON - JOUR", "Une ligne toute neuve s'intercale ici.\n\nINT. SALON - JOUR", 1));
}

#[test]
fn a_stored_answer_reattaches_the_block_at_the_next_open_while_its_ambiguity_is_open() {
    let d = dir();
    let p = saved_with_an_open_ambiguity(d.path());
    answer_beside_an_open_ambiguity(&p, A1_EDITED);
    insert_a_line_before_the_second_scene(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    assert_eq!(s.script.paras[1].id, Some(p.ids[1]), "the stored answer binds the edited paragraph");
    assert_eq!(carrying(&s, p.ids[1]), [1]);
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "others")), (0, 0), "nothing is asked again: {r}");
    run(&mut s, "file.save", json!({}));
    assert!(open_ambiguity(&p.root, p.ids[1]).is_some_and(|a| a.resolved), "the save closes the question the answer settled");
}

#[test]
fn an_answer_whose_ambiguity_is_resolved_is_inert_even_when_a_verbatim_match_exists() {
    let d = dir();
    let p = saved_with_an_open_ambiguity(d.path());
    answer_beside_an_open_ambiguity(&p, A1_EDITED);
    {
        // The ambiguity is closed by hand while the answer stays in the store.
        let mut pr = Project::open(&p.root, &OpenOptions::default()).unwrap();
        pr.recover().unwrap();
        let state = pr.doc_state(&p.doc).unwrap();
        let mut ambiguities = pr.ambiguities(&p.doc).unwrap();
        ambiguities.iter_mut().for_each(|a| a.resolved = true);
        let rows = storycraft_project::IdentityRows { blocks: state.rows, ambiguities, ..Default::default() };
        let bytes = std::fs::read(p.root.join("scripts/probe.fountain")).unwrap();
        let req = storycraft_project::SaveRequest::new(bytes, rows);
        pr.save(&p.doc, state.revision, &req, &storycraft_project::SaveOptions::default()).unwrap();
        assert!(pr.side_row("identity_correspondence", &p.ids[1].to_string()).unwrap().is_some(), "the answer row is still in the store");
    }
    insert_a_line_before_the_second_scene(&p.root);
    let s = open_changed(d.path(), &p.root);
    assert!(s.script.paras.iter().any(|para| para.text == A1_EDITED), "a verbatim match of the answer exists");
    assert!(carrying(&s, p.ids[1]).iter().all(|i| s.script.paras[*i].text != A1_EDITED), "a resolved ambiguity's answer binds nothing");
}

#[test]
fn an_answer_is_not_revived_by_typing_the_paragraph_back_to_its_old_text() {
    let d = dir();
    let p = answered_edited_saved(d.path());
    let mut s = reopen(d.path(), &p.root);
    let end = s.script.paras[1].text.len();
    s.sel = Selection { anchor: Pos::new(1, 0), focus: Pos::new(1, end) };
    run(&mut s, "text.insert", json!({"text": A1}));
    assert_eq!(s.script.paras[1].id, Some(p.ids[1]));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);

    edit_script(&p.root, |t| t.replacen(&format!("{A3}\n\n"), &format!("{A3}\n\n{A1_EDITED}\n\n"), 1));
    let s = open_changed(d.path(), &p.root);
    assert_eq!(carrying(&s, p.ids[1]), [1], "the real paragraph keeps the id; the copy does not take it");
}

/// `probe_project` plus a row that holds the first action's own id (besides the one that holds its scene).
fn probe_with_an_own_link(dir: &Path) -> Probe {
    let p = probe_project(dir);
    let mut s = reopen(dir, &p.root);
    run(&mut s, "project.applyPatches", json!({"patches": [fact("f-3", p.ids[1])]}));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    p
}

fn answer(s: &mut Session, old: BlockId, same: bool) {
    let mut v = json!({"old": old.to_string(), "same": same});
    if same {
        v["candidate"] = json!(s.script.paras[1].id.unwrap().to_string());
    }
    run(s, "project.confirmBlock", v);
}

fn open_ambiguity(root: &Path, old: BlockId) -> Option<storycraft_project::AmbiguityRow> {
    let doc = store(root).documents().unwrap()[0].doc_id.clone();
    store(root).ambiguities(&doc).unwrap().into_iter().find(|a| a.old_block_id.as_deref() == Some(&old.to_string()))
}

fn dangling_rows(r: &Value) -> Vec<(String, String)> {
    items(r, "dangling")
        .iter()
        .flat_map(|g| g["links"].as_array().unwrap().iter().map(|l| (g["why"].as_str().unwrap().to_string(), l["row"].as_str().unwrap().to_string())))
        .collect()
}

#[test]
fn marking_a_block_as_new_lists_what_hung_on_its_own_id_and_undo_takes_it_back() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    answer(&mut s, p.ids[1], false);
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "dangling")), (0, 1), "{r}");
    assert_eq!(dangling_rows(&r), [("newBlock".to_string(), "f-3".to_string())]);
    assert!(s.undo());
    assert_eq!(count(&review(&mut s), "pending"), 1, "undo takes the answer back");
}

#[test]
fn a_save_without_an_answer_keeps_the_ambiguity_open_and_the_answer_still_works_in_the_same_session() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    let (old, provisional) = (p.ids[1], s.script.paras[1].id.unwrap());
    run(&mut s, "file.save", json!({}));

    let st = store(&p.root);
    assert!(st.tombstone(&old.to_string()).unwrap().is_none(), "the old id is not retired while nobody answered");
    let rows = st.doc_state(&p.doc).unwrap().rows;
    assert!(rows.iter().any(|r| r.block_id == old.to_string()), "it keeps its row in the block map");
    assert!(rows.iter().any(|r| r.block_id == provisional.to_string()), "the candidate carries its provisional id");
    drop(st);
    let open = open_ambiguity(&p.root, old).expect("an ambiguity row");
    assert!(!open.resolved && open.candidates.len() == 2 && open.candidates.contains(&provisional.to_string()), "{open:?}");
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "dangling")), (1, 0), "still waiting for the author: {r}");

    answer(&mut s, old, true);
    assert_eq!(s.script.paras[1].id, Some(old));
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "resolved"), count(&r, "dangling")), (0, 1, 0), "the link follows: {r}");
    run(&mut s, "file.save", json!({}));
    let st = store(&p.root);
    let rows = st.doc_state(&p.doc).unwrap().rows;
    assert_eq!(
        rows.iter().find(|r| r.block_id == old.to_string()).map(|r| r.fingerprint.clone()),
        Some(Fingerprint::of(A1_EDITED).as_str().to_string())
    );
    assert!(rows.iter().all(|r| r.block_id != provisional.to_string()), "the provisional id is gone");
    drop(st);
    assert!(open_ambiguity(&p.root, old).is_some_and(|a| a.resolved));
}

#[test]
fn an_open_ambiguity_comes_back_after_a_save_and_a_reopen_and_can_still_be_confirmed() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    run(&mut s, "file.save", json!({}));
    let saved = ids(&s.script);
    run(&mut s, "project.close", json!({}));
    drop(s);

    let mut s = reopen(d.path(), &p.root);
    assert_eq!(ids(&s.script), saved, "the provisional ids came back as they were");
    let r = review(&mut s);
    let item = &items(&r, "pending")[0];
    assert_eq!((item["old"].as_str(), item["oldText"].as_str()), (Some(p.ids[1].to_string().as_str()), Some(A1)), "{r}");
    assert_eq!(item["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(item["links"].as_array().unwrap().len(), 2);

    answer(&mut s, p.ids[1], true);
    assert_eq!(s.script.paras[1].id, Some(p.ids[1]));
    run(&mut s, "file.save", json!({}));
    let saved = ids(&s.script);
    run(&mut s, "project.close", json!({}));
    drop(s);
    let mut again = reopen(d.path(), &p.root);
    assert_eq!(ids(&again.script), saved);
    let r = review(&mut again);
    assert_eq!((count(&r, "pending"), count(&r, "dangling")), (0, 0), "{r}");
}

#[test]
fn answering_new_after_a_reopen_retires_the_old_id_only_then_and_the_link_is_listed_for_good() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);

    let mut s = reopen(d.path(), &p.root);
    answer(&mut s, p.ids[1], false);
    assert!(store(&p.root).tombstone(&p.ids[1].to_string()).unwrap().is_none(), "nothing is retired before the save");
    let r = review(&mut s);
    assert_eq!(dangling_rows(&r), [("newBlock".to_string(), "f-3".to_string())]);
    run(&mut s, "file.save", json!({}));
    let st = store(&p.root);
    let t = st.tombstone(&p.ids[1].to_string()).unwrap().expect("retired by the answer");
    assert_eq!(t.reason, storycraft_project::RetireReason::Ambiguous);
    assert_eq!(t.last_fingerprint, Fingerprint::of(A1).as_str(), "with the fingerprint the store held, not the candidate's");
    drop(st);
    assert!(open_ambiguity(&p.root, p.ids[1]).is_some_and(|a| a.resolved));
    assert_eq!(dangling_rows(&review(&mut s)), [("newBlock".to_string(), "f-3".to_string())], "read back from the store after the save");
    run(&mut s, "project.close", json!({}));
    drop(s);

    let mut again = reopen(d.path(), &p.root);
    let r = review(&mut again);
    assert_eq!((count(&r, "pending"), dangling_rows(&r)), (0, vec![("newBlock".to_string(), "f-3".to_string())]), "{r}");
}

#[test]
fn undoing_an_answer_after_the_save_puts_the_open_ambiguity_back() {
    let d = dir();
    for same in [true, false] {
        let dir = d.path().join(format!("case-{same}"));
        std::fs::create_dir_all(&dir).unwrap();
        let p = probe_with_an_own_link(&dir);
        edit_into_twins(&p.root);
        let mut s = open_changed(&dir, &p.root);
        answer(&mut s, p.ids[1], same);
        run(&mut s, "file.save", json!({}));
        assert!(open_ambiguity(&p.root, p.ids[1]).is_some_and(|a| a.resolved), "same={same}");
        assert!(s.undo());
        run(&mut s, "file.save", json!({}));
        let st = store(&p.root);
        let t = st.tombstone(&p.ids[1].to_string()).unwrap();
        assert!(t.is_none_or(|t| t.revived_at_revision.is_some()), "same={same}: the old id is not retired any more");
        assert!(st.doc_state(&p.doc).unwrap().rows.iter().any(|r| r.block_id == p.ids[1].to_string()), "same={same}");
        assert_eq!(st.side_row("identity_correspondence", &p.ids[1].to_string()).unwrap(), None, "same={same}");
        drop(st);
        assert!(open_ambiguity(&p.root, p.ids[1]).is_some_and(|a| !a.resolved), "same={same}: the row is open again");
        assert_eq!(count(&review(&mut s), "pending"), 1);
        // Redo brings the answer back, and the next save closes the question again.
        assert!(s.redo(), "same={same}");
        assert_eq!(count(&review(&mut s), "pending"), 0, "same={same}");
        run(&mut s, "file.save", json!({}));
        assert!(open_ambiguity(&p.root, p.ids[1]).is_some_and(|a| a.resolved), "same={same}: resolved again");
        assert!(store(&p.root).side_row("identity_correspondence", &p.ids[1].to_string()).unwrap().is_some(), "same={same}");
    }
}

#[test]
fn confirming_the_same_block_after_a_saved_new_answer_was_undone_never_loses_the_id_at_the_next_save() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    answer(&mut s, p.ids[1], false);
    run(&mut s, "file.save", json!({}));
    assert!(s.undo());
    let minted = s.script.paras[1].id;
    let refused = s.run("project.confirmBlock", &json!({"old": p.ids[1].to_string(), "same": true, "candidate": minted.unwrap().to_string()}));
    assert!(refused.is_err(), "the retired id cannot go to an edited paragraph");
    assert_eq!(s.script.paras[1].id, minted, "nothing changed in the session");
    run(&mut s, "file.save", json!({}));
    answer(&mut s, p.ids[1], true);
    run(&mut s, "file.save", json!({}));
    assert_eq!(s.script.paras[1].id, Some(p.ids[1]), "after one save in between, the confirmed id survives the save");
    let st = store(&p.root);
    assert!(st.doc_state(&p.doc).unwrap().rows.iter().any(|r| r.block_id == p.ids[1].to_string()));
}

#[test]
fn deleting_a_block_the_author_confirmed_retires_it_and_does_not_ask_again() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    edit_into_twins(&p.root);
    let mut s = open_changed(d.path(), &p.root);
    answer(&mut s, p.ids[1], true);
    run(&mut s, "file.save", json!({}));
    let end = s.script.paras[1].text.len();
    s.sel = Selection { anchor: Pos::new(0, s.script.paras[0].text.len()), focus: Pos::new(1, end) };
    run(&mut s, "text.delete", json!({}));
    assert!(!s.script.paras.iter().any(|q| q.id == Some(p.ids[1])), "the confirmed paragraph is gone");
    run(&mut s, "file.save", json!({}));
    let st = store(&p.root);
    assert!(st.tombstone(&p.ids[1].to_string()).unwrap().is_some_and(|t| t.revived_at_revision.is_none()), "retired, not kept as a ghost");
    assert!(open_ambiguity(&p.root, p.ids[1]).is_none_or(|a| a.resolved), "the answered question is not open again");
    drop(st);
    let r = review(&mut s);
    assert_eq!(count(&r, "pending"), 0);
    assert_eq!(dangling_rows(&r), [("deleted".to_string(), "f-3".to_string())], "its link is listed for good");
}

#[test]
fn a_link_to_a_block_retired_in_another_document_is_listed() {
    let d = dir();
    let p = probe_project(d.path());
    let (gone, kept) = (BlockId(1 << 101), BlockId(1 << 102));
    {
        let mut st = Project::open(&p.root, &OpenOptions::default()).unwrap();
        st.recover().unwrap();
        st.register_document("doc2", "scripts/second.fountain").unwrap();
        let row = |id: BlockId, text: &str| storycraft_project::BlockRow {
            block_id: id.to_string(),
            fingerprint: Fingerprint::of(text).as_str().into(),
            scene_id: Some(id.to_string()),
            signature: None,
        };
        let save = |st: &mut Project, base, text: &str, rows: storycraft_project::IdentityRows| {
            st.save("doc2", base, &storycraft_project::SaveRequest::new(text, rows), &storycraft_project::SaveOptions::default()).unwrap();
        };
        let first = storycraft_project::IdentityRows { blocks: vec![row(gone, "INT. A"), row(kept, "INT. B")], ..Default::default() };
        save(
            &mut st,
            0,
            "INT. A

INT. B
",
            first,
        );
        let tomb = storycraft_project::TombstoneRow {
            block_id: gone.to_string(),
            last_fingerprint: Fingerprint::of("INT. A").as_str().into(),
            reason: storycraft_project::RetireReason::Deleted,
            merged_into: None,
            split_from: None,
        };
        let second = storycraft_project::IdentityRows { blocks: vec![row(kept, "INT. B")], tombstones: vec![tomb], ..Default::default() };
        save(
            &mut st, 1, "INT. B
", second,
        );
    }
    let mut s = reopen(d.path(), &p.root);
    run(&mut s, "project.applyPatches", json!({"patches": [fact("f-8", gone), fact("f-9", kept)]}));
    run(&mut s, "file.save", json!({}));
    assert_eq!(dangling_rows(&review(&mut s)), [("deleted".to_string(), "f-8".to_string())], "only the retired block, from the other document");
}

#[test]
fn a_link_to_a_block_of_another_document_is_not_reported_as_unknown() {
    let d = dir();
    let p = probe_project(d.path());
    let other = BlockId(1 << 100);
    {
        let mut st = Project::open(&p.root, &OpenOptions::default()).unwrap();
        st.recover().unwrap();
        st.register_document("doc2", "scripts/second.fountain").unwrap();
        let row = storycraft_project::BlockRow {
            block_id: other.to_string(),
            fingerprint: Fingerprint::of("INT. AILLEURS").as_str().into(),
            scene_id: Some(other.to_string()),
            signature: None,
        };
        let rows = storycraft_project::IdentityRows { blocks: vec![row], ..Default::default() };
        st.save(
            "doc2",
            0,
            &storycraft_project::SaveRequest::new(
                "INT. AILLEURS
",
                rows,
            ),
            &storycraft_project::SaveOptions::default(),
        )
        .unwrap();
    }
    let mut s = reopen(d.path(), &p.root);
    run(&mut s, "project.applyPatches", json!({"patches": [fact("f-9", other)]}));
    run(&mut s, "file.save", json!({}));
    assert!(dangling_rows(&review(&mut s)).is_empty(), "the scene lives in the project, in another document");
}

#[test]
fn a_text_only_autosave_restore_never_hands_the_old_id_to_a_twin_candidate() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    // A verbatim twin of the first action, first in line: its fingerprint is the old block's.
    edit_script(&p.root, |t| {
        t.replacen(
            &format!(
                "{A1}

"
            ),
            &format!(
                "{A1}

{A1}

"
            ),
            1,
        )
    });
    let mut s = open_changed(d.path(), &p.root);
    assert_eq!(count(&review(&mut s), "pending"), 1);
    let last = s.script.paras.len() - 1;
    type_at(&mut s, last, " UNSAVED");
    run(&mut s, "project.autosave", json!({}));
    let l = link(&s);
    let doc = l.doc_id();
    l.with_project(|pr| {
        let f = pr.read_autosave(&doc).unwrap().unwrap();
        assert_eq!(f.record.request.identity.blocks.len(), s.script.paras.len() + 1, "the autosave rows hold the old block's row too");
        pr.write_autosave_with(&doc, &f.record.request, b"not json").unwrap();
    });
    drop(l);
    drop(s);

    let mut s = reopen(d.path(), &p.root);
    let r = run(&mut s, "project.restoreAutosave", json!({}));
    assert_eq!(r["exactScript"], false);
    assert!(s.script.paras[last].text.ends_with("UNSAVED"));
    assert!(s.script.paras.iter().all(|para| para.id != Some(p.ids[1])), "no twin took the old id");
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "resolved")), (1, 0), "the author is still asked: {r}");
    answer(&mut s, p.ids[1], true);
    assert_eq!(s.script.paras[1].id, Some(p.ids[1]));
}

#[test]
fn a_reopen_after_a_save_never_hands_the_old_id_to_a_twin_candidate_either() {
    let d = dir();
    let p = probe_with_an_own_link(d.path());
    edit_script(&p.root, |t| t.replacen(&format!("{A1}\n\n"), &format!("{A1}\n\n{A1}\n\n"), 1));
    let mut s = open_changed(d.path(), &p.root);
    run(&mut s, "file.save", json!({}));
    let saved = ids(&s.script);
    run(&mut s, "project.close", json!({}));
    drop(s);

    let mut s = reopen(d.path(), &p.root);
    assert_eq!(ids(&s.script), saved);
    assert!(s.script.paras.iter().all(|para| para.id != Some(p.ids[1])), "no twin took the old id");
    assert_eq!(count(&review(&mut s), "pending"), 1);
}

/// Twins in the first scene, "same" answered for the edited one, which is then typed on and saved: closed.
fn answered_edited_saved(dir: &Path) -> Probe {
    let p = probe_with_an_own_link(dir);
    edit_into_twins(&p.root);
    let mut s = open_changed(dir, &p.root);
    answer(&mut s, p.ids[1], true);
    type_at(&mut s, 1, " encore");
    assert_eq!(s.script.paras[1].id, Some(p.ids[1]));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    p
}

fn carrying(s: &Session, id: BlockId) -> Vec<usize> {
    (0..s.script.paras.len()).filter(|i| s.script.paras[*i].id == Some(id)).collect()
}

#[test]
fn a_stored_answer_is_applied_once_and_never_steals_the_id_for_a_later_copy() {
    let d = dir();
    let p = answered_edited_saved(d.path());
    // Outside the app, a verbatim copy of the text as it was when the author answered, in another scene.
    edit_script(&p.root, |t| t.replacen(&format!("{A3}\n\n"), &format!("{A3}\n\n{A1_EDITED}\n\n"), 1));
    let mut s = open_changed(d.path(), &p.root);
    assert_eq!(carrying(&s, p.ids[1]), [1], "the real paragraph keeps the id");
    let copy = s.script.paras.iter().position(|para| para.text == A1_EDITED).expect("the copy");
    assert!(!p.ids.contains(&s.script.paras[copy].id.unwrap()), "the copy is a new block");
    assert_eq!(count(&review(&mut s), "dangling"), 0);
}

#[test]
fn a_copy_next_to_an_answered_block_is_asked_about_and_never_handed_the_id() {
    let d = dir();
    let p = answered_edited_saved(d.path());
    edit_script(&p.root, |t| t.replacen(&format!("{A1_EDITED} encore"), &format!("{A1_EDITED}\n\n{A1_EDITED} encore"), 1));
    let mut s = open_changed(d.path(), &p.root);
    let r = review(&mut s);
    assert!(carrying(&s, p.ids[1]).is_empty(), "nobody takes the id unasked");
    assert!(items(&r, "pending").iter().any(|i| i["old"] == p.ids[1].to_string()), "the block is listed, not silently dangling: {r}");
    assert!(dangling_rows(&r).is_empty(), "{r}");
}

#[test]
fn a_new_question_about_an_answered_block_does_not_revive_the_old_answer_after_a_save() {
    let d = dir();
    let p = answered_edited_saved(d.path());
    edit_script(&p.root, |t| t.replacen(&format!("{A1_EDITED} encore"), &format!("{A1_EDITED}\n\n{A1_EDITED} encore"), 1));
    let mut s = open_changed(d.path(), &p.root);
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);

    let mut s = reopen(d.path(), &p.root);
    assert!(carrying(&s, p.ids[1]).is_empty(), "the old answer does not hand the id to a copy: {:?}", carrying(&s, p.ids[1]));
    assert!(items(&review(&mut s), "pending").iter().any(|i| i["old"] == p.ids[1].to_string()), "the question is still asked");
}

#[test]
fn links_left_without_a_block_are_listed_at_every_open_not_only_the_one_that_found_them() {
    let d = dir();
    let p = probe_project(d.path());
    let mut s = reopen(d.path(), &p.root);
    let stranger = BlockId(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
    run(&mut s, "project.applyPatches", json!({"patches": [fact("f-9", stranger)]}));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);
    edit_script(&p.root, |t| t.split("INT. CAVE - JOUR").next().unwrap().to_string());
    let mut s = open_changed(d.path(), &p.root);
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);

    let mut again = reopen(d.path(), &p.root);
    let mut rows = dangling_rows(&review(&mut again));
    rows.sort();
    assert_eq!(rows, [("deleted".to_string(), "f-2".to_string()), ("unknown".to_string(), "f-9".to_string())]);
}

#[test]
fn declaring_the_identity_tables_is_skipped_on_a_read_only_project() {
    let d = dir();
    let root = d.path().join("Plain.storycraft");
    drop(Project::create(&root, "p1", "Plain").unwrap());
    let mut ro = Project::open(&root, &OpenOptions { read_only: true, ..Default::default() }).unwrap();
    let mut notes = Vec::new();
    crate::project_file::declare_identity_tables(&mut ro, &mut notes);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(ro.side_class("identity_correspondence").unwrap(), None);
    drop(ro);
    let mut rw = Project::open(&root, &OpenOptions::default()).unwrap();
    rw.recover().unwrap();
    crate::project_file::declare_identity_tables(&mut rw, &mut notes);
    assert_eq!(rw.side_class("identity_correspondence").unwrap(), Some(SideClass::Author));
    assert_eq!(rw.side_class("identity_review").unwrap(), Some(SideClass::Machine));
}

#[test]
fn an_unchanged_file_opens_with_the_stored_ids_and_leaves_no_review_behind() {
    let d = dir();
    let p = probe_project(d.path());
    let mut s = reopen(d.path(), &p.root);
    assert_eq!(ids(&s.script), p.ids);
    let r = review(&mut s);
    assert_eq!((count(&r, "pending"), count(&r, "others"), count(&r, "dangling"), count(&r, "resolved")), (0, 0, 0, 0));
    assert!(link(&s).take_notes().is_empty());
    assert!(store(&p.root).side_rows("identity_review").unwrap().is_empty());
}

#[test]
fn every_saved_block_carries_its_signature_and_element_kind() {
    let d = dir();
    let p = probe_project(d.path());
    let rows = store(&p.root).doc_state(&p.doc).unwrap().rows;
    let script = storycraft_fountain_src::SourceDoc::open(probe_text().as_bytes()).unwrap().script().clone();
    assert_eq!(rows.len(), script.paras.len());
    for (row, para) in rows.iter().zip(&script.paras) {
        let (kind, sig) = storycraft_identity::decode_saved_signature(row.signature.as_deref().expect("a signature")).expect("it decodes");
        assert_eq!((kind, sig), (Some(para.element), storycraft_identity::Signature::of(&para.text)));
    }
}

/// Save the same text and ids again with the signatures of the first schema version: none.
fn strip_signatures(p: &Probe) {
    let mut pr = Project::open(&p.root, &OpenOptions::default()).unwrap();
    pr.recover().unwrap();
    let state = pr.doc_state(&p.doc).unwrap();
    let blocks = state.rows.into_iter().map(|r| storycraft_project::BlockRow { signature: None, ..r }).collect();
    let rows = storycraft_project::IdentityRows { blocks, ..Default::default() };
    let bytes = std::fs::read(p.root.join("scripts/probe.fountain")).unwrap();
    pr.save(&p.doc, state.revision, &storycraft_project::SaveRequest::new(bytes, rows), &storycraft_project::SaveOptions::default()).unwrap();
    assert!(pr.doc_state(&p.doc).unwrap().rows.iter().all(|r| r.signature.is_none()));
}

#[test]
fn rows_saved_without_a_signature_still_reconcile_and_never_attach_an_id_by_guess() {
    let d = dir();
    let p = probe_project(d.path());
    strip_signatures(&p);
    let reworded = D1.replace("une heure déjà", "une heure et demie déjà");
    edit_script(&p.root, |t| {
        t.replace(D1, &reworded).replacen("INT. SALON - JOUR", "Une ligne toute neuve s'intercale ici.\n\nINT. SALON - JOUR", 1)
    });
    let s = open_changed(d.path(), &p.root);
    let now = ids(&s.script);
    for old in (0..14).filter(|&i| i != 3) {
        let new = if old < 6 { old } else { old + 1 };
        assert_eq!(now[new], p.ids[old], "block {old} lost its id for want of a signature");
    }
    assert!(!p.ids.contains(&now[3]) && !p.ids.contains(&now[6]), "what has no stored text to compare with is a new block");
}

#[test]
fn a_projects_spelling_language_survives_save_close_and_reopen() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "spell.setLanguage", json!({"lang": "en"}));
    assert!(s.dirty, "changing the language makes the save write");
    run(&mut s, "file.save", json!({}));
    assert!(!s.dirty);
    assert_eq!(link(&s).side_row(crate::project_file::T_DOC_SETTINGS, &link(&s).doc_id()).unwrap(), Some(json!({"spellLang": "en"})));
    run(&mut s, "project.close", json!({}));
    let mut t = reopen(d.path(), &root);
    assert_eq!(t.script.settings.spell_lang, "en");
    assert!(!t.dirty, "reading the stored language is not an edit");
    run(&mut t, "spell.setLanguage", json!({"lang": "default"}));
    run(&mut t, "file.save", json!({}));
    run(&mut t, "project.close", json!({}));
    assert_eq!(reopen(d.path(), &root).script.settings.spell_lang, "", "following the default clears the row");
}

#[test]
fn undoing_a_language_change_saves_the_previous_language() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "spell.setLanguage", json!({"lang": "en"}));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "spell.setLanguage", json!({"lang": "fr"}));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    assert_eq!(reopen(d.path(), &root).script.settings.spell_lang, "en", "the undone change is not stored");
}

fn text_only_autosave_restore(unsaved: Option<&str>) -> (Session, PathBuf, tempfile::TempDir) {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "spell.setLanguage", json!({"lang": "en"}));
    run(&mut s, "file.save", json!({}));
    if let Some(lang) = unsaved {
        run(&mut s, "spell.setLanguage", json!({"lang": lang}));
    }
    link(&s).with_project(|p| {
        let mut limits = p.limits();
        limits.max_text_bytes = 500;
        p.set_limits(limits);
    });
    type_at(&mut s, 1, " UNSAVED");
    assert_eq!(run(&mut s, "project.autosave", json!({}))["scriptBytes"], 0, "the script is too large: only the text is kept");
    drop(s);
    let mut s = reopen(d.path(), &root);
    assert_eq!(run(&mut s, "project.restoreAutosave", json!({}))["exactScript"], false);
    (s, root, d)
}

#[test]
fn a_text_only_autosave_restore_keeps_the_stored_spelling_language() {
    let (mut s, root, d) = text_only_autosave_restore(None);
    assert_eq!(s.script.settings.spell_lang, "en");
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    assert_eq!(reopen(d.path(), &root).script.settings.spell_lang, "en", "the save does not erase the stored language");
}

#[test]
fn a_text_only_autosave_restore_brings_back_an_unsaved_spelling_language() {
    let (s, _root, _d) = text_only_autosave_restore(Some("fr"));
    assert_eq!(s.script.settings.spell_lang, "fr");
}

#[test]
fn keeping_the_disk_file_keeps_an_unsaved_spelling_language_in_a_recovery_copy() {
    let d = dir();
    let (mut s, _root, _) = diverged_session(
        d.path(),
        "Written by someone else.

And a second block.
",
    );
    run(&mut s, "spell.setLanguage", json!({"lang": "en"}));
    let kept = run(&mut s, "file.save", json!({"keepDiskFile": true}));
    let copy = kept["sessionScript"].as_str().expect("the unsaved language is kept in a whole-script copy");
    assert!(copy.contains("backups") && std::fs::read_to_string(copy).unwrap().contains("\"en\""), "{copy}");
}

#[test]
fn a_project_made_from_an_english_script_keeps_its_language() {
    let d = dir();
    let file = write_story(d.path());
    let mut s = standalone(d.path(), &file);
    run(&mut s, "spell.setLanguage", json!({"lang": "en"}));
    let root = d.path().join("Story.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    run(&mut s, "project.close", json!({}));
    assert_eq!(reopen(d.path(), &root).script.settings.spell_lang, "en");
}

/// A play in a project: the `theatre-fr` template with `style`, saved.
fn make_play(s: &mut Session, style: &str) {
    run(s, "template.apply", json!({"template": "theatre-fr"}));
    run(s, "theatre.setStyle", json!({"style": style}));
    run(s, "file.save", json!({}));
}

#[test]
fn a_reload_after_the_file_changed_on_disk_keeps_the_theatre_style() {
    let d = dir();
    let (mut s, _, _) = diverged_session_after(d.path(), "Written by someone else.\n\nAnd a second block.\n", |s| make_play(s, "stacked"));
    run(&mut s, "file.save", json!({"keepDiskFile": true}));
    assert_eq!(s.script.settings.theatre, Some(scriptcraft_doc::TheatreStyle::Stacked), "the reloaded script is still a play");
    assert_eq!(s.script.settings.page.paper, scriptcraft_doc::Paper::A4);
    assert!(s.script.paras[0].text.starts_with("Written by someone else"), "and it is the disk text");
}

fn text_only_theatre_restore(unsaved: Option<&str>) -> (Session, tempfile::TempDir) {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    make_play(&mut s, "inline");
    if let Some(style) = unsaved {
        run(&mut s, "theatre.setStyle", json!({"style": style}));
    }
    link(&s).with_project(|p| {
        let mut limits = p.limits();
        limits.max_text_bytes = 500;
        p.set_limits(limits);
    });
    type_at(&mut s, 1, " UNSAVED");
    assert_eq!(run(&mut s, "project.autosave", json!({}))["scriptBytes"], 0, "the script is too large: only the text is kept");
    drop(s);
    let mut s = reopen(d.path(), &root);
    assert_eq!(run(&mut s, "project.restoreAutosave", json!({}))["exactScript"], false);
    (s, d)
}

#[test]
fn a_text_only_autosave_restore_keeps_the_stored_theatre_style_and_brings_back_an_unsaved_one() {
    let (kept, _d) = text_only_theatre_restore(None);
    assert_eq!(kept.script.settings.theatre, Some(scriptcraft_doc::TheatreStyle::Inline));
    let (unsaved, _e) = text_only_theatre_restore(Some("stacked"));
    assert_eq!(unsaved.script.settings.theatre, Some(scriptcraft_doc::TheatreStyle::Stacked), "the unsaved layout comes back");
    assert_eq!(unsaved.script.settings.page.paper, scriptcraft_doc::Paper::A4);
}

/// Changes one setting of each kind a project used to lose: an element format, page setup, numbering, MORE/CONT'D, revision mode, tracking.
fn customise_settings(s: &mut Session) {
    run(s, "settings.element", json!({"element": "action", "left": 2.0, "right": 7.0, "before": 2}));
    run(s, "page.set", json!({"paper": "a4", "footer": {"center": "{title}"}, "headerFirstPage": true}));
    run(s, "settings.set", json!({"sceneNumbers": true, "moreContd": false, "titlePage": false}));
    run(s, "revision.mode", json!({"on": true, "set": "Pink"}));
    run(s, "track.toggle", json!({"on": true}));
}

fn settings_row_of(s: &Session) -> Value {
    link(s).side_row(crate::project_file::T_DOC_SETTINGS, &link(s).doc_id()).unwrap().expect("the settings row")
}

#[test]
fn a_projects_settings_survive_save_close_and_reopen() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    customise_settings(&mut s);
    run(&mut s, "file.save", json!({}));
    assert!(s.pending.is_none() && !s.dirty);
    let want = s.script.settings.clone();
    run(&mut s, "project.close", json!({}));
    let t = reopen(d.path(), &root);
    assert_eq!(t.script.settings.page, want.page, "page setup");
    assert_eq!(t.script.settings.elements, want.elements, "element formats");
    assert!(t.script.settings.show_scene_numbers && !t.script.settings.more_contd && !t.script.settings.title_page);
    assert!(t.script.settings.revision.tracking && t.script.settings.track.on);
    assert_eq!(t.script.settings, want, "every setting comes back");
    assert!(!t.dirty, "reading the stored settings is not an edit");
}

#[test]
fn the_settings_row_holds_only_what_differs_from_the_defaults() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, _root) = project_from(d.path(), &file);
    run(&mut s, "page.set", json!({"paper": "a4"}));
    run(&mut s, "file.save", json!({}));
    let stored = settings_row_of(&s)["settings"].clone();
    let mut keys: Vec<&str> = stored.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["page", "v"], "{stored}");
    run(&mut s, "settings.element", json!({"element": "dialogue", "left": 2.0}));
    run(&mut s, "file.save", json!({}));
    let elements = settings_row_of(&s)["settings"]["elements"].clone();
    assert_eq!(elements.as_object().unwrap().keys().collect::<Vec<_>>(), ["dialogue"], "one element, not all eight");
}

#[test]
fn a_row_written_before_settings_were_stored_still_loads() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "spell.setLanguage", json!({"lang": "en"}));
    run(&mut s, "file.save", json!({}));
    assert_eq!(settings_row_of(&s), json!({"spellLang": "en"}), "the old row shape is unchanged when nothing else differs");
    run(&mut s, "project.close", json!({}));
    let t = reopen(d.path(), &root);
    assert_eq!(t.script.settings.spell_lang, "en");
    assert_eq!(t.script.settings.page, scriptcraft_doc::Settings::default().page);
}

#[test]
fn undoing_a_settings_change_saves_the_previous_value() {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "page.set", json!({"paper": "a4"}));
    run(&mut s, "settings.element", json!({"element": "action", "left": 2.0}));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "settings.element", json!({"element": "action", "left": 3.0}));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    let t = reopen(d.path(), &root);
    assert_eq!(t.script.settings.elements.get(scriptcraft_doc::Element::Action).left, 2.0, "the undone change is not stored");
    assert_eq!(t.script.settings.page.paper, scriptcraft_doc::Paper::A4);
}

fn text_only_settings_restore(unsaved: bool) -> (Session, tempfile::TempDir) {
    let d = dir();
    let file = write_story(d.path());
    let (mut s, root) = project_from(d.path(), &file);
    run(&mut s, "page.set", json!({"paper": "a4"}));
    run(&mut s, "settings.element", json!({"element": "action", "left": 2.0}));
    run(&mut s, "file.save", json!({}));
    if unsaved {
        run(&mut s, "settings.set", json!({"moreContd": false}));
    }
    link(&s).with_project(|p| {
        let mut limits = p.limits();
        limits.max_text_bytes = 500;
        p.set_limits(limits);
    });
    type_at(&mut s, 1, " UNSAVED");
    assert_eq!(run(&mut s, "project.autosave", json!({}))["scriptBytes"], 0, "the script is too large: only the text is kept");
    drop(s);
    let mut s = reopen(d.path(), &root);
    assert_eq!(run(&mut s, "project.restoreAutosave", json!({}))["exactScript"], false);
    (s, d)
}

#[test]
fn a_text_only_autosave_restore_keeps_the_stored_settings_and_brings_back_unsaved_ones() {
    let (kept, _d) = text_only_settings_restore(false);
    assert_eq!(kept.script.settings.page.paper, scriptcraft_doc::Paper::A4);
    assert_eq!(kept.script.settings.elements.get(scriptcraft_doc::Element::Action).left, 2.0);
    assert!(kept.script.settings.more_contd);
    let (unsaved, _e) = text_only_settings_restore(true);
    assert!(!unsaved.script.settings.more_contd, "the unsaved option comes back");
    assert_eq!(unsaved.script.settings.page.paper, scriptcraft_doc::Paper::A4);
}

#[test]
fn a_project_made_from_a_customised_script_keeps_its_settings_without_a_native_prompt() {
    let d = dir();
    let file = write_story(d.path());
    let mut s = standalone(d.path(), &file);
    customise_settings(&mut s);
    let want = s.script.settings.clone();
    let root = d.path().join("Story.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    run(&mut s, "project.close", json!({}));
    assert_eq!(reopen(d.path(), &root).script.settings, want);
}

#[test]
fn a_reload_after_the_file_changed_on_disk_keeps_the_stored_settings() {
    let d = dir();
    let (mut s, _, _) = diverged_session_after(d.path(), "Written by someone else.\n\nAnd a second block.\n", |s| {
        run(s, "page.set", json!({"paper": "a4"}));
        run(s, "settings.element", json!({"element": "action", "left": 2.0}));
        run(s, "file.save", json!({}));
    });
    let want = s.script.settings.clone();
    run(&mut s, "file.save", json!({"keepDiskFile": true}));
    assert!(s.script.paras[0].text.starts_with("Written by someone else"), "it is the disk text");
    assert_eq!(s.script.settings.page, want.page);
    assert_eq!(s.script.settings.elements, want.elements);
}
