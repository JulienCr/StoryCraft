# SC-019c plan (temporary file, deleted before review)

Branch `feat/sc-019c-ai-in-app`, from `origin/main` bb1a876. No real model call anywhere: tests use `SimulatedProvider`
(and the crate's `fake-claude` for the adapter path). Needs an open project (block ids, side tables); a plain script gets
"AI needs a project".

## Data (no migration: side tables declared at open, like `doc_settings`)

| table | class | holds | written by |
| --- | --- | --- | --- |
| `ai_policy` (row `project`) | Author | `ProjectAiPolicy {ceiling}` only | `ai.ceiling.set`, human_only, no undo step |
| `ai_proposals` | **Machine** | one immutable row per validated proposal: anchor (block id, hash, range, expected, replacement), rationale, statement, citations, provenance, request id, variant index | `ai.proposal.record`, human_only, `add_machine_row` |
| `ai_decisions` | Author | row id = proposal id, value `{status: accepted\|refused, at, block, start, end, inserted}` | `ai.proposal.accept` / `ai.proposal.refuse` as ADR-004 patches (None -> row) |
| `ai_audit` | Author | one row per `AuditEntry` (serde), exact text included until purged | `ai.audit.write`, human_only, no undo step; rides the overlay so it is saved with the project |

DECISION 1 (deviates from ADR-005 11.8 wording): the ADR says the `proposals` row goes `pending -> accepted` by patch, but
`SideClass::Machine` tables are insert-only and actions may only patch Author tables (`side.rs validate`). So status is
DERIVED: no decision row = pending, a decision row = accepted/refused. The machine row is never updated (ADR-004 I1 holds),
undo of an accept/refuse restores "pending". Stale/withdrawn stay derived too.

DECISION 2: audit rows are Author-table writes through the overlay (`ProjectLink::apply`, no history step) and mark the
session dirty, so they reach disk with the next save/autosave. Cost: asking the AI makes the project "Edited". Alternative
(rejected unless you say so): an immediate-write method in `storycraft-project`, which is outside the files I was given.

## Engine (additive; engine does NOT depend on storycraft-ai, layers stay)

New `crates/engine/src/cmd/ai.rs` + small additions in `project_file.rs` (declare tables, `ProjectLink::add_machine_row`,
audit/ceiling writers) and `sha2` in engine deps. Commands, all `.human_only()` (so MCP and the control channel refuse them):
`ai.proposal.record`, `ai.proposal.accept`, `ai.proposal.refuse`, `ai.audit.write`, `ai.ceiling.set`.
- accept `{proposalId, blockId, blockHash, start, end, expected, replacement, decision}`: finds the paragraph by block id,
  CAS = SHA-256 of the whole block text equals `blockHash` (ADR-005 11.7) and `text[start..end] == expected`; then ONE
  `Session::group`: `storycraft_bible::apply_text_edits` (same styled edit path as rename) + patch `ai_decisions/<id>`.
  Any mismatch = error `stale: ...`, nothing applied (group aborted). Refused during collaboration like `bible.apply`.
- refuse: group with only the decision patch (one undo step, text untouched).

## Settings and consent (app level, `persist.rs` additive `[ai]`, `#[serde(default)]`)

`Prefs.ai = AiPrefs { settings: AppAiSettings (crate type: provider, grants per project key, audit policy), timeout_secs,
claude_path, retention: Keep | PurgeOlderThan(days) | ManifestOnly }`. Provider choice: `claude -p` is preselected in the
dialog when `ClaudeCli::detect()` says Available, never enabled by itself (the project ceiling is `off` by default, and a
remote provider needs a grant). Model name validated with `valid_model_name`; endpoint/timeout fields stored but only used
by later HTTP adapters (non-scope). Grant key = project id from the manifest. Consent dialog per exact
(provider, model, endpoint) and scope: lists recipient, scopes with bytes, sources, estimated tokens, retention unknown,
hidden-character warning, and a row "Private notes (labelled as the author's notes)". Local provider: no dialog.
DECISION 3: no private-note storage exists in the data model today (script notes carry no private flag). The pack builder
takes private notes from a hook that returns none for now; the dialog row and the scope plumbing are real and tested with a
fake source. Tell me if a different source (SC-014 scene sheet?) should feed it.

## Requests

`ai_ui/request.rs`: selection -> target blocks (1..8 paragraphs of ONE scene, else visible error) + scene paragraphs as
neighbours (whole scene if it fits `PackLimits`, else +-6 around the target, never truncating a block) + canonical bible facts of
the scene's cast + script notes of the scene. Presets from spec 03 (tighten, sharpen conflict, more subtext, clearer,
continuity question = Analysis) + free instruction. `Gateway::run` on a `std::thread` worker, `CancelToken` kept per request,
result sent back over `mpsc`; UI polls each frame, then validates already done by the gateway -> records rows. Several
requests on different scenes, same scene = `SceneBusy` shown as a status line. Bound on simultaneous requests: 3 (star 12).
Status bar shows "AI request on scene N" with Cancel. Audit synced to the project after each request event.
Additive API I need in `storycraft-ai` (will report): `Gateway::load_audit(Vec<AuditEntry>)` (no way today to restore a persisted
journal into a gateway).

## Proposals in the page and in the Inspector

- Inline: in `canvas.rs`, after the pages are painted, a card is drawn as an `egui::Area` right under the LAST line of the
  target paragraph (struck old text on pale red, inserted text on pale green, rationale as plain text, the banner "no change is
  applied until you accept", buttons Accept / Refuse / Next variant, "Variant i of n").
  DECISION 4: this is an overlay on the paper, not a reflow (reflow means changing `crates/layout`, SC-012a's area). While
  it is open it covers the lines below it; Refuse/Accept or a click on its close removes it. Say if you want reflow instead.
- Variants = sibling proposals of one request on the same block; "Next variant" cycles; accepting one makes the others stale
  (block hash changed, derived).
- Stale (block changed): not drawn in the page, listed "stale" in the Inspector with a "Rebase" button: relocates
  `expected` uniquely in the current block (else refused) and re-shows the diff for confirmation (accept then uses the
  new anchor, recorded in the decision row).
- Inspector AI tab: current request status, the selected proposal with explanation and SOURCES (clickable: jumps to the block),
  statement label, analysis results (text only, no patch), history list (accepted / refused / stale / pending), per-request
  context footer, audit list with "purge exact texts now". Badge with pending count.
- Provenance view (View menu + palette, off by default, per session): highlights, in the page, the inserted text of accepted
  decisions (found by block id + recorded range, re-located by exact match if the block moved on; no highlight if the text was
  edited away). Never writes to the file.

## Build

`storycraft-ai` becomes a workspace dependency (one line in root `Cargo.toml`). `scriptcraft-ui-egui` feature
`claude-cli = ["storycraft-ai/claude-cli"]`, `apps/scriptcraft` feature `claude-cli = ["scriptcraft-ui-egui/claude-cli"]`,
OFF by default. Without it `provider_availability()` returns `Unavailable(NotBuilt)` and the dialog says so. Personal binary:
`cargo build --release -p scriptcraft --features claude-cli` (will be in the PR body).

## Files

New: `crates/ui-egui/src/ai_ui.rs`, `ai_ui/{settings,consent,request,proposals,panel,card}.rs`,
`crates/engine/src/cmd/ai.rs`, tests `crates/ui-egui/tests/ui_ai.rs`, `crates/engine/src/tests_ai.rs`.
Hooks (minimal): `lib.rs` (field, tick, ui command ids, `mod`), `shell.rs` (AI tab body), `canvas.rs` (card + provenance
paint), `persist.rs` (`ai`), `chrome.rs` + `palette.rs` (Tools > AI submenu, View > provenance, project AI mode), `control.rs` none
needed (engine commands are human_only), locales x3, root `Cargo.toml` + 3 crate manifests.

## Tests (fake provider)

consent required (calls == 0); ceiling off blocks all, local_only blocks remote; same-scene refusal while different scenes
run; accept = ONE undo step (undo restores text and "pending") and CAS conflict refuses with nothing applied; refuse leaves
text and has an undo step; inline card renders under the target line (rect check) with the 3 buttons; Next variant cycles;
provenance highlights accepted text and the `.fountain` bytes are unchanged; audit persisted across save/reopen and retention
purge (older than N exact boundary, manifest-only); MCP `execute` and control `engine.execute` refuse accept; build without the
feature reports `claude -p` unavailable; discriminating: a completed request never changes a paragraph (text identical until
the Accept click). Settings round trip through `craft-settings` TOML. Ignored screenshot test -> the 3 PNGs.

## Questions that would change the work (I proceed with the defaults above if you say nothing)

1. DECISION 1 (two tables, derived status). 2. DECISION 2 (audit via overlay, dirty). 3. DECISION 3 (private notes source).
4. DECISION 4 (overlay card, no reflow).
