//! The cast column: each speaking role in order of first cue, with its speeches and the scenes it
//! speaks in. A click on a role picks it: the ribbon and the matrix light up its scenes.

use egui::{Align2, FontId, RichText, Sense, Stroke, Ui, vec2};
use scriptcraft_engine::theatre_views::TheatreViews;
use serde_json::json;

use super::{jump_to_scene, role_color, scene_tag};
use crate::ScriptApp;
use crate::chrome::elide;

const ROW_H: f32 = 22.0;

/// Index of the role picked in the column, if it is still in the play.
pub(super) fn focus_index(app: &ScriptApp, v: &TheatreViews) -> Option<usize> {
    app.theatre_ui.focus.as_ref().and_then(|k| v.roles.iter().position(|r| &r.key == k))
}

/// The cast column docked at the right of the page area.
pub(super) fn panel(app: &mut ScriptApp, ui: &mut Ui, v: &TheatreViews) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let focus = focus_index(app, v);
    let mut picked: Option<usize> = None;
    let mut jump: Option<usize> = None;
    let mut hide = false;
    let mut rows = Vec::new();
    egui::Panel::right("theatre-cast")
        .resizable(true)
        .default_size(200.0)
        .size_range(170.0..=360.0)
        .frame(
            egui::Frame::NONE
                .fill(t.panel)
                .inner_margin(egui::Margin { left: 10, right: 10, top: 8, bottom: 6 })
                .stroke(Stroke::new(1.0, t.chrome_line)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(lang.text("CAST")).size(11.0).strong().color(t.text_soft));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    hide = ui.small_button("×").on_hover_text(lang.text("Hide this view")).clicked();
                });
            });
            ui.add_space(4.0);
            if v.roles.is_empty() {
                ui.label(RichText::new(lang.text("No speaking role yet.")).size(12.0).color(t.text_soft));
                return;
            }
            egui::ScrollArea::vertical().id_salt("theatre-cast-scroll").auto_shrink([false, false]).show(ui, |ui| {
                for (i, role) in v.roles.iter().enumerate() {
                    let on = focus == Some(i);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                    rows.push((i, r));
                    let fill = if on {
                        t.accent.gamma_multiply(0.16)
                    } else if resp.hovered() {
                        ui.visuals().widgets.hovered.weak_bg_fill
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let speeches = lang.count(role.speeches, "{n} speech", "{n} speeches");
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, format!("{} · {speeches}", role.name))
                    });
                    let p = ui.painter();
                    p.rect_filled(r, 5.0, fill);
                    p.circle_filled(r.left_center() + vec2(9.0, 0.0), 4.0, role_color(&t, i));
                    let count = p.text(r.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, &speeches, FontId::proportional(10.5), t.text_soft);
                    let room = ((count.left() - r.left() - 30.0) / 7.0).max(0.0) as usize;
                    p.text(r.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, elide(&role.name, room), FontId::proportional(12.5), t.text);
                    if resp.clicked() {
                        picked = Some(i);
                    }
                    if role.scenes.is_empty() {
                        continue;
                    }
                    let tags: Vec<String> = role.scenes.iter().filter_map(|s| v.scenes.get(*s)).map(|s| scene_tag(v, s)).collect();
                    if on {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(18.0);
                            for (tag, &scene) in tags.iter().zip(&role.scenes) {
                                let chip = egui::Button::new(RichText::new(tag).size(11.0)).small().frame(true);
                                if ui.add(chip).on_hover_text(v.scenes.get(scene).map_or("", |s| s.heading.as_str())).clicked() {
                                    jump = Some(scene);
                                }
                            }
                        });
                        ui.add_space(4.0);
                    } else {
                        let line = lang.format("Scenes {list}", &[("list", tags.join(", "))]);
                        let w = ((ui.available_width() - 20.0) / 5.8).max(0.0) as usize;
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            ui.label(RichText::new(elide(&line, w)).size(10.5).color(t.text_soft));
                        });
                    }
                }
            });
        });
    app.theatre_ui.hits.cast = rows;
    if let Some(i) = picked {
        let key = v.roles.get(i).map(|r| r.key.clone());
        app.theatre_ui.focus = if app.theatre_ui.focus == key { None } else { key };
    }
    if let Some(s) = jump {
        jump_to_scene(app, s);
    }
    if hide {
        app.run("ui.theatre.cast", json!({"on": false}));
    }
}
