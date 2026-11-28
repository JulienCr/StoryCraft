//! The « Liens à vérifier » window (SC-005b): blocks whose identity an outside edit left in doubt and
//! that something in the project points at. The widget only reads the engine's review and sends
//! `project.confirmBlock`, so it can move into the inspector tab later.

use egui::{Align2, RichText, Ui, vec2};
use serde_json::{Value, json};

use crate::ScriptApp;
use crate::i18n::Language;

/// What the window remembers between frames.
#[derive(Default)]
pub struct State {
    open: bool,
    /// The session revision, the saved revision and the project the cached view was read at.
    seen: Option<(u64, Option<i64>, std::path::PathBuf)>,
    view: View,
}

#[derive(Default, Clone, Debug)]
struct View {
    pending: Vec<Pending>,
    dangling: Vec<Dangling>,
    others: usize,
    resolved: usize,
    links: usize,
    dangling_links: usize,
}

#[derive(Clone, Debug)]
struct Link {
    table: String,
    label: String,
    via_scene: bool,
}

#[derive(Clone, Debug)]
struct Pending {
    old: String,
    old_text: Option<String>,
    candidates: Vec<(String, String)>,
    links: Vec<Link>,
}

#[derive(Clone, Debug)]
struct Dangling {
    why: String,
    old_text: Option<String>,
    links: Vec<Link>,
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn links_of(v: &Value) -> Vec<Link> {
    let list = v.get("links").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    list.iter().map(|l| Link { table: text(l, "table"), label: text(l, "label"), via_scene: l["via"] == "scene" }).collect()
}

impl View {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn from_json(v: &Value) -> View {
        let list = |k: &str| v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default().to_vec();
        let count = |k: &str| v["counts"][k].as_u64().unwrap_or(0) as usize;
        View {
            pending: list("pending")
                .iter()
                .map(|p| Pending {
                    old: text(p, "old"),
                    old_text: p["oldText"].as_str().map(str::to_string),
                    candidates: p["candidates"].as_array().into_iter().flatten().map(|c| (text(c, "id"), text(c, "text"))).collect(),
                    links: links_of(p),
                })
                .collect(),
            dangling: list("dangling")
                .iter()
                .map(|d| Dangling { why: text(d, "why"), old_text: d["oldText"].as_str().map(str::to_string), links: links_of(d) })
                .collect(),
            others: count("others"),
            resolved: count("resolved"),
            links: count("links"),
            dangling_links: count("danglingLinks"),
        }
    }

    fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.dangling.is_empty() && self.others == 0 && self.resolved == 0
    }
}

/// Read the engine's review again when the script or the project changed.
#[cfg(not(target_arch = "wasm32"))]
fn refresh(app: &mut ScriptApp) {
    let key = app.session.project_root().map(|root| (app.session.revision(), app.session.project_revision(), root));
    if app.links_ui.seen == key {
        return;
    }
    app.links_ui.view = if key.is_some() { View::from_json(&app.session.identity_review()) } else { View::default() };
    app.links_ui.seen = key;
}

#[cfg(target_arch = "wasm32")]
fn refresh(_app: &mut ScriptApp) {}

/// After a project was opened: say how many links need checking, and show them.
pub fn after_open(app: &mut ScriptApp) {
    app.links_ui.seen = None;
    refresh(app);
    let n = app.links_ui.view.links;
    if n > 0 {
        app.links_ui.open = true;
        let lang = app.prefs.appearance.language;
        app.set_status(count_text(lang, n));
    }
}

fn count_text(lang: Language, n: usize) -> String {
    if n == 1 { lang.text("1 link to check").to_string() } else { lang.format("{n} links to check", &[("n", n.to_string())]) }
}

fn dangling_text(lang: Language, n: usize) -> String {
    if n == 1 { lang.text("1 link without a block").to_string() } else { lang.format("{n} links without a block", &[("n", n.to_string())]) }
}

fn short(text: &str) -> String {
    let mut out: String = text.chars().take(240).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

fn link_line(lang: Language, l: &Link) -> String {
    let kind = if l.table.starts_with("bible_") {
        lang.format("Bible entry: {label}", &[("label", l.label.clone())])
    } else {
        lang.format("Project data ({table}): {label}", &[("table", l.table.clone()), ("label", l.label.clone())])
    };
    if l.via_scene { format!("{kind}{}", lang.text(" · points at the scene")) } else { kind }
}

fn links_block(ui: &mut Ui, lang: Language, links: &[Link]) {
    ui.label(RichText::new(lang.text("Linked to it")).small().weak());
    for l in links {
        ui.label(link_line(lang, l));
    }
}

/// The content of the window; the caller sends the command it returns.
fn content(ui: &mut Ui, lang: Language, view: &View) -> Option<Value> {
    let mut command = None;
    ui.label(
        RichText::new(lang.text(
            "The script changed outside StoryCraft. Each block below could be one of several paragraphs, and something in your project points at it.",
        ))
        .small(),
    );
    for item in &view.pending {
        ui.separator();
        ui.label(RichText::new(lang.text("Earlier text")).small().weak());
        match &item.old_text {
            Some(t) => ui.label(short(t)),
            None => ui.label(RichText::new(lang.text("The earlier text is not available.")).italics()),
        };
        for (id, candidate) in &item.candidates {
            ui.add_space(4.0);
            ui.label(RichText::new(lang.text("Text now")).small().weak());
            ui.label(short(candidate));
            if ui.button(lang.text("Same block")).on_hover_text(lang.text("Keep the old identifier: the links follow this paragraph")).clicked() {
                command = Some(json!({"old": item.old, "same": true, "candidate": id}));
            }
        }
        ui.add_space(4.0);
        links_block(ui, lang, &item.links);
        if ui.button(lang.text("New block")).on_hover_text(lang.text("Give it a new identifier: the links are left without a block")).clicked() {
            command = Some(json!({"old": item.old, "same": false}));
        }
    }
    if view.pending.is_empty() {
        ui.label(lang.text("Nothing is waiting for your answer."));
    }
    if view.resolved > 0 {
        ui.label(RichText::new(lang.format("{n} confirmed", &[("n", view.resolved.to_string())])).small());
    }
    if view.others > 0 {
        ui.separator();
        let note = if view.others == 1 {
            lang.text("1 other block received a new identifier").to_string()
        } else {
            lang.format("{n} other blocks received a new identifier", &[("n", view.others.to_string())])
        };
        ui.label(note);
    }
    if !view.dangling.is_empty() {
        ui.separator();
        ui.label(RichText::new(lang.text("Links left without a block")).strong());
        for d in &view.dangling {
            let why = match d.why.as_str() {
                "deleted" => lang.text("Block deleted"),
                "unknown" => lang.text("Block not found"),
                "merged" => lang.text("Merged into another block"),
                _ => lang.text("Marked as a new block"),
            };
            ui.label(RichText::new(why).italics());
            if let Some(t) = &d.old_text {
                ui.label(short(t));
            }
            for l in &d.links {
                ui.label(link_line(lang, l));
            }
        }
    }
    command
}

/// Draw the window, or the small button that brings it back while answers are waiting.
pub fn window(app: &mut ScriptApp, ctx: &egui::Context) {
    refresh(app);
    if app.links_ui.view.is_empty() {
        app.links_ui.open = false;
        return;
    }
    let lang = app.prefs.appearance.language;
    let mut command = None;
    if app.links_ui.open {
        let view = app.links_ui.view.clone();
        let mut open = true;
        let corner = egui::pos2((ctx.content_rect().right() - 480.0).max(0.0), 96.0);
        egui::Window::new(lang.text("Links to check"))
            .id(egui::Id::new("links-to-check"))
            .open(&mut open)
            .default_width(460.0)
            .default_pos(corner)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| command = content(ui, lang, &view));
            });
        app.links_ui.open = open;
    } else if app.links_ui.view.links > 0 || app.links_ui.view.dangling_links > 0 {
        let view = &app.links_ui.view;
        let label = if view.links > 0 { count_text(lang, view.links) } else { dangling_text(lang, view.dangling_links) };
        let clicked = egui::Area::new(egui::Id::new("links-to-check-badge"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-12.0, -36.0))
            .show(ctx, |ui| ui.button(RichText::new(label).size(12.0)).clicked())
            .inner;
        app.links_ui.open = clicked;
    }
    if let Some(v) = command {
        app.run("project.confirmBlock", v);
    }
}
