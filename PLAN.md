# SC-012b plan: French theatre profile (D-016)

Branch `feat/sc-012b-theatre-profile`, from `origin/main` fee79a4. This file is deleted before READY_FOR_INTERNAL_REVIEW.
Nothing below is implemented yet. Section 0 lists what needs your arbitration; the rest is the design.

## 0. Decisions I need (my recommendation first)

| # | Question | Recommendation |
|---|---|---|
| A | How is a "theatre document" marked in the data? | `Settings.theatre: Option<TheatreStyle>`; `None` is film/TV, so every film code path is unchanged. A new `Template::TheatreFr` (id `theatre-fr`) creates one. `Template::StagePlay` (English, Letter) stays untouched. |
| B | Acts. | Printed from the existing **Act structure points** (what `# ACTE I` imports to and what the Navigator shows), as a centred heading on a new page, in the theatre profile only. The `TheatreFr` starter has no General heading paragraphs, so there is one source of truth and a renamed act renames its printed heading. Alternative: copy StagePlay (General paragraph + unlinked point). |
| C | Default style when a play is created. | `centered` (style 1). |
| D | Names. | Stay capitalised in all three styles (the Character element already forces it). Style 3 shows them in **bold** capitals; D-016 does not say "capitals" for style 3, so mixed-case bold names would need a display transform; not done. |
| E | Cast list. | Speaking roles only, in order of first cue; bible reference name + description when a project exists, else cue names. Page title is the French constant `DISTRIBUTION` (document language, not UI language). |
| F | (MORE) / (CONT'D) in theatre. | Ignored by layout when `theatre` is set (not French practice). A speech split across pages continues without a repeated cue. |
| G | Extra crates beyond your list. | `crates/storycraft-fountain-src` (`loss.rs` only, the `spell_lang` twin), `crates/storycraft-corpus` (film-stability golden, theatre fixture tests), and one French note `docs/design/theatre-profile.md`. |
| H | Theatre views (ribbon, cast column, "qui est en scene ?"). | Separate PR **SC-012c**. They are UI-only, need the bible scene-cast query, and are masquable; they would double this diff. This PR ships only the Document menu entries and the print options. |

## 1. What "theatre profile" means in the data

Today: `Template::StagePlay` exists (centred names, acts as General paragraphs + Act structure points) but it is only element indents, written to FDX; `.fountain` and projects do not persist element settings (`settings_customized` loss).
Fountain theatre files (`corpus/fixtures/theatre-fr.fountain`) already import as `# ACTE I` (Act point on the next scene) and `.SCENE 1 - ...` (SceneHeading).

Added to `crates/doc`:
- `enum TheatreStyle { Centered, Inline, Stacked }` (ids `centered`, `inline`, `stacked`), `Settings.theatre: Option<TheatreStyle>`, serialised `theatre` with `skip_serializing_if = Option::is_none`, so film JSON is byte-identical.
- `Settings::set_theatre_style(style)`: sets `theatre`, and rewrites only the Character / Parenthetical / Dialogue formats for that style.
- `Template::TheatreFr`: A4, theatre element formats, `theatre = Some(current or Centered)`. All other templates' `apply` set `theatre = None`. `Template::detect` also compares `theatre.is_some()`. Alias `theatre`/`theatrefr` now resolve to `TheatreFr` (`play`, `stage`, `theater` stay StagePlay). `template.list` grows from 4 to 5 (one test updated).
- French starter: `ACTE I` Act point on the first scene, scene heading `SCENE 1` (with accent in the file), one empty Action.

## 2. Acts and scenes (no new element)

- Scene = `SceneHeading` paragraph, formatted centred, capitals, 2 blank rows before.
- Act = `StructurePoint` of kind Act. In the theatre profile only, `layout` turns each Act point on a scene heading (and each `structure_tail` Act) into a heading unit: forced new page, 4 blank rows, title centred in bold capitals, 2 blank rows, then the scene on the same page. Prologue, entracte, epilogue are just Acts with that title, so acts never depend on scene counts (WF-010).
- Dedupe: if the paragraph right before the scene is a General paragraph with the same text, the heading is not printed twice (FDX files built from StagePlay).
- Film: structure points still never print (`theatre == None` skips the new unit). Sequence / Section points never print.

## 3. The three speech styles

Measures (A4, 12 pt Courier Badi, 10 cpi, 6 lpi, unchanged grid): text block 1.2 in to 7.07 in, so 58 columns centred on the page (page centre 4.135 in); 58 body rows. Courier Badi has every glyph needed (checked: em dash, guillemets, oe, U+202F, U+00A0).

| Element | 1 `centered` | 2 `inline` | 3 `stacked` |
|---|---|---|---|
| Character | centred, 1 blank row before | not a row of its own: `NOM. - ` opens the first speech row (em dash) | left, **bold**, 1 blank row before |
| Parenthetical | centred, italic | right after the cue: joins the first row (`NOM. - (didascalie) texte`); elsewhere its own italic row, flush left | left, italic |
| Dialogue | 1.2..7.07, left | first row has `58 - len(prefix)` columns, later rows (and later verse lines) flush left at 1.2 | 1.2..7.07, left |

Inline is built from existing pieces: the cue `Line` (text `NOM`, display `suffix` `. - `) and the dialogue's first-row `Line` (x shifted by the prefix) share one `y`. `Line` gets no new field. If the prefix exceeds half the block (29 columns) that block falls back to the stacked rendering.
Pagination: an inline block has no cue row, so `split_point` runs with `cue = 0`; (MORE)/(CONT'D) are off for every theatre style (F). Style 1 and 3 keep "cue never alone at the bottom of a page, at least 2 rows each side".
Navigation: several `Line`s now share a row, so `Layout::vertical` moves by row (group by page + y, pick the line nearest the goal x). For film layouts a row has one line, so behaviour is unchanged (existing tests stay).
`revisions()` could draw one mark twice on an inline row; de-duplicated by `y`.

## 4. Stage directions (didascalies)

Display-only, set in `layout::emit` when `theatre` is set: Action and Parenthetical get an italic span over the whole line (OR-ed with existing runs, so the document text and its stored spans are untouched). Parentheticals keep the parentheses the author types (the Fountain writer already adds them if absent). Screen and PDF both draw it through the existing `spans`.

## 5. Cast list ("Distribution")

- `layout::cast_page(script, &[CastEntry{name, description}]) -> Page`: unnumbered page after the title page: `DISTRIBUTION` centred in bold, then one row per role, name at 1.2 in, description wrapped from column 24.
- `engine`: `Session::cast_entries()`: with a project, live bible characters (shared or scoped to this doc) that at least one cue resolves to via `Bible::resolve_cue` (aliases included), in order of first cue; otherwise `Script::characters()`.
- `crates/pdf`: `Extras { cast: Option<Page>, highlight: Option<HashSet<String>> }`, `export_pages_with(script, layout, which, &Extras)`; `export_pages` is `export_pages_with(.., &Extras::default())`. `export(script)` adds the cast page (from cues) only when `theatre` is set. Screen layout never contains the cast page.
- `print.render` / `print.pages`: `castPage: bool` (default true in the theatre profile, false otherwise, ignored when the range starts after page 1); `pages` lists `"cast"` after `"title"`.

## 6. Actor's script ("texte comedien")

One option: `print.render { "role": "ARMAND" }` (UI: Print dialog, theatre profile only, combo of roles + "castPage" checkbox). The engine expands the role to its names (bible aliases, case-insensitive, via `character_name`); `pdf` draws a pale-yellow rectangle behind every body line whose paragraph belongs to a speech of that role (cue, parentheticals, dialogue, dual dialogue included), before the text. No other change to the page.

## 7. Persistence (the `spell_lang` pattern, nothing parallel)

| Where | What |
|---|---|
| FDX (`crates/fdx`) | attribute `TheatreStyle="centered|inline|stacked"` on the existing `<ScriptCraftFormat>`; element formats and paper already round-trip. Unknown value reads as film. |
| Project (`project_file.rs`) | the `doc_settings` side row becomes `{"spellLang":.., "theatre":"inline"}` (`settings_row`, `stored_spell_lang` generalised to `apply_stored_settings`: restores the profile with `Template::TheatreFr` formatting, then the style). Same 3 read sites (open, reload, autosave restore) and the same write sites. Formats a user tweaked on a theatre project doc are re-derived at open: the same limitation custom settings already have in projects. |
| `.fountain` loss report | `NativeFields.theatre: bool`, counted apart from `settings_customized` (whose baseline becomes the theatre-profile defaults, so a plain play is not reported twice). `native_json` gets `theatre`, `native_summary` gets `THEATRE_LOSS = "a theatre layout"` (translated in fr/en/ru like `SPELL_LANG_LOSS`). `project_native` and `plan_new_file` set it false, as for `spell_lang`. |

## 8. Commands and UI

- `theatre.get` (pure) -> `{profile, style, styles}`; `theatre.setStyle {style}` (undoable, invalidates the layout, errors with a hint when the document is not in the theatre profile). Turning the profile on or off is `template.apply` / `template.new` with `theatre-fr`.
- Document menu (only when `theatre` is set): "Speech layout" with the three styles as radio items; palette entries for the same; print dialog options (section 6). Every new string in `en/fr/ru.json`, French with U+202F before `: ; ! ?`. Style names in French: "Nom centre", "Nom en ligne", "Nom en gras a la ligne" (final wording with accents in the locale files).
- Template menu gets "French Theatre (A4)" through `Template::ALL` (names are English in code, as for the other templates).

## 9. Goldens and film stability

- Existing goldens do not change: `layout/page-counts.txt`, `fidelity/*`, `fdx/roundtrip.txt`, `semantic/*` (film and theatre-fr fixtures keep `theatre = None`; the fixture is not turned into a theatre document).
- New guard, written **on the parent first** and then required unchanged: `corpus/golden/layout/film-lines.txt` = per-fixture digest of the serialised layout (every line x, y, text, spans) for all film fixtures and `film-en.fdx`, plus a digest of `pdf::export` bytes (export is deterministic: verified by exporting twice 1.5 s apart). Run on the parent commit, the file is created; after my change it must diff to zero.
- New golden: a theatre fixture rendered in each style (`layout/theatre-<style>.txt`, rows with x, y, text).

## 10. Tests

- doc: style ids round trip, `set_theatre_style` touches only the three speech formats, `detect`, `parse("theatre")`.
- layout: per style, cue and speech rows and x/y exactly (centred cue x, bold span, inline shared `y` and shifted x, prefix-too-long fallback, verse lines flush left in inline); act heading page; no (MORE)/(CONT'D) in theatre; split across a page; vertical navigation over an inline row; Action italic span; film unchanged.
- pdf: each style drawn (text positions via the draw plan, bold/italic faces chosen), cast page present and unnumbered, highlight rectangles only on the chosen role, `Extras::default` bytes equal the old export for film.
- fdx / engine: style round trip through FDX; project round trip (save, close, reopen; undo of a style change; autosave restore; project created from a theatre script); `.fountain` save raises the pending native dialog naming the theatre layout, and a project save does not.
- engine commands: `theatre.get`, `theatre.setStyle` (valid, invalid, film document), `print.render` with `role` and `castPage`.
- Discriminating test (fails on the parent, where `Settings.theatre`, `theatre.setStyle` and `Template::TheatreFr` do not exist): the engine test that applies `theatre-fr`, sets `inline` and asserts the cue and first speech row share one `y` while the speech starts after the prefix; I also pin the parent-first film golden above for the "must not change" half.

## 11. Files

Owned: `crates/doc` (`lib.rs`, `template.rs`, new `theatre.rs`), `crates/layout` (`lib.rs`, `decorate.rs`, new `theatre.rs`, `cast.rs`, tests), `crates/pdf/src/lib.rs`, `crates/fdx/src/lib.rs`, `crates/engine` (`cmd/theatre.rs` new, `cmd/mod.rs`, `cmd/print.rs`, `cmd/template.rs` test, `project_file.rs`, `fountain_file.rs`, `tests_*`), `crates/storycraft-fountain-src/src/loss.rs`, `crates/storycraft-corpus` (tests and goldens), `crates/ui-egui` (`chrome.rs`, `palette.rs`, `production.rs` print dialog, locales). Not touched: `ai_ui*`, `cmd/ai.rs`, `identity.rs`, `poc/undo-spike/Cargo.lock`, `ROADMAP.md`, `.gitignore`, `docs/**` except the note in G.

## 12. Not in this PR

Theatre views (ribbon, cast column, "qui est en scene ?") -> SC-012c. Auto-numbering of scenes per act (scene headings stay typed text). Mixed-case bold names. A per-application default style. Issues will be filed for anything found on the way.
