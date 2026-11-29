//! "Opened with conversion": the report of what reading a Final Draft, Word, Celtx or PDF file
//! changes or leaves out, shown before the file replaces the open script. Cancel opens nothing.

use std::path::Path;

use egui::RichText;
use scriptcraft_engine::CmdError;
use scriptcraft_engine::io::{self, Format};
use serde_json::{Value, json};

use crate::{ScriptApp, report_text};

/// A file read once for its report, waiting for the author's answer.
pub struct Ask {
    command: &'static str,
    params: Value,
    name: String,
    report: Value,
    /// The file cannot be saved back: it starts as an unsaved script.
    imported: bool,
    /// The script revision the notice was raised on: edits since then were never agreed to be discarded.
    revision: u64,
}

#[derive(Default)]
pub struct State {
    pub ask: Option<Ask>,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.ask.is_some()
    }
}

/// The report of reading `format`, and whether the file is imported (cannot be saved back), when it has items.
fn noteworthy(parsed: io::Parsed, format: Format) -> Option<(Value, bool)> {
    let report = parsed.report.json();
    report_text::has_items(&report).then(|| (report, format.imported()))
}

fn preview_path(path: &str) -> Option<(Value, bool)> {
    let p = Path::new(path);
    let format = Format::of(p).filter(|f| *f != Format::Fountain)?;
    let (parsed, _) = io::read_reported(p).ok()?;
    noteworthy(parsed, format)
}

fn preview_bytes(name: &str, bytes: &[u8]) -> Option<(Value, bool)> {
    let format = Format::of(Path::new(name)).filter(|f| *f != Format::Fountain)?;
    if bytes.len() as u64 > io::MAX_FILE {
        return None;
    }
    noteworthy(io::parse_reported(bytes, format).ok()?, format)
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path).to_string()
}

/// `file.open` or `file.import` of `path`: when reading it reports something, the notice comes first.
/// A project folder or a Fountain file has no conversion, and a file that cannot be read is left to the command to refuse.
pub(crate) fn open(app: &mut ScriptApp, command: &'static str, path: String) -> Result<Value, CmdError> {
    #[cfg(not(target_arch = "wasm32"))]
    let project = Path::new(&path).is_dir() || Path::new(&path).extension().is_some_and(|e| e.eq_ignore_ascii_case("storycraft"));
    #[cfg(target_arch = "wasm32")]
    let project = false;
    if app.dialogs
        && !project
        && let Some((report, imported)) = preview_path(&path)
    {
        app.import_ui.ask =
            Some(Ask { command, name: file_name(&path), params: json!({"path": path}), report, imported, revision: app.session.revision() });
        return Ok(json!({"pending": "conversion"}));
    }
    app.execute(command, json!({"path": path}))
}

/// `file.load` of a file that arrived from the host or was dropped on the window.
pub(crate) fn load(app: &mut ScriptApp, name: &str, bytes: &[u8]) -> Result<Value, CmdError> {
    let params = json!({"name": name, "data": scriptcraft_engine::b64::encode(bytes)});
    if app.dialogs
        && let Some((report, imported)) = preview_bytes(name, bytes)
    {
        app.import_ui.ask = Some(Ask { command: "file.load", name: name.to_string(), params, report, imported, revision: app.session.revision() });
        return Ok(json!({"pending": "conversion"}));
    }
    app.execute("file.load", params)
}

/// Show the notice, and open the file when the author continues.
pub fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    let Some(ask) = app.import_ui.ask.as_ref() else { return };
    let labels = [lang.text("Continue").to_string(), lang.text("Cancel").to_string()];
    let chosen = crate::fountain_dialogs::ask_sized(
        &mut app.dialog_buttons,
        ctx,
        lang.text("Opened with conversion"),
        560.0,
        |ui| {
            ui.label(lang.format(
                "{name} is not a StoryCraft file: it was converted to be opened. What the conversion changed or did not keep:",
                &[("name", ask.name.clone())],
            ));
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .auto_shrink([true, true])
                .show(ui, |ui| report_text::show(ui, lang, &t, &ask.report, false));
            ui.add_space(4.0);
            let advice = if ask.imported {
                "Save it as .fdx or .fountain to keep it."
            } else {
                "Saving over this file asks first, and keeps a copy of the original."
            };
            ui.label(RichText::new(lang.text(advice)).color(t.text_soft));
        },
        &labels,
    );
    let Some(choice) = chosen.or_else(|| ctx.input(|i| i.key_pressed(egui::Key::Escape)).then_some(1)) else { return };
    if let Some(ask) = app.import_ui.ask.take()
        && choice == 0
    {
        // Reaching the notice with unsaved edits means "Don't Save" was answered, unless edits came since.
        let was_dirty = app.session.dirty;
        if app.session.revision() == ask.revision {
            app.session.dirty = false;
        }
        if app.execute(ask.command, ask.params).is_err() {
            app.session.dirty = was_dirty;
        }
    }
}
