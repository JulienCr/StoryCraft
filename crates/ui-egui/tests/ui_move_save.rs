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

#[test]
fn the_palette_moves_the_caret_scene_up_and_down_and_greys_out_at_the_ends() {
    let mut app = ScriptApp::new(Session::new(Default::default()));
    app.prefs.appearance.language = Language::English;
    let file = scratch("palette").join("script.fountain");
    std::fs::write(&file, PLAIN).unwrap();
    app.execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    let entry = |app: &ScriptApp, label: &str| {
        scriptcraft_ui_egui::palette::commands(app).into_iter().find(|c| c.0.ends_with(label)).unwrap_or_else(|| panic!("no palette entry {label}"))
    };
    let headings = |app: &ScriptApp| app.session.script.scenes().iter().map(|s| s.heading.clone()).collect::<Vec<_>>();

    app.execute("scene.goto", json!({"index": 0})).unwrap();
    assert!(!entry(&app, "Move Scene Up").3, "the first scene cannot go up");
    let (_, id, params, enabled) = entry(&app, "Move Scene Down");
    assert!(enabled);
    app.execute(id, params).unwrap();
    assert_eq!(headings(&app), ["INT. GARDEN - DAY", "INT. KITCHEN - NIGHT", "EXT. STREET - DAY"]);
    let (_, id, params, enabled) = entry(&app, "Move Scene Up");
    assert!(enabled, "the kitchen is second now, and the caret followed it");
    app.execute(id, params).unwrap();
    assert_eq!(headings(&app)[0], "INT. KITCHEN - NIGHT");
}

#[test]
fn only_moved_comments_and_notes_are_counted() {
    use scriptcraft_ui_egui::save_report::moved_count;
    let mixed = json!({"normalizations": [
        {"kind": "boneyardsHoisted", "count": 2},
        {"kind": "inlineNotesMoved", "count": 1},
        {"kind": "verseBlanksDropped", "count": 5},
        {"kind": "hardLinesJoined", "count": 4},
        {"kind": "pageBreaksDropped", "count": 3},
    ]});
    assert_eq!(moved_count(&mixed), 3);
    let others = json!({"normalizations": [{"kind": "verseBlanksDropped", "count": 5}, {"kind": "pageBreaksDropped", "count": 3}]});
    assert_eq!(moved_count(&others), 0, "dropped lines and page breaks are not relocated comments");
    assert_eq!(moved_count(&json!({})), 0);
}
