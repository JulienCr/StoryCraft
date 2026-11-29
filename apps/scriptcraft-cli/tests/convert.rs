//! `scriptcraft-cli convert` prints what the output loses, and `--strict` refuses a lossy conversion.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BONEYARDS: &str = "Title: T\n\n/* a boneyard */\n\nINT. ROOM - DAY\n\nSomeone waits.\n";
const CLEAN: &str = "Title: T\n\nINT. ROOM - DAY\n\nSomeone waits.\n";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sc017a-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn convert(input: &Path, output: &Path, strict: bool) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_scriptcraft-cli"));
    cmd.arg("convert").arg(input).arg(output);
    if strict {
        cmd.arg("--strict");
    }
    cmd.output().unwrap()
}

#[test]
fn convert_prints_the_losses_on_stderr_and_still_succeeds() {
    let dir = scratch("report");
    let (input, output) = (dir.join("in.fountain"), dir.join("out.fdx"));
    std::fs::write(&input, BONEYARDS).unwrap();
    let r = convert(&input, &output, false);
    let stderr = String::from_utf8_lossy(&r.stderr);
    assert!(r.status.success(), "{stderr}");
    assert!(stderr.contains("lost: 1 boneyard"), "{stderr}");
    assert!(output.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn strict_writes_nothing_when_content_would_be_lost() {
    let dir = scratch("strict");
    let (input, output) = (dir.join("in.fountain"), dir.join("out.pdf"));
    std::fs::write(&input, BONEYARDS).unwrap();
    let r = convert(&input, &output, true);
    assert_eq!(r.status.code(), Some(1), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(String::from_utf8_lossy(&r.stderr).contains("--strict"));
    assert!(!output.exists(), "a refused conversion writes nothing");

    std::fs::write(&input, CLEAN).unwrap();
    let ok = convert(&input, &output, true);
    assert!(ok.status.success() && output.exists(), "{}", String::from_utf8_lossy(&ok.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn convert_also_reports_what_reading_a_final_draft_file_loses() {
    let dir = scratch("import");
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/storycraft-corpus/fixtures/hostile-fd.fdx");
    let output = dir.join("out.fountain");
    let r = convert(&input, &output, false);
    let stderr = String::from_utf8_lossy(&r.stderr);
    assert!(r.status.success() && output.exists(), "{stderr}");
    assert!(stderr.contains("reading ") && stderr.contains("lost: 2 script notes on no paragraph"), "{stderr}");
    let strict = convert(&input, &dir.join("strict.fountain"), true);
    assert_eq!(strict.status.code(), Some(1), "{}", String::from_utf8_lossy(&strict.stderr));
    assert!(!dir.join("strict.fountain").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn convert_onto_a_foreign_final_draft_file_asks_first_and_keeps_the_original() {
    let dir = scratch("overwrite");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/storycraft-corpus/fixtures/hostile-fd.fdx");
    let original = std::fs::read(&fixture).unwrap();
    let target = dir.join("h.fdx");
    std::fs::write(&target, &original).unwrap();

    let refused = convert(&target, &target, false);
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert_eq!(refused.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("allowLossy"), "{stderr}");
    assert_eq!(std::fs::read(&target).unwrap(), original, "a refused conversion writes nothing");

    let ok = Command::new(env!("CARGO_BIN_EXE_scriptcraft-cli")).arg("convert").arg(&target).arg(&target).arg("--allow-lossy").output().unwrap();
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    assert_ne!(std::fs::read(&target).unwrap(), original);
    let kept: Vec<Vec<u8>> = std::fs::read_dir(dir.join(".storycraft-pristine"))
        .unwrap()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).unwrap().flatten().map(|f| std::fs::read(f.path()).unwrap()).collect::<Vec<_>>())
        .collect();
    assert!(kept.iter().any(|b| *b == original), "the original is kept byte for byte");
    let _ = std::fs::remove_dir_all(&dir);
}
