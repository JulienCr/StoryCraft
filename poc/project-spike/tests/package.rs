//! Package layout, manifest and path rules.

mod common;

use std::fs;

use common::*;
use storycraft_project_spike::{Error, FORMAT_VERSION, IdentityRows, MANIFEST_FILE, Manifest, OpenOptions, Project, sha256_hex, validate_rel_path};

fn top_level(dir: &std::path::Path) -> Vec<String> {
    let mut top: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    top.sort();
    top
}

#[test]
fn rollback_journal_mode_leaves_one_database_file_even_while_open() {
    let expected = ["assets", "backups", "project.json", "scripts", "storycraft.sqlite"];
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    assert_eq!(p.journal_mode().unwrap(), "delete");
    p.save(DOC, 1, &new_text(), &new_rows(), &Default::default()).unwrap();
    // Connection still open after write transactions: WAL would show `-wal` and `-shm` here.
    assert_eq!(top_level(dir.path()), expected, "no -wal, -shm or -journal beside the open database");
    drop(p);

    let mut p = reopen(dir.path());
    assert_eq!(p.journal_mode().unwrap(), "delete", "the mode is set on every open, not remembered from creation");
    p.save(
        DOC,
        2,
        b"again
",
        &IdentityRows { tombstones: vec![], ..new_rows() },
        &Default::default(),
    )
    .unwrap();
    assert_eq!(top_level(dir.path()), expected);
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
    ] {
        assert!(validate_rel_path(bad).is_err(), "{bad:?} must be rejected");
    }
}

#[test]
fn two_paths_differing_only_by_case_collide() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    assert!(p.register_document("doc2", "scripts/PIECE.fountain").is_err());
}

#[test]
fn a_missing_database_is_reported_not_recreated() {
    let dir = tempfile::tempdir().unwrap();
    drop(create(dir.path()));
    fs::remove_file(dir.path().join("storycraft.sqlite")).unwrap();
    for read_only in [false, true] {
        let opts = OpenOptions { read_only, ..OpenOptions::default() };
        let err = Project::open(dir.path(), &opts).err().expect("must refuse");
        assert!(matches!(err, Error::Io(_)), "{err:?}");
    }
    assert!(!dir.path().join("storycraft.sqlite").exists());
}

#[test]
fn duplicate_tombstones_are_rejected_before_any_write() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    p.save(DOC, 0, &old_text(), &old_rows(), &Default::default()).unwrap();
    let mut rows = new_rows();
    rows.tombstones.push(rows.tombstones[0].clone());
    let err = p.save(DOC, 1, &new_text(), &rows, &Default::default()).err().expect("must refuse");
    assert!(matches!(err, Error::Invalid(_)), "{err:?}");
    assert_eq!(fs::read(dir.path().join(REL)).unwrap(), old_text());
}
