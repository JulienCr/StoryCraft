//! SC-004a compatibility gate, document layer: conditions 1 (JSON), 4 (normalize, revision marks,
//! track alignment) and the identity rules of `split` / `delete_range`. Ids are set explicitly so
//! the file means the same with or without the `stamp-new` feature.

use scriptcraft_doc::{BlockId, Element, Para, Pos, Script, revision, track};

fn script(items: &[(Element, &str)]) -> Script {
    let mut s = Script::from_paras(items.iter().map(|(e, t)| Para::new(*e, *t)).collect()).unwrap();
    clear_ids(&mut s);
    s
}

fn clear_ids(s: &mut Script) {
    for p in &mut s.paras {
        p.id = None;
    }
}

fn set_ids(s: &mut Script, base: u128) {
    for (i, p) in s.paras.iter_mut().enumerate() {
        p.id = Some(BlockId(base + i as u128));
    }
}

fn ids(s: &Script) -> Vec<Option<u128>> {
    s.paras.iter().map(|p| p.id.map(|i| i.0)).collect()
}

fn without_ids(s: &Script) -> Script {
    let mut c = s.clone();
    clear_ids(&mut c);
    c
}

fn sample() -> Script {
    script(&[
        (Element::SceneHeading, "INT. DINER - NIGHT"),
        (Element::Action, "Margo wipes the counter."),
        (Element::Character, "MARGO"),
        (Element::Dialogue, "Closing time."),
        (Element::SceneHeading, "EXT. PARKING LOT - CONTINUOUS"),
        (Element::Action, "Rain."),
    ])
}

// ---- condition 1: JSON ----

/// A document serialised before the field existed (no `id` key anywhere).
const LEGACY_JSON: &str =
    r#"{"title":{},"paras":[{"element":"sceneHeading","text":"INT. A - DAY"},{"element":"action","text":"Hello.","bookmark":"b"}]}"#;

#[test]
fn json_without_id_loads_identically() {
    let s: Script = serde_json::from_str(LEGACY_JSON).unwrap();
    assert_eq!(s.paras.len(), 2);
    assert!(s.paras.iter().all(|p| p.id.is_none()));
    assert_eq!(s.paras[1].bookmark.as_deref(), Some("b"));
    let mut expected = Para::new(Element::Action, "Hello.");
    expected.id = None;
    expected.bookmark = Some("b".into());
    assert_eq!(s.paras[1], expected);
}

#[test]
fn a_script_without_ids_serialises_without_any_id_key() {
    let s = sample();
    let json = serde_json::to_string(&s).unwrap();
    assert!(!json.contains("\"id\""), "{json}");
    let back: Script = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
}

#[test]
fn ids_survive_a_json_round_trip_as_strings() {
    let mut s = sample();
    set_ids(&mut s, 0x0190_1234_5678_7abc_8def_0123_4567_0000);
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"id\":\"01901234-5678-7abc-8def-012345670000\""), "{json}");
    let back: Script = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
    assert_eq!(ids(&back), ids(&s));
}

/// A malformed id is dropped: the paragraph and the rest of the document load.
#[test]
fn a_malformed_id_loads_as_no_id_and_does_not_reject_the_document() {
    for id in [r#""not-an-id""#, "42"] {
        let bad = format!(r#"{{"title":{{}},"paras":[{{"element":"action","text":"x","id":{id}}},{{"element":"action","text":"y"}}]}}"#);
        let s: Script = serde_json::from_str(&bad).unwrap();
        assert_eq!((s.paras.len(), s.paras[0].text.as_str(), s.paras[0].id), (2, "x", None), "{id}");
    }
}

// ---- identity rules ----

#[test]
fn split_in_the_middle_keeps_the_id_on_the_first_half_only() {
    let mut s = sample();
    set_ids(&mut s, 100);
    s.split(Pos::new(1, 5), Element::Action).unwrap();
    assert_eq!(ids(&s), [Some(100), Some(101), None, Some(102), Some(103), Some(104), Some(105)]);
}

#[test]
fn split_at_the_start_moves_the_id_with_the_text() {
    let mut s = sample();
    set_ids(&mut s, 100);
    s.split(Pos::new(1, 0), Element::Action).unwrap();
    assert_eq!(s.paras[1].text, "");
    assert_eq!(s.paras[2].text, "Margo wipes the counter.");
    assert_eq!(ids(&s)[1..3], [None, Some(101)]);
}

#[test]
fn split_at_the_end_leaves_the_id_in_place() {
    let mut s = sample();
    set_ids(&mut s, 100);
    let end = s.paras[1].text.len();
    s.split(Pos::new(1, end), Element::Action).unwrap();
    assert_eq!(ids(&s)[1..3], [Some(101), None]);
}

#[test]
fn delete_range_keeps_the_first_id_when_the_head_survives() {
    let mut s = sample();
    set_ids(&mut s, 100);
    s.delete_range(Pos::new(1, 5), Pos::new(3, 4));
    assert_eq!(s.paras.len(), 4);
    assert_eq!(ids(&s), [Some(100), Some(101), Some(104), Some(105)]);
}

#[test]
fn delete_range_from_heading_to_heading_hands_the_id_to_the_surviving_text() {
    let mut s = sample();
    set_ids(&mut s, 100);
    s.delete_range(Pos::new(0, 0), Pos::new(4, 0));
    assert_eq!(s.paras[0].text, "EXT. PARKING LOT - CONTINUOUS");
    assert_eq!(ids(&s), [Some(104), Some(105)]);
}

#[test]
fn delete_range_that_empties_both_ends_keeps_the_first_id() {
    let mut s = sample();
    set_ids(&mut s, 100);
    let end = s.paras[3].text.len();
    s.delete_range(Pos::new(1, 0), Pos::new(3, end));
    assert_eq!(s.paras[1].text, "");
    assert_eq!(ids(&s)[1], Some(101));
}

#[test]
fn move_scene_carries_ids_with_their_paragraphs() {
    let mut s = sample();
    set_ids(&mut s, 100);
    s.move_scene(1, 0).unwrap();
    assert_eq!(ids(&s), [Some(104), Some(105), Some(100), Some(101), Some(102), Some(103)]);
}

// ---- condition 4: equality, normalize, revision, track ----

/// PartialEq is derived: the id is part of Para equality, and so of Script equality.
#[test]
fn partial_eq_includes_the_id() {
    let mut a = sample();
    let mut b = sample();
    set_ids(&mut a, 100);
    set_ids(&mut b, 200);
    assert_ne!(a, b);
    assert_eq!(without_ids(&a), without_ids(&b));
}

#[test]
fn normalize_keeps_ids_and_content_is_normalized_the_same() {
    let mut a = sample();
    a.paras[1].text.push_str("\u{0}\u{7}");
    a.paras[2].text = "margo".into();
    let mut with = a.clone();
    set_ids(&mut with, 100);
    let mut without = a.clone();
    clear_ids(&mut without);
    with.normalize().unwrap();
    without.normalize().unwrap();
    assert_eq!(ids(&with), (100..106).map(|i| Some(i as u128)).collect::<Vec<_>>());
    assert_eq!(without_ids(&with), without);
    assert_eq!(without.paras[2].text, "MARGO");
}

/// Consequence to know: normalize neither mints, repairs nor deduplicates ids.
#[test]
fn normalize_does_not_deduplicate_or_mint_ids() {
    let mut s = sample();
    s.paras[0].id = Some(BlockId(7));
    s.paras[1].id = Some(BlockId(7));
    s.normalize().unwrap();
    assert_eq!(ids(&s)[..3], [Some(7), Some(7), None]);
    let mut empty = Script { paras: Vec::new(), ..sample() };
    empty.normalize().unwrap();
    assert_eq!(empty.paras.len(), 1);
    assert!(empty.paras[0].id.is_none(), "normalize adds a paragraph without an id: minting is the session's job");
}

fn marks(s: &Script) -> Vec<Vec<scriptcraft_doc::RevMark>> {
    s.paras.iter().map(|p| p.revs.clone()).collect()
}

fn tracking(mut s: Script) -> Script {
    s.settings.revision.tracking = true;
    s
}

/// `revision::same` (private, used by `mark_changes`) compares text, element, spans and dual.
#[test]
fn revision_marks_ignore_ids_when_content_is_unchanged() {
    let old = tracking(sample());
    let mut new = old.clone();
    set_ids(&mut new, 500);
    revision::mark_changes(&old, &mut new);
    assert!(new.paras.iter().all(|p| p.revs.is_empty()), "an id-only difference was marked as a revision");
}

#[test]
fn revision_marks_are_the_same_with_old_ids_new_ids_or_none() {
    let mut old = tracking(sample());
    let edit = |s: &mut Script| {
        s.insert_text(Pos::new(1, 6), "slowly ").unwrap();
        s.delete_range(Pos::new(3, 0), Pos::new(3, 8));
    };
    let mut plain = old.clone();
    edit(&mut plain);
    revision::mark_changes(&old, &mut plain);

    let mut same_ids = old.clone();
    set_ids(&mut old, 100);
    set_ids(&mut same_ids, 100);
    edit(&mut same_ids);
    revision::mark_changes(&old, &mut same_ids);

    let mut other_ids = tracking(sample());
    edit(&mut other_ids);
    set_ids(&mut other_ids, 900);
    revision::mark_changes(&old, &mut other_ids);

    assert!(marks(&plain).iter().any(|m| !m.is_empty()), "the edit must leave marks, or the comparison is vacuous");
    assert_eq!(marks(&same_ids), marks(&plain));
    assert_eq!(marks(&other_ids), marks(&plain));
}

fn changes(s: &Script) -> Vec<Vec<track::Change>> {
    s.paras.iter().map(|p| p.changes.clone()).collect()
}

/// `track::align` (private) aligns on text only: ids never steer which paragraph is which.
#[test]
fn track_follow_records_the_same_changes_whatever_the_ids() {
    let edits: [(&str, fn(&mut Script)); 4] = [
        ("insert", |s| {
            s.insert_text(Pos::new(1, 6), "slowly ").unwrap();
        }),
        ("break", |s| {
            s.split(Pos::new(1, 6), Element::Action).unwrap();
        }),
        ("join-and-delete", |s| {
            s.delete_range(Pos::new(1, 5), Pos::new(3, 4));
        }),
        ("move-scene", |s| {
            s.move_scene(1, 0).unwrap();
        }),
    ];
    for (name, edit) in edits {
        let old = sample();
        let mut plain = old.clone();
        edit(&mut plain);
        track::follow(&old, &mut plain, Some("A"));

        let mut old_ids = old.clone();
        set_ids(&mut old_ids, 100);
        let mut carried = old_ids.clone();
        edit(&mut carried);
        track::follow(&old_ids, &mut carried, Some("A"));

        let mut reminted = old.clone();
        edit(&mut reminted);
        set_ids(&mut reminted, 900);
        track::follow(&old_ids, &mut reminted, Some("A"));

        assert!(changes(&plain).iter().any(|c| !c.is_empty()), "{name}: no change recorded");
        assert_eq!(changes(&carried), changes(&plain), "{name}: ids carried by the edit");
        assert_eq!(changes(&reminted), changes(&plain), "{name}: ids replaced wholesale");
    }
}

/// Consequence to know: rejecting a tracked paragraph break rebuilds the paragraph with
/// `Para::new`, so the restored paragraph has no id (the first half keeps its own).
#[test]
fn rejecting_a_tracked_join_restores_the_second_paragraph_without_its_id() {
    let mut old = script(&[(Element::Action, "One two"), (Element::Action, "three")]);
    set_ids(&mut old, 100);
    let mut joined = old.clone();
    joined.delete_range(Pos::new(0, 7), Pos::new(1, 0));
    track::follow(&old, &mut joined, Some("A"));
    assert_eq!(joined.paras.len(), 1);
    assert_eq!(ids(&joined), [Some(100)]);
    assert!(track::reject(&mut joined, 0, 0).is_some());
    assert_eq!(joined.paras.len(), 2);
    assert_eq!(joined.paras[1].text, "three");
    assert_eq!(joined.paras[0].id, Some(BlockId(100)));
    assert_ne!(joined.paras[1].id, Some(BlockId(101)), "the old id does not come back");
}

/// Consequence to know: rejecting a tracked deletion of whole paragraphs restores their text but
/// not their ids.
#[test]
fn rejecting_a_tracked_paragraph_deletion_restores_text_but_not_ids() {
    let mut old = sample();
    set_ids(&mut old, 100);
    let mut cut = old.clone();
    cut.delete_range(Pos::new(1, 5), Pos::new(3, 4));
    track::follow(&old, &mut cut, Some("A"));
    track::resolve_all(&mut cut, false, None);
    assert_eq!(without_ids(&cut), without_ids(&old), "text and structure come back");
    let restored = ids(&cut);
    assert_eq!(restored[0], Some(100));
    assert_eq!(restored[1], Some(101));
    assert!(restored[2..4].iter().all(|i| *i != Some(102) && *i != Some(103)), "{restored:?}");
}
