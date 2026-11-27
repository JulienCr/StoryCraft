//! Cost of each durable-file primitive: `cargo run --release --example prim`.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::time::Instant;

use storycraft_project_spike::{replace_durable, sync_dir};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn main() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("t.fountain");
    let body = vec![b'x'; 264 * 1024];
    fs::write(&target, &body).unwrap();
    let (mut write, mut fsync, mut replace, mut dirsync, mut plain_rename) = (vec![], vec![], vec![], vec![], vec![]);
    for i in 0..30 {
        let tmp = dir.path().join(format!("t.{i}.sc-tmp"));
        let t = Instant::now();
        File::create(&tmp).unwrap().write_all(&body).unwrap();
        write.push(ms(t));
        let t = Instant::now();
        OpenOptions::new().write(true).open(&tmp).unwrap().sync_all().unwrap();
        fsync.push(ms(t));
        let t = Instant::now();
        replace_durable(&tmp, &target).unwrap();
        replace.push(ms(t));
        let t = Instant::now();
        sync_dir(dir.path()).unwrap();
        dirsync.push(ms(t));

        let tmp2 = dir.path().join(format!("u.{i}.sc-tmp"));
        File::create(&tmp2).unwrap().write_all(&body).unwrap();
        let t = Instant::now();
        fs::rename(&tmp2, &target).unwrap();
        plain_rename.push(ms(t));
    }
    println!("write 264 KiB (no flush)           {:6.2} ms", median(write));
    println!("fsync the temp file                {:6.2} ms", median(fsync));
    println!("replace_durable (write-through)    {:6.2} ms", median(replace));
    println!("sync_dir                           {:6.2} ms", median(dirsync));
    println!("std::fs::rename (no write-through) {:6.2} ms", median(plain_rename));
}
