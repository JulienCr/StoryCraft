//! The offer to turn `##` sections into scene headings (D-020): a banner above the page, the same
//! button on the Plan board and in the Navigator, and a menu entry. Nothing runs without a click.

use egui::{RichText, Ui};
use scriptcraft_engine::cmd::structure::{SectionsPlan, sections_plan};
use serde_json::{Value, json};

use crate::ScriptApp;

const COMMAND: &str = "structure.sectionsToScenes";
/// The label of the button and of the menu entry.
pub const ACTION: &str = "Turn the ## sections into scenes";

/// Whether the author said "not now" to the banner for the open document.
#[derive(Default)]
pub struct State {
    dismissed: bool,
}

/// The conversion that applies to the open script, if any.
pub fn plan(app: &ScriptApp) -> Option<SectionsPlan> {
    sections_plan(&app.session.script)
}

/// A button that runs the conversion; true when it was clicked.
pub fn button(app: &mut ScriptApp, ui: &mut Ui, label: &str) -> bool {
    let clicked = ui.button(app.prefs.appearance.language.text(label)).clicked();
    if clicked {
        app.run(COMMAND, json!({}));
    }
    clicked
}

/// The banner above the page, while the open script has `##` sections and no scene heading.
pub fn banner(app: &mut ScriptApp, ui: &mut Ui) {
    let Some(plan) = plan(app) else {
        app.sections_offer.dismissed = false;
        return;
    };
    if app.sections_offer.dismissed {
        return;
    }
    let (lang, t) = (app.prefs.appearance.language, app.tokens());
    let frame = egui::Frame::NONE.fill(t.panel).inner_margin(egui::Margin::symmetric(12, 8)).stroke(egui::Stroke::new(1.0, t.chrome_line));
    egui::Panel::top("sections-offer").frame(frame).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(lang.count(plan.scenes, "{n} section ##", "{n} sections ##")).strong().color(t.accent));
            ui.label(lang.text(
                "This text marks its scenes with `##` sections. StoryCraft does not count them as scenes (plan, sheets, moves). Turn them into scene headings?",
            ));
            button(app, ui, "Transform");
            if ui.button(lang.text("Not now")).clicked() {
                app.sections_offer.dismissed = true;
            }
        });
    });
}

/// After a command: a new document brings the banner back; a conversion says what it did.
pub fn after_command(app: &mut ScriptApp, id: &str, result: &Value) {
    if matches!(id, "file.open" | "file.load" | "file.import" | "file.new" | "file.sample" | "file.revert" | "template.new") {
        app.sections_offer.dismissed = false;
    }
    if id == COMMAND && result["dryRun"] != true {
        let n = result["scenes"].as_u64().map_or(0, |n| n as usize);
        let lang = app.prefs.appearance.language;
        app.set_status(lang.count(n, "{n} scene created. Ctrl+Z to undo.", "{n} scenes created. Ctrl+Z to undo."));
    }
}
