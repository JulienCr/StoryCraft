//! Identity rows: guards (X6), the `revived` event (ADR-001 question 9) and the shape ADR-003 section 16 asks for.

mod common;

use common::*;
use rusqlite::Connection;
use serde_json::json;
use storycraft_project::{AmbiguityRow, DB_FILE, Error, IdentityEvent, IdentityRows, Project, SaveOptions, SaveRequest, ids::validate_id};

fn save(p: &mut Project, base: i64, rows: IdentityRows) -> Result<(), Error> {
    p.save(DOC, base, &SaveRequest::new(format!("text {base}\r\n"), rows), &SaveOptions::default()).map(|_| ())
}

fn err_text(r: Result<(), Error>) -> String {
    r.expect_err("must be refused").to_string()
}

/// X6 (ADR-003 section 11.2).
#[test]
fn identity_guards_reject_silent_loss_and_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());

    let mut drop_silently = new_rows();
    drop_silently.tombstones.clear();
    assert!(err_text(save(&mut p, 1, drop_silently)).contains("without a tombstone"));

    save(&mut p, 1, new_rows()).unwrap();
    let mut reuse = new_rows();
    reuse.tombstones.clear();
    reuse.blocks.push(row("b-03", "c", "s-2"));
    assert!(err_text(save(&mut p, 2, reuse)).contains("retired"), "a retired id comes back only through a revived event");

    // Retiring an id twice would fail inside transaction B: it must be refused before any journal row exists.
    let mut again = new_rows();
    again.blocks.truncate(2);
    assert!(err_text(save(&mut p, 2, again)).contains("cannot be retired"));
    assert!(p.recover().unwrap().actions.is_empty());

    let mut both = new_rows();
    both.tombstones = vec![tombstone("b-04", "d", None)];
    assert!(err_text(save(&mut p, 2, both)).contains("both live and retired"));

    assert_eq!(p.doc_state(DOC).unwrap().revision, 2, "nothing was written by the refused saves");
    assert_eq!(p.pending_save(DOC).unwrap(), None);
}

#[test]
fn duplicate_ids_and_duplicate_tombstones_are_rejected_before_any_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let mut dup = new_rows();
    dup.blocks.push(dup.blocks[0].clone());
    assert!(err_text(save(&mut p, 1, dup)).contains("duplicate block id"));

    let mut twice = new_rows();
    twice.tombstones.push(twice.tombstones[0].clone());
    assert!(err_text(save(&mut p, 1, twice)).contains("duplicate tombstone"));
    assert_eq!(p.pending_save(DOC).unwrap(), None);
    assert_eq!(read_target(dir.path()), Some(old_text()));
}

#[test]
fn a_block_never_moves_between_documents() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.register_document("doc2", "scripts/second.fountain").unwrap();
    let other = |rows: IdentityRows| p_save_doc2(rows);
    fn p_save_doc2(rows: IdentityRows) -> SaveRequest {
        SaveRequest::new("two\r\n", rows)
    }

    // A live id of doc1 cannot appear in doc2.
    let stolen = IdentityRows { blocks: vec![row("b-01", "a", "s-9")], ..Default::default() };
    let err = p.save("doc2", 0, &other(stolen), &SaveOptions::default()).unwrap_err();
    assert!(err.to_string().contains("belongs to document doc1"), "{err}");

    // Nor can an id doc1 retired: not even through a revived event.
    save(&mut p, 1, new_rows()).unwrap();
    let revived = IdentityRows {
        blocks: vec![row("b-03", "c", "s-9")],
        events: vec![IdentityEvent::Revived { block_id: "b-03".into(), fingerprint: fp("c") }],
        ..Default::default()
    };
    let err = p.save("doc2", 0, &other(revived), &SaveOptions::default()).unwrap_err();
    assert!(err.to_string().contains("never moves between documents"), "{err}");
    let plain = IdentityRows { blocks: vec![row("b-03", "c", "s-9")], ..Default::default() };
    let err = p.save("doc2", 0, &other(plain), &SaveOptions::default()).unwrap_err();
    assert!(err.to_string().contains("cannot move to doc2"), "{err}");
    assert_eq!(p.doc_state("doc2").unwrap().revision, 0);
}

/// The document after a save that deleted b-03 (rev 2), ready for the undo-after-save cases.
fn deleted_b03(dir: &std::path::Path) -> Project {
    let mut p = seeded(dir);
    let rows = IdentityRows {
        blocks: vec![row("b-01", "a", "s-1"), row("b-02", "b", "s-1")],
        tombstones: vec![tombstone("b-03", "c", None)],
        ..Default::default()
    };
    save(&mut p, 1, rows).unwrap();
    assert_eq!(p.tombstone("b-03").unwrap().unwrap().revived_at_revision, None);
    p
}

fn undone_rows() -> IdentityRows {
    IdentityRows {
        blocks: vec![row("b-01", "a", "s-1"), row("b-02", "b", "s-1"), row("b-03", "c", "s-1")],
        events: vec![IdentityEvent::Revived { block_id: "b-03".into(), fingerprint: fp("c") }],
        ..Default::default()
    }
}

#[test]
fn revive_after_save_is_accepted_by_storage_when_fingerprint_matches() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = deleted_b03(dir.path());

    save(&mut p, 2, undone_rows()).unwrap();
    let t = p.tombstone("b-03").unwrap().unwrap();
    assert_eq!((t.retired_at_revision, t.revived_at_revision), (2, Some(3)), "the tombstone is kept, marked revived");
    assert!(p.doc_state(DOC).unwrap().rows.iter().any(|r| r.block_id == "b-03"));
    let events = p.identity_events(DOC).unwrap();
    let revived = events.iter().find(|e| e.kind == "revived").expect("a revived event is journaled");
    assert_eq!((revived.revision, revived.block_id.as_deref(), revived.fingerprint.as_deref()), (3, Some("b-03"), Some(fp("c").as_str())));

    // Redo: the same id is retired again, the tombstone goes back to active, and plain reuse is refused again.
    let again = IdentityRows {
        blocks: vec![row("b-01", "a", "s-1"), row("b-02", "b", "s-1")],
        tombstones: vec![tombstone("b-03", "c", None)],
        ..Default::default()
    };
    save(&mut p, 3, again).unwrap();
    let t = p.tombstone("b-03").unwrap().unwrap();
    assert_eq!((t.retired_at_revision, t.revived_at_revision), (4, None));
    let mut reuse = undone_rows();
    reuse.events.clear();
    assert!(err_text(save(&mut p, 4, reuse)).contains("cannot be reused"));
    assert_eq!(p.identity_events(DOC).unwrap().iter().filter(|e| e.kind == "revived").count(), 1, "the journal only ever grows");
}

#[test]
fn revive_is_refused_unless_the_event_matches_the_tombstone() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = deleted_b03(dir.path());

    let mut wrong_event = undone_rows();
    wrong_event.events = vec![IdentityEvent::Revived { block_id: "b-03".into(), fingerprint: fp("other") }];
    assert!(err_text(save(&mut p, 2, wrong_event)).contains("is not the retired"));

    let mut changed = undone_rows();
    changed.blocks[2].fingerprint = fp("edited");
    assert!(err_text(save(&mut p, 2, changed)).contains("another fingerprint"), "the block must come back as it left");

    let mut never_retired = undone_rows();
    never_retired.events = vec![IdentityEvent::Revived { block_id: "b-01".into(), fingerprint: fp("a") }];
    assert!(err_text(save(&mut p, 2, never_retired)).contains("no tombstone"));

    let mut not_back = undone_rows();
    not_back.blocks.pop();
    assert!(err_text(save(&mut p, 2, not_back)).contains("must come back live"));

    let mut forged = undone_rows();
    forged.events = vec![IdentityEvent::Other { kind: "revived".into(), block_id: Some("b-03".into()), detail: json!(null) }];
    assert!(err_text(save(&mut p, 2, forged)).contains("Revived variant"));

    assert_eq!(p.doc_state(DOC).unwrap().revision, 2, "every refusal left the store alone");
    assert_eq!(p.tombstone("b-03").unwrap().unwrap().revived_at_revision, None);
}

#[test]
fn the_database_itself_refuses_a_revive_without_its_event_and_any_purge() {
    let dir = tempfile::tempdir().unwrap();
    drop(deleted_b03(dir.path()));
    let db = Connection::open(dir.path().join(DB_FILE)).unwrap();
    let refused = |sql: &str| db.execute(sql, []).expect_err(sql).to_string();
    let lift = "UPDATE tombstones SET revived_at_revision = 3 WHERE block_id = 'b-03'";

    assert!(refused(lift).contains("matching fingerprint"), "no event at all");
    // A forged event with the wrong fingerprint does not help: it must carry the tombstone's.
    db.execute(
        "INSERT INTO identity_events(doc_id, revision, kind, block_id, fingerprint, detail_json) VALUES ('doc1', 3, 'revived', 'b-03', 'v1:wrong', 'null')",
        [],
    )
    .unwrap();
    assert!(refused(lift).contains("matching fingerprint"), "event with another fingerprint");
    assert!(refused("INSERT INTO block_map(doc_id, ord, block_id, fingerprint) VALUES ('doc1', 9, 'b-03', 'v1:c')").contains("cannot be reused"));
    assert!(refused("DELETE FROM tombstones WHERE block_id = 'b-03'").contains("never purged"));
    assert!(refused("UPDATE identity_events SET kind = 'x'").contains("append-only"));
    assert!(refused("DELETE FROM identity_events").contains("append-only"));
    assert!(refused("UPDATE revisions SET text_size = 0").contains("never rewritten"));
}

#[test]
fn ids_must_be_opaque_path_safe_and_bounded() {
    for ok in ["b-01", "0190a8f2-7c3e-7d2a-9a1b-3f4c5d6e7f80", "A_b-9", &"x".repeat(64)] {
        validate_id("id", ok).unwrap();
    }
    for bad in ["", &"x".repeat(65), "../x", "a/b", "a\\b", "C:x", "a.b", "a b", "CON", "nul", "com1", "tab\t", "caf\u{e9}"] {
        assert!(validate_id("id", bad).is_err(), "{bad:?} must be rejected");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let mut hostile = old_rows();
    hostile.blocks[0].block_id = "../../etc".into();
    assert!(save(&mut p, 1, hostile).is_err());
    let mut no_prefix = old_rows();
    no_prefix.blocks[0].fingerprint = "deadbeef".into();
    assert!(err_text(save(&mut p, 1, no_prefix)).contains("v1:"), "a fingerprint names its algorithm");
}

#[test]
fn ambiguities_and_events_are_stored_as_data_and_replaced_as_a_whole() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let mut rows = old_rows();
    rows.ambiguities = vec![
        AmbiguityRow { old_block_id: Some("b-02".into()), candidates: vec!["b-01".into(), "b-03".into()], resolved: false },
        AmbiguityRow { old_block_id: None, candidates: vec!["b-03".into()], resolved: true },
    ];
    rows.events = vec![IdentityEvent::Other { kind: "split".into(), block_id: Some("b-01".into()), detail: json!({"at_byte": 12}) }];
    save(&mut p, 1, rows.clone()).unwrap();
    assert_eq!(p.ambiguities(DOC).unwrap(), rows.ambiguities);
    let events = p.identity_events(DOC).unwrap();
    assert_eq!((events[0].kind.as_str(), events[0].detail.clone()), ("split", json!({"at_byte": 12})));

    // The next save carries the complete state: an empty list clears them, the events stay.
    save(&mut p, 2, old_rows()).unwrap();
    assert!(p.ambiguities(DOC).unwrap().is_empty());
    assert_eq!(p.identity_events(DOC).unwrap().len(), 1);
}

/// The shape ADR-003 section 16 requires, as the identity registry's `export_mapping` produces it
/// once serialized: complete ordered blocks, only the new tombstones, ambiguities as data.
#[test]
fn the_exported_mapping_shape_of_adr_003_section_16_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let wire = json!({
        "blocks": [
            {"block_id": "b-01", "fingerprint": "v1:aa", "scene_id": "s-1"},
            {"block_id": "b-02", "fingerprint": "v1:bb", "scene_id": "s-1"},
            {"block_id": "b-05", "fingerprint": "v1:ee", "scene_id": null}
        ],
        "tombstones": [
            {"block_id": "b-03", "last_fingerprint": "v1:c", "reason": "MergedInto", "merged_into": "b-02", "split_from": null}
        ],
        "ambiguities": [{"old_block_id": "b-04", "candidates": ["b-02", "b-05"], "resolved": false}],
        "events": [{"Other": {"kind": "merged", "block_id": "b-03", "detail": {"into": "b-02", "at_byte": 4}}}]
    });
    let rows: IdentityRows = serde_json::from_value(wire).unwrap();
    save(&mut p, 1, rows).unwrap();

    let state = p.doc_state(DOC).unwrap();
    assert_eq!(state.rows.iter().map(|r| r.block_id.as_str()).collect::<Vec<_>>(), ["b-01", "b-02", "b-05"], "order is the document order");
    assert_eq!(state.rows[2].scene_id, None, "blocks before the first heading have no scene");
    let t = p.tombstone("b-03").unwrap().unwrap();
    assert_eq!((t.merged_into.as_deref(), t.last_fingerprint.as_str(), t.retired_at_revision), (Some("b-02"), "v1:c", 2));
}

#[test]
fn a_tombstone_reason_must_match_its_pointers() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let mut rows = new_rows();
    rows.tombstones[0].merged_into = None; // reason says MergedInto
    assert!(err_text(save(&mut p, 1, rows)).contains("does not match"));
}
