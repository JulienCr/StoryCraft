//! The Plan board (mock-up A-03): the scenes as cards under the act or sequence they belong to,
//! the selected scene outlined as in the Navigator, a grip to drag a card, and the scene status.
//!
//! A drop is one `outline.move` guarded by the scene id, expressed as a gap in the outline: a drop
//! on an act header puts the scene first in that act. The rectangles drawn are published in egui
//! temp data (`board-cards`, `board-grips`, `board-headers`, `board-current`) for tests and demos.

use std::sync::Arc;

use egui::{
    Align2, Button, Color32, ComboBox, FontId, Galley, Id, Key, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2,
};
use scriptcraft_doc::{CardColor, OutlineItem, Scene, StructurePoint};
use serde_json::{Value, json};

use crate::ScriptApp;
use crate::chrome::elide;
use crate::focus::{self, Reveal};
use crate::i18n::Language;
use crate::theme::Tokens;

const CARD_W: f32 = 270.0;
const MIN_CARD_W: f32 = 200.0;
const CARD_H: f32 = 206.0;
const MARGIN: f32 = 18.0;
const GAP: f32 = 18.0;
const HEADER_H: f32 = 28.0;

/// The writing states of a scene as the scene sheet stores them, with their English labels.
pub const STATUSES: [(&str, &str); 4] = [("idea", "Idea"), ("in_progress", "In progress"), ("written", "Written"), ("to_rewrite", "To rewrite")];

/// The label of a stored status; a value this version does not know is shown as it is.
pub fn status_label(lang: Language, id: &str) -> String {
    STATUSES.iter().find(|(known, _)| *known == id).map_or_else(|| id.to_string(), |(_, label)| lang.text(label).to_string())
}

fn status_tint(t: &Tokens, id: &str) -> Color32 {
    match id {
        "in_progress" => t.accent,
        "written" => t.card_band[1],
        "to_rewrite" => t.card_band[2],
        _ => t.text_soft,
    }
}

pub fn card_rgb(c: CardColor) -> Color32 {
    let [r, g, b] = c.rgb();
    Color32::from_rgb(r, g, b)
}

/// What narrows the board. A narrowed board draws only the cards that match and does not rearrange.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// Words that must all be found in the number, heading, summary, tags or cue names.
    pub text: String,
    /// `None` keeps every colour, `Some(None)` the scenes that have none.
    pub color: Option<Option<CardColor>>,
    /// The same for the status; only offered, and only applied, with a project.
    pub status: Option<Option<String>>,
}

impl Filter {
    pub fn is_active(&self) -> bool {
        !self.text.trim().is_empty() || self.color.is_some() || self.status.is_some()
    }
}

/// A chip of the Inspector and the board: a rounded label that is never cut inside.
pub fn chip(t: &Tokens, text: &str) -> Button<'static> {
    Button::new(RichText::new(text.to_string()).size(12.0)).fill(t.accent.gamma_multiply(if t.dark { 0.25 } else { 0.12 })).corner_radius(10.0)
}

/// A row of chips that wraps between chips, never inside one: a chip too wide for what is left of
/// the line goes to the next line whole.
pub fn chip_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_wrapped(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        add(ui)
    })
    .inner
}

/// The swatches and a "No colour" button. Returns the choice made: `Some(None)` for no colour.
pub fn colour_picker(ui: &mut Ui, lang: Language, color: Option<CardColor>) -> Option<Option<CardColor>> {
    let mut choice = None;
    ui.horizontal(|ui| {
        for c in CardColor::ALL {
            let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            ui.painter().circle_filled(r.center(), 8.0, card_rgb(c));
            if color == Some(c) {
                ui.painter().circle_stroke(r.center(), 9.5, Stroke::new(1.5, ui.visuals().text_color()));
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, c.id()));
            if resp.on_hover_text(c.id()).clicked() {
                choice = Some(Some(c));
            }
        }
    });
    if ui.button(lang.text("No colour")).clicked() {
        choice = Some(None);
    }
    choice
}

/// One act, sequence or section of the outline, or the scenes before the first one.
struct Group {
    header: Option<Header>,
    cards: Vec<Slot>,
}

#[derive(Clone, Copy)]
struct Header {
    /// Index among the structure points.
    point: usize,
    /// Position in the outline, as `outline.move` counts.
    position: usize,
}

#[derive(Clone, Copy)]
struct Slot {
    scene: usize,
    position: usize,
}

/// The outline cut at its headers. `keep` says which scenes are drawn; when `narrowed`, a header
/// with no scene left is dropped too.
fn groups(outline: &[OutlineItem], narrowed: bool, keep: impl Fn(usize) -> bool) -> Vec<Group> {
    let mut out = vec![Group { header: None, cards: Vec::new() }];
    for (position, item) in outline.iter().enumerate() {
        match *item {
            OutlineItem::Point(point) => out.push(Group { header: Some(Header { point, position }), cards: Vec::new() }),
            OutlineItem::Scene(scene) if keep(scene) => {
                if let Some(group) = out.last_mut() {
                    group.cards.push(Slot { scene, position });
                }
            }
            OutlineItem::Scene(_) => {}
        }
    }
    out.retain(|g| !g.cards.is_empty() || (g.header.is_some() && !narrowed));
    out
}

/// The card being dragged, kept in egui temp data until the pointer is released.
#[derive(Clone)]
struct CardDrag {
    scene: String,
    /// Outline position the drag started from; the engine checks `scene` is still there.
    from: usize,
    label: String,
    cancelled: bool,
}

/// Keyed by the pane, so two boards in a split never consume each other's drag.
fn drag_id(pane: Id) -> Id {
    Id::new("board-drag").with(pane)
}

/// Where the pointer would put the card.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Landing {
    /// The outline gap: before the item at this position.
    gap: usize,
    mark: Mark,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mark {
    /// Before or after the card of `scene`, with the insertion bar at `x`.
    Beside { scene: usize, after: bool, x: f32, top: f32, bottom: f32 },
    /// First in the group whose header is at outline position `position`.
    Header { position: usize, row: Rect },
}

/// The landing under `pointer`: a header makes the scene first in its group; on a row of cards,
/// the gap before the first card whose middle is right of the pointer, else after the last.
fn landing(pointer: Pos2, cards: &[(usize, usize, Rect)], headers: &[(usize, Rect)]) -> Option<Landing> {
    if let Some((position, row)) = headers.iter().find(|(_, r)| r.contains(pointer)) {
        return Some(Landing { gap: position + 1, mark: Mark::Header { position: *position, row: *row } });
    }
    let band = |r: &Rect| pointer.y >= r.top() - GAP / 2.0 && pointer.y <= r.bottom() + GAP / 2.0;
    let row: Vec<&(usize, usize, Rect)> = cards.iter().filter(|(_, _, r)| band(r)).collect();
    for (scene, position, r) in &row {
        if pointer.x < r.center().x {
            return Some(Landing {
                gap: *position,
                mark: Mark::Beside { scene: *scene, after: false, x: r.left() - GAP / 2.0, top: r.top(), bottom: r.bottom() },
            });
        }
    }
    let (scene, position, r) = **row.last()?;
    Some(Landing { gap: position + 1, mark: Mark::Beside { scene, after: true, x: r.right() + GAP / 2.0, top: r.top(), bottom: r.bottom() } })
}

/// How many of chips of the given `widths` fit in `room`, counting the "+N" chip (`more`, its width
/// for N hidden chips) that stands for the rest.
fn chips_that_fit(widths: &[f32], room: f32, gap: f32, more: impl Fn(usize) -> f32) -> usize {
    let used = |k: usize| widths[..k].iter().sum::<f32>() + gap * k.saturating_sub(1) as f32;
    let total = widths.len();
    if used(total) <= room {
        return total;
    }
    (0..total).rev().find(|&k| used(k) + if k > 0 { gap } else { 0.0 } + more(total - k) <= room).unwrap_or(0)
}

/// `text` cut with an ellipsis until it is no wider than `max_w`.
fn fitted(p: &Painter, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut n = text.chars().count();
    loop {
        let shown = if n == text.chars().count() { text.to_string() } else { elide(text, n) };
        let g = p.layout_no_wrap(shown, font.clone(), color);
        if g.size().x <= max_w || n <= 4 {
            return g;
        }
        n = (((n as f32) * max_w / g.size().x) as usize).clamp(4, n - 1);
    }
}

/// What a frame of the board asks the window to do once the cards are drawn.
#[derive(Default)]
struct Out {
    select: Option<(usize, Reveal)>,
    select_point: Option<usize>,
    started: Option<CardDrag>,
    actions: Vec<(&'static str, Value)>,
    cards: Vec<(usize, usize, Rect)>,
    grips: Vec<(usize, Rect)>,
    headers: Vec<(usize, Rect)>,
    /// The titles of the headers, by outline position.
    titles: Vec<(usize, String)>,
    typed_out: bool,
}

/// What every card needs to know of the frame.
struct Env<'a> {
    lang: Language,
    t: Tokens,
    scenes: &'a [Scene],
    reports: &'a [scriptcraft_engine::reports::SceneReport],
    statuses: &'a [Option<String>],
    objectives: &'a [Option<String>],
    casts: &'a [Vec<String>],
    current: Option<usize>,
    reveal_current: bool,
    drag: Option<&'a CardDrag>,
    drag_key: Id,
    can_drag: bool,
}

pub fn show(app: &mut ScriptApp, ui: &mut Ui) {
    let (lang, t) = (app.prefs.appearance.language, app.tokens());
    let project = app.session.has_project();
    if !project {
        app.board_filter.status = None;
    }
    crate::scene_sheet::sync(app);
    toolbar(app, ui, project);
    let filter = app.board_filter.clone();
    let scenes = app.session.script.scenes();
    if scenes.is_empty() {
        empty_board(app, ui, lang, t);
        return;
    }
    let layout = app.session.layout();
    let reports = scriptcraft_engine::reports::scenes(&app.session.script, &layout);
    let outline = app.session.script.outline();
    let points: Vec<StructurePoint> = app.session.script.structure_points().into_iter().map(|(_, p)| p.clone()).collect();
    let statuses: Vec<Option<String>> = scenes.iter().map(|sc| crate::scene_sheet::status_of(app, sc.para)).collect();
    let objectives: Vec<Option<String>> = scenes.iter().map(|sc| crate::scene_sheet::objective_of(app, sc.para)).collect();
    let casts: Vec<Vec<String>> = scenes
        .iter()
        .map(|sc| {
            let mut names = reports.get(sc.index).map(|r| r.characters.clone()).unwrap_or_default();
            for extra in crate::scene_sheet::extra_cast_names(app, sc.para) {
                if !names.iter().any(|n| crate::fuzzy::fold(n) == crate::fuzzy::fold(&extra)) {
                    names.push(extra);
                }
            }
            names
        })
        .collect();
    let query = crate::fuzzy::fold(filter.text.trim());
    let keep = |n: usize| {
        let Some(sc) = scenes.get(n) else { return false };
        let number = sc.number.clone().unwrap_or_else(|| (n + 1).to_string());
        let by_text = query.is_empty()
            || crate::chrome::scene_matches(
                &query,
                &[&number, &sc.heading, &sc.summary, &sc.tags.join(" "), &casts.get(n).map(|c| c.join(" ")).unwrap_or_default()],
            );
        let by_colour = filter.color.is_none_or(|want| sc.color == want);
        let by_status = filter.status.as_ref().is_none_or(|want| want.as_deref() == statuses.get(n).and_then(|s| s.as_deref()));
        by_text && by_colour && by_status
    };
    let narrowed = filter.is_active();
    let can_drag = !narrowed;
    let groups = groups(&outline, narrowed, keep);
    let current = focus::current_scene(app);
    let current_id = current.as_ref().map(|c| c.id.clone());
    let pane = ui.id();
    let last_id: Option<String> = ui.ctx().data(|d| d.get_temp(Id::new("board-last-current").with(pane))).flatten();
    let drag_key = drag_id(pane);
    let drag: Option<CardDrag> = ui.ctx().data(|d| d.get_temp(drag_key)).filter(|_| can_drag);
    let env = Env {
        lang,
        t,
        scenes: &scenes,
        reports: &reports,
        statuses: &statuses,
        objectives: &objectives,
        casts: &casts,
        current: current.as_ref().map(|c| c.index),
        reveal_current: current_id != last_id,
        drag: drag.as_ref(),
        drag_key,
        can_drag,
    };
    let mut out = Out::default();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(MARGIN + 2.0);
            ui.label(RichText::new(lang.text("Drag the handle to move a scene · right-click for colour and tags")).size(11.5).color(t.text_soft));
        });
        ui.add_space(8.0);
        if narrowed && groups.iter().all(|g| g.cards.is_empty()) {
            ui.horizontal(|ui| {
                ui.add_space(MARGIN + 2.0);
                ui.label(RichText::new(lang.text("No scene matches these filters.")).color(t.text_soft));
            });
        }
        let avail = ui.available_width() - 2.0 * MARGIN;
        let mut width = CARD_W.min(avail).max(MIN_CARD_W);
        let mut cols = (((avail + GAP) / (width + GAP)).floor() as usize).max(1);
        if cols == 1 && avail >= 2.0 * MIN_CARD_W + GAP {
            (cols, width) = (2, (avail - GAP) / 2.0);
        }
        for group in &groups {
            if let (Some(h), Some(sp)) = (group.header, group.header.and_then(|h| points.get(h.point))) {
                header(ui, &env, &mut out, h, sp);
            }
            for row in group.cards.chunks(cols) {
                let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), CARD_H), Sense::hover());
                for (k, slot) in row.iter().enumerate() {
                    let at = pos2(band.left() + MARGIN + k as f32 * (width + GAP), band.top());
                    if let Some(sc) = scenes.get(slot.scene) {
                        card(app, ui, &env, &mut out, Rect::from_min_size(at, vec2(width, CARD_H)), sc, *slot);
                    }
                }
                ui.add_space(GAP);
            }
        }
        ui.add_space(30.0);
        if let Some(d) = out.started.clone().or(drag.clone()) {
            drive_drag(app, ui, &env, d, &out);
        }
    });
    ui.ctx().data_mut(|d| {
        d.insert_temp(Id::new("board-cards"), out.cards.clone());
        d.insert_temp(Id::new("board-grips"), out.grips.clone());
        d.insert_temp(Id::new("board-headers"), out.headers.clone());
        d.insert_temp(Id::new("board-current"), env.current.filter(|n| out.cards.iter().any(|(s, _, _)| s == n)));
        d.insert_temp(Id::new("board-last-current").with(pane), current_id);
    });
    app.card_rects = out.cards.iter().map(|(_, _, r)| *r).collect();
    if out.typed_out {
        app.flush_summary_draft();
    }
    for (id, params) in out.actions {
        app.run(id, params);
    }
    match (out.select, out.select_point) {
        (Some((index, reveal)), _) => focus::select_scene(app, index, reveal),
        (None, Some(point)) => focus::select_point(app, point, Reveal::None),
        (None, None) => {}
    }
}

/// A board with no scene: the acts, sequences and sections are still drawn, under a line that says
/// what a scene is and, when `##` sections stand for them, the button that converts them.
fn empty_board(app: &mut ScriptApp, ui: &mut Ui, lang: Language, t: Tokens) {
    let points: Vec<StructurePoint> = app.session.script.structure_points().into_iter().map(|(_, p)| p.clone()).collect();
    let outline = app.session.script.outline();
    let env = Env {
        lang,
        t,
        scenes: &[],
        reports: &[],
        statuses: &[],
        objectives: &[],
        casts: &[],
        current: None,
        reveal_current: false,
        drag: None,
        drag_key: drag_id(ui.id()),
        can_drag: false,
    };
    let mut out = Out::default();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(MARGIN + 6.0);
            let line = if points.is_empty() {
                "No scenes yet: add a scene heading (INT. / EXT.) in the page view."
            } else {
                "No scene: scenes start at a scene heading."
            };
            ui.label(RichText::new(lang.text(line)).color(t.text_soft));
        });
        if crate::sections_ui::plan(app).is_some() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(MARGIN + 6.0);
                crate::sections_ui::button(app, ui, crate::sections_ui::ACTION);
            });
        }
        ui.add_space(10.0);
        for (position, item) in outline.iter().enumerate() {
            if let OutlineItem::Point(point) = *item
                && let Some(sp) = points.get(point)
            {
                header(ui, &env, &mut out, Header { point, position }, sp);
            }
        }
    });
    ui.ctx().data_mut(|d| {
        d.insert_temp(Id::new("board-cards"), Vec::<(usize, usize, Rect)>::new());
        d.insert_temp(Id::new("board-grips"), Vec::<(usize, Rect)>::new());
        d.insert_temp(Id::new("board-headers"), out.headers.clone());
        d.insert_temp(Id::new("board-current"), None::<usize>);
    });
    app.card_rects.clear();
    if let Some(point) = out.select_point {
        focus::select_point(app, point, Reveal::None);
    }
}

/// Filter field, colour and status choices.
fn toolbar(app: &mut ScriptApp, ui: &mut Ui, project: bool) {
    let lang = app.prefs.appearance.language;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(MARGIN);
        let hint = lang.text("Filter…");
        let field = ui.add(TextEdit::singleline(&mut app.board_filter.text).id_salt("board-filter").hint_text(hint).desired_width(180.0));
        field.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, hint));
        if (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(Key::Escape)) {
            app.board_filter.text.clear();
        }
        let colours = match app.board_filter.color {
            None => lang.text("All colours").to_string(),
            Some(None) => lang.text("No colour").to_string(),
            Some(Some(c)) => c.id().to_string(),
        };
        ComboBox::from_id_salt("board-colour").selected_text(colours).show_ui(ui, |ui| {
            let choice = &mut app.board_filter.color;
            ui.selectable_value(choice, None, lang.text("All colours"));
            ui.selectable_value(choice, Some(None), lang.text("No colour"));
            for c in CardColor::ALL {
                ui.selectable_value(choice, Some(Some(c)), c.id());
            }
        });
        if project {
            let statuses = match &app.board_filter.status {
                None => lang.text("All statuses").to_string(),
                Some(None) => lang.text("No status").to_string(),
                Some(Some(id)) => status_label(lang, id),
            };
            ComboBox::from_id_salt("board-status").selected_text(statuses).show_ui(ui, |ui| {
                let choice = &mut app.board_filter.status;
                ui.selectable_value(choice, None, lang.text("All statuses"));
                ui.selectable_value(choice, Some(None), lang.text("No status"));
                for (id, label) in STATUSES {
                    ui.selectable_value(choice, Some(Some(id.to_string())), lang.text(label));
                }
            });
        }
        if app.board_filter.is_active() && ui.button(lang.text("Clear filters")).clicked() {
            app.board_filter = Filter::default();
        }
    });
}

/// The header of an act, sequence or section: a pill in the point's colour on a full-width drop row.
fn header(ui: &mut Ui, env: &Env, out: &mut Out, h: Header, sp: &StructurePoint) {
    let t = &env.t;
    let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::click());
    out.headers.push((h.position, row));
    out.titles.push((h.position, sp.title.clone()));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &sp.title));
    let color = crate::outline::point_color(sp, t.accent);
    let indent = (sp.kind.level().saturating_sub(1)) as f32 * 14.0;
    let galley = ui.painter().layout_no_wrap(sp.title.to_uppercase(), FontId::proportional(if indent == 0.0 { 13.0 } else { 11.5 }), color);
    let pill = Rect::from_min_size(pos2(row.left() + MARGIN + indent, row.top() + 2.0), vec2(galley.size().x + 24.0, HEADER_H - 4.0));
    let over = env.drag.is_some_and(|d| !d.cancelled) && ui.input(|i| i.pointer.latest_pos()).is_some_and(|q| row.contains(q));
    ui.painter().rect_filled(pill, 6.0, color.gamma_multiply(if over { 0.34 } else { 0.14 }));
    if over {
        ui.painter().rect_stroke(pill, 6.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
    ui.painter().galley(pill.center() - galley.size() / 2.0, galley, color);
    if resp.clicked() {
        out.select_point = Some(h.point);
    }
}

/// Draw the status chip at the top right of a card and return the width it took, 0 when there is none.
fn status_chip(ui: &mut Ui, env: &Env, card: Rect, id: Id, status: &str) -> f32 {
    let (t, lang) = (&env.t, env.lang);
    let label = status_label(lang, status);
    let g = ui.painter().layout_no_wrap(label.clone(), FontId::proportional(10.5), t.text);
    let chip = Rect::from_min_size(pos2(card.right() - 10.0 - g.size().x - 22.0, card.top() + 19.0), vec2(g.size().x + 22.0, 18.0));
    let tint = status_tint(t, status);
    ui.painter().rect_filled(chip, 9.0, tint.gamma_multiply(0.2));
    ui.painter().circle_filled(pos2(chip.left() + 9.0, chip.center().y), 3.0, tint);
    ui.painter().galley(pos2(chip.left() + 16.0, chip.center().y - g.size().y / 2.0), g, t.text);
    let resp = ui.interact(chip, id, Sense::hover());
    let says = lang.format("Status: {status}", &[("status", label)]);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &says));
    chip.width()
}

fn card(app: &mut ScriptApp, ui: &mut Ui, env: &Env, out: &mut Out, r: Rect, sc: &Scene, slot: Slot) {
    let (t, lang) = (&env.t, env.lang);
    let Some(sid) = app.session.scene_id_of(sc.para).map(|id| id.to_string()) else { return };
    let selected = env.current == Some(sc.index);
    let held = env.drag.is_some_and(|d| !d.cancelled && d.scene == sid);
    let num = sc.number.clone().unwrap_or_else(|| (sc.index + 1).to_string());
    let base = ui.id().with(("card", &sid));
    out.cards.push((sc.index, slot.position, r));
    if selected && env.reveal_current {
        ui.scroll_to_rect(r, None);
    }

    let body = ui.interact(r, base, Sense::click());
    let says = lang.format("Scene {number}: {heading}", &[("number", num.clone()), ("heading", sc.heading.clone())]);
    body.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, &says));
    if body.double_clicked() {
        out.select = Some((sc.index, Reveal::Page));
    } else if body.clicked() {
        out.select = Some((sc.index, Reveal::None));
    }

    let p = ui.painter().clone();
    let shadow = egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(if t.dark { 110 } else { 34 }) };
    p.add(shadow.as_shape(r, egui::CornerRadius::same(6)));
    p.rect_filled(r, 6.0, if held { t.card.gamma_multiply(0.6) } else { t.card });
    let band = sc.color.map(card_rgb).unwrap_or(t.text_soft.gamma_multiply(0.55));
    let top = Rect::from_min_size(r.min, vec2(r.width(), if sc.color.is_some() { 10.0 } else { 6.0 }));
    p.rect_filled(top, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, band);
    let outline = if selected { Stroke::new(2.5, t.accent) } else { Stroke::new(0.7, t.paper_edge) };
    p.rect_stroke(r, 6.0, outline, StrokeKind::Inside);

    // The grip, the number, the heading and the status.
    let grip = Rect::from_min_size(r.min + vec2(5.0, 16.0), vec2(20.0, 24.0));
    out.grips.push((sc.index, grip));
    let grip_resp = ui.interact(grip, base.with("grip"), if env.can_drag { Sense::drag() } else { Sense::hover() });
    let handle = lang.text("Drag to move the scene");
    grip_resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, env.can_drag, handle));
    let grip_resp = grip_resp.on_hover_text(if env.can_drag { handle } else { lang.text("Clear the filters to rearrange scenes.") });
    if env.can_drag && grip_resp.drag_started() {
        out.started = Some(CardDrag { scene: sid.clone(), from: slot.position, label: format!("{num}  {}", sc.heading), cancelled: false });
    }
    if env.can_drag && (held || grip_resp.dragged()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if env.can_drag && grip_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let dot = if env.can_drag { t.text_soft } else { t.text_soft.gamma_multiply(0.45) };
    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.0, 2.0), (1.0, 2.0)] {
        p.circle_filled(grip.center() + vec2(-3.5 + dx * 7.0, -7.0 + dy * 7.0), 1.6, dot);
    }
    let number = p.layout_no_wrap(num, FontId::monospace(13.0), band);
    let heading_x = r.left() + 30.0 + number.size().x + 8.0;
    p.galley(pos2(r.left() + 30.0, r.top() + 19.0), number, band);
    let status = env.statuses.get(sc.index).and_then(|s| s.as_deref());
    let chip_w = status.map_or(0.0, |s| status_chip(ui, env, r, base.with("status"), s));
    let room = r.right() - 10.0 - chip_w - if chip_w > 0.0 { 6.0 } else { 0.0 } - heading_x;
    let heading = fitted(&p, &sc.heading, FontId::new(13.0, egui::FontFamily::Name("courier-bold".into())), t.text, room);
    p.galley(pos2(heading_x, r.top() + 19.0), heading, t.text);

    // The objective of the scene sheet takes one line above the summary editor.
    let objective = env.objectives.get(sc.index).and_then(|o| o.as_deref());
    if let Some(o) = objective {
        let label = lang.format("{label}:", &[("label", lang.text("Objective").to_string())]);
        let line = fitted(&p, &format!("{label} {o}"), FontId::proportional(11.0), t.accent, r.width() - 24.0);
        p.galley(r.left_top() + vec2(12.0, 46.0), line, t.accent);
    }
    summary_editor(app, ui, env, out, r, &sid, sc);

    // Chips: who speaks in the scene, then its tags; what does not fit becomes "+N".
    let chips_area = Rect::from_min_size(pos2(r.left() + 12.0, r.bottom() - 58.0), vec2(r.width() - 24.0, 18.0));
    let cast = env.casts.get(sc.index).map(Vec::as_slice).unwrap_or_default();
    let items: Vec<(&str, Color32)> = cast.iter().map(|n| (n.as_str(), t.accent)).chain(sc.tags.iter().map(|tag| (tag.as_str(), band))).collect();
    paint_chips(&p, t, chips_area, &items);

    let info = env
        .reports
        .get(sc.index)
        .map(|x| {
            lang.format(
                "p.{page} · {length}",
                &[("page", x.page_label.clone()), ("length", scriptcraft_engine::reports::eighths_label(x.eighths).to_string())],
            )
        })
        .unwrap_or_default();
    p.text(r.left_bottom() + vec2(12.0, -10.0), Align2::LEFT_BOTTOM, info, FontId::proportional(11.0), t.text_soft);
    let open = Rect::from_min_size(r.right_bottom() + vec2(-34.0, -28.0), vec2(26.0, 20.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(open));
    if child.add(Button::new("↗").small().frame(false)).on_hover_text(lang.text("Go to scene")).clicked() {
        out.select = Some((sc.index, Reveal::Page));
    }
    body.context_menu(|ui| card_menu(app, ui, sc.index, &sid, sc.color, &sc.tags, out));
}

/// The summary of a card: typed into the same draft as the Inspector's synopsis, written as one
/// undo step when the field loses the keyboard.
fn summary_editor(app: &mut ScriptApp, ui: &mut Ui, env: &Env, out: &mut Out, r: Rect, sid: &str, sc: &Scene) {
    let (t, lang) = (&env.t, env.lang);
    let has_objective = env.objectives.get(sc.index).is_some_and(Option::is_some);
    let top = if has_objective { 64.0 } else { 46.0 };
    let area = Rect::from_min_max(r.min + vec2(10.0, top), pos2(r.right() - 10.0, r.bottom() - 62.0));
    let mut text = match &app.summary_draft {
        Some((id, draft)) if id == sid => draft.clone(),
        _ => sc.summary.clone(),
    };
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.set_clip_rect(area.intersect(ui.clip_rect()));
    let edit = child.add(
        TextEdit::multiline(&mut text)
            .id_salt(("card-summary", sid))
            .frame(egui::Frame::NONE)
            .hint_text(lang.text("Summary…"))
            .desired_width(area.width())
            .desired_rows(3)
            .text_color(t.text)
            .font(FontId::proportional(13.0)),
    );
    if edit.gained_focus() && env.current != Some(sc.index) {
        out.select = out.select.or(Some((sc.index, Reveal::None)));
    }
    if edit.changed() {
        if app.summary_draft.as_ref().is_some_and(|(id, _)| id != sid) {
            app.flush_summary_draft();
        }
        app.summary_draft = Some((sid.to_string(), text));
    }
    if edit.lost_focus() {
        out.typed_out = true;
    }
}

/// One line of chips, each whole; the ones that do not fit are counted in a last "+N" chip.
fn paint_chips(p: &Painter, t: &Tokens, area: Rect, items: &[(&str, Color32)]) {
    const PAD: f32 = 12.0;
    let font = FontId::proportional(10.5);
    let galleys: Vec<(Arc<Galley>, Color32)> = items.iter().map(|(s, c)| (fitted(p, s, font.clone(), t.text, area.width() - PAD), *c)).collect();
    let widths: Vec<f32> = galleys.iter().map(|(g, _)| g.size().x + PAD).collect();
    let more_width = |n: usize| p.layout_no_wrap(format!("+{n}"), font.clone(), t.text).size().x + PAD;
    let shown = chips_that_fit(&widths, area.width(), 4.0, more_width);
    let mut x = area.left();
    for ((g, tint), w) in galleys.iter().take(shown).zip(&widths) {
        let chip = Rect::from_min_size(pos2(x, area.top()), vec2(*w, area.height()));
        p.rect_filled(chip, area.height() / 2.0, tint.gamma_multiply(0.2));
        p.galley(chip.min + vec2(PAD / 2.0, (area.height() - g.size().y) / 2.0), g.clone(), t.text);
        x += w + 4.0;
    }
    if shown < items.len() {
        let g = p.layout_no_wrap(format!("+{}", items.len() - shown), font, t.text_soft);
        let chip = Rect::from_min_size(pos2(x, area.top()), vec2(g.size().x + PAD, area.height()));
        p.rect_stroke(chip, area.height() / 2.0, Stroke::new(0.8, t.text_soft.gamma_multiply(0.6)), StrokeKind::Inside);
        p.galley(chip.min + vec2(PAD / 2.0, (area.height() - g.size().y) / 2.0), g, t.text_soft);
    }
}

/// One frame of a card drag: the insertion bar, the ghost, the scroll near the edges, and on
/// release the guarded `outline.move`. Esc or a release away from the cards cancels.
fn drive_drag(app: &mut ScriptApp, ui: &mut Ui, env: &Env, mut d: CardDrag, out: &Out) {
    let lang = env.lang;
    let list = ui.clip_rect();
    let pointer = ui.input(|i| i.pointer.latest_pos());
    d.cancelled |= ui.input(|i| i.key_pressed(Key::Escape));
    let (released, down) = ui.input(|i| (i.pointer.any_released(), i.pointer.any_down()));
    if !d.cancelled
        && let Some(q) = pointer
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let scroll = crate::reorder::edge_scroll(list, q);
        if scroll != 0.0 {
            ui.scroll_with_delta(vec2(0.0, scroll));
            ui.ctx().request_repaint();
        }
        let target = list.contains(q).then(|| landing(q, &out.cards, &out.headers)).flatten();
        let target = target.and_then(|l| crate::reorder::target(d.from, l.gap).map(|to| (l, to)));
        paint_ghost(ui, env, &d, target.map(|(l, _)| l), out);
        if let Some((l, to)) = target {
            paint_mark(ui, &env.t, l);
            if released {
                let params = json!({"from": d.from, "to": to, "scene": d.scene});
                if app.execute("outline.move", params).is_err() {
                    app.set_status(lang.text("The scene is no longer where you picked it up: nothing was moved."));
                }
            }
        }
    }
    if released || !down {
        ui.ctx().data_mut(|data| data.remove::<CardDrag>(env.drag_key));
    } else {
        ui.ctx().data_mut(|data| data.insert_temp(env.drag_key, d));
    }
}

fn paint_mark(ui: &Ui, t: &Tokens, l: Landing) {
    if let Mark::Beside { x, top, bottom, .. } = l.mark {
        ui.painter().line_segment([pos2(x, top), pos2(x, bottom)], Stroke::new(3.0, t.accent));
    }
}

/// The small card that follows the pointer: what is held, where it would land, and that nothing is lost.
fn paint_ghost(ui: &Ui, env: &Env, d: &CardDrag, over: Option<Landing>, out: &Out) {
    let (t, lang, scenes) = (&env.t, env.lang, env.scenes);
    let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) else { return };
    let number = |scene: usize| scenes.get(scene).map(|s| s.number.clone().unwrap_or_else(|| (s.index + 1).to_string())).unwrap_or_default();
    let held = out.cards.iter().find(|(_, p, _)| *p == d.from).map(|(s, _, _)| number(*s)).unwrap_or_default();
    let place = over.map(|l| match l.mark {
        Mark::Beside { scene, after: false, .. } => {
            lang.format("Move scene {number} before scene {target}", &[("number", held.clone()), ("target", number(scene))])
        }
        Mark::Beside { scene, after: true, .. } => {
            lang.format("Move scene {number} after scene {target}", &[("number", held.clone()), ("target", number(scene))])
        }
        Mark::Header { position, .. } => {
            let group = out.titles.iter().find(|(p, _)| *p == position).map(|(_, title)| title.clone()).unwrap_or_default();
            lang.format("Make scene {number} the first of {group}", &[("number", held.clone()), ("group", group)])
        }
    });
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("board-ghost")));
    let title = painter.layout_no_wrap(elide(&d.label, 34), FontId::proportional(12.5), t.text);
    let mut lines = vec![title];
    lines.extend(place.map(|s| painter.layout_no_wrap(s, FontId::proportional(11.0), t.accent)));
    lines.push(painter.layout_no_wrap(lang.text("Identities and notes are kept").to_string(), FontId::proportional(10.5), t.text_soft));
    let size = vec2(lines.iter().map(|g| g.size().x).fold(0.0, f32::max) + 16.0, lines.iter().map(|g| g.size().y + 2.0).sum::<f32>() + 8.0);
    let card = Rect::from_min_size(pointer + vec2(14.0, 10.0), size);
    painter.rect_filled(card.translate(vec2(1.0, 2.0)), 6.0, Color32::from_black_alpha(40));
    painter.rect_filled(card, 6.0, t.card);
    painter.rect_stroke(card, 6.0, Stroke::new(1.5, t.accent), StrokeKind::Inside);
    let mut y = card.top() + 5.0;
    for (i, g) in lines.into_iter().enumerate() {
        let (h, color) = (g.size().y + 2.0, if i == 0 { t.text } else { t.text_soft });
        painter.galley(pos2(card.left() + 8.0, y), g, color);
        y += h;
    }
}

fn card_menu(app: &mut ScriptApp, ui: &mut Ui, index: usize, sid: &str, color: Option<CardColor>, tags: &[String], out: &mut Out) {
    let lang = app.prefs.appearance.language;
    ui.label(RichText::new(lang.text("Colour")).strong());
    if let Some(choice) = colour_picker(ui, lang, color) {
        out.actions.push(("scene.setColor", json!({"index": index, "color": choice.map(|c| c.id())})));
        ui.close();
    }
    ui.separator();
    ui.label(RichText::new(lang.text("Tags (comma separated)")).strong());
    let buf = app.tag_edit.get_or_insert_with(|| (sid.to_string(), tags.join(", ")));
    if buf.0 != sid {
        *buf = (sid.to_string(), tags.join(", "));
    }
    let r = ui.add(TextEdit::singleline(&mut buf.1).desired_width(200.0));
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if ui.button(lang.text("Apply tags")).clicked() || enter {
        out.actions.push(("scene.setTags", json!({"index": index, "tags": buf.1})));
        app.tag_edit = None;
        ui.close();
    }
    ui.separator();
    if ui.button(lang.text("Go to scene")).clicked() {
        out.select = Some((index, Reveal::Page));
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(scene: usize, position: usize, x: f32, y: f32) -> (usize, usize, Rect) {
        (scene, position, Rect::from_min_size(pos2(x, y), vec2(100.0, 50.0)))
    }

    #[test]
    fn the_outline_is_cut_at_its_headers_and_a_narrowed_board_drops_the_empty_ones() {
        use OutlineItem::{Point, Scene};
        let outline = [Scene(0), Point(0), Scene(1), Scene(2), Point(1)];
        let shape = |narrowed: bool, keep: fn(usize) -> bool| -> Vec<(Option<usize>, Vec<usize>)> {
            groups(&outline, narrowed, keep).iter().map(|g| (g.header.map(|h| h.position), g.cards.iter().map(|c| c.scene).collect())).collect()
        };
        assert_eq!(shape(false, |_| true), [(None, vec![0]), (Some(1), vec![1, 2]), (Some(4), vec![])], "an empty act is still a drop zone");
        assert_eq!(shape(true, |n| n == 2), [(Some(1), vec![2])], "a narrowed board keeps what matches, under its header");
        assert!(shape(true, |_| false).is_empty());
    }

    #[test]
    fn a_header_is_first_in_its_group_and_a_row_picks_the_gap_by_the_middle_of_the_cards() {
        let cards = [row(0, 1, 0.0, 100.0), row(1, 2, 120.0, 100.0), row(2, 4, 0.0, 300.0)];
        let headers = [(3, Rect::from_min_size(pos2(0.0, 230.0), vec2(400.0, 28.0)))];
        let at = |x: f32, y: f32| landing(pos2(x, y), &cards, &headers).map(|l| l.gap);
        assert_eq!(at(10.0, 125.0), Some(1), "left half of the first card");
        assert_eq!(at(70.0, 125.0), Some(2), "right half of the first card is before the second");
        assert_eq!(at(130.0, 125.0), Some(2), "left half of the second");
        assert_eq!(at(300.0, 125.0), Some(3), "past the last card of the row: after it");
        assert_eq!(at(50.0, 240.0), Some(4), "on a header: first in its group, right after it");
        assert_eq!(at(50.0, 60.0), None, "above every row");
        assert_eq!(at(50.0, 280.0), None, "in the space between a row and a header");
        assert_eq!(landing(pos2(0.0, 0.0), &[], &[]), None);
    }

    #[test]
    fn chips_are_kept_whole_and_the_rest_is_counted() {
        let more = |_n: usize| 20.0;
        assert_eq!(chips_that_fit(&[], 100.0, 4.0, more), 0);
        assert_eq!(chips_that_fit(&[30.0, 30.0, 30.0], 98.0, 4.0, more), 3, "exactly full");
        assert_eq!(chips_that_fit(&[30.0, 30.0, 30.0], 97.0, 4.0, more), 2, "one short: two chips and the counter");
        assert_eq!(chips_that_fit(&[30.0, 30.0, 30.0], 54.0, 4.0, more), 1);
        assert_eq!(chips_that_fit(&[80.0, 30.0], 90.0, 4.0, more), 0, "a first chip that leaves no room for the counter");
    }
}
