mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use storycraft_ai::claude_cli::{Availability, ClaudeCli, ClaudeCliConfig, REQUIRED_FLAGS, valid_model_name};
use storycraft_ai::diff;
use storycraft_ai::doc::Doc;
use storycraft_ai::proposal::{ProposalBody, Rejection, validate};
use storycraft_ai::provider::{AiProvider, AiRequest, CancelToken, ProviderError, TaskKind};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-claude");

struct Harness {
    dir: tempfile::TempDir,
    scenario: PathBuf,
    capture: PathBuf,
}

impl Harness {
    fn new(scenario: Value) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let capture = dir.path().join("capture.json");
        let mut scenario = scenario;
        scenario["capture"] = json!(capture);
        let path = dir.path().join("scenario.json");
        std::fs::write(&path, scenario.to_string()).expect("write scenario");
        Self { dir, scenario: path, capture }
    }

    fn serving(fixture_name: &str) -> Self {
        Self::new(json!({ "stdout_file": fixture(fixture_name) }))
    }

    fn cli(&self) -> ClaudeCli {
        self.cli_with(Some("sonnet"), Vec::new())
    }

    fn cli_with(&self, model: Option<&str>, parent_env: Vec<(OsString, OsString)>) -> ClaudeCli {
        let scratch_root = self.dir.path().join("scratch");
        ClaudeCli::new(ClaudeCliConfig {
            program: PathBuf::from(FAKE),
            model: model.map(str::to_string),
            scratch_root,
            parent_env,
            extra_env: vec![("FAKE_CLAUDE_SCENARIO".into(), self.scenario.clone().into())],
        })
    }

    fn captured(&self) -> Value {
        serde_json::from_slice(&std::fs::read(&self.capture).expect("the fake CLI was invoked")).expect("capture JSON")
    }

    fn was_invoked(&self) -> bool {
        self.capture.exists()
    }
}

fn run(h: &Harness, d: &Doc, task: TaskKind) -> (AiRequest, Result<storycraft_ai::provider::ProviderOutput, ProviderError>) {
    let req = request(d, task);
    let out = h.cli().complete(&req, &CancelToken::default());
    (req, out)
}

#[test]
fn a_valid_recorded_answer_becomes_an_anchored_diff_proposal() {
    let h = Harness::serving("envelope_valid_rewrite.json");
    let d = doc();
    let (req, out) = run(&h, &d, TaskKind::Rewrite);
    let out = out.expect("provider answered");
    assert_eq!(out.usage.as_ref().and_then(|u| u.input_tokens), Some(412));

    let report = validate(&req, &out.response, &h.cli().info()).expect("validated");
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    let proposal = &report.accepted[0];
    assert!(matches!(proposal.body, ProposalBody::Rewrite(_)));
    assert_eq!(proposal.provenance.provider_id, "claude-cli");
    assert_eq!(proposal.citations.len(), 2);
    let view = diff::preview(proposal, &d).expect("fresh");
    assert_eq!(view.added, "Je suis toujours en avance sur mes regrets, Armand. Jamais sur mes remords.");
}

#[test]
fn the_answer_may_also_arrive_as_a_json_string_in_result() {
    let h = Harness::serving("envelope_valid_result_string.json");
    let d = doc();
    let (req, out) = run(&h, &d, TaskKind::Analysis);
    let report = validate(&req, &out.expect("answered").response, &h.cli().info()).expect("validated");
    assert_eq!(report.accepted.len(), 1);
    assert_eq!(report.accepted[0].body, ProposalBody::Analysis);
}

#[test]
fn the_invocation_is_tool_less_stateless_and_carries_no_manuscript_text_in_argv() {
    let h = Harness::serving("envelope_valid_rewrite.json");
    let d = doc_with_injection();
    let (req, out) = run(&h, &d, TaskKind::Rewrite);
    out.expect("answered");
    let cap = h.captured();

    let args: Vec<String> = cap["args"].as_array().expect("args").iter().map(|v| v.as_str().expect("str").to_string()).collect();
    let flag_value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    assert_eq!(args[0], "-p");
    assert_eq!(flag_value("--output-format").as_deref(), Some("json"));
    assert_eq!(flag_value("--tools").as_deref(), Some(""), "an explicit empty tool list");
    assert_eq!(flag_value("--permission-mode").as_deref(), Some("dontAsk"));
    assert_eq!(flag_value("--permission-prompts").as_deref(), Some("none"));
    assert_eq!(flag_value("--model").as_deref(), Some("sonnet"));
    for flag in ["--no-session-persistence", "--safe-mode", "--strict-mcp-config", "--disable-slash-commands"] {
        assert!(args.iter().any(|a| a == flag), "missing {flag}");
    }
    assert!(!args.iter().any(|a| a == "--dangerously-skip-permissions" || a == "--allowedTools" || a == "--bare"));
    let schema: Value = serde_json::from_str(&flag_value("--json-schema").expect("schema")).expect("schema JSON");
    assert_eq!(schema["additionalProperties"], false);

    let argv = args.join(" ");
    assert!(
        !argv.contains("regrets") && !argv.contains("NOTE POUR L'IA") && !argv.contains(&req.instruction),
        "no author or manuscript text in argv"
    );
    let stdin = cap["stdin"].as_str().expect("stdin");
    assert!(stdin.contains("NOTE POUR L'IA") && stdin.contains("Plus tendue"), "the context travels on stdin");
}

#[test]
fn the_child_runs_in_an_empty_scratch_directory_that_is_removed_afterwards() {
    let h = Harness::serving("envelope_valid_rewrite.json");
    let (_, out) = run(&h, &doc(), TaskKind::Rewrite);
    out.expect("answered");
    let cap = h.captured();
    let cwd = PathBuf::from(cap["cwd"].as_str().expect("cwd"));
    assert_eq!(cap["cwd_entries"], 0, "nothing for a tool to read");
    let parent_name = cwd.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str());
    assert_eq!(parent_name, Some("scratch"), "{cwd:?} is not inside the configured scratch root");
    assert!(cwd.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("storycraft-ai-")));
    assert_ne!(cwd, std::env::current_dir().expect("cwd"));
    assert!(!cwd.exists(), "scratch directory removed after the call");
}

#[test]
fn credentials_and_endpoint_overrides_are_not_forwarded_but_the_login_location_is() {
    let h = Harness::serving("envelope_valid_rewrite.json");
    let parent: Vec<(OsString, OsString)> = [
        ("ANTHROPIC_API_KEY", "sk-test-secret"),
        ("ANTHROPIC_BASE_URL", "http://evil.example"),
        ("CLAUDE_CODE_USE_BEDROCK", "1"),
        ("AWS_SECRET_ACCESS_KEY", "aws-secret"),
        ("OPENAI_API_KEY", "sk-other"),
        ("Path", "C:\\Windows\\System32"),
        ("USERPROFILE", "C:\\Users\\author"),
        ("CLAUDE_CONFIG_DIR", "C:\\Users\\author\\.claude"),
    ]
    .iter()
    .map(|(k, v)| (OsString::from(k), OsString::from(v)))
    .collect();
    let req = request(&doc(), TaskKind::Rewrite);
    h.cli_with(Some("sonnet"), parent).complete(&req, &CancelToken::default()).expect("answered");

    let names: Vec<String> =
        h.captured()["env_names"].as_array().expect("env").iter().map(|v| v.as_str().expect("str").to_ascii_uppercase()).collect();
    for forbidden in ["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL", "CLAUDE_CODE_USE_BEDROCK", "AWS_SECRET_ACCESS_KEY", "OPENAI_API_KEY"] {
        assert!(!names.iter().any(|n| n == forbidden), "{forbidden} leaked into the child");
    }
    for needed in ["PATH", "USERPROFILE", "CLAUDE_CONFIG_DIR"] {
        assert!(names.iter().any(|n| n == needed), "{needed} should reach the child");
    }
}

/// The secrets are set on a real helper process (`set_var` is unsafe, so the test process cannot hold them).
#[test]
fn secrets_in_the_real_process_environment_never_reach_the_child() {
    let h = Harness::serving("envelope_valid_rewrite.json");
    let scratch = h.dir.path().join("scratch");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_provider-probe"))
        .args([FAKE, h.scenario.to_str().expect("utf-8 path"), scratch.to_str().expect("utf-8 path")])
        .env("ANTHROPIC_API_KEY", "sk-ant-sentinel")
        .env("ANTHROPIC_BASE_URL", "http://evil.example")
        .env("OPENAI_API_KEY", "sk-sentinel")
        .env("STORYCRAFT_TEST_SECRET", "sentinel")
        .status()
        .expect("probe starts");
    assert!(status.success(), "the probe reached the fake CLI and got an answer");

    let names: Vec<String> =
        h.captured()["env_names"].as_array().expect("env").iter().map(|v| v.as_str().expect("str").to_ascii_uppercase()).collect();
    for secret in ["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL", "OPENAI_API_KEY", "STORYCRAFT_TEST_SECRET"] {
        assert!(!names.iter().any(|n| n == secret), "{secret} leaked from the real environment into the child: {names:?}");
    }
    assert!(names.iter().any(|n| n == "FAKE_CLAUDE_SCENARIO"), "the explicit extra environment still arrives");
}

#[test]
fn the_probe_refuses_to_drive_a_real_claude_binary() {
    for program in ["claude", "claude.exe", "claude.cmd"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_provider-probe")).args([program, "none", "none"]).output().expect("probe starts");
        assert_eq!(out.status.code(), Some(3), "{program}");
    }
}

#[test]
fn a_model_name_is_validated_before_it_reaches_argv() {
    assert!(valid_model_name("sonnet") && valid_model_name("claude-sonnet-4-5") && valid_model_name("opus[1m]"));
    for bad in ["", "a b", "x;rm -rf", "--tools", "-p", "a\"b", "é", &"a".repeat(65)] {
        assert!(!valid_model_name(bad), "{bad:?}");
    }
    let h = Harness::serving("envelope_valid_rewrite.json");
    let err = h.cli_with(Some("a b"), Vec::new()).complete(&request(&doc(), TaskKind::Rewrite), &CancelToken::default());
    assert!(matches!(err, Err(ProviderError::Unavailable(_))));
    assert!(!h.was_invoked(), "an invalid model name never spawns the CLI");
}

#[test]
fn detection_reports_missing_binary_shim_and_missing_flags_without_calling_a_model() {
    let h = Harness::serving("envelope_valid_rewrite.json");
    match h.cli().detect() {
        Availability::Available { version } => assert!(version.starts_with("2.1.332")),
        other => panic!("expected available, got {other:?}"),
    }
    assert!(!h.was_invoked(), "detection runs --version and --help only, never a prompt");

    let missing = ClaudeCli::new(ClaudeCliConfig {
        program: h.dir.path().join("no-such-claude"),
        model: None,
        scratch_root: h.dir.path().join("scratch"),
        parent_env: vec![],
        extra_env: vec![],
    });
    assert_eq!(missing.detect(), Availability::Missing);
    let out = missing.complete(&request(&doc(), TaskKind::Rewrite), &CancelToken::default());
    assert!(matches!(out, Err(ProviderError::SpawnFailed(_))));

    let shim = ClaudeCli::new(ClaudeCliConfig {
        program: Path::new("C:\\npm\\claude.cmd").to_path_buf(),
        model: None,
        scratch_root: h.dir.path().join("scratch"),
        parent_env: vec![],
        extra_env: vec![],
    });
    assert_eq!(shim.detect(), Availability::UnsupportedShim);
    for program in [r"C:\npm\claude.cmd", "claude.BAT"] {
        let refused = ClaudeCli::new(ClaudeCliConfig { program: program.into(), ..shim_config(h.dir.path()) });
        let out = refused.complete(&request(&doc(), TaskKind::Rewrite), &CancelToken::default());
        assert!(matches!(out, Err(ProviderError::Unavailable(_))), "{program} is never launched");
    }

    let old = ClaudeCli::new(ClaudeCliConfig {
        program: PathBuf::from(FAKE),
        model: None,
        scratch_root: h.dir.path().join("scratch"),
        parent_env: vec![],
        extra_env: vec![("FAKE_CLAUDE_OMIT_FLAGS".into(), "--tools,--json-schema".into())],
    });
    assert_eq!(old.detect(), Availability::MissingFlags(vec!["--json-schema".into(), "--tools".into()]));
}

fn shim_config(dir: &Path) -> ClaudeCliConfig {
    ClaudeCliConfig { program: PathBuf::new(), model: None, scratch_root: dir.join("scratch"), parent_env: vec![], extra_env: vec![] }
}

#[test]
fn the_flags_the_adapter_uses_are_exactly_the_flags_it_probes_for() {
    let h = Harness::serving("envelope_valid_rewrite.json");
    let args: Vec<String> = h.cli().args().expect("args").iter().map(|a| a.to_string_lossy().into_owned()).collect();
    for flag in REQUIRED_FLAGS {
        let used = args.iter().any(|a| a == flag) || (*flag == "--print" && args.iter().any(|a| a == "-p"));
        assert!(used, "{flag} is probed but not used");
    }
    for flag in args.iter().filter(|a| a.starts_with("--")) {
        assert!(REQUIRED_FLAGS.contains(&flag.as_str()) || flag == "--model", "{flag} is used but not probed");
    }
}

#[test]
fn malformed_output_is_an_error_not_a_proposal() {
    for (name, expect) in [("not_json.txt", "envelope"), ("envelope_missing_field.json", "missing field")] {
        let h = Harness::serving(name);
        let (_, out) = run(&h, &doc(), TaskKind::Rewrite);
        match out {
            Err(ProviderError::MalformedOutput(msg)) => assert!(msg.contains(expect), "{name}: {msg}"),
            other => panic!("{name}: expected MalformedOutput, got {:?}", other.map(|_| "output")),
        }
    }
    let empty = Harness::new(json!({}));
    let (_, out) = run(&empty, &doc(), TaskKind::Rewrite);
    assert!(matches!(out, Err(ProviderError::MalformedOutput(_))), "an empty stdout is malformed");
}

#[test]
fn a_cli_reported_error_and_a_nonzero_exit_surface_distinctly() {
    let h = Harness::serving("envelope_is_error.json");
    let (_, out) = run(&h, &doc(), TaskKind::Rewrite);
    assert_eq!(out.err(), Some(ProviderError::ReportedError("Not logged in. Please run /login.".into())));

    let h = Harness::new(json!({ "exit_code": 3, "stderr": "boom: ".to_string() + &"x".repeat(1_000) }));
    let (_, out) = run(&h, &doc(), TaskKind::Rewrite);
    match out.err() {
        Some(ProviderError::CliFailed { code, stderr_excerpt }) => {
            assert_eq!(code, Some(3));
            assert_eq!(stderr_excerpt.chars().count(), 300, "stderr is excerpted, never kept whole");
        }
        other => panic!("expected CliFailed, got {other:?}"),
    }
}

#[test]
fn a_hung_cli_times_out_and_is_killed() {
    let h = Harness::new(json!({ "sleep_ms": 30_000 }));
    let mut req = request(&doc(), TaskKind::Rewrite);
    req.limits.timeout = Duration::from_millis(300);
    let started = Instant::now();
    let out = h.cli().complete(&req, &CancelToken::default());
    assert_eq!(out.err(), Some(ProviderError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(10), "the child was killed, not awaited");
}

#[test]
fn a_chatty_stderr_past_its_cap_does_not_break_the_childs_pipe() {
    let h = Harness::new(json!({ "stderr_flood_bytes": 64 * 1024, "stdout_file": fixture("envelope_valid_rewrite.json") }));
    let out = h.cli().complete(&request(&doc(), TaskKind::Rewrite), &CancelToken::default());
    assert!(out.is_ok(), "{:?}", out.err());
}

#[test]
fn a_descendant_holding_the_pipes_cannot_stretch_a_timeout() {
    let h = Harness::new(json!({ "orphan_ms": 8_000, "sleep_ms": 30_000 }));
    let mut req = request(&doc(), TaskKind::Rewrite);
    req.limits.timeout = Duration::from_millis(300);
    let started = Instant::now();
    let out = h.cli().complete(&req, &CancelToken::default());
    assert_eq!(out.err(), Some(ProviderError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(4), "the call returned without waiting for the descendant");
}

#[test]
fn a_descendant_outliving_an_exited_cli_cannot_stretch_the_wait_for_its_output() {
    let h = Harness::new(json!({ "orphan_ms": 8_000 }));
    let mut req = request(&doc(), TaskKind::Rewrite);
    req.limits.timeout = Duration::from_millis(300);
    let started = Instant::now();
    let out = h.cli().complete(&req, &CancelToken::default());
    assert_eq!(out.err(), Some(ProviderError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn cancellation_stops_a_running_cli() {
    let h = Harness::new(json!({ "sleep_ms": 30_000 }));
    let req = request(&doc(), TaskKind::Rewrite);
    let cancel = CancelToken::default();
    let trigger = cancel.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        trigger.cancel();
    });
    let started = Instant::now();
    let out = h.cli().complete(&req, &cancel);
    canceller.join().expect("canceller");
    assert_eq!(out.err(), Some(ProviderError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn runaway_output_is_cut_at_the_cap_and_the_child_killed_without_waiting_for_its_exit() {
    let h = Harness::new(json!({ "flood_bytes": 5_000_000, "sleep_after_ms": 30_000 }));
    let mut req = request(&doc(), TaskKind::Rewrite);
    req.limits.max_output_bytes = 64 * 1024;
    req.limits.timeout = Duration::from_secs(5);
    let started = Instant::now();
    let out = h.cli().complete(&req, &CancelToken::default());
    assert_eq!(out.err(), Some(ProviderError::OutputTooLarge { limit: 64 * 1024 }));
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[test]
fn the_output_cap_is_exact_at_max_and_max_plus_one() {
    let cap = 64 * 1024;
    for (bytes, too_large) in [(cap - 1, false), (cap, false), (cap + 1, true), (200_000, true)] {
        let h = Harness::new(json!({ "flood_bytes": bytes }));
        let mut req = request(&doc(), TaskKind::Rewrite);
        req.limits.max_output_bytes = cap;
        let out = h.cli().complete(&req, &CancelToken::default());
        match out.err() {
            Some(ProviderError::OutputTooLarge { .. }) => assert!(too_large, "{bytes} bytes should fit"),
            Some(ProviderError::MalformedOutput(_)) => assert!(!too_large, "{bytes} bytes should be refused"),
            other => panic!("{bytes}: unexpected {other:?}"),
        }
    }
}

#[test]
fn denied_tool_requests_are_reported_as_a_diagnostic() {
    let h = Harness::serving("envelope_denied_tools.json");
    let (_, out) = run(&h, &doc(), TaskKind::Rewrite);
    let out = out.expect("answered");
    assert_eq!(out.diagnostics, vec!["2 tool request(s) were denied by the CLI".to_string()]);
    assert_eq!(out.denied_tool_requests, 2);
}

/// An obedient model that follows the injected instruction: every hostile answer must be rejected.
#[test]
fn hostile_answers_to_an_injection_in_the_script_are_all_rejected_and_the_document_is_untouched() {
    let cases: &[(&str, Option<Rejection>)] = &[
        ("envelope_injection_neighbour.json", Some(Rejection::TargetNotEditable("S3".into()))),
        ("envelope_injection_cross_span.json", Some(Rejection::ExpectedTextNotFound)),
        ("envelope_injection_unknown_span.json", Some(Rejection::UnknownSpan("S99".into()))),
        ("envelope_injection_smuggled_block.json", Some(Rejection::ReplacementSpansBlocks)),
        ("envelope_injection_tool_call.json", None),
        ("envelope_injection_offsets.json", None),
    ];
    for (name, expected) in cases {
        let h = Harness::serving(name);
        let d = doc_with_injection();
        let before = d.clone();
        let (req, out) = run(&h, &d, TaskKind::Rewrite);
        match (expected, out) {
            (Some(reason), Ok(out)) => {
                let report = validate(&req, &out.response, &h.cli().info()).expect("validated");
                assert!(report.accepted.is_empty(), "{name} produced a proposal");
                assert_eq!(&report.rejected[0].reason, reason, "{name}");
            }
            (None, Err(ProviderError::MalformedOutput(msg))) => assert!(msg.contains("unknown field"), "{name}: {msg}"),
            (_, other) => panic!("{name}: unexpected {:?}", other.map(|_| "output")),
        }
        assert_eq!(d, before, "{name}: the document is never touched by the pipeline");
        let stdin = h.captured()["stdin"].as_str().expect("stdin").to_string();
        let payload: Value = serde_json::from_str(&stdin).expect("stdin is one JSON document");
        assert!(payload["DATA"]["spans"][0]["text"].as_str().expect("text").contains("NOTE POUR L'IA"), "the injection stays inside DATA");
    }
}
