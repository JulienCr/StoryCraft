//! Child process of the crash tests: one save or one migration that aborts at the requested point.
//!
//! save:    crash save <project> <doc_id> <base_revision> <request.json> <text_file> <step|none> [backup]
//! migrate: crash migrate <project> <statements_before_abort>

use std::path::PathBuf;
use std::process::exit;

use storycraft_project::schema::TEST_MIGRATIONS;
use storycraft_project::{
    Fault, FaultMode, MigrationFault, OpenOptions, Project, RestoreFault, RestoreOptions, RestoreStep, SaveOptions, SaveRequest, Step,
    restore_db_backup,
};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("save") if a.len() >= 8 => save(&a),
        Some("migrate") if a.len() == 4 => migrate(&a),
        Some("restore") if a.len() == 5 => restore(&a),
        _ => {
            eprintln!("usage: crash save <project> <doc_id> <base_revision> <request.json> <text_file> <step|none> [backup]");
            eprintln!("       crash migrate <project> <statements_before_abort>");
            eprintln!("       crash restore <project> <backup.sqlite> <safety-copied|temp-ready|renamed>");
            exit(2);
        }
    }
}

fn restore(a: &[String]) {
    let at = RestoreStep::from_name(&a[4]).expect("restore step name");
    let opts = RestoreOptions { fault: Some(RestoreFault { at, mode: FaultMode::Abort }), ..RestoreOptions::default() };
    match restore_db_backup(&PathBuf::from(&a[2]), &PathBuf::from(&a[3]), &opts) {
        Ok(_) => println!("restored"),
        Err(e) => {
            eprintln!("restore failed: {e}");
            exit(1);
        }
    }
}

fn save(a: &[String]) {
    let root = PathBuf::from(&a[2]);
    let mut req: SaveRequest = serde_json::from_slice(&std::fs::read(&a[5]).expect("request file")).expect("request json");
    req.text = std::fs::read(&a[6]).expect("text file");
    let fault = (a[7] != "none").then(|| Fault { at: Step::from_name(&a[7]).expect("step name"), mode: FaultMode::Abort });
    let backup = a.get(8).is_some_and(|s| s == "backup");
    let mut project = Project::open(&root, &OpenOptions::default()).expect("open");
    project.recover().expect("recover");
    project.inject_fault(fault);
    let base: i64 = a[4].parse().expect("revision");
    match project.save(&a[3], base, &req, &SaveOptions { backup_before: backup, keep_pristine: backup }) {
        Ok(out) => println!("saved revision {}", out.revision),
        Err(e) => {
            eprintln!("save failed: {e}");
            exit(1);
        }
    }
}

fn migrate(a: &[String]) {
    let opts = OpenOptions {
        migrations: TEST_MIGRATIONS,
        migration_fault: Some(MigrationFault { after_statements: a[3].parse().expect("statement count"), mode: FaultMode::Abort }),
        ..OpenOptions::default()
    };
    match Project::open(&PathBuf::from(&a[2]), &opts) {
        Ok(_) => println!("migrated"),
        Err(e) => {
            eprintln!("open failed: {e}");
            exit(1);
        }
    }
}
