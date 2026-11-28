//! A save that relocates comments or notes says so in the status line (SC-016a, ADR-002 A5).

use std::path::PathBuf;

use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use serde_json::json;

const COMMENTS: &str = include_str!("../../storycraft-corpus/fixtures/boneyard-notes.fountain");
const PLAIN: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nINT. GARDEN - DAY\n\nBirds.\n\nEXT. STREET - DAY\n\nRain.\n";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-move-save-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A window on a copy of `text`, the first scene moved to the end, then saved; returns the status line.
fn status_after_move_and_save(name: &str, text: &str, language: Language) -> String {
    let dir = scratch(name);
    let file = dir.join("script.fountain");
    std::fs::write(&file, text).unwrap();
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = true;
    app.prefs.appearance.language = language;
    app.execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    app.execute("scene.move", json!({"from": 0, "to": 2})).unwrap();
    app.execute("ui.save", json!({})).unwrap();
    app.status_message().unwrap_or_default().to_string()
}

#[test]
fn saving_after_a_move_tells_what_was_relocated() {
    let status = status_after_move_and_save("en", COMMENTS, Language::English);
    assert!(status.starts_with("Comments or notes moved in the file: 3"), "{status}");
    assert!(status.contains("Saved "), "the usual save line stays: {status}");
}

#[test]
fn the_report_is_in_the_interface_language() {
    let status = status_after_move_and_save("fr", COMMENTS, Language::French);
    assert!(status.starts_with("Commentaires ou notes déplacés dans le fichier\u{202f}: 3\u{202f}; "), "{status}");
    assert!(status.contains("enregistré"), "{status}");
}

#[test]
fn a_move_that_relocates_nothing_adds_no_report() {
    let status = status_after_move_and_save("plain", PLAIN, Language::English);
    assert!(status.starts_with("Saved "), "{status}");
    assert!(!status.contains("Comments or notes"), "{status}");
}
