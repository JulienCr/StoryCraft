"""Hand-rolled mutation check for the spike (ADR-005). Not run in CI: it rewrites source files in place and restores them.

Usage, from a clean tree: python poc/ai-spike/mutation-check.py [mutation name ...]
Each mutation replaces one anchor in one file, runs the whole test suite, and must make at least one test fail.
Exit status is 1 when a mutation survives.
"""

import pathlib
import subprocess
import sys

SPIKE = pathlib.Path(__file__).resolve().parent

MUTATIONS = [
    ("neighbour spans become editable", "src/proposal.rs", "if span.role != SpanRole::Target {", "if false {"),
    ("citation quote not verified", "src/proposal.rs", "if citation.quote.is_empty() || !span.text.contains(&citation.quote) {", "if false {"),
    ("ambiguous quote accepted", "src/proposal.rs", "if total > 1 {", "if false {"),
    ("denial count taken from diagnostics", "src/gateway.rs", "denied_tool_requests = output.denied_tool_requests;", "denied_tool_requests = output.diagnostics.len();"),
    ("overlapping quote not counted", "src/proposal.rs", "let mut from = start + first_char;", "let mut from = start + expected.len();"),
    ("instruction left out of the estimate", "src/gateway.rs", "estimated_tokens: estimate_tokens(payload.len()),", "estimated_tokens: request.pack.estimated_tokens(),"),
    ("newline replacement accepted", "src/proposal.rs", "if replacement.contains(['\\n', '\\r']) {", "if false {"),
    ("lone CR replacement accepted", "src/proposal.rs", "replacement.contains(['\\n', '\\r'])", "replacement.contains('\\n')"),
    ("hidden controls in replacement accepted", "src/proposal.rs", "    if has_hidden_controls(replacement) {", "    if false {"),
    ("hidden controls in rationale accepted", "src/proposal.rs", "if has_hidden_controls(&wire.rationale) {", "if false {"),
    ("rationale cap off", "src/proposal.rs", "wire.rationale.chars().count() > MAX_RATIONALE_CHARS", "false"),
    ("rationale cap off by one", "src/proposal.rs", "wire.rationale.chars().count() > MAX_RATIONALE_CHARS", "wire.rationale.chars().count() >= MAX_RATIONALE_CHARS"),
    ("analysis may carry a patch", "src/proposal.rs", "wire.target.is_some() || wire.expected_text.is_some() || wire.replacement.is_some()", "false"),
    ("citation required no more", "src/proposal.rs", "if wire.citations.is_empty() {", "if false {"),
    ("task/kind match ignored", "src/proposal.rs", "if !kind_ok {", "if false {"),
    ("stale check skipped", "src/diff.rs", "if text_hash(&block.text) != anchor.block_text_hash {", "if false {"),
    ("unknown wire fields accepted", "src/wire.rs", "#[serde(deny_unknown_fields)]\npub struct WireProposal", "pub struct WireProposal"),
    ("zero-width characters not hidden", "src/pack.rs", "            | '\\u{200B}'..='\\u{200F}'\n", ""),
    ("hidden characters in extra spans accepted", "src/pack.rs", "        if has_hidden_controls(text) {", "        if false {"),
    ("pack cap off", "src/pack.rs", "if pack.total_bytes() > self.limits.max_bytes {", "if false {"),
    ("env_clear removed", "src/claude_cli.rs", "        cmd.env_clear();\n", ""),
    ("env allowlist ignored", "src/claude_cli.rs", "if ENV_ALLOWLIST.contains(&name.as_str()) {", "if true {"),
    ("empty tool list dropped", "src/claude_cli.rs", '["--tools", "", "--permission-mode"', '["--permission-mode"'),
    ("session persistence left on", "src/claude_cli.rs", '["--no-session-persistence", "--safe-mode"', '["--safe-mode"'),
    ("scratch dir is the cwd of the parent", "src/claude_cli.rs", "cmd.args(&args).current_dir(&scratch.0);", "cmd.args(&args);"),
    ("timeout never fires", "src/claude_cli.rs", "Ok(None) if Instant::now() >= deadline => break Err(ProviderError::Timeout),", "Ok(None) if false => break Err(ProviderError::Timeout),"),
    ("cancel ignored", "src/claude_cli.rs", "if cancel.is_cancelled() {\n            break Err(ProviderError::Cancelled);", "if false {\n            break Err(ProviderError::Cancelled);"),
    ("output cap ignored", "src/claude_cli.rs", "if exceeded.load(Ordering::SeqCst) {\n            break Err", "if false {\n            break Err"),
    ("output cap off by one", "src/claude_cli.rs", "if buf.len() > cap {", "if buf.len() >= cap {"),
    ("model name leading dash allowed", "src/claude_cli.rs", "&& name.starts_with(|c: char| c.is_ascii_alphanumeric())", ""),
    ("is_error envelope ignored", "src/claude_cli.rs", "if envelope.is_error {", "if false {"),
    ("local consent bypass removed", "src/gateway.rs", "if locality == Locality::Local { Vec::new() }", "if false { Vec::new() }"),
    ("consent check removed", "src/gateway.rs", "if !missing.is_empty() {", "if false {"),
    ("local-only check removed", "src/gateway.rs", "if self.consent.local_only && locality != Locality::Local {", "if false {"),
    ("per-request budget off", "src/gateway.rs", "if estimate > self.max_tokens_per_request {", "if false {"),
    (
        "consent not bound to model",
        "src/gateway.rs",
        "let key = ProviderKey { provider_id: info.provider_id.clone(), model: info.model.clone() };",
        'let key = ProviderKey { provider_id: info.provider_id.clone(), model: String::from("sim-1") };',
    ),
]


def main() -> int:
    only = sys.argv[1:]
    survivors = []
    ran = 0
    for name, rel, old, new in MUTATIONS:
        if only and name not in only:
            continue
        path = SPIKE / rel
        original = path.read_bytes().decode("utf-8")
        assert original.count(old) == 1, f"anchor for {name!r} must occur exactly once in {rel}, found {original.count(old)}"
        path.write_bytes(original.replace(old, new, 1).encode("utf-8"))
        try:
            proc = subprocess.run(
                ["cargo", "test", "--locked", "--manifest-path", str(SPIKE / "Cargo.toml"), "--no-fail-fast"],
                capture_output=True,
                text=True,
                timeout=600,
            )
        finally:
            path.write_bytes(original.encode("utf-8"))
        out = proc.stdout + proc.stderr
        failed = sorted({line.split()[1] for line in out.splitlines() if line.startswith("test ") and line.endswith("FAILED")})
        killed = bool(failed) or "could not compile" in out
        ran += 1
        if not killed:
            survivors.append(name)
        print(f"{'KILLED' if killed else 'SURVIVED':9} {name}  ->  {', '.join(failed) or ('compile error' if killed else '-')}", flush=True)
    print(f"{ran} mutations run, survivors: {survivors}")
    return 1 if survivors else 0


if __name__ == "__main__":
    sys.exit(main())
