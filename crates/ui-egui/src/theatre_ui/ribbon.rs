//! The ribbon: acts as groups above a strip of scene cells, each cell listing who speaks in it.

use egui::{Align, Align2, FontId, Id, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use scriptcraft_engine::theatre_views::TheatreViews;

use super::{abbreviation, jump_to_scene, role_color, scene_tag};
use crate::ScriptApp;
use crate::chrome::elide;

const CELL_W: f32 = 80.0;
const CELL_H: f32 = 44.0;
const GAP: f32 = 4.0;
const GROUP_GAP: f32 = 10.0;
const BAND_H: f32 = 16.0;
/// Roles named in a cell: three to a row, two rows; the sixth place says how many more there are.
const SHOWN_ROLES: usize = 6;

enum Go {
    Scene(usize),
    Act(usize),
}

/// The ribbon docked above the page area.
pub(super) fn panel(app: &mut ScriptApp, ui: &mut Ui, v: &TheatreViews) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let cur = app.session.script.scene_of(app.session.sel.focus.para);
    let follow = app.theatre_ui.followed != cur;
    let focus = super::cast::focus_index(app, v);
    let mut cells: Vec<(usize, Rect)> = Vec::new();
    let mut highlighted: Option<usize> = None;
    let mut go: Option<Go> = None;
    egui::Panel::top("theatre-ribbon")
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(t.panel)
                .inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 4 })
                .stroke(Stroke::new(1.0, t.chrome_line)),
        )
        .show(ui, |ui| {
            if v.scenes.is_empty() {
                ui.label(RichText::new(lang.text("No scenes yet: add a scene heading.")).size(12.0).color(t.text_soft));
                return;
            }
            egui::ScrollArea::horizontal().id_salt("theatre-ribbon-scroll").auto_shrink([false, true]).show(ui, |ui| {
                let width: f32 = v.acts.iter().map(|a| group_width(a.scenes.len())).sum::<f32>() + GROUP_GAP * v.acts.len().saturating_sub(1) as f32;
                let (area, _) = ui.allocate_exact_size(vec2(width, BAND_H + 3.0 + CELL_H), Sense::hover());
                let clip = ui.clip_rect();
                let mut x = area.left();
                for (a, act) in v.acts.iter().enumerate() {
                    let w = group_width(act.scenes.len());
                    let band = Rect::from_min_size(pos2(x, area.top()), vec2(w, BAND_H));
                    if !(band.right() < clip.left() || band.left() > clip.right()) {
                        let color = act
                            .point
                            .and_then(|n| app.session.script.structure_point(n))
                            .map_or(t.accent, |p| crate::outline::point_color(p, t.accent));
                        let resp = ui.interact(band, Id::new(("theatre-act", a)), Sense::click());
                        let fill = color.gamma_multiply(if resp.hovered() { 0.34 } else { 0.18 });
                        ui.painter().rect_filled(band, 3.0, fill);
                        ui.painter().rect_filled(Rect::from_min_size(band.min, vec2(3.0, BAND_H)), 1.5, color);
                        let title = act.title.clone().unwrap_or_else(|| lang.text("Before the first act").to_string());
                        let fits = ((w - 12.0) / 6.5).max(0.0) as usize;
                        if fits >= 3 {
                            ui.painter().text(
                                band.left_center() + vec2(8.0, 0.0),
                                Align2::LEFT_CENTER,
                                elide(&title.to_uppercase(), fits),
                                FontId::proportional(10.5),
                                t.text,
                            );
                        }
                        if let (Some(n), true) = (act.point, resp.clicked()) {
                            go = Some(Go::Act(n));
                        }
                    }
                    for (k, &si) in act.scenes.iter().enumerate() {
                        let Some(scene) = v.scenes.get(si) else { continue };
                        let r = Rect::from_min_size(pos2(x + k as f32 * (CELL_W + GAP), area.top() + BAND_H + 3.0), vec2(CELL_W, CELL_H));
                        let current = cur == Some(si);
                        if current && follow && !clip.contains_rect(r) {
                            ui.scroll_to_rect(r, Some(Align::Center));
                        }
                        if r.right() < clip.left() || r.left() > clip.right() {
                            continue;
                        }
                        cells.push((si, r));
                        if current {
                            highlighted = Some(si);
                        }
                        let resp = ui.interact(r, Id::new(("theatre-cell", si)), Sense::click());
                        let present = focus.is_some_and(|f| scene.cast.iter().any(|c| c.role == f));
                        let fill = if present {
                            t.accent.gamma_multiply(0.3)
                        } else if current {
                            t.accent.gamma_multiply(0.14)
                        } else if resp.hovered() {
                            ui.visuals().widgets.hovered.weak_bg_fill
                        } else {
                            t.card
                        };
                        let p = ui.painter();
                        p.rect_filled(r, 5.0, fill);
                        let edge = if current { Stroke::new(2.0, t.accent) } else { Stroke::new(0.6, t.paper_edge) };
                        p.rect_stroke(r, 5.0, edge, StrokeKind::Inside);
                        p.text(
                            r.left_top() + vec2(6.0, 4.0),
                            Align2::LEFT_TOP,
                            &scene.label,
                            FontId::monospace(11.0),
                            if current { t.accent } else { t.text },
                        );
                        for (n, c) in scene.cast.iter().enumerate() {
                            let (row, col) = (n / 3, n % 3);
                            let at = r.left_top() + vec2(6.0 + col as f32 * 24.0, 19.0 + row as f32 * 12.0);
                            if n + 1 == SHOWN_ROLES && scene.cast.len() > SHOWN_ROLES {
                                let more = format!("+{}", scene.cast.len() - n);
                                p.text(at, Align2::LEFT_TOP, more, FontId::proportional(9.5), t.text_soft);
                                break;
                            }
                            let dim = focus.is_some_and(|f| f != c.role);
                            let color = role_color(&t, c.role).gamma_multiply(if dim { 0.45 } else { 1.0 });
                            let name = v.roles.get(c.role).map_or(String::new(), |role| abbreviation(&role.name));
                            p.text(at, Align2::LEFT_TOP, name, FontId::proportional(9.5), color);
                        }
                        let heading = scene.heading.clone();
                        let tag = scene_tag(v, scene);
                        resp.clone().on_hover_ui(|ui| {
                            ui.label(RichText::new(format!("{tag} · {heading}")).strong());
                            for c in &scene.cast {
                                if let Some(role) = v.roles.get(c.role) {
                                    let n = lang.count(c.speeches, "{n} speech", "{n} speeches");
                                    ui.label(RichText::new(format!("{} · {n}", role.name)).size(11.5).color(role_color(&t, c.role)));
                                }
                            }
                        });
                        if resp.clicked() {
                            go = Some(Go::Scene(si));
                        }
                    }
                    x += w + GROUP_GAP;
                }
            });
        });
    app.theatre_ui.hits.ribbon = cells;
    app.theatre_ui.hits.current = highlighted;
    app.theatre_ui.followed = cur;
    match go {
        Some(Go::Scene(i)) => jump_to_scene(app, i),
        Some(Go::Act(n)) => crate::focus::select_point(app, n, crate::focus::Reveal::None),
        None => {}
    }
}

fn group_width(scenes: usize) -> f32 {
    let n = scenes.max(1) as f32;
    n * CELL_W + (n - 1.0) * GAP
}
