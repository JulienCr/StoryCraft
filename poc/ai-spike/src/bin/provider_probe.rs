//! Test helper. Runs the `claude -p` adapter from a process whose real environment holds secrets, to show
//! the child never receives them. Usage: `provider-probe <program> <scenario file> <scratch root>`.

use std::path::PathBuf;
use std::process::ExitCode;

use storycraft_ai_spike::claude_cli::{ClaudeCli, ClaudeCliConfig};
use storycraft_ai_spike::doc::{Block, Doc};
use storycraft_ai_spike::pack::{PackBuilder, PackLimits};
use storycraft_ai_spike::provider::{AiProvider, AiRequest, CancelToken, RequestLimits, TaskKind};

/// True when the file name is a real Claude CLI launcher (`claude`, `claude.exe`, `claude.cmd`), case-insensitive.
fn is_real_claude(program: &str) -> bool {
    let name = std::path::Path::new(program).file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(name.as_str(), "claude" | "claude.exe" | "claude.cmd")
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [program, scenario, scratch] = args.as_slice() else {
        eprintln!("usage: provider-probe <program> <scenario> <scratch root>");
        return ExitCode::from(2);
    };
    if is_real_claude(program) {
        eprintln!("refused: only the fake CLI may be driven, never a real `claude`");
        return ExitCode::from(3);
    }
    let doc = Doc {
        document_id: "doc-1".into(),
        revision: 1,
        blocks: vec![Block { block_id: "b1".into(), scene_id: "s1".into(), text: "ARMAND: Bonjour.".into() }],
    };
    let Ok(pack) = PackBuilder::new(&doc, PackLimits::default()).target("b1").and_then(PackBuilder::build) else {
        return ExitCode::from(2);
    };
    let request =
        AiRequest { request_id: "probe".into(), task: TaskKind::Rewrite, instruction: "Test".into(), pack, limits: RequestLimits::default() };
    let cli = ClaudeCli::new(ClaudeCliConfig {
        program: PathBuf::from(program),
        model: None,
        scratch_root: PathBuf::from(scratch),
        parent_env: std::env::vars_os().collect(),
        extra_env: vec![("FAKE_CLAUDE_SCENARIO".into(), scenario.into())],
    });
    match cli.complete(&request, &CancelToken::default()) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_real_claude;

    #[test]
    fn only_the_fake_cli_is_accepted() {
        for real in ["claude", "claude.exe", "claude.cmd", "bin/Claude.EXE", "/usr/bin/claude"] {
            assert!(is_real_claude(real), "{real}");
        }
        for fake in ["fake-claude", "fake-claude.exe", "target/debug/fake-claude"] {
            assert!(!is_real_claude(fake), "{fake}");
        }
    }
}
