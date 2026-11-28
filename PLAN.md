# SC-012a plan: hard line breaks inside a paragraph (D-016, closes ADR-002 Q2)

Temporary file: deleted before internal review.

## 1. Representation: a `\n` in `Para.text` (no separate structure)

- Every byte-offset anchor (spans, notes, tags, revs, changes, selection `Pos`) already indexes `text`.
  A side list of break offsets would need maintenance in every edit path (`insert_styled`,
  `delete_range`, `split`, `marks_*`, collab merge). A `\n` gets all of it for free.
- Compatibility: upstream `sanitize` turns `\n` into a space. An old ScriptCraft opening a StoryCraft
  `.sc`/JSON file reads the verse lines joined by spaces, a graceful degradation, never a failure.
  The `Para` shape, serde form and `same_content` do not change. One `Para` = one `BlockId` (ADR-001 untouched).
- Which elements: one predicate `Element::keeps_line_breaks()`, **Dialogue only** (the D-016 case).
  `sanitize` keeps `\n` there (CRLF and lone CR become `\n`) and still maps it to a space elsewhere
  (Action, Character, Heading, Transition, Parenthetical, Shot, General). Decision for you, see section 9.
- Transients allowed in the model: a trailing `\n` or `\n\n` while typing. They are not allowed on disk (below).

## 2. What `crates/fountain` does today, and the change

- `parse` joins consecutive dialogue lines with `' '` (`last.text.push(' ')`, lib.rs:171-173) and the same for action
  (`push_action`). This is the whole bug: the lines are already one block and one `Para`; only the join is lossy.
- Change (about 6 lines): in the dialogue branch join with `'\n'`. Action stays joined (hard-wrapped film prose,
  upstream behaviour). Emphasis (`emphasis::apply`, `Para::styled`) goes through the new element-aware sanitize.
- `write`, Dialogue: emit each line trimmed, drop empty lines, and give any line that reads back as a parenthetical
  (`(...)`) the existing trailing-space guard, per line instead of per paragraph. No new Fountain syntax. A speech is
  still `NAME` then consecutive lines, exactly what a hand-written file has.
- Not supported on disk: an empty line inside a speech (the two-space convention would change the upstream parser
  and the segmenter). Dropped on save, as trailing whitespace is today.

## 3. Lossless source (`crates/storycraft-fountain-src`, ADR-002)

- Untouched file: byte-identical, unchanged mechanism (original bytes kept, no re-emit). Old non-verse files too.
- Alignment and verification (re-parse of the patched text) work as they are: block parse and whole-file parse
  now agree on `\n`, so a multi-line speech aligns and a patch verifies.
- Minimal patch inside a rewritten block (new, in `save.rs::render_run`): after computing the replacement, strip the
  common leading and trailing **lines** shared with the old block bytes and splice only the differing middle
  (only when the block has 2+ lines and no boneyard was hoisted). Editing verse line 3 of 4 changes only line 3;
  the cue line and the other verse lines keep their exact bytes, including indentation and trailing spaces
  `write` would normalise. The existing re-parse verification guards it; `RewrittenBlock` ranges get tighter.
- `equal.rs::para_eq_body`: text compares equal when both sides only differ by empty lines or spaces around `\n`
  (and neither has spans), so a pending Shift+Enter at save time patches instead of falling back with a loss
  dialog. Pre-existing, measured on the parent: a trailing space in an edited paragraph already falls back
  (`PatchNotVerified`). I do not widen that to single-line text in this PR; I will file an issue for it.
- `loss.rs::joined_in_block` counts content lines minus the canonical rewrite's, so dialogue lines stop counting as
  "joined" by itself. `NormalizationKind::HardLinesJoined` stays for action.
- ADR-002: add the Q2 resolution note only (section 12 item 2, plus one line on section 7.6). No other doc edits.

## 4. Layout and PDF

- `crates/layout`: new `wrap_breaks(text, width)`: split at `\n`, run the existing `wrap` on each segment, offset
  the ranges; the `\n` belongs to no line (like the space at a soft wrap). Used by `item` and `dual_item` only. The
  public `wrap` is unchanged (title page callers keep their behaviour).
- Consequences without further change: each verse line is its own row; a long verse line wraps; `Line.start/end`
  never contain `\n`; caret, hit-test, up/down, Home/End use the line ranges. (MORE)/(CONT'D) splitting works on rows.
  Double spacing works on rows. Dual dialogue columns get it through `dual_item`.
- `crates/pdf` draws `Line.text`, so it draws each line with no PDF code change. Proved by a test on the PDF text.

## 5. Editor

- Engine `text.lineBreak` (`Shift+Enter`, `cmd/text.rs`): deletes the selection, inserts `\n` at the caret through
  `insert_styled`, only where the element keeps line breaks (otherwise a no-op that returns the selection).
  Undo already snapshots the script per command, so one undo removes it.
- `canvas.rs::key_command`: `Key::Enter if m.shift && !m.command` maps to `text.lineBreak` before the existing
  `text.enter` arm (today Shift+Enter is a plain Enter). The SmartType `Enter if !m.shift` arm is untouched.
- Caret across lines: left/right step over `\n` as one grapheme; up/down and Home/End already use layout rows.
  Backspace/Delete on `\n` join the lines (one grapheme).
- Selection spanning lines inside one paragraph: `selected_cols` already highlights per row from `Pos` ranges;
  no change expected, covered by a test.
- Copy of a selection that contains `\n` inside one paragraph: today `clip` stores `s.clip = None` and paste splits at
  every `\n` into new paragraphs. Fix: when the single-paragraph text holds `\n`, keep the fragment in `s.clip` so
  paste restores the break. Tiny hunk in `cmd/edit.rs` (engine, text-edit, but it is under `cmd/` which PR #84 touches;
  tell me if you prefer I skip it).
- `text.insert` with `\n` still starts new paragraphs (paste of plain text): unchanged.
- `catalog.rs`: one line for the new command, if a catalog test requires it.

## 6. FDX (`crates/fdx`)

- Write: the paragraph text already goes through `esc()` per run, so a `\n` is written as a literal LF inside
  `<Text>`. Read: `push_text` appends the text as is; `Para::new/styled` then keeps `\n` for Dialogue (CRLF folded).
- Form is "FD, unconfirmed detail" (I believe Final Draft writes a soft return as a literal newline in `<Text>`;
  I cannot verify without a Final Draft sample). The code comment on the module says so; docs untouched.
- Test: write then read a 4-line speech, text identical; and a hand-written FDX with `\n` and `\r\n` in a Dialogue.

## 7. Goldens and probe

Expected to change (re-generated with `UPDATE_GOLDEN=1`, each diff read and explained in the PR):
- `crates/storycraft-corpus/golden/semantic/*` for fixtures with multi-line dialogue (candidates: boneyard-notes,
  duplicates, poc-reordered-fr, poc-theatre-fr, unicode): dialogue text shows `\n` instead of a space.
- `golden/fidelity/*.losses.txt` `joined_lines` counts drop for those fixtures; `golden/fdx/roundtrip.txt` and
  `golden/layout/page-counts.txt` if rows change.
- Nothing else. A golden that moves for another reason is a bug, not an update.
- `poc/scriptcraft-probe` is a separate manifest: `semantic_loss_hard_line_breaks_in_dialogue_are_joined` flips to the
  new behaviour (intended, explained); the action and lyrics tests stay as they are. Existing
  `hard_line_breaks_are_preserved_in_untouched_blocks` (fountain-src) is updated: the dialogue half now keeps its lines
  in an edited block too.

## 8. Tests

Discriminating (fail on the parent): `parse("A\n\nCLARA\nl1\nl2\nl3\nl4\n")` gives one Dialogue with 4 lines
joined by `\n` (parent: one line joined by spaces).
Others, as the contract lists: 4-line alexandrine open/save byte-identical (LF, CRLF, BOM); editing one verse line
produces a patch that changes only that line's bytes (indentation and trailing spaces of the other lines kept);
`text.lineBreak` inserts, one undo removes; layout one row per verse line and a long line wraps, caret/hit/vertical
across rows; PDF text contains each line; FDX round trip; selection across lines; copy/paste inside a speech;
`sanitize` keeps `\n` only for Dialogue; engine rejects nothing else; corpus goldens as above.

## 9. Questions for you (default in bold)

1. Elements: **Dialogue only**, or Dialogue and Action? Action means joining action lines with `\n` too, which turns
   every hard-wrapped film paragraph into hard breaks (flips two probe tests, more goldens). The predicate is one
   line, so switching later is cheap.
2. OK to touch `cmd/edit.rs` (copy/paste of a multi-line selection) despite PR #84 being in `cmd/`?
3. OK with the line-level minimal patch inside a block (section 3), which tightens `RewrittenBlock` ranges?
4. FDX literal LF accepted as the form?
