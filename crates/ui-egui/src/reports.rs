//! Reports view: characters, scenes and locations.

use egui::{RichText, Ui};
use scriptcraft_engine::reports;
use serde_json::json;

use crate::ScriptApp;

/// The one-line totals under the Reports heading, each count with its own singular or plural.
pub fn summary(lang: crate::i18n::Language, pages: usize, scenes: usize, characters: usize, words: usize) -> String {
    [
        lang.count(pages, "{n} page", "{n} pages"),
        lang.count(scenes, "{n} scene", "{n} scenes"),
        lang.count(characters, "{n} speaking character", "{n} speaking characters"),
        lang.count(words, "{n} word", "{n} words"),
    ]
    .join(" · ")
}

pub fn show(app: &mut ScriptApp, ui: &mut Ui) {
    let lang = app.prefs.appearance.language;
    let t = app.tokens();
    let l = app.session.layout();
    let chars = reports::characters(&app.session.script, &l);
    let scenes = reports::scenes(&app.session.script, &l);
    let locs = reports::locations(&app.session.script);
    let mut goto = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::NONE.fill(t.panel).inner_margin(24.0).corner_radius(8.0).outer_margin(18.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(lang.text("Reports"));
            ui.label(RichText::new(summary(lang, l.script_pages(), scenes.len(), chars.len(), app.session.script.word_count())).color(t.text_soft));
            ui.add_space(14.0);
            ui.label(RichText::new(lang.text("CHARACTERS")).strong().size(12.0).color(t.accent));
            egui::Grid::new("chars").striped(true).num_columns(5).spacing([24.0, 6.0]).show(ui, |ui| {
                for h in [lang.text("Character"), lang.text("Speeches"), lang.text("Words"), lang.text("Scenes"), lang.text("First page")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for c in &chars {
                    ui.label(&c.name);
                    ui.label(c.speeches.to_string());
                    ui.label(c.words.to_string());
                    ui.label(c.scenes.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", "));
                    ui.label(&c.first_page_label);
                    ui.end_row();
                }
            });
            ui.add_space(18.0);
            ui.label(RichText::new(lang.text("SCENES")).strong().size(12.0).color(t.accent));
            egui::Grid::new("scenes").striped(true).num_columns(5).spacing([24.0, 6.0]).show(ui, |ui| {
                for h in ["#", lang.text("Scene heading"), lang.text("Page"), lang.text("Length"), lang.text("Characters")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for s in &scenes {
                    ui.label(s.number.clone().unwrap_or_else(|| s.scene.to_string()));
                    if ui.link(&s.heading).clicked() {
                        goto = Some(s.scene - 1);
                    }
                    ui.label(&s.page_label);
                    ui.label(reports::eighths_label(s.eighths));
                    ui.label(s.characters.join(", "));
                    ui.end_row();
                }
            });
            ui.add_space(18.0);
            ui.label(RichText::new(lang.text("LOCATIONS")).strong().size(12.0).color(t.accent));
            egui::Grid::new("locs").striped(true).num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
                for h in [lang.text("Location"), lang.text("Scenes"), lang.text("Int / Ext")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for x in &locs {
                    ui.label(&x.location);
                    ui.label(x.scenes.to_string());
                    ui.label(match (x.interior, x.exterior) {
                        (true, true) => "INT/EXT",
                        (true, false) => "INT",
                        (false, true) => "EXT",
                        _ => "",
                    });
                    ui.end_row();
                }
            });
            crate::annotations::breakdown_section(app, ui, &mut goto);
        });
    });
    if let Some(i) = goto {
        app.run("scene.goto", json!({"index": i}));
        crate::split::show_page(app);
    }
}

#[cfg(test)]
mod tests {
    use super::summary;
    use crate::i18n::Language;

    #[test]
    fn the_totals_agree_in_number() {
        assert_eq!(summary(Language::English, 1, 1, 1, 1), "1 page · 1 scene · 1 speaking character · 1 word");
        assert_eq!(summary(Language::English, 2, 0, 3, 12), "2 pages · 0 scenes · 3 speaking characters · 12 words");
        assert_eq!(summary(Language::French, 1, 1, 1, 1), "1 page · 1 scène · 1 personnage parlant · 1 mot");
        assert_eq!(summary(Language::French, 0, 2, 2, 9), "0 page · 2 scènes · 2 personnages parlants · 9 mots");
    }
}
