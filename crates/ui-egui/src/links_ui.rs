//! The « Liens à vérifier » panel (SC-005b): blocks whose identity an outside edit left in doubt and
//! that something in the project points at. It lives in the Notes tab of the Inspector; the widget
//! reads the engine's review and sends `project.confirmBlock`, or the repair of a project note
//! (SC-015b). The notes whose quoted words changed in a block that is still there come last, as « Passages modifiés ».

use egui::{RichText, Ui};
use serde_json::{Value, json};

use crate::ScriptApp;
use crate::annotation_ui::{self, Repair, RepairCtx};
use crate::i18n::Language;

/// The table of the project notes in a link of the review.
const NOTE_TABLE: &str = "annotation";

/// What the panel remembers between frames.
#[derive(Default)]
pub struct State {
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

    /// The review is read at open and at each save; a note repaired since then no longer dangles. Its
    /// link goes, and the card with it when that was its only link.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn without_repaired_notes(&mut self, keeps: &dyn Fn(&str) -> bool) {
        let mut gone = std::collections::HashSet::new();
        for d in &mut self.dangling {
            d.links.retain(|l| {
                let keep = l.table != NOTE_TABLE || keeps(&l.label);
                if !keep {
                    gone.insert(l.label.clone());
                }
                keep
            });
        }
        if !gone.is_empty() {
            self.dangling.retain(|d| !d.links.is_empty());
            self.dangling_links = self.dangling_links.saturating_sub(gone.len());
        }
    }
}

/// Read the engine's review again when the script or the project changed.
#[cfg(not(target_arch = "wasm32"))]
fn refresh(app: &mut ScriptApp) {
    let key = app.session.project_root().map(|root| (app.session.revision(), app.session.project_revision(), root));
    if app.links_ui.seen == key {
        return;
    }
    let mut view = if key.is_some() { View::from_json(&app.session.identity_review()) } else { View::default() };
    annotation_ui::refresh_cache(app);
    view.without_repaired_notes(&|id| annotation_ui::keeps_dangling(app, id));
    app.links_ui.view = view;
    app.links_ui.seen = key;
}

#[cfg(target_arch = "wasm32")]
fn refresh(_app: &mut ScriptApp) {}

/// Per frame: read the review again when the script or the project changed.
pub fn tick(app: &mut ScriptApp) {
    refresh(app);
}

/// Links waiting for an answer.
pub fn pending(app: &ScriptApp) -> usize {
    app.links_ui.view.links
}

/// The top bar pill: its text and count, for links to check, else links left without a block; `None` when there is neither.
pub fn badge(app: &ScriptApp) -> Option<(String, usize)> {
    let (lang, view) = (app.prefs.appearance.language, &app.links_ui.view);
    if view.links > 0 {
        Some((count_text(lang, view.links), view.links))
    } else if view.dangling_links > 0 {
        Some((dangling_text(lang, view.dangling_links), view.dangling_links))
    } else {
        None
    }
}

/// Open the Inspector on its Notes tab, where the review is.
pub fn reveal(app: &mut ScriptApp) {
    app.inspector = true;
    app.inspector_tab = crate::shell::INSPECTOR_NOTES;
}

/// After a project was opened: say how many links need checking, and show them.
pub fn after_open(app: &mut ScriptApp) {
    app.links_ui.seen = None;
    refresh(app);
    let n = app.links_ui.view.links;
    if n > 0 {
        reveal(app);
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

/// A link in words. The review the engine returns names a note by its id (agents can read it); the
/// author's own screen shows the first words of the note instead.
fn link_line(lang: Language, l: &Link, ctx: &RepairCtx) -> String {
    let kind = if l.table.starts_with("bible_") {
        lang.format("Bible entry: {label}", &[("label", l.label.clone())])
    } else if l.table == NOTE_TABLE {
        let label = ctx.titles.get(&l.label).cloned().unwrap_or_else(|| l.label.clone());
        lang.format("Note: {label}", &[("label", label)])
    } else {
        lang.format("Project data ({table}): {label}", &[("table", l.table.clone()), ("label", l.label.clone())])
    };
    if l.via_scene { format!("{kind}{}", lang.text(" · points at the scene")) } else { kind }
}

fn links_block(ui: &mut Ui, lang: Language, ctx: &RepairCtx, links: &[Link]) {
    ui.label(RichText::new(lang.text("Linked to it")).size(11.0).weak());
    for l in links {
        ui.label(link_line(lang, l, ctx));
    }
}

/// What a click on the panel asks for.
enum Action {
    Confirm(Value),
    Repair(Repair),
}

/// One block of the review, framed as a card.
fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let t = crate::theme::Tokens::get(ui.visuals().dark_mode);
    egui::Frame::NONE
        .fill(t.card)
        .stroke(egui::Stroke::new(1.0, t.chrome_line))
        .corner_radius(crate::theme::RADIUS)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// The review's content; the caller sends the command it returns.
fn content(ui: &mut Ui, lang: Language, view: &View, ctx: &RepairCtx) -> Option<Action> {
    let mut command = None;
    // Links left without a block need no such preamble: the author may have deleted the block in this very session.
    let only_dangling = view.pending.is_empty() && !view.dangling.is_empty();
    if !only_dangling {
        ui.label(
            RichText::new(lang.text(
                "The script changed outside StoryCraft. Each block below could be one of several paragraphs, and something in your project points at it.",
            ))
            .size(11.5),
        );
    }
    for item in &view.pending {
        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(RichText::new(lang.text("Earlier text")).size(11.0).weak());
            match &item.old_text {
                Some(t) => ui.label(short(t)),
                None => ui.label(RichText::new(lang.text("The earlier text is not available.")).italics()),
            };
            for (id, candidate) in &item.candidates {
                ui.add_space(4.0);
                ui.label(RichText::new(lang.text("Text now")).size(11.0).weak());
                ui.label(short(candidate));
                if ui.button(lang.text("Same block")).on_hover_text(lang.text("Keep the old identifier: the links follow this paragraph")).clicked() {
                    command = Some(Action::Confirm(json!({"old": item.old, "same": true, "candidate": id})));
                }
            }
            ui.add_space(4.0);
            links_block(ui, lang, ctx, &item.links);
            if ui.button(lang.text("New block")).on_hover_text(lang.text("Give it a new identifier: the links are left without a block")).clicked() {
                command = Some(Action::Confirm(json!({"old": item.old, "same": false})));
            }
        });
    }
    if view.pending.is_empty() && !only_dangling {
        ui.label(lang.text("Nothing is waiting for your answer."));
    }
    if view.resolved > 0 {
        ui.label(RichText::new(lang.format("{n} confirmed", &[("n", view.resolved.to_string())])).size(11.5));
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
            ui.add_space(6.0);
            card(ui, |ui| {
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
                    ui.label(link_line(lang, l, ctx));
                    if l.table == NOTE_TABLE
                        && let Some(r) = annotation_ui::repair_row(ui, lang, ctx, &l.label, true)
                    {
                        command = Some(Action::Repair(r));
                    }
                }
            });
        }
    }
    command
}

/// « Passages modifiés »: the notes whose block is still there but whose quoted words are not.
fn lost_passages(ui: &mut Ui, lang: Language, lost: &[annotation_ui::Brief], ctx: &RepairCtx) -> Option<Action> {
    let mut command = None;
    ui.label(RichText::new(lang.text("Changed passages")).strong());
    ui.label(RichText::new(lang.text("The words these notes were on changed. The notes are still on their blocks.")).size(11.5));
    for b in lost {
        ui.add_space(6.0);
        card(ui, |ui| {
            if ui.link(short(&b.text)).on_hover_text(lang.text("Go to the block and open the note")).clicked() {
                command = Some(Action::Repair(Repair::Open(b.id.clone())));
            }
            if let Some(q) = &b.quote {
                ui.label(RichText::new(lang.format("Earlier words: “{quote}”", &[("quote", short(q))])).italics().size(11.5).weak());
            }
            ui.add_space(4.0);
            if let Some(r) = annotation_ui::repair_row(ui, lang, ctx, &b.id, true) {
                command = Some(Action::Repair(r));
            }
        });
    }
    command
}

/// Draw the review in the Inspector's Notes tab. Returns `false`, drawing nothing, when there is none.
pub fn tab(app: &mut ScriptApp, ui: &mut Ui) -> bool {
    let lost = annotation_ui::lost_passages(app);
    if app.links_ui.view.is_empty() && lost.is_empty() {
        return false;
    }
    let lang = app.prefs.appearance.language;
    let view = app.links_ui.view.clone();
    annotation_ui::ensure_places(app);
    let ctx = annotation_ui::repair_ctx(app);
    let mut action = None;
    if !view.is_empty() {
        ui.label(RichText::new(lang.text("Links to check")).strong());
        ui.add_space(2.0);
        action = content(ui, lang, &view, &ctx);
    }
    if !lost.is_empty() {
        if !view.is_empty() {
            ui.separator();
        }
        action = lost_passages(ui, lang, &lost, &ctx).or(action);
    }
    match action {
        Some(Action::Confirm(v)) => app.run("project.confirmBlock", v),
        Some(Action::Repair(r)) => annotation_ui::apply(app, r),
        None => {}
    }
    true
}
