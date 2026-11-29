//! Content-addressed assets, rotation of the copies under `backups/`, and the pristine copy that is never rotated.

mod common;

use std::fs;
use std::path::Path;

use common::*;
use serde_json::json;
use storycraft_project::{AssetMeta, AssetProblem, BackupPolicy, Error, IdentityRows, Limits, SaveOptions, SaveRequest, pristine_rel, sha256_hex};

const DAY: i64 = 86_400_000;

fn meta(mime: &str) -> AssetMeta<'_> {
    AssetMeta { mime, original_name: Some("portrait de Clara.png"), provenance: json!({"importer": "test", "file": "portrait de Clara.png"}) }
}

#[test]
fn an_asset_is_stored_by_content_with_its_size_mime_and_provenance() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    let bytes = b"\x89PNG not really".to_vec();
    let a = p.import_asset(&bytes, &meta("image/png")).unwrap();

    let sha = sha256_hex(&bytes);
    assert_eq!(a.sha256, sha);
    assert_eq!(a.rel_path, format!("assets/{}/{sha}", &sha[..2]), "two hex digits then the full hash, no extension");
    assert_eq!(fs::read(dir.path().join(&a.rel_path)).unwrap(), bytes);
    assert_eq!((a.size, a.mime.as_str(), a.original_name.as_deref()), (bytes.len() as u64, "image/png", Some("portrait de Clara.png")));
    assert_eq!(a.provenance["importer"], "test");
    assert_eq!(p.asset(&sha).unwrap(), Some(a.clone()));
    assert_eq!(p.asset_path(&sha).unwrap(), dir.path().join(&a.rel_path));

    // The same bytes again: same path, same row, nothing duplicated.
    let again = p.import_asset(&bytes, &AssetMeta { mime: "image/png", original_name: Some("other name.png"), provenance: json!({}) }).unwrap();
    assert_eq!(again, a, "the first import's metadata stands");
    assert!(temp_files(dir.path()).is_empty());
    assert_eq!(p.verify_assets().unwrap(), vec![]);
}

#[test]
fn verification_never_follows_a_stored_hash_out_of_the_package() {
    let outer = tempfile::tempdir().unwrap();
    let pkg = outer.path().join("pkg");
    let p = create(&pkg);
    let bad = format!("../outside-{}", "a".repeat(64 - "../outside-".len()));
    fs::write(outer.path().join(&bad[3..]), b"not ours").unwrap();
    drop(p);
    rusqlite::Connection::open(pkg.join(storycraft_project::DB_FILE))
        .unwrap()
        .execute("INSERT INTO assets(sha256, size, mime, imported_at_ms, provenance_json) VALUES (?1, 0, 'text/plain', 0, '{}')", [&bad])
        .unwrap();
    let p = reopen(&pkg);
    assert_eq!(p.verify_assets().unwrap(), vec![AssetProblem::Missing { sha256: bad }], "a file beside the package is not an asset");
}

#[test]
fn verification_finds_a_missing_or_altered_asset() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    let a = p.import_asset(b"first", &meta("text/plain")).unwrap();
    let b = p.import_asset(b"second", &meta("text/plain")).unwrap();
    fs::write(dir.path().join(&a.rel_path), b"tampered").unwrap();
    fs::remove_file(dir.path().join(&b.rel_path)).unwrap();
    let mut problems = p.verify_assets().unwrap();
    problems.sort_by_key(|p| format!("{p:?}"));
    assert_eq!(
        problems,
        vec![
            AssetProblem::HashMismatch { sha256: a.sha256.clone(), found: sha256_hex(b"tampered") },
            AssetProblem::Missing { sha256: b.sha256.clone() }
        ]
    );
    // Importing the same content again repairs the file.
    p.import_asset(b"first", &meta("text/plain")).unwrap();
    assert_eq!(fs::read(dir.path().join(&a.rel_path)).unwrap(), b"first");
}

#[test]
fn hostile_asset_input_is_refused_and_a_user_name_never_becomes_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = create(dir.path());
    for mime in ["", "png", "image/", "/png", "image/png; charset=x", "image/p ng"] {
        assert!(matches!(p.import_asset(b"x", &meta(mime)), Err(Error::Invalid(_))), "{mime:?}");
    }
    let nasty = AssetMeta { mime: "text/plain", original_name: Some("../../evil\u{0}.txt"), provenance: json!(null) };
    assert!(p.import_asset(b"x", &nasty).is_err());
    // A slash in a name is just data: the file lands under its hash.
    let slash = AssetMeta { mime: "text/plain", original_name: Some("../outside/name.txt"), provenance: json!(null) };
    let a = p.import_asset(b"y", &slash).unwrap();
    assert!(dir.path().join(&a.rel_path).is_file());
    assert!(!dir.path().parent().unwrap().join("outside").exists());

    assert!(p.asset("../../x").is_err() && p.asset_path("ABCDEF").is_err());
    let big = AssetMeta { mime: "text/plain", original_name: None, provenance: json!({"k": "x".repeat(5000)}) };
    assert!(matches!(p.import_asset(b"z", &big), Err(Error::TooLarge { what: "asset provenance", .. })));
    p.set_limits(Limits { max_asset_bytes: 3, ..Limits::default() });
    assert!(matches!(p.import_asset(b"four", &meta("text/plain")), Err(Error::TooLarge { what: "asset", .. })));
    p.import_asset(b"3 b", &meta("text/plain")).unwrap();
}

fn text_backup_name(rev: u64, ms: i64) -> String {
    format!("{rev:010}-{ms:013x}-1a2b-0.fountain")
}

fn put(dir: &Path, name: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(name), name).unwrap();
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn text_backups_keep_the_newest_then_one_per_day_and_never_touch_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let p = seeded(dir.path());
    let now = 100 * DAY + 12 * 3_600_000;
    let texts = dir.path().join("backups/texts").join(DOC);
    // Five copies today, two on each of the last four days, one 40 days ago.
    let mut want_kept = Vec::new();
    for i in 0..5 {
        put(&texts, &text_backup_name(100 + i, now - i as i64 * 60_000));
    }
    for day in 1..=4i64 {
        for k in 0..2i64 {
            let name = text_backup_name(50 + day as u64 * 2 + k as u64, now - day * DAY - k * 3_600_000);
            put(&texts, &name);
            if k == 0 {
                want_kept.push(name);
            }
        }
    }
    put(&texts, &text_backup_name(1, now - 40 * DAY));
    put(&texts, "notes-from-the-author.txt");
    put(&texts, "garbage.fountain");

    let policy = BackupPolicy { keep_recent: 3, daily_days: 14, db_snapshots_kept: 7 };
    let removed = p.rotate_text_backups(DOC, &policy, now).unwrap();

    // Kept: the 3 newest, the newest leftover of today, the newest of each of the four earlier days.
    // Removed: today's oldest, each earlier day's second copy, and the copy older than the horizon.
    let mut expect: Vec<String> = (0..4).map(|i| text_backup_name(100 + i, now - i as i64 * 60_000)).collect();
    expect.extend(want_kept);
    expect.extend(["notes-from-the-author.txt".to_string(), "garbage.fountain".to_string()]);
    expect.sort();
    assert_eq!(names(&texts), expect, "unknown files are left alone");
    assert_eq!(removed.len(), 6);
}

#[test]
fn rotation_never_touches_the_pristine_copy_or_the_migration_backups() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let lossy = SaveOptions { keep_pristine: true, backup_before: true };
    p.save(DOC, 1, &new_request(new_rows(), Some(json!({"v": 1}))), &lossy).unwrap();
    assert_eq!(fs::read(dir.path().join(pristine_rel(DOC))).unwrap(), old_text());
    put(&dir.path().join("backups/db"), "storycraft.v1.12345.sqlite");

    let now = crate_now() + 400 * DAY;
    let policy = BackupPolicy { keep_recent: 0, daily_days: 0, db_snapshots_kept: 0 };
    let removed = p.rotate_text_backups(DOC, &policy, now).unwrap();
    assert_eq!(removed.len(), 1, "the rotating copy goes with a policy that keeps nothing");
    p.snapshot_database(&policy, now).unwrap();
    assert!(dir.path().join(pristine_rel(DOC)).is_file(), "the pristine original is outside every rotation");
    assert!(dir.path().join("backups/db/storycraft.v1.12345.sqlite").is_file(), "pre-migration copies are never rotated");
    p.close(&policy, now).unwrap();
    assert!(dir.path().join(pristine_rel(DOC)).is_file());
}

fn crate_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

#[test]
fn pristine_copy_is_never_overwritten_and_removed_only_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let lossy = SaveOptions { keep_pristine: true, ..Default::default() };
    p.save(DOC, 1, &new_request(new_rows(), Some(json!({"v": 1}))), &lossy).unwrap();
    // A second lossy save would capture an already normalised file if it replaced the pristine copy.
    let rows = IdentityRows { blocks: new_rows().blocks[..2].to_vec(), tombstones: vec![tombstone("b-04", "d", None)], ..Default::default() };
    p.save(DOC, 2, &SaveRequest::new("second\n", rows), &lossy).unwrap();
    assert_eq!(fs::read(dir.path().join(pristine_rel(DOC))).unwrap(), old_text());
    assert!(!dir.path().join("backups/texts").join(DOC).exists(), "it sits outside the rotated text backups");

    assert!(p.discard_pristine(DOC).unwrap());
    assert!(!dir.path().join(pristine_rel(DOC)).exists());
    assert!(!p.discard_pristine(DOC).unwrap());
    assert!(p.discard_pristine("../../x").is_err());
}

#[test]
fn the_daily_database_snapshot_is_taken_once_a_day_and_the_oldest_are_pruned() {
    let dir = tempfile::tempdir().unwrap();
    let p = seeded(dir.path());
    let policy = BackupPolicy { db_snapshots_kept: 3, ..Default::default() };
    let t0 = 1_000 * DAY;
    let first = p.snapshot_database(&policy, t0).unwrap().expect("first snapshot");
    assert!(first.is_file());
    assert_eq!(p.snapshot_database(&policy, t0 + DAY - 1).unwrap(), None, "less than a day later");
    for d in 1..=5 {
        assert!(p.snapshot_database(&policy, t0 + d * DAY).unwrap().is_some());
    }
    let snaps: Vec<_> = names(&dir.path().join("backups/db"));
    assert_eq!(snaps.len(), 3, "{snaps:?}");
    assert!(snaps.iter().all(|n| !n.contains(&t0.to_string())), "the oldest went first");
    let copy = rusqlite::Connection::open(dir.path().join("backups/db").join(&snaps[0])).unwrap();
    let n: i64 = copy.query_row("SELECT count(*) FROM block_map", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3, "a snapshot is a whole readable database");
}

#[test]
fn a_clean_close_refreshes_the_manifest_hints() {
    let dir = tempfile::tempdir().unwrap();
    let p = seeded(dir.path());
    let before = fs::read_to_string(dir.path().join("project.json")).unwrap();
    assert!(!before.contains(&sha256_hex(&old_text())), "a save does not rewrite the manifest: hints move at clean points only");
    p.close(&BackupPolicy::default(), crate_now()).unwrap();
    let m: serde_json::Value = serde_json::from_slice(&fs::read(dir.path().join("project.json")).unwrap()).unwrap();
    assert_eq!(m["documents"][0]["sha256"], sha256_hex(&old_text()));
    assert_eq!(m["documents"][0]["size"], old_text().len());
    assert_eq!(names(&dir.path().join("backups/db")).len(), 1, "close takes the daily snapshot");
}
