//! Side store (ADR-004 storage half): compare-and-set patches, derived rows, revisions and size caps.

mod common;

use common::*;
use serde_json::json;
use storycraft_project::{Error, Fault, FaultMode, IdentityRows, Limits, OpenOptions, Project, SaveOptions, SaveRequest, SideClass, SidePatch, Step};

fn plain(text: &str, rows: &IdentityRows) -> SaveRequest {
    SaveRequest::new(text, rows.clone())
}

#[test]
fn a_cas_conflict_is_refused_and_nothing_moves() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    // The first patch is fine, the second expects a value n1 does not hold.
    let req = SaveRequest::new(new_text(), new_rows())
        .with_patches(vec![patch("n2", None, Some(json!({"v": "x"}))), patch("n1", Some(json!({"v": 123})), Some(json!({"v": 2})))])
        .with_derived(vec![derived("d1", Some(json!({"s": "resolved"})))]);
    let err = p.save(DOC, 1, &req, &SaveOptions { backup_before: true, keep_pristine: true }).unwrap_err();
    assert!(matches!(&err, Error::SideConflict { table, id } if table == NOTES && id == "n1"), "{err:?}");

    assert_eq!(read_target(dir.path()), Some(old_text()));
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks);
    assert_eq!(side_state(&p), side_after_old(), "the patch before the conflict was not applied either");
    assert_eq!(p.pending_save(DOC).unwrap(), None, "refused before any journal row");
    assert!(!dir.path().join("backups/pristine").join(DOC).exists(), "refused before the backup step");
    assert!(p.recover().unwrap().actions.is_empty());
}

#[test]
fn replaying_a_patch_that_already_ran_is_a_no_op_and_a_foreign_row_is_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    // n1 already holds the patch's result: applying it again changes nothing and is not a conflict.
    let rows = old_rows();
    let replay = plain("t2", &rows).with_patches(vec![patch("n1", None, Some(json!({"v": 1})))]);
    p.save(DOC, 1, &replay, &SaveOptions::default()).unwrap();
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), Some(json!({"v": 1})));

    // A row holding neither the expected nor the produced value is a conflict.
    let foreign = plain("t3", &rows).with_patches(vec![patch("n1", Some(json!({"v": 5})), Some(json!({"v": 6})))]);
    assert!(matches!(p.save(DOC, 2, &foreign, &SaveOptions::default()), Err(Error::SideConflict { .. })));
    assert_eq!(p.doc_state(DOC).unwrap().revision, 2);
}

#[test]
fn patches_on_one_row_chain_in_order_and_deletes_are_patches() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let req = plain("t2", &old_rows()).with_patches(vec![
        patch("n1", Some(json!({"v": 1})), Some(json!({"v": 2}))),
        patch("n1", Some(json!({"v": 2})), Some(json!({"v": 3}))),
        patch("n3", None, Some(json!(["a", "b"]))),
    ]);
    p.save(DOC, 1, &req, &SaveOptions::default()).unwrap();
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), Some(json!({"v": 3})));

    let delete = plain("t3", &old_rows()).with_patches(vec![patch("n3", Some(json!(["a", "b"])), None)]);
    p.save(DOC, 2, &delete, &SaveOptions::default()).unwrap();
    assert_eq!(p.side_row(NOTES, "n3").unwrap(), None);
}

#[test]
fn undo_across_a_save_creates_a_new_revision_and_never_rewrites_the_old_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let rows = old_rows();
    let edit = plain("edited", &rows).with_patches(vec![patch("n1", Some(json!({"v": 1})), Some(json!({"v": 2})))]);
    p.save(DOC, 1, &edit, &SaveOptions::default()).unwrap();
    let rev2 = p.revisions(DOC).unwrap()[1].clone();

    // The undo of the second save is its inverse patch, saved as revision 3 with the first text again.
    let inverse: Vec<SidePatch> = edit.side.patches.iter().map(SidePatch::inverse).collect();
    let undo = SaveRequest::new(old_text(), rows).with_patches(inverse);
    p.save(DOC, 2, &undo, &SaveOptions::default()).unwrap();

    let revs = p.revisions(DOC).unwrap();
    assert_eq!(revs.iter().map(|r| (r.revision, r.parent_revision)).collect::<Vec<_>>(), [(1, None), (2, Some(1)), (3, Some(2))]);
    assert_eq!(revs[1], rev2, "revision 2 is untouched by the undo");
    assert_eq!(revs[2].text_sha256, revs[0].text_sha256, "revision 3 has the text of revision 1");
    assert_eq!(revs[2].side.patches, vec![patch("n1", Some(json!({"v": 2})), Some(json!({"v": 1})))], "its patches are the inverse");
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), Some(json!({"v": 1})));
}

#[test]
fn derived_rows_are_written_with_the_checkpoint_and_replayed_from_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.inject_fault(Some(Fault { at: Step::JournalCommitted, mode: FaultMode::Error }));
    let req = SaveRequest::new(new_text(), new_rows())
        .with_patches(vec![patch("n1", Some(json!({"v": 1})), Some(json!({"v": 2})))])
        .with_derived(vec![derived("d1", Some(json!({"s": "orphaned"}))), derived("d2", Some(json!({"s": "new"})))]);
    p.save(DOC, 1, &req, &SaveOptions::default()).unwrap_err();
    drop(p);

    // The crash lost the in-memory registry: recovery rewrites the derived rows from the journal alone, no recomputation.
    let p = reopen(dir.path());
    assert_eq!(p.side_row(DERIVED, "d1").unwrap(), Some(json!({"s": "orphaned"})));
    assert_eq!(p.side_row(DERIVED, "d2").unwrap(), Some(json!({"s": "new"})));
    assert_eq!(p.revisions(DOC).unwrap()[1].side.derived.len(), 2, "the revision record carries them");

    // Final values, no guard: the next save overwrites d1 whatever it held, and `None` deletes.
    let mut p = p;
    let after = IdentityRows { blocks: new_rows().blocks, ..Default::default() };
    let next = plain("t3", &after).with_derived(vec![derived("d1", None), derived("d2", Some(json!({"s": "again"})))]);
    p.save(DOC, 2, &next, &SaveOptions::default()).unwrap();
    assert_eq!(p.side_row(DERIVED, "d1").unwrap(), None);
    assert_eq!(p.side_row(DERIVED, "d2").unwrap(), Some(json!({"s": "again"})));
}

#[test]
fn actions_patch_author_tables_only_and_recomputed_rows_go_to_derived_tables_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.declare_side_table("proposals", SideClass::Machine).unwrap();
    let rows = old_rows();
    let attempts = [
        plain("t", &rows).with_patches(vec![SidePatch { table: DERIVED.into(), id: "d1".into(), expect: None, value: Some(json!(1)) }]),
        plain("t", &rows).with_patches(vec![SidePatch { table: "proposals".into(), id: "p1".into(), expect: None, value: Some(json!(1)) }]),
        plain("t", &rows).with_patches(vec![SidePatch { table: "undeclared".into(), id: "x".into(), expect: None, value: Some(json!(1)) }]),
        plain("t", &rows).with_derived(vec![storycraft_project::DerivedRow { table: NOTES.into(), id: "n1".into(), value: None }]),
        plain("t", &rows).with_derived(vec![storycraft_project::DerivedRow { table: "proposals".into(), id: "p1".into(), value: None }]),
    ];
    for req in attempts {
        let err = p.save(DOC, 1, &req, &SaveOptions::default()).unwrap_err();
        assert!(matches!(err, Error::Invalid(_)), "{err:?}");
    }
    assert_eq!(side_state(&p), side_after_old());
    assert_eq!(p.pending_save(DOC).unwrap(), None);

    assert!(p.declare_side_table(NOTES, SideClass::Derived).is_err(), "a table keeps its class");
    p.declare_side_table(NOTES, SideClass::Author).unwrap();
    assert!(p.declare_side_table("Bad Name", SideClass::Author).is_err());
}

#[test]
fn side_json_over_the_size_cap_is_refused_before_the_journal_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let limits = Limits { max_side_bytes: 400, max_side_rows: 3, max_text_bytes: 1000, max_blocks: 3, ..Limits::default() };
    p.set_limits(limits);
    let rows = old_rows();

    let big = plain("t", &rows).with_patches(vec![patch("n3", None, Some(json!({"note": "x".repeat(500)})))]);
    let err = p.save(DOC, 1, &big, &SaveOptions::default()).unwrap_err();
    assert!(matches!(err, Error::TooLarge { what: "side_json", max: 400, .. }), "{err:?}");

    let many = plain("t", &rows).with_patches((0..4).map(|i| patch(&format!("m{i}"), None, Some(json!(i)))).collect());
    assert!(matches!(p.save(DOC, 1, &many, &SaveOptions::default()), Err(Error::TooLarge { what: "side rows", .. })));

    let long_text = plain(&"y".repeat(1001), &rows);
    assert!(matches!(p.save(DOC, 1, &long_text, &SaveOptions::default()), Err(Error::TooLarge { what: "document text", .. })));

    let mut many_blocks = old_rows();
    many_blocks.blocks.push(row("b-04", "d", "s-1"));
    assert!(matches!(p.save(DOC, 1, &plain("t", &many_blocks), &SaveOptions::default()), Err(Error::TooLarge { what: "block list", .. })));

    assert_eq!(p.pending_save(DOC).unwrap(), None, "no journal row for any of them");
    assert_eq!(read_target(dir.path()), Some(old_text()));
    // At the cap exactly is accepted.
    let ok = plain("t", &rows).with_patches(vec![patch("n3", None, Some(json!(1)))]);
    p.save(DOC, 1, &ok, &SaveOptions::default()).unwrap();
}

#[test]
fn caps_travel_with_the_open_options() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let tight = Limits { max_text_bytes: 4, ..Limits::default() };
    let mut p = Project::open(dir.path(), &OpenOptions { limits: tight, ..OpenOptions::default() }).unwrap();
    p.recover().unwrap();
    assert_eq!(p.limits(), tight);
    assert!(matches!(p.save(DOC, 1, &plain("12345", &old_rows()), &SaveOptions::default()), Err(Error::TooLarge { .. })));
}

#[test]
fn an_inverse_swaps_expect_and_value() {
    let p = patch("n1", Some(json!(1)), None);
    assert_eq!(p.inverse(), patch("n1", None, Some(json!(1))));
    assert_eq!(p.inverse().inverse(), p);
}

fn log_value(json_len: usize) -> serde_json::Value {
    // `{"t":"..."}` costs 8 bytes around the text.
    json!({"t": "x".repeat(json_len - 8)})
}

#[test]
fn only_the_log_tables_may_be_replaced_or_deleted_by_their_owner() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.declare_side_table("ai_proposals", SideClass::Machine).unwrap();
    p.declare_side_table("ai_audit", SideClass::Machine).unwrap();
    p.add_machine_row("ai_proposals", "p1", &json!({"v": 1})).unwrap();

    for refused in [NOTES, "ai_proposals", "undeclared_table"] {
        assert!(matches!(p.put_log_row(refused, "r", &json!({"v": 2})), Err(Error::Invalid(_))), "put {refused}");
        assert!(matches!(p.remove_log_row(refused, "p1"), Err(Error::Invalid(_))), "remove {refused}");
    }
    assert_eq!(p.side_row("ai_proposals", "p1").unwrap(), Some(json!({"v": 1})), "a record is neither replaced nor deleted");
    assert!(p.side_row(NOTES, "r").unwrap().is_none());

    p.put_log_row("ai_audit", "a1", &json!({"v": 1})).unwrap();
    p.put_log_row("ai_audit", "a1", &json!({"v": 2})).unwrap();
    assert_eq!(p.side_row("ai_audit", "a1").unwrap(), Some(json!({"v": 2})), "the owner replaces its row");
    assert!(p.remove_log_row("ai_audit", "a1").unwrap());
    assert!(!p.remove_log_row("ai_audit", "a1").unwrap(), "already gone");
}

#[test]
fn a_log_table_must_be_declared_as_a_machine_table() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    assert!(matches!(p.put_log_row("ai_audit", "a1", &json!({})), Err(Error::Invalid(_))), "undeclared");
    p.declare_side_table("ai_audit", SideClass::Author).unwrap();
    assert!(matches!(p.put_log_row("ai_audit", "a1", &json!({})), Err(Error::Invalid(_))), "an author table is not a log");
}

#[test]
fn a_log_row_is_capped_at_512_kib_and_a_read_only_project_refuses_the_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.declare_side_table("ai_audit", SideClass::Machine).unwrap();
    const CAP: usize = 512 * 1024;
    p.put_log_row("ai_audit", "max", &log_value(CAP)).unwrap();
    assert!(matches!(p.put_log_row("ai_audit", "over", &log_value(CAP + 1)), Err(Error::TooLarge { .. })), "max + 1");
    assert!(p.side_row("ai_audit", "over").unwrap().is_none());
    drop(p);
    let mut ro = Project::open(dir.path(), &OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap();
    assert!(matches!(ro.put_log_row("ai_audit", "x", &json!({})), Err(Error::ReadOnlyProject)));
    assert!(matches!(ro.remove_log_row("ai_audit", "max"), Err(Error::ReadOnlyProject)));
}
