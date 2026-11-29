# MCP server

```sh
scriptcraft-cli mcp                              # headless editing session
scriptcraft-cli mcp --connect 127.0.0.1:7990     # drive the running app (start it with --control 7990)
```

JSON-RPC 2.0 over stdio, protocol `2025-06-18` (also accepts `2025-03-26`, `2024-11-05`).

Example client config:

```json
{"mcpServers": {"scriptcraft": {"command": "scriptcraft-cli", "args": ["mcp"]}}}
```

## Tools

| Tool | Arguments | Does |
|---|---|---|
| `list_commands` | | every command (`engine.commands`) |
| `execute` | `{command, params}` | run one command |
| `batch` | `{steps: [{command, params}]}` | run commands in order; stops at the first error |
| `inspect_script` | `{from?, count?}` | paragraphs with element, text, page |
| `get_fountain` | | the script as Fountain |
| `set_fountain` | `{text}` | replace the script from Fountain (undoable) |
| `reports` | | character, scene and location reports |
| `screenshot` | `{path}` | PNG of the app window (needs `--connect`) |

Resources: `scriptcraft://script` (inspect) and `scriptcraft://commands`.

## Saving a `.fountain` (ADR-002)

`file.open` keeps the file's bytes; `file.save` and `file.saveAs` patch only the blocks that changed (BOM,
line endings, comments and untouched text stay byte for byte) and write atomically. A save that would lose
something is refused with an error that names why and the parameter that lifts it. Nothing is lossy by default.

| Parameter | Lifts |
|---|---|
| `encoding: "latin1" \| "windows-1252"` (`file.open`, `file.load`) | the file is not valid UTF-8; it is never guessed |
| `allowLossy: true` | no verified patch exists (title page edited, unclosed `/*`, misaligned file): a full rewrite is written, after the original is copied to the originals folder (`<data>/pristine/`, or `.storycraft-pristine/` next to the file when there is no data folder) |
| `allowNative: true` | the script holds tags, revisions, tracked changes... a `.fountain` cannot carry; they are not written and tracked changes are not accepted |
| `convertTo: "utf-8"` | a Latin-1 or Windows-1252 file would need a character it cannot hold |
| `overwriteExternal: true` | the file changed on disk since it was opened; the other version is kept first |

`file.save`, `file.saveAs` and `file.exportFountain` list every copy they kept of a file before overwriting it in
`kept` (an array of paths: the original, and the other version found on disk or in the target). `pristine` stays
for compatibility: the original's copy if one was made, else the first kept. The status line names them all.

`file.exportFountain` writes the canonical full file and returns a `report` of what it leaves out (`dryRun: true`
returns the report and `willKeep`, the paths it would keep, writing nothing; `includeBoard: false` drops the private
board comment). Exporting over any existing file keeps what it held as `external-<hash>.fountain`, like Save As. `set_fountain` keeps the opened
file as the base of the next save, so only the changed blocks are rewritten.

## Export reports

`file.exportPdf`, `file.exportFdx`, `file.exportFountain`, `file.exportBreakdown` and `document.export` (every format, `csv` included) return a `report` and take `dryRun: true`: the report is returned, nothing is written
(`document.export` then omits `data`). A PDF export overwrites its target as before; `willOverwrite` tells
whether one exists, and `willKeep` is empty because only the Fountain and FDX exports keep a copy.
Options: `file.exportPdf` (and `document.export` `pdf`) take the page options of `print.render` (`from`, `to`,
`titlePage`, `revisedOnly`, `castPage`, `role`) and `castDescriptions` (`"canonical"` by default: the cast page prints
only the bible descriptions of canonical characters; `"all"` prints every one; `print.render` and `theatre.cast` take it
too). `file.exportFdx` takes `textNotes` (default `true`: the `[[ ]]` notes travel as script notes; `false` leaves them
out and reports them as `textNotesDropped`). `document.export` `fountain` takes `includeBoard`. Project notes never
leave in any format, public or private. An FDX export (and
`file.save` / `file.saveAs` to `.fdx`) over a Final Draft file that holds anything ScriptCraft does not keep (see
"Import reports") stops with the pending state `importLoss` unless `allowLossy: true`; the file is then kept
byte for byte in the pristine store. The dry run returns `requiresAllowLossy` and `willKeep` (the copy it would make).
A file that cannot be read as FDX is kept too, without a question.

```json
{"direction": "export", "from": "fountain", "to": "fdx", "lost": 4,
 "items": [{"kind": "boneyardsDropped", "severity": "lost", "count": 4, "text": "4 boneyards ...",
            "detail": ["..."], "recoverable": "inSource"}],
 "notIncluded": [{"kind": "projectNotes", "count": 3, "private": 2, "unreadable": 0}]}
```

- `severity`: `lost` (absent from the output), `approximated` (present in another form), `extension` (ScriptCraft-only
  data carried where Final Draft ignores it), `info` (by design: paper, pages, what a print leaves out).
- `recoverable` (lost and approximated items): `inSource` (the file, project or document still holds it),
  `pristineCopy` (with `pristine`: the copy kept before the export overwrote the source file), `no`.
- `lost` is the sum of the counts of the `lost` items. An item with a count of zero is not listed.
- `notIncluded` (a project is open): the layers no export carries. Only counts are reported, never a note's text;
  an unreadable note counts as private.
- Kinds, from the opened `.fountain` (every export): `boneyardsDropped`, `unclosedRegionsDropped`,
  `unknownTitleKeysDropped`, `pageBreaksDropped`, `hardLineBreaksJoined`, `truncatedTailDropped`.
- Kinds, Fountain: `productionTagsDropped`, `alternatesDropped`, `revisionMarksDropped`, `pendingChangesDropped`,
  `lockedPagesDropped`, `omittedScenesDropped`, `boardOnEmptyParagraphsDropped`, `customSettingsDropped`,
  `spellLanguageDropped`, `theatreProfileDropped`, `boardComment`, `boardDropped`, `notesMoved`,
  `emptyParagraphsDropped`, `verseBlanksDropped`, `textNotesCarried`.
- Kinds, FDX: `productionTagsExtension`, `alternatesExtension`, `revisionMarksExtension`, `pendingChangesExtension`,
  `lockedPagesExtension`, `omittedScenesExtension`, `theatreProfileExtension`, `beatLinksExtension`,
  `textNotesCarried`, `textNotesDropped` (`textNotes: false`), `verseBreaksUnconfirmed`.
- Kinds, PDF: `pages`, `profile`, `castPages`, `castDescriptionsFromBible`, `castDescriptionsNotCanonical` (`all`: printed
  although not canonical), `castDescriptionsLeftOut` (the default: not printed, with the names and their standing),
  `glyphsMissing`, `textNotesNotPrinted`, `productionTagsNotPrinted`, `alternatesNotPrinted`.
- Kinds, breakdown CSV: `productionTagsListed`.
- Kinds, with a project: `layerUnavailable` (a layer could not be counted; its `detail` names the layer, never the
  store's message). The `notIncluded` layers are `bible`, `projectNotes` and `sceneSheets`.

`scriptcraft-cli convert in out` prints the report on stderr and exits 0; `--strict` writes nothing and exits 1
when a `lost` item exists. A target that is a foreign Final Draft file needs `--allow-lossy`.

## Import reports

`file.open`, `file.import` and `file.load` of an `.fdx`, `.docx`, `.celtx` or `.pdf` return `report` (the same shape,
`"direction": "import"`, `"to": "script"`; the plain `notes` sentences of earlier versions are gone). A file ScriptCraft wrote reports no
item. The first `file.save` / `file.saveAs` / `file.exportFdx` over a file whose read reports any item, `info` included,
stops on `importLoss` (see above).

- Kinds, FDX: `fdxParagraphTypesMapped` (`Cast List`, `New Act`, `Lyrics`... read as another element; `detail` names each
  type), `fdxRunStylesIgnored` (`Strikeout`, `SmallCaps`...), `fdxTagsDropped`, `fdxRevisionMarksDropped`,
  `fdxUnanchoredNotesDropped` (`detail` holds their first words), `fdxWatermarkDropped`, `fdxDeletedTextDropped`,
  `fdxElementsIgnored` (`detail` names each element), `fdxSettingsIgnored` (`info`: `SmartType`, `Macros`, `SplitState`,
  `TagData`), `fdxEntitiesDropped`, `fdxTextTooLong` (a paragraph past 64 KiB, cut), `fdxNestingIgnored` (deeper than
  256 levels), `fdxEncodingGuessed` (not UTF-8, read as Latin-1). A UTF-16 file is refused.
- Kinds, Word: `docxElementsFromStyles`, `docxElementsFromIndents`, `docxElementsFromText`. Celtx: `celtxScriptFile`.
- Kinds, PDF: `pdfTheatreLayout` (`detail`: `inline` or `stacked`), `pdfLayoutGuess`, `pdfNothingRecognised`,
  `pdfSpeechesJoined`, `pdfCastPagesSkipped`, `pdfPageFurnitureDropped`, `pdfActionMargin`.
