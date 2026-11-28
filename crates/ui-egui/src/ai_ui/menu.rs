//! The assistant's entries in the Tools and View menus. Each has an entry in the command palette.

use egui::Ui;
use serde_json::json;
use storycraft_ai::settings::AiCeiling;

use crate::ScriptApp;
use crate::chrome::{check, item};

/// Tools › AI.
pub fn tools(app: &mut ScriptApp, ui: &mut Ui) {
    let lang = app.prefs.appearance.language;
    ui.separator();
    ui.menu_button(lang.text("AI"), |ui| {
        item(app, ui, "Ask the Assistant…", "ui.ai.ask", "");
        item(app, ui, "Cancel AI Request", "ui.ai.cancel", "");
        item(app, ui, "AI Settings…", "ui.ai.settings", "");
        ui.menu_button(lang.text("Project AI Mode"), |ui| {
            let current = app.ai.ceiling();
            ui.add_enabled_ui(app.session.has_project(), |ui| {
                check(app, ui, "Off", current == Some(AiCeiling::Off), "ai.ceiling.set", json!({"ceiling": "off"}));
                check(app, ui, "Local only", current == Some(AiCeiling::LocalOnly), "ai.ceiling.set", json!({"ceiling": "local_only"}));
                check(app, ui, "Allowed", current == Some(AiCeiling::Allowed), "ai.ceiling.set", json!({"ceiling": "allowed"}));
            });
        });
    });
}

/// View › Show AI-Written Text.
pub fn view(app: &mut ScriptApp, ui: &mut Ui) {
    let on = app.ai.provenance_on();
    check(app, ui, "Show AI-Written Text", on, "ui.ai.provenance", json!({}));
}
