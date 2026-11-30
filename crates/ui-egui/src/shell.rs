//! The window shell of UI direction A: the top bar with its mode switcher, the Inspector on the
//! right, the tab strips of both side panels and the placeholders of the screens to come.
//!
//! Nothing here owns a feature: the panels draw what the navigator, the notes list, the bookmarks
//! and the links review already draw.

use egui::{Align, Align2, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, WidgetType, pos2, vec2};
use serde_json::json;

use crate::icons::{self, Icon};
use crate::theme::{RADIUS, Tokens};
use crate::{ScriptApp, View};

/// Inspector tabs, in order.
pub const INSPECTOR_TABS: [&str; 4] = ["Scene", "Character", "Notes", "AI"];
/// Index of the Scene tab, which hosts the scene sheet and reads the bible for it.
pub const INSPECTOR_SCENE: usize = 0;
/// Index of the Notes tab, which hosts the links review.
pub const INSPECTOR_NOTES: usize = 2;
/// Index of the Character tab, which hosts the bible sheet summary.
pub const INSPECTOR_CHARACTER: usize = 1;
/// Index of the AI tab.
pub const INSPECTOR_AI: usize = 3;
/// Top bar measures, in points: gap between its three groups, the least room the wordmark needs, the
/// three icon buttons with their rule, and the links pill reduced to its count.
const GAP: f32 = 14.0;
const LEFT_MIN: f32 = 146.0;
const ICONS_W: f32 = 119.0;
const PILL_COMPACT: f32 = 22.0;

/// What the top bar's switcher shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Writing,
    Plan,
    Bible,
    Rehearsal,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Writing, Mode::Plan, Mode::Bible, Mode::Rehearsal];

    pub fn id(self) -> &'static str {
        match self {
            Mode::Writing => "writing",
            Mode::Plan => "plan",
            Mode::Bible => "bible",
            Mode::Rehearsal => "rehearsal",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.id() == s.trim())
    }

    /// The English catalogue key of the switcher label.
    pub fn label(self) -> &'static str {
        match self {
            Mode::Writing => "Writing",
            Mode::Plan => "Plan",
            Mode::Bible => "Bible",
            Mode::Rehearsal => "Rehearsal",
        }
    }
}

/// The mode on screen: a placeholder screen if one was chosen, else the page (Writing) or any other view (Plan).
pub fn mode(app: &ScriptApp) -> Mode {
    app.placeholder.unwrap_or(if crate::split::active_view(app) == View::Page { Mode::Writing } else { Mode::Plan })
}

/// Switch to `m`: Writing shows the page, Plan the cards (unless another non-page view is up), the others a placeholder.
pub fn set_mode(app: &mut ScriptApp, m: Mode) {
    match m {
        Mode::Writing => crate::split::set_view(app, View::Page),
        Mode::Plan => {
            app.placeholder = None;
            if crate::split::active_view(app) == View::Page {
                crate::split::set_view(app, View::Cards);
            }
        }
        Mode::Bible | Mode::Rehearsal => app.placeholder = Some(m),
    }
}

/// One tab of a [`tab_strip`]; a non-zero `badge` is drawn as a count after the label.
pub struct Tab {
    pub label: String,
    pub badge: usize,
}

/// Text tabs with an accent underline under the current one. Returns the index clicked, if any.
pub fn tab_strip(ui: &mut Ui, t: &Tokens, tabs: &[Tab], current: usize) -> Option<usize> {
    let font = FontId::proportional(12.5);
    let badge_font = FontId::proportional(10.5);
    let galleys: Vec<_> = tabs.iter().map(|tab| ui.painter().layout_no_wrap(tab.label.clone(), font.clone(), t.text)).collect();
    let badges: Vec<_> = tabs
        .iter()
        .map(|tab| (tab.badge > 0).then(|| ui.painter().layout_no_wrap(tab.badge.to_string(), badge_font.clone(), egui::Color32::WHITE)))
        .collect();
    let content: f32 = galleys.iter().zip(&badges).map(|(g, b)| g.size().x + b.as_ref().map_or(0.0, |b| b.size().x + 12.0)).sum();
    let avail = ui.available_width();
    let pad = ((avail - content) / (2.0 * tabs.len().max(1) as f32)).clamp(2.0, 10.0);
    let height = 28.0;
    let (strip, _) = ui.allocate_exact_size(vec2(avail, height), Sense::hover());
    ui.painter().line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0, t.chrome_line));
    let (mut x, mut clicked) = (strip.left(), None);
    for (i, (tab, (g, badge))) in tabs.iter().zip(galleys.into_iter().zip(badges)).enumerate() {
        let w = g.size().x + badge.as_ref().map_or(0.0, |b| b.size().x + 12.0) + 2.0 * pad;
        let r = Rect::from_min_size(pos2(x, strip.top()), vec2(w, height));
        x += w;
        let resp = ui.interact(r, ui.id().with(("tab", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, i == current, &tab.label));
        let color = if i == current {
            t.accent
        } else if resp.hovered() {
            t.text
        } else {
            t.text_soft
        };
        let text = ui.painter().text(pos2(r.left() + pad, r.center().y - 1.0), Align2::LEFT_CENTER, &tab.label, font.clone(), color);
        if let Some(b) = badge {
            let pill = Rect::from_min_size(pos2(text.right() + 4.0, r.center().y - 8.0), vec2(b.size().x + 8.0, 16.0));
            ui.painter().rect_filled(pill, 8.0, t.accent_fill);
            ui.painter().galley(pill.min + vec2(4.0, 8.0 - b.size().y / 2.0), b, egui::Color32::WHITE);
        }
        if i == current {
            let bar = Rect::from_min_max(pos2(r.left() + pad * 0.5, r.bottom() - 2.0), pos2(r.right() - pad * 0.5, r.bottom()));
            ui.painter().rect_filled(bar, 1.0, t.accent);
        }
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// The title shown after the wordmark: the title page's title, else the file name.
fn document_title(app: &ScriptApp) -> String {
    let lang = app.prefs.appearance.language;
    let titled = app.session.script.title.get("title").map(str::trim).filter(|s| !s.is_empty());
    let file = || app.session.path.as_ref().and_then(|p| p.file_stem()).and_then(|n| n.to_str());
    titled.or_else(file).map_or_else(|| lang.text("Untitled").to_string(), str::to_string)
}

fn switcher(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, seg_w: f32) {
    let lang = app.prefs.appearance.language;
    let current = mode(app);
    let h = 28.0;
    let (frame, _) = ui.allocate_exact_size(vec2(seg_w * Mode::ALL.len() as f32 + 4.0, h), Sense::hover());
    ui.painter().rect_filled(frame, RADIUS, t.panel);
    ui.painter().rect_stroke(frame, RADIUS, Stroke::new(1.0, t.chrome_line), StrokeKind::Inside);
    for (i, m) in Mode::ALL.into_iter().enumerate() {
        let r = Rect::from_min_size(frame.min + vec2(2.0 + i as f32 * seg_w, 2.0), vec2(seg_w, h - 4.0));
        let resp = ui.interact(r, ui.id().with(("mode", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let label = lang.text(m.label());
        resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, m == current, label));
        let color = if m == current {
            ui.painter().rect_filled(r, RADIUS - 1, t.accent_fill);
            egui::Color32::WHITE
        } else {
            if resp.hovered() {
                ui.painter().rect_filled(r, RADIUS - 1, ui.visuals().widgets.hovered.weak_bg_fill);
            }
            t.text
        };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), color);
        if resp.clicked() {
            app.run("ui.mode", json!({"mode": m.id()}));
        }
    }
}

fn vertical_rule(ui: &mut Ui, t: &Tokens) {
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(1.0, 20.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, t.chrome_line);
    ui.add_space(6.0);
}

/// The wordmark with its ink-drop dot, then the breadcrumb when there is room for more than a stub.
fn left_group(app: &ScriptApp, ui: &mut Ui, t: &Tokens) {
    ui.spacing_mut().item_spacing.x = 6.0;
    ui.label(RichText::new("StoryCraft").font(egui::FontId::new(19.0, egui::FontFamily::Name(crate::theme::WORDMARK_FAMILY.into()))));
    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
    ui.painter().circle_filled(dot.center() + vec2(0.0, 5.0), 3.0, t.accent);
    vertical_rule(ui, t);
    let room = ui.available_width();
    if room < 60.0 {
        return;
    }
    let mut title = document_title(app);
    if let Some(root) = app.session.project_root().and_then(|p| p.file_stem().and_then(|n| n.to_str()).map(str::to_string))
        && root.to_lowercase() != title.to_lowercase()
    {
        title = format!("{root}  ·  {title}");
    }
    ui.label(RichText::new(crate::chrome::elide(&title, (room / 7.0) as usize)).size(13.0).color(t.text_soft));
}

/// An icon button that also tells assistive technology and tests what it is.
fn icon_button(ui: &mut Ui, icon: Icon, label: &str, on: bool) -> egui::Response {
    let resp = icons::button(ui, icon, label, on);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    resp
}

/// How much of the save state the room allows, widest first.
#[derive(Clone, Copy, PartialEq)]
enum StateShown {
    Text,
    Dot,
    Nothing,
}

/// The links pill: its full text, or only the count when the room is short. Always labelled with the full text.
fn links_pill(ui: &mut Ui, t: &Tokens, text: &str, count: usize, compact: bool) -> egui::Response {
    let font = FontId::proportional(12.0);
    let w = if compact { PILL_COMPACT } else { text_width(ui, text, &font) + 20.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    ui.painter().rect_filled(r, 11.0, t.warn_soft);
    let shown = if compact { count.to_string() } else { text.to_string() };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, shown, font, t.warn);
    if compact { resp.on_hover_text(text) } else { resp }
}

fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font.clone(), egui::Color32::WHITE).size().x
}

/// Right to left: the theme toggle, the two panel toggles, the save state and the links pill. The
/// icons always stay; the state text, then the pill text, then the state dot give way to the room.
fn right_group(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens) {
    let lang = app.prefs.appearance.language;
    ui.spacing_mut().item_spacing.x = 4.0;
    let (icon, tip) = if app.dark { (Icon::Sun, "Light mode") } else { (Icon::Moon, "Dark mode") };
    if icon_button(ui, icon, lang.text(tip), false).clicked() {
        app.run("ui.theme.toggle", json!({}));
    }
    if icon_button(ui, Icon::Inspector, lang.text("Inspector"), app.inspector).clicked() {
        app.run("ui.toggleInspector", json!({}));
    }
    if icon_button(ui, Icon::Navigator, lang.text("Navigator"), app.navigator).clicked() {
        app.run("ui.toggleNavigator", json!({}));
    }
    vertical_rule(ui, t);
    let (state, color) = if app.session.dirty {
        (lang.text("Edited"), t.warn)
    } else if app.session.path.is_some() {
        (lang.text("Saved"), t.card_band[1])
    } else {
        ("", t.text_soft)
    };
    let on_notes = app.inspector && app.inspector_tab == INSPECTOR_NOTES;
    let pill = crate::links_ui::badge(app).filter(|_| !on_notes);
    let state_font = FontId::proportional(12.5);
    let state_w = |shown: StateShown| match shown {
        _ if state.is_empty() => 0.0,
        StateShown::Text => text_width(ui, state, &state_font) + 16.0,
        StateShown::Dot => 12.0,
        StateShown::Nothing => 0.0,
    };
    let pill_full = pill.as_ref().map_or(0.0, |(text, _)| text_width(ui, text, &FontId::proportional(12.0)) + 24.0);
    let pill_compact = if pill.is_some() { PILL_COMPACT + 4.0 } else { 0.0 };
    let room = ui.available_width();
    let (shown, compact) = [(StateShown::Text, false), (StateShown::Dot, false), (StateShown::Dot, true), (StateShown::Nothing, true)]
        .into_iter()
        .find(|(s, c)| state_w(*s) + if *c { pill_compact } else { pill_full } <= room)
        .unwrap_or((StateShown::Nothing, true));
    if shown != StateShown::Nothing && !state.is_empty() {
        if shown == StateShown::Text {
            ui.label(RichText::new(state).size(12.5).color(t.text_soft));
        }
        let (dot, resp) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 3.5, color);
        resp.on_hover_text(state);
    }
    if let Some((text, count)) = pill
        && (if compact { pill_compact } else { pill_full }) <= ui.available_width()
        && links_pill(ui, t, &text, count, compact).clicked()
    {
        crate::links_ui::reveal(app);
    }
}

/// The bar under the menus: wordmark and breadcrumb, the mode switcher in the middle, state and toggles on the right.
pub fn top_bar(app: &mut ScriptApp, ui: &mut Ui) {
    let t = app.tokens();
    egui::Panel::top("topbar")
        .frame(egui::Frame::NONE.fill(t.chrome).inner_margin(egui::Margin::symmetric(14, 5)).stroke(Stroke::new(1.0, t.chrome_line)))
        .show(ui, |ui| {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
            let seg_w = if row.width() < 900.0 { 80.0 } else { 88.0 };
            let width = seg_w * Mode::ALL.len() as f32 + 4.0;
            // Centred when it can be; otherwise slid so the wordmark and the icon buttons stay clear.
            let (lo, hi) = (row.left() + LEFT_MIN + GAP, row.right() - GAP - ICONS_W - width);
            let x = (row.center().x - width / 2.0).max(lo).min(hi.max(lo));
            let centre = Rect::from_min_size(pos2(x, row.center().y - 14.0), vec2(width, 28.0));
            let mut side = |r: Rect, layout: Layout| {
                let mut child = ui.new_child(UiBuilder::new().max_rect(r).layout(layout));
                child.set_clip_rect(r);
                child
            };
            let mut left = side(Rect::from_min_max(row.min, pos2(centre.left() - GAP, row.bottom())), Layout::left_to_right(Align::Center));
            left_group(app, &mut left, &t);
            let mut mid = side(centre, Layout::left_to_right(Align::Center));
            switcher(app, &mut mid, &t, seg_w);
            let mut right = side(Rect::from_min_max(pos2(centre.right() + GAP, row.top()), row.max), Layout::right_to_left(Align::Center));
            right_group(app, &mut right, &t);
        });
}

/// A quiet card with a title and one line, for the parts of the product that are not built yet.
fn soon(ui: &mut Ui, t: &Tokens, title: &str, line: &str) {
    egui::Frame::NONE.fill(t.card).stroke(Stroke::new(1.0, t.chrome_line)).corner_radius(RADIUS).inner_margin(egui::Margin::same(14)).show(
        ui,
        |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(14.5).strong());
            ui.add_space(3.0);
            ui.label(RichText::new(line).size(12.5).color(t.text_soft));
        },
    );
}

/// The centre of the window for the screens that are not built yet.
pub fn placeholder(app: &mut ScriptApp, ui: &mut Ui, m: Mode) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    // The page is not drawn, so it cannot keep the keyboard: a focus on a missing widget breaks accessibility trees.
    for pane in 0..2 {
        ui.memory_mut(|mem| mem.surrender_focus(crate::canvas::canvas_id_for(pane)));
    }
    if m == Mode::Bible {
        return crate::bible_ui::view(app, ui);
    }
    let (title, line) = ("Rehearsal", "Soon: the cast of each scene and who is on stage.");
    let area = ui.max_rect();
    let card = Rect::from_center_size(area.center() - vec2(0.0, 40.0), vec2(420.0_f32.min(area.width() - 32.0).max(120.0), 110.0));
    ui.scope_builder(UiBuilder::new().max_rect(card), |ui| soon(ui, &t, lang.text(title), lang.text(line)));
}

pub(crate) fn section(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(12.0).strong());
    ui.add_space(2.0);
}

fn chips(ui: &mut Ui, t: &Tokens, items: &[String]) {
    crate::cards::chip_row(ui, |ui| {
        for item in items {
            ui.add(crate::cards::chip(t, item).sense(egui::Sense::hover()));
        }
    });
}

/// The scene under the caret: its heading, length, synopsis, colour, cast and tags.
fn scene_tab(app: &mut ScriptApp, ui: &mut Ui) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let scenes = app.session.script.scenes();
    if scenes.is_empty() {
        if crate::sections_ui::plan(app).is_some() {
            ui.label(RichText::new(lang.text("The ## sections are not counted as scenes.")).color(t.text_soft));
            crate::sections_ui::button(app, ui, crate::sections_ui::ACTION);
        } else {
            ui.label(RichText::new(lang.text("No scenes yet. Start a paragraph with INT. or EXT.")).color(t.text_soft));
        }
        return;
    }
    let Some((current, sc)) = crate::focus::current_scene(app).and_then(|c| scenes.get(c.index).map(|sc| (c, sc))) else {
        ui.label(RichText::new(lang.text("The caret is not in a scene.")).color(t.text_soft));
        return;
    };
    let layout = app.session.layout();
    let reports = scriptcraft_engine::reports::scenes(&app.session.script, &layout);
    let num = sc.number.clone().unwrap_or_else(|| (sc.index + 1).to_string());
    ui.label(RichText::new(format!("{num}  {}", sc.heading)).strong());
    let report = reports.get(sc.index);
    if let Some(r) = report {
        let length = scriptcraft_engine::reports::eighths_label(r.eighths);
        let info = lang.format("p.{page} · {length}", &[("page", r.page_label.clone()), ("length", length)]);
        ui.label(RichText::new(info).size(12.0).color(t.text_soft));
    }
    section(ui, lang.text("Synopsis"));
    let mut summary = match &app.summary_draft {
        Some((id, draft)) if *id == current.id => draft.clone(),
        _ => sc.summary.clone(),
    };
    let edit = egui::TextEdit::multiline(&mut summary)
        .id_salt(("inspector-summary", sc.index))
        .hint_text(lang.text("Summary…"))
        .desired_width(f32::INFINITY)
        .desired_rows(4);
    let field = ui.add(edit);
    if field.changed() {
        app.summary_draft = Some((current.id.clone(), summary));
    }
    if field.lost_focus() {
        app.flush_summary_draft();
    }
    let project = app.session.has_project();
    if project {
        crate::scene_sheet::fields(app, ui, sc.index, sc.para);
    } else if let Some(cast) = report.map(|r| &r.characters).filter(|c| !c.is_empty()) {
        section(ui, lang.text("Characters present"));
        chips(ui, &t, cast);
    }
    if !sc.tags.is_empty() {
        section(ui, lang.text("Tags"));
        chips(ui, &t, &sc.tags);
    }
    section(ui, lang.text("Colour"));
    if let Some(choice) = crate::cards::colour_picker(ui, lang, sc.color) {
        app.run("scene.setColor", json!({"index": sc.index, "color": choice.map(|c| c.id())}));
    }
    if project {
        crate::scene_sheet::bible_links(app, ui, sc.para);
    } else {
        let rest =
            "The rest of the scene sheet (objective, conflict, stakes, turning point, timeline and bible links) is kept in an enriched project.";
        crate::scene_sheet::needs_project(app, ui, rest);
    }
}

/// The Notes tab: how to add a project note, what waits for the author (links to check, changed passages), then the notes of the scene.
fn notes_tab(app: &mut ScriptApp, ui: &mut Ui) {
    crate::annotation_ui::inspector_head(app, ui);
    ui.add_space(6.0);
    let waiting = crate::links_ui::tab(app, ui);
    crate::annotation_ui::inspector_lists(app, ui);
    if waiting {
        return;
    }
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    ui.add_space(8.0);
    ui.label(RichText::new(lang.text("Nothing to check. Script notes are listed in the Navigator.")).color(t.text_soft));
    ui.add_space(6.0);
    if ui.button(lang.text("Show Notes")).clicked() {
        app.run("ui.notes", json!({}));
    }
}

fn inspector_tab_label(app: &ScriptApp, i: usize) -> Tab {
    let lang = app.prefs.appearance.language;
    let badge = match i {
        INSPECTOR_NOTES => crate::links_ui::pending(app),
        INSPECTOR_AI => crate::ai_ui::badge(app),
        _ => 0,
    };
    Tab { label: lang.text(INSPECTOR_TABS[i]).to_string(), badge }
}

/// The right panel: tabs Scene, Character, Notes, AI.
pub fn inspector(app: &mut ScriptApp, ui: &mut Ui) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let panel = egui::Panel::right("inspector")
        .resizable(true)
        .default_size(app.prefs.layout.inspector_width as f32)
        .size_range(*crate::persist::PANEL_WIDTH.start() as f32..=*crate::persist::PANEL_WIDTH.end() as f32)
        .frame(
            egui::Frame::NONE
                .fill(t.panel)
                .inner_margin(egui::Margin { left: 12, right: 10, top: 10, bottom: 8 })
                .stroke(Stroke::new(1.0, t.chrome_line)),
        )
        .show(ui, |ui| {
            ui.label(RichText::new(lang.text("INSPECTOR")).size(11.0).strong().color(t.text_soft));
            ui.add_space(4.0);
            let tabs: Vec<Tab> = (0..INSPECTOR_TABS.len()).map(|i| inspector_tab_label(app, i)).collect();
            if let Some(i) = tab_strip(ui, &t, &tabs, app.inspector_tab) {
                app.flush_summary_draft();
                app.inspector_tab = i;
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match app.inspector_tab {
                INSPECTOR_SCENE => scene_tab(app, ui),
                INSPECTOR_CHARACTER => crate::bible_ui::inspector_tab(app, ui),
                INSPECTOR_NOTES => notes_tab(app, ui),
                _ => crate::ai_ui::inspector_tab(app, ui),
            });
        });
    remember_width(&mut app.prefs.layout.inspector_width, panel.response.rect.width());
}

/// Keep the width a panel has now, so the next run opens at the same size.
pub fn remember_width(stored: &mut f64, width: f32) {
    let w = f64::from(width).round();
    if w.is_finite() && (w - *stored).abs() >= 1.0 {
        *stored = w.clamp(*crate::persist::PANEL_WIDTH.start(), *crate::persist::PANEL_WIDTH.end());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_width_is_remembered_to_the_pixel_and_kept_in_range() {
        let mut w = 290.0;
        remember_width(&mut w, 290.4);
        assert_eq!(w, 290.0, "less than a pixel of drift is not a change");
        remember_width(&mut w, 291.0);
        assert_eq!(w, 291.0);
        remember_width(&mut w, 179.0);
        assert_eq!(w, 180.0, "min - 1");
        remember_width(&mut w, 521.0);
        assert_eq!(w, 520.0, "max + 1");
        remember_width(&mut w, f32::NAN);
        assert_eq!(w, 520.0, "NaN is ignored");
    }

    #[test]
    fn mode_ids_round_trip_and_unknown_ones_are_refused() {
        for m in Mode::ALL {
            assert_eq!(Mode::parse(m.id()), Some(m));
        }
        assert_eq!(Mode::parse("page"), None);
        assert_eq!(Mode::parse(""), None);
    }
}
