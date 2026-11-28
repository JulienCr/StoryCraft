//! A project saved before verse existed holds the fingerprint and signature of each speech with its
//! lines joined by spaces. Opening it with hard line breaks in the text must change nothing for it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use scriptcraft_doc::{BlockId, Element, Script};
use serde_json::{Value, json};
use storycraft_identity::Fingerprint;
use storycraft_project::{BlockRow, IdentityRows, OpenOptions, Project, SaveOptions, SaveRequest};

use crate::Session;
use crate::project_file::stamp_ids;

/// Six scenes where the same speech is said in each (a refrain); `speech` is the text after the cue.
fn piece(speech: &str) -> String {
    (1..=6).map(|i| format!("INT. SCENE {i} - NUIT\n\nCLARA\n{speech}\n\nARMAND\nSoit.\n")).collect::<Vec<_>>().join("\n")
}

const ONE_LINE_SPEECH: &str = "Premier vers, second vers.";
const VERSE_SPEECH: &str = "Premier vers,\nsecond vers.";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn ids(s: &Script) -> Vec<BlockId> {
    s.paras.iter().map(|p| p.id.expect("every paragraph has an id")).collect()
}

fn session(dir: &Path) -> Session {
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(dir.join("data"));
    s
}

/// A project as the parent saved it: the rows hold the joined text while the file keeps the verse lines.
fn old_project(dir: &Path, joined: &str, verse: &str) -> (PathBuf, String, Vec<BlockId>) {
    let file = dir.join("piece.fountain");
    std::fs::write(&file, piece(joined)).unwrap();
    let mut s = session(dir);
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    let root = dir.join("Piece.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    let doc = s.project.clone().unwrap().doc_id();
    let want = ids(&s.script);
    run(&mut s, "project.close", json!({}));
    drop(s);
    let mut p = Project::open(&root, &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    let state = p.doc_state(&doc).unwrap();
    let rows = IdentityRows { blocks: state.rows.clone(), ..Default::default() };
    p.save(&doc, state.revision, &SaveRequest::new(piece(verse).into_bytes(), rows), &SaveOptions::default()).unwrap();
    (root, doc, want)
}

#[test]
fn stored_fingerprints_of_joined_lines_still_match_the_speech_with_breaks() {
    let mut script = scriptcraft_fountain::parse(&piece(VERSE_SPEECH));
    let speech = script.paras.iter().position(|p| p.element == Element::Dialogue).unwrap();
    assert!(script.paras[speech].text.contains('\n'));
    let old = scriptcraft_fountain::parse(&piece(ONE_LINE_SPEECH));
    assert!(!old.paras[speech].text.contains('\n'));
    // What the parent stored: the fingerprint of the text with its lines joined by spaces.
    let rows: Vec<BlockRow> = old
        .paras
        .iter()
        .enumerate()
        .map(|(i, p)| BlockRow {
            block_id: BlockId(i as u128 + 1).to_string(),
            fingerprint: Fingerprint::of(&p.text).as_str().to_string(),
            scene_id: None,
            signature: None,
        })
        .collect();
    let stamp = stamp_ids(&mut script, &rows);
    assert_eq!((stamp.kept, stamp.fresh, stamp.unmatched), (rows.len(), 0, 0), "the speech kept its stored id");
}

/// Open a project saved before verse and check nothing about it moves.
fn opens_untouched(joined: &str, verse: &str) {
    let d = tempfile::tempdir().unwrap();
    let (root, doc, want) = old_project(d.path(), joined, verse);
    let mut s = session(d.path());
    let opened = run(&mut s, "file.open", json!({"path": root.to_str().unwrap()}));
    let speech = s.script.paras.iter().position(|p| p.element == Element::Dialogue).unwrap();
    assert_eq!(s.script.paras[speech].text, verse, "the file is read with its hard line break");
    assert_eq!(ids(&s.script), want, "every block kept its id");
    assert_eq!((opened["idsKept"].as_u64(), opened["idsFresh"].as_u64()), (Some(want.len() as u64), Some(0)));
    let link = s.project.clone().unwrap();
    let notes = link.take_notes();
    assert!(!notes.iter().any(|n| n.contains("changed outside")), "{notes:?}");
    assert!(link.autosave_offer().is_none());
    let review = s.identity_review();
    for k in ["pending", "links", "others", "dangling"] {
        assert_eq!(review["counts"][k], 0, "{k}: {review}");
    }
    assert!(!s.dirty);
    run(&mut s, "file.save", json!({}));
    let p = Project::open(&root, &OpenOptions { read_only: true, ..Default::default() }).unwrap();
    assert!(p.ambiguities(&doc).unwrap().is_empty());
    let saved: Vec<String> = p.doc_state(&doc).unwrap().rows.iter().map(|r| r.block_id.clone()).collect();
    assert_eq!(saved, want.iter().map(ToString::to_string).collect::<Vec<_>>());
}

#[test]
fn a_project_saved_with_joined_lines_opens_with_the_same_ids_and_no_review() {
    opens_untouched(ONE_LINE_SPEECH, VERSE_SPEECH);
}

#[test]
fn a_refrain_too_short_to_compare_by_similarity_keeps_its_ids_too() {
    opens_untouched("A B", "A\nB");
}

/// An outside edit puts a paragraph at the top, so the saved blocks are reconciled by their signatures
/// and the six `A B` speeches, equal by key, are told apart by position only if the keys still match.
#[test]
fn an_outside_edit_above_six_short_refrains_keeps_every_id_and_asks_nothing() {
    let d = tempfile::tempdir().unwrap();
    let (root, doc, want) = old_project(d.path(), "A B", "A\nB");
    let file = root.join("scripts/piece.fountain");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("Prologue.\n\n{text}")).unwrap();
    let mut s = session(d.path());
    let opened = run(&mut s, "file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true}));
    assert_eq!(s.script.paras.len(), want.len() + 1);
    assert_eq!(ids(&s.script)[1..], want[..], "every saved block kept its id, shifted by the new paragraph");
    assert_eq!((opened["idsKept"].as_u64(), opened["idsFresh"].as_u64()), (Some(want.len() as u64), Some(1)));
    let review = s.identity_review();
    for k in ["pending", "links", "others", "dangling"] {
        assert_eq!(review["counts"][k], 0, "{k}: {review}");
    }
    let p = Project::open(&root, &OpenOptions { read_only: true, ..Default::default() }).unwrap();
    assert!(p.ambiguities(&doc).unwrap().is_empty());
}

#[test]
fn an_autosave_written_with_joined_lines_is_not_offered_for_the_same_text_with_breaks() {
    let d = tempfile::tempdir().unwrap();
    let (root, doc, _want) = old_project(d.path(), ONE_LINE_SPEECH, VERSE_SPEECH);
    let mut joined = scriptcraft_fountain::parse(&piece(ONE_LINE_SPEECH));
    joined.paras.iter_mut().for_each(|p| p.id = None);
    let extra = crate::project_file::encode_payload(&joined).unwrap();
    let mut project = Project::open(&root, &OpenOptions::default()).unwrap();
    project.recover().unwrap();
    project.set_autosave_dir(d.path().join("data"));
    let req = SaveRequest::new(piece(VERSE_SPEECH).into_bytes(), IdentityRows::default());
    project.write_autosave_with(&doc, &req, &extra).unwrap();
    drop(project);
    let mut s = session(d.path());
    run(&mut s, "file.open", json!({"path": root.to_str().unwrap()}));
    assert!(s.project.clone().unwrap().autosave_offer().is_none(), "the autosave holds nothing the file does not");
}
