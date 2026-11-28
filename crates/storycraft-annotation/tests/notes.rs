//! The row of a note: limits, history, status and the fields a later version adds.

use serde_json::json;
use storycraft_annotation::*;

fn new_note(text: &str) -> NewAnnotation {
    NewAnnotation {
        anchor: Anchor::block("doc-1", "block-1"),
        text: text.into(),
        category: None,
        private: None,
        author: "  Julie   Martin ".into(),
        origin: Origin::Human,
    }
}

fn note(text: &str) -> Annotation {
    Annotation::create("n-1", new_note(text), 100).unwrap()
}

fn edit(a: &Annotation, text: &str, at: i64) -> Annotation {
    a.edited(&Change { text: Some(text.into()), ..Default::default() }, at).unwrap()
}

#[test]
fn a_new_note_is_open_private_when_personal_and_cleans_its_text_and_author() {
    let n = Annotation::create("n-1", new_note("  Check this\r\nline\u{7} \n"), 100).unwrap();
    assert_eq!((n.text.as_str(), n.author.as_str()), ("Check this\nline", "Julie Martin"));
    assert_eq!((n.status, n.category, n.private, n.created_ms, n.edited_ms), (Status::Open, Category::Personal, true, 100, 100));
    let mut staging = new_note("Blocking");
    staging.category = Some(Category::Staging);
    assert!(!Annotation::create("n-2", staging.clone(), 1).unwrap().private, "only a personal note is private by default");
    staging.private = Some(true);
    assert!(Annotation::create("n-2", staging, 1).unwrap().private);
}

#[test]
fn the_text_limit_is_exact_and_nothing_is_cut() {
    let exact = "a".repeat(8192);
    assert_eq!(note(&exact).text.len(), 8192);
    assert!(Annotation::create("n-1", new_note(&format!("{exact}b")), 1).is_err());
    assert!(Annotation::create("n-1", new_note(" \n "), 1).is_err(), "an empty note");
    assert!(note("x").edited(&Change { text: Some("a".repeat(8193)), ..Default::default() }, 2).is_err());
    assert!(Annotation::create("../n", new_note("x"), 1).is_err(), "an unsafe id");
}

#[test]
fn an_edit_keeps_the_text_it_replaces_and_one_that_changes_nothing_returns_the_same_row() {
    let first = note("one");
    let second = edit(&first, "two", 200);
    assert_eq!((second.text.as_str(), second.edited_ms, second.revisions.len()), ("two", 200, 1));
    assert_eq!((second.revisions[0].text.as_str(), second.revisions[0].at_ms), ("one", 100));
    assert_eq!(second.edited(&Change { text: Some(" two ".into()), category: Some(Category::Personal), ..Default::default() }, 300).unwrap(), second);
    let recat = second.edited(&Change { category: Some(Category::Editorial), ..Default::default() }, 300).unwrap();
    assert_eq!((recat.category, recat.revisions.len(), recat.edited_ms), (Category::Editorial, 1, 300), "no revision without a new text");
}

#[test]
fn the_history_keeps_ten_versions_and_drops_the_oldest() {
    let mut n = note("v0");
    for i in 1..=10 {
        n = edit(&n, &format!("v{i}"), i as i64);
    }
    assert_eq!(n.revisions.len(), 10, "n");
    assert_eq!(n.revisions.last().map(|r| r.text.as_str()), Some("v0"));
    n = edit(&n, "v11", 99);
    assert_eq!(n.revisions.len(), 10, "n + 1");
    assert_eq!((n.revisions.first().map(|r| r.text.as_str()), n.revisions.last().map(|r| r.text.as_str())), (Some("v10"), Some("v1")));
}

#[test]
fn the_history_is_capped_in_bytes_too() {
    let big = |c: char| c.to_string().repeat(8192);
    let mut n = note(&big('a'));
    for c in ['b', 'c', 'd', 'e'] {
        n = edit(&n, &big(c), 2);
    }
    let kept: usize = n.revisions.iter().map(|r| r.text.len()).sum();
    assert!(kept <= 32768, "{kept}");
    assert_eq!(n.revisions.len(), 4, "four 8 KiB versions fit 32 KiB exactly");
    n = edit(&n, &big('f'), 3);
    assert_eq!(n.revisions.len(), 4, "the fifth pushes the oldest out");
    assert_eq!(n.revisions.first().map(|r| r.text.chars().next()), Some(Some('e')));
    assert_eq!(n.revisions.last().map(|r| r.text.chars().next()), Some(Some('b')));
}

#[test]
fn restoring_a_revision_is_a_new_edit_that_keeps_what_it_replaces() {
    let n = edit(&edit(&note("one"), "two", 2), "three", 3);
    let back = n.restored(1, 4).unwrap();
    assert_eq!((back.text.as_str(), back.revisions.len()), ("one", 3));
    assert_eq!(back.revisions[0].text, "three", "the text it replaced is the newest revision");
    assert!(n.restored(2, 4).is_err(), "no such revision");
    assert_eq!(back.restored(0, 5).unwrap().text, "three");
}

#[test]
fn status_tracks_when_a_note_was_resolved_and_a_repeat_changes_nothing() {
    let n = note("x");
    let done = n.with_status(Status::Resolved, 50);
    assert_eq!((done.status.clone(), done.resolved_ms), (Status::Resolved, Some(50)));
    assert_eq!(done.with_status(Status::Resolved, 99), done);
    assert_eq!(done.with_status(Status::Open, 60).resolved_ms, None);
}

#[test]
fn a_repair_changes_the_anchor_only_and_checks_it() {
    let n = note("x");
    let moved = n.reanchored(Anchor::scene("doc-1", "scene-9"), 70).unwrap();
    assert_eq!((moved.text.as_str(), moved.anchor.kind, moved.edited_ms), ("x", AnchorKind::Scene, 70));
    assert_eq!(n.reanchored(n.anchor.clone(), 80).unwrap(), n);
    let mut bad = Anchor::block("doc-1", "block-2");
    bad.scene_id = Some("scene-1".into());
    assert!(n.reanchored(bad, 90).is_err());
    assert_eq!(n.anchor.to_document().kind, AnchorKind::Document);
}

#[test]
fn a_row_round_trips_and_keeps_fields_it_does_not_know() {
    let mut n = edit(&note("x"), "w", 50);
    let mut row = n.to_row();
    row["media"] = json!([{"kind": "link", "url": "https://example.org"}]);
    row["anchor"]["future_anchor_field"] = json!({"depth": [1, 2]});
    row["revisions"][0]["future_revision_field"] = json!("kept");
    let read = Annotation::from_row(&row).unwrap();
    let edited = edit(&read, "y", 5);
    let out = edited.to_row();
    assert_eq!(out["media"], row["media"], "an edit carries the unknown field through");
    assert_eq!(out["anchor"]["future_anchor_field"], row["anchor"]["future_anchor_field"], "also inside the anchor");
    assert_eq!(out["revisions"][1]["future_revision_field"], "kept", "and inside a revision (now the second: the edit pushed one)");
    let moved = read.reanchored(Anchor::block("doc-1", "block-2"), 6).unwrap().to_row();
    assert_eq!(moved["anchor"]["future_anchor_field"], row["anchor"]["future_anchor_field"], "a repair keeps what it does not understand");
    assert_eq!(read.anchor.to_document().extra, read.anchor.extra);
    n.extra.clear();
    assert_eq!(Annotation::from_row(&n.to_row()).unwrap(), n);
    assert!(Annotation::from_row(&json!({"id": "n-1"})).is_none(), "a row that is not a note is left alone");
    assert!(Annotation::from_row(&json!({"category": "mystery"})).is_none());
}

/// A row written by a newer version, with a value this version has no name for, is read and written back as it was.
#[test]
fn a_value_a_newer_version_wrote_is_kept_and_never_rewritten() {
    let mut row = note("x").to_row();
    row["category"] = json!("rehearsal");
    row["status"] = json!("parked");
    row["origin"] = json!("import");
    let read = Annotation::from_row(&row).expect("an unknown category, status or origin does not make the row unreadable");
    assert_eq!(read.category, Category::Other("rehearsal".into()));
    assert_eq!(read.to_row(), row, "written back unchanged");
    let edited = edit(&read, "y", 9);
    let out = edited.to_row();
    assert_eq!((out["category"].as_str(), out["status"].as_str(), out["origin"].as_str()), (Some("rehearsal"), Some("parked"), Some("import")));
    assert_eq!(out["revisions"][0]["origin"], "import");
    assert_eq!(read.with_status(Status::Open, 3).status, Status::Open, "the author can still set a status she understands");
    let mut unknown = new_note("x");
    unknown.category = Some(Category::Other("rehearsal".into()));
    assert!(Annotation::create("n-2", unknown, 1).is_err(), "a command never writes a value this version does not know");
    assert!(read.edited(&Change { category: Some(Category::Other("x".into())), ..Default::default() }, 2).is_err());
    let mut numeric = row.clone();
    numeric["category"] = json!(3);
    assert!(Annotation::from_row(&numeric).is_none(), "a value that is not even text stays unreadable (counted, never rewritten)");
}
