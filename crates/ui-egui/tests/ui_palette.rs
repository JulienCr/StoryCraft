//! The Ctrl+K command palette (SC-011c), driven through the headless window.

use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::{ScriptApp, UI_COMMANDS};
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const NIGHT: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n";

fn harness(app: ScriptApp) -> Window {
    egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    )
}

fn step(h: &mut Window, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

/// A window on a saved script, in French, with an unsaved edit.
fn dirty_window(name: &str) -> (Window, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-palette-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut app = ScriptApp::new(Session::new(Default::default()));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = Language::French;
    let mut h = harness(app);
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    let last = h.state().session.script.paras.len() - 1;
    let end = h.state().session.script.paras[last].text.len();
    h.state_mut().session.sel = scriptcraft_engine::Selection::caret(scriptcraft_doc::Pos::new(last, end));
    h.state_mut().execute("text.insert", json!({"text": " EDITED"})).unwrap();
    step(&mut h, 2);
    assert!(h.state().session.dirty);
    (h, file)
}

fn key(h: &mut Window, key: Key, modifiers: Modifiers) {
    h.state_mut().synthetic.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
    step(h, 3);
}

fn type_text(h: &mut Window, text: &str) {
    h.state_mut().synthetic.push(Event::Text(text.to_string()));
    step(h, 3);
}

fn open_palette(h: &mut Window) {
    key(h, Key::K, Modifiers::COMMAND);
    assert!(h.state().palette.is_open(), "Ctrl+K opens the palette");
}

fn script_text(h: &Window) -> String {
    h.state().session.script.paras.iter().map(|p| p.text.clone()).collect::<Vec<_>>().join("\n")
}

fn cleanup(file: &std::path::Path) {
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn typing_enreg_then_enter_runs_file_save() {
    let (mut h, file) = dirty_window("save");
    assert!(!std::fs::read_to_string(&file).unwrap().contains("EDITED"));
    open_palette(&mut h);
    type_text(&mut h, "enreg");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(!h.state().palette.is_open(), "running a command closes the palette");
    assert!(!h.state().session.dirty, "the script was saved");
    assert!(std::fs::read_to_string(&file).unwrap().contains("EDITED"), "File > Save wrote the file");
    assert_eq!(h.state().palette.recent_labels(), ["Save"]);
    cleanup(&file);
}

#[test]
fn the_ctrl_k_shortcut_works_with_the_page_focused() {
    let (mut h, file) = dirty_window("focus");
    type_text(&mut h, "Zq0");
    assert!(script_text(&h).contains("Zq0"), "the page has the keyboard");
    open_palette(&mut h);
    cleanup(&file);
}

#[test]
fn escape_closes_the_palette_without_running_anything() {
    let (mut h, file) = dirty_window("esc");
    open_palette(&mut h);
    type_text(&mut h, "enreg");
    key(&mut h, Key::Escape, Modifiers::NONE);
    assert!(!h.state().palette.is_open());
    assert!(h.state().session.dirty, "nothing was saved");
    assert!(!std::fs::read_to_string(&file).unwrap().contains("EDITED"));
    assert!(h.state().palette.recent_labels().is_empty());
    cleanup(&file);
}

#[test]
fn a_disabled_command_cannot_be_run() {
    let (mut h, file) = dirty_window("disabled");
    // A just-opened script has nothing to redo.
    assert!(h.state().session.registry.get("edit.redo").is_some_and(|c| (c.enabled)(&h.state().session).is_some()));
    open_palette(&mut h);
    type_text(&mut h, "retablir");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(h.state().palette.is_open(), "the palette stays open on a disabled entry");
    assert!(h.state().palette.recent_labels().is_empty(), "nothing ran");
    assert!(h.state().status_message().is_some_and(|s| s.contains("Redo") || s.contains("Rétablir")), "the status bar says why");
    cleanup(&file);
}

#[test]
fn typing_while_the_palette_is_open_does_not_reach_the_script() {
    let (mut h, file) = dirty_window("typing");
    let before = script_text(&h);
    open_palette(&mut h);
    type_text(&mut h, "Zq1 ");
    key(&mut h, Key::Backspace, Modifiers::NONE);
    key(&mut h, Key::ArrowUp, Modifiers::NONE);
    assert_eq!(script_text(&h), before, "the script is untouched");
    key(&mut h, Key::Escape, Modifiers::NONE);
    type_text(&mut h, "Zq2");
    assert!(script_text(&h).contains("Zq2"), "the page has the keyboard back once closed");
    cleanup(&file);
}

#[test]
fn global_shortcuts_are_ignored_while_the_palette_is_open() {
    let (mut h, file) = dirty_window("shortcuts");
    open_palette(&mut h);
    key(&mut h, Key::S, Modifiers::COMMAND);
    assert!(h.state().session.dirty, "Ctrl+S did not save under the palette");
    key(&mut h, Key::K, Modifiers::COMMAND);
    assert!(!h.state().palette.is_open(), "Ctrl+K again closes it");
    cleanup(&file);
}

#[test]
fn down_moves_the_selection_and_a_click_runs_an_entry() {
    let (mut h, file) = dirty_window("keys");
    open_palette(&mut h);
    type_text(&mut h, "enreg");
    key(&mut h, Key::ArrowDown, Modifiers::NONE);
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().palette.recent_labels(), ["Save As…"], "the second hit ran");

    open_palette(&mut h);
    type_text(&mut h, "enreg");
    h.get_by_label("Enregistrer").click();
    step(&mut h, 3);
    assert!(!h.state().palette.is_open());
    assert!(!h.state().session.dirty, "the click ran File > Save");
    assert_eq!(h.state().palette.recent_labels(), ["Save", "Save As…"], "most recent first");
    cleanup(&file);
}

#[test]
fn an_accent_free_query_finds_an_accented_label() {
    let (mut h, file) = dirty_window("accent");
    open_palette(&mut h);
    type_text(&mut h, "replique");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert_eq!(h.state().palette.recent_labels(), ["Dialogue"], "« replique » found « Réplique »");
    cleanup(&file);
}

#[test]
fn the_palette_is_a_listed_ui_command_with_its_shortcut() {
    assert!(UI_COMMANDS.iter().any(|(id, _, _, key)| *id == "ui.palette" && *key == "Mod+K"));
}
