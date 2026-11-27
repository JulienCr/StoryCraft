//! SC-004: block and scene identity through the real `Session::run` (ADR-001, test plan).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::sync::Arc;

use scriptcraft_doc::{BlockId, Element, Para, Pos, Script};
use serde_json::{Value, json};
use storycraft_identity::{Cause, ConflictKind, CounterGen, EventKind, IdGen, Revival, SceneId, scene_exists};

use crate::{CmdError, CommandSpec, Registry, Selection, Session, cmd};

/// Three scenes of five blocks. Block 0 of a scene is its heading; block 1 and 2 are actions.
pub(crate) fn story() -> Script {
    let mut v = Vec::new();
    for (h, a1, a2, c, d) in [
        ("INT. KITCHEN - DAY", "Mara pours the coffee.", "The kettle whistles.", "MARA", "Morning."),
        ("EXT. PIER - DAWN", "Gulls circle the mast.", "A rope creaks.", "SAM", "Not again."),
        ("INT. CAR - NIGHT", "Rain on the glass.", "The engine idles.", "LENA", "Drive."),
    ] {
        v.extend([
            Para::new(Element::SceneHeading, h),
            Para::new(Element::Action, a1),
            Para::new(Element::Action, a2),
            Para::new(Element::Character, c),
            Para::new(Element::Dialogue, d),
        ]);
    }
    Script::from_paras(v).unwrap()
}

fn session() -> Session {
    Session::new(story())
}

pub(crate) fn ids(s: &Script) -> Vec<BlockId> {
    s.paras.iter().map(|p| p.id.expect("every paragraph has an id")).collect()
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn caret(s: &mut Session, para: usize, off: usize) {
    s.sel = Selection::caret(Pos::new(para, off));
}

fn select(s: &mut Session, a: (usize, usize), b: (usize, usize)) {
    s.sel = Selection { anchor: Pos::new(a.0, a.1), focus: Pos::new(b.0, b.1) };
}

fn events(s: &Session) -> Vec<EventKind> {
    s.identity_events().iter().map(|e| e.kind.clone()).collect()
}

fn count_events(s: &Session, from: usize) -> Vec<EventKind> {
    s.identity_events()[from..].iter().map(|e| e.kind.clone()).collect()
}

fn assert_valid(s: &Session) {
    let v = ids(&s.script);
    let set: HashSet<_> = v.iter().collect();
    assert_eq!(set.len(), v.len(), "ids are unique");
    for id in &v {
        assert!(!s.identity.is_retired(*id), "a live id is never retired: {id}");
    }
}

fn text_of(s: &Session, id: BlockId) -> String {
    s.script.paras.iter().find(|p| p.id == Some(id)).map(|p| p.text.clone()).expect("id is live")
}

// ---- open, import, new ----

#[test]
fn ids_are_stamped_once_on_open_and_import_and_never_written_to_fountain() {
    let mut s = session();
    assert_valid(&s);
    assert_eq!(events(&s), [EventKind::Stamped { count: 15 }]);
    run(&mut s, "caret.set", json!({"para": 1, "off": 2}));
    run(&mut s, "text.insert", json!({"text": "x"}));
    assert_eq!(events(&s).len(), 1, "a command stamps nothing: typing logs no event");

    let fountain = run(&mut s, "document.export", json!({"format": "fountain"}));
    let fdx = run(&mut s, "document.export", json!({"format": "fdx"}));
    let uuid = |text: &str| text.split(|c: char| !(c.is_ascii_hexdigit() || c == '-')).any(|w| w.len() == 36 && w.matches('-').count() == 4);
    for (name, v) in [("fountain", &fountain), ("fdx", &fdx)] {
        let bytes = crate::b64::decode(v["data"].as_str().unwrap()).unwrap();
        assert!(!uuid(&String::from_utf8_lossy(&bytes)), "{name} export carries no id");
    }

    let mut t = Session::new(Script::new());
    for (name, key, data) in [("a.fountain", "text", json!("INT. A - DAY\n\nHi.\n\nBYE\nBye.")), ("b.fdx", "data", fdx["data"].clone())] {
        run(&mut t, "file.load", json!({"name": name, key: data}));
        assert_valid(&t);
        assert_eq!(events(&t).len(), 1, "{name}: one stamp at open");
        assert!(matches!(events(&t)[0], EventKind::Stamped { count } if count == t.script.paras.len()), "{name}");
    }
    run(&mut t, "file.sample", json!({}));
    assert_valid(&t);
    run(&mut t, "file.new", json!({}));
    assert_valid(&t);
    assert_eq!(t.script.paras.len(), 1);
}

#[test]
fn opening_a_script_that_carries_ids_keeps_them_and_flags_the_missing_ones() {
    let mut script = story();
    for (i, p) in script.paras.iter_mut().enumerate() {
        p.id = Some(BlockId(100 + i as u128));
    }
    let json = serde_json::to_string(&script).unwrap().replacen("00000000-0000-0000-0000-000000000064", "not-an-id", 1);
    let loaded: Script = serde_json::from_str(&json).expect("a malformed id does not reject the document");
    assert_eq!(loaded.paras.len(), script.paras.len());
    assert_eq!(loaded.paras[0].id, None);
    let mut s = Session::new(Script::new());
    s.replace_script(loaded);
    assert_valid(&s);
    assert_eq!(s.script.paras[1].id, Some(BlockId(101)), "ids that were fine are kept");
    assert!(matches!(&events(&s)[..], [EventKind::MissingIdOnLoad { para: 0, .. }]), "{:?}", events(&s));
    assert_eq!(s.identity.attention().count(), 1);
}

#[test]
fn a_duplicate_id_in_a_loaded_script_is_repaired_and_flagged() {
    let mut script = story();
    script.paras[0].id = Some(BlockId(7));
    script.paras[3].id = Some(BlockId(7));
    let s = Session::new(script);
    assert_valid(&s);
    assert!(events(&s).iter().any(|e| matches!(e, EventKind::Conflict { kind: ConflictKind::DuplicateOnLoad, .. })));
}

#[test]
fn document_inspect_exposes_the_block_id() {
    let mut s = session();
    let v = run(&mut s, "document.inspect", json!({}));
    for (i, p) in v["paragraphs"].as_array().unwrap().iter().enumerate() {
        assert_eq!(p["id"], s.script.paras[i].id.unwrap().to_string());
    }
}

#[test]
fn accessors_find_blocks_and_scenes() {
    let s = session();
    let first = s.script.paras[1].id.unwrap();
    assert_eq!(s.block_id_at(Pos::new(1, 5)), Some(first));
    assert_eq!(s.block_id_at(Pos::new(99, 0)), None);
    assert_eq!(s.resolve(first), Some(Pos::new(1, 0)));
    assert_eq!(s.resolve(BlockId(1)), None);
    let scene2 = SceneId(s.script.paras[5].id.unwrap());
    assert_eq!(s.scene_id_of(7), Some(scene2));
    assert_eq!(s.scene_id_of(5), Some(scene2));
    assert!(scene_exists(&s.script, scene2));
    let m = s.identity_mapping();
    assert_eq!(m.blocks.len(), 15);
    assert_eq!(m.blocks[7].scene_id, Some(scene2));
    assert!(m.blocks[7].fingerprint.as_str().starts_with("v1:"));
}

// ---- typing, split, join ----

#[test]
fn typing_keeps_every_id() {
    let mut s = session();
    let before = ids(&s.script);
    caret(&mut s, 1, 3);
    for ch in ["a", "b", "c"] {
        run(&mut s, "text.insert", json!({"text": ch}));
    }
    run(&mut s, "text.backspace", json!({}));
    select(&mut s, (2, 1), (2, 5));
    run(&mut s, "text.delete", json!({}));
    assert_eq!(ids(&s.script), before);
    assert_eq!(events(&s).len(), 1);
}

#[test]
fn split_in_the_middle_keeps_the_id_on_the_first_half() {
    let mut s = session();
    let before = ids(&s.script);
    caret(&mut s, 1, 4);
    run(&mut s, "text.enter", json!({}));
    let after = ids(&s.script);
    assert_eq!(after[1], before[1], "the head keeps the id");
    assert!(!before.contains(&after[2]), "the tail is a new block");
    assert_eq!(after[3..], before[2..]);
    assert_eq!(text_of(&s, after[2]), " pours the coffee.");
    assert_valid(&s);
}

#[test]
fn split_event_carries_the_byte_offset() {
    let mut s = session();
    let n = s.identity_events().len();
    let from = s.script.paras[1].id.unwrap();
    caret(&mut s, 1, 4);
    run(&mut s, "text.enter", json!({}));
    let tail = s.script.paras[2].id.unwrap();
    assert_eq!(count_events(&s, n), [EventKind::Split { from, head: from, tail, at_byte: 4 }]);
}

#[test]
fn split_at_the_end_leaves_the_id_in_place() {
    let mut s = session();
    let before = ids(&s.script);
    let end = s.script.paras[2].text.len();
    caret(&mut s, 2, end);
    run(&mut s, "text.enter", json!({}));
    let after = ids(&s.script);
    assert_eq!(after[2], before[2]);
    assert!(!before.contains(&after[3]));
    assert!(s.script.paras[3].text.is_empty());
    assert!(matches!(count_events(&s, 1)[..], [EventKind::Split { at_byte, .. }] if at_byte == end));
}

#[test]
fn split_at_the_start_moves_the_id_with_the_text() {
    let mut s = session();
    let before = ids(&s.script);
    caret(&mut s, 1, 0);
    run(&mut s, "text.insert", json!({"text": "\n"}));
    let after = ids(&s.script);
    assert!(s.script.paras[1].text.is_empty());
    assert!(!before.contains(&after[1]), "the empty first half is new");
    assert_eq!(after[2], before[1], "the id stays on its text");
    assert!(matches!(count_events(&s, 1)[..], [EventKind::Split { .. }]), "logged as a cut");
}

#[test]
fn enter_at_the_start_of_a_block_adds_an_empty_block_above() {
    let mut s = session();
    let before = ids(&s.script);
    caret(&mut s, 2, 0);
    run(&mut s, "text.enter", json!({}));
    let after = ids(&s.script);
    assert_eq!(after[3], before[2], "the original text keeps its id");
    assert!(!before.contains(&after[2]));
    assert_valid(&s);
}

#[test]
fn join_keeps_the_first_block_and_tombstones_the_second_as_merged() {
    let mut s = session();
    let before = ids(&s.script);
    let first_len = s.script.paras[1].text.len();
    caret(&mut s, 2, 0);
    run(&mut s, "text.backspace", json!({}));
    let after = ids(&s.script);
    assert_eq!(s.script.paras[1].text, "Mara pours the coffee.The kettle whistles.");
    assert_eq!(after[1], before[1]);
    assert!(!after.contains(&before[2]));
    let t = s.identity.tombstone(before[2]).expect("the absorbed block is retired");
    assert_eq!(t.reason, storycraft_identity::Retirement::MergedInto { into: before[1], at_byte: first_len });
    assert!(
        count_events(&s, 1).contains(&EventKind::Merged { absorbed: before[2], into: before[1], at_byte: first_len }),
        "merge event carries the offset"
    );
    assert_valid(&s);
}

#[test]
fn join_with_empty_first_block_keeps_the_second() {
    let mut s = session();
    let len = s.script.paras[1].text.len();
    select(&mut s, (1, 0), (1, len));
    run(&mut s, "text.delete", json!({}));
    assert!(s.script.paras[1].text.is_empty());
    let before = ids(&s.script);
    caret(&mut s, 2, 0);
    run(&mut s, "text.backspace", json!({}));
    let after = ids(&s.script);
    assert_eq!(s.script.paras.len(), 14);
    assert_eq!(s.script.paras[1].text, "The kettle whistles.");
    assert_eq!(after[1], before[2], "the survivor is the block whose text survives");
    assert!(s.identity.is_retired(before[1]));
    assert_valid(&s);
}

#[test]
fn delete_range_heading_to_heading_follows_surviving_text() {
    let mut s = session();
    let before = ids(&s.script);
    select(&mut s, (0, 0), (5, 0));
    run(&mut s, "text.delete", json!({}));
    let after = ids(&s.script);
    assert_eq!(s.script.paras[0].text, "EXT. PIER - DAWN");
    assert_eq!(after[0], before[5], "the second heading's id follows its text");
    for gone in &before[..5] {
        assert!(s.identity.is_retired(*gone), "{gone}");
    }
    assert!(!s.identity.attention().any(|e| matches!(e.kind, EventKind::Conflict { .. })), "no exchange is flagged");
    assert_valid(&s);
}

// ---- moves, clipboard, deletion ----

fn text_by_id(s: &Session) -> std::collections::HashMap<BlockId, String> {
    s.script.paras.iter().map(|p| (p.id.unwrap(), p.text.clone())).collect()
}

#[test]
fn move_scene_keeps_all_ids_and_content_alone_follows_it() {
    let mut s = session();
    let before = ids(&s.script);
    let texts = text_by_id(&s);
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));
    let after = ids(&s.script);
    assert_eq!(after[..10], before[5..], "scenes 1 and 2 move up with their ids");
    assert_eq!(after[10..], before[..5]);
    assert_eq!(text_by_id(&s), texts, "no id changed text");
    assert_eq!(events(&s).len(), 1, "no event: nothing was created or retired");
}

#[test]
fn move_scene_keeps_ids_when_two_scenes_have_identical_content() {
    let mut paras = story().paras;
    let twin: Vec<Para> = paras[..5].to_vec();
    paras.splice(5..5, twin);
    let mut s = Session::new(Script::from_paras(paras).unwrap());
    let before = ids(&s.script);
    run(&mut s, "scene.move", json!({"from": 0, "to": 3}));
    let after = ids(&s.script);
    let expected: Vec<BlockId> = [&before[5..10], &before[10..15], &before[15..20], &before[0..5]].concat();
    assert_eq!(after, expected, "the permutation follows the ids, not the text");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ids(&s.script), before);
}

#[test]
fn moving_a_scene_past_its_identical_twin_carries_the_ids_and_is_undoable() {
    let mut paras = story().paras;
    let twin: Vec<Para> = paras[..5].to_vec();
    paras.splice(5..5, twin);
    let mut s = Session::new(Script::from_paras(paras).unwrap());
    let before = ids(&s.script);
    run(&mut s, "scene.move", json!({"from": 0, "to": 1}));
    let expected: Vec<BlockId> = [&before[5..10], &before[0..5], &before[10..]].concat();
    assert_eq!(ids(&s.script), expected, "the moved scene's ids follow it even though the text is the same");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ids(&s.script), before, "the move is one undo step");
}

#[test]
fn outline_moves_keep_ids() {
    let mut s = session();
    let before = ids(&s.script);
    let sorted = |v: &[BlockId]| {
        let mut v = v.to_vec();
        v.sort();
        v
    };
    run(&mut s, "outline.move", json!({"from": 0, "to": 2}));
    assert_eq!(sorted(&ids(&s.script)), sorted(&before));
    assert_eq!(events(&s).len(), 1);
}

fn copy_scene(s: &mut Session, scene: usize) -> Value {
    let (a, b) = (scene * 5, scene * 5 + 4);
    let end = s.script.paras[b].text.len();
    select(s, (a, 0), (b, end));
    run(s, "edit.copy", json!({}))
}

#[test]
fn copy_paste_of_a_scene_gets_new_ids_even_before_the_original() {
    for target in [0usize, 5, 15] {
        let mut s = session();
        let before = ids(&s.script);
        let clip = copy_scene(&mut s, 1);
        caret(&mut s, target, 0);
        run(&mut s, "edit.paste", json!({"text": clip["text"]}));
        assert_valid(&s);
        let after = ids(&s.script);
        let mut texts = text_by_id(&s);
        texts.retain(|id, _| before.contains(id));
        assert_eq!(texts.len(), 15);
        let originals: Vec<BlockId> = after.iter().copied().filter(|i| before.contains(i)).collect();
        assert_eq!(originals.len(), 15, "every original keeps its id once (target {target})");
        let copies: Vec<&BlockId> = after.iter().filter(|i| !before.contains(i)).collect();
        assert!(copies.len() >= 5, "the copy has its own ids (target {target})");
        for (i, id) in before.iter().enumerate() {
            assert_eq!(text_of(&s, *id), story().paras[i].text, "an original keeps its text");
        }
    }
}

#[test]
fn cut_and_paste_is_a_move_that_revives_the_same_ids() {
    let mut s = session();
    let before = ids(&s.script);
    let clip = copy_scene(&mut s, 1);
    run(&mut s, "edit.cut", json!({}));
    assert!(s.identity.is_retired(before[6]), "the cut body is retired");
    let n = s.identity_events().len();
    caret(&mut s, 5, 0);
    run(&mut s, "edit.paste", json!({"text": clip["text"]}));
    assert_valid(&s);
    for id in &before[5..10] {
        assert!(s.script.paras.iter().any(|p| p.id == Some(*id)), "{id} is back");
    }
    assert!(count_events(&s, n).iter().any(|e| matches!(e, EventKind::Revived { id, how: Revival::Fingerprint } if *id == before[6])));
}

/// Cutting a scene leaves its heading as an empty shell; pasting the scene elsewhere moves the
/// ids with the text, so the SceneId follows and the shell gets a fresh id.
#[test]
fn cut_and_paste_elsewhere_keeps_the_scene_id() {
    let mut s = session();
    let before = ids(&s.script);
    let scene = SceneId(before[0]);
    let clip = copy_scene(&mut s, 0);
    run(&mut s, "edit.cut", json!({}));
    assert!(s.script.paras[0].text.is_empty(), "the cut leaves an empty heading shell");
    let end = s.script.paras.len() - 1;
    let len = s.script.paras[end].text.len();
    caret(&mut s, end, len);
    run(&mut s, "edit.paste", json!({"text": clip["text"]}));
    assert_valid(&s);
    let after = ids(&s.script);
    let shell = after[0];
    assert!(!before.contains(&shell), "the emptied shell is given a fresh id");
    assert_eq!(after[1..], [&before[5..], &before[..5]].concat(), "every id moved with its text, the heading's included");
    assert!(scene_exists(&s.script, scene), "the scene id survived the move");
    assert_eq!(s.scene_id_of(s.script.paras.len() - 1), Some(scene), "the moved scene is the last one");
    assert_eq!(text_of(&s, before[0]), "INT. KITCHEN - DAY");
}

/// A session where block 2 was deleted (joined away by a heading-less range delete).
fn kettle_deleted() -> (Session, Vec<BlockId>) {
    let mut s = session();
    let before = ids(&s.script);
    select(&mut s, (2, 0), (3, 0));
    run(&mut s, "text.delete", json!({}));
    assert!(s.identity.is_retired(before[2]));
    assert_eq!(s.script.paras[2].id, Some(before[3]));
    (s, before)
}

/// A retired id comes back only where the block was: same text elsewhere is new content.
#[test]
fn same_text_in_another_neighbourhood_does_not_revive_the_retired_id() {
    let text = "The kettle whistles.

Tail.";
    let (mut elsewhere, before) = kettle_deleted();
    caret(&mut elsewhere, 9, 0);
    run(&mut elsewhere, "edit.paste", json!({"text": text}));
    assert_valid(&elsewhere);
    let kettle = elsewhere.script.paras.iter().find(|p| p.text == "The kettle whistles.").and_then(|p| p.id).unwrap();
    assert_ne!(kettle, before[2], "same text in another neighbourhood gets a new id");
    assert!(elsewhere.identity.is_retired(before[2]), "the retired id stays retired");

    let (mut home, before) = kettle_deleted();
    caret(&mut home, 2, 0);
    run(&mut home, "edit.paste", json!({"text": text}));
    assert_valid(&home);
    assert_eq!(home.script.paras[2].id, Some(before[2]), "between the same neighbours it is the same block again");
    assert!(events(&home).contains(&EventKind::Revived { id: before[2], how: Revival::Fingerprint }));
}

#[test]
fn a_partial_cut_and_paste_never_duplicates_an_id() {
    let mut s = session();
    select(&mut s, (1, 5), (3, 2));
    let clip = run(&mut s, "edit.cut", json!({}));
    caret(&mut s, 8, 0);
    run(&mut s, "edit.paste", json!({"text": clip["text"]}));
    assert_valid(&s);
}

#[test]
fn a_clipboard_from_another_document_never_brings_its_ids() {
    let mut s = session();
    let clip = copy_scene(&mut s, 1);
    let foreign: HashSet<BlockId> = s.script.paras[5..10].iter().map(|p| p.id.unwrap()).collect();
    s.replace_script(story());
    let mine: HashSet<BlockId> = s.script.paras.iter().map(|p| p.id.unwrap()).collect();
    assert!(foreign.is_disjoint(&mine));
    caret(&mut s, 0, 0);
    run(&mut s, "edit.paste", json!({"text": clip["text"]}));
    assert_valid(&s);
    assert!(s.script.paras.iter().all(|p| !foreign.contains(&p.id.unwrap())), "no foreign id entered the document");
    assert!(s.script.paras.len() > 15);
}

#[test]
fn a_foreign_id_inside_a_command_is_refused_and_flagged() {
    let mut s = session();
    let n = s.identity_events().len();
    let mut p = Para::new(Element::Action, "Smuggled.");
    p.id = Some(BlockId(0xdead));
    s.clip = Some(("Smuggled.\n\nMore.".into(), vec![p, Para::new(Element::Action, "More.")]));
    caret(&mut s, 1, 0);
    run(&mut s, "edit.paste", json!({"text": "Smuggled.\n\nMore."}));
    assert!(s.script.paras.iter().all(|p| p.id != Some(BlockId(0xdead))));
    assert!(count_events(&s, n).iter().any(|e| matches!(e, EventKind::Foreign { refused, .. } if *refused == BlockId(0xdead))));
}

#[test]
fn deleting_a_scene_tombstones_it_and_its_ids_are_never_reused() {
    let mut s = session();
    let before = ids(&s.script);
    select(&mut s, (5, 0), (10, 0));
    run(&mut s, "text.delete", json!({}));
    assert_eq!(s.script.paras.len(), 10);
    for gone in &before[5..10] {
        assert!(s.identity.is_retired(*gone));
    }
    assert!(!scene_exists(&s.script, SceneId(before[5])), "the scene no longer exists");
    for i in 0..30 {
        caret(&mut s, 1, 0);
        run(&mut s, "text.insert", json!({"text": "\n"}));
        assert!(i == 0 || s.script.paras.len() > 10);
    }
    let live: HashSet<_> = ids(&s.script).into_iter().collect();
    for gone in &before[5..10] {
        assert!(!live.contains(gone), "a retired id is never given to new content");
    }
}

// ---- undo, redo ----

#[test]
fn undo_and_redo_restore_exact_ids_without_minting() {
    let mut s = session();
    let start = ids(&s.script);
    let mut trail = vec![start.clone()];
    caret(&mut s, 1, 4);
    run(&mut s, "text.enter", json!({}));
    trail.push(ids(&s.script));
    caret(&mut s, 3, 0);
    run(&mut s, "text.backspace", json!({}));
    trail.push(ids(&s.script));
    run(&mut s, "scene.move", json!({"from": 0, "to": 2}));
    trail.push(ids(&s.script));
    select(&mut s, (0, 0), (5, 0));
    run(&mut s, "text.delete", json!({}));
    trail.push(ids(&s.script));
    let minted = s.identity_events().len();
    for want in trail.iter().rev().skip(1) {
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(&ids(&s.script), want);
        assert_valid(&s);
    }
    for want in trail.iter().skip(1) {
        run(&mut s, "edit.redo", json!({}));
        assert_eq!(&ids(&s.script), want);
        assert_valid(&s);
    }
    let after = count_events(&s, minted);
    assert!(!after.iter().any(|e| matches!(e, EventKind::Created { .. } | EventKind::Foreign { .. } | EventKind::Duplicate { .. })), "{after:?}");
    assert!(after.iter().any(|e| matches!(e, EventKind::Revived { how: Revival::History, .. })));
}

#[test]
fn coalesced_typing_and_the_undo_limit_keep_ids_exact() {
    let mut s = session();
    let start = ids(&s.script);
    caret(&mut s, 1, 0);
    for _ in 0..600 {
        run(&mut s, "text.enter", json!({}));
        caret(&mut s, 1, 0);
    }
    let end = ids(&s.script);
    let mut n = 0;
    while s.can_undo() {
        run(&mut s, "edit.undo", json!({}));
        n += 1;
    }
    assert_eq!(n, 500, "the undo limit");
    assert_valid(&s);
    while s.can_redo() {
        run(&mut s, "edit.redo", json!({}));
    }
    assert_eq!(ids(&s.script), end);
    assert_ne!(start, end);
}

#[test]
fn dictation_is_one_undo_step_with_exact_ids() {
    let mut s = session();
    let start = ids(&s.script);
    caret(&mut s, 2, 3);
    run(&mut s, "dictation.insert", json!({"text": "She runs new line he waits period"}));
    assert_valid(&s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ids(&s.script), start);
}

// ---- headings and scenes ----

#[test]
fn demoting_and_promoting_a_heading_keeps_the_block_and_revives_the_scene() {
    let mut s = session();
    let before = ids(&s.script);
    let scene = SceneId(before[5]);
    caret(&mut s, 5, 0);
    run(&mut s, "element.action", json!({}));
    assert_eq!(ids(&s.script), before, "the block keeps its id");
    assert!(!scene_exists(&s.script, scene), "the scene ceased to exist");
    assert_eq!(s.scene_id_of(6), Some(SceneId(before[0])), "its blocks join the previous scene");
    run(&mut s, "element.sceneHeading", json!({}));
    assert!(scene_exists(&s.script, scene), "the same scene id is back");
    caret(&mut s, 7, 0);
    run(&mut s, "element.sceneHeading", json!({}));
    assert_eq!(s.scene_id_of(7), Some(SceneId(before[7])), "a scene is born with the id of its block");
    assert_eq!(events(&s).len(), 1, "no mint, no retirement");
}

#[test]
fn merging_a_heading_into_the_previous_block_dissolves_its_scene() {
    let mut s = session();
    let before = ids(&s.script);
    let scene = SceneId(before[5]);
    caret(&mut s, 5, 0);
    run(&mut s, "text.backspace", json!({}));
    assert!(!scene_exists(&s.script, scene));
    assert_eq!(s.scene_id_of(4), Some(SceneId(before[0])));
    assert!(s.identity.is_retired(before[5]));
    assert_valid(&s);
}

#[test]
fn renumbering_scenes_never_changes_scene_ids() {
    let mut s = session();
    let before = ids(&s.script);
    run(&mut s, "scene.numberAll", json!({}));
    assert_eq!(ids(&s.script), before);
    run(&mut s, "scene.setNumber", json!({"index": 1, "number": "12A"}));
    assert_eq!(ids(&s.script), before);
    run(&mut s, "scene.clearNumbers", json!({}));
    assert_eq!(ids(&s.script), before);
    assert_eq!(events(&s).len(), 1);
}

// ---- commands that replace or recreate paragraphs ----

#[test]
fn replacing_the_whole_script_inside_a_command_falls_back_to_the_content_matcher() {
    let mut s = session();
    let before = ids(&s.script);
    let mut text = run(&mut s, "document.fountain", json!({}))["text"].as_str().unwrap().to_string();
    text = text.replace("The kettle whistles.", "The kettle screams.");
    run(&mut s, "document.setFountain", json!({"text": text}));
    assert_valid(&s);
    let after = ids(&s.script);
    let kept: usize = after.iter().filter(|i| before.contains(i)).count();
    assert!(kept >= 12, "unchanged blocks keep their ids ({kept} of 15)");
    for (i, p) in s.script.paras.iter().enumerate() {
        if let Some(j) = before.iter().position(|b| Some(*b) == p.id) {
            assert_eq!(p.text, story().paras[j].text, "an id never moves to other content (para {i})");
        }
    }
    assert!(!before.contains(&after[2]) || s.script.paras[2].text == "Mara pours the coffee.");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ids(&s.script), before);
}

#[test]
fn set_fdx_keeps_the_ids_of_unchanged_blocks() {
    let mut s = session();
    let before = ids(&s.script);
    let xml = run(&mut s, "document.fdx", json!({}))["xml"].as_str().unwrap().to_string();
    run(&mut s, "document.setFdx", json!({"xml": xml}));
    assert_valid(&s);
    assert_eq!(ids(&s.script), before, "same content: same ids");
}

#[test]
fn a_failing_command_changes_nothing_ids_included() {
    let mut s = session();
    let before = s.script.clone();
    let events_before = events(&s);
    let reg = Registry::new(vec![CommandSpec::new("test.splitThenFail", "x", "x", |s, _| {
        s.script.split(Pos::new(1, 3), Element::Action).unwrap();
        s.script.paras[0].id = None;
        Err(CmdError::Failed("boom".into()))
    })]);
    s.registry = Arc::new(reg);
    assert!(s.run("test.splitThenFail", &json!({})).is_err());
    assert_eq!(s.script, before, "script and ids are as they were");
    assert_eq!(events(&s), events_before);
    assert!(!s.can_undo());
}

#[test]
fn a_command_that_panics_changes_nothing_ids_included() {
    let mut s = session();
    let before = s.script.clone();
    s.registry = Arc::new(Registry::new(vec![CommandSpec::new("test.panic", "x", "x", |s, _| {
        s.script.paras.remove(2);
        panic!("boom")
    })]));
    let logged = events(&s);
    assert!(s.run("test.panic", &json!({})).is_err());
    assert_eq!(s.script, before);
    assert_eq!(events(&s), logged);
    assert!(!s.can_undo());
}

#[test]
fn track_change_reject_revives_the_same_ids() {
    let mut s = session();
    s.author = "Ana".into();
    let before = ids(&s.script);
    run(&mut s, "track.toggle", json!({"on": true}));
    let end = s.script.paras[2].text.len();
    select(&mut s, (1, 0), (2, end));
    run(&mut s, "text.delete", json!({}));
    assert!(s.identity.is_retired(before[2]), "the deleted block is retired while the deletion is tracked");
    run(&mut s, "track.rejectAll", json!({}));
    assert_eq!(s.script.paras.len(), 15);
    let after = ids(&s.script);
    assert_eq!(after, before, "rejecting the deletion brings the same ids back");
    assert!(events(&s).iter().any(|e| matches!(e, EventKind::Revived { id, how: Revival::Fingerprint } if *id == before[2])));
    assert!(!s.identity.is_retired(before[2]));
}

#[test]
fn rejecting_a_tracked_join_revives_the_absorbed_block() {
    let mut s = session();
    s.author = "Ana".into();
    let before = ids(&s.script);
    run(&mut s, "track.toggle", json!({"on": true}));
    caret(&mut s, 2, 0);
    run(&mut s, "text.backspace", json!({}));
    run(&mut s, "track.rejectAll", json!({}));
    assert_eq!(ids(&s.script), before);
}

// ---- ambiguity and history ----

/// The catalogue plus a test-only command that clones the caret's paragraph right after itself,
/// as an unmanaged clone path would.
pub(crate) fn clone_registry() -> Arc<Registry> {
    let mut specs = cmd::registry().all().to_vec();
    specs.push(CommandSpec::new("test.cloneBlock", "x", "x", |s, _| {
        let i = s.sel.focus.para.min(s.script.paras.len() - 1);
        let p = s.script.paras[i].clone();
        s.script.paras.insert(i + 1, p);
        Ok(json!({}))
    }));
    Arc::new(Registry::new(specs))
}

#[test]
fn an_uninstrumented_clone_path_is_resolved_by_context_or_flagged() {
    let mut s = session();
    s.registry = clone_registry();
    let before = ids(&s.script);
    let n = s.identity_events().len();
    caret(&mut s, 1, 0);
    run(&mut s, "test.cloneBlock", json!({}));
    assert_valid(&s);
    let after = ids(&s.script);
    assert_ne!(after[1], after[2]);
    let ev = count_events(&s, n);
    assert!(
        ev.iter().any(|e| matches!(e, EventKind::Ambiguous { old: Some(o), .. } if *o == before[1])),
        "adjacent identical copies cannot be told apart: {ev:?}"
    );
    assert!(s.identity.is_retired(before[1]), "the original id is retained as a tombstone");
    assert!(!after.contains(&before[1]));
}

#[test]
fn an_uninstrumented_text_swap_between_blocks_that_keep_their_ids_is_flagged() {
    for (a, b) in [(1, 2), (1, 11)] {
        let mut s = session();
        let mut specs = cmd::registry().all().to_vec();
        specs.push(CommandSpec::new("test.swapText", "x", "x", |s, v| {
            let (a, b) = (v["a"].as_u64().unwrap_or(0) as usize, v["b"].as_u64().unwrap_or(0) as usize);
            let t = std::mem::take(&mut s.script.paras[a].text);
            s.script.paras[a].text = std::mem::replace(&mut s.script.paras[b].text, t);
            Ok(json!({}))
        }));
        s.registry = Arc::new(Registry::new(specs));
        let before = ids(&s.script);
        run(&mut s, "test.swapText", json!({"a": a, "b": b}));
        assert_eq!(ids(&s.script), before, "nothing is rewritten");
        let ev = events(&s);
        let flagged = |x, y| ev.contains(&EventKind::Conflict { id: before[x], other: Some(before[y]), kind: ConflictKind::Exchange });
        assert!(flagged(a, b) && flagged(b, a), "({a}, {b}): {ev:?}");
    }
}

#[test]
fn a_clone_with_different_content_keeps_the_id_on_the_original_position() {
    let mut s = session();
    let mut specs = cmd::registry().all().to_vec();
    specs.push(CommandSpec::new("test.cloneFar", "x", "x", |s, _| {
        let mut p = s.script.paras[1].clone();
        p.text.push('!');
        s.script.paras.insert(9, p);
        Ok(json!({}))
    }));
    s.registry = Arc::new(Registry::new(specs));
    let before = ids(&s.script);
    run(&mut s, "test.cloneFar", json!({}));
    assert_valid(&s);
    assert_eq!(s.script.paras[1].id, Some(before[1]), "the occurrence at the old position keeps the id");
    assert!(!before.contains(&s.script.paras[9].id.unwrap()));
}

#[test]
fn undoing_an_ambiguous_clone_restores_the_original_ids() {
    let mut s = session();
    s.registry = clone_registry();
    let before = ids(&s.script);
    caret(&mut s, 1, 0);
    run(&mut s, "test.cloneBlock", json!({}));
    let cloned = ids(&s.script);
    assert!(!cloned.contains(&before[1]), "ambiguity: neither copy keeps the id");
    let n = s.identity_events().len();
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ids(&s.script), before, "the exact original ids are back");
    let ev = count_events(&s, n);
    assert!(ev.contains(&EventKind::Revived { id: before[1], how: Revival::History }), "{ev:?}");
    assert!(!ev.iter().any(|e| matches!(e, EventKind::Foreign { .. } | EventKind::Created { .. })), "restoration is trusted, never foreign: {ev:?}");
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(ids(&s.script), cloned, "redo restores the ids of the clone");
    assert_valid(&s);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ids(&s.script), before);
}

#[test]
fn a_script_edited_outside_a_command_is_stamped_late_and_flagged() {
    let mut s = session();
    s.script.paras.push(Para::new(Element::Action, "Pushed from outside."));
    caret(&mut s, 1, 1);
    run(&mut s, "text.insert", json!({"text": "x"}));
    assert_valid(&s);
    assert!(events(&s).iter().any(|e| matches!(e, EventKind::LateStamp { count: 1 })));
    let after = ids(&s.script);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.script.paras.len(), 16);
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(ids(&s.script), after);
}

#[test]
fn a_no_op_command_keeps_the_ids_and_adds_no_undo_step() {
    let mut s = session();
    let before = ids(&s.script);
    run(&mut s, "scene.numberAll", json!({}));
    run(&mut s, "scene.clearNumbers", json!({}));
    let _ = s.run("edit.replace", &json!({"find": "zzzzzz", "replace": "y"}));
    assert_eq!(ids(&s.script), before);
}

// ---- collaboration entry point ----

#[test]
fn apply_remote_keeps_ids_and_rebases_undo_snapshots_with_ids() {
    let mut s = session();
    let before = ids(&s.script);
    caret(&mut s, 1, 0);
    run(&mut s, "text.insert", json!({"text": "A"}));
    let mut remote = s.script.clone();
    remote.paras[4].text.push('!');
    s.apply_remote(remote);
    assert_eq!(ids(&s.script), before);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ids(&s.script), before);
    assert!(s.script.paras[4].text.ends_with('!'), "the remote edit survives my undo");
}

#[test]
fn apply_remote_adopts_ids_from_the_host_and_completes_the_ones_it_lacks() {
    let mut s = session();
    let mut remote = s.script.clone();
    let host_id = BlockId(0xbeef);
    let mut extra = Para::new(Element::Action, "Added by the host.");
    extra.id = Some(host_id);
    remote.paras.insert(3, extra);
    remote.paras.insert(5, Para::new(Element::Action, "No id from this peer."));
    s.apply_remote(remote);
    assert_valid(&s);
    assert_eq!(s.script.paras[3].id, Some(host_id), "an id from the host is adopted");
    assert!(events(&s).iter().any(|e| matches!(e, EventKind::Adopted { id } if *id == host_id)));
    assert!(events(&s).iter().any(|e| matches!(e, EventKind::MissingIdOnLoad { .. })));
}

#[test]
fn apply_remote_trusts_the_host_when_it_restores_a_retired_id_with_other_text() {
    let mut s = session();
    let original = s.script.clone();
    let before = ids(&s.script);
    caret(&mut s, 2, 3);
    run(&mut s, "text.insert", json!({"text": "X"}));
    select(&mut s, (2, 0), (3, 0));
    run(&mut s, "text.delete", json!({}));
    assert!(s.identity.is_retired(before[2]));
    let mut remote = s.script.clone();
    remote.paras.insert(2, original.paras[2].clone());
    s.apply_remote(remote);
    assert_valid(&s);
    assert_eq!(s.script.paras[2].id, Some(before[2]), "the host's id survives its own undo");
    assert_eq!(s.script.paras[2].text, original.paras[2].text);
    let ev = events(&s);
    assert!(ev.contains(&EventKind::Revived { id: before[2], how: Revival::Remote }), "{ev:?}");
    assert!(!ev.iter().any(|e| matches!(e, EventKind::Conflict { .. })), "{ev:?}");
}

#[test]
fn fallback_generators_started_one_after_another_never_share_an_id() {
    let mut gens: Vec<CounterGen> = (0..8).map(|_| CounterGen::default()).collect();
    let mut seen = HashSet::new();
    for _ in 0..50 {
        for g in &mut gens {
            assert!(seen.insert(g.next_id()), "two generators minted the same id");
        }
    }
}

#[test]
fn an_id_less_peer_does_not_strip_ids_from_unchanged_blocks() {
    let mut s = session();
    let before = ids(&s.script);
    let mut remote = s.script.clone();
    for p in &mut remote.paras {
        p.id = None;
    }
    s.apply_remote(remote);
    assert_eq!(ids(&s.script), before, "unchanged non-empty blocks are matched by content and position");
}

#[test]
fn history_cause_is_trusted() {
    let mut s = session();
    let mut old = s.script.clone();
    let mut new = old.clone();
    new.paras[2].id = Some(BlockId(0xabc));
    s.identity.complete(&mut old, &mut new, Cause::History);
    assert_eq!(new.paras[2].id, Some(BlockId(0xabc)), "an id restored from history is adopted, never refused");
}

/// ADR-004 will complete once over a whole undo group: the pair may span several commands.
#[test]
fn one_completion_over_several_commands_at_once_stays_consistent() {
    let mut s = session();
    let mut old = s.script.clone();
    let before = ids(&old);
    let mut new = old.clone();
    new.split(Pos::new(1, 4), Element::Action).unwrap();
    new.delete_range(Pos::new(6, 0), Pos::new(9, 2));
    new.move_scene(0, 2).unwrap();
    new.paras.insert(3, Para::new(Element::Action, "Pasted raw."));
    s.identity.complete(&mut old, &mut new, Cause::Command);
    let after = ids(&new);
    let unique: HashSet<_> = after.iter().collect();
    assert_eq!(unique.len(), after.len());
    for gone in before.iter().filter(|b| !after.contains(b)) {
        assert!(s.identity.is_retired(*gone), "{gone}");
    }
    assert!(after.iter().all(|a| !s.identity.is_retired(*a)));
    assert!(s.identity.attention().next().is_none(), "{:?}", events(&s));
}
