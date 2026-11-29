//! Dialogs of the lossless Fountain save (ADR-002): encoding choice, losses of a full rewrite,
//! a file changed on disk, data a `.fountain` cannot hold, the export report and open warnings.
//!
//! The engine stops on a typed [`Pending`] and writes nothing; each dialog re-runs the same
//! command with the parameter that lifts the stop. Every string is an English key of the
//! catalogue (`locales/*.json`).

use scriptcraft_engine::CmdError;
use scriptcraft_engine::fountain_file::{Pending, loss_json, native_summary, warning_text};
use serde_json::{Value, json};

use crate::ScriptApp;

/// An open or save waiting for the author's answer.
pub struct Waiting {
    pub id: String,
    pub params: Value,
    pub pending: Pending,
}

/// An export about to be written, with what it leaves out.
pub struct ExportAsk {
    pub path: String,
    /// Every copy the export will keep of the file it overwrites.
    pub will_keep: Vec<String>,
    pub report: Value,
    pub include_board: bool,
}

#[derive(Default)]
pub struct State {
    pub waiting: Option<Waiting>,
    pub export: Option<ExportAsk>,
    /// What the file just opened warns about (one sentence each).
    pub warnings: Option<Vec<String>>,
}

/// Keep the state the engine stopped on, when `id` failed with one and dialogs are allowed.
/// Returns true when a dialog now asks the question.
pub(crate) fn capture(app: &mut ScriptApp, id: &str, params: &Value) -> bool {
    if !app.dialogs {
        return false;
    }
    let Some(pending) = app.session.pending.take() else { return false };
    app.fountain.waiting = Some(Waiting { id: id.to_string(), params: params.clone(), pending });
    true
}

/// After a successful open: show what the reader could not read.
pub(crate) fn after_open(app: &mut ScriptApp) {
    if !app.dialogs {
        return;
    }
    #[allow(unused_mut)]
    let mut warnings: Vec<String> = app.session.source.as_ref().map(|s| s.doc.warnings().iter().map(warning_text).collect()).unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(link) = &app.session.project {
        warnings.extend(link.take_notes());
    }
    app.fountain.warnings = (!warnings.is_empty()).then_some(warnings);
}

/// `ui.exportFountain` once the path is known: show the report first when it has something to say.
pub(crate) fn export(app: &mut ScriptApp, path: String) -> Result<Value, CmdError> {
    let dry = app.session.run("file.exportFountain", &json!({"path": path, "dryRun": true}))?;
    let report = dry["report"].clone();
    let will_keep: Vec<String> =
        dry["willKeep"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let noteworthy = !will_keep.is_empty()
        || !native_is_empty(&report["native"])
        || report["boardIncluded"] == true
        || report["notesMoved"].as_u64().unwrap_or(0) > 0
        || report["emptyParagraphsDropped"].as_u64().unwrap_or(0) > 0;
    if app.dialogs && noteworthy {
        app.fountain.export = Some(ExportAsk { path, will_keep, report, include_board: true });
        return Ok(json!({"pending": "export report"}));
    }
    app.session.run("file.exportFountain", &json!({"path": path}))
}

/// A `native_summary` with the spelling language named in the window's language.
pub(crate) fn native_list(lang: crate::i18n::Language, summary: String) -> String {
    use scriptcraft_engine::fountain_file::{SPELL_LANG_LOSS, THEATRE_LOSS};
    summary.replace(SPELL_LANG_LOSS, lang.text(SPELL_LANG_LOSS)).replace(THEATRE_LOSS, lang.text(THEATRE_LOSS))
}

fn native_is_empty(n: &Value) -> bool {
    n.as_object().is_none_or(|o| o.values().all(|v| v.as_u64() == Some(0) || v.as_bool() == Some(false)))
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().and_then(|n| n.to_str()).unwrap_or("the file").to_string()
}

/// Write the script, native data included, to `path` as FDX. A project never saves elsewhere than its own folder: it exports a copy.
pub fn save_fdx_copy(app: &mut ScriptApp, path: &str) -> Result<Value, CmdError> {
    let id = if app.session.project_root().is_some() { "file.exportFdx" } else { "file.saveAs" };
    app.execute(id, json!({"path": path}))
}

/// What an answer does, by button index (the buttons are listed in [`buttons`]).
pub fn answer(app: &mut ScriptApp, choice: usize) {
    let Some(w) = app.fountain.waiting.take() else { return };
    let retry = |app: &mut ScriptApp, key: &str, value: Value| {
        let mut p = w.params.clone();
        if let Some(o) = p.as_object_mut() {
            o.insert(key.into(), value);
        }
        let _ = app.execute(&w.id, p);
    };
    match (&w.pending, choice) {
        (Pending::Encoding { .. }, 0) => retry(app, "encoding", json!("latin1")),
        (Pending::Encoding { .. }, 1) => retry(app, "encoding", json!("windows-1252")),
        (Pending::Fallback { .. } | Pending::ImportLoss { .. }, 0) => retry(app, "allowLossy", json!(true)),
        (Pending::EncodingConvert { .. }, 0) => retry(app, "convertTo", json!("utf-8")),
        (Pending::ExternalChange { path }, 0) => {
            // Reloading is the author's explicit choice: the unsaved edits go.
            // If the reload fails (bad encoding, I/O) nothing was replaced, so the edits are still unsaved.
            let was_dirty = std::mem::replace(&mut app.session.dirty, false);
            let reopened = match app.session.project_root() {
                Some(root) => app.execute("file.open", json!({"path": root.display().to_string(), "acceptExternal": true})),
                None => app.execute("file.open", json!({"path": path.display().to_string()})),
            };
            if reopened.is_err() {
                app.session.dirty = was_dirty;
            }
        }
        (Pending::ProjectBusy { .. }, 0) => retry(app, "retry", json!(true)),
        (Pending::ProjectDiverged { .. }, 0) => retry(app, "keepDiskFile", json!(true)),
        (Pending::ProjectDiverged { .. }, 1) if !is_open(&w.id) => retry(app, "restoreJournaledText", json!(true)),
        (Pending::ProjectExternal { .. }, 0) => retry(app, "acceptExternal", json!(true)),
        (Pending::ExternalChange { .. }, 1) => retry(app, "overwriteExternal", json!(true)),
        (Pending::NativeFields { path, .. }, 0) => {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").to_string();
            if let Some(fdx) = app.pick(true, "Save Script", &["fdx"], &format!("{stem}.fdx")) {
                let _ = save_fdx_copy(app, &fdx);
            }
        }
        (Pending::NativeFields { .. }, 1) => retry(app, "allowNative", json!(true)),
        _ => {}
    }
}

/// An open has no window text to restore: its journal rows are gone with the process that wrote them.
fn is_open(id: &str) -> bool {
    id == "file.open"
}

/// The buttons of a state, in answer order; the last one always cancels. `command` is the one that stopped.
pub fn buttons(p: &Pending, command: &str) -> Vec<&'static str> {
    match p {
        Pending::Encoding { .. } => vec!["Latin-1 (ISO 8859-1)", "Windows-1252", "Cancel"],
        Pending::Fallback { .. } | Pending::ImportLoss { .. } => vec!["Save anyway", "Cancel"],
        Pending::EncodingConvert { .. } => vec!["Convert to UTF-8 and save", "Cancel"],
        Pending::ExternalChange { .. } => vec!["Reload from disk", "Overwrite, keeping their version", "Cancel"],
        Pending::NativeFields { .. } => vec!["Save as FDX…", "Save .fountain without them", "Cancel"],
        Pending::ProjectBusy { .. } => vec!["Try again", "Cancel"],
        Pending::ProjectDiverged { .. } if is_open(command) => vec!["Keep the file on disk", "Cancel"],
        Pending::ProjectDiverged { .. } => vec!["Keep the file on disk", "Restore the text of the interrupted save", "Cancel"],
        Pending::ProjectExternal { .. } => vec!["Open the file as it is", "Cancel"],
    }
}

pub(crate) fn ask(
    app_buttons: &mut Vec<(String, egui::Rect)>,
    ctx: &egui::Context,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
    labels: &[String],
) -> Option<usize> {
    let mut chosen = None;
    egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        ui.set_max_width(480.0);
        body(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (i, label) in labels.iter().enumerate() {
                let r = ui.button(label);
                app_buttons.push((label.clone(), r.rect));
                if r.clicked() {
                    chosen = Some(i);
                }
            }
        });
    });
    chosen
}

fn loss_lines(lang: crate::i18n::Language, losses: &Value) -> Vec<String> {
    let n = |k: &str| losses[k].as_u64().unwrap_or(0);
    let mut out = Vec::new();
    if n("boneyards") > 0 {
        out.push(lang.format("Comments (boneyards): {n}", &[("n", n("boneyards").to_string())]));
    }
    for r in losses["unclosedRegions"].as_array().into_iter().flatten() {
        out.push(
            lang.format("An unclosed comment or note on line {line}: the text after it", &[("line", r["line"].as_u64().unwrap_or(0).to_string())]),
        );
    }
    let keys: Vec<&str> = losses["unknownTitleKeys"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !keys.is_empty() {
        out.push(lang.format("Title page keys StoryCraft does not know: {keys}", &[("keys", keys.join(", "))]));
    }
    for (key, label) in [
        ("joinedLines", "Joined line breaks: {n}"),
        ("pageBreaks", "Page breaks (===): {n}"),
        ("inlineNotes", "Notes written inside a line, moved before it: {n}"),
    ] {
        if n(key) > 0 {
            out.push(lang.format(label, &[("n", n(key).to_string())]));
        }
    }
    if !losses["truncatedTail"].is_null() {
        out.push(lang.text("The end of the file that StoryCraft cannot read").to_string());
    }
    out
}

fn waiting_dialog(app: &mut ScriptApp, ctx: &egui::Context) {
    let lang = app.prefs.appearance.language;
    let Some(w) = app.fountain.waiting.as_ref() else { return };
    let labels: Vec<String> = buttons(&w.pending, &w.id).into_iter().map(|b| lang.text(b).to_string()).collect();
    let (pending, command) = (w.pending.clone(), w.id.clone());
    let body = |ui: &mut egui::Ui| match &pending {
        Pending::Encoding { line, byte, utf16_bom, .. } => {
            ui.label(lang.format(
                "This file is not valid UTF-8 (byte {byte} on line {line}). StoryCraft will not guess: pick the encoding it was written in.",
                &[("byte", format!("0x{byte:02X}")), ("line", line.to_string())],
            ));
            if *utf16_bom {
                ui.label(lang.text("The file looks like UTF-16, which StoryCraft cannot read yet."));
            }
        }
        Pending::Fallback { path, reason, losses, pristine } => {
            ui.label(lang.format(
                "StoryCraft cannot patch {name} safely ({reason}). Writing the whole file again would lose:",
                &[("name", file_name(path)), ("reason", reason.clone())],
            ));
            for line in loss_lines(lang, &loss_json(losses)) {
                ui.label(format!("• {line}"));
            }
            ui.label(lang.format("The original is copied to {path} before anything is written.", &[("path", pristine.display().to_string())]));
        }
        Pending::ImportLoss { path, report, pristine } => {
            ui.label(format!("{} holds data a ScriptCraft save does not keep:", file_name(path)));
            for line in report.loss_texts() {
                ui.label(format!("• {line}"));
            }
            ui.label(lang.format("The original is copied to {path} before anything is written.", &[("path", pristine.display().to_string())]));
        }
        Pending::EncodingConvert { path, encoding, unrepresentable } => {
            ui.label(lang.format(
                "{name} is {encoding} and cannot hold: {chars}. Convert the whole file to UTF-8, or cancel and edit those characters out.",
                &[
                    ("name", file_name(path)),
                    ("encoding", scriptcraft_engine::fountain_file::encoding_name(*encoding).to_string()),
                    ("chars", unrepresentable.iter().collect::<String>()),
                ],
            ));
        }
        Pending::ExternalChange { path } => {
            ui.label(lang.format(
                "{name} was changed by another program since you opened it. Saving now would overwrite those changes.",
                &[("name", file_name(path))],
            ));
            ui.label(lang.text("Reloading discards your unsaved edits."));
        }
        Pending::NativeFields { native, .. } => {
            ui.label(lang.format(
                "This script has {list}. A .fountain file cannot carry them, and saving it would drop them. Final Draft (FDX) keeps them.",
                &[("list", native_list(lang, native_summary(native)))],
            ));
        }
        Pending::ProjectBusy { path } => {
            ui.label(lang.format(
                "{name} is held open by another program. Your save is recorded and nothing was lost. Close that program, then try again.",
                &[("name", file_name(path))],
            ));
        }
        Pending::ProjectDiverged { path, .. } => {
            ui.label(
                lang.format("{name} matches neither side of a save that was interrupted, so nothing was touched.", &[("name", file_name(path))]),
            );
            ui.label(lang.text("Keeping the file as it is on disk first puts the text of the interrupted save in the project's backups folder."));
            ui.label(lang.text("The window then shows the file as it is on disk. The edits you made since are kept in the same folder."));
            if !is_open(&command) {
                ui.label(lang.text("Restoring the text of the interrupted save writes it over the file; the file as it is on disk is copied to the same folder first."));
            }
        }
        Pending::ProjectExternal { path, previous_copy } => {
            ui.label(lang.format("{name} was changed by another program since the project last saved it.", &[("name", file_name(path))]));
            match previous_copy {
                Some(c) => {
                    ui.label(lang.format("A copy of the version the project last saved is kept in {path}.", &[("path", c.display().to_string())]))
                }
                None => ui.label(lang.text("No copy of the version the project last saved exists: opening the file as it is cannot be undone.")),
            };
            ui.label(lang.text("Blocks that still match keep their identity. The others get new ones; the old ones are retired and never reused."));
        }
    };
    let title = match &pending {
        Pending::Encoding { .. } => "Choose the file's encoding",
        Pending::Fallback { .. } | Pending::ImportLoss { .. } => "Saving would lose data",
        Pending::EncodingConvert { .. } => "The file's encoding cannot hold this text",
        Pending::ExternalChange { .. } => "The file changed on disk",
        Pending::NativeFields { .. } => "Data a .fountain cannot hold",
        Pending::ProjectBusy { .. } => "The file is held by another program",
        Pending::ProjectDiverged { .. } => "An interrupted save does not match the file",
        Pending::ProjectExternal { .. } => "The file changed outside StoryCraft",
    };
    let chosen = ask(&mut app.dialog_buttons, ctx, lang.text(title), body, &labels);
    match chosen {
        Some(i) if i + 1 == labels.len() => app.fountain.waiting = None,
        Some(i) => answer(app, i),
        None => {}
    }
}

fn export_dialog(app: &mut ScriptApp, ctx: &egui::Context) {
    let lang = app.prefs.appearance.language;
    let Some(ask_state) = app.fountain.export.as_mut() else { return };
    let r = ask_state.report.clone();
    let will_keep = ask_state.will_keep.clone();
    let mut include = ask_state.include_board;
    let labels = [lang.text("Export").to_string(), lang.text("Cancel").to_string()];
    let chosen = ask(
        &mut app.dialog_buttons,
        ctx,
        lang.text("Export Fountain"),
        |ui| {
            ui.label(lang.text("Export writes a clean Fountain file: formatting is normalized and comments are not carried over."));
            let native = r["native"].clone();
            let n = |k: &str| native[k].as_u64().unwrap_or(0);
            let mut left_out = Vec::new();
            for (k, label) in [
                ("productionTags", "production tags: {n}"),
                ("alternates", "alternate lines: {n}"),
                ("revisionMarks", "revision marks: {n}"),
                ("pendingChanges", "pending tracked changes: {n}"),
                ("lockedPages", "locked pages: {n}"),
                ("omittedScenes", "omitted scenes: {n}"),
                ("boardOnEmptyParagraphs", "bookmarks and beat links on empty paragraphs: {n}"),
            ] {
                if n(k) > 0 {
                    left_out.push(lang.format(label, &[("n", n(k).to_string())]));
                }
            }
            if native["spellLang"] == true {
                left_out.push(lang.text(scriptcraft_engine::fountain_file::SPELL_LANG_LOSS).to_string());
            }
            if native["theatre"] == true {
                left_out.push(lang.text(scriptcraft_engine::fountain_file::THEATRE_LOSS).to_string());
            }
            if !left_out.is_empty() {
                ui.label(lang.format("Not included: {list}", &[("list", left_out.join(", "))]));
            }
            if r["notesMoved"].as_u64().unwrap_or(0) > 0 {
                ui.label(lang.format("Notes moved before their paragraph: {n}", &[("n", r["notesMoved"].to_string())]));
            }
            if r["emptyParagraphsDropped"].as_u64().unwrap_or(0) > 0 {
                ui.label(lang.format("Empty paragraphs dropped: {n}", &[("n", r["emptyParagraphsDropped"].to_string())]));
            }
            for k in &will_keep {
                ui.label(lang.format("This overwrites a file. A copy of what it holds is kept in {path} first.", &[("path", k.clone())]));
            }
            if r["boardIncluded"] == true {
                ui.checkbox(
                    &mut include,
                    lang.format(
                        "Include the private StoryCraft board comment ({beats} beats, {bookmarks} bookmarks, {links} beat links)",
                        &[("beats", r["beats"].to_string()), ("bookmarks", r["bookmarks"].to_string()), ("links", r["beatLinks"].to_string())],
                    ),
                );
            }
        },
        &labels,
    );
    if let Some(a) = app.fountain.export.as_mut() {
        a.include_board = include;
    }
    match chosen {
        Some(0) => confirm_export(app),
        Some(_) => app.fountain.export = None,
        None => {}
    }
}

/// Write the export the dialog shows.
pub fn confirm_export(app: &mut ScriptApp) {
    let Some(a) = app.fountain.export.take() else { return };
    // Through `execute`, so that an external change opens its dialog instead of failing quietly.
    let _ = app.execute("file.exportFountain", json!({"path": a.path, "includeBoard": a.include_board}));
}

fn warnings_dialog(app: &mut ScriptApp, ctx: &egui::Context) {
    let lang = app.prefs.appearance.language;
    let Some(list) = app.fountain.warnings.clone() else { return };
    let labels = [lang.text("OK").to_string()];
    let chosen = ask(
        &mut app.dialog_buttons,
        ctx,
        lang.text("Opened with warnings"),
        |ui| {
            ui.label(lang.text("StoryCraft opened the file, and will not delete anything it could not read."));
            for w in &list {
                ui.label(format!("• {w}"));
            }
        },
        &labels,
    );
    if chosen.is_some() {
        app.fountain.warnings = None;
    }
}

/// Show whichever of the Fountain dialogs is open.
pub fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
    waiting_dialog(app, ctx);
    export_dialog(app, ctx);
    warnings_dialog(app, ctx);
}
