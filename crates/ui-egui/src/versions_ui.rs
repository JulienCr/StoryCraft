//! Script versions (SC-034b): a bottom panel that lists the kept texts of the project, and a view
//! that replaces the page while two texts are compared, grouped by scene. The window reads the
//! engine's `version.*` commands and keeps nothing of its own but the picks, the last report and
//! the restore waiting for an answer (SC-034c1).

use egui::{Color32, Frame, Margin, RichText, Sense, Stroke, Ui};
use serde_json::{Value, json};

use crate::ScriptApp;
use crate::i18n::Language;

/// One text a comparison can start from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The script in the window, saved or not.
    Draft,
    Version(i64),
    /// A saved revision no version holds.
    Revision(i64),
}

impl Pick {
    fn json(&self) -> Value {
        match self {
            Pick::Draft => json!("draft"),
            Pick::Version(id) => json!({"version": id}),
            Pick::Revision(n) => json!({"revision": n}),
        }
    }
}

/// A row of `version.list`.
#[derive(Clone, Debug)]
struct Row {
    pick: Pick,
    kind: String,
    label: Option<String>,
    size: u64,
    at: i64,
    revision: Option<i64>,
    kept: bool,
}

impl Row {
    fn from_json(v: &Value) -> Option<Row> {
        let revision = v["revision"].as_i64();
        let pick = match (v["id"].as_i64(), revision) {
            (Some(id), _) => Pick::Version(id),
            (None, Some(n)) => Pick::Revision(n),
            _ => return None,
        };
        Some(Row {
            pick,
            kind: v["kind"].as_str().unwrap_or("revision").to_string(),
            label: v["label"].as_str().map(str::to_string),
            size: v["size"].as_u64().unwrap_or(0),
            at: v["takenAt"].as_i64().unwrap_or(0),
            revision,
            kept: v["textKept"].as_bool().unwrap_or(false),
        })
    }
}

/// The project folder and the document in it: version ids mean nothing outside this pair.
type Identity = (std::path::PathBuf, String);

fn identity(app: &ScriptApp) -> Option<Identity> {
    Some((app.session.project_root()?, app.session.project_doc()?))
}

/// A restore waiting for the author's answer: the version and what the window calls it.
#[derive(Clone, Debug)]
struct Ask {
    id: i64,
    label: Option<String>,
    at: i64,
}

/// What the panel and the comparison remember between frames.
#[derive(Default)]
pub struct State {
    /// The bottom panel is shown.
    pub open: bool,
    rows: Vec<Row>,
    draft_dirty: bool,
    /// The saved revision, the unsaved flag and the refresh counter the rows were read at.
    seen: Option<(Option<Identity>, Option<i64>, bool, u32)>,
    /// A name typed while the save it needs was waiting on a dialog.
    keep_after_save: Option<(Identity, Option<String>)>,
    refresh: u32,
    picked: Vec<Pick>,
    /// The last comparison and the project it was made in.
    report: Option<(Identity, Value)>,
    /// The name being typed for a version about to be kept.
    naming: Option<String>,
    renaming: Option<(i64, String)>,
    /// Why the list could not be read.
    error: Option<String>,
    /// The restore the confirmation window is about, and the project it was asked in.
    restoring: Option<(Identity, Ask)>,
}

/// `ui.versions`: show or hide the panel.
pub(crate) fn toggle(app: &mut ScriptApp, on: Option<bool>) {
    app.versions_ui.open = on.unwrap_or(!app.versions_ui.open);
    app.versions_ui.seen = None;
}

/// Compare two texts and show the result in place of the page.
pub fn compare(app: &mut ScriptApp, a: &Pick, b: &Pick) -> Result<(), String> {
    let Some(root) = identity(app) else { return Err("no project is open".into()) };
    match app.session.run("version.compare", &json!({"a": a.json(), "b": b.json()})) {
        Ok(report) => {
            app.versions_ui.report = Some((root, report));
            Ok(())
        }
        Err(e) => {
            let message = e.to_string();
            app.set_status(message.clone());
            Err(message)
        }
    }
}

/// The comparison replaces the page.
pub fn showing(app: &ScriptApp) -> bool {
    app.versions_ui.report.as_ref().is_some_and(|(root, _)| identity(app).as_ref() == Some(root))
}

pub fn close_compare(app: &mut ScriptApp) {
    app.versions_ui.report = None;
}

fn refresh(app: &mut ScriptApp) {
    let key = (identity(app), app.session.project_revision(), app.session.dirty, app.versions_ui.refresh);
    if app.versions_ui.seen.as_ref() == Some(&key) {
        return;
    }
    // Version ids are local to one project: nothing picked or typed there means anything in another.
    if app.versions_ui.seen.as_ref().map(|k| &k.0) != Some(&key.0) {
        let state = &mut app.versions_ui;
        (state.picked, state.naming, state.renaming, state.keep_after_save, state.restoring) = (Vec::new(), None, None, None, None);
    }
    app.versions_ui.seen = Some(key);
    let listed = app.session.run("version.list", &json!({}));
    app.versions_ui.error = listed.as_ref().err().map(ToString::to_string);
    let rows = listed.ok().and_then(|l| l["versions"].as_array().map(|a| a.iter().filter_map(Row::from_json).collect())).unwrap_or_default();
    app.versions_ui.rows = rows;
    app.versions_ui.draft_dirty = app.session.dirty;
    let state = &mut app.versions_ui;
    let rows = &state.rows;
    state.picked.retain(|p| *p == Pick::Draft || rows.iter().any(|r| &r.pick == p && r.kept));
}

#[cfg(not(target_arch = "wasm32"))]
fn stamp(lang: Language, ms: i64) -> String {
    crate::annotation_ui::stamp(lang, ms)
}

/// The browser build has no project package, so no version to date.
#[cfg(target_arch = "wasm32")]
fn stamp(_: Language, ms: i64) -> String {
    ms.to_string()
}

fn kind_label(lang: Language, kind: &str) -> String {
    let key = match kind {
        "checkpoint" => "Saved version",
        "manual" => "Named version",
        "before_ai" => "Before AI",
        "before_restore" => "Before restore",
        "external" => "External edit",
        _ => "Saved revision",
    };
    lang.text(key).to_string()
}

fn size_text(lang: Language, bytes: u64) -> String {
    lang.format("{n} KB", &[("n", bytes.div_ceil(1024).to_string())])
}

/// What a side of a comparison is called: its name, else its date.
fn side_name(lang: Language, meta: &Value) -> String {
    let date = || stamp(lang, meta["takenAt"].as_i64().unwrap_or(0));
    match meta["kind"].as_str() {
        Some("draft") => lang.text("Current draft").to_string(),
        _ => match meta["label"].as_str() {
            Some(name) => name.to_string(),
            None if meta["id"].is_null() => lang.format("Revision {n}", &[("n", meta["revision"].as_i64().unwrap_or(0).to_string())]),
            None => lang.format("Version of {date}", &[("date", date())]),
        },
    }
}

/// The bottom panel: the versions of the project, newest first, and what to do with them.
pub fn panel(app: &mut ScriptApp, ui: &mut Ui) {
    resume(app);
    if !app.versions_ui.open {
        return;
    }
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    if app.session.project_root().is_none() {
        egui::Panel::bottom("versions")
            .frame(Frame::NONE.fill(t.panel).inner_margin(Margin::symmetric(12, 8)).stroke(Stroke::new(1.0, t.chrome_line)))
            .show(ui, |ui| {
                ui.label(RichText::new(lang.text("VERSIONS")).size(11.0).strong().color(t.text_soft));
                ui.label(RichText::new(lang.text("Versions are kept by an enriched project: File › Create Enriched Project…")).color(t.text_soft));
            });
        return;
    }
    refresh(app);
    egui::Panel::bottom("versions")
        .resizable(true)
        .default_size(190.0)
        .min_size(110.0)
        .frame(Frame::NONE.fill(t.panel).inner_margin(Margin { left: 12, right: 12, top: 6, bottom: 6 }).stroke(Stroke::new(1.0, t.chrome_line)))
        .show(ui, |ui| {
            let mut act: Option<Act> = None;
            ui.horizontal(|ui| {
                ui.label(RichText::new(lang.text("VERSIONS")).size(11.0).strong().color(t.text_soft));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").on_hover_text(lang.text("Hide the versions")).clicked() {
                        act = Some(Act::Hide);
                    }
                    actions(app, ui, &mut act);
                });
            });
            name_fields(app, ui, &mut act);
            list(app, ui, &mut act);
            if let Some(act) = act {
                run(app, act);
            }
        });
}

enum Act {
    Hide,
    Pick(Pick),
    Compare,
    StartNaming,
    Keep(Option<String>),
    StartRenaming(i64, String),
    Rename(i64, Option<String>),
    StopNaming,
    Restore(Ask),
}

fn actions(app: &mut ScriptApp, ui: &mut Ui, act: &mut Option<Act>) {
    let lang = app.prefs.appearance.language;
    let picks = app.versions_ui.picked.len();
    if ui.button(lang.text("Save a version…")).clicked() {
        *act = Some(Act::StartNaming);
    }
    let label = if picks >= 2 { "Compare the two" } else { "Compare with the current draft" };
    let enabled = picks >= 2 || (picks == 1 && app.versions_ui.picked.first() != Some(&Pick::Draft));
    if ui.add_enabled(enabled, egui::Button::new(lang.text(label))).clicked() {
        *act = Some(Act::Compare);
    }
}

fn name_fields(app: &mut ScriptApp, ui: &mut Ui, act: &mut Option<Act>) {
    let lang = app.prefs.appearance.language;
    if let Some(mut name) = app.versions_ui.naming.take() {
        let (keep, cancel) = field(ui, lang, &mut name, "Version name", "Save");
        if keep {
            *act = Some(Act::Keep(Some(name.trim().to_string()).filter(|n| !n.is_empty())));
        } else if cancel {
            *act = Some(Act::StopNaming);
        } else {
            app.versions_ui.naming = Some(name);
        }
    }
    if let Some((id, mut name)) = app.versions_ui.renaming.take() {
        let (keep, cancel) = field(ui, lang, &mut name, "Version name (empty to remove it)", "Rename");
        if keep {
            *act = Some(Act::Rename(id, Some(name.trim().to_string()).filter(|n| !n.is_empty())));
        } else if !cancel {
            app.versions_ui.renaming = Some((id, name));
        }
    }
}

/// A one-line name editor: `(confirmed, cancelled)`.
fn field(ui: &mut Ui, lang: Language, name: &mut String, hint: &str, ok: &str) -> (bool, bool) {
    let mut out = (false, false);
    ui.horizontal(|ui| {
        let edit = ui.add(egui::TextEdit::singleline(name).desired_width(280.0).hint_text(lang.text(hint)));
        if !edit.has_focus() && !edit.lost_focus() {
            edit.request_focus();
        }
        // The page is drawn after this panel and would take the same key press for a new line.
        let enter = edit.lost_focus() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let escape = (edit.has_focus() || edit.lost_focus()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        out = (ui.button(lang.text(ok)).clicked() || enter, ui.button(lang.text("Cancel")).clicked() || escape);
    });
    out
}

fn list(app: &mut ScriptApp, ui: &mut Ui, act: &mut Option<Act>) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let draft = Row { pick: Pick::Draft, kind: "draft".into(), label: None, size: 0, at: 0, revision: None, kept: true };
        let rows: Vec<Row> = std::iter::once(draft).chain(app.versions_ui.rows.iter().cloned()).collect();
        for (i, row) in rows.iter().enumerate() {
            let picked = app.versions_ui.picked.contains(&row.pick);
            let fill = if picked { t.accent_fill.gamma_multiply(if t.dark { 0.35 } else { 0.16 }) } else { Color32::TRANSPARENT };
            let ink = if row.kept { t.text } else { t.text_soft };
            // The row senses the click before its content is laid out, so the buttons inside it stay on top;
            // its labels are not selectable, or they would take the click.
            let row_ui = egui::UiBuilder::new().id_salt(("version-row", i)).sense(Sense::click());
            let click = ui
                .scope_builder(row_ui, |ui| {
                    ui.style_mut().interaction.selectable_labels = false;
                    Frame::NONE.fill(fill).corner_radius(4.0).inner_margin(Margin::symmetric(6, 3)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if row.pick == Pick::Draft {
                                ui.label(RichText::new(lang.text("Current draft")).strong().color(ink));
                                if app.versions_ui.draft_dirty {
                                    ui.label(RichText::new(lang.text("Unsaved changes")).size(11.5).color(t.warn));
                                }
                                return;
                            }
                            ui.label(RichText::new(kind_label(lang, &row.kind)).size(11.0).color(if row.kind == "manual" {
                                t.accent
                            } else {
                                t.text_soft
                            }));
                            if let Some(name) = &row.label {
                                ui.label(RichText::new(name).strong().color(ink));
                            }
                            ui.label(RichText::new(stamp(lang, row.at)).color(if row.label.is_some() { t.text_soft } else { ink }));
                            if !row.kept {
                                ui.label(RichText::new(lang.text("Text not kept")).italics().size(11.5).color(t.text_soft));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if let (Pick::Version(id), true) = (&row.pick, row.kept)
                                    && ui.small_button(lang.text("Restore this version")).clicked()
                                {
                                    *act = Some(Act::Restore(Ask { id: *id, label: row.label.clone(), at: row.at }));
                                }
                                let numbered = row.revision.filter(|_| row.kind != "revision");
                                let rev = numbered.map(|n| lang.format("Revision {n}", &[("n", n.to_string())])).unwrap_or_default();
                                ui.label(RichText::new(format!("{rev}  {}", size_text(lang, row.size))).size(11.0).color(t.text_soft));
                            });
                        });
                    });
                })
                .response;
            if click.clicked() && row.kept {
                *act = Some(Act::Pick(row.pick.clone()));
            }
            if let Pick::Version(id) = row.pick {
                click.context_menu(|ui| {
                    if ui.button(lang.text("Rename…")).clicked() {
                        *act = Some(Act::StartRenaming(id, row.label.clone().unwrap_or_default()));
                        ui.close();
                    }
                });
            }
        }
        if let Some(why) = &app.versions_ui.error {
            ui.label(RichText::new(why).color(t.warn));
        } else if app.versions_ui.rows.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(lang.text("No version yet")).strong().color(t.text_soft));
            ui.label(RichText::new(lang.text("A version is kept at every save.")).size(11.5).color(t.text_soft));
        }
    });
}

fn run(app: &mut ScriptApp, act: Act) {
    match act {
        Act::Hide => toggle(app, Some(false)),
        Act::StopNaming => app.versions_ui.naming = None,
        Act::StartNaming => app.versions_ui.naming = Some(String::new()),
        Act::StartRenaming(id, name) => app.versions_ui.renaming = Some((id, name)),
        Act::Pick(p) => {
            let picked = &mut app.versions_ui.picked;
            if let Some(at) = picked.iter().position(|x| *x == p) {
                picked.remove(at);
            } else {
                picked.push(p);
                if picked.len() > 2 {
                    picked.remove(0);
                }
            }
        }
        Act::Compare => {
            let picked = app.versions_ui.picked.clone();
            let (a, b) = match picked.as_slice() {
                [only] => (only.clone(), Pick::Draft),
                [first, second, ..] => (first.clone(), second.clone()),
                [] => return,
            };
            let _ = compare(app, &a, &b);
        }
        Act::Keep(name) => {
            app.versions_ui.naming = None;
            // A draft with unsaved changes goes through the ordinary save first, which asks its own questions.
            if app.session.dirty && app.execute("file.save", json!({})).is_err() {
                app.versions_ui.keep_after_save = identity(app).filter(|_| app.fountain.waiting.is_some()).map(|id| (id, name));
                return;
            }
            keep(app, name);
        }
        Act::Restore(ask) => ask_restore(app, ask),
        Act::Rename(id, name) => {
            app.versions_ui.renaming = None;
            let _ = app.execute("version.label", json!({"version": id, "label": name}));
            app.versions_ui.refresh += 1;
        }
    }
}

fn keep(app: &mut ScriptApp, name: Option<String>) {
    let lang = app.prefs.appearance.language;
    if let Ok(made) = app.execute("version.save", json!({"label": name})) {
        let shown = made["version"]["label"].as_str().map(str::to_string).unwrap_or_else(|| lang.text("Named version").to_string());
        app.set_status(lang.format("Version kept: {name}", &[("name", shown)]));
    }
    app.versions_ui.refresh += 1;
}

/// Once the dialog a save was waiting on is answered: keep the name if that draft got saved, drop it if not.
pub(crate) fn resume(app: &mut ScriptApp) {
    if app.versions_ui.keep_after_save.is_none() || app.fountain.waiting.is_some() {
        return;
    }
    let Some((at, name)) = app.versions_ui.keep_after_save.take() else { return };
    if !app.session.dirty && identity(app).as_ref() == Some(&at) {
        keep(app, name);
    }
}

/// The comparison, in place of the page: scenes with differences first collapsed, with counts.
pub fn view(app: &mut ScriptApp, ui: &mut Ui) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    for pane in 0..2 {
        ui.memory_mut(|mem| mem.surrender_focus(crate::canvas::canvas_id_for(pane)));
    }
    let Some((_, report)) = app.versions_ui.report.clone() else { return };
    let (older, newer) = (side_name(lang, &report["older"]), side_name(lang, &report["newer"]));
    let to_draft = report["newer"]["kind"] == "draft";
    let mut go: Option<usize> = None;
    let mut close = false;
    let mut restore: Option<Ask> = None;
    let sides: Vec<Ask> = ["older", "newer"]
        .iter()
        .filter_map(|k| {
            Some(Ask { id: report[k]["id"].as_i64()?, label: report[k]["label"].as_str().map(str::to_string), at: report[k]["takenAt"].as_i64()? })
        })
        .collect();
    Frame::NONE.inner_margin(Margin::symmetric(24, 14)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(lang.format("{older} → {newer}", &[("older", older), ("newer", newer)])).size(16.0).strong().color(t.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(lang.text("Close the comparison")).clicked() {
                    close = true;
                }
                for ask in sides.iter().rev() {
                    let text = match sides.len() {
                        1 => lang.text("Restore this version").to_string(),
                        _ => lang.format("Restore {name}", &[("name", ask_name(lang, ask))]),
                    };
                    if ui.button(text).clicked() {
                        restore = Some(ask.clone());
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            for (key, name) in [("changed", "Changed"), ("added", "Added"), ("removed", "Removed"), ("moved", "Moved")] {
                let n = report[key].as_u64().unwrap_or(0);
                if n > 0 {
                    ui.label(RichText::new(format!("{} {n}", lang.text(name))).color(kind_color(key)));
                }
            }
        });
        ui.add_space(6.0);
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| body(ui, lang, &t, &report, to_draft, &mut go));
    });
    if close {
        close_compare(app);
    }
    if let Some(ask) = restore {
        ask_restore(app, ask);
    }
    if let Some(para) = go {
        close_compare(app);
        app.run("caret.set", json!({"para": para, "off": 0}));
    }
}

fn kind_color(kind: &str) -> Color32 {
    match kind {
        "added" => Color32::from_rgb(0x1f, 0x8a, 0x3b),
        "removed" => Color32::from_rgb(0xc0, 0x30, 0x30),
        "moved" => Color32::from_rgb(0x7a, 0x4c, 0xd0),
        _ => Color32::from_rgb(0xc9, 0x6a, 0x12),
    }
}

fn body(ui: &mut Ui, lang: Language, t: &crate::theme::Tokens, report: &Value, to_draft: bool, go: &mut Option<usize>) {
    let diffs = report["diffs"].as_array().map(Vec::as_slice).unwrap_or_default();
    if report["coarse"] == true {
        ui.add_space(12.0);
        ui.label(RichText::new(lang.text("These two texts are too different to be compared line by line.")).strong().color(t.warn));
        ui.label(RichText::new(lang.text("Compare each of them with a version closer in time instead.")).color(t.text_soft));
        let (a, b) = (report["older"]["paragraphs"].as_u64().unwrap_or(0), report["newer"]["paragraphs"].as_u64().unwrap_or(0));
        ui.label(RichText::new(lang.format("{a} paragraphs against {b}", &[("a", a.to_string()), ("b", b.to_string())])).color(t.text_soft));
        return;
    }
    if diffs.is_empty() {
        ui.add_space(12.0);
        ui.label(RichText::new(lang.text("The two texts are the same.")).italics().color(t.text_soft));
        return;
    }
    for group in report["scenes"].as_array().map(Vec::as_slice).unwrap_or_default() {
        let (first, count) = (group["first"].as_u64().unwrap_or(0) as usize, group["count"].as_u64().unwrap_or(0) as usize);
        let name = match group["scene"].as_str() {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => lang.text("(before the first scene)").to_string(),
        };
        let title = format!("{name}   ·   {}", lang.count(count, "{n} change", "{n} changes"));
        egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(("version-scene", first)).default_open(false).show(ui, |ui| {
            for d in diffs.iter().skip(first).take(count) {
                diff(ui, lang, t, d, to_draft, go);
            }
        });
    }
    let unchanged = report["unchangedScenes"].as_u64().unwrap_or(0) as usize;
    if unchanged > 0 {
        ui.add_space(8.0);
        ui.label(RichText::new(lang.count(unchanged, "{n} unchanged scene", "{n} unchanged scenes")).color(t.text_soft));
    }
}

fn diff(ui: &mut Ui, lang: Language, t: &crate::theme::Tokens, d: &Value, to_draft: bool, go: &mut Option<usize>) {
    let kind = d["kind"].as_str().unwrap_or("changed");
    let color = kind_color(kind);
    let name = match kind {
        "added" => "Added",
        "removed" => "Removed",
        "moved" => "Moved",
        _ => "Changed",
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(lang.text(name).to_uppercase()).size(10.5).strong().color(color));
        if let Ok(element) = serde_json::from_value::<scriptcraft_doc::Element>(d["element"].clone()) {
            ui.label(RichText::new(lang.text(element.name())).size(10.5).color(t.text_soft));
        }
    });
    let resp = match d["pieces"].as_array().filter(|p| !p.is_empty()) {
        Some(pieces) => {
            let mut job = crate::drafts::pieces_job(pieces, t.text);
            job.wrap.max_width = ui.available_width();
            ui.add(egui::Label::new(job).sense(Sense::click()))
        }
        None => {
            let mut text = RichText::new(d["text"].as_str().unwrap_or("")).monospace();
            if kind == "removed" {
                text = text.strikethrough().color(color);
            } else if kind == "added" {
                text = text.underline().color(color);
            }
            ui.add(egui::Label::new(text).wrap().sense(Sense::click()))
        }
    };
    if to_draft
        && let Some(para) = d["new"].as_u64()
        && resp.on_hover_text(lang.text("Go to this paragraph")).clicked()
    {
        *go = Some(para as usize);
    }
    ui.add_space(5.0);
}

/// What the confirmation and the buttons call a version: its name, else its date.
fn ask_name(lang: Language, ask: &Ask) -> String {
    ask.label.clone().unwrap_or_else(|| lang.format("Version of {date}", &[("date", stamp(lang, ask.at))]))
}

fn ask_restore(app: &mut ScriptApp, ask: Ask) {
    app.versions_ui.restoring = identity(app).map(|root| (root, ask));
}

/// The confirmation window of a restore, drawn above the page and the panel.
pub(crate) fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
    let Some((root, ask)) = app.versions_ui.restoring.take() else { return };
    if identity(app).as_ref() != Some(&root) {
        return;
    }
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let labels = [lang.text("Restore").to_string(), lang.text("Cancel").to_string()];
    let chosen = crate::fountain_dialogs::ask(
        &mut app.dialog_buttons,
        ctx,
        lang.text("Restore this version?"),
        |ui| {
            ui.label(RichText::new(format!("{}   ·   {}", ask_name(lang, &ask), stamp(lang, ask.at))).strong());
            ui.add_space(4.0);
            ui.label(lang.text("Only the text is restored; notes, scene sheets and the bible do not change."));
            ui.label(
                RichText::new(lang.text("The current draft is kept first as a version (Before restore), and Ctrl+Z undoes the restore."))
                    .color(t.text_soft),
            );
        },
        &labels,
    );
    match chosen {
        Some(0) => {
            if app.execute("version.restore", json!({"versionId": ask.id})).is_ok() {
                close_compare(app);
                app.versions_ui.refresh += 1;
                app.set_status(lang.format("Version of {date} restored. Ctrl+Z to undo.", &[("date", stamp(lang, ask.at))]));
            }
        }
        Some(_) => {}
        None => app.versions_ui.restoring = Some((root, ask)),
    }
}
