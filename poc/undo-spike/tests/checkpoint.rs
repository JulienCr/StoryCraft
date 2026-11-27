mod common;

use common::*;
use storycraft_undo_spike::*;

fn rename() -> RenameCharacter {
    RenameCharacter { character: "clara".into(), new_name: "Claire".into() }
}

fn rows(db: &ProjectDb) -> StoryState {
    db.load_state()
}

#[test]
fn undo_across_a_save_creates_a_new_revision_and_never_rewrites_the_old_one() {
    let (mut s, mut db) = project();
    let initial = rows(&db);
    let text0 = script_text(&s.script);

    s.apply(&rename()).expect("rename");
    assert!(s.needs_save());
    assert_eq!(s.save(&mut db, None).expect("save"), 1);
    assert!(!s.needs_save());
    let renamed = rows(&db);
    assert_ne!(renamed, initial);
    let rev1 = db.revisions().remove(1);

    assert_eq!(s.undo(), Ok(true));
    assert!(s.needs_save(), "the undo is a change against the checkpoint");
    assert_eq!(s.save(&mut db, None).expect("save"), 2);

    assert_eq!(rows(&db), initial, "the database is back to the pre-rename rows");
    assert_eq!(db.file, text0);
    let revs = db.revisions();
    assert_eq!(revs.iter().map(|r| (r.revision, r.parent)).collect::<Vec<_>>(), vec![(0, -1), (1, 0), (2, 1)]);
    assert_eq!(revs[1], rev1, "revision 1 is untouched by the undo");
    let key = |p: &Patch| (p.table.clone(), p.id.clone());
    let mut want: Vec<Patch> = revs[1].patches.iter().map(Patch::inverse).collect();
    let mut got = revs[2].patches.clone();
    want.sort_by_key(key);
    got.sort_by_key(key);
    assert_eq!(got, want, "revision 2 is the net inverse of revision 1");
    assert!(!got.is_empty());
    assert_eq!(revs[2].text_sha256, revs[0].text_sha256);

    assert_eq!(s.redo(), Ok(true));
    assert_eq!(s.save(&mut db, None).expect("save"), 3, "a number is never reused");
    assert_eq!(rows(&db), renamed);
}

#[test]
fn an_action_undone_before_any_save_leaves_nothing_to_save() {
    let (mut s, mut db) = project();
    s.apply(&rename()).expect("rename");
    assert!(s.needs_save());
    s.undo().expect("undo");
    assert!(!s.needs_save(), "net effect nil: no pending patch, same text");
    assert!(s.state.pending().is_empty());
    assert_eq!(s.save(&mut db, None).expect("save"), 1, "an explicit save still records a revision");
    assert!(db.revisions()[1].patches.is_empty());
}

#[test]
fn a_crash_after_the_journal_commit_is_replayed_with_the_store_patches() {
    for fault in [SaveFault::AfterJournalCommit, SaveFault::AfterFileWrite, SaveFault::InsideB(1)] {
        let (mut s, mut db) = project();
        let initial = rows(&db);
        s.apply(&rename()).expect("rename");
        let expected = s.state.all_rows().clone();
        let new_text = script_text(&s.script);

        assert!(matches!(s.save(&mut db, Some(fault)), Err(SaveError::Injected(f)) if f == fault));
        assert_eq!(rows(&db), initial, "{fault:?}: transaction B did not commit");
        assert!(matches!(db.save(0, "x", &[], None), Err(SaveError::PendingRecovery)));

        assert_eq!(db.recover().expect("recover"), Recovery::Replayed { revision: 1 });
        assert_eq!(rows(&db).all_rows(), &expected, "{fault:?}: rows follow the text");
        assert_eq!(db.file, new_text);
        assert_eq!(db.revision(), 1);
        assert_eq!(db.recover().expect("recover"), Recovery::Clean, "second recovery is a no-op");
        assert_eq!(db.revisions().len(), 2);
    }
}

#[test]
fn a_save_from_a_stale_base_writes_nothing() {
    let (mut s, mut db) = project();
    s.apply(&rename()).expect("rename");
    db.save(0, "elsewhere", &[], None).expect("another writer saved revision 1");
    let before = rows(&db);
    assert!(matches!(s.save(&mut db, None), Err(SaveError::StaleBase { base: 0, found: 1 })));
    assert_eq!(rows(&db), before);
    assert_eq!(db.recover().expect("recover"), Recovery::Clean, "no journal row was left");
}

#[test]
fn replaying_a_patch_that_already_ran_is_a_no_op_and_a_foreign_row_is_a_conflict() {
    let (s, _db) = project();
    let mut st = s.state.clone();
    let p = st.patch("cards", "h1", Some(serde_json::json!({"synopsis": "new"})));
    st.apply(std::slice::from_ref(&p), false).expect("first");
    st.apply(std::slice::from_ref(&p), true).expect("replay is idempotent");
    assert!(st.apply(std::slice::from_ref(&p), false).is_err(), "strict apply refuses a patch that already ran");
    let foreign = st.patch("cards", "h1", Some(serde_json::json!({"synopsis": "other"})));
    st.apply(&[foreign], false).expect("write");
    assert!(st.apply(std::slice::from_ref(&p), true).is_err(), "replay refuses a row that is neither before nor after");
}
