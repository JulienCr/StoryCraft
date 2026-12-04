# Attribution

Every non-code asset in this repository, with its author, source and licence. `cargo xtask assets`
(part of `cargo xtask ci`) fails if a font, image or sample script is missing from this list.

ScriptCraft contains **no** Final Draft icons, images, templates, sample scripts, fonts or wording
(beyond feature names used for comparison). Interface icons are drawn in code (`crates/ui-egui/src/icons.rs`);
the application icon is an image listed under Images.

## Fonts

| File | Author | Source | Licence |
|---|---|---|---|
| `crates/fonts/fonts/CourierBadi-Regular.ttf` | Alan Dague-Greene (Courier Prime), Dmitry Novikov (Cyrillic), LaPingvino and the Courier Badi contributors | https://github.com/LaPingvino/courier-badi/releases/tag/v1.010 (`fonts/ttf`, not the contrast variant) | SIL Open Font License 1.1 (`crates/fonts/fonts/OFL.txt`) |
| `crates/fonts/fonts/CourierBadi-Bold.ttf` | same | same | SIL OFL 1.1 |
| `crates/fonts/fonts/CourierBadi-Italic.ttf` | same | same | SIL OFL 1.1 |
| `crates/fonts/fonts/CourierBadi-BoldItalic.ttf` | same | same | SIL OFL 1.1 |
| `crates/fonts/fonts/NotoEmoji-Subset.ttf` | Google LLC (Noto Emoji, monochrome) | https://github.com/google/fonts/tree/5026800714d07231937d92eb4cceabf06e05d74e/ofl/notoemoji (`NotoEmoji[wght].ttf`, SHA-256 `de6c18832938afc99caf132b39d6a30a19bac7f2e812e28db2535b4608d27551`), instanced at weight 400 and subset to the emoji and pictograph blocks with fontTools; subset SHA-256 `84a193afd752a96cc652d4ff406e73e508ce30f702b893a7ce3320df00a3c3e1` | SIL Open Font License 1.1 (`crates/fonts/fonts/OFL-NotoEmoji.txt`) |
| `crates/fonts/fonts/SourceSerif4-SemiBold-Subset.ttf` | The Source Serif 4 Project Authors (Adobe; Source Serif 4, drawn by Frank Grießhammer) | https://github.com/google/fonts/tree/5026800714d07231937d92eb4cceabf06e05d74e/ofl/sourceserif4 (`SourceSerif4[opsz,wght].ttf`, SHA-256 `97b2d4da6e3cb494b5a1e66ae176914d852ccabef49e0c02c0df25f3e39aca0b`), instanced at wght 600 and opsz 20 and subset to Basic Latin and Latin-1 with fontTools (used only by the wordmark); subset SHA-256 `95b02cdf68f1000c6cc8bd327c36ca4cd0b3348293066b22449a77991f6aa9fb`; the subset is a modified version, so its family and full names (name IDs 1, 3, 4, 6, 16) are renamed « StoryCraft Wordmark Serif » to drop the Reserved Font Name « Source » (copyright and licence entries, IDs 0, 13 and 14, are kept; the Noto Emoji subset declares no Reserved Font Name) | SIL Open Font License 1.1 (`crates/fonts/fonts/OFL-SourceSerif4.txt`, from the same commit, SHA-256 `5f94c3fd3a23131a417ab5a0c8452de57e70c3cfb9f604d88241f7065ebf9fd9`) |

## Word lists

| File | Author | Source | Licence |
|---|---|---|---|
| `crates/spell/words/en.txt` | Kevin Atkinson (English Speller Database / SCOWL), from 12dicts and ENABLE2K (public domain) | https://app.aspell.net/create (size 60, US + British -ise) | ESDB licence: free use, copy, modification and distribution with the copyright notice (`crates/spell/words/LICENSE-SCOWL.txt`) |
| `crates/spell/words/common.txt` | same | same (size 35) | same |
| `crates/spell/words/fr.txt` | Olivier R. and the Dicollecte contributors (Grammalecte "lexique des formes fléchies" v7.7), reduced by `crates/spell/tools/gen_fr_words.py` | https://www.grammalecte.net/dic/lexique-grammalecte-fr-v7.7.zip (zip SHA-256 `bdccf2065e252010253171000a38de84581407896b6bc60aca7d4d69dab7e4d2`, dated 2025-12-15, fetched 2026-11-28; see `crates/spell/words/README-fr.md`) | Mozilla Public License 2.0, as a separate data file (`crates/spell/words/LICENSE-fr-MPL-2.0.txt`); the code stays MIT OR Apache-2.0 |
| `crates/spell/words/fr-common.txt` | same | same (the 30,000 most frequent forms) | same |

## Sample script

| File | Author | Licence |
|---|---|---|
| `crates/engine/src/sample.fountain` ("Night Signal") | The ScriptCraft contributors, written for this project | CC0 1.0 (public domain dedication) |

## Images

| File | Author | Source | Licence |
|---|---|---|---|
| `apps/scriptcraft/assets/storycraft.ico` | The StoryCraft contributors | Application icon (fountain pen nib), generated for StoryCraft with Google Nano Banana 2.1 on fal.ai, then corner-rounded and resized | MIT OR Apache-2.0 |
| `apps/scriptcraft/assets/storycraft-256.png` | same | same artwork, 256 px, window icon | MIT OR Apache-2.0 |
| `docs/images/hero.png` | The ScriptCraft contributors | Screenshot of ScriptCraft rendered by `ui_shot` | MIT OR Apache-2.0 |
| `docs/images/cards.png` | The ScriptCraft contributors | Screenshot of ScriptCraft rendered by `ui_shot` | MIT OR Apache-2.0 |
| `docs/images/reports.png` | The ScriptCraft contributors | Screenshot of ScriptCraft rendered by `ui_shot` | MIT OR Apache-2.0 |
| `docs/demo/pr33-tour.mp4` | The ScriptCraft contributors | Recording of ScriptCraft by `ui_demo` (docs/demo/record.sh) | MIT OR Apache-2.0 |
| `docs/images/dark-smarttype.png` | The ScriptCraft contributors | Screenshot of ScriptCraft rendered by `ui_shot` | MIT OR Apache-2.0 |
| `docs/explainer/poster.png` | The ScriptCraft contributors | Frame of the explainer video (`ui_shot` screenshots; Anton and JetBrains Mono, both SIL OFL 1.1) | MIT OR Apache-2.0 |
| `docs/explainer/explainer.mp4` | The ScriptCraft contributors | Narrated explainer: `ui_shot` screenshots, `scriptcraft-cli` output, Kokoro TTS voice; Anton and JetBrains Mono (SIL OFL 1.1) | MIT OR Apache-2.0 |
| `docs/images/russian.png` | The ScriptCraft contributors | Screenshot of ScriptCraft rendered by `ui_shot` from `docs/demo/russian-tour.jsonl` | MIT OR Apache-2.0 |

## StoryCraft test fixtures

| File | Author | Source | Licence |
|---|---|---|---|
| `crates/storycraft-corpus/fixtures/boneyard-notes.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/duplicates.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/film-en.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/film-en.fdx` | The StoryCraft contributors | Generated from `film-en.fountain` by the `storycraft-corpus` example (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/film-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/forced-elements.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/hostile-fd.fdx` | The StoryCraft contributors | Hand-written for the StoryCraft regression corpus (SC-017b): the Final Draft constructs a read does not keep; no Final Draft file, template or wording | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/poc-reordered-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002), copy of the POC fixture | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/poc-theatre-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002), copy of the POC fixture | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/series-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-017b): one episode of a French series, for the QA-021 corpus | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/theatre-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/title-only.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/unclosed-region.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/unicode.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/verse-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-012a); verses adapted from Racine's Phèdre (1677, public domain) | MIT OR Apache-2.0 |
| `crates/storycraft-corpus/fixtures/whitespace.fountain` | The StoryCraft contributors | Written for the StoryCraft regression corpus (SC-002) | MIT OR Apache-2.0 |
| `poc/fixtures/fidelity/realistic-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft Rust feasibility POC | MIT OR Apache-2.0 |
| `poc/fixtures/reordered-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft Rust feasibility POC | MIT OR Apache-2.0 |
| `poc/fixtures/theatre-fr.fountain` | The StoryCraft contributors | Written for the StoryCraft Rust feasibility POC | MIT OR Apache-2.0 |

## StoryCraft documentation images

| File | Author | Source | Licence |
|---|---|---|---|
| `docs/qualification/img/sc-001/01-session.png` | The StoryCraft contributors | Screenshot of the app taken by `scripts/qualify/qualify_desktop.py` (SC-001) | MIT OR Apache-2.0 |
| `docs/qualification/img/sc-001/03-reopened.png` | The StoryCraft contributors | Screenshot of the app taken by `scripts/qualify/qualify_desktop.py` (SC-001) | MIT OR Apache-2.0 |
| `docs/qualification/img/sc-001/04-dark.png` | The StoryCraft contributors | Screenshot of the app taken by `scripts/qualify/qualify_desktop.py` (SC-001) | MIT OR Apache-2.0 |
| `docs/references/screenshots/scriptcraft-cards.png` | The ScriptCraft contributors | Copy of https://github.com/NoJuanNobody/scriptcraft/blob/main/docs/images/cards.png | MIT OR Apache-2.0 |
| `docs/references/screenshots/scriptcraft-editor.png` | The ScriptCraft contributors | Copy of https://github.com/NoJuanNobody/scriptcraft/blob/main/docs/images/hero.png | MIT OR Apache-2.0 |
| `docs/references/screenshots/scriptcraft-reports.png` | The ScriptCraft contributors | Copy of https://github.com/NoJuanNobody/scriptcraft/blob/main/docs/images/reports.png | MIT OR Apache-2.0 |

## StoryCraft design mock-ups

| File | Author | Source | Licence |
|---|---|---|---|
| `docs/design/direction-a/A-01-ecriture.jpg` | Généré pour StoryCraft (fal.ai, `openai/gpt-image-2.6/sunburst/edit`) | Maquette de direction UI A, à partir de captures de l'application | Maquette de travail du projet, non distribuée avec l'application |
| `docs/design/direction-a/A-02-bible.jpg` | Généré pour StoryCraft (fal.ai, `openai/gpt-image-2.6/sunburst/edit`) | Maquette de direction UI A, à partir de captures de l'application | Maquette de travail du projet, non distribuée avec l'application |
| `docs/design/direction-a/A-03-cartes.jpg` | Généré pour StoryCraft (fal.ai, `openai/gpt-image-2.6/sunburst/edit`) | Maquette de direction UI A, à partir de captures de l'application | Maquette de travail du projet, non distribuée avec l'application |
| `docs/design/direction-a/A-04-ia-diff.jpg` | Généré pour StoryCraft (fal.ai, `openai/gpt-image-2.6/sunburst/edit`) | Maquette de direction UI A, à partir de captures de l'application | Maquette de travail du projet, non distribuée avec l'application |
| `docs/design/direction-a/A-05-liens-a-verifier.jpg` | Généré pour StoryCraft (fal.ai, `openai/gpt-image-2.6/sunburst/edit`) | Maquette de direction UI A, à partir de captures de l'application | Maquette de travail du projet, non distribuée avec l'application |
| `docs/design/direction-a/A-06-ecriture-sombre.jpg` | Généré pour StoryCraft (fal.ai, `openai/gpt-image-2.6/sunburst/edit`) | Maquette de direction UI A, à partir de captures de l'application | Maquette de travail du projet, non distribuée avec l'application |
