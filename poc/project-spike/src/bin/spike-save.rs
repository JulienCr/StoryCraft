//! Child process for the crash tests: one save that aborts at the requested step.
//!
//! usage: spike-save <project> <doc_id> <base_revision> <text_file> <rows_json_file> <step|none> [backup]

use std::path::PathBuf;

use storycraft_project_spike::{Fault, FaultMode, IdentityRows, OpenOptions, Project, SaveOptions, Step};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 7 {
        eprintln!("usage: spike-save <project> <doc_id> <base_revision> <text_file> <rows_json_file> <step|none> [backup]");
        std::process::exit(2);
    }
    let root = PathBuf::from(&a[1]);
    let text = std::fs::read(&a[4]).expect("text file");
    let rows: IdentityRows = serde_json::from_slice(&std::fs::read(&a[5]).expect("rows file")).expect("rows json");
    let fault = (a[6] != "none").then(|| Fault { at: Step::from_name(&a[6]).expect("step name"), mode: FaultMode::Abort });
    let backup = a.get(7).is_some_and(|s| s == "backup");
    let opts = SaveOptions { fault, backup_before: backup, keep_pristine: backup };
    let mut project = Project::open(&root, &OpenOptions::default()).expect("open");
    let base: i64 = a[3].parse().expect("revision");
    match project.save(&a[2], base, &text, &rows, &opts) {
        Ok(out) => println!("saved revision {}", out.revision),
        Err(e) => {
            eprintln!("save failed: {e}");
            std::process::exit(1);
        }
    }
}
