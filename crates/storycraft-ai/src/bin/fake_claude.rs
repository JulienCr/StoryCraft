//! Fake `claude` CLI for tests. Never contacts anything: it replays a scenario file chosen by the test.
//!
//! Scenario file (JSON, path in `FAKE_CLAUDE_SCENARIO`): `capture`, `stdout_file`, `stderr`, `exit_code`,
//! `sleep_ms` (before output), `orphan_ms` (a descendant keeping the pipes open), `flood_bytes`, `stderr_flood_bytes` (spaced chunks, panics if stderr is closed), `sleep_after_ms` (after output). `FAKE_CLAUDE_OMIT_FLAGS` (comma list) hides flags from `--help`.

use std::io::{Read, Write};

const HELP_FLAGS: &[&str] = &[
    "--print",
    "--output-format",
    "--json-schema",
    "--system-prompt",
    "--tools",
    "--permission-mode",
    "--permission-prompts",
    "--no-session-persistence",
    "--safe-mode",
    "--strict-mcp-config",
    "--disable-slash-commands",
    "--model",
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            println!("2.1.332 (Claude Code)");
            return;
        }
        Some("--orphan") => {
            let ms = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(0);
            std::thread::sleep(std::time::Duration::from_millis(ms));
            return;
        }
        Some("--help") => {
            let omit = std::env::var("FAKE_CLAUDE_OMIT_FLAGS").unwrap_or_default();
            let omit: Vec<&str> = omit.split(',').collect();
            println!("Usage: claude [options] [command] [prompt]");
            for flag in HELP_FLAGS.iter().filter(|f| !omit.contains(*f)) {
                println!("  {flag} <value>   fake description");
            }
            return;
        }
        _ => {}
    }

    let mut stdin_text = String::new();
    let _ = std::io::stdin().read_to_string(&mut stdin_text);
    let scenario: serde_json::Value = std::env::var("FAKE_CLAUDE_SCENARIO")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();

    if let Some(path) = scenario["capture"].as_str() {
        let cwd = std::env::current_dir().unwrap_or_default();
        let cwd_entries = std::fs::read_dir(&cwd).map(|d| d.count()).unwrap_or(usize::MAX);
        let env_names: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
        let record = serde_json::json!({ "args": args, "stdin": stdin_text, "cwd": cwd, "cwd_entries": cwd_entries, "env_names": env_names });
        let _ = std::fs::write(path, record.to_string());
    }
    if let Some(ms) = scenario["orphan_ms"].as_u64() {
        let exe = std::env::current_exe().unwrap_or_default();
        let _ = std::process::Command::new(exe).args(["--orphan", &ms.to_string()]).spawn();
    }
    if let Some(ms) = scenario["sleep_ms"].as_u64() {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if let Some(n) = scenario["stderr_flood_bytes"].as_u64() {
        for _ in 0..n / 4096 {
            eprint!("{}", "e".repeat(4096));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let mut stdout = std::io::stdout();
    if let Some(n) = scenario["flood_bytes"].as_u64() {
        let chunk = [b'x'; 4096];
        let mut left = n as usize;
        while left > 0 {
            let take = left.min(chunk.len());
            if stdout.write_all(&chunk[..take]).is_err() {
                break;
            }
            left -= take;
        }
    } else if let Some(file) = scenario["stdout_file"].as_str() {
        let _ = stdout.write_all(&std::fs::read(file).unwrap_or_default());
    }
    let _ = stdout.flush();
    if let Some(ms) = scenario["sleep_after_ms"].as_u64() {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if let Some(text) = scenario["stderr"].as_str() {
        eprint!("{text}");
    }
    std::process::exit(scenario["exit_code"].as_i64().unwrap_or(0) as i32);
}
