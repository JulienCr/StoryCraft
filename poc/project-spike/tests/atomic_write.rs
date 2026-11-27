//! `atomic_write`: the original is replaced whole, never truncated in place.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use storycraft_project_spike::atomic_write;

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
