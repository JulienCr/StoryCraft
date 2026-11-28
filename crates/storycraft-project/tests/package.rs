//! Package layout, manifest, journal mode and path rules.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use rusqlite::Connection;
use storycraft_project::{DB_FILE, Error, FORMAT_VERSION, MANIFEST_FILE, Manifest, OpenOptions, Project, SaveOptions, sha256_hex, validate_rel_path};

fn top_level(dir: &Path) -> Vec<String> {
    let mut top: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    top.sort();
    top
}

const AT_REST: [&str; 7] = ["assets", "backups", "exports", "project.json", "scripts", "storycraft.sqlite", "versions"];

#[test]
fn a_new_package_has_the_adr_layout_and_a_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let p = create(dir.path());
    assert_eq!(top_level(dir.path()), AT_REST);
    assert!(dir.path().join("backups/db").is_dir() && dir.path().join("backups/texts").is_dir());
    let m = Manifest::read(&dir.path().join(MANIFEST_FILE)).unwrap();
    assert_eq!((m.format.as_str(), m.format_version, m.project_id.as_str(), m.name.as_str()), ("storycraft-project", 1, "proj-1", "Test"));
    assert_eq!(m.created_by.app, "storycraft");
    assert_eq!(m.created_by.db_user_version, 3);
    assert_eq!(m.documents.len(), 1);
    assert_eq!((m.documents[0].doc_id.as_str(), m.documents[0].path.as_str(), m.documents[0].sha256.clone()), (DOC, REL, None));
    assert!(!p.needs_recovery(), "a package that was just created has nothing to recover");
    let text = fs::read_to_string(dir.path().join(MANIFEST_FILE)).unwrap();
    assert!(!text.contains(dir.path().to_str().unwrap()), "no absolute path in the manifest (DATA-011)");
    drop(p);
    assert!(matches!(Project::create(dir.path(), "proj-2", "Again"), Err(Error::Invalid(_))), "never overwrite a package");
}

#[test]
fn rollback_journal_mode_leaves_one_database_file_even_while_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    assert_eq!(p.journal_mode().unwrap(), "delete");
    p.save(DOC, 1, &new_request(new_rows(), Some(serde_json::json!({"v": 1}))), &SaveOptions::default()).unwrap();
    // Connection still open after write transactions: WAL would show `-wal` and `-shm` here.
    assert_eq!(top_level(dir.path()), AT_REST, "no -wal, -shm or -journal beside the open database");
    drop(p);

    let mut p = reopen(dir.path());
    assert_eq!(p.journal_mode().unwrap(), "delete", "the mode is set on every open, not remembered from creation");
    p.save(DOC, 2, &follow_up(&new_rows().blocks), &SaveOptions::default()).unwrap();
    assert_eq!(top_level(dir.path()), AT_REST);
}

#[test]
fn a_database_left_in_wal_mode_is_switched_back_and_never_stays_wal() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    {
        // Another tool (or a future build) leaves the file in WAL mode; the mode lives in the file header.
        let conn = Connection::open(dir.path().join(DB_FILE)).unwrap();
        let mode: String = conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0)).unwrap();
        assert_eq!(mode, "wal");
    }
    let raw = Connection::open(dir.path().join(DB_FILE)).unwrap();
    assert_eq!(raw.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0)).unwrap(), "wal", "precondition: the file is WAL");
    drop(raw);

    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    assert_eq!(p.journal_mode().unwrap(), "delete", "opened as WAL would have kept `wal` here");
    p.recover().unwrap();
    p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()).unwrap();
    assert_eq!(top_level(dir.path()), AT_REST, "no -wal or -shm while the connection is open and has written");
    drop(p);
    let raw = Connection::open(dir.path().join(DB_FILE)).unwrap();
    assert_eq!(raw.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0)).unwrap(), "delete", "and the file stays delete");
}

#[test]
fn manifest_checkpoint_mirrors_the_database_and_keeps_unknown_fields() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let path = dir.path().join(MANIFEST_FILE);

    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["from_a_newer_minor_version"] = serde_json::json!({"keep": true});
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();

    let mut p = reopen(dir.path());
    p.write_manifest_checkpoint().unwrap();
    let m = Manifest::read(&path).unwrap();
    assert_eq!(m.format_version, FORMAT_VERSION);
    assert_eq!(m.project_id, "proj-1");
    assert_eq!(m.documents.len(), 1);
    assert_eq!(m.documents[0].path, REL);
    assert_eq!(m.documents[0].sha256.as_deref(), Some(sha256_hex(&old_text()).as_str()));
    assert_eq!(m.documents[0].size, Some(old_text().len() as u64));
    assert!(fs::read_to_string(&path).unwrap().contains("from_a_newer_minor_version"));
}

#[test]
fn a_newer_package_layout_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    drop(create(dir.path()));
    let path = dir.path().join(MANIFEST_FILE);
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["format_version"] = serde_json::json!(FORMAT_VERSION + 1);
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
    assert!(matches!(err, Error::NewerFormat { .. }), "{err:?}");
}

#[test]
fn a_manifest_that_is_not_ours_or_names_a_hostile_project_id_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    drop(create(dir.path()));
    let path = dir.path().join(MANIFEST_FILE);
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (field, value) in [("format", "something-else"), ("project_id", "../../outside")] {
        let mut v = original.clone();
        v[field] = serde_json::json!(value);
        fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
        let err = Project::open(dir.path(), &OpenOptions::default()).err().expect("must refuse");
        assert!(matches!(err, Error::Invalid(_)), "{field}: {err:?}");
    }
}

#[test]
fn document_paths_are_package_relative_and_portable() {
    for ok in ["scripts/piece.fountain", "scripts/saison-1/episode 01.fountain"] {
        validate_rel_path(ok).unwrap();
    }
    for bad in [
        "",
        "/etc/passwd",
        "scripts/../../x.fountain",
        "scripts\\a.fountain",
        "C:/x.fountain",
        "other/a.fountain",
        "scripts/CON.fountain",
        "scripts/a.fountain.",
        "scripts//a.fountain",
        "scripts/",
        "scripts/a:b.fountain",
        "scripts/draft?.fountain",
        "scripts/a<b>.fountain",
        "scripts/q\"uote.fountain",
        "scripts/pipe|.fountain",
        "scripts/star*.fountain",
        "scripts/draft.sc-tmp",
        "scripts/sub/Draft.SC-TMP",
        &format!("scripts/{}", "a".repeat(200)),
    ] {
        assert!(validate_rel_path(bad).is_err(), "{bad:?} must be rejected");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    assert!(p.register_document("doc9", "../escape.fountain").is_err());
    assert!(p.register_document("../doc", "scripts/ok.fountain").is_err());
}

#[test]
fn two_paths_or_ids_differing_only_by_case_collide() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    let err = p.register_document("doc2", "scripts/PIECE.fountain").unwrap_err();
    assert!(err.to_string().contains("already used"), "{err}");
    let err = p.register_document("DOC1", "scripts/other.fountain").unwrap_err();
    assert!(err.to_string().contains("collides"), "{err}");
    assert_eq!(p.documents().unwrap().len(), 1);
    p.register_document("doc3", "scripts/\u{c9}pisode.fountain").unwrap();
    let err = p.register_document("doc4", "scripts/\u{e9}pisode.fountain").unwrap_err();
    assert!(err.to_string().contains("already used"), "{err}");
    assert_eq!(p.documents().unwrap().len(), 2);
}

#[test]
fn two_paths_differing_only_by_unicode_normalization_collide() {
    let nfc = "scripts/\u{e9}pisode.fountain";
    let nfd = "scripts/e\u{301}pisode.fountain";
    for (first, second) in [(nfc, nfd), (nfd, nfc)] {
        let dir = tempfile::tempdir().unwrap();
        let mut p = create(dir.path());
        p.register_document("doc2", first).unwrap();
        let err = p.register_document("doc3", second).unwrap_err();
        assert!(err.to_string().contains("already used"), "{err}");
        assert_eq!(p.documents().unwrap().len(), 2);
        // Normalization and case together.
        let err = p.register_document("doc4", "scripts/E\u{301}PISODE.fountain").unwrap_err();
        assert!(err.to_string().contains("already used"), "{err}");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    p.register_document("doc2", "scripts/s\u{e9}rie.fountain").unwrap();
    let err = p.register_document("doc3", "scripts/se\u{301}rie.fountain/ep.fountain").unwrap_err();
    assert!(err.to_string().contains("overlaps"), "{err}");
    // Different letters stay different.
    p.register_document("doc4", "scripts/serie.fountain").unwrap();
}

#[test]
fn the_first_save_to_a_nested_path_creates_its_directories() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    p.register_document("doc2", "scripts/season/ep/one.fountain").unwrap();
    p.save("doc2", 0, &follow_up(&[]), &SaveOptions::default()).unwrap();
    assert_eq!(fs::read(dir.path().join("scripts/season/ep/one.fountain")).unwrap(), b"next\r\n");
}

#[test]
fn a_document_path_cannot_be_both_a_file_and_a_directory_of_another() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    p.register_document("doc2", "scripts/season.fountain").unwrap();
    for (id, path) in [("doc3", "scripts/season.fountain/episode.fountain"), ("doc4", "scripts/SEASON.fountain/x/y.fountain")] {
        let err = p.register_document(id, path).unwrap_err();
        assert!(err.to_string().contains("overlaps"), "{path}: {err}");
    }
    p.register_document("doc5", "scripts/arc/one.fountain").unwrap();
    let err = p.register_document("doc6", "scripts/arc").unwrap_err();
    assert!(err.to_string().contains("overlaps"), "{err}");
    p.register_document("doc7", "scripts/arc.fountain").unwrap();
    assert_eq!(p.documents().unwrap().len(), 4);
}

#[test]
fn a_missing_database_is_reported_not_recreated() {
    let dir = tempfile::tempdir().unwrap();
    drop(create(dir.path()));
    fs::remove_file(dir.path().join(DB_FILE)).unwrap();
    for read_only in [false, true] {
        let opts = OpenOptions { read_only, ..OpenOptions::default() };
        let err = Project::open(dir.path(), &opts).err().expect("must refuse");
        assert!(matches!(err, Error::Io(_)), "{err:?}");
    }
    assert!(!dir.path().join(DB_FILE).exists());
}

#[test]
fn the_package_can_be_copied_elsewhere_and_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let copy = tempfile::tempdir().unwrap();
    for e in fs::read_dir(dir.path()).unwrap().flatten() {
        let dest = copy.path().join(e.file_name());
        if e.path().is_dir() {
            fs::create_dir_all(&dest).unwrap();
            for f in walk(&e.path()) {
                let rel = f.strip_prefix(e.path()).unwrap();
                fs::create_dir_all(dest.join(rel).parent().unwrap()).unwrap();
                fs::copy(&f, dest.join(rel)).unwrap();
            }
        } else {
            fs::copy(e.path(), &dest).unwrap();
        }
    }
    let p = reopen(copy.path());
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    // Depending on the copy tool the mtime survives or not; the content never counts as an outside edit.
    assert!(!matches!(p.external_state(DOC).unwrap(), storycraft_project::ExternalState::Modified { .. }));
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() { out.extend(walk(&e.path())) } else { out.push(e.path()) }
    }
    out
}
