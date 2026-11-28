//! « Qui est en scène ? »: roles down the side, scenes across, a filled cell where the role speaks.
//! A click on a column goes to that scene; a click on a name picks the role, as in the cast column.

use egui::{Align2, FontId, Id, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use scriptcraft_engine::theatre_views::TheatreViews;
use serde_json::json;

use super::{jump_to_scene, role_color, scene_tag};
use crate::ScriptApp;
use crate::chrome::elide;

const NAME_W: f32 = 150.0;
const COL_W: f32 = 24.0;
const ROW_H: f32 = 18.0;
const ACT_H: f32 = 14.0;
const HEAD_H: f32 = 16.0;
const GROUP_GAP: f32 = 6.0;
/// Rows shown before the matrix scrolls vertically.
const MAX_ROWS: usize = 8;

/// The matrix docked under the page area.
pub(super) fn panel(app: &mut ScriptApp, ui: &mut Ui, v: &TheatreViews) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let focus = super::cast::focus_index(app, v);
    let body = ACT_H + HEAD_H + v.roles.len().clamp(1, MAX_ROWS) as f32 * ROW_H;
    let mut columns: Vec<(usize, Rect)> = Vec::new();
    let (mut go, mut picked, mut hide) = (None, None, false);
    egui::Panel::bottom("theatre-stage")
        .resizable(false)
        .exact_size(body + 46.0)
        .frame(
            egui::Frame::NONE
                .fill(t.panel)
                .inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 4 })
                .stroke(Stroke::new(1.0, t.chrome_line)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(lang.text("Who Is on Stage?").to_uppercase()).size(11.0).strong().color(t.text_soft));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    hide = ui.small_button("×").on_hover_text(lang.text("Hide this view")).clicked();
                });
            });
            if v.roles.is_empty() || v.scenes.is_empty() {
                ui.label(RichText::new(lang.text("No scenes yet: add a scene heading.")).size(12.0).color(t.text_soft));
                return;
            }
            let total = ACT_H + HEAD_H + v.roles.len() as f32 * ROW_H;
            egui::ScrollArea::vertical().id_salt("theatre-stage-v").max_height(body).auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (names, _) = ui.allocate_exact_size(vec2(NAME_W, total), Sense::hover());
                    for (i, role) in v.roles.iter().enumerate() {
                        let r = Rect::from_min_size(pos2(names.left(), names.top() + ACT_H + HEAD_H + i as f32 * ROW_H), vec2(NAME_W - 6.0, ROW_H));
                        let resp = ui.interact(r, Id::new(("theatre-stage-name", i)), Sense::click());
                        if focus == Some(i) {
                            ui.painter().rect_filled(r, 4.0, t.accent.gamma_multiply(0.16));
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
                        }
                        ui.painter().circle_filled(r.left_center() + vec2(8.0, 0.0), 3.5, role_color(&t, i));
                        ui.painter().text(
                            r.left_center() + vec2(18.0, 0.0),
                            Align2::LEFT_CENTER,
                            elide(&role.name, 18),
                            FontId::proportional(11.5),
                            t.text,
                        );
                        if resp.clicked() {
                            picked = Some(i);
                        }
                    }
                    egui::ScrollArea::horizontal().id_salt("theatre-stage-h").auto_shrink([false, false]).show(ui, |ui| {
                        let width: f32 =
                            v.acts.iter().map(|a| a.scenes.len() as f32 * COL_W).sum::<f32>() + GROUP_GAP * v.acts.len().saturating_sub(1) as f32;
                        let (area, _) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
                        let clip = ui.clip_rect();
                        for i in (0..v.roles.len()).filter(|i| i % 2 == 1 || focus == Some(*i)) {
                            let strip = Rect::from_min_size(pos2(area.left(), area.top() + ACT_H + HEAD_H + i as f32 * ROW_H), vec2(width, ROW_H));
                            let fill = if focus == Some(i) { t.accent.gamma_multiply(0.12) } else { t.card.gamma_multiply(0.7) };
                            ui.painter().rect_filled(strip, 0.0, fill);
                        }
                        let mut x = area.left();
                        for act in &v.acts {
                            let w = act.scenes.len() as f32 * COL_W;
                            let band = Rect::from_min_size(pos2(x, area.top()), vec2(w, ACT_H - 2.0));
                            if w > 0.0 && band.right() >= clip.left() && band.left() <= clip.right() {
                                let color = act
                                    .point
                                    .and_then(|n| app.session.script.structure_point(n))
                                    .map_or(t.accent, |p| crate::outline::point_color(p, t.accent));
                                ui.painter().rect_filled(band, 3.0, color.gamma_multiply(0.2));
                                let title = act.title.clone().unwrap_or_default().to_uppercase();
                                let fits = ((w - 8.0) / 6.0).max(0.0) as usize;
                                if fits >= 3 && !title.is_empty() {
                                    ui.painter().text(
                                        band.left_center() + vec2(5.0, 0.0),
                                        Align2::LEFT_CENTER,
                                        elide(&title, fits),
                                        FontId::proportional(9.5),
                                        t.text,
                                    );
                                }
                            }
                            for (k, &si) in act.scenes.iter().enumerate() {
                                let Some(scene) = v.scenes.get(si) else { continue };
                                let col = Rect::from_min_size(pos2(x + k as f32 * COL_W, area.top() + ACT_H), vec2(COL_W, total - ACT_H));
                                if col.right() < clip.left() || col.left() > clip.right() {
                                    continue;
                                }
                                columns.push((si, col));
                                let resp = ui.interact(col, Id::new(("theatre-stage-col", si)), Sense::click());
                                let present = focus.is_some_and(|f| scene.cast.iter().any(|c| c.role == f));
                                let p = ui.painter();
                                if resp.hovered() || present {
                                    p.rect_filled(col, 0.0, t.accent.gamma_multiply(if resp.hovered() { 0.18 } else { 0.1 }));
                                }
                                p.text(
                                    pos2(col.center().x, col.top() + HEAD_H / 2.0),
                                    Align2::CENTER_CENTER,
                                    &scene.label,
                                    FontId::monospace(9.5),
                                    t.text_soft,
                                );
                                for c in &scene.cast {
                                    let cell = Rect::from_min_size(
                                        col.min + vec2(2.0, HEAD_H + c.role as f32 * ROW_H + 2.0),
                                        vec2(COL_W - 4.0, ROW_H - 4.0),
                                    );
                                    let dim = focus.is_some_and(|f| f != c.role);
                                    p.rect_filled(cell, 3.0, role_color(&t, c.role).gamma_multiply(if dim { 0.4 } else { 0.9 }));
                                }
                                let tag = scene_tag(v, scene);
                                let hover_y = ui.input(|i| i.pointer.hover_pos()).map(|q| q.y);
                                resp.clone().on_hover_ui(|ui| {
                                    ui.label(RichText::new(format!("{tag} · {}", scene.heading)).strong());
                                    let row = hover_y.map(|y| ((y - col.top() - HEAD_H) / ROW_H).floor()).filter(|r| *r >= 0.0).map(|r| r as usize);
                                    if let Some(role) = row.and_then(|r| v.roles.get(r)) {
                                        let n = scene.cast.iter().find(|c| Some(c.role) == row).map_or(0, |c| c.speeches);
                                        let text = if n > 0 {
                                            lang.count(n, "{n} speech", "{n} speeches")
                                        } else {
                                            lang.text("Does not speak here").to_string()
                                        };
                                        ui.label(RichText::new(format!("{} · {text}", role.name)).size(11.5));
                                    }
                                });
                                if resp.clicked() {
                                    go = Some(si);
                                }
                            }
                            x += w + GROUP_GAP;
                        }
                    });
                });
            });
        });
    app.theatre_ui.hits.stage = columns;
    if let Some(i) = picked {
        let key = v.roles.get(i).map(|r| r.key.clone());
        app.theatre_ui.focus = if app.theatre_ui.focus == key { None } else { key };
    }
    if let Some(s) = go {
        jump_to_scene(app, s);
    }
    if hide {
        app.run("ui.theatre.stage", json!({"on": false}));
    }
}
