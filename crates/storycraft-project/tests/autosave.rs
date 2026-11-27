//! Autosave outside the package (ADR-003 section 13, ADR-004 decision 5).

mod common;

use std::fs;

use common::*;
use serde_json::json;
use storycraft_project::{Error, OpenOptions, Project, SaveOptions, autosave};

fn unsaved_edit() -> storycraft_project::SaveRequest {
    new_request(new_rows(), Some(json!({"v": 1})))
}

#[test]
fn autosave_carries_the_pending_store_patches_and_a_crash_before_save_loses_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.set_autosave_dir(data.path());
    p.write_autosave(DOC, &unsaved_edit()).unwrap();
    drop(p); // the application dies before the author saves

    assert_eq!(read_target(dir.path()), Some(old_text()), "an autosave never writes the document");
    assert!(fs::read_dir(dir.path()).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("autosave")));

    let mut p = reopen(dir.path());
    p.set_autosave_dir(data.path());
    let found = p.read_autosave(DOC).unwrap().expect("the autosave is offered after the crash");
    assert!(!found.stale);
    assert_eq!(found.record.request, unsaved_edit(), "text, identity rows, patches and derived rows all came back");
    assert_eq!(found.record.base_revision, 1);

    // Accepting it is an ordinary save: the patches land with the text.
    p.save(DOC, found.record.base_revision, &found.record.request, &SaveOptions::default()).unwrap();
    assert_eq!(read_target(dir.path()), Some(new_text()));
    assert_eq!(side_state(&p), side_after_new());
    assert_eq!(p.read_autosave(DOC).unwrap(), None, "a successful save removes the autosave");
}

#[test]
fn an_autosave_built_on_an_older_revision_is_flagged_stale() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.set_autosave_dir(data.path());
    p.save(DOC, 1, &follow_up(&old_rows().blocks), &SaveOptions::default()).unwrap();
    // An autosave written while the document was at revision 1, left behind by another instance.
    let record = autosave::AutosaveRecord {
        project_id: "proj-1".into(),
        doc_id: DOC.into(),
        base_revision: 1,
        base_sha256: Some(storycraft_project::sha256_hex(&old_text())),
        request: unsaved_edit(),
        extra: Vec::new(),
    };
    autosave::write(data.path(), &record).unwrap();
    assert!(p.read_autosave(DOC).unwrap().unwrap().stale, "revision 1 was the base, the document is at 2");
}

#[test]
fn a_truncated_autosave_is_reported_not_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.set_autosave_dir(data.path());
    p.write_autosave(DOC, &unsaved_edit()).unwrap();
    let file = autosave::path(data.path(), "proj-1", DOC);
    let whole = fs::read(&file).unwrap();
    for cut in [0, 5, 22, 25, whole.len() / 2] {
        fs::write(&file, &whole[..cut]).unwrap();
        let err = p.read_autosave(DOC).unwrap_err();
        assert!(matches!(err, Error::Corrupt(_)), "cut at {cut}: {err:?}");
    }
    // Cuts inside the text, down to the header boundary, and a flipped text byte: the text is never trusted short or altered.
    let text_start = whole.len() - unsaved_edit().text.len();
    for cut in (text_start..whole.len()).step_by(7).chain([text_start, whole.len() - 1]) {
        fs::write(&file, &whole[..cut]).unwrap();
        let err = p.read_autosave(DOC).unwrap_err();
        assert!(matches!(err, Error::Corrupt(_)), "text cut at {cut}: {err:?}");
    }
    let mut flipped = whole.clone();
    *flipped.last_mut().unwrap() ^= 1;
    fs::write(&file, &flipped).unwrap();
    assert!(matches!(p.read_autosave(DOC).unwrap_err(), Error::Corrupt(_)), "a flipped byte");
    assert!(p.discard_autosave(DOC).unwrap());
    assert!(!p.discard_autosave(DOC).unwrap());
}

#[test]
fn an_extra_payload_travels_with_the_text_and_is_never_trusted_short_or_altered() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    p.set_autosave_dir(data.path());
    p.write_autosave_with(DOC, &unsaved_edit(), b"{\"native\":true}").unwrap();
    let found = p.read_autosave(DOC).unwrap().unwrap();
    assert_eq!(found.record.extra, b"{\"native\":true}");
    assert_eq!(found.record.request.text, unsaved_edit().text, "the text is the same with or without a payload");

    let file = autosave::path(data.path(), "proj-1", DOC);
    let whole = fs::read(&file).unwrap();
    let extra_start = whole.len() - found.record.extra.len();
    for cut in [extra_start, extra_start + 1, whole.len() - 1] {
        fs::write(&file, &whole[..cut]).unwrap();
        assert!(matches!(p.read_autosave(DOC).unwrap_err(), Error::Corrupt(_)), "cut at {cut}");
    }
    let mut flipped = whole.clone();
    *flipped.last_mut().unwrap() ^= 1;
    fs::write(&file, &flipped).unwrap();
    assert!(matches!(p.read_autosave(DOC).unwrap_err(), Error::Corrupt(_)), "a flipped payload byte");
    fs::write(&file, &whole).unwrap();
    assert!(p.read_autosave(DOC).unwrap().is_some());

    p.write_autosave(DOC, &unsaved_edit()).unwrap();
    assert!(p.read_autosave(DOC).unwrap().unwrap().record.extra.is_empty(), "a plain autosave carries no payload");

    let mut limits = p.limits();
    limits.max_text_bytes = 8;
    p.set_limits(limits);
    assert!(matches!(p.write_autosave_with(DOC, &unsaved_edit(), &[0u8; 9]), Err(Error::TooLarge { .. })), "the payload is capped like the text");
}

#[test]
fn autosave_names_are_validated_and_the_directory_must_be_set() {
    let data = tempfile::tempdir().unwrap();
    assert!(autosave::read(data.path(), "proj-1", "../../etc").is_err());
    assert!(autosave::remove(data.path(), "..", "doc1").is_err());
    let dir = tempfile::tempdir().unwrap();
    let p = seeded(dir.path());
    assert!(matches!(p.write_autosave(DOC, &unsaved_edit()), Err(Error::Invalid(_))));
}

#[test]
fn a_package_opened_read_only_neither_writes_nor_discards_autosaves() {
    let dir = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let mut p = Project::open(dir.path(), &OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap();
    p.set_autosave_dir(data.path());
    assert!(matches!(p.write_autosave(DOC, &unsaved_edit()), Err(Error::ReadOnlyProject)));
    assert!(matches!(p.discard_autosave(DOC), Err(Error::ReadOnlyProject)));
    assert_eq!(p.read_autosave(DOC).unwrap(), None);
}
