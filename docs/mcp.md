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
