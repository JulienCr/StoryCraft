//! The window that restores the project database from a copy in `backups/db/` (issue #170): the copies,
//! one sentence of scope, Cancel / Restore. File › Restore a Project Backup opens it, and so does the
//! dialog of a project whose database cannot be opened (there, no project is open yet).

use std::path::PathBuf;

use egui::RichText;
use serde_json::{Value, json};

use crate::ScriptApp;
use crate::i18n::Language;

/// A copy listed by `project.listBackups`.
#[derive(Clone, Debug)]
struct Row {
    path: String,
    kind: String,
    schema: Option<u32>,
    at: i64,
    size: u64,
    restorable: bool,
}

impl Row {
    fn from_json(v: &Value) -> Option<Row> {
        Some(Row {
            path: v["path"].as_str()?.to_string(),
            kind: v["kind"].as_str().unwrap_or("daily").to_string(),
            schema: v["schema"].as_u64().and_then(|n| u32::try_from(n).ok()),
            at: v["takenAt"].as_i64().unwrap_or(0),
            size: v["size"].as_u64().unwrap_or(0),
            restorable: v["restorable"].as_bool().unwrap_or(false),
        })
    }
}

struct Window {
    root: PathBuf,
    rows: Vec<Row>,
    picked: Option<usize>,
    /// Why the last attempt did not restore anything.
    error: Option<String>,
}

#[derive(Default)]
pub struct State {
    window: Option<Window>,
}

#[derive(Clone, Copy)]
enum Act {
    Restore,
    Cancel,
}

#[cfg(not(target_arch = "wasm32"))]
fn stamp(lang: Language, ms: i64) -> String {
    crate::annotation_ui::stamp(lang, ms)
}

#[cfg(target_arch = "wasm32")]
fn stamp(_: Language, ms: i64) -> String {
    ms.to_string()
}

fn kind_label(lang: Language, kind: &str) -> String {
    let key = match kind {
        "preMigration" => "Before a migration",
        "safetyCopy" => "Before a restore",
        _ => "Daily copy",
    };
    lang.text(key).to_string()
}

fn row_text(lang: Language, r: &Row) -> String {
    let schema = r.schema.map_or_else(|| "?".to_string(), |n| n.to_string());
    let line =
        [stamp(lang, r.at), kind_label(lang, &r.kind), lang.format("Schema {n}", &[("n", schema)]), crate::versions_ui::bytes_text(lang, r.size)];
    line.join("   ·   ")
}

/// `ui.restoreBackup`: list the copies of the open project.
pub(crate) fn open(app: &mut ScriptApp) {
    if let Some(root) = app.session.project_root() {
        open_for(app, root);
    }
}

/// List the copies of the project folder `root`, which may be one that cannot be opened.
pub(crate) fn open_for(app: &mut ScriptApp, root: PathBuf) {
    match app.session.run("project.listBackups", &json!({"root": root.display().to_string()})) {
        Ok(listed) => {
            let rows = listed["backups"].as_array().map(|a| a.iter().filter_map(Row::from_json).collect()).unwrap_or_default();
            app.restore_ui.window = Some(Window { root, rows, picked: None, error: None });
        }
        Err(e) => app.set_status(e.to_string()),
    }
}

fn body(ui: &mut egui::Ui, lang: Language, t: &crate::theme::Tokens, w: &mut Window, blocked: bool) {
    ui.label(lang.text("The script text is not changed; the bible, notes, scene sheets and history go back to the state of the backup. A copy of the current state is kept."));
    ui.label(
        RichText::new(lang.text("A restore is not an undo step: Ctrl+Z does not undo it. To go back, restore the copy of the current state."))
            .color(t.text_soft),
    );
    ui.add_space(6.0);
    if w.rows.is_empty() {
        ui.label(RichText::new(lang.text("No backup of the project database was found.")).color(t.text_soft));
    }
    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
        for (i, r) in w.rows.iter().enumerate() {
            let text = row_text(lang, r);
            let shown = if r.restorable { text } else { format!("{text}   ·   {}", lang.text("Newer than this version: cannot be restored")) };
            if ui.add_enabled(r.restorable, egui::Button::selectable(w.picked == Some(i), shown)).clicked() {
                w.picked = Some(i);
            }
        }
    });
    if blocked {
        ui.add_space(4.0);
        ui.label(RichText::new(lang.text("Save the project first: the restore reopens it, and unsaved changes would be lost.")).color(t.warn));
    }
    if let Some(e) = &w.error {
        ui.add_space(4.0);
        ui.label(RichText::new(e).color(t.warn));
    }
}

/// The restore window, drawn above the page.
pub(crate) fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some(mut w) = app.restore_ui.window.take() else { return };
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let blocked = app.session.has_project() && app.session.dirty;
    let can_restore = w.picked.is_some() && !blocked;
    let mut act = None;
    egui::Window::new(lang.text("Restore a Project Backup"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_max_width(540.0);
            body(ui, lang, &t, &mut w, blocked);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                for (label, enabled, what) in [(lang.text("Cancel"), true, Act::Cancel), (lang.text("Restore"), can_restore, Act::Restore)] {
                    let r = ui.add_enabled(enabled, egui::Button::new(label));
                    app.dialog_buttons.push((label.to_string(), r.rect));
                    if r.clicked() {
                        act = Some(what);
                    }
                }
            });
        });
    match act {
        None => app.restore_ui.window = Some(w),
        Some(Act::Cancel) => {}
        Some(Act::Restore) => {
            let Some(row) = w.picked.and_then(|i| w.rows.get(i)).cloned() else { return };
            match app.execute("project.restoreBackup", json!({"root": w.root.display().to_string(), "path": row.path})) {
                Ok(done) => {
                    crate::versions_ui::invalidate(app);
                    let mut status = lang.format("Project restored from the backup of {date}.", &[("date", stamp(lang, row.at))]);
                    if done["changedOutside"].as_bool().unwrap_or(false) {
                        status = format!(
                            "{status} {}",
                            lang.text("The script text changed since the backup; its blocks were matched to the current text, see Links to check.")
                        );
                    }
                    app.set_status(status);
                }
                Err(e) => {
                    w.error = Some(e.to_string());
                    app.restore_ui.window = Some(w);
                }
            }
        }
    }
}
