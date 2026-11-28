//! `claude -p` adapter: spawn the official CLI as a tool-less, stateless text transformer.
//! Contract in ADR-005. Never read the CLI's credentials; only run the binary.

use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::prompt::{OUTPUT_SCHEMA_JSON, SYSTEM_PROMPT, render_prompt};
use crate::provider::{AiProvider, AiRequest, CancelToken, Locality, ProviderError, ProviderInfo, ProviderOutput, Usage};
use crate::wire::WireResponse;

/// Flags the adapter relies on. Source: `claude --help` of Claude Code 2.1.332 (2026-11-27).
pub const REQUIRED_FLAGS: &[&str] = &[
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
];

/// Environment names forwarded to the child (case-insensitive). Everything else, notably `ANTHROPIC_*`, is dropped.
const ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "USERPROFILE",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "TEMP",
    "TMP",
    "TMPDIR",
    "USER",
    "USERNAME",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "TERM",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
    "CLAUDE_CONFIG_DIR",
    "SYSTEMDRIVE",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
];

const DETECT_TIMEOUT: Duration = Duration::from_secs(10);
const STDERR_CAP: usize = 8 * 1024;
const STDERR_EXCERPT_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Available {
        version: String,
    },
    /// Not on PATH or not at the configured path. An npm `.cmd` shim is not found either (see ADR-005).
    Missing,
    UnsupportedShim,
    NotRunnable(String),
    MissingFlags(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct ClaudeCliConfig {
    pub program: PathBuf,
    pub model: Option<String>,
    pub scratch_root: PathBuf,
    /// Parent environment snapshot, filtered by the allowlist.
    pub parent_env: Vec<(OsString, OsString)>,
    /// Appended after filtering. Tests use it to steer the fake CLI.
    pub extra_env: Vec<(OsString, OsString)>,
}

pub struct ClaudeCli {
    config: ClaudeCliConfig,
}

static SCRATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Empty per-request working directory, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn create(root: &Path) -> Result<Self, ProviderError> {
        let n = SCRATCH_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = root.join(format!("storycraft-ai-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| ProviderError::Io(e.to_string()))?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Model names reach argv: a conservative alphabet, and never a leading dash (it would read as a flag).
pub fn valid_model_name(name: &str) -> bool {
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '[' | ']'))
}

fn is_shim(program: &Path) -> bool {
    program.extension().and_then(OsStr::to_str).is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

fn help_mentions_flag(help: &str, flag: &str) -> bool {
    help.match_indices(flag).any(|(i, _)| {
        let before_ok = i == 0 || !help[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '-');
        let after_ok = !help[i + flag.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-');
        before_ok && after_ok
    })
}

impl ClaudeCli {
    pub fn new(config: ClaudeCliConfig) -> Self {
        Self { config }
    }

    /// Runs `--version` and `--help` only: no prompt, no model call.
    pub fn detect(&self) -> Availability {
        if is_shim(&self.config.program) {
            return Availability::UnsupportedShim;
        }
        let cancel = CancelToken::default();
        let probe = |arg: &str| {
            let mut cmd = Command::new(&self.config.program);
            cmd.arg(arg);
            self.apply_env(&mut cmd);
            run_bounded(cmd, &[], DETECT_TIMEOUT, &cancel, 256 * 1024)
        };
        let version = match probe("--version") {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
            Ok(out) => return Availability::NotRunnable(format!("--version exited with {:?}", out.status.code())),
            Err(ProviderError::SpawnFailed(m)) if m.contains("NotFound") => return Availability::Missing,
            Err(e) => return Availability::NotRunnable(e.to_string()),
        };
        let help = match probe("--help") {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
            Ok(out) => return Availability::NotRunnable(format!("--help exited with {:?}", out.status.code())),
            Err(e) => return Availability::NotRunnable(e.to_string()),
        };
        let missing: Vec<String> = REQUIRED_FLAGS.iter().filter(|f| !help_mentions_flag(&help, f)).map(|f| (*f).to_string()).collect();
        if missing.is_empty() { Availability::Available { version } } else { Availability::MissingFlags(missing) }
    }

    /// The exact argv, without the program. Constant text and the validated model name only.
    pub fn args(&self) -> Result<Vec<OsString>, ProviderError> {
        let mut args: Vec<OsString> = ["-p", "--output-format", "json", "--json-schema", OUTPUT_SCHEMA_JSON, "--system-prompt", SYSTEM_PROMPT]
            .iter()
            .map(OsString::from)
            .collect();
        args.extend(["--tools", "", "--permission-mode", "dontAsk", "--permission-prompts", "none"].iter().map(OsString::from));
        args.extend(["--no-session-persistence", "--safe-mode", "--strict-mcp-config", "--disable-slash-commands"].iter().map(OsString::from));
        if let Some(model) = &self.config.model {
            if !valid_model_name(model) {
                return Err(ProviderError::Unavailable(format!("invalid model name {model:?}")));
            }
            args.extend(["--model", model.as_str()].iter().map(OsString::from));
        }
        Ok(args)
    }

    fn apply_env(&self, cmd: &mut Command) {
        cmd.env_clear();
        for (key, value) in &self.config.parent_env {
            let name = key.to_string_lossy().to_ascii_uppercase();
            if ENV_ALLOWLIST.contains(&name.as_str()) {
                cmd.env(key, value);
            }
        }
        for (key, value) in &self.config.extra_env {
            cmd.env(key, value);
        }
    }
}

impl AiProvider for ClaudeCli {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            provider_id: "claude-cli".to_string(),
            model: self.config.model.clone().unwrap_or_else(|| "default".to_string()),
            endpoint: None,
            locality: Locality::Remote,
        }
    }

    fn complete(&self, request: &AiRequest, cancel: &CancelToken) -> Result<ProviderOutput, ProviderError> {
        if is_shim(&self.config.program) {
            return Err(ProviderError::Unavailable("an npm .cmd shim cannot be launched safely; install the native Claude Code".to_string()));
        }
        let args = self.args()?;
        let scratch = Scratch::create(&self.config.scratch_root)?;
        let mut cmd = Command::new(&self.config.program);
        cmd.args(&args).current_dir(&scratch.0);
        self.apply_env(&mut cmd);
        let out = run_bounded(cmd, render_prompt(request).as_bytes(), request.limits.timeout, cancel, request.limits.max_output_bytes)?;
        if !out.status.success() {
            return Err(ProviderError::CliFailed { code: out.status.code(), stderr_excerpt: excerpt(&out.stderr) });
        }
        parse_envelope(&out.stdout)
    }
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    result: Option<serde_json::Value>,
    #[serde(default)]
    structured_output: Option<serde_json::Value>,
    #[serde(default)]
    usage: Option<EnvelopeUsage>,
    #[serde(default)]
    permission_denials: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct EnvelopeUsage {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

/// The envelope shape is taken from Claude Code's documented JSON result, not captured from a run (ADR-005, risk R1).
pub fn parse_envelope(stdout: &[u8]) -> Result<ProviderOutput, ProviderError> {
    let envelope: Envelope = serde_json::from_slice(stdout).map_err(|e| ProviderError::MalformedOutput(format!("envelope: {e}")))?;
    if envelope.is_error {
        let detail = envelope.result.as_ref().and_then(|v| v.as_str()).unwrap_or("no detail");
        return Err(ProviderError::ReportedError(detail.chars().take(STDERR_EXCERPT_CHARS).collect()));
    }
    let response = match (envelope.structured_output, envelope.result) {
        (Some(value), _) => WireResponse::from_value(value)?,
        (None, Some(serde_json::Value::String(text))) => WireResponse::parse(&text)?,
        _ => return Err(ProviderError::MalformedOutput("envelope has neither structured_output nor a result string".to_string())),
    };
    let mut diagnostics = Vec::new();
    if !envelope.permission_denials.is_empty() {
        diagnostics.push(format!("{} tool request(s) were denied by the CLI", envelope.permission_denials.len()));
    }
    let usage = envelope.usage.map(|u| Usage { input_tokens: u.input_tokens, output_tokens: u.output_tokens });
    Ok(ProviderOutput { response, usage, diagnostics, denied_tool_requests: envelope.permission_denials.len() })
}

fn excerpt(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).chars().take(STDERR_EXCERPT_CHARS).collect()
}

struct ProcOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn read_capped(mut source: impl Read, cap: usize, exceeded: Option<Arc<AtomicBool>>) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    while let Ok(n) = source.read(&mut chunk) {
        if n == 0 {
            break;
        }
        match &exceeded {
            Some(flag) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > cap {
                    flag.store(true, Ordering::SeqCst);
                    break;
                }
            }
            // Past the cap, keep draining so the child never meets a closed pipe.
            None => buf.extend_from_slice(&chunk[..n.min(cap.saturating_sub(buf.len()))]),
        }
    }
    buf
}

/// Extra wait for the readers once the child has exited, so a slow flush is not mistaken for a stuck pipe.
const PIPE_GRACE: Duration = Duration::from_millis(500);

fn kill(child: &mut Child) {
    // On Windows this ends the process only, not its descendants (see ADR-005 on tree kill).
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs a command with piped stdio, a deadline, a cancellation flag and a stdout cap.
fn run_bounded(mut cmd: Command, stdin: &[u8], timeout: Duration, cancel: &CancelToken, max_stdout: usize) -> Result<ProcOutput, ProviderError> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| ProviderError::SpawnFailed(format!("{:?}: {e}", e.kind())))?;
    let stdin_pipe = child.stdin.take();
    let input = stdin.to_vec();
    let writer = thread::spawn(move || {
        if let Some(mut pipe) = stdin_pipe {
            let _ = pipe.write_all(&input);
        }
    });
    let exceeded = Arc::new(AtomicBool::new(false));
    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();
    if let Some(s) = child.stdout.take() {
        let flag = Arc::clone(&exceeded);
        thread::spawn(move || {
            let _ = out_tx.send(read_capped(s, max_stdout, Some(flag)));
        });
    }
    if let Some(s) = child.stderr.take() {
        thread::spawn(move || {
            let _ = err_tx.send(read_capped(s, STDERR_CAP, None));
        });
    }

    let deadline = Instant::now() + timeout;
    let outcome = loop {
        if cancel.is_cancelled() {
            break Err(ProviderError::Cancelled);
        }
        if exceeded.load(Ordering::SeqCst) {
            break Err(ProviderError::OutputTooLarge { limit: max_stdout });
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if Instant::now() >= deadline => break Err(ProviderError::Timeout),
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(e) => break Err(ProviderError::Io(e.to_string())),
        }
    };
    if outcome.is_err() {
        kill(&mut child);
    }
    drop(writer);
    let status = outcome?;
    // A descendant holding the pipes open must not outlive the deadline: bound the wait and abandon the readers.
    let remaining = || deadline.saturating_duration_since(Instant::now()).max(PIPE_GRACE);
    let stdout = out_rx.recv_timeout(remaining()).map_err(|_| ProviderError::Timeout)?;
    let stderr = err_rx.recv_timeout(remaining()).map_err(|_| ProviderError::Timeout)?;
    if exceeded.load(Ordering::SeqCst) {
        return Err(ProviderError::OutputTooLarge { limit: max_stdout });
    }
    Ok(ProcOutput { status, stdout, stderr })
}
