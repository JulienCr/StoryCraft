use std::fs;
use std::path::PathBuf;

use storycraft_fs::{PristineStore, Stage, WriteError, atomic_write, fault};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-fs-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn leftovers(dir: &std::path::Path) -> Vec<String> {
    fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".sc-tmp")).collect()
}

#[test]
fn atomic_write_replaces_and_creates_files() {
    let dir = scratch("replace");
    let f = dir.join("a.fountain");
    atomic_write(&f, b"one").unwrap();
    assert_eq!(fs::read(&f).unwrap(), b"one");
    atomic_write(&f, b"two").unwrap();
    assert_eq!(fs::read(&f).unwrap(), b"two");
    assert!(leftovers(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_crash_at_any_step_before_the_rename_leaves_the_original_intact() {
    let dir = scratch("crash");
    let f = dir.join("a.fountain");
    fs::write(&f, b"original").unwrap();
    for stage in [Stage::TempWritten, Stage::TempSynced] {
        let guard = fault::crash_after(stage);
        assert!(matches!(atomic_write(&f, b"replacement"), Err(WriteError::Io { .. })), "{stage:?}");
        drop(guard);
        assert_eq!(fs::read(&f).unwrap(), b"original", "{stage:?}: the target must not change");
    }
    assert_eq!(leftovers(&dir).len(), 2, "a killed process leaves its temporary files");
    atomic_write(&f, b"after").unwrap();
    assert_eq!(fs::read(&f).unwrap(), b"after");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_crash_after_the_rename_leaves_the_new_bytes_whole() {
    let dir = scratch("renamed");
    let f = dir.join("a.fountain");
    fs::write(&f, b"original").unwrap();
    let guard = fault::crash_after(Stage::Renamed);
    assert!(atomic_write(&f, b"replacement").is_err());
    drop(guard);
    assert_eq!(fs::read(&f).unwrap(), b"replacement");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_read_only_target_is_reported_as_such() {
    let dir = scratch("readonly");
    let f = dir.join("a.fountain");
    fs::write(&f, b"original").unwrap();
    let mut perm = fs::metadata(&f).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(&f, perm.clone()).unwrap();
    assert!(matches!(atomic_write(&f, b"x"), Err(WriteError::ReadOnly { .. })));
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(&f, perm).unwrap();
    assert_eq!(fs::read(&f).unwrap(), b"original");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pristine_copy_is_stable_and_never_replaced() {
    let dir = scratch("pristine");
    let store = PristineStore::new(dir.join("pristine"));
    let original = dir.join("script.fountain");
    fs::write(&original, b"first").unwrap();
    let a = store.keep(&original, b"first").unwrap();
    assert!(a.created);
    let b = store.keep(&original, b"second, already normalized").unwrap();
    assert!(!b.created);
    assert_eq!(a.path, b.path);
    assert_eq!(fs::read(&a.path).unwrap(), b"first");
    let listed = store.list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].original_path.as_deref(), Some(original.display().to_string().as_str()));
    assert_eq!(listed[0].bytes, 5);
    assert!(store.discard(&original).unwrap());
    assert!(store.list().unwrap().is_empty());
    assert!(!store.discard(&original).unwrap());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn external_versions_are_kept_once_per_content() {
    let dir = scratch("external");
    let store = PristineStore::new(dir.join("pristine"));
    let original = dir.join("script.fountain");
    let a = store.keep_external(&original, b"theirs").unwrap();
    let b = store.keep_external(&original, b"theirs").unwrap();
    let c = store.keep_external(&original, b"other").unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_eq!(fs::read(&a).unwrap(), b"theirs");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failing_last_check_leaves_the_target_untouched_and_no_temporary() {
    let dir = scratch("last-check");
    let f = dir.join("a.fountain");
    fs::write(&f, b"original").unwrap();
    let mut ran = false;
    let err = storycraft_fs::atomic_write_with(&f, b"replacement", || {
        ran = true;
        Err(WriteError::TargetBusy { path: f.clone() })
    })
    .unwrap_err();
    assert!(ran && matches!(err, WriteError::TargetBusy { .. }));
    assert_eq!(fs::read(&f).unwrap(), b"original");
    assert!(leftovers(&dir).is_empty());

    storycraft_fs::atomic_write_with(&f, b"replacement", || Ok(())).unwrap();
    assert_eq!(fs::read(&f).unwrap(), b"replacement");
    let _ = fs::remove_dir_all(&dir);
}
