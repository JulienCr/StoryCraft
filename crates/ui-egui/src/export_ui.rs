//! The export windows: one per format, with the options, the report of a dry run and the buttons.
//! Nothing is written until Export; Cancel and Escape write nothing, even over an existing file.

use std::path::{Path, PathBuf};

use egui::RichText;
use scriptcraft_engine::CmdError;
use serde_json::{Value, json};

use crate::production::{Facts, PrintForm};
use crate::{ScriptApp, report_text};

/// A format the export windows write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Pdf,
    Fdx,
    Fountain,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Fdx => "fdx",
            Format::Fountain => "fountain",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Format::Pdf => "file.exportPdf",
            Format::Fdx => "file.exportFdx",
            Format::Fountain => "file.exportFountain",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Format::Pdf => "Export PDF",
            Format::Fdx => "Export Final Draft (FDX)",
            Format::Fountain => "Export Fountain",
        }
    }

    fn of_command(id: &str) -> Option<Format> {
        match id {
            "ui.exportPdf" => Some(Format::Pdf),
            "ui.exportFdx" => Some(Format::Fdx),
            "ui.exportFountain" => Some(Format::Fountain),
            _ => None,
        }
    }
}

/// What a dry run of the export said.
struct Dry {
    params: Value,
    revision: u64,
    outcome: Result<Report, String>,
}

struct Report {
    json: Value,
    /// Every copy the export will keep of the file it overwrites.
    will_keep: Vec<String>,
    overwrites: bool,
}

/// An export window and what the author chose in it.
pub struct Window {
    format: Format,
    /// Where the file goes; `None` in the browser, which downloads it.
    path: Option<String>,
    form: PrintForm,
    text_notes: bool,
    include_board: bool,
    dry: Option<Dry>,
}

impl Window {
    /// The parameters of the export command for what is chosen, without the path.
    fn options(&self) -> Value {
        match self.format {
            Format::Pdf => self.form.params(),
            Format::Fdx => json!({"textNotes": self.text_notes}),
            Format::Fountain => json!({"includeBoard": self.include_board}),
        }
    }

    fn with_target(&self, dry_run: bool) -> (&'static str, Value) {
        let mut v = self.options();
        if dry_run {
            v["dryRun"] = json!(true);
        }
        match &self.path {
            Some(path) => {
                v["path"] = json!(path);
                (self.format.command(), v)
            }
            None => {
                v["format"] = json!(self.format.ext());
                ("document.export", v)
            }
        }
    }
}

/// The export windows' state.
#[cfg_attr(target_arch = "wasm32", derive(Default))]
pub struct State {
    pub window: Option<Window>,
    #[cfg(not(target_arch = "wasm32"))]
    opener: Box<dyn FnMut(&Path) -> Result<(), String>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for State {
    fn default() -> Self {
        State { window: None, opener: Box::new(open_folder) }
    }
}

impl State {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }

    /// Replace what "Show the project folder" does (tests must not start a file manager).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_opener(&mut self, opener: impl FnMut(&Path) -> Result<(), String> + 'static) {
        self.opener = Box::new(opener);
    }
}

/// The system's file manager on `path`: explorer, open or xdg-open.
#[cfg(not(target_arch = "wasm32"))]
fn open_folder(path: &Path) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(path).spawn().map_err(|e| format!("{program}: {e}"))?;
    // Explorer exits with status 1 on success, so the status is not read; waiting only reaps the child.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// `path` made absolute, so a leading `-` can never read as an option to the file manager.
pub fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir().map(|cwd| cwd.join(path)).unwrap_or_else(|_| path.to_path_buf())
}

/// Where the picker opens for `dir`: itself when it exists, else its parent. Never creates it.
pub fn picker_start(dir: &Path) -> Option<&Path> {
    if dir.is_dir() { Some(dir) } else { dir.parent().filter(|p| p.is_dir()) }
}

/// The folder and file name the picker starts with: `<project>/exports/<title>.<ext>` in a project.
pub fn default_target(app: &ScriptApp, ext: &str) -> (Option<PathBuf>, String) {
    let script = &app.session.script;
    let title = script.title.title.lines().next().unwrap_or("").trim();
    let clean =
        |s: &str| s.chars().map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '-' } else { c }).collect::<String>();
    match app.session.project_root() {
        Some(root) => {
            let stem = if title.is_empty() { root.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled").to_string() } else { clean(title) };
            (Some(root.join("exports")), format!("{stem}.{ext}"))
        }
        None => {
            let stem = app.session.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or("Untitled");
            (None, format!("{stem}.{ext}"))
        }
    }
}

/// `ui.exportPdf`, `ui.exportFdx`, `ui.exportFountain`: ask where (unless `path` is given or the
/// browser downloads), then open the window. Without dialogs (agents, tests) the export is written at once.
pub(crate) fn command(app: &mut ScriptApp, id: &str, path: Option<String>) -> Result<Value, CmdError> {
    let Some(format) = Format::of_command(id) else { return Err(CmdError::Unknown(id.to_string())) };
    let (dir, name) = default_target(app, format.ext());
    let path = match path {
        Some(p) => Some(p),
        None if app.host.is_some() => None,
        None => match app.pick_in(true, "Export", &[format.ext()], &name, dir.as_deref()) {
            Some(p) => Some(p),
            None => return Ok(json!({})),
        },
    };
    if !app.dialogs {
        return match path {
            Some(path) => app.execute(format.command(), json!({"path": path})),
            None => app.host_save_with(json!({"format": format.ext()})),
        };
    }
    let form = PrintForm::new(app);
    app.export_ui.window = Some(Window { format, path, form, text_notes: true, include_board: true, dry: None });
    Ok(json!({"pending": "export report"}))
}

/// Run the dry run again when the options or the script changed since the last one.
fn refresh(app: &mut ScriptApp, w: &mut Window) {
    let (command, params) = w.with_target(true);
    if w.dry.as_ref().is_some_and(|d| d.params == params && d.revision == app.session.revision()) {
        return;
    }
    let outcome = app.session.run(command, &params).map_err(|e| e.to_string()).map(|v| Report {
        will_keep: v["willKeep"].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(str::to_string)).collect()).unwrap_or_default(),
        overwrites: v["willOverwrite"] == true,
        json: v["report"].clone(),
    });
    w.dry = Some(Dry { params, revision: app.session.revision(), outcome });
}

/// The "Format" line: the paper and the profile the file is written with.
fn format_line(app: &mut ScriptApp) -> String {
    let lang = app.prefs.appearance.language;
    let paper = app.session.script.settings.page.paper.name().to_string();
    match app.session.script.settings.theatre {
        Some(style) => lang
            .format("Format: {paper}, French theatre, speech layout: {style}", &[("paper", paper), ("style", lang.text(style.name()).to_string())]),
        None => lang.format("Format: {paper}, film script", &[("paper", paper)]),
    }
}

/// Show the open export window, and act on its buttons.
pub fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(mut w) = app.export_ui.window.take() else { return };
    refresh(app, &mut w);
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    let facts = (w.format == Format::Pdf).then(|| Facts::of(app));
    let project = app.session.project_root().is_some();
    let line = format_line(app);
    let notes: usize = app.session.script.paras.iter().map(|p| p.notes.len()).sum();
    let reveal = cfg!(not(target_arch = "wasm32")) && project;
    let mut labels = vec![lang.text("Export").to_string()];
    if reveal {
        labels.push(lang.text("Show the project folder").to_string());
    }
    labels.push(lang.text("Cancel").to_string());
    let board = w.dry.as_ref().and_then(|d| d.outcome.as_ref().ok()).map_or(0, |r| {
        r.json["items"].as_array().into_iter().flatten().filter(|i| matches!(i["kind"].as_str(), Some("boardComment" | "boardDropped"))).count()
    });
    let chosen = crate::fountain_dialogs::ask_sized(
        &mut app.dialog_buttons,
        ctx,
        lang.text(w.format.title()),
        560.0,
        |ui| {
            ui.label(RichText::new(line).color(t.text_soft));
            match &w.path {
                Some(p) => ui.label(lang.format("File: {path}", &[("path", p.clone())])),
                None => ui.label(lang.text("The file is downloaded by your browser")),
            };
            ui.add_space(6.0);
            match (w.format, &facts) {
                (Format::Pdf, Some(facts)) => w.form.options_ui(ui, lang, facts),
                (Format::Fdx, _) => {
                    let label = lang.format("Carry the notes in the text ([[ ]]) as script notes: {n}", &[("n", notes.to_string())]);
                    ui.checkbox(&mut w.text_notes, label);
                }
                (Format::Fountain, _) if board > 0 => {
                    ui.checkbox(&mut w.include_board, lang.text("Include the private StoryCraft board comment (beats, bookmarks and beat links)"));
                }
                _ => {}
            }
            ui.separator();
            let Some(dry) = &w.dry else { return };
            match &dry.outcome {
                Ok(r) => {
                    egui::ScrollArea::vertical().max_height(360.0).auto_shrink([true, true]).show(ui, |ui| {
                        if report_text::lost(&r.json) == 0 && report_text::items(&r.json, "approximated").next().is_none() {
                            ui.label(RichText::new(lang.text("Nothing is lost in this export.")).strong());
                        }
                        report_text::show(ui, lang, &t, &r.json, project);
                        for kept in &r.will_keep {
                            ui.label(
                                lang.format("This overwrites a file. A copy of what it holds is kept in {path} first.", &[("path", kept.clone())]),
                            );
                        }
                        if r.overwrites && r.will_keep.is_empty() {
                            ui.label(lang.text("This replaces the file that is already there."));
                        }
                    });
                }
                Err(e) => {
                    ui.label(RichText::new(lang.status(e)).color(t.warn));
                }
            }
        },
        &labels,
    );
    match chosen {
        None if ctx.input(|i| i.key_pressed(egui::Key::Escape)) => {}
        None => app.export_ui.window = Some(w),
        Some(0) => confirm(app, w),
        Some(i) if reveal && i == 1 => {
            show_project_folder(app);
            app.export_ui.window = Some(w);
        }
        Some(_) => {}
    }
}

/// Write the export. A question the engine stops on (an external change, a Final Draft file) opens its own dialog.
fn confirm(app: &mut ScriptApp, w: Window) {
    let (command, params) = w.with_target(false);
    if w.path.is_some() {
        let _ = app.execute(command, params);
    } else {
        let _ = app.host_save_with(params);
    }
}

/// Open the project folder in the system's file manager (never on the web).
fn show_project_folder(app: &mut ScriptApp) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let lang = app.prefs.appearance.language;
        let Some(root) = app.session.project_root() else { return };
        match (app.export_ui.opener)(&absolute(&root)) {
            Ok(()) => app.set_status(lang.text("Opened the project folder")),
            Err(e) => app.set_status(lang.format("Could not open the project folder: {e}", &[("e", e)])),
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = app;
}
