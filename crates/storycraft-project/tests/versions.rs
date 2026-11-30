//! Kept script texts (SC-034, ADR-003 amendment 1): every saved text stays readable, byte for byte.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use rusqlite::Connection;
use serde_json::json;
use storycraft_project::schema::{self, MIGRATIONS};
use storycraft_project::{
    DB_FILE, Error, Fault, FaultMode, IdentityRows, Limits, NewVersion, OpenOptions, Project, PruneRefusal, RecoveryAction, SaveOptions, SaveRequest,
    Step, VersionKind, VersionProblem, VersionRecord, sha256_hex,
};

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join(DB_FILE)).unwrap()
}

fn blob_path(dir: &Path, sha: &str) -> PathBuf {
    dir.join("versions").join(&sha[..2]).join(sha)
}

/// Every file under `dir`, relative, sorted.
fn tree(dir: &Path) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                out.insert(e.path().strip_prefix(dir).unwrap().to_path_buf());
            }
        }
    }
    out
}

/// Save `text` on top of the current revision, keeping the identity rows as they are.
fn save_text(p: &mut Project, text: &[u8]) -> i64 {
    let state = p.doc_state(DOC).unwrap();
    let rows = IdentityRows { blocks: state.rows, ..Default::default() };
    p.save(DOC, state.revision, &SaveRequest::new(text, rows), &SaveOptions::default()).unwrap().revision
}

fn manual<'a>(label: Option<&'a str>, revision: Option<i64>) -> NewVersion<'a> {
    NewVersion { kind: VersionKind::Manual, revision, label, origin: json!({}) }
}

#[test]
fn a_saved_text_can_be_read_back_byte_for_byte_after_the_file_changed() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    // BOM, CRLF, a lone Latin-1 byte and a NUL: nothing here is valid UTF-8 text, all of it must survive.
    let odd: Vec<u8> = [&[0xEF, 0xBB, 0xBF][..], b"EXT. RUE\r\n\r\n", &[0xE9, 0xFF, 0x00], b"\r\nfin"].concat();
    assert_eq!(save_text(&mut p, &new_text()), 2);
    assert_eq!(save_text(&mut p, &odd), 3);
    fs::write(dir.path().join(REL), b"someone else was here").unwrap();

    let revisions = p.revisions(DOC).unwrap();
    let versions = p.versions(DOC).unwrap();
    assert_eq!(versions.iter().map(|v| v.revision).collect::<Vec<_>>(), [Some(1), Some(2), Some(3)]);
    for (v, r) in versions.iter().zip(&revisions) {
        assert_eq!(
            (v.kind, v.pinned, v.text_kept, v.text_sha256.as_str(), v.text_size),
            (VersionKind::Checkpoint, false, true, r.text_sha256.as_str(), r.text_size)
        );
    }
    let want = [old_text(), new_text(), odd];
    for (v, text) in versions.iter().zip(&want) {
        assert_eq!(p.read_version_text(v.version_id).unwrap().as_deref(), Some(text.as_slice()));
        assert_eq!(p.read_text(&v.text_sha256).unwrap().as_deref(), Some(text.as_slice()), "a revision joins its text by hash");
    }
    assert!(p.verify_versions().unwrap().is_empty());
}

#[test]
fn identical_text_saves_share_one_blob_and_two_rows() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    save_text(&mut p, &new_text());
    save_text(&mut p, &old_text());

    let versions = p.versions(DOC).unwrap();
    assert_eq!(versions.len(), 3);
    let same: Vec<_> = versions.iter().filter(|v| v.text_sha256 == sha256_hex(&old_text())).map(|v| v.revision).collect();
    assert_eq!(same, [Some(1), Some(3)], "two rows name the same text");
    assert_eq!(tree(&dir.path().join("versions")).len(), 2, "one file per distinct text");
}

#[test]
fn a_save_that_leaves_the_text_alone_adds_no_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let before = tree(&dir.path().join("versions"));
    let patch = patch("n9", None, Some(json!({"v": 9})));
    let req = SaveRequest::new(old_text(), old_rows()).with_patches(vec![patch]);
    assert_eq!(p.save(DOC, 1, &req, &SaveOptions::default()).unwrap().revision, 2);

    assert_eq!(p.versions(DOC).unwrap().len(), 1, "revision 2 changed notes only; revision 1 holds the text");
    assert_eq!(tree(&dir.path().join("versions")), before);
}

#[test]
fn versions_live_outside_assets_and_backups() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    save_text(&mut p, &new_text());
    let sha = sha256_hex(&new_text());
    assert!(blob_path(dir.path(), &sha).is_file());
    assert!(tree(&dir.path().join("assets")).is_empty(), "version texts are not media: a media cleanup must not see them");
    assert!(tree(&dir.path().join("backups/texts")).is_empty(), "and not disposable backups");
}

#[test]
fn a_recorded_version_keeps_its_kind_label_pin_and_origin() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let draft = b"unsaved session text\r\n".to_vec();

    let m = p.record_version(DOC, &old_text(), &manual(Some("Premier jet"), Some(1))).unwrap();
    assert_eq!((m.kind, m.pinned, m.label.as_deref(), m.revision), (VersionKind::Manual, true, Some("Premier jet"), Some(1)));
    let restore = NewVersion { kind: VersionKind::BeforeRestore, revision: None, label: None, origin: json!({}) };
    let r = p.record_version(DOC, &draft, &restore).unwrap();
    assert_eq!((r.kind, r.pinned, r.revision), (VersionKind::BeforeRestore, true, None));
    let ai = NewVersion { kind: VersionKind::BeforeAi, revision: None, label: None, origin: json!({"proposal_id": "p-1"}) };
    let a = p.record_version(DOC, &draft, &ai).unwrap();
    assert_eq!((a.pinned, a.origin.clone()), (false, json!({"proposal_id": "p-1"})));

    assert_eq!(p.read_version_text(r.version_id).unwrap().as_deref(), Some(draft.as_slice()));
    assert_eq!(r.text_sha256, a.text_sha256, "the same bytes are one blob");
    assert_eq!(p.versions(DOC).unwrap().len(), 4);

    p.set_version_label(m.version_id, Some("Version pour Marie")).unwrap();
    assert_eq!(p.version(m.version_id).unwrap().unwrap().label.as_deref(), Some("Version pour Marie"));
    p.set_version_label(m.version_id, None).unwrap();
    assert_eq!(p.version(m.version_id).unwrap().unwrap().label, None);
}

#[test]
fn recording_a_version_refuses_what_a_save_alone_may_create_or_what_does_not_exist() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let checkpoint = NewVersion { kind: VersionKind::Checkpoint, ..manual(None, Some(1)) };
    assert!(matches!(p.record_version(DOC, b"x", &checkpoint), Err(Error::Invalid(_))));
    assert!(matches!(p.record_version(DOC, b"x", &manual(None, Some(2))), Err(Error::Invalid(_))), "revision 2 was never saved");
    assert!(matches!(p.record_version(DOC, b"not revision 1", &manual(None, Some(1))), Err(Error::Invalid(_))), "text of another revision");
    assert!(matches!(p.record_version("nope", b"x", &manual(None, None)), Err(Error::UnknownDocument(_))));
    for label in ["", "a\nb", &"x".repeat(201)] {
        assert!(matches!(p.record_version(DOC, b"x", &manual(Some(label), None)), Err(Error::Invalid(_))), "{label:?}");
    }
    let big = NewVersion { origin: json!({"k": "x".repeat(5000)}), ..manual(None, None) };
    assert!(matches!(p.record_version(DOC, b"x", &big), Err(Error::TooLarge { what: "version origin", .. })));
    p.set_limits(Limits { max_text_bytes: 3, ..Limits::default() });
    assert!(matches!(p.record_version(DOC, b"four", &manual(None, None)), Err(Error::TooLarge { what: "version text", .. })));
    assert_eq!(p.versions(DOC).unwrap().len(), 1, "nothing was recorded");
    assert!(matches!(p.set_version_label(999, Some("x")), Err(Error::Invalid(_))));
}

#[test]
fn a_version_row_cannot_be_deleted_or_re_pointed() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let m = p.record_version(DOC, &old_text(), &manual(Some("keep"), Some(1))).unwrap();
    let conn = db(dir.path());
    let refused = |sql: &str| conn.execute(sql, [m.version_id]).unwrap_err().to_string();
    let rows = || -> String {
        let sql = "SELECT json_group_array(json_array(version_id, doc_id, revision, kind, label, pinned, text_sha256, text_size, codec, taken_at_ms, origin_json, text_kept)) FROM script_versions";
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    };
    let before = rows();

    // REPLACE deletes a colliding row without firing the DELETE trigger: a colliding insert must change nothing.
    let columns = "doc_id, revision, kind, text_sha256, text_size, codec, taken_at_ms";
    let zero = "hex(zeroblob(32)), 0, 'x', 0";
    for sql in [
        format!("INSERT OR REPLACE INTO script_versions(version_id, {columns}) VALUES (?1, 'doc1', 1, 'manual', {zero})"),
        format!("REPLACE INTO script_versions(version_id, {columns}) VALUES (?1, 'doc1', 1, 'manual', {zero})"),
        format!("INSERT OR REPLACE INTO script_versions({columns}) SELECT 'doc1', 1, 'checkpoint', {zero} WHERE ?1 IS NOT NULL"),
        format!("REPLACE INTO script_versions({columns}) SELECT 'doc1', 1, 'checkpoint', {zero} WHERE ?1 IS NOT NULL"),
    ] {
        assert_eq!(conn.execute(&sql, [m.version_id]).unwrap(), 0, "{sql}");
        assert_eq!(rows(), before, "{sql}");
    }

    assert!(refused("DELETE FROM script_versions WHERE version_id = ?1").contains("never deleted"));
    assert!(refused("DELETE FROM script_versions WHERE ?1 IS NOT NULL").contains("never deleted"));
    for column in [
        "text_sha256 = hex(zeroblob(32))",
        "text_size = 1",
        "kind = 'checkpoint'",
        "revision = 2",
        "doc_id = 'other'",
        "codec = 'x'",
        "taken_at_ms = 0",
        "origin_json = '{}'",
        "version_id = 99",
        "rowid = 99",
        "_rowid_ = 99",
        "oid = 99",
    ] {
        assert!(refused(&format!("UPDATE script_versions SET {column} WHERE version_id = ?1")).contains("keeps its text identity"), "{column}");
    }
    // A rowid alias is the primary key: OR REPLACE on it would delete the other row past the DELETE trigger.
    let other = p.record_version(DOC, &old_text(), &manual(Some("second"), Some(1))).unwrap();
    assert_ne!(other.version_id, m.version_id);
    let before = rows();
    let sql = format!("UPDATE OR REPLACE script_versions SET rowid = {} WHERE version_id = ?1", m.version_id);
    assert!(conn.execute(&sql, [other.version_id]).unwrap_err().to_string().contains("keeps its text identity"));
    assert_eq!(rows(), before);
    // The same value is refused too: a trigger on the column cannot tell, and that is the safe side.
    assert!(refused("UPDATE script_versions SET text_sha256 = text_sha256 WHERE version_id = ?1").contains("keeps its text identity"));
    conn.execute("UPDATE script_versions SET label = 'renamed', pinned = 0, text_kept = 0 WHERE version_id = ?1", [m.version_id]).unwrap();
    assert!(!p.version(m.version_id).unwrap().unwrap().text_kept);
    assert_eq!(p.read_version_text(m.version_id).unwrap(), None, "a text the row gave up reads as gone");
}

// -- crash recovery ---------------------------------------------------------

/// A crash after the journal commit, before the version blob: recovery must still produce it.
fn crash_at(dir: &Path, step: Step) {
    let mut p = seeded(dir);
    p.inject_fault(Some(Fault { at: step, mode: FaultMode::Error }));
    let req = new_request(new_rows(), Some(json!({"v": 1})));
    assert!(matches!(p.save(DOC, 1, &req, &SaveOptions::default()), Err(Error::Injected(s)) if s == step));
}

#[test]
fn recovery_writes_the_blob_a_crash_took_and_is_idempotent() {
    for step in [Step::JournalCommitted, Step::TempWritten, Step::TempSynced, Step::Renamed, Step::DirSynced] {
        let dir = tempfile::tempdir().unwrap();
        crash_at(dir.path(), step);
        assert!(!blob_path(dir.path(), &sha256_hex(&new_text())).exists(), "{step:?}: the blob is written by completion, after the file");

        let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        p.recover().unwrap();
        assert_eq!(p.read_text(&sha256_hex(&new_text())).unwrap().as_deref(), Some(new_text().as_slice()), "{step:?}");
        let rows: Vec<_> = p.versions(DOC).unwrap().iter().map(|v| v.revision).collect();
        assert_eq!(rows, [Some(1), Some(2)], "{step:?}: one checkpoint per revision");
        assert!(p.recover().unwrap().actions.is_empty());
        assert_eq!(p.versions(DOC).unwrap().len(), 2);
    }
}

#[test]
fn recovery_rewrites_a_missing_or_damaged_blob_it_finds_on_replay() {
    let new_sha = sha256_hex(&new_text());
    for damage in ["missing", "garbled", "another text under the name"] {
        let dir = tempfile::tempdir().unwrap();
        crash_at(dir.path(), Step::BeforeCommit);
        let blob = blob_path(dir.path(), &new_sha);
        assert!(blob.is_file(), "the blob precedes transaction B");
        match damage {
            "missing" => fs::remove_file(&blob).unwrap(),
            "garbled" => fs::write(&blob, b"not a blob at all").unwrap(),
            _ => fs::copy(blob_path(dir.path(), &sha256_hex(&old_text())), &blob).map(|_| ()).unwrap(),
        }
        let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        let report = p.recover().unwrap();
        assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), [RecoveryAction::Finished], "{damage}");
        assert_eq!(p.read_text(&new_sha).unwrap().as_deref(), Some(new_text().as_slice()), "{damage}");
        assert!(p.verify_versions().unwrap().is_empty(), "{damage}");
    }
}

#[test]
fn a_crash_before_the_journal_commits_keeps_no_new_version() {
    for step in [Step::Validated, Step::BackupWritten, Step::JournalBeforeCommit] {
        let dir = tempfile::tempdir().unwrap();
        crash_at(dir.path(), step);
        let p = reopen(dir.path());
        assert_eq!(p.versions(DOC).unwrap().len(), 1, "{step:?}");
        assert!(!blob_path(dir.path(), &sha256_hex(&new_text())).exists(), "{step:?}");
    }
}

#[test]
fn a_failed_blob_write_leaves_a_save_that_recovery_completes_without_losing_the_version() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    // A file where the folder belongs: the file replace succeeds, then keeping the text cannot.
    fs::remove_dir_all(dir.path().join("versions")).unwrap();
    fs::write(dir.path().join("versions"), b"in the way").unwrap();
    let req = new_request(new_rows(), Some(json!({"v": 1})));
    assert!(matches!(p.save(DOC, 1, &req, &SaveOptions::default()), Err(Error::Io(_))));
    assert_eq!(read_target(dir.path()), Some(new_text()), "the journaled save did reach the file");
    assert!(p.pending_save(DOC).unwrap().is_some(), "and the journal is still there");
    drop(p);

    fs::remove_file(dir.path().join("versions")).unwrap();
    let p = reopen(dir.path());
    assert_eq!(p.doc_state(DOC).unwrap().revision, 2);
    assert_eq!(p.read_text(&sha256_hex(&new_text())).unwrap().as_deref(), Some(new_text().as_slice()));
}

// -- migration and older builds ---------------------------------------------

#[test]
fn packages_from_schema_1_and_2_migrate_to_3_and_keep_their_data_and_a_backup() {
    for from in [1usize, 2] {
        let dir = tempfile::tempdir().unwrap();
        package_at_schema(dir.path(), &MIGRATIONS[..from]);
        assert_eq!(schema::user_version(&db(dir.path())).unwrap(), from as u32);

        let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
        assert_eq!(p.db_user_version().unwrap(), 3, "from {from}");
        assert_eq!(p.manifest().last_written_by.db_user_version, 3);
        p.recover().unwrap();
        assert_eq!(p.doc_state(DOC).unwrap().rows, old_rows().blocks);
        assert_eq!(p.side_row(NOTES, "n1").unwrap(), side_after_old().0);
        assert_eq!(p.revisions(DOC).unwrap().len(), 1);
        assert!(p.versions(DOC).unwrap().is_empty(), "revisions saved before schema 3 have no kept text");
        assert_eq!(p.read_text(&sha256_hex(&old_text())).unwrap(), None);

        let backups: Vec<_> = fs::read_dir(dir.path().join("backups/db")).unwrap().flatten().collect();
        assert_eq!(backups.len(), 1, "one copy before the migration");
        let old = Connection::open(backups[0].path()).unwrap();
        assert_eq!(schema::user_version(&old).unwrap(), from as u32);
        let tables: i64 = old.query_row("SELECT count(*) FROM sqlite_master WHERE name = 'script_versions'", [], |r| r.get(0)).unwrap();
        assert_eq!(tables, 0, "the copy is the old schema");

        // The next save keeps the text it makes current, and revision 1 stays a hash-only revision.
        assert_eq!(save_text(&mut p, &new_text()), 2);
        let versions = p.versions(DOC).unwrap();
        assert_eq!(versions.iter().map(|v| v.revision).collect::<Vec<_>>(), [Some(2)]);
        assert_eq!(p.read_version_text(versions[0].version_id).unwrap().as_deref(), Some(new_text().as_slice()));
    }
}

#[test]
fn a_migration_to_schema_3_that_fails_after_any_statement_rolls_back_completely() {
    for after_statements in 1..=7 {
        let dir = tempfile::tempdir().unwrap();
        package_at_schema(dir.path(), &MIGRATIONS[..2]);
        let fault = storycraft_project::MigrationFault { after_statements, mode: FaultMode::Error };
        let err = Project::open(dir.path(), &OpenOptions { migration_fault: Some(fault), ..OpenOptions::default() }).err().expect("must fail");
        assert!(matches!(err, Error::MigrationFailed { to: 3, step, .. } if step == after_statements), "{err:?}");

        let conn = db(dir.path());
        assert_eq!(schema::user_version(&conn).unwrap(), 2);
        let objects: i64 = conn.query_row("SELECT count(*) FROM sqlite_master WHERE name LIKE 'script_versions%'", [], |r| r.get(0)).unwrap();
        assert_eq!(objects, 0, "table, indexes and triggers all rolled back after {after_statements} statements");
        drop(conn);
        assert_eq!(Project::open(dir.path(), &OpenOptions::default()).unwrap().db_user_version().unwrap(), 3);
    }
}

#[test]
fn a_build_that_only_knows_schema_2_keeps_a_v3_package_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    save_text(&mut p, &new_text());
    drop(p);
    let (db_before, files_before) = (fs::read(dir.path().join(DB_FILE)).unwrap(), tree(dir.path()));
    let v2_build = OpenOptions { migrations: &MIGRATIONS[..2], ..OpenOptions::default() };

    let err = Project::open(dir.path(), &v2_build).err().expect("must refuse to write");
    assert!(matches!(err, Error::NewerSchema { found: 3, supported: 2 }), "{err:?}");
    assert_eq!((fs::read(dir.path().join(DB_FILE)).unwrap(), tree(dir.path())), (db_before.clone(), files_before.clone()), "not a byte written");

    let mut ro = Project::open(dir.path(), &OpenOptions { read_only: true, ..v2_build }).unwrap();
    assert_eq!(ro.db_user_version().unwrap(), 3);
    assert_eq!(ro.doc_state(DOC).unwrap().revision, 2);
    assert_eq!(ro.versions(DOC).unwrap().len(), 2, "what it can read, it reads");
    assert!(matches!(ro.recover(), Err(Error::ReadOnlyProject)));
    assert!(matches!(ro.save(DOC, 2, &follow_up(&[]), &SaveOptions::default()), Err(Error::ReadOnlyProject)));
    assert!(matches!(ro.record_version(DOC, b"x", &manual(None, None)), Err(Error::ReadOnlyProject)));
    assert!(matches!(ro.set_version_label(1, Some("x")), Err(Error::ReadOnlyProject)));
    assert!(matches!(ro.rebuild_versions_index(), Err(Error::ReadOnlyProject)));
    drop(ro);
    assert_eq!(
        (fs::read(dir.path().join(DB_FILE)).unwrap(), tree(dir.path())),
        (db_before, files_before),
        "a read-only session leaves the package as it was"
    );
}

// -- integrity and the index ------------------------------------------------

#[test]
fn verify_versions_reports_missing_corrupt_and_swapped_blobs() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    save_text(&mut p, &new_text());
    save_text(&mut p, b"third text\r\n");
    assert!(p.verify_versions().unwrap().is_empty());

    let (a, b, c) = (sha256_hex(&old_text()), sha256_hex(&new_text()), sha256_hex(b"third text\r\n"));
    fs::remove_file(blob_path(dir.path(), &a)).unwrap();
    fs::write(blob_path(dir.path(), &b), b"SCV\x01 garbage").unwrap();
    fs::copy(blob_path(dir.path(), &b), blob_path(dir.path(), &c)).unwrap();
    // `b` and `c` now hold the same garbage: both fail, differently named, neither is a hash match.
    let mut problems = p.verify_versions().unwrap();
    problems.sort_by_key(|x| format!("{x:?}"));
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems.contains(&VersionProblem::Missing { sha256: a.clone() }));
    assert!(problems.iter().all(|x| matches!(x, VersionProblem::Missing { .. } | VersionProblem::Corrupt { .. })));
    assert_eq!(p.read_text(&a).unwrap(), None, "missing reads as gone");
    assert!(matches!(p.read_text(&b), Err(Error::Invalid(_))), "damage is an error, never other bytes");

    // A sound blob under the wrong name is a hash mismatch, not a corrupt file.
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    save_text(&mut p, &new_text());
    fs::copy(blob_path(dir.path(), &sha256_hex(&new_text())), blob_path(dir.path(), &sha256_hex(&old_text()))).unwrap();
    assert_eq!(p.verify_versions().unwrap(), [VersionProblem::HashMismatch { sha256: sha256_hex(&old_text()), found: sha256_hex(&new_text()) }]);
    assert!(matches!(p.read_text(&sha256_hex(&old_text())), Err(Error::Invalid(_))));
}

/// A 64-character "hash" that climbs out of `<package>/versions/<xx>/`: it names a file beside the package.
fn traversal_sha(name: &str) -> String {
    let head = format!("../{name}");
    format!("{head}{}", "a".repeat(64 - head.len()))
}

#[test]
fn a_hash_that_climbs_out_of_the_package_is_never_read_by_verify_or_rebuild() {
    let outer = tempfile::tempdir().unwrap();
    let pkg = outer.path().join("pkg");
    let p = seeded(&pkg);
    let bad = traversal_sha("outside-");
    // A sound blob beside the package: following the hash would find it and report a mismatch or add a row.
    fs::copy(blob_path(&pkg, &sha256_hex(&old_text())), outer.path().join(&bad[3..])).unwrap();
    drop(p);
    let conn = db(&pkg);
    let sql = "INSERT INTO script_versions(doc_id, kind, text_sha256, text_size, codec, taken_at_ms) VALUES ('doc1', 'manual', ?1, 0, 'x', 0)";
    conn.execute(sql, [&bad]).unwrap();
    conn.execute(
        "INSERT INTO revisions(doc_id, revision, save_id, text_sha256, text_size, created_at_ms, side_json) VALUES ('doc1', 5, 's', ?1, 0, 0, '{}')",
        [&bad],
    )
    .unwrap();
    drop(conn);

    let mut p = reopen(&pkg);
    let problems = p.verify_versions().unwrap();
    assert!(
        matches!(&problems[..], [VersionProblem::Corrupt { sha256, reason }] if *sha256 == bad && reason.contains("lowercase hex")),
        "{problems:?}"
    );
    assert_eq!(p.rebuild_versions_index().unwrap(), 0);
    assert_eq!(p.versions(DOC).unwrap().len(), 2, "no row came from a file outside versions/");
    assert!(matches!(p.read_text(&bad), Err(Error::Invalid(_))));
}

#[test]
fn a_file_too_big_to_be_a_deflated_text_is_refused_without_being_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let sha = sha256_hex(&old_text());
    p.set_limits(Limits { max_text_bytes: 1000, ..Limits::default() });
    fs::write(blob_path(dir.path(), &sha), vec![0u8; 5000]).unwrap();

    assert!(matches!(p.read_text(&sha), Err(Error::Invalid(m)) if m.contains("more than a text can deflate to")));
    let problems = p.verify_versions().unwrap();
    assert!(matches!(&problems[..], [VersionProblem::Corrupt { reason, .. }] if reason.contains("5000 bytes")), "{problems:?}");
}

#[test]
fn a_blob_that_inflates_past_the_text_cap_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    let zeros = vec![b'0'; 1 << 20];
    p.save(DOC, 0, &SaveRequest::new(zeros.clone(), IdentityRows::default()), &SaveOptions::default()).unwrap();
    let blob = blob_path(dir.path(), &sha256_hex(&zeros));
    assert!(fs::metadata(&blob).unwrap().len() < 4096, "a megabyte of one byte deflates to almost nothing");

    p.set_limits(Limits { max_text_bytes: 1000, ..Limits::default() });
    assert!(matches!(p.read_text(&sha256_hex(&zeros)), Err(Error::Invalid(m)) if m.contains("cap")));
    assert!(matches!(p.verify_versions().unwrap()[..], [VersionProblem::Corrupt { .. }]));
}

#[test]
fn restoring_a_v2_snapshot_rebuilds_the_index_from_blob_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    save_text(&mut p, &new_text());
    save_text(&mut p, &new_text()); // same text again: no row, so nothing to rebuild for revision 3
    save_text(&mut p, b"fourth\r\n");
    p.record_version(DOC, &old_text(), &manual(Some("lost with the index"), Some(1))).unwrap();
    let before: Vec<_> =
        p.versions(DOC).unwrap().into_iter().filter(|v| v.kind == VersionKind::Checkpoint).map(|v| (v.revision, v.text_sha256)).collect();
    assert_eq!(before.len(), 3);
    drop(p);

    // A database from before schema 3 has revisions and no index; the blobs are still in `versions/`.
    let conn = db(dir.path());
    conn.execute_batch("DROP TABLE script_versions").unwrap();
    conn.pragma_update(None, "user_version", 2).unwrap();
    drop(conn);

    let mut p = reopen(dir.path());
    assert_eq!(p.db_user_version().unwrap(), 3, "the migration brings an empty index");
    assert!(p.versions(DOC).unwrap().is_empty());
    assert_eq!(p.rebuild_versions_index().unwrap(), 3);
    let after: Vec<_> = p.versions(DOC).unwrap().into_iter().map(|v| (v.revision, v.text_sha256)).collect();
    assert_eq!(after, before);
    assert_eq!(p.rebuild_versions_index().unwrap(), 0, "running it again changes nothing");
    assert!(p.verify_versions().unwrap().is_empty());
}

#[test]
fn rebuilding_skips_revisions_whose_text_was_never_kept() {
    let dir = tempfile::tempdir().unwrap();
    package_at_schema(dir.path(), &MIGRATIONS[..2]);
    let mut p = reopen(dir.path());
    save_text(&mut p, &new_text());
    assert_eq!(p.rebuild_versions_index().unwrap(), 0, "revision 1 has no blob; revision 2 already has its row");
    assert_eq!(p.versions(DOC).unwrap().len(), 1);
}

// -- budget -----------------------------------------------------------------

/// 5 000 blocks, about 280 KiB: the reference document of ADR-003 section 17. A 3 000-word pseudo
/// vocabulary keeps the text about as hard to deflate as French prose (a 16-word one is 6 times easier).
fn reference_text(seed: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |n: usize| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) as usize % n
    };
    let words: Vec<String> = (0..3000).map(|_| (0..3 + next(7)).map(|_| char::from(b'a' + next(26) as u8)).collect()).collect();
    let mut x2 = seed as u64 + 1;
    let mut out = String::with_capacity(300_000);
    for block in 0..5000 {
        if block % 10 == 0 {
            out.push_str(
                "
INT. CAFE - JOUR

",
            );
        }
        for _ in 0..7 + block % 5 {
            x2 = x2.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            out.push_str(&words[(x2 >> 33) as usize % words.len()]);
            out.push(' ');
        }
        out.push_str(
            "

",
        );
    }
    out.into_bytes()
}

/// `cargo test -p storycraft-project --test versions -- --ignored --nocapture`: the number behind the 100 ms budget.
#[test]
#[ignore = "timing: run by hand, the figure goes in the PR"]
fn the_reference_document_saves_under_the_budget_with_its_version_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    let mut times = Vec::new();
    for i in 0..31 {
        let text = reference_text(i);
        let start = std::time::Instant::now();
        let state = p.doc_state(DOC).unwrap();
        let rows = IdentityRows { blocks: state.rows, ..Default::default() };
        p.save(DOC, state.revision, &SaveRequest::new(text.clone(), rows), &SaveOptions::default()).unwrap();
        if i > 0 {
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        if i == 30 {
            let blob = fs::metadata(blob_path(dir.path(), &sha256_hex(&text))).unwrap().len();
            println!("text {} bytes, blob {blob} bytes", text.len());
        }
    }
    times.sort_by(f64::total_cmp);
    println!("save median {:.1} ms, p95 {:.1} ms, max {:.1} ms", times[times.len() / 2], times[times.len() * 95 / 100], times[times.len() - 1]);
    assert!(times[times.len() / 2] < 100.0, "ADR-003 section 17.9: the reference save stays under 100 ms median");
}

// -- manual pruning (D-019 b) -----------------------------------------------

/// Three saved texts (versions 1 to 3, text 3 the newest) and their version ids.
fn three_texts(dir: &Path) -> (Project, [i64; 3]) {
    let mut p = seeded(dir);
    save_text(&mut p, &new_text());
    save_text(&mut p, b"third text\r\n");
    let ids: Vec<i64> = p.versions(DOC).unwrap().iter().map(|v| v.version_id).collect();
    (p, [ids[0], ids[1], ids[2]])
}

fn refusals(plan: &storycraft_project::PrunePlan) -> Vec<(i64, PruneRefusal)> {
    plan.refused.iter().map(|r| (r.version_id, r.why)).collect()
}

#[test]
fn prune_never_touches_pinned_or_newest() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, [v1, v2, v3]) = three_texts(dir.path());
    p.set_version_pinned(v1, true).unwrap();
    let named = p.record_version(DOC, b"third text\r\n", &manual(Some("keep"), Some(3))).unwrap();
    assert!(named.pinned, "a named version is born pinned");

    let plan = p.plan_prune(&[v1, v2, v3, named.version_id]).unwrap();
    assert_eq!(plan.rows, [v2, v3], "v3 is no longer the newest once a later version exists");
    assert_eq!(refusals(&plan), [(v1, PruneRefusal::Pinned), (named.version_id, PruneRefusal::Pinned)]);

    p.set_version_pinned(named.version_id, false).unwrap();
    let plan = p.plan_prune(&[named.version_id, v1]).unwrap();
    assert_eq!(refusals(&plan), [(named.version_id, PruneRefusal::Newest), (v1, PruneRefusal::Pinned)]);
    assert!(plan.rows.is_empty() && plan.freed_bytes == 0, "refusing everything frees nothing");
    assert_eq!(p.prune(&plan).unwrap().rows, 0, "an empty plan is a no-op, not an error");
    assert!(p.versions(DOC).unwrap().iter().all(|v| v.text_kept), "nothing was pruned");
    assert_eq!(refusals(&p.plan_prune(&[999]).unwrap()), [(999, PruneRefusal::Unknown)]);
}

#[test]
fn a_blob_shared_by_a_kept_row_is_not_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    save_text(&mut p, &new_text());
    save_text(&mut p, &old_text());
    save_text(&mut p, b"fourth text\r\n");
    let ids: Vec<i64> = p.versions(DOC).unwrap().iter().map(|v| v.version_id).collect();
    let old = sha256_hex(&old_text());

    let plan = p.plan_prune(&[ids[0]]).unwrap();
    assert_eq!(plan.rows, [ids[0]]);
    assert!(plan.freed.is_empty() && plan.freed_bytes == 0, "version 3 still holds this text");
    assert_eq!(plan.shared.iter().map(|t| t.sha256.as_str()).collect::<Vec<_>>(), [old.as_str()]);
    let report = p.prune(&plan).unwrap();
    assert_eq!((report.rows, report.texts_deleted, report.bytes_freed), (1, 0, 0));
    assert!(blob_path(dir.path(), &old).is_file());
    assert_eq!(p.read_version_text(ids[2]).unwrap().as_deref(), Some(old_text().as_slice()), "the kept row still reads its text");
    assert_eq!(p.read_version_text(ids[0]).unwrap(), None);
    assert!(p.verify_versions().unwrap().is_empty());

    let plan = p.plan_prune(&[ids[2]]).unwrap();
    assert_eq!(plan.freed.iter().map(|t| t.sha256.as_str()).collect::<Vec<_>>(), [old.as_str()], "the last row to give it up frees it");
    assert!(plan.freed_bytes > 0 && plan.shared.is_empty());
    assert_eq!(p.prune(&plan).unwrap().texts_deleted, 1);
    assert!(!blob_path(dir.path(), &old).exists());
    assert!(p.verify_versions().unwrap().is_empty(), "no kept row names the file any more");
}

#[test]
fn a_stale_plan_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, [v1, v2, _]) = three_texts(dir.path());
    let plan = p.plan_prune(&[v1, v2]).unwrap();
    assert_eq!(plan.rows, [v1, v2]);

    p.set_version_pinned(v2, true).unwrap();
    assert!(matches!(p.prune(&plan), Err(Error::Invalid(m)) if m.contains("stale")), "a row was pinned after the plan was shown");
    assert!(p.versions(DOC).unwrap().iter().all(|v| v.text_kept), "a refused plan prunes nothing, not even its still-valid rows");
    assert!(blob_path(dir.path(), &sha256_hex(&old_text())).is_file());

    p.set_version_pinned(v2, false).unwrap();
    let plan = p.plan_prune(&[v1, v2]).unwrap();
    p.prune(&plan).unwrap();
    assert!(matches!(p.prune(&plan), Err(Error::Invalid(m)) if m.contains("stale")), "the same plan twice");
}

#[test]
fn a_pruned_text_keeps_its_row_and_revision() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, [v1, ..]) = three_texts(dir.path());
    let (rows_before, revisions_before) = (p.versions(DOC).unwrap(), p.revisions(DOC).unwrap());
    let plan = p.plan_prune(&[v1]).unwrap();
    let report = p.prune(&plan).unwrap();
    assert_eq!((report.rows, report.texts_deleted), (1, 1));

    let rows_after = p.versions(DOC).unwrap();
    assert_eq!(rows_after.len(), rows_before.len());
    assert!(!rows_after[0].text_kept);
    assert_eq!(VersionRecord { text_kept: true, ..rows_after[0].clone() }, rows_before[0], "only the text flag moved");
    assert_eq!(rows_after[1..], rows_before[1..]);
    assert_eq!(p.revisions(DOC).unwrap(), revisions_before, "the history line stays");
    assert_eq!(p.read_text(&rows_before[0].text_sha256).unwrap(), None);
    assert!(db(dir.path()).execute("DELETE FROM script_versions WHERE version_id = ?1", [v1]).is_err(), "a pruned row is still never deleted");
    assert_eq!(refusals(&p.plan_prune(&[v1]).unwrap()), [(v1, PruneRefusal::AlreadyPruned)]);
}

#[test]
fn a_crash_between_update_and_unlink_leaves_an_orphan_only() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, [v1, v2, v3]) = three_texts(dir.path());
    let (old, aside) = (sha256_hex(&old_text()), dir.path().join("kept-aside"));
    // A folder where the file belongs: the deletion fails after the rows are committed, as a crash would stop it.
    fs::rename(blob_path(dir.path(), &old), &aside).unwrap();
    fs::create_dir_all(blob_path(dir.path(), &old).join("in the way")).unwrap();
    let plan = p.plan_prune(&[v1]).unwrap();
    assert!(matches!(p.prune(&plan), Err(Error::Io(_))));
    drop(p);

    let mut p = reopen(dir.path());
    assert!(!p.version(v1).unwrap().unwrap().text_kept, "the row update was committed first");
    for v in [v2, v3] {
        assert!(p.read_version_text(v).unwrap().is_some(), "every kept row still reads its text");
    }
    assert!(p.verify_versions().unwrap().is_empty(), "an orphan is not a damaged text");

    fs::remove_dir_all(blob_path(dir.path(), &old)).unwrap();
    fs::rename(&aside, blob_path(dir.path(), &old)).unwrap();
    assert!(p.collect_pruned_texts().unwrap().1 > 0, "a rerun collects the orphan");
    assert!(!blob_path(dir.path(), &old).exists());
    assert_eq!(p.collect_pruned_texts().unwrap(), (0, 0), "and only once");
    assert!(p.read_version_text(v3).unwrap().is_some());
}

#[test]
fn the_next_prune_of_another_row_collects_a_crash_orphan() {
    let dir = tempfile::tempdir().unwrap();
    let (mut p, [v1, v2, v3]) = three_texts(dir.path());
    let (old, aside) = (sha256_hex(&old_text()), dir.path().join("kept-aside"));
    fs::rename(blob_path(dir.path(), &old), &aside).unwrap();
    fs::create_dir_all(blob_path(dir.path(), &old).join("in the way")).unwrap();
    let plan = p.plan_prune(&[v1]).unwrap();
    assert!(matches!(p.prune(&plan), Err(Error::Io(_))));
    fs::remove_dir_all(blob_path(dir.path(), &old)).unwrap();
    fs::rename(&aside, blob_path(dir.path(), &old)).unwrap();

    let plan = p.plan_prune(&[v2]).unwrap();
    let report = p.prune(&plan).unwrap();
    assert_eq!(report.texts_deleted, 2, "the planned text and the orphan of the earlier crash");
    assert!(!blob_path(dir.path(), &old).exists());
    assert!(p.read_version_text(v3).unwrap().is_some());
}

#[test]
fn the_disk_weight_counts_every_blob_once_and_shrinks_after_a_prune() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    assert_eq!(p.versions_disk_bytes(), fs::metadata(blob_path(dir.path(), &sha256_hex(&old_text()))).unwrap().len());
    save_text(&mut p, &new_text());
    save_text(&mut p, &old_text());
    save_text(&mut p, b"fourth text\r\n");
    let all: u64 = tree(&dir.path().join("versions")).iter().map(|f| fs::metadata(dir.path().join("versions").join(f)).unwrap().len()).sum();
    assert_eq!(p.versions_disk_bytes(), all, "a text shared by two rows weighs once");

    let ids: Vec<i64> = p.versions(DOC).unwrap().iter().map(|v| v.version_id).collect();
    let plan = p.plan_prune(&[ids[1]]).unwrap();
    let report = p.prune(&plan).unwrap();
    assert!(report.bytes_freed > 0);
    assert_eq!(report.bytes_freed, plan.freed_bytes);
    assert_eq!(p.versions_disk_bytes(), all - report.bytes_freed);
    assert!(matches!(p.set_version_pinned(999, true), Err(Error::Invalid(_))));
    drop(p);
    let ro = Project::open(dir.path(), &OpenOptions { read_only: true, ..Default::default() }).unwrap();
    assert_eq!(ro.plan_prune(&[ids[0]]).unwrap().rows, [ids[0]], "planning is a pure read");
}
