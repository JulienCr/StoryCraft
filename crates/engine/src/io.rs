//! Reading and writing script files by extension: `.fountain` (also `.spmd`, `.txt`), `.fdx`;
//! `.pdf` is exported, and imported by where its text sits; `.docx` and `.celtx` are imported
//! only (see `scriptcraft-import`).

use std::path::Path;

use scriptcraft_doc::Script;

use crate::conversion::{self, ConversionReport, Direction, Item, Recoverable};

/// Largest file we open.
pub const MAX_FILE: u64 = 128 << 20;

/// A file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Fountain,
    Fdx,
    Pdf,
    Docx,
    Celtx,
}

impl Format {
    /// The format for a path's extension.
    pub fn of(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "fountain" | "spmd" | "txt" => Format::Fountain,
            "fdx" => Format::Fdx,
            "pdf" => Format::Pdf,
            "docx" => Format::Docx,
            "celtx" => Format::Celtx,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Format::Fountain => "Fountain",
            Format::Fdx => "Final Draft (FDX)",
            Format::Pdf => "PDF",
            Format::Docx => "Word (.docx)",
            Format::Celtx => "Celtx",
        }
    }
    /// The usual file extension.
    pub fn ext(self) -> &'static str {
        match self {
            Format::Fountain => "fountain",
            Format::Fdx => "fdx",
            Format::Pdf => "pdf",
            Format::Docx => "docx",
            Format::Celtx => "celtx",
        }
    }
    /// Opened by importing (ScriptCraft can't save the script back in this format).
    pub fn imported(self) -> bool {
        self.import_kind().is_some()
    }
    fn import_kind(self) -> Option<scriptcraft_import::Kind> {
        match self {
            Format::Pdf => Some(scriptcraft_import::Kind::Pdf),
            Format::Docx => Some(scriptcraft_import::Kind::Docx),
            Format::Celtx => Some(scriptcraft_import::Kind::Celtx),
            Format::Fountain | Format::Fdx => None,
        }
    }
}

/// Extensions that open (natively or by import).
pub const OPEN_EXTENSIONS: [&str; 7] = ["fountain", "fdx", "spmd", "txt", "docx", "celtx", "pdf"];
/// Extensions that are imported.
pub const IMPORT_EXTENSIONS: [&str; 3] = scriptcraft_import::Kind::EXTENSIONS;

/// Decode text: UTF-8 (BOM dropped), else Latin-1. Fountain does not use it: a Fountain file that
/// is not UTF-8 is refused until an encoding is chosen (ADR-002 section 7.5).
pub fn decode(bytes: &[u8]) -> String {
    decode_noted(bytes).0
}

/// [`decode`], and whether the bytes were not UTF-8 and were read as Latin-1.
fn decode_noted(bytes: &[u8]) -> (String, bool) {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => (s.to_string(), false),
        Err(_) => (b.iter().map(|&c| c as char).collect(), true),
    }
}

/// Parse file contents in a format.
pub fn parse(bytes: &[u8], format: Format) -> Result<Script, String> {
    parse_noted(bytes, format).map(|(s, _)| s)
}

/// Parse file contents, with notes on how an imported file was read.
pub fn parse_noted(bytes: &[u8], format: Format) -> Result<(Script, Vec<String>), String> {
    parse_reported(bytes, format).map(|p| (p.script, p.notes))
}

/// A file read: the script, plain sentences on how it was read, and the typed report of what the
/// read did not keep.
#[derive(Debug)]
pub struct Parsed {
    pub script: Script,
    pub notes: Vec<String>,
    pub report: ConversionReport,
}

/// Parse file contents with the report of what the read left behind (a Fountain file has none:
/// its own warnings and losses are the Fountain source's).
pub fn parse_reported(bytes: &[u8], format: Format) -> Result<Parsed, String> {
    match format {
        Format::Fountain => {
            let script = storycraft_fountain_src::SourceDoc::open(bytes).map(|d| d.script().clone()).map_err(|e| e.to_string())?;
            let report =
                ConversionReport { direction: Direction::Import, from: Some(format), to: "script", items: Vec::new(), not_included: Vec::new() };
            Ok(Parsed { script, notes: Vec::new(), report })
        }
        Format::Fdx => {
            if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
                return Err("the file is UTF-16 text; ScriptCraft reads FDX as UTF-8: save it again as UTF-8 XML".into());
            }
            let (text, latin1) = decode_noted(bytes);
            let (script, fdx) = scriptcraft_fdx::parse_noted(&text).map_err(|e| e.to_string())?;
            let mut report = conversion::fdx_import(&fdx);
            report.add(Item::approximated(
                "fdxEncodingGuessed",
                usize::from(latin1),
                ("file", "files"),
                "is not valid UTF-8: read as Latin-1, accented letters may be wrong",
                Recoverable::InSource,
            ));
            let notes = report.loss_texts();
            Ok(Parsed { script, notes, report })
        }
        Format::Pdf | Format::Docx | Format::Celtx => {
            let kind = format.import_kind().ok_or("not an imported format")?;
            let r = scriptcraft_import::import(bytes, kind)?;
            Ok(Parsed { script: r.script, notes: r.notes, report: conversion::import_notes(format, &r.items) })
        }
    }
}

/// Encode a script in a format.
pub fn encode(script: &Script, format: Format) -> Result<Vec<u8>, String> {
    match format {
        Format::Fountain => Ok(scriptcraft_fountain::write(script).into_bytes()),
        Format::Fdx => Ok(scriptcraft_fdx::write(script).into_bytes()),
        Format::Pdf => scriptcraft_pdf::export(script).map_err(|e| e.to_string()),
        Format::Docx | Format::Celtx => Err(format!("ScriptCraft opens {} files but can't save them; save as .fdx or .fountain", format.name())),
    }
}

/// Open a script file.
pub fn read(path: &Path) -> Result<Script, String> {
    read_noted(path).map(|(s, _, _)| s)
}

/// Open a script file: the script, its format and notes on how an imported file was read.
pub fn read_noted(path: &Path) -> Result<(Script, Format, Vec<String>), String> {
    read_reported(path).map(|(p, format)| (p.script, format, p.notes))
}

/// Open a script file: what was read, and its format.
pub fn read_reported(path: &Path) -> Result<(Parsed, Format), String> {
    let format = Format::of(path).ok_or_else(|| format!("unknown file type: {}", path.display()))?;
    let bytes = read_bytes(path)?;
    Ok((parse_reported(&bytes, format)?, format))
}

/// The bytes of a file we are willing to open.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    if meta.len() > MAX_FILE {
        return Err(format!("{} is too large to open", path.display()));
    }
    std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// Write a script file (format by extension), through a temporary file so a failed write never
/// leaves half a script behind.
pub fn write(script: &Script, path: &Path) -> Result<Format, String> {
    let format = Format::of(path).ok_or_else(|| format!("unknown file type (use .fountain, .fdx or .pdf): {}", path.display()))?;
    if matches!(format, Format::Docx | Format::Celtx) {
        return Err(format!("ScriptCraft opens {} files but can't save them; save as .fdx or .fountain", format.name()));
    }
    let bytes = encode(script, format)?;
    write_bytes(path, &bytes)?;
    Ok(format)
}

/// Write any file through a temporary file, so a failed write never leaves half of it behind.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("x")));
    std::fs::write(&tmp, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot write {}: {e}", path.display())
    })
}
