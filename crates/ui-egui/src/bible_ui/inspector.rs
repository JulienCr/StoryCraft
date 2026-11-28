//! The Character tab of the Inspector (mock-up A-02, right): the character under the caret or the
//! sheet on screen, with its appearances, its lines and the notes on them.

use egui::{Align, Layout, RichText, Ui};
use scriptcraft_doc::{Element, Script, character_name};
use serde_json::json;
use storycraft_bible::{Bible, Character, EntityKind, EntityRef, SceneAppearance};

use super::navigator::create_from_cue;
use super::{loaded, open_sheet, status_badge};
use crate::ScriptApp;
use crate::i18n::Language;
use crate::shell::Mode;
use crate::theme::Tokens;

/// What the tab worked out for one character, read again when the script or the bible moves.
#[derive(Default)]
pub(crate) struct Cache {
    key: Option<(u64, Option<u64>, String)>,
    appearances: Vec<SceneAppearance>,
    notes: usize,
}

/// Who the tab is about.
enum Subject {
    Sheet(String),
    Place(String),
    /// A cue whose name has no sheet.
    Unknown(String),
    Nobody,
}

/// The name of the speaker at paragraph `para`: its own when it is a cue, else the cue above it.
fn speaker_at(script: &Script, para: usize) -> Option<String> {
    for i in (0..=para).rev() {
        let p = script.paras.get(i)?;
        match p.element {
            Element::Character => return Some(character_name(&p.text)).filter(|n| !n.is_empty()),
            Element::Dialogue | Element::Parenthetical => continue,
            _ => return None,
        }
    }
    None
}

fn subject(app: &ScriptApp, bible: &Bible) -> Subject {
    let selected = |s: &EntityRef| match s.kind {
        EntityKind::Character => Subject::Sheet(s.id.clone()),
        EntityKind::Location => Subject::Place(s.id.clone()),
    };
    let chosen = app.bible_ui.selected.as_ref();
    if crate::shell::mode(app) == Mode::Bible
        && let Some(s) = chosen
    {
        return selected(s);
    }
    if let Some(name) = speaker_at(&app.session.script, app.session.sel.focus.para) {
        return match bible.resolve_name(&name) {
            Some(c) => Subject::Sheet(c.id.clone()),
            None => Subject::Unknown(name),
        };
    }
    chosen.map_or(Subject::Nobody, selected)
}

/// Cues per scene, and the notes on the character's cues and on the speeches that follow them.
fn read(script: &Script, bible: &Bible, id: &str) -> (Vec<SceneAppearance>, usize) {
    let mut notes = 0;
    let mut speaking = false;
    for p in &script.paras {
        match p.element {
            Element::Character => speaking = bible.resolve_cue(&p.text).is_some_and(|c| c.id == id),
            Element::Dialogue | Element::Parenthetical => {}
            _ => speaking = false,
        }
        if speaking {
            notes += p.notes.len();
        }
    }
    (bible.scenes_of_character(script, id), notes)
}

fn refresh(app: &mut ScriptApp, bible: &Bible, id: &str) {
    let key = (app.session.revision(), app.session.bible_key().map(|k| k.2), id.to_string());
    if app.bible_ui.inspector.key.as_ref() == Some(&key) {
        return;
    }
    let (appearances, notes) = read(&app.session.script, bible, id);
    app.bible_ui.inspector = Cache { key: Some(key), appearances, notes };
}

pub(crate) fn tab(app: &mut ScriptApp, ui: &mut Ui) {
    let (t, lang) = (app.tokens(), app.prefs.appearance.language);
    if !app.session.has_project() {
        ui.label(RichText::new(lang.text("The bible needs a project")).strong());
        ui.add_space(2.0);
        ui.label(RichText::new(lang.text("Characters and places are kept in an enriched project.")).size(12.0).color(t.text_soft));
        ui.add_space(6.0);
        if ui.button(lang.text("Create Enriched Project…")).clicked() {
            app.run("ui.createProject", json!({}));
        }
        return;
    }
    let Some(bible) = loaded(app) else {
        ui.label(RichText::new(lang.text("Reading the bible…")).color(t.text_soft));
        return;
    };
    match subject(app, &bible) {
        Subject::Sheet(id) => match bible.character(&id).cloned() {
            Some(c) => character(app, ui, &t, lang, &c),
            None => hint(ui, &t, lang),
        },
        Subject::Place(id) => match bible.location(&id).cloned() {
            Some(l) => place(app, ui, &t, lang, &l),
            None => hint(ui, &t, lang),
        },
        Subject::Unknown(name) => {
            ui.label(RichText::new(name.clone()).size(15.0).strong());
            ui.label(RichText::new(lang.text("This name has no sheet in the bible.")).size(12.0).color(t.text_soft));
            ui.add_space(6.0);
            if ui.button(lang.text("Create the sheet")).clicked() {
                create_from_cue(app, &name);
            }
        }
        Subject::Nobody => hint(ui, &t, lang),
    }
}

fn hint(ui: &mut Ui, t: &Tokens, lang: Language) {
    ui.label(RichText::new(lang.text("Put the caret on a character's cue, or choose a sheet in the Navigator.")).color(t.text_soft));
}

/// A label on the left and its value in a box on the right, as in the mock-up.
fn figure(ui: &mut Ui, t: &Tokens, label: &str, value: usize) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            egui::Frame::NONE
                .stroke(egui::Stroke::new(1.0, t.chrome_line))
                .corner_radius(crate::theme::RADIUS)
                .inner_margin(egui::Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.set_min_width(60.0);
                    ui.label(value.to_string());
                });
        });
    });
}

fn character(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, c: &Character) {
    if let Some(bible) = loaded(app) {
        refresh(app, &bible, &c.id);
    }
    ui.label(RichText::new(&c.name).size(16.0).strong());
    ui.horizontal(|ui| {
        status_badge(ui, t, lang, &c.standing);
    });
    if !c.aliases.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new(c.aliases.join(" · ")).size(12.0).color(t.text_soft));
    }
    ui.add_space(8.0);
    ui.label(RichText::new(lang.text("Appearances")).strong());
    let scenes = app.session.script.scenes();
    let appearances = app.bible_ui.inspector.appearances.clone();
    if appearances.is_empty() {
        ui.label(RichText::new(lang.text("No cue yet.")).size(12.0).color(t.text_soft));
    }
    ui.horizontal_wrapped(|ui| {
        for a in &appearances {
            let number = scenes.get(a.scene_index).and_then(|s| s.number.clone()).unwrap_or_else(|| (a.scene_index + 1).to_string());
            let chip = egui::Button::new(RichText::new(lang.format("Sc.{n}", &[("n", number)])).size(12.0))
                .fill(t.accent.gamma_multiply(if t.dark { 0.25 } else { 0.12 }))
                .corner_radius(10.0);
            if ui.add(chip).on_hover_text(lang.format("{n} cues in this scene", &[("n", a.cues.to_string())])).clicked() {
                app.run("scene.goto", json!({"index": a.scene_index}));
                crate::split::show_page(app);
            }
        }
    });
    ui.add_space(8.0);
    let lines: usize = appearances.iter().map(|a| a.cues).sum();
    figure(ui, t, lang.text("Lines"), lines);
    ui.add_space(4.0);
    figure(ui, t, lang.text("Linked notes"), app.bible_ui.inspector.notes);
    ui.add_space(10.0);
    if ui.button(lang.text("Open in the Bible")).clicked() {
        open_sheet(app, EntityRef::character(&c.id));
    }
}

fn place(app: &mut ScriptApp, ui: &mut Ui, t: &Tokens, lang: Language, l: &storycraft_bible::Location) {
    ui.label(RichText::new(&l.name).size(16.0).strong());
    ui.horizontal(|ui| {
        ui.label(RichText::new(lang.text("Place")).size(12.0).color(t.text_soft));
        status_badge(ui, t, lang, &l.standing);
    });
    if !l.description.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(&l.description).size(12.5));
    }
    ui.add_space(10.0);
    if ui.button(lang.text("Open in the Bible")).clicked() {
        open_sheet(app, EntityRef::location(&l.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script() -> Script {
        let mut s = Script::new();
        s.paras.clear();
        for (element, text) in [
            (Element::SceneHeading, "INT. CUISINE - JOUR"),
            (Element::Action, "Clara coupe des oignons."),
            (Element::Character, "CLARA (V.O.)"),
            (Element::Parenthetical, "(bas)"),
            (Element::Dialogue, "Tu viens ?"),
            (Element::Action, "Un silence."),
        ] {
            s.paras.push(scriptcraft_doc::Para::new(element, text));
        }
        s
    }

    #[test]
    fn the_speaker_is_the_cue_above_the_speech_and_nobody_in_action() {
        let s = script();
        assert_eq!(speaker_at(&s, 2).as_deref(), Some("CLARA"), "on the cue");
        assert_eq!(speaker_at(&s, 3).as_deref(), Some("CLARA"), "on the parenthetical");
        assert_eq!(speaker_at(&s, 4).as_deref(), Some("CLARA"), "on the dialogue");
        assert_eq!(speaker_at(&s, 5), None, "on the action after it");
        assert_eq!(speaker_at(&s, 1), None);
        assert_eq!(speaker_at(&s, 99), None, "past the end");
    }
}
