//! Dialogs of an open `.storycraft` project: an autosave left by a run that stopped unexpectedly,
//! and the original copy kept after a save that rewrote the whole file (ADR-003 section 13).
//!
//! The pending states of opening and saving (busy file, diverged journal, outside edit) are part of
//! [`crate::fountain_dialogs`]: they stop a command the same way the lossless Fountain save does.

use std::path::PathBuf;

use crate::ScriptApp;

/// What the author already answered "later" or "keep it" to, per project folder.
#[derive(Default)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct State {
    hidden_offer: Option<PathBuf>,
    hidden_pristine: Option<PathBuf>,
}

#[cfg(target_arch = "wasm32")]
pub fn dialogs(_app: &mut ScriptApp, _ctx: &egui::Context) {}

/// Show whichever project dialog is due: one at a time.
#[cfg(not(target_arch = "wasm32"))]
pub fn dialogs(app: &mut ScriptApp, ctx: &egui::Context) {
    use scriptcraft_engine::fountain_file::native_summary;
    use serde_json::json;
    let lang = app.prefs.appearance.language;
    let Some(link) = app.session.project.clone() else { return };
    let root = link.root();
    if let Some(offer) = link.autosave_offer()
        && app.project_ui.hidden_offer.as_ref() != Some(&root)
    {
        let labels = [lang.text("Restore them").to_string(), lang.text("Discard them").to_string(), lang.text("Decide later").to_string()];
        let chosen = crate::fountain_dialogs::ask(
            &mut app.dialog_buttons,
            ctx,
            lang.text("Unsaved changes were found"),
            |ui| {
                ui.label(lang.format(
                    "StoryCraft kept {bytes} bytes of unsaved changes for this project after it stopped unexpectedly.",
                    &[("bytes", offer.bytes.to_string())],
                ));
                if !offer.native.is_empty() {
                    ui.label(lang.format(
                        "They include {list}, which a .fountain file cannot keep. Saving will ask before dropping them.",
                        &[("list", crate::fountain_dialogs::native_list(lang, native_summary(&offer.native)))],
                    ));
                }
                if offer.stale {
                    ui.label(lang.text("The project has changed since then: restoring them replaces what you see now."));
                }
            },
            &labels,
        );
        match chosen {
            Some(0) => app.run("project.restoreAutosave", json!({})),
            Some(1) => app.run("project.discardAutosave", json!({})),
            Some(_) => app.project_ui.hidden_offer = Some(root),
            None => {}
        }
        return;
    }
    if let Some(kept) = link.pristine()
        && app.project_ui.hidden_pristine.as_ref() != Some(&kept)
    {
        let labels = [lang.text("Keep it").to_string(), lang.text("Delete it").to_string()];
        let chosen = crate::fountain_dialogs::ask(
            &mut app.dialog_buttons,
            ctx,
            lang.text("The original is kept"),
            |ui| {
                ui.label(lang.format(
                    "That save rewrote the whole file. The original was copied to {path} first. Delete that copy now?",
                    &[("path", kept.display().to_string())],
                ));
            },
            &labels,
        );
        match chosen {
            Some(0) => app.project_ui.hidden_pristine = Some(kept),
            Some(_) => app.run("project.discardPristine", json!({})),
            None => {}
        }
    }
}
