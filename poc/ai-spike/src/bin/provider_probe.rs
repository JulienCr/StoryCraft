//! Test helper. Runs the `claude -p` adapter from a process whose real environment holds secrets, to show
//! the child never receives them. Usage: `provider-probe <program> <scenario file> <scratch root>`.

use std::path::PathBuf;
use std::process::ExitCode;

use storycraft_ai_spike::claude_cli::{ClaudeCli, ClaudeCliConfig};
use storycraft_ai_spike::doc::{Block, Doc};
use storycraft_ai_spike::pack::{PackBuilder, PackLimits};
use storycraft_ai_spike::provider::{AiProvider, AiRequest, CancelToken, RequestLimits, TaskKind};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [program, scenario, scratch] = args.as_slice() else {
        eprintln!("usage: provider-probe <program> <scenario> <scratch root>");
        return ExitCode::from(2);
    };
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
