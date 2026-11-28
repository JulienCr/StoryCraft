#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use storycraft_project::{
    BlockRow, DerivedRow, IdentityRows, OpenOptions, Project, RetireReason, SaveOptions, SaveRequest, SideClass, SidePatch, TombstoneRow,
};

pub const DOC: &str = "doc1";
pub const REL: &str = "scripts/piece.fountain";
pub const NOTES: &str = "test_notes";
pub const DERIVED: &str = "test_derived";

pub fn fp(s: &str) -> String {
    format!("v1:{s}")
}

pub fn row(id: &str, fingerprint: &str, scene: &str) -> BlockRow {
    BlockRow { block_id: id.into(), fingerprint: fp(fingerprint), scene_id: Some(scene.into()), signature: None }
}

pub fn tombstone(id: &str, last_fingerprint: &str, merged_into: Option<&str>) -> TombstoneRow {
    TombstoneRow {
        block_id: id.into(),
        last_fingerprint: fp(last_fingerprint),
        reason: if merged_into.is_some() { RetireReason::MergedInto } else { RetireReason::Deleted },
        merged_into: merged_into.map(Into::into),
        split_from: None,
    }
}

/// Accents, an emoji and CRLF line endings: bytes that must come back untouched.
pub fn old_text() -> Vec<u8> {
    "INT. CAFE - JOUR\r\n\r\nClara pose sa tasse. \u{1F600}\r\n\r\nMARC\r\nTu viens ?\r\n".as_bytes().to_vec()
}

pub fn new_text() -> Vec<u8> {
    "INT. CAFE - JOUR\r\n\r\nClara repose sa tasse.\r\n\r\nMARC\r\nOn y va.\r\n\r\nEXT. RUE - NUIT\r\n".as_bytes().to_vec()
}

pub fn old_rows() -> IdentityRows {
    IdentityRows { blocks: vec![row("b-01", "a", "s-1"), row("b-02", "b", "s-1"), row("b-03", "c", "s-1")], ..Default::default() }
}

/// b-03 merged into b-02, b-04 is new.
pub fn new_rows() -> IdentityRows {
    IdentityRows {
        blocks: vec![row("b-01", "a", "s-1"), row("b-02", "b2", "s-1"), row("b-04", "d", "s-2")],
        tombstones: vec![tombstone("b-03", "c", Some("b-02"))],
        ..Default::default()
    }
}

pub fn patch(id: &str, expect: Option<Value>, value: Option<Value>) -> SidePatch {
    SidePatch { table: NOTES.into(), id: id.into(), expect, value }
}

pub fn derived(id: &str, value: Option<Value>) -> DerivedRow {
    DerivedRow { table: DERIVED.into(), id: id.into(), value }
}

/// The first save of the fixtures (revision 1): note n1 created, derived d1 open.
pub fn old_request() -> SaveRequest {
    SaveRequest::new(old_text(), old_rows())
        .with_patches(vec![patch("n1", None, Some(json!({"v": 1})))])
        .with_derived(vec![derived("d1", Some(json!({"s": "open"})))])
}

/// The second save: n1 edited, n2 added, d1 recomputed. `n1_before` is what the store holds for n1.
pub fn new_request(rows: IdentityRows, n1_before: Option<Value>) -> SaveRequest {
    SaveRequest::new(new_text(), rows)
        .with_patches(vec![patch("n1", n1_before, Some(json!({"v": 2}))), patch("n2", None, Some(json!({"v": "x"})))])
        .with_derived(vec![derived("d1", Some(json!({"s": "resolved"})))])
}

/// The three side rows the fixtures touch.
pub type SideState = (Option<Value>, Option<Value>, Option<Value>);

pub fn side_state(p: &Project) -> SideState {
    (p.side_row(NOTES, "n1").unwrap(), p.side_row(NOTES, "n2").unwrap(), p.side_row(DERIVED, "d1").unwrap())
}

pub fn side_after_old() -> SideState {
    (Some(json!({"v": 1})), None, Some(json!({"s": "open"})))
}

pub fn side_after_new() -> SideState {
    (Some(json!({"v": 2})), Some(json!({"v": "x"})), Some(json!({"s": "resolved"})))
}

pub const NO_SIDE: SideState = (None, None, None);

pub fn create(dir: &Path) -> Project {
    let mut p = Project::create(dir, "proj-1", "Test").unwrap();
    p.declare_side_table(NOTES, SideClass::Author).unwrap();
    p.declare_side_table(DERIVED, SideClass::Derived).unwrap();
    p.register_document(DOC, REL).unwrap();
    p
}

/// A project whose document is at revision 1 with the old text, rows and side rows.
pub fn seeded(dir: &Path) -> Project {
    let mut p = create(dir);
    let out = p.save(DOC, 0, &old_request(), &SaveOptions::default()).unwrap();
    assert_eq!(out.revision, 1);
    p
}

/// A package created at an older schema holding the fixture document at revision 1: file, identity rows,
/// one side row and the revision record, written by hand because a current `save` targets the latest schema.
pub fn package_at_schema(dir: &Path, migrations: &'static [storycraft_project::schema::Migration]) {
    let mut p = Project::create_with_schema(dir, "proj-1", "Test", migrations).unwrap();
    p.declare_side_table(NOTES, SideClass::Author).unwrap();
    p.register_document(DOC, REL).unwrap();
    drop(p);
    fs::write(dir.join(REL), old_text()).unwrap();
    let conn = rusqlite::Connection::open(dir.join(storycraft_project::DB_FILE)).unwrap();
    let (sha, size) = (storycraft_project::sha256_hex(&old_text()), old_text().len() as i64);
    conn.execute("UPDATE documents SET revision = 1, text_sha256 = ?1, text_size = ?2", rusqlite::params![sha, size]).unwrap();
    for (ord, b) in old_rows().blocks.iter().enumerate() {
        conn.execute(
            "INSERT INTO block_map(doc_id, ord, block_id, fingerprint, scene_id) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![DOC, ord as i64, b.block_id, b.fingerprint, b.scene_id],
        )
        .unwrap();
    }
    conn.execute("INSERT INTO side_rows(tbl, row_id, value_json) VALUES (?1, 'n1', ?2)", [NOTES, "{\"v\":1}"]).unwrap();
    conn.execute(
        "INSERT INTO revisions(doc_id, revision, parent_revision, save_id, text_sha256, text_size, created_at_ms, side_json) VALUES (?1, 1, NULL, 'old-save', ?2, ?3, 1, ?4)",
        rusqlite::params![DOC, sha, size, serde_json::to_string(&storycraft_project::SideEffects::default()).unwrap()],
    )
    .unwrap();
}

/// Open and run recovery, as the application does at start-up.
pub fn reopen(dir: &Path) -> Project {
    let mut p = Project::open(dir, &OpenOptions::default()).unwrap();
    p.recover().unwrap();
    p
}

pub fn read_target(dir: &Path) -> Option<Vec<u8>> {
    fs::read(dir.join(REL)).ok()
}

pub fn temp_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.to_string_lossy().ends_with(".sc-tmp") {
                found.push(p);
            }
        }
    }
    found
}

/// The save a plain follow-up would make: new text, the same rows, no tombstones, no side effects.
pub fn follow_up(rows: &[BlockRow]) -> SaveRequest {
    SaveRequest::new(b"next\r\n".to_vec(), IdentityRows { blocks: rows.to_vec(), ..Default::default() })
}
