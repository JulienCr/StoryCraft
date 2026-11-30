//! StoryCraft glue between a session and the lossless Fountain source (ADR-002 sections 6 to 8).
//!
//! A session that opened a `.fountain` keeps its [`Source`]. Saving patches that source, writes
//! atomically, and stops on a typed [`Pending`] state instead of losing data: the app turns it
//! into a dialog, the CLI and MCP get it as an error that names the parameter that overrides it.

use std::path::{Path, PathBuf};

use scriptcraft_doc::Script;
use serde_json::{Value, json};
use storycraft_fountain_src::{
    Encoding, ExportOptions, ExportReport, FallbackReason, LossReport, NativeFields, NormalizationKind, OpenError, OpenWarning, RegionKind,
    SaveOutcome, SourceDoc, TruncationCause, export_fountain_with, native_fields,
};
use storycraft_fs::{PristineStore, WriteError, atomic_write_with};

use crate::io;
use crate::{CmdError, CmdResult, Session, p};

/// The file a session's script came from, as bytes, with the verified block index.
pub struct Source {
    /// The file `doc` was read from or last written to. `None` for text that never was a file.
    pub path: Option<PathBuf>,
    pub doc: SourceDoc,
}

/// A save or open that waits for the author. Nothing was written or replaced.
#[derive(Clone, Debug, PartialEq)]
pub enum Pending {
    /// The file is not valid UTF-8: pick an encoding (`encoding`).
    Encoding { path: Option<PathBuf>, line: usize, byte: u8, utf16_bom: bool },
    /// No verified patch exists: a full rewrite would lose `losses` (`allowLossy`).
    Fallback { path: PathBuf, reason: String, losses: LossReport, pristine: PathBuf },
    /// The file's encoding cannot hold these characters (`convertTo`: "utf-8").
    EncodingConvert { path: PathBuf, encoding: Encoding, unrepresentable: Vec<char> },
    /// The file changed on disk since it was opened (`overwriteExternal`, or reopen it).
    ExternalChange { path: PathBuf },
    /// The script holds data a `.fountain` cannot carry (`allowNative`, or save as FDX).
    NativeFields { path: PathBuf, native: NativeFields },
    /// A project's script is held open by another program: the save is journaled; run the command again (`retry`).
    ProjectBusy { path: PathBuf },
    /// An interrupted project save found the file matching neither side (`keepDiskFile`).
    ProjectDiverged { path: PathBuf, doc: String },
    /// A project's script changed on disk since the project last saw it (`acceptExternal`).
    ProjectExternal { path: PathBuf, previous_copy: Option<PathBuf> },
    /// The project database is unreadable or missing; the script text is intact. `backups` copies sit in `backups/db/`.
    ProjectCorrupt { root: PathBuf, reason: String, backups: usize },
    /// The file about to be overwritten holds what a ScriptCraft save does not keep (`allowLossy`).
    ImportLoss { path: PathBuf, report: crate::conversion::ConversionReport, pristine: PathBuf },
}

impl Pending {
    /// Stable name of the state.
    pub fn id(&self) -> &'static str {
        match self {
            Pending::Encoding { .. } => "encoding",
            Pending::Fallback { .. } => "fallback",
            Pending::EncodingConvert { .. } => "encodingConvert",
            Pending::ExternalChange { .. } => "externalChange",
            Pending::NativeFields { .. } => "nativeFields",
            Pending::ProjectBusy { .. } => "projectBusy",
            Pending::ProjectDiverged { .. } => "projectDiverged",
            Pending::ProjectExternal { .. } => "projectExternal",
            Pending::ProjectCorrupt { .. } => "projectCorrupt",
            Pending::ImportLoss { .. } => "importLoss",
        }
    }

    /// The state as JSON, for the control channel and agents.
    pub fn json(&self) -> Value {
        let mut v = match self {
            Pending::Encoding { path, line, byte, utf16_bom } => {
                json!({"path": path.as_ref().map(|p| p.display().to_string()), "line": line, "byte": byte, "utf16": utf16_bom})
            }
            Pending::Fallback { path, reason, losses, pristine } => {
                json!({"path": path.display().to_string(), "reason": reason, "losses": loss_json(losses), "pristine": pristine.display().to_string()})
            }
            Pending::EncodingConvert { path, encoding, unrepresentable } => {
                json!({"path": path.display().to_string(), "encoding": encoding_name(*encoding), "unrepresentable": unrepresentable.iter().collect::<String>()})
            }
            Pending::ExternalChange { path } => json!({"path": path.display().to_string()}),
            Pending::NativeFields { path, native } => json!({"path": path.display().to_string(), "native": native_json(native)}),
            Pending::ProjectBusy { path } => json!({"path": path.display().to_string()}),
            Pending::ProjectExternal { path, previous_copy } => {
                json!({"path": path.display().to_string(), "previousCopy": previous_copy.as_ref().map(|c| c.display().to_string())})
            }
            Pending::ProjectDiverged { path, doc } => json!({"path": path.display().to_string(), "doc": doc}),
            Pending::ProjectCorrupt { root, reason, backups } => json!({"root": root.display().to_string(), "reason": reason, "backups": backups}),
            Pending::ImportLoss { path, report, pristine } => {
                json!({"path": path.display().to_string(), "report": report.json(), "pristine": pristine.display().to_string()})
            }
        };
        if let Some(o) = v.as_object_mut() {
            o.insert("pending".into(), json!(self.id()));
        }
        v
    }

    /// The error a caller without a dialog gets: what stopped and which parameter lifts it.
    pub fn message(&self) -> String {
        match self {
            Pending::Encoding { line, byte, utf16_bom, .. } => format!(
                "not valid UTF-8 (byte 0x{byte:02X} on line {line}){}; nothing was read. Pass `encoding`: \"latin1\" or \"windows-1252\" to choose one",
                if *utf16_bom { ", the file looks like UTF-16" } else { "" }
            ),
            Pending::Fallback { path, reason, losses, pristine } => {
                let lost = loss_summary(losses);
                format!(
                    "not saved: no verified patch exists for {} ({reason}); a full rewrite would lose {lost}. Pass `allowLossy`: true to write it anyway; the original is kept first in {}",
                    path.display(),
                    pristine.display()
                )
            }
            Pending::EncodingConvert { path, encoding, unrepresentable } => format!(
                "not saved: {} is {} and cannot hold {:?}. Pass `convertTo`: \"utf-8\" to convert the whole file",
                path.display(),
                encoding_name(*encoding),
                unrepresentable.iter().collect::<String>()
            ),
            Pending::ExternalChange { path } => {
                format!(
                    "not saved: {} changed on disk since it was opened. Reopen it, or pass `overwriteExternal`: true (the other version is kept first)",
                    path.display()
                )
            }
            Pending::NativeFields { native, .. } => format!(
                "not saved: the script holds {} that a .fountain file cannot carry. Save as .fdx, or pass `allowNative`: true to drop them",
                native_summary(native)
            ),
            Pending::ProjectBusy { path } => format!(
                "{} is held open by another program: the save is recorded and nothing was lost. Close that program and pass `retry`: true (or run the command again)",
                path.display()
            ),
            Pending::ProjectDiverged { path, .. } => format!(
                "{} matches neither side of an interrupted save, so nothing was touched. Pass `keepDiskFile`: true to keep the file as it is on disk and reload it; the interrupted save's text and the unsaved edits of this window are kept in the project's backups first",
                path.display()
            ),
            Pending::ProjectExternal { path, previous_copy } => format!(
                "{} was changed outside StoryCraft since the project last saved it. {}. Pass `acceptExternal`: true to open it as it is; blocks that no longer match get new ids, never the old ones",
                path.display(),
                match previous_copy {
                    Some(c) => format!("A copy of the version the project last saved is kept in {}", c.display()),
                    None => "No copy of the version the project last saved exists".to_string(),
                }
            ),
            Pending::ProjectCorrupt { root, reason, backups } => format!(
                "the database of {} cannot be opened ({reason}); the script text is intact. {backups} backup(s) are kept in backups/db/: the person at the keyboard restores one with `project.restoreBackup` (parameters `root` and `path`)",
                root.display()
            ),
            Pending::ImportLoss { path, report, pristine } => format!(
                "not saved: {} holds data that a ScriptCraft file does not keep: {}. Pass `allowLossy`: true to write it anyway; the original is kept first in {}",
                path.display(),
                report.loss_summary(),
                pristine.display()
            ),
        }
    }
}

/// Why a plan stopped.
pub(crate) enum Stop {
    Pending(Box<Pending>),
    Failed(String),
}

impl From<Pending> for Stop {
    fn from(p: Pending) -> Self {
        Stop::Pending(Box::new(p))
    }
}

fn region_name(k: RegionKind) -> &'static str {
    match k {
        RegionKind::Boneyard => "boneyard",
        RegionKind::Note => "note",
    }
}

pub fn encoding_name(e: Encoding) -> &'static str {
    match e {
        Encoding::Utf8 => "utf-8",
        Encoding::Latin1 => "latin1",
        Encoding::Windows1252 => "windows-1252",
    }
}

/// An encoding by name (`utf-8`, `latin1`, `windows-1252` and their usual spellings).
pub fn parse_encoding(name: &str) -> Result<Encoding, CmdError> {
    match name.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "utf-8" | "utf8" => Ok(Encoding::Utf8),
        "latin1" | "latin-1" | "iso-8859-1" => Ok(Encoding::Latin1),
        "windows-1252" | "windows1252" | "cp1252" => Ok(Encoding::Windows1252),
        other => Err(CmdError::Params(format!("unknown encoding `{other}` (utf-8, latin1 or windows-1252)"))),
    }
}

pub fn native_json(n: &NativeFields) -> Value {
    json!({
        "productionTags": n.production_tags, "alternates": n.alternates, "revisionMarks": n.revision_marks,
        "pendingChanges": n.pending_changes, "lockedPages": n.locked_pages, "omittedScenes": n.omitted_scenes,
        "boardOnEmptyParagraphs": n.board_on_empty_paragraphs, "settingsCustomized": n.settings_customized,
        "spellLang": n.spell_lang, "theatre": n.theatre,
    })
}

pub fn loss_json(l: &LossReport) -> Value {
    json!({
        "boneyards": l.boneyards,
        "unclosedRegions": l.unclosed_regions.iter().map(|r| json!({"kind": region_name(r.kind), "line": r.line, "ignoredBytes": r.ignored_bytes})).collect::<Vec<_>>(),
        "unknownTitleKeys": l.unknown_title_keys,
        "joinedLines": l.joined_lines,
        "pageBreaks": l.page_breaks,
        "inlineNotes": l.inline_notes,
        "truncatedTail": l.truncated_tail.as_ref().map(|t| json!({"line": t.line, "bytes": t.bytes})),
        "native": native_json(&l.native),
    })
}

pub fn export_report_json(r: &ExportReport) -> Value {
    json!({
        "native": native_json(&r.native), "boardIncluded": r.board_included, "beats": r.beats, "bookmarks": r.bookmarks,
        "beatLinks": r.beat_links, "emptyParagraphsDropped": r.empty_paragraphs_dropped, "notesMoved": r.notes_moved,
    })
}

/// An open warning as JSON: `{"kind", "line"?, ...}`.
pub fn warning_json(w: &OpenWarning) -> Value {
    match w {
        OpenWarning::UnclosedRegion { kind, line } => json!({"kind": "unclosedRegion", "region": region_name(*kind), "line": line}),
        OpenWarning::TruncatedTail { cause, line } => {
            json!({"kind": "truncatedTail", "cause": match cause { TruncationCause::ParagraphLimit => "paragraphLimit", TruncationCause::InputLimit => "inputLimit" }, "line": line})
        }
        OpenWarning::ParagraphAtByteLimit { paragraph } => json!({"kind": "paragraphAtByteLimit", "paragraph": paragraph}),
        OpenWarning::NotAligned { reason } => json!({"kind": "notAligned", "reason": reason}),
    }
}

/// An open warning as a sentence.
pub fn warning_text(w: &OpenWarning) -> String {
    match w {
        OpenWarning::UnclosedRegion { kind, line } => match kind {
            RegionKind::Boneyard => {
                format!("the comment opened by /* on line {line} is never closed: the reader ignores everything after it (kept, not deleted)")
            }
            RegionKind::Note => {
                format!("the note opened by [[ on line {line} is never closed: the reader ignores everything after it (kept, not deleted)")
            }
        },
        OpenWarning::TruncatedTail { line, .. } => {
            format!("the file is too large to read past line {line}; the rest is kept as is and cannot be edited")
        }
        OpenWarning::ParagraphAtByteLimit { paragraph } => {
            format!("paragraph {} reaches the size limit and may have been cut when read", paragraph + 1)
        }
        OpenWarning::NotAligned { reason } => format!("the file cannot be patched ({reason}); the first edit will ask before rewriting it"),
    }
}

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The losses of `l` in a few words.
pub fn loss_summary(l: &LossReport) -> String {
    let mut parts = Vec::new();
    if l.boneyards > 0 {
        parts.push(plural(l.boneyards, "boneyard", "boneyards"));
    }
    for r in &l.unclosed_regions {
        parts.push(format!("the text after the unclosed {} on line {}", region_name(r.kind), r.line));
    }
    if !l.unknown_title_keys.is_empty() {
        parts.push(format!(
            "{} ({})",
            plural(l.unknown_title_keys.len(), "unknown title key", "unknown title keys"),
            l.unknown_title_keys.join(", ")
        ));
    }
    if l.joined_lines > 0 {
        parts.push(plural(l.joined_lines, "joined line break", "joined line breaks"));
    }
    if l.page_breaks > 0 {
        parts.push(plural(l.page_breaks, "page break", "page breaks"));
    }
    if l.inline_notes > 0 {
        parts.push(plural(l.inline_notes, "inline note moved", "inline notes moved"));
    }
    if l.truncated_tail.is_some() {
        parts.push("the unread end of the file".into());
    }
    if !l.native.is_empty() {
        parts.push(native_summary(&l.native));
    }
    if parts.is_empty() { "formatting details".into() } else { parts.join(", ") }
}

/// How the summary names the spelling language; the window translates it.
pub const SPELL_LANG_LOSS: &str = "a custom spelling language";

/// How the summary names the theatre profile; the window translates it.
pub const THEATRE_LOSS: &str = "a theatre layout";

/// The native data a plain `.fountain` save of the open script would drop: a spelling language equal to the application's is no loss.
fn file_native(s: &Session) -> NativeFields {
    let mut n = native_fields(&s.script);
    n.spell_lang &= crate::cmd::spell::normalize_lang(&s.script.settings.spell_lang) != Some(crate::cmd::spell::app_language(s));
    n
}

/// The native fields of `n` in a few words.
pub fn native_summary(n: &NativeFields) -> String {
    let mut parts = Vec::new();
    for (count, one, many) in [
        (n.production_tags, "production tag", "production tags"),
        (n.alternates, "alternate line", "alternate lines"),
        (n.revision_marks, "revision mark", "revision marks"),
        (n.pending_changes, "pending tracked change", "pending tracked changes"),
        (n.locked_pages, "locked page", "locked pages"),
        (n.omitted_scenes, "omitted scene", "omitted scenes"),
        (n.board_on_empty_paragraphs, "bookmark or beat link on an empty paragraph", "bookmarks or beat links on empty paragraphs"),
    ] {
        if count > 0 {
            parts.push(plural(count, one, many));
        }
    }
    if n.settings_customized {
        parts.push("custom script settings".into());
    }
    if n.spell_lang {
        parts.push(SPELL_LANG_LOSS.into());
    }
    if n.theatre {
        parts.push(THEATRE_LOSS.into());
    }
    parts.join(", ")
}

fn reason_text(r: &FallbackReason) -> String {
    match r {
        FallbackReason::NotAligned(why) => format!("the file cannot be patched: {why}"),
        FallbackReason::TitlePageEdited => "the title page changed".into(),
        FallbackReason::OutlineTailEdited => "the outline after the last scene changed".into(),
        FallbackReason::UnclosedRegionInEditedBlock { kind, line } => {
            format!("an edited block holds the unclosed {} on line {line}", region_name(*kind))
        }
        FallbackReason::NoBlockForChange => "the change falls outside any block".into(),
        FallbackReason::PatchNotVerified(why) => format!("no patch could be verified: {why}"),
    }
}

/// True when both paths name the same file (or are equal text when one does not exist).
pub fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

impl Session {
    /// Whether the open script has a Fountain source read from or written to `path`.
    pub fn has_source_for(&self, path: &Path) -> bool {
        self.source.as_ref().and_then(|s| s.path.as_deref()).is_some_and(|p| same_path(p, path))
    }
}

pub(crate) fn pristine_store(s: &Session, target: &Path) -> PristineStore {
    match &s.pristine_dir {
        Some(d) => PristineStore::new(d),
        None => PristineStore::new(target.parent().unwrap_or(Path::new(".")).join(".storycraft-pristine")),
    }
}

/// The guard of every write over the file the session has open (DATA-032): when the disk no longer
/// holds the bytes we read, stop, or return them to be kept before they are overwritten.
/// Returns the bytes to keep (if any) and what the target held (`None` = absent), which the
/// final write re-checks right before the rename.
type Guarded = (Option<Vec<u8>>, Option<Vec<u8>>);

fn external_guard(s: &mut Session, target: &Path, overwrite: bool) -> Result<Guarded, CmdError> {
    let Some(src) = &s.source else { return Ok((None, None)) };
    match std::fs::read(target) {
        Ok(on_disk) if on_disk != src.doc.original_bytes() => {
            if overwrite {
                Ok((Some(on_disk.clone()), Some(on_disk)))
            } else {
                Err(pend(s, Pending::ExternalChange { path: target.to_path_buf() }))
            }
        }
        Ok(on_disk) => Ok((None, Some(on_disk))),
        Err(_) => Ok((None, None)),
    }
}

#[cfg(test)]
type WindowHook = Box<dyn FnOnce(&Path)>;

#[cfg(test)]
thread_local! {
    /// Test seam: runs inside the window between the temp fsync and the rename.
    pub(crate) static IN_WRITE_WINDOW: std::cell::RefCell<Option<WindowHook>> = const { std::cell::RefCell::new(None) };
}

/// Replace `target` with `bytes`, but only if it still holds `seen` (`None` = absent) at the last
/// moment before the rename; otherwise the temp is dropped, the file is untouched and the
/// external change is reported (DATA-032).
pub(crate) fn guarded_write(s: &mut Session, target: &Path, bytes: &[u8], seen: Option<&[u8]>) -> Result<(), CmdError> {
    let mut changed = false;
    let written = atomic_write_with(target, bytes, || {
        #[cfg(test)]
        if let Some(hook) = IN_WRITE_WINDOW.with(|h| h.borrow_mut().take()) {
            hook(target);
        }
        if std::fs::read(target).ok().as_deref() == seen {
            return Ok(());
        }
        changed = true;
        Err(WriteError::Io { path: target.to_path_buf(), source: std::io::Error::other("changed by another program") })
    });
    match written {
        Err(_) if changed => Err(pend(s, Pending::ExternalChange { path: target.to_path_buf() })),
        other => other.map_err(failed),
    }
}

pub(crate) fn paths_json(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| p.display().to_string()).collect()
}

/// Status-line tail naming every copy kept of the user's files (DATA-010).
pub(crate) fn kept_suffix(kept: &[PathBuf]) -> String {
    if kept.is_empty() { String::new() } else { format!("; kept: {}", paths_json(kept).join(", ")) }
}

/// The copies an export to `target` would keep, without writing anything (the dry run).
fn export_will_keep(s: &Session, store: &PristineStore, target: &Path, over_source: bool, overwrite: bool, bytes: &[u8]) -> Vec<PathBuf> {
    if over_source {
        let mut would = Vec::new();
        if overwrite
            && let Some(src) = &s.source
            && let Ok(on_disk) = std::fs::read(target)
            && on_disk != src.doc.original_bytes()
        {
            would.push(store.external_path(target, &on_disk));
        }
        would.push(store.original_path(target));
        return would;
    }
    match std::fs::read(target) {
        Ok(old) if old != bytes => vec![store.external_path(target, &old)],
        _ => Vec::new(),
    }
}

pub(crate) fn failed(e: impl std::fmt::Display) -> CmdError {
    CmdError::Failed(e.to_string())
}

pub(crate) fn pend(s: &mut Session, pending: Pending) -> CmdError {
    let e = CmdError::Failed(pending.message());
    s.pending = Some(pending);
    e
}

/// Use `doc` as the session's script and source (open, load).
pub(crate) fn adopt(s: &mut Session, path: Option<PathBuf>, doc: SourceDoc) {
    s.replace_script(doc.script().clone());
    s.source = Some(Source { path, doc });
}

pub(crate) fn open_error(path: Option<PathBuf>, e: &OpenError) -> Pending {
    let OpenError::InvalidUtf8 { line, byte, utf16_bom, .. } = e;
    Pending::Encoding { path, line: *line, byte: *byte, utf16_bom: *utf16_bom }
}

pub(crate) fn requested_encoding(v: &Value) -> Result<Option<Encoding>, CmdError> {
    p::str(v, "encoding").map(parse_encoding).transpose()
}

pub(crate) fn warnings_status(doc: &SourceDoc) -> String {
    let w = doc.warnings();
    match w.first() {
        None => String::new(),
        Some(first) => {
            format!(" (warning: {}{})", warning_text(first), if w.len() > 1 { format!("; and {} more", w.len() - 1) } else { String::new() })
        }
    }
}

pub(crate) fn open_result(s: &Session, extra: Value) -> Value {
    let warnings: Vec<Value> = s.source.as_ref().map(|x| x.doc.warnings().iter().map(warning_json).collect()).unwrap_or_default();
    let mut v = json!({"paragraphs": s.script.paras.len(), "warnings": warnings});
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    v
}

/// `file.open` of a Fountain file.
pub(crate) fn open(s: &mut Session, path: PathBuf, v: &Value) -> CmdResult {
    s.pending = None;
    let bytes = io::read_bytes(&path).map_err(CmdError::Failed)?;
    let opened = match requested_encoding(v)? {
        Some(e) => SourceDoc::open_with_encoding(&bytes, e),
        None => SourceDoc::open(&bytes),
    };
    match opened {
        Ok(doc) => {
            let note = warnings_status(&doc);
            adopt(s, Some(path.clone()), doc);
            s.status = format!("Opened {}{note}", path.display());
            s.path = Some(path);
            Ok(open_result(s, json!({})))
        }
        Err(e) => Err(pend(s, open_error(Some(path), &e))),
    }
}

/// `file.load` of Fountain bytes with no file system behind them (drop, browser, agents).
pub(crate) fn load(s: &mut Session, name: &str, bytes: &[u8], v: &Value) -> CmdResult {
    s.pending = None;
    let opened = match requested_encoding(v)? {
        Some(e) => SourceDoc::open_with_encoding(bytes, e),
        None => SourceDoc::open(bytes),
    };
    match opened {
        Ok(doc) => {
            let note = warnings_status(&doc);
            adopt(s, None, doc);
            s.path = None;
            s.status = format!("Opened {name}{note}");
            Ok(open_result(s, json!({"name": name})))
        }
        Err(e) => Err(pend(s, open_error(None, &e))),
    }
}

/// `document.setFountain`: the text becomes the script. The file the session had open stays the
/// base of the next save, so only what changed is patched; with no base, the text is one.
pub(crate) fn set_text(s: &mut Session, text: &str) {
    s.script = scriptcraft_fountain::parse(text.strip_prefix('\u{feff}').unwrap_or(text));
    if s.source.is_none()
        && let Ok(doc) = SourceDoc::open(text.as_bytes())
    {
        s.source = Some(Source { path: None, doc });
    }
}

pub(crate) struct SaveOpts {
    pub(crate) allow_lossy: bool,
    pub(crate) allow_native: bool,
    pub(crate) convert_utf8: bool,
    pub(crate) overwrite_external: bool,
}

impl SaveOpts {
    pub(crate) fn from(v: &Value) -> Result<SaveOpts, CmdError> {
        let convert_utf8 = match p::str(v, "convertTo") {
            None => false,
            Some(name) if parse_encoding(name)? == Encoding::Utf8 => true,
            Some(_) => return Err(CmdError::Params("`convertTo` only accepts \"utf-8\"".into())),
        };
        Ok(SaveOpts {
            allow_lossy: p::bool(v, "allowLossy").unwrap_or(false),
            allow_native: p::bool(v, "allowNative").unwrap_or(false),
            convert_utf8,
            overwrite_external: p::bool(v, "overwriteExternal").unwrap_or(false),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Overwriting the file the source was read from.
    InPlace,
    /// Writing a file the source was not read from.
    Copy,
}

/// What to do once every check passed.
pub(crate) enum Plan {
    /// Nothing Fountain can express changed: leave the file alone.
    Skip,
    Write {
        bytes: Vec<u8>,
        encoding: Encoding,
        kind: &'static str,
        blocks: usize,
        normalizations: Vec<(NormalizationKind, usize)>,
        pristine: bool,
    },
}

pub(crate) fn plan_from_source(
    doc: &SourceDoc,
    script: &Script,
    mode: Mode,
    opts: &SaveOpts,
    target: &Path,
    pristine_at: &Path,
) -> Result<Plan, Stop> {
    let mut outcome = doc.save(script);
    let mut converted = false;
    if let SaveOutcome::NeedsEncodingChoice { unrepresentable } = &outcome {
        if !opts.convert_utf8 {
            return Err(
                Pending::EncodingConvert { path: target.to_path_buf(), encoding: doc.encoding(), unrepresentable: unrepresentable.clone() }.into()
            );
        }
        outcome = doc.save_as(script, Encoding::Utf8);
        converted = true;
    }
    let out_encoding = if converted { Encoding::Utf8 } else { doc.encoding() };
    let in_place = mode == Mode::InPlace;
    Ok(match outcome {
        SaveOutcome::Unchanged if in_place => Plan::Skip,
        SaveOutcome::Unchanged => Plan::Write {
            bytes: doc.original_bytes().to_vec(),
            encoding: doc.encoding(),
            kind: "copy",
            blocks: 0,
            normalizations: Vec::new(),
            pristine: false,
        },
        SaveOutcome::Patched { bytes, rewritten_blocks, normalizations } => Plan::Write {
            bytes,
            encoding: out_encoding,
            kind: "patch",
            blocks: rewritten_blocks.len(),
            normalizations: normalizations.iter().map(|n| (n.kind, n.count)).collect(),
            pristine: converted && in_place,
        },
        SaveOutcome::Fallback { bytes, losses, reason } => {
            if !opts.allow_lossy {
                return Err(Pending::Fallback {
                    path: target.to_path_buf(),
                    reason: reason_text(&reason),
                    losses,
                    pristine: pristine_at.to_path_buf(),
                }
                .into());
            }
            Plan::Write { bytes, encoding: out_encoding, kind: "fallback", blocks: 0, normalizations: Vec::new(), pristine: in_place }
        }
        SaveOutcome::NeedsEncodingChoice { .. } => return Err(Stop::Failed("internal error: encoding choice after conversion".into())),
    })
}

/// Skipping is only right while the file still holds the source bytes. If it was deleted, or changed
/// and the author confirmed overwriting it, the source bytes are written back (their version is kept).
fn skip_unless_gone_or_changed(src: &Source, target: &Path) -> Plan {
    if std::fs::read(target).is_ok_and(|on_disk| on_disk == src.doc.original_bytes()) {
        return Plan::Skip;
    }
    Plan::Write {
        bytes: src.doc.original_bytes().to_vec(),
        encoding: src.doc.encoding(),
        kind: "restore",
        blocks: 0,
        normalizations: Vec::new(),
        pristine: false,
    }
}

pub(crate) fn normalizations_json(list: &[(NormalizationKind, usize)]) -> Vec<Value> {
    list.iter().map(|(k, n)| json!({"kind": normalization_name(*k), "count": n})).collect()
}

fn normalization_name(k: NormalizationKind) -> &'static str {
    match k {
        NormalizationKind::BoneyardsHoisted => "boneyardsHoisted",
        NormalizationKind::HardLinesJoined => "hardLinesJoined",
        NormalizationKind::InlineNotesMoved => "inlineNotesMoved",
        NormalizationKind::PageBreaksDropped => "pageBreaksDropped",
        NormalizationKind::VerseBlanksDropped => "verseBlanksDropped",
    }
}

/// What a save leaves out of the speeches' verse: `(kind, count)` for the result, and the status suffix.
pub(crate) fn verse_report(script: &Script) -> (Option<(NormalizationKind, usize)>, String) {
    match storycraft_fountain_src::verse_blanks_dropped(script) {
        0 => (None, String::new()),
        n => (
            Some((NormalizationKind::VerseBlanksDropped, n)),
            format!("; {} with empty lines or indentation in a speech: Fountain does not keep them", plural(n, "verse line", "verse lines")),
        ),
    }
}

/// Make the file the source of the session: the bytes just written, read back.
pub(crate) fn refresh_source(s: &mut Session, target: &Path, bytes: &[u8], encoding: Encoding) {
    s.source = SourceDoc::open_with_encoding(bytes, encoding).ok().map(|doc| Source { path: Some(target.to_path_buf()), doc });
}

/// Pick the base of a save: `InPlace` when the source is the target (loading the file from disk
/// when the session has none for it, as after a recovery), else `Copy`.
fn choose_mode(s: &mut Session, target: &Path, v: &Value) -> Result<Mode, CmdError> {
    if s.has_source_for(target) {
        return Ok(Mode::InPlace);
    }
    let current = s.path.as_deref().is_some_and(|p| same_path(p, target));
    if !(current && target.exists()) {
        return Ok(Mode::Copy);
    }
    let bytes = io::read_bytes(target).map_err(CmdError::Failed)?;
    let opened = match requested_encoding(v)? {
        Some(e) => SourceDoc::open_with_encoding(&bytes, e),
        None => SourceDoc::open(&bytes),
    };
    match opened {
        Ok(doc) => {
            s.source = Some(Source { path: Some(target.to_path_buf()), doc });
            Ok(Mode::InPlace)
        }
        Err(e) => Err(pend(s, open_error(Some(target.to_path_buf()), &e))),
    }
}

/// The bytes a new file at `target` would hold (no file is read or written), through the same
/// checks as a save: native data, encoding, losses. `original` names the file kept untouched.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn plan_new_file(s: &mut Session, target: &Path, original: &Path, v: &Value) -> Result<(Vec<u8>, Encoding), CmdError> {
    let opts = SaveOpts::from(v)?;
    // The new file belongs to a project, which keeps the settings in its own store.
    let native = crate::project_file::project_native(&s.script);
    if !native.is_empty() && !opts.allow_native {
        return Err(pend(s, Pending::NativeFields { path: target.to_path_buf(), native }));
    }
    let planned = match &s.source {
        Some(src) => plan_from_source(&src.doc, &s.script, Mode::Copy, &opts, target, original),
        None => {
            let (bytes, _) = export_fountain_with(&s.script, ExportOptions::default());
            Ok(Plan::Write { bytes, encoding: Encoding::Utf8, kind: "new", blocks: 0, normalizations: Vec::new(), pristine: false })
        }
    };
    match planned {
        Ok(Plan::Write { bytes, encoding, .. }) => Ok((bytes, encoding)),
        Ok(Plan::Skip) => Err(CmdError::Failed("internal error: a copy has nothing to skip".into())),
        Err(Stop::Pending(p)) => Err(pend(s, *p)),
        Err(Stop::Failed(m)) => Err(CmdError::Failed(m)),
    }
}

/// `file.save` and `file.saveAs` to a Fountain path.
pub(crate) fn save(s: &mut Session, target: PathBuf, v: &Value) -> CmdResult {
    s.pending = None;
    let opts = SaveOpts::from(v)?;
    let mode = choose_mode(s, &target, v)?;
    let (external_copy, mut seen) = if mode == Mode::InPlace { external_guard(s, &target, opts.overwrite_external)? } else { (None, None) };
    let native = file_native(s);
    if !native.is_empty() && !opts.allow_native {
        return Err(pend(s, Pending::NativeFields { path: target, native }));
    }
    let planned = match &s.source {
        Some(src) => {
            plan_from_source(&src.doc, &s.script, mode, &opts, &target, &pristine_store(s, &target).original_path(&target)).map(|p| (p, None))
        }
        None => {
            let (bytes, report) = export_fountain_with(&s.script, ExportOptions::default());
            Ok((Plan::Write { bytes, encoding: Encoding::Utf8, kind: "new", blocks: 0, normalizations: Vec::new(), pristine: false }, Some(report)))
        }
    };
    let (plan, report) = match planned {
        Ok(x) => x,
        Err(Stop::Pending(p)) => return Err(pend(s, *p)),
        Err(Stop::Failed(m)) => return Err(CmdError::Failed(m)),
    };
    let plan = match (plan, &s.source) {
        (Plan::Skip, Some(src)) => skip_unless_gone_or_changed(src, &target),
        (plan, _) => plan,
    };
    let (verse, verse_status) = verse_report(&s.script);
    let Plan::Write { bytes, encoding, kind, blocks, mut normalizations, pristine } = plan else {
        s.dirty = false;
        s.status = format!("Saved {} (Fountain), the file is unchanged{verse_status}", target.display());
        s.path = Some(target.clone());
        let norm: Vec<Value> = verse.iter().map(|(k, n)| json!({"kind": normalization_name(*k), "count": n})).collect();
        return Ok(
            json!({"path": target.display().to_string(), "format": "Fountain", "written": false, "outcome": "unchanged", "normalizations": norm}),
        );
    };
    normalizations.extend(verse);
    let store = pristine_store(s, &target);
    let mut kept = Vec::new();
    let mut original_copy = None;
    if let Some(external) = &external_copy {
        kept.push(store.keep_external(&target, external).map_err(failed)?);
    } else if mode == Mode::Copy {
        seen = std::fs::read(&target).ok();
        if let Some(old) = seen.as_ref().filter(|old| **old != bytes) {
            // Save As over another file: what it held is kept, whatever it was.
            kept.push(store.keep_external(&target, old).map_err(failed)?);
        }
    }
    if pristine && let Some(src) = &s.source {
        let path = store.keep(&target, src.doc.original_bytes()).map_err(failed)?.path;
        kept.push(path.clone());
        original_copy = Some(path);
    }
    guarded_write(s, &target, &bytes, seen.as_deref())?;
    refresh_source(s, &target, &bytes, encoding);
    s.dirty = false;
    s.path = Some(target.clone());
    s.status = match kind {
        "patch" if blocks > 0 => format!("Saved {} (Fountain, {})", target.display(), plural(blocks, "block rewritten", "blocks rewritten")),
        _ => format!("Saved {} (Fountain)", target.display()),
    } + &verse_status
        + &kept_suffix(&kept);
    Ok(json!({
        "path": target.display().to_string(), "format": "Fountain", "written": true, "outcome": kind, "rewrittenBlocks": blocks,
        "normalizations": normalizations_json(&normalizations),
        "pristine": original_copy.or_else(|| kept.first().cloned()).map(|k| k.display().to_string()),
        "kept": paths_json(&kept),
        "report": report.as_ref().map(export_report_json),
    }))
}

/// `file.exportFountain`: a full canonical write, with the report of what it leaves out. With
/// `dryRun` it only returns the report, for a dialog to show first.
pub(crate) fn export(s: &mut Session, target: PathBuf, v: &Value) -> CmdResult {
    let options = ExportOptions { include_board: p::bool(v, "includeBoard").unwrap_or(true) };
    let (bytes, report) = export_fountain_with(&s.script, options);
    let over_source = s.has_source_for(&target);
    let store = pristine_store(s, &target);
    // `keep` never replaces an existing copy, so it only holds the current source when it matches.
    let kept_original = over_source.then(|| store.original_path(&target)).filter(|copy| match (std::fs::read(copy), &s.source) {
        (Ok(held), Some(src)) => held == src.doc.original_bytes(),
        (Err(_), _) => true,
        _ => false,
    });
    let conversion = crate::conversion::fountain(s, &report, kept_original.as_deref());
    let mut out = json!({
        "path": target.display().to_string(), "format": "Fountain",
        "report": conversion.json(),
    });
    if p::bool(v, "dryRun").unwrap_or(false) {
        if let Some(o) = out.as_object_mut() {
            o.insert("dryRun".into(), json!(true));
            o.insert(
                "willKeep".into(),
                json!(paths_json(&export_will_keep(s, &store, &target, over_source, p::bool(v, "overwriteExternal").unwrap_or(false), &bytes))),
            );
        }
        return Ok(out);
    }
    s.pending = None;
    let mut kept = Vec::new();
    let mut original_copy = None;
    let seen;
    if over_source {
        let (external, on_disk) = external_guard(s, &target, p::bool(v, "overwriteExternal").unwrap_or(false))?;
        seen = on_disk;
        if let Some(on_disk) = external {
            kept.push(store.keep_external(&target, &on_disk).map_err(failed)?);
        }
        if let Some(src) = &s.source {
            let path = store.keep(&target, src.doc.original_bytes()).map_err(failed)?.path;
            kept.push(path.clone());
            original_copy = Some(path);
        }
    } else {
        seen = std::fs::read(&target).ok();
        if let Some(old) = seen.as_ref().filter(|old| **old != bytes) {
            kept.push(store.keep_external(&target, old).map_err(failed)?);
        }
    }
    guarded_write(s, &target, &bytes, seen.as_deref())?;
    if over_source {
        // The export is now the file: the next save compares against it, not against the old bytes.
        refresh_source(s, &target, &bytes, Encoding::Utf8);
    }
    s.status = format!("Saved {} (Fountain)", target.display()) + &kept_suffix(&kept);
    if let Some(o) = out.as_object_mut() {
        o.insert("pristine".into(), json!(original_copy.or_else(|| kept.first().cloned()).map(|k| k.display().to_string())));
        o.insert("kept".into(), json!(paths_json(&kept)));
    }
    Ok(out)
}
