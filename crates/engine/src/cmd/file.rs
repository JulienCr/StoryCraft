//! Files. Programmatic calls never open dialogs: the UI asks for a path first.
//!
//! `file.new`, `file.open` and `file.sample` replace the script and clear the undo history, so
//! they are not undoable steps (`mutates: false`).

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::conversion::{self, ConversionReport};
use crate::io::{self, Format, Parsed};
use crate::{CmdError, CmdResult, CommandSpec, Session, fountain_file, overwrite, p};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("file.new", "New Script", "File", new).key("Mod+N").pure(),
        CommandSpec::new("file.sample", "Open Sample Script", "Help", sample).pure(),
        CommandSpec::new("file.open", "Open", "File", open).params(r#"{"path": ".fountain|.fdx file, or .docx|.celtx|.pdf (imported), "encoding": "latin1"|"windows-1252" (a .fountain that is not UTF-8)}"#).pure(),
        CommandSpec::new("file.import", "Import", "File", import)
            .params(r#"{"path": ".docx|.celtx|.pdf"} or {"name": "draft.docx", "data": base64} → {"paragraphs", "format", "name", "report"}"#)
            .pure(),
        CommandSpec::new("file.save", "Save", "File", save).key("Mod+S").params(r#"{"path": string (optional once saved), "allowLossy": bool, "allowNative": bool, "convertTo": "utf-8", "overwriteExternal": bool} (a .fountain save never loses data unless told to)"#).pure(),
        CommandSpec::new("file.saveAs", "Save As", "File", save_as).key("Mod+Shift+S").params(r#"{"path": ".fountain|.fdx", "allowLossy": bool, "allowNative": bool, "convertTo": "utf-8"}"#).pure(),
        CommandSpec::new("file.exportPdf", "Export PDF", "File › Export", export_pdf).params(r#"{"path": ".pdf", "dryRun": bool, "from": page or label, "to": page or label, "titlePage": bool, "revisedOnly": bool, "castPage": bool, "role": a character name, "castDescriptions": "canonical" (default)|"all" (as print.render)} → {"report"}"#).pure(),
        CommandSpec::new("file.exportFdx", "Export Final Draft (FDX)", "File › Export", export_fdx).params(r#"{"path": ".fdx", "dryRun": bool, "textNotes": bool (default true: carry the [[ ]] notes as script notes), "allowLossy": bool (to overwrite a Final Draft file that holds what ScriptCraft does not keep; it is kept first)} → {"report"}"#).pure(),
        CommandSpec::new("file.exportFountain", "Export Fountain", "File › Export", export_fountain).params(r#"{"path": ".fountain", "includeBoard": bool, "dryRun": bool} → {"report"}"#).pure(),
        CommandSpec::new("file.load", "Open from Data", "File", load)
            .params(r#"{"name": "draft.fdx|draft.fountain|draft.docx|draft.celtx|draft.pdf", "text": string} or {"name", "data": base64} (no file system: the browser, agents)"#)
            .pure(),
        CommandSpec::new("document.export", "Export as Data", "File › Export", export_data)
            .params(r#"{"format": "pdf"|"fdx"|"fountain"|"csv" (the breakdown), "dryRun": bool (the report only, no data), plus the options of the matching file.export* command} → {"name", "data": base64, "report"}"#)
            .pure(),
    ]
}

fn new(s: &mut Session, _: &Value) -> CmdResult {
    s.replace_script(scriptcraft_doc::Script::new());
    s.path = None;
    Ok(json!({}))
}

fn sample(s: &mut Session, _: &Value) -> CmdResult {
    s.replace_script(crate::sample::script());
    s.path = None;
    Ok(json!({"paragraphs": s.script.paras.len()}))
}

fn open(s: &mut Session, v: &Value) -> CmdResult {
    let path = PathBuf::from(p::req_str(v, "path")?);
    #[cfg(not(target_arch = "wasm32"))]
    if path.is_dir() || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("storycraft")) {
        return crate::project_file::open(s, path, v);
    }
    if Format::of(&path) == Some(Format::Fountain) {
        return fountain_file::open(s, path, v);
    }
    let (parsed, format) = io::read_reported(&path).map_err(CmdError::Failed)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("the file").to_string();
    if format.imported() {
        return Ok(imported(s, parsed, format, &name));
    }
    let differences = parsed.report.differences();
    let report = parsed.report.json();
    s.replace_script(parsed.script);
    s.status = format!("Opened {}", path.display()) + &differs(differences);
    s.path = Some(path);
    Ok(json!({"paragraphs": s.script.paras.len(), "report": report}))
}

/// The status-line tail of a file opened with `n` differences from what it held.
fn differs(n: usize) -> String {
    if n == 0 { String::new() } else { format!("; {n} not kept as written (saving over it asks first)") }
}

/// Take an imported script: not tied to its file (it can't be saved back), so it starts unsaved.
fn imported(s: &mut Session, parsed: Parsed, format: Format, name: &str) -> Value {
    let report = parsed.report.json();
    s.replace_script(parsed.script);
    s.path = None;
    s.dirty = true;
    s.status = format!("Imported {name}; save it as .fdx or .fountain to keep it");
    json!({"paragraphs": s.script.paras.len(), "format": format.name(), "name": name, "report": report})
}

fn import(s: &mut Session, v: &Value) -> CmdResult {
    if let Some(path) = p::str(v, "path") {
        let path = PathBuf::from(path);
        let format =
            Format::of(&path).filter(|f| f.imported()).ok_or_else(|| CmdError::Params("import takes a .docx, .celtx or .pdf file".into()))?;
        let (parsed, _) = io::read_reported(&path).map_err(CmdError::Failed)?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("the file").to_string();
        return Ok(imported(s, parsed, format, &name));
    }
    let name = p::req_str(v, "name")?.to_string();
    let format = Format::of(std::path::Path::new(&name))
        .filter(|f| f.imported())
        .ok_or_else(|| CmdError::Params("import takes a .docx, .celtx or .pdf file".into()))?;
    let bytes = crate::b64::decode(p::req_str(v, "data")?).map_err(CmdError::Params)?;
    if bytes.len() as u64 > io::MAX_FILE {
        return Err(CmdError::Failed(format!("{name} is too large to open")));
    }
    let parsed = io::parse_reported(&bytes, format).map_err(CmdError::Failed)?;
    Ok(imported(s, parsed, format, &name))
}

/// `file.save` and `file.saveAs` to a path of any writable format.
fn write_to(s: &mut Session, path: PathBuf, v: &Value) -> CmdResult {
    if Format::of(&path) == Some(Format::Fountain) {
        return fountain_file::save(s, path, v);
    }
    let mut kept = Vec::new();
    let format = match Format::of(&path) {
        Some(Format::Pdf) => {
            let bytes = super::theatre::pdf_bytes(s).map_err(CmdError::Failed)?;
            io::write_bytes(&path, &bytes).map_err(CmdError::Failed)?;
            Format::Pdf
        }
        Some(Format::Fdx) => {
            kept = overwrite::save_fdx(s, &path, v)?;
            Format::Fdx
        }
        _ => io::write(&s.script, &path).map_err(CmdError::Failed)?,
    };
    s.status = format!("Saved {} ({})", path.display(), format.name()) + &fountain_file::kept_suffix(&kept);
    if format != Format::Pdf {
        s.path = Some(path.clone());
        s.dirty = false;
    }
    let mut out = json!({"path": path.display().to_string(), "format": format.name()});
    if !kept.is_empty() {
        out["kept"] = json!(fountain_file::paths_json(&kept));
        out["pristine"] = json!(kept.first().map(|k| k.display().to_string()));
    }
    Ok(out)
}

fn save(s: &mut Session, v: &Value) -> CmdResult {
    #[cfg(not(target_arch = "wasm32"))]
    if s.project.is_some() {
        return crate::project_file::save(s, v);
    }
    let path = match p::str(v, "path") {
        Some(p) => PathBuf::from(p),
        None => s.path.clone().ok_or_else(|| CmdError::Params("`path` is required (the script has not been saved yet)".into()))?,
    };
    write_to(s, path, v)
}

fn save_as(s: &mut Session, v: &Value) -> CmdResult {
    if s.has_project() {
        return Err(CmdError::Disabled(
            "a project saves into its own folder: use file.exportFountain, file.exportFdx or file.exportPdf for a copy".into(),
        ));
    }
    let path = PathBuf::from(p::req_str(v, "path")?);
    write_to(s, path, v)
}

fn export(s: &mut Session, v: &Value, want: Format) -> CmdResult {
    let path = PathBuf::from(p::req_str(v, "path")?);
    if Format::of(&path) != Some(want) {
        return Err(CmdError::Params(format!("the path must end in .{}", want.ext())));
    }
    if want == Format::Fountain {
        return fountain_file::export(s, path, v);
    }
    let (bytes, report) = encode_export(s, want, v)?;
    let mut out = json!({"path": path.display().to_string(), "format": want.name(), "report": report.json()});
    let fdx = want == Format::Fdx;
    if p::bool(v, "dryRun").unwrap_or(false) {
        out["dryRun"] = json!(true);
        out["bytes"] = json!(bytes.len());
        out["willKeep"] = json!([]);
        out["willOverwrite"] = json!(path.exists());
        if fdx {
            let target = overwrite::Target::of(&path, &bytes);
            out["willKeep"] = json!(fountain_file::paths_json(&target.will_keep(s, &path)));
            out["requiresAllowLossy"] = json!(target.needs_consent());
        }
        return Ok(out);
    }
    let mut kept = Vec::new();
    if fdx {
        kept = overwrite::write_fdx(s, &path, &bytes, p::bool(v, "allowLossy").unwrap_or(false))?;
    } else {
        io::write_bytes(&path, &bytes).map_err(CmdError::Failed)?;
    }
    s.status = format!("Saved {} ({})", path.display(), want.name()) + &fountain_file::kept_suffix(&kept);
    if !kept.is_empty() {
        out["kept"] = json!(fountain_file::paths_json(&kept));
        out["pristine"] = json!(kept.first().map(|k| k.display().to_string()));
    }
    Ok(out)
}

/// The bytes of an FDX or PDF export of the session, with what they lose and carry.
fn encode_export(s: &mut Session, want: Format, v: &Value) -> Result<(Vec<u8>, ConversionReport), CmdError> {
    match want {
        Format::Pdf => {
            let job = super::theatre::pdf_job(s, v)?;
            let bytes =
                scriptcraft_pdf::export_pages_with(&s.script, &job.layout, &job.pages, &job.extras).map_err(|e| CmdError::Failed(e.to_string()))?;
            Ok((bytes, conversion::pdf(s, &job)))
        }
        Format::Fdx => {
            let notes = p::bool(v, "textNotes").unwrap_or(true);
            let bytes = if notes {
                io::encode(&s.script, Format::Fdx)
            } else {
                let mut script = s.script.clone();
                script.paras.iter_mut().for_each(|para| para.notes.clear());
                io::encode(&script, Format::Fdx)
            };
            Ok((bytes.map_err(CmdError::Failed)?, conversion::fdx(s, notes)))
        }
        other => Err(CmdError::Params(format!("{} is not an export format handled here", other.name()))),
    }
}

fn export_pdf(s: &mut Session, v: &Value) -> CmdResult {
    export(s, v, Format::Pdf)
}
fn export_fdx(s: &mut Session, v: &Value) -> CmdResult {
    export(s, v, Format::Fdx)
}
fn export_fountain(s: &mut Session, v: &Value) -> CmdResult {
    export(s, v, Format::Fountain)
}

fn load(s: &mut Session, v: &Value) -> CmdResult {
    let name = p::req_str(v, "name")?;
    let format = Format::of(std::path::Path::new(name)).ok_or_else(|| CmdError::Params(format!("unknown file type: {name}")))?;
    let bytes = match (p::str(v, "text"), p::str(v, "data")) {
        (Some(t), _) => t.as_bytes().to_vec(),
        (None, Some(d)) => crate::b64::decode(d).map_err(CmdError::Params)?,
        _ => return Err(CmdError::Params("`text` or `data` (base64) is required".into())),
    };
    if bytes.len() as u64 > io::MAX_FILE {
        return Err(CmdError::Failed(format!("{name} is too large to open")));
    }
    if format == Format::Fountain {
        return fountain_file::load(s, name, &bytes, v);
    }
    let parsed = io::parse_reported(&bytes, format).map_err(CmdError::Failed)?;
    if format.imported() {
        return Ok(imported(s, parsed, format, name));
    }
    let differences = parsed.report.differences();
    let report = parsed.report.json();
    s.replace_script(parsed.script);
    s.path = None;
    s.status = format!("Opened {name}") + &differs(differences);
    Ok(json!({"paragraphs": s.script.paras.len(), "name": name, "report": report}))
}

fn export_data(s: &mut Session, v: &Value) -> CmdResult {
    let f = p::req_str(v, "format")?.to_ascii_lowercase();
    if f == "csv" {
        let l = s.layout();
        let bytes = crate::breakdown::csv(&s.script, &l).into_bytes();
        let stem = export_stem(s);
        let mut out = json!({"name": format!("{stem} Breakdown.csv"), "bytes": bytes.len(), "report": conversion::breakdown(s).json()});
        if p::bool(v, "dryRun").unwrap_or(false) {
            out["dryRun"] = json!(true);
        } else {
            out["data"] = json!(crate::b64::encode(&bytes));
        }
        return Ok(out);
    }
    let (format, ext) = match f.as_str() {
        "pdf" => (Format::Pdf, "pdf"),
        "fdx" => (Format::Fdx, "fdx"),
        "fountain" => (Format::Fountain, "fountain"),
        other => return Err(CmdError::Params(format!("unknown format `{other}` (pdf, fdx, fountain or csv)"))),
    };
    let stem = export_stem(s);
    let (bytes, report) = if format == Format::Fountain {
        let options = storycraft_fountain_src::ExportOptions { include_board: p::bool(v, "includeBoard").unwrap_or(true) };
        let (bytes, legacy) = storycraft_fountain_src::export_fountain_with(&s.script, options);
        (bytes, conversion::fountain(s, &legacy, None))
    } else {
        encode_export(s, format, v)?
    };
    let mut out = json!({"name": format!("{stem}.{ext}"), "bytes": bytes.len(), "report": report.json()});
    if p::bool(v, "dryRun").unwrap_or(false) {
        out["dryRun"] = json!(true);
    } else {
        out["data"] = json!(crate::b64::encode(&bytes));
    }
    Ok(out)
}

/// The file name stem for exports: the script's file, else its title, else Untitled.
fn export_stem(s: &Session) -> String {
    s.path.as_ref().and_then(|p| p.file_stem()).and_then(|x| x.to_str()).map(str::to_string).unwrap_or_else(|| {
        let t = s.script.title.title.trim();
        if t.is_empty() { "Untitled".to_string() } else { t.to_string() }
    })
}
