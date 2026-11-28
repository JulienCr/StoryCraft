//! The Characters tab of the Navigator: the bible's characters, its places, what was deleted, and the
//! names the script speaks for that have no sheet yet.

use std::collections::HashSet;

use egui::{Align, Layout, RichText, Sense, TextEdit, Ui, vec2};
use storycraft_bible::{Bible, Character, EntityKind, EntityRef, EntryKind, Standing, alias_key};

use super::sheet::{sorted_characters, sorted_locations, start_create};
use super::{act, hinted, loaded, mint_id, open_sheet};
use crate::ScriptApp;
use crate::theme::Tokens;

#[derive(Default)]
pub(crate) struct Filter {
    text: String,
    /// Cue names with no sheet, read at (script revision, side-row epoch).
    uncovered: Option<((u64, Option<u64>), Vec<String>)>,
}

/// `Title Case` for a cue written in capitals: « LA COMTESSE » becomes « La Comtesse ».
pub(crate) fn title_case(cue: &str) -> String {
    cue.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map_or_else(String::new, |f| f.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The names the script's cues speak for that match no live sheet, once each, in script order.
fn uncovered(app: &mut ScriptApp, bible: &Bible) -> Vec<String> {
    let key = (app.session.revision(), app.session.bible_key().map(|k| k.2));
    if let Some((k, names)) = &app.bible_ui.navigator.uncovered
        && *k == key
    {
        return names.clone();
    }
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for p in app.session.script.paras.iter().filter(|p| p.element == scriptcraft_doc::Element::Character) {
        let name = scriptcraft_doc::character_name(&p.text);
        if name.is_empty() || bible.resolve_name(&name).is_some() {
            continue;
        }
        if seen.insert(alias_key(&name).unwrap_or_else(|_| name.to_lowercase())) {
            names.push(name);
        }
    }
    app.bible_ui.navigator.uncovered = Some((key, names.clone()));
    names
}

fn matches(filter: &str, name: &str, aliases: &[String]) -> bool {
    let f = filter.trim().to_lowercase();
    f.is_empty() || std::iter::once(name).chain(aliases.iter().map(String::as_str)).any(|n| n.to_lowercase().contains(&f))
}

/// One clickable line: a status dot, the name, highlighted when it is the sheet on screen.
fn line(ui: &mut Ui, t: &Tokens, name: &str, standing: &Standing, on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let fill = if on {
        t.accent.gamma_multiply(0.16)
    } else if resp.hovered() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, 5.0, fill);
    let dot = if standing.status == storycraft_bible::CanonStatus::Canonical { t.card_band[1] } else { t.warn };
    ui.painter().circle_filled(r.left_center() + vec2(12.0, 0.0), 4.0, dot);
    ui.painter().text(
        r.left_center() + vec2(26.0, 0.0),
        egui::Align2::LEFT_CENTER,
        crate::chrome::elide(name, ((r.width() - 34.0) / 7.0) as usize),
        egui::FontId::proportional(13.0),
        if on { t.accent } else { t.text },
    );
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Draw the tab. `false`, drawing nothing, when no bible is open: the caller lists the script's cues instead.
pub(crate) fn tab(app: &mut ScriptApp, ui: &mut Ui) -> bool {
    let Some(bible) = loaded(app) else { return false };
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    let mut filter = std::mem::take(&mut app.bible_ui.navigator.text);
    hinted(ui, TextEdit::singleline(&mut filter).id_salt("bible-nav-filter").desired_width(f32::INFINITY), lang.text("Search…"));
    app.bible_ui.navigator.text = filter.clone();
    ui.add_space(4.0);
    let selected = app.bible_ui.selected.clone();
    let on = |r: &EntityRef| selected.as_ref() == Some(r);

    for c in sorted_characters(&bible).into_iter().filter(|c| matches(&filter, &c.name, &c.aliases)) {
        let r = EntityRef::character(&c.id);
        if line(ui, &t, &c.name, &c.standing, on(&r)).clicked() {
            open_sheet(app, r);
        }
    }
    let places: Vec<_> = sorted_locations(&bible).into_iter().filter(|l| matches(&filter, &l.name, &l.aliases)).collect();
    let header = RichText::new(lang.text("PLACES")).size(11.0).strong().color(t.text_soft);
    egui::CollapsingHeader::new(header).id_salt("bible-nav-places").default_open(true).show(ui, |ui| {
        for l in places {
            let r = EntityRef::location(&l.id);
            if line(ui, &t, &l.name, &l.standing, on(&r)).clicked() {
                open_sheet(app, r);
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(lang.text("+ Character")).clicked() {
            start_create(app, EntityKind::Character);
            crate::shell::set_mode(app, crate::shell::Mode::Bible);
        }
        if ui.button(lang.text("+ Place")).clicked() {
            start_create(app, EntityKind::Location);
            crate::shell::set_mode(app, crate::shell::Mode::Bible);
        }
    });
    without_sheet(app, ui, &t, &bible);
    deleted(app, ui, &t, &bible);
    true
}

fn without_sheet(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, bible: &Bible) {
    let lang = app.prefs.appearance.language;
    let names = uncovered(app, bible);
    if names.is_empty() {
        return;
    }
    ui.add_space(10.0);
    ui.label(RichText::new(lang.text("IN THE SCRIPT, WITHOUT A SHEET")).size(11.0).strong().color(t.text_soft));
    for name in names {
        ui.horizontal(|ui| {
            ui.label(&name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(lang.text("Create the sheet")).clicked() {
                    create_from_cue(app, &name);
                }
            });
        });
    }
}

/// A sheet for a name the script already speaks for, opened in the Bible mode.
pub(crate) fn create_from_cue(app: &mut ScriptApp, cue: &str) {
    let id = mint_id("c");
    let made = EntityRef::character(&id);
    let mut sheet = Character::new(id, title_case(cue));
    sheet.standing = super::typed_standing(app, false);
    if act(app, |b| b.create_character(sheet), Some(made.clone())) {
        open_sheet(app, made);
    }
}

fn deleted(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, bible: &Bible) {
    let lang = app.prefs.appearance.language;
    let mut gone: Vec<(String, EntityRef)> = bible
        .retired_characters()
        .filter(|c| c.merged_into.is_none() && c.scope.is_none())
        .map(|c| (c.name.clone(), EntityRef::character(&c.id)))
        .chain(app.bible_ui.deleted_locations.iter().map(|l| (l.name.clone(), EntityRef::location(&l.id))))
        .collect();
    if gone.is_empty() {
        return;
    }
    gone.sort();
    ui.add_space(10.0);
    let header = RichText::new(lang.format("DELETED ({n})", &[("n", gone.len().to_string())])).size(11.0).strong().color(t.text_soft);
    egui::CollapsingHeader::new(header).id_salt("bible-nav-deleted").default_open(false).show(ui, |ui| {
        for (name, r) in gone {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&name).color(t.text_soft));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(lang.text("Restore")).clicked() {
                        let plan = |b: &Bible| match r.kind {
                            EntityKind::Character => b.restore_character(&r.id),
                            EntityKind::Location => b.restore(EntryKind::Location, &r.id),
                        };
                        if act(app, plan, Some(r.clone())) {
                            open_sheet(app, r.clone());
                        }
                    }
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cue_in_capitals_becomes_a_name() {
        assert_eq!(title_case("LA COMTESSE"), "La Comtesse");
        assert_eq!(title_case("  marc-antoine "), "Marc-antoine");
        assert_eq!(title_case(""), "");
        assert_eq!(title_case("ÉLISE"), "Élise");
    }

    #[test]
    fn the_filter_looks_in_names_and_aliases_without_case() {
        assert!(matches("", "Clara", &[]));
        assert!(matches("CLA", "Clara", &[]));
        assert!(matches("mada", "La Comtesse", &["Madame de Valmont".to_string()]));
        assert!(!matches("zed", "Clara", &["Clarisse".to_string()]));
    }
}
