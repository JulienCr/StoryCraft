//! The Ctrl+K command palette (SC-011c), driven through the headless window.

use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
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
fn clicking_a_result_keeps_the_focused_split_pane() {
    let (mut h, file) = dirty_window("split");
    h.state_mut().execute("ui.split", json!({"mode": "stacked"})).unwrap();
    h.state_mut().execute("ui.splitView", json!({"pane": 1, "view": "page"})).unwrap();
    step(&mut h, 3);
    h.state_mut().split.focus = 1;
    open_palette(&mut h);
    type_text(&mut h, "enreg");
    h.get_by_label("Enregistrer").click();
    step(&mut h, 3);
    assert!(!h.state().session.dirty, "the click ran File > Save");
    assert_eq!(h.state().split.focus, 1, "the press under the palette did not retarget the pane");
    cleanup(&file);
}

#[test]
fn escape_returns_focus_to_the_field_that_had_it() {
    let (mut h, file) = dirty_window("focus-field");
    h.state_mut().execute("ui.find", json!({})).unwrap();
    step(&mut h, 3);
    type_text(&mut h, "ab");
    open_palette(&mut h);
    key(&mut h, Key::Escape, Modifiers::NONE);
    type_text(&mut h, "cd");
    assert_eq!(h.state().find.as_ref().unwrap().find, "abcd", "typing went back to the find field");
    assert!(script_text(&h).ends_with("EDITED"), "the page did not receive the text");
    cleanup(&file);
}

#[test]
fn a_command_that_opens_an_editor_keeps_its_focus() {
    let (mut h, file) = dirty_window("editor");
    open_palette(&mut h);
    type_text(&mut h, "rechercher et rempl");
    key(&mut h, Key::Enter, Modifiers::NONE);
    assert!(h.state().find.is_some(), "the find bar opened");
    type_text(&mut h, "xy");
    assert_eq!(h.state().find.as_ref().unwrap().find, "xy", "typing reached the find field");
    assert!(script_text(&h).ends_with("EDITED"), "the page did not receive the text");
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

/// `STORYCRAFT_SHOT=out.png cargo test -p scriptcraft-ui-egui --test ui_palette -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes a PNG of the open palette"]
fn renders_the_open_palette_in_french() {
    let (mut h, file) = dirty_window("render");
    open_palette(&mut h);
    type_text(&mut h, "enreg");
    let image = h.render().expect("render");
    let out = std::env::var("STORYCRAFT_SHOT").unwrap_or_else(|_| "palette.png".into());
    image.save(out).expect("save");
    cleanup(&file);
}

#[test]
fn the_palette_is_a_listed_ui_command_with_its_shortcut() {
    assert!(UI_COMMANDS.iter().any(|(id, _, _, key)| *id == "ui.palette" && *key == "Mod+K"));
}

/// Click through the menus to `path` (`Tools › Track Changes › Next Change`). Menu buttons carry
/// their shortcut or a submenu arrow in their accessible label.
/// Returns `false` when a step is not in the menu now (an item that shows by state).
fn click_menu_path(h: &mut Window, path: &str) -> bool {
    for name in path.split(" › ") {
        {
            let matches = |l: &str| {
                l.strip_prefix(name).is_some_and(|rest| {
                    name == "Undo" && l.starts_with("Undo ")
                        || rest.is_empty()
                        || rest.strip_prefix(' ').is_some_and(|k| !k.contains(' ') && k.contains(['+', '⌘', '⌥', '⇧', '⏵']))
                })
            };
            let nodes: Vec<_> = h.root().children_recursive().filter(|n| n.accesskit_node().label().is_some_and(|l| matches(&l))).collect();
            let Some(node) = nodes.last() else { return false };
            node.click();
        }
        step(h, 3);
    }
    true
}

/// The sample script with everything the menus gate on: tracked changes, a note, an alternate
/// line, undo and redo history, locked pages. The bookmark and omitted-scene items swap places in
/// the menu by state, so those two are set up only for the entry that needs them.
fn prepared_window(path: &str) -> Window {
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    app.canvas.blink = false;
    let mut h = harness(app);
    step(&mut h, 4);
    let app = h.state_mut();
    let dialogue = app.session.script.paras.iter().position(|p| p.element == scriptcraft_doc::Element::Dialogue).unwrap();
    // The caret goes where Dual Dialogue is allowed: a cue right after another dialogue block.
    let paras = &app.session.script.paras;
    let second = (1..paras.len()).find(|k| {
        paras[*k].element == scriptcraft_doc::Element::Character
            && matches!(paras[k - 1].element, scriptcraft_doc::Element::Dialogue | scriptcraft_doc::Element::Parenthetical)
    });
    let second = second.expect("the sample has two consecutive dialogue blocks");
    let mut run = |id: &str, params: serde_json::Value| app.execute(id, params).unwrap_or_else(|e| panic!("{id}: {e}"));
    run("caret.set", json!({"para": 0, "off": 0}));
    run("track.toggle", json!({"on": true}));
    run("text.insert", json!({"text": "one "}));
    run("caret.set", json!({"para": dialogue, "off": 0}));
    run("note.add", json!({"text": "a note"}));
    run("alt.add", json!({"text": "another way to say it"}));
    run("page.lock", json!({}));
    run("caret.set", json!({"para": 0, "off": 0}));
    run("bookmark.add", json!({}));
    run("caret.set", json!({"para": dialogue, "off": 0}));
    if path.ends_with("Remove Bookmark") {
        run("bookmark.add", json!({}));
    }
    if path.contains("Speech Layout") {
        run("template.apply", json!({"template": "theatre-fr"}));
    }
    if path.ends_with("Restore Omitted Scene") {
        run("scene.omit", json!({}));
    }
    run("scene.numberAll", json!({}));
    run("edit.undo", json!({}));
    let caret = if path.ends_with("Dual Dialogue") { second } else { dialogue };
    run("caret.set", json!({"para": caret, "off": 0}));
    if path.ends_with("Turn the ## sections into scenes") {
        run("document.setFountain", json!({"text": "# ACT I\n\n## SCENE I\n\nA salon.\n"}));
    }
    step(&mut h, 3);
    h
}

/// Menu items that call a handler directly instead of `ScriptApp::run`; the palette runs the
/// `ui.*` command that wraps the same handler.
const DIRECT: &str = "Tools › Script Notes › Add Script Note…";

/// Palette entries that deliberately have no menu item (their behaviour is tested in `ui_move_save.rs`).
const PALETTE_ONLY: &[&str] = &["Document › Move Scene Up", "Document › Move Scene Down"];

/// Every palette entry runs exactly the `(command, params)` its menu item runs.
#[test]
fn each_entry_dispatches_what_its_menu_item_dispatches() {
    let paths: Vec<String> = scriptcraft_ui_egui::palette::commands(prepared_window("").state()).into_iter().map(|c| c.0).collect();
    let (mut compared, mut skipped) = (0, Vec::new());
    for (i, path) in paths.iter().enumerate() {
        let mut h = prepared_window(path);
        let (path, id, params, enabled) = scriptcraft_ui_egui::palette::commands(h.state()).swap_remove(i);
        h.state_mut().run_log = Some(Vec::new());
        let shown = click_menu_path(&mut h, &path);
        let log = h.state_mut().run_log.take().unwrap_or_default();
        if path == DIRECT {
            assert_eq!(id, "ui.addNote");
            assert!(h.state().note_editor.is_some(), "the menu opened the note editor");
            let mut p = prepared_window(&path);
            p.state_mut().run(id, params);
            assert!(p.state().note_editor.is_some(), "the palette command opens the same editor");
            continue;
        }
        if PALETTE_ONLY.contains(&path.as_str()) {
            assert!(!shown && log.is_empty(), "`{path}` is palette-only");
            continue;
        }
        if log.is_empty() {
            assert!(!shown || !enabled, "`{path}` is enabled in the palette but its menu item ran nothing");
            skipped.push(path);
            continue;
        }
        assert_eq!(log.last(), Some(&(id.to_string(), params)), "`{path}`: the menu ran something else");
        compared += 1;
    }
    assert_eq!(skipped, ["File › Restore a Project Backup…", "File › Close Project"], "only the entry that needs an open project may be skipped");
    assert!(compared > 90, "only {compared} entries compared");
}
