#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use storycraft_project_spike::{BlockRow, IdentityRows, OpenOptions, Project, SaveOptions, Tombstone};

pub const DOC: &str = "doc1";
pub const REL: &str = "scripts/piece.fountain";

pub fn row(id: &str, fp: &str, scene: &str) -> BlockRow {
    BlockRow { block_id: id.into(), fingerprint: fp.into(), scene_id: Some(scene.into()) }
}

/// Accents, an emoji and CRLF line endings: bytes that must come back untouched.
pub fn old_text() -> Vec<u8> {
    "INT. CAFE - JOUR\r\n\r\nClara pose sa tasse. \u{1F600}\r\n\r\nMARC\r\nTu viens ?\r\n".as_bytes().to_vec()
}

pub fn new_text() -> Vec<u8> {
    "INT. CAFE - JOUR\r\n\r\nClara repose sa tasse.\r\n\r\nMARC\r\nOn y va.\r\n\r\nEXT. RUE - NUIT\r\n".as_bytes().to_vec()
}

pub fn old_rows() -> IdentityRows {
    IdentityRows { blocks: vec![row("b-01", "fp-a", "s-1"), row("b-02", "fp-b", "s-1"), row("b-03", "fp-c", "s-1")], tombstones: vec![] }
}

/// b-03 merged into b-02, b-04 is new.
pub fn new_rows() -> IdentityRows {
    IdentityRows {
        blocks: vec![row("b-01", "fp-a", "s-1"), row("b-02", "fp-b2", "s-1"), row("b-04", "fp-d", "s-2")],
        tombstones: vec![Tombstone { block_id: "b-03".into(), merged_into: Some("b-02".into()) }],
    }
}

pub fn create(dir: &Path) -> Project {
    let mut p = Project::create(dir, "proj-1", "Test").unwrap();
    p.register_document(DOC, REL).unwrap();
    p
}

/// A project whose document is at revision 1 with the old text and rows.
pub fn seeded(dir: &Path) -> Project {
    let mut p = create(dir);
    let out = p.save(DOC, 0, &old_text(), &old_rows(), &SaveOptions::default()).unwrap();
    assert_eq!(out.revision, 1);
    p
}

pub fn reopen(dir: &Path) -> Project {
    Project::open(dir, &OpenOptions::default()).unwrap()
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
