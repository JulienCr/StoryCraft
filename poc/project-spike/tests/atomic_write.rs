//! `atomic_write`: the original is replaced whole, never truncated in place.

mod common;

use std::fs;
use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::*;
use storycraft_project_spike::{Error, IdentityRows, RecoveryAction, SaveOptions, atomic_write};

#[test]
fn replaces_content_and_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.fountain");
    atomic_write(&path, b"one").unwrap();
    atomic_write(&path, b"two").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"two");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn concurrent_reader_never_sees_a_partial_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.fountain");
    let (a, b) = (vec![b'a'; 2 << 20], vec![b'b'; 3 << 20]);
    atomic_write(&path, &a).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let reader = {
        let (path, stop, a, b) = (path.clone(), stop.clone(), a.clone(), b.clone());
        std::thread::spawn(move || {
            let mut reads = 0u32;
            while !stop.load(Ordering::Relaxed) {
                // A transient sharing error on Windows is not a torn read; a wrong length or byte is.
                if let Ok(bytes) = fs::read(&path) {
                    assert!(bytes == a || bytes == b, "torn read of {} bytes", bytes.len());
                    reads += 1;
                }
            }
            reads
        })
    };
    for i in 0..40 {
        atomic_write(&path, if i % 2 == 0 { &b } else { &a }).unwrap();
    }
    stop.store(true, Ordering::Relaxed);
    assert!(reader.join().unwrap() > 0);
}

#[test]
fn replace_succeeds_while_a_reader_holds_the_target_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let mut held = fs::File::open(dir.path().join(REL)).unwrap();

    p.save(DOC, 1, &new_text(), &new_rows(), &SaveOptions::default()).unwrap();

    let mut seen = Vec::new();
    held.read_to_end(&mut seen).unwrap();
    assert_eq!(seen, old_text(), "the open handle keeps reading the version it opened");
    assert_eq!(read_target(dir.path()), Some(new_text()), "a new open reads the new version");
    assert_eq!(p.doc_state(DOC).unwrap().revision, 2);
}

/// Another program (a word processor, say) holds the file without share-delete: no replace is possible.
#[cfg(windows)]
#[test]
fn replace_over_a_target_locked_without_share_delete_fails_cleanly_and_is_recoverable() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;

    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let held = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(dir.path().join(REL)).unwrap();

    let err = p.save(DOC, 1, &new_text(), &new_rows(), &SaveOptions::default()).unwrap_err();
    assert!(matches!(&err, Error::TargetBusy { path } if path == REL), "typed, retryable error: {err:?}");
    assert_eq!(read_target(dir.path()), Some(old_text()), "original intact byte for byte");
    assert!(temp_files(dir.path()).is_empty(), "no temporary file left behind");
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
    // The save is journaled: a new save is refused until recovery has run, and recovery itself retries.
    assert!(matches!(p.save(DOC, 1, b"x", &old_rows(), &SaveOptions::default()), Err(Error::PendingRecovery)));
    assert!(matches!(p.recover(), Err(Error::TargetBusy { .. })));
    assert_eq!(read_target(dir.path()), Some(old_text()));

    drop(held);
    let report = p.recover().unwrap();
    assert_eq!(report.actions.iter().map(|(_, a)| *a).collect::<Vec<_>>(), vec![RecoveryAction::Redone]);
    assert_eq!(read_target(dir.path()), Some(new_text()));
    assert_eq!(p.doc_state(DOC).unwrap().rows, new_rows().blocks);
    assert!(temp_files(dir.path()).is_empty());
    p.save(
        DOC,
        2,
        b"next
",
        &IdentityRows { tombstones: vec![], ..new_rows() },
        &SaveOptions::default(),
    )
    .unwrap();
}
