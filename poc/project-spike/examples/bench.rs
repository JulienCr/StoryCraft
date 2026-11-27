//! Save latency of the journal protocol on this machine: `cargo run --release --example bench`.

use std::time::Instant;

use rusqlite::Connection;
use storycraft_project_spike::{BlockRow, IdentityRows, Project, SaveOptions};

const BLOCKS: usize = 5000;
const SAVES: usize = 30;

fn summary(label: &str, mut ms: Vec<f64>) {
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("{label:<44} median {:6.1} ms   p95 {:6.1} ms   max {:6.1} ms", ms[ms.len() / 2], ms[ms.len() * 95 / 100], ms[ms.len() - 1]);
}

fn rows(n: usize, salt: usize) -> IdentityRows {
    let blocks = (0..n)
        .map(|i| BlockRow {
            block_id: format!("blk-{i:06}"),
            fingerprint: format!("sha256:{:064x}", i * 31 + salt),
            scene_id: Some(format!("sc-{}", i / 40)),
        })
        .collect();
    IdentityRows { blocks, tombstones: vec![] }
}

fn text(n: usize, salt: usize) -> Vec<u8> {
    (0..n).map(|i| format!("LINE {i} {salt}: Clara repose sa tasse et regarde Marc sans rien dire.\r\n")).collect::<String>().into_bytes()
}

fn raw_sqlite(mode: &str) -> Vec<f64> {
    let dir = tempfile::tempdir().unwrap();
    let conn = Connection::open(dir.path().join("t.sqlite")).unwrap();
    let _: String = conn.pragma_update_and_check(None, "journal_mode", mode, |r| r.get(0)).unwrap();
    conn.pragma_update(None, "synchronous", "FULL").unwrap();
    conn.execute_batch("CREATE TABLE b(ord INTEGER PRIMARY KEY, id TEXT, fp TEXT, sc TEXT)").unwrap();
    (0..SAVES)
        .map(|k| {
            let t = Instant::now();
            // Same shape as one save: a journal-sized commit, then the identity rewrite.
            conn.execute_batch("BEGIN; CREATE TABLE IF NOT EXISTS j(x); DELETE FROM j; INSERT INTO j VALUES (zeroblob(300000)); COMMIT;").unwrap();
            let tx = conn.unchecked_transaction().unwrap();
            tx.execute("DELETE FROM b", []).unwrap();
            let rs = rows(BLOCKS, k);
            for (i, r) in rs.blocks.iter().enumerate() {
                tx.execute("INSERT INTO b VALUES (?1, ?2, ?3, ?4)", (i as i64, &r.block_id, &r.fingerprint, &r.scene_id)).unwrap();
            }
            tx.commit().unwrap();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect()
}

fn main() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = Project::create(dir.path(), "bench", "bench").unwrap();
    p.register_document("doc1", "scripts/piece.fountain").unwrap();
    let mut rev = 0;
    let mut full = Vec::new();
    let mut with_backup = Vec::new();
    for k in 0..SAVES {
        let (t, r) = (text(4000, k), rows(BLOCKS, k));
        let start = Instant::now();
        p.save("doc1", rev, &t, &r, &SaveOptions::default()).unwrap();
        full.push(start.elapsed().as_secs_f64() * 1000.0);
        rev += 1;
    }
    for k in 0..SAVES {
        let (t, r) = (text(4000, k + 1000), rows(BLOCKS, k + 1000));
        let start = Instant::now();
        p.save("doc1", rev, &t, &r, &SaveOptions { backup_before: true, ..Default::default() }).unwrap();
        with_backup.push(start.elapsed().as_secs_f64() * 1000.0);
        rev += 1;
    }
    let size = text(4000, 0).len();
    println!("{BLOCKS} blocks, {} KiB of Fountain, {SAVES} saves each, temp dir on this machine's system drive", size / 1024);
    summary("journal save (DELETE mode, synchronous=FULL)", full);
    summary("journal save + text backup of the old version", with_backup);
    summary("raw SQLite, same commits, journal_mode=DELETE", raw_sqlite("DELETE"));
    summary("raw SQLite, same commits, journal_mode=WAL", raw_sqlite("WAL"));
}
