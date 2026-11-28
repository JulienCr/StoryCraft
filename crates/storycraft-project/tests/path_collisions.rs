//! A package that already holds two documents whose paths differ only by Unicode normalization
//! (registered before the collision key learned about it): it opens, nothing is touched, and the
//! collision is reported.

mod common;

use std::fs;

use common::*;
use rusqlite::Connection;
use storycraft_project::{DB_FILE, OpenOptions, Project};

const NFC: &str = "scripts/\u{e9}pisode.fountain";
const NFD: &str = "scripts/e\u{301}pisode.fountain";

/// A package whose database holds both spellings, the way an older build could have written it.
fn package_with_both_spellings(dir: &std::path::Path) {
    drop(create(dir));
    let conn = Connection::open(dir.join(DB_FILE)).unwrap();
    for (id, path) in [("doc-nfc", NFC), ("doc-nfd", NFD)] {
        conn.execute("INSERT INTO documents(doc_id, rel_path) VALUES (?1, ?2)", [id, path]).unwrap();
    }
}

#[test]
fn a_package_with_two_normalization_twins_opens_and_reports_them() {
    let dir = tempfile::tempdir().unwrap();
    package_with_both_spellings(dir.path());
    fs::write(dir.path().join("scripts/\u{e9}pisode.fountain"), b"kept as is\r\n").unwrap();
    let before: Vec<_> = Project::open(dir.path(), &OpenOptions::default()).unwrap().documents().unwrap();

    for read_only in [false, true] {
        let p = Project::open(dir.path(), &OpenOptions { read_only, ..OpenOptions::default() }).unwrap();
        let found = p.path_collisions().unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        let mut ids: Vec<&str> = found[0].documents.iter().map(|d| d.doc_id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["doc-nfc", "doc-nfd"]);
        assert_eq!(p.documents().unwrap(), before, "nothing was merged, renamed or dropped");
    }
    assert_eq!(fs::read(dir.path().join("scripts/\u{e9}pisode.fountain")).unwrap(), b"kept as is\r\n");
}

#[test]
fn a_package_without_twins_reports_no_collision() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    p.register_document("doc2", "scripts/\u{e9}pisode.fountain").unwrap();
    p.register_document("doc3", "scripts/episode.fountain").unwrap();
    assert!(p.path_collisions().unwrap().is_empty());
}
