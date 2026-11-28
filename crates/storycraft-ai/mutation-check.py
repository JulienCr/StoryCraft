"""Hand-rolled mutation check for crates/storycraft-ai (ADR-005). Not run in CI: it rewrites source files and restores them.

Usage, from a clean tree: python crates/storycraft-ai/mutation-check.py [--check] [mutation name ...]
Each mutation applies one or more anchored edits, runs the whole test suite (claude-cli feature on), and must make at
least one test fail. `--check` only verifies that every anchor occurs exactly once. Exit status is 1 when a mutation
survives or does not compile (a compile error is not a kill: fix the mutation).
"""

import pathlib
import subprocess
import sys

CRATE = pathlib.Path(__file__).resolve().parent
ROOT = CRATE.parent.parent
TEST_CMD = ["cargo", "test", "--locked", "-p", "storycraft-ai", "--features", "claude-cli", "--no-fail-fast"]
TIMEOUT_SECONDS = 900

P = "src/proposal.rs"
G = "src/gateway.rs"
K = "src/pack.rs"
B = "src/budget.rs"
C = "src/claude_cli.rs"
A = "src/audit.rs"
S = "src/settings.rs"
R = "src/provider.rs"

# (name, [(file, anchor, replacement), ...])
MUTATIONS = [
    # --- ported from the spike ---
    ("neighbour spans become editable", [(P, "if span.role != SpanRole::Target {", "if false {")]),
    ("citation quote not verified", [(P, "if citation.quote.is_empty() || !span.text.contains(&citation.quote) {", "if false {")]),
    ("ambiguous quote accepted", [(P, "if total > 1 {", "if false {")]),
    ("denial count taken from diagnostics", [(G, "entry.denied_tool_requests = output.denied_tool_requests;", "entry.denied_tool_requests = output.diagnostics.len();")]),
    ("overlapping quote not counted", [(P, "let mut from = start + first_char;", "let mut from = start + expected.len();")]),
    ("instruction left out of the estimate", [(G, "estimated_tokens: estimate_tokens(payload.len()),", "estimated_tokens: request.pack.estimated_tokens(),")]),
    ("newline replacement accepted", [(P, "if replacement.contains(['\\n', '\\r']) {", "if false {")]),
    ("lone CR replacement accepted", [(P, "replacement.contains(['\\n', '\\r'])", "replacement.contains('\\n')")]),
    ("hidden controls in replacement accepted", [(P, "    if has_hidden_controls(replacement) {", "    if false {")]),
    ("hidden controls in rationale accepted", [(P, "if has_hidden_controls(&wire.rationale) {", "if false {")]),
    ("rationale cap off", [(P, "wire.rationale.chars().count() > MAX_RATIONALE_CHARS", "false")]),
    ("rationale cap off by one", [(P, "wire.rationale.chars().count() > MAX_RATIONALE_CHARS", "wire.rationale.chars().count() >= MAX_RATIONALE_CHARS")]),
    ("analysis may carry a patch", [(P, "wire.target.is_some() || wire.expected_text.is_some() || wire.replacement.is_some()", "false")]),
    ("citation required no more", [(P, "if wire.citations.is_empty() {", "if false {")]),
    ("task/kind match ignored", [(P, "if !kind_ok {", "if false {")]),
    ("stale check skipped", [("src/diff.rs", "if text_hash(&block.text) != anchor.block_text_hash {", "if false {")]),
    ("unknown wire fields accepted", [("src/wire.rs", "#[serde(deny_unknown_fields)]\npub struct WireProposal", "pub struct WireProposal")]),
    ("zero-width characters not hidden", [(K, "        | '\\u{200B}'..='\\u{200F}'\n", "")]),
    ("pack cap off", [(K, "if pack.total_bytes() > self.limits.max_bytes {", "if false {")]),
    ("env_clear removed", [(C, "        cmd.env_clear();\n", "")]),
    ("env allowlist ignored", [(C, "if ENV_ALLOWLIST.contains(&name.as_str()) {", "if true {")]),
    ("empty tool list dropped", [(C, '["--tools", "", "--permission-mode"', '["--permission-mode"')]),
    ("session persistence left on", [(C, '["--no-session-persistence", "--safe-mode"', '["--safe-mode"')]),
    ("safe mode dropped", [(C, '"--no-session-persistence", "--safe-mode", "--strict-mcp-config"', '"--no-session-persistence", "--strict-mcp-config"')]),
    ("permission mode loosened", [(C, '"--permission-mode", "dontAsk"', '"--permission-mode", "default"')]),
    ("model flag dropped", [(C, 'args.extend(["--model", model.as_str()].iter().map(OsString::from));', "")]),
    ("scratch dir is the cwd of the parent", [(C, "cmd.args(&args).current_dir(&scratch.0);", "cmd.args(&args);")]),
    ("scratch dir never removed", [(C, "let _ = std::fs::remove_dir_all(&self.0);", "")]),
    ("timeout never fires", [(C, "Ok(None) if Instant::now() >= deadline => break Err(ProviderError::Timeout),", "Ok(None) if false => break Err(ProviderError::Timeout),")]),
    ("cancel ignored", [(C, "if cancel.is_cancelled() {\n            break Err(ProviderError::Cancelled);", "if false {\n            break Err(ProviderError::Cancelled);")]),
    ("output cap ignored", [(C, "if exceeded.load(Ordering::SeqCst) {\n            break Err", "if false {\n            break Err")]),
    ("output cap off by one", [(C, "if buf.len() > cap {", "if buf.len() >= cap {")]),
    ("model name leading dash allowed", [(C, "&& name.starts_with(|c: char| c.is_ascii_alphanumeric())", "")]),
    ("is_error envelope ignored", [(C, "if envelope.is_error {", "if false {")]),
    ("shim not detected", [(C, "        if is_shim(&self.config.program) {\n            return Availability::UnsupportedShim;", "        if false {\n            return Availability::UnsupportedShim;")]),
    ("shim launched anyway", [(C, "        if is_shim(&self.config.program) {\n            return Err(", "        if false {\n            return Err(")]),
    ("local consent bypass removed", [(G, "if locality == Locality::Local { Vec::new() }", "if false { Vec::new() }")]),
    ("consent check removed", [(G, "if !missing.is_empty() {", "if false {")]),
    ("local-only check removed", [(G, "AiCeiling::LocalOnly if locality != Locality::Local => return", "AiCeiling::LocalOnly if false => return")]),
    ("per-request budget off", [(B, "if estimate > self.max_tokens_per_request {", "if false {")]),
    ("consent not bound to model", [(G, "model: info.model.clone(), endpoint: info.endpoint.clone() };", 'model: String::from("sim-1"), endpoint: info.endpoint.clone() };')]),
    # --- budget ---
    ("per-request budget off by one", [(B, "if estimate > self.max_tokens_per_request {", "if estimate >= self.max_tokens_per_request {")]),
    ("daily request cap off by one", [(B, "if self.used_requests >= self.max_requests_per_day {", "if self.used_requests > self.max_requests_per_day {")]),
    ("daily token cap off by one", [(B, "if self.used_tokens.saturating_add(estimate) > self.max_tokens_per_day {", "if self.used_tokens.saturating_add(estimate) >= self.max_tokens_per_day {")]),
    ("real usage ignored", [(B, "self.used_tokens = self.used_tokens.saturating_sub(estimate).saturating_add(input.saturating_add(*output));", "let _ = (estimate, input, output);")]),
    ("day change never resets the counters", [(B, "if self.day.is_some_and(|last| last != day) {", "if false {")]),
    # --- star 6: ceiling, grants, settings ---
    ("off ceiling ignored", [(G, "AiCeiling::Off => return Err(GatewayError::AiOff),", "AiCeiling::Off => {}")]),
    ("project policy accepts unknown fields", [(S, "#[serde(deny_unknown_fields)]\npub struct ProjectAiPolicy", "pub struct ProjectAiPolicy")]),
    ("missing ceiling means allowed", [(S, "    #[default]\n    Off,\n    LocalOnly,\n    Allowed,", "    Off,\n    LocalOnly,\n    #[default]\n    Allowed,")]),
    ("grants not bound to the endpoint", [(G, "model: info.model.clone(), endpoint: info.endpoint.clone() };", "model: info.model.clone(), endpoint: None };")]),
    ("grants shared across projects", [(S, "self.grants.get(project_key).cloned().unwrap_or_default()", "self.grants.values().next().cloned().unwrap_or_default()")]),
    # --- star 11: notes ---
    ("notes sent as manuscript", [("src/prompt.rs", "partition(|s| s.role == SpanRole::Note)", "partition(|_s| false)")]),
    ("private flag lost", [("src/prompt.rs", 'value["private"] = json!(span.scope == Scope::PrivateNotes);', 'value["private"] = json!(false);')]),
    ("notes label dropped", [("src/prompt.rs", 'json!({ "label": NOTES_LABEL, "spans"', 'json!({ "label": "", "spans"')]),
    ("private notes not behind their own scope", [(K, "self.push(SpanRole::Note, Scope::PrivateNotes, source, text);", "self.push(SpanRole::Note, Scope::Notes, source, text);")]),
    # --- star 16: hidden characters ---
    ("hidden characters not stripped", [(K, "        if !is_hidden_control(c) {\n            out.push(c);", "        if true {\n            out.push(c);")]),
    ("removals recorded with no width", [(K, "_ => removed.push((out.len(), c.len_utf8())),", "_ => removed.push((out.len(), 0)),")]),
    ("range covering a removal accepted", [(K, "(start_shift == end_shift).then_some((start + start_shift, end + end_shift))", "Some((start + start_shift, end + end_shift))")]),
    ("start border off by one", [(K, "filter(|(at, _)| *at <= start)", "filter(|(at, _)| *at < start)")]),
    ("end border off by one", [(K, "filter(|(at, _)| *at < end)", "filter(|(at, _)| *at <= end)")]),
    ("anchor taken on the sent copy offsets", [(P, "span.offsets.to_real(start, start + expected.len()).ok_or(Rejection::RangeCoversHiddenCharacters)?", "(start, start + expected.len())")]),
    ("staleness hash taken on the sent copy", [(K, "let text_hash = text_hash(real_text);", "let text_hash = text_hash(&text);")]),
    ("no warning for stripped characters", [(K, ".filter(|s| s.stripped_chars > 0)", ".filter(|_| false)")]),
    ("apply trusts the anchor range", [("src/diff.rs", "if text.get(anchor.start_byte..anchor.end_byte) != Some(anchor.expected_text.as_str()) {", "if false {")]),
    # --- star 13: concurrency ---
    ("scene exclusion off", [(G, "if first_attempt && let Some(busy)", "if false && let Some(busy)")]),
    ("scene never locked", [(G, "inner.in_flight.extend(scenes.iter().cloned());", "")]),
    ("scene never released", [(G, "self.gateway.lock().in_flight.retain(|s| !self.scenes.contains(s));", "let _ = &self.gateway;")]),
    (
        "scene check and scene lock in two critical sections",
        [
            (
                G,
                "        let index = inner.audit.push(entry);\n        let scenes = request.pack.exclusion_scenes();",
                "        drop(inner);\n        std::thread::sleep(Duration::from_millis(50));\n        let mut inner = self.lock();\n"
                "        let index = inner.audit.push(entry);\n        let scenes = request.pack.exclusion_scenes();",
            )
        ],
    ),
    ("rewrite locks the scenes of its neighbours too", [(K, "        if !targets.is_empty() {\n            return targets;", "        if false {\n            return targets;")]),
    (
        "request counted when it ends instead of when it is admitted",
        [
            (B, "        self.used_requests += 1;\n        self.used_tokens += estimate;\n        Ok(self.epoch)", "        Ok(self.epoch)"),
            (B, "    pub fn settle(&mut self, estimate: u64, epoch: u64, usage: Option<&Usage>) {", "    pub fn settle(&mut self, estimate: u64, epoch: u64, usage: Option<&Usage>) {\n        self.used_requests += 1;\n        self.used_tokens += estimate;"),
        ],
    ),
    ("a settlement from an earlier day corrupts the new day", [(B, "        if epoch != self.epoch {\n            return;\n        }\n", "")]),
    ("a re-created budget reuses an old epoch", [(G, ".max(inner.epoch_floor) + 1;", " + 1;")]),
    ("stderr past its cap is no longer drained", [(C, "            None => buf.extend_from_slice(&chunk[..n.min(cap.saturating_sub(buf.len()))]),", "            None => {\n                buf.extend_from_slice(&chunk[..n]);\n                if buf.len() > cap {\n                    break;\n                }\n            }")]),
    ("pipe readers are joined after a kill", [(C, "    drop(writer);\n    let status = outcome?;", "    let _ = out_rx.recv();\n    let status = outcome?;")]),
    ("pipe readers are awaited without a bound", [(C, "out_rx.recv_timeout(remaining())", "out_rx.recv()")]),
    # --- star 14: retry ---
    ("every provider error is retried", [(G, "let retry = matches!(error, ProviderError::HttpStatus(status) if is_retryable_status(status));", "let retry = true;")]),
    ("a second retry is allowed", [(G, "if !(retry && attempt == 1) {", "if !retry {")]),
    ("status 428 retried", [(R, "status == 429 ||", "status == 428 || status == 429 ||")]),
    ("status 600 retried", [(R, "(500..=599).contains(&status)", "(500..=600).contains(&status)")]),
    ("status 499 retried", [(R, "(500..=599).contains(&status)", "(499..=599).contains(&status)")]),
    ("retry does not wait", [(G, "let deadline = Instant::now() + self.lock().retry_delay;", "let deadline = Instant::now();")]),
    ("cancel ignored while waiting to retry", [(G, "            if cancel.is_cancelled() {\n                return false;", "            if false {\n                return false;")]),
    ("cancellation after a zero-length wait ignored", [(G, "        !cancel.is_cancelled()\n    }", "        true\n    }")]),
    ("a refused retry hides the original error", [(G, "Err(refusal) => return Err(first_error.map_or(refusal, GatewayError::Provider)),", "Err(refusal) => return Err(refusal),")]),
    # --- star 7: audit ---
    ("purge_older_than erases a row exactly N days old", [(A, "self.purge_sent_text(..older_than_cutoff(days, now))", "self.purge_sent_text(..=older_than_cutoff(days, now))")]),
    ("purge_older_than counts days as hours", [(A, "i64::from(days) * 86_400", "i64::from(days) * 3_600")]),
    ("purge ignores the range", [(A, ".filter(|e| range.contains(&e.at))", ".filter(|_| true)")]),
    ("purge counts rows without text", [(A, "if matches!(entry.sent_text, SentText::Kept(_)) {", "if true {")]),
    ("sent text never kept", [(G, "if inner.audit_policy.keep_sent_text {", "if false {")]),
    ("manifest-only policy ignored", [(G, "if inner.audit_policy.keep_sent_text {", "if true {")]),
    ("manifest-only is the default", [(A, "Self { keep_sent_text: true }", "Self { keep_sent_text: false }")]),
    ("kept text is not the sent payload", [(G, "entry.sent_text = SentText::Kept(payload.to_string());", "entry.sent_text = SentText::Kept(request.instruction.clone());")]),
    ("audit rows carry no time", [(G, "at: self.clock.now_unix_secs(),", "at: 0,")]),
]


def apply_edits(edits):
    """Returns the original bytes per file; raises when an anchor is not unique."""
    originals = {}
    for rel, old, _ in edits:
        path = CRATE / rel
        originals.setdefault(path, path.read_bytes().decode("utf-8"))
    current = dict(originals)
    for rel, old, new in edits:
        path = CRATE / rel
        assert current[path].count(old) == 1, f"anchor must occur exactly once in {rel}, found {current[path].count(old)}: {old!r}"
        current[path] = current[path].replace(old, new, 1)
    return originals, current


def run_tests():
    proc = subprocess.Popen(TEST_CMD, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    try:
        out, _ = proc.communicate(timeout=TIMEOUT_SECONDS)
        return out, False
    except subprocess.TimeoutExpired:
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)], capture_output=True) if sys.platform == "win32" else proc.kill()
        out, _ = proc.communicate()
        return out, True


def main() -> int:
    args = sys.argv[1:]
    check_only = "--check" in args
    only = [a for a in args if a != "--check"]
    survivors, invalid, ran = [], [], 0
    names = [name for name, _ in MUTATIONS]
    assert len(names) == len(set(names)), "mutation names must be unique"
    for name, edits in MUTATIONS:
        if only and name not in only:
            continue
        originals, mutated = apply_edits(edits)
        if check_only:
            continue
        for path, text in mutated.items():
            path.write_bytes(text.encode("utf-8"))
        try:
            out, hung = run_tests()
        finally:
            for path, text in originals.items():
                path.write_bytes(text.encode("utf-8"))
        failed = sorted({line.split()[1] for line in out.splitlines() if line.startswith("test ") and line.endswith("FAILED")})
        compile_error = "could not compile" in out
        ran += 1
        if compile_error:
            invalid.append(name)
            status = "INVALID "
        elif failed or hung:
            status = "KILLED  "
        else:
            survivors.append(name)
            status = "SURVIVED"
        print(f"{status} {name}  ->  {', '.join(failed) or ('hung' if hung else 'compile error' if compile_error else '-')}", flush=True)
    if check_only:
        print(f"{len(MUTATIONS)} mutations, every anchor is unique")
        return 0
    print(f"{ran} mutations run, survivors: {survivors}, invalid: {invalid}")
    return 1 if survivors or invalid else 0


if __name__ == "__main__":
    sys.exit(main())
