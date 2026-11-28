//! The window shell of UI direction A (SC-011d): top bar with its mode switcher, Navigator on the
//! left, Inspector on the right, both collapsible and remembered between runs.

use std::path::{Path, PathBuf};

use egui_kittest::kittest::Queryable;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::shell::Mode;
use scriptcraft_ui_egui::{ScriptApp, View};
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const PLAY: &str = "Title: Le Bal des masques\nCredit: Pièce en deux actes\n\n\
INT. LE JARDIN - JOUR\n\nUn jardin à la française. Au fond, un banc de pierre. Un lampadaire éteint.\n\n\
LA COMTESSE\n(s'éventant)\nQuelle chaleur, mon cher Armand !\n\n\
ARMAND\n(entrant par la gauche)\nMadame la Comtesse, vous êtes en avance.\n\n\
LA COMTESSE\nJe suis toujours en avance sur mes regrets.\n\n\
INT. LE SALON - JOUR\n\nArmand sort. Juliette apporte un plateau.\n\n\
JULIETTE\nMadame a-t-elle besoin de quelque chose ?\n\n\
INT. LE JARDIN - SOIR\n\nTrois ans plus tard. Les masques sont tombés.\n\n\
INT. LA CAVE - NUIT\n\nJuliette découvre la cave.\n";

fn harness_sized(app: ScriptApp, size: egui::Vec2) -> Window {
    egui_kittest::Harness::builder().with_size(size).build_ui_state(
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

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-shell-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A window on the French play, in `language`, with settings kept in `dir`.
fn play_window(dir: &Path, language: Language, size: egui::Vec2) -> Window {
    let file = dir.join("bal.fountain");
    std::fs::write(&file, PLAY).unwrap();
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = language;
    let mut h = harness_sized(app, size);
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    for (i, summary) in
        ["La Comtesse s’impatiente dans le jardin et accueille Armand.", "Armand sort. Juliette apporte un plateau."].iter().enumerate()
    {
        h.state_mut().execute("scene.setSummary", json!({"index": i, "summary": summary})).unwrap();
    }
    h.state_mut().execute("scene.setColor", json!({"index": 0, "color": "green"})).unwrap();
    h.state_mut().execute("scene.setTags", json!({"index": 0, "tags": "jardin, été"})).unwrap();
    let last = h.state().session.script.paras.iter().position(|p| p.text.starts_with("Je suis toujours")).unwrap();
    let end = h.state().session.script.paras[last].text.len();
    h.state_mut().execute("caret.set", json!({"para": last, "off": end})).unwrap();
    h.state_mut().session.dirty = false;
    step(&mut h, 4);
    h
}

fn window(name: &str) -> (Window, PathBuf) {
    let dir = scratch(name);
    (play_window(&dir, Language::French, egui::vec2(1280.0, 800.0)), dir)
}

#[test]
fn the_three_regions_render_with_their_tabs() {
    let (h, dir) = window("regions");
    for label in [
        "StoryCraft",
        "NAVIGATEUR",
        "INSPECTEUR",
        "Écriture",
        "Plan",
        "Bible",
        "Répétition",
        "Scènes",
        "Personnages",
        "Signets",
        "Scène",
        "Personnage",
        "IA",
    ] {
        h.get_by_label(label);
    }
    assert_eq!(h.get_all_by_label("Notes").count(), 2, "one Notes tab in each panel");
    h.get_by_label("Le Bal des masques");
    assert!(!h.state().canvas.page_rects.is_empty(), "the page is in the centre");
    h.get_by_label("Synopsis");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_switcher_changes_the_centre_view() {
    let (mut h, dir) = window("switcher");
    assert_eq!(h.state().view, View::Page);
    h.get_by_label("Plan").click();
    step(&mut h, 3);
    assert_eq!(h.state().view, View::Cards, "Plan shows the cards");
    assert!(h.state().placeholder.is_none());
    h.get_by_label("Bible").click();
    step(&mut h, 3);
    assert_eq!(h.state().placeholder, Some(Mode::Bible));
    h.get_by_label("Bientôt\u{202f}: personnages, lieux, et ce qui est canon ou seulement une hypothèse.");
    h.get_by_label("Répétition").click();
    step(&mut h, 3);
    assert_eq!(h.state().placeholder, Some(Mode::Rehearsal));
    h.get_by_label("Bientôt\u{202f}: la distribution de chaque scène et qui est en scène.");
    h.get_by_label("Écriture").click();
    step(&mut h, 3);
    assert_eq!((h.state().view, h.state().placeholder), (View::Page, None), "Écriture shows the page again");
    assert!(!h.state().canvas.page_rects.is_empty());

    h.state_mut().execute("ui.mode", json!({"mode": "bible"})).unwrap();
    h.state_mut().execute("ui.view.outline", json!({})).unwrap();
    assert_eq!(h.state().placeholder, None, "choosing a view leaves the placeholder");
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Plan, "the Outline view counts as Plan");
    assert!(h.state_mut().execute("ui.mode", json!({"mode": "nope"})).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn each_panel_collapses_and_both_collapsed_is_the_distraction_free_mode() {
    let (mut h, dir) = window("collapse");
    h.state_mut().execute("ui.toggleNavigator", json!({})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("NAVIGATEUR").is_none(), "the Navigator is gone");
    h.get_by_label("INSPECTEUR");
    h.state_mut().execute("ui.toggleNavigator", json!({})).unwrap();
    h.state_mut().execute("ui.toggleInspector", json!({})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("INSPECTEUR").is_none(), "the Inspector is gone");
    h.get_by_label("NAVIGATEUR");

    h.state_mut().execute("ui.distractionFree", json!({})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("NAVIGATEUR").is_none() && h.query_by_label("INSPECTEUR").is_none());
    assert!(!h.state().canvas.page_rects.is_empty(), "the page is still there");
    h.state_mut().execute("ui.distractionFree", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label("NAVIGATEUR");
    h.get_by_label("INSPECTEUR");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_panel_layout_survives_a_settings_round_trip() {
    let dir = scratch("roundtrip");
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.prefs.layout.inspector_width = 340.0;
    let mut h = harness_sized(app, egui::vec2(1280.0, 800.0));
    step(&mut h, 6);
    assert_eq!(h.state().prefs.layout.inspector_width, 340.0, "the width measured on screen is the width asked for");
    {
        let app = h.state_mut();
        app.navigator = false;
        app.nav_tab = 2;
        app.inspector_tab = 3;
    }
    step(&mut h, 3);
    h.state_mut().on_exit();
    drop(h);

    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    assert!(!app.navigator, "the Navigator stays collapsed");
    assert!(app.inspector);
    assert_eq!((app.nav_tab, app.inspector_tab), (2, 3));
    let mut h = harness_sized(app, egui::vec2(1280.0, 800.0));
    step(&mut h, 6);
    assert_eq!(h.state().prefs.layout.inspector_width, 340.0, "the Inspector opened at its saved width");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_settings_file_from_before_the_layout_section_loads_with_the_default_layout() {
    let dir = scratch("old-settings");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("config.toml"), "schema_version = 2\n\n[appearance]\ntheme = \"dark\"\nzoom = 1.25\nlanguage = \"fr\"\n").unwrap();
    let app = ScriptApp::new(Session::new(Default::default())).with_state_dir(state);
    assert!(app.dark && app.navigator && app.inspector, "the old file loaded and the panels default to open");
    assert_eq!((app.nav_tab, app.inspector_tab), (0, 0));
    assert_eq!((app.prefs.layout.navigator_width, app.prefs.layout.inspector_width), (240.0, 290.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_scene_tab_edits_the_synopsis_of_the_scene_under_the_caret() {
    let (mut h, dir) = window("scene-tab");
    h.get_by_label("1  INT. LE JARDIN - JOUR");
    assert_eq!(h.get_all_by_label("ARMAND").count(), 1, "the cast of the scene is listed once");
    let original = h.state().session.script.scenes()[0].summary.clone();
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
    step(&mut h, 2);
    for ch in ["F", "i", "n"] {
        h.get_by_role(egui::accesskit::Role::MultilineTextInput).type_text(ch);
        step(&mut h, 2);
    }
    assert_eq!(h.state().session.script.scenes()[0].summary, original, "nothing is written while the word is being typed");
    // Leaving the field ends the edit: one command, hence one undo step for the whole word.
    h.get_by_label("Synopsis").click();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scenes()[0].summary, format!("{original}Fin"), "the word is in the script");
    assert_eq!(h.state().session.undo_label(), Some("Edit Index Card Summary"), "the word is an undo step of the engine command");
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    assert_eq!(h.state().session.script.scenes()[0].summary, original, "one undo reverts the whole word");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn closing_while_the_synopsis_is_still_focused_asks_to_save() {
    let (mut h, dir) = window("close-synopsis");
    h.get_by_label("1  INT. LE JARDIN - JOUR");
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).click();
    step(&mut h, 2);
    h.get_by_role(egui::accesskit::Role::MultilineTextInput).type_text("Fin");
    step(&mut h, 2);
    assert!(!h.state().session.dirty, "the word is still only a draft");
    assert!(!h.state_mut().close_requested(), "the pending synopsis counts as an unsaved change");
    assert!(h.state().session.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_colour_picked_in_the_scene_tab_goes_through_the_engine_and_undoes() {
    let (mut h, dir) = window("scene-colour");
    assert_eq!(h.state().session.script.scenes()[0].color, Some(scriptcraft_doc::CardColor::Green));
    h.get_by_label("blue").click();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scenes()[0].color, Some(scriptcraft_doc::CardColor::Blue));
    assert_eq!(h.state().session.undo_label(), Some("Card Colour"), "the colour is an undo step of the engine command");
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    assert_eq!(h.state().session.script.scenes()[0].color, Some(scriptcraft_doc::CardColor::Green), "undo restores the colour");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_top_bar_icon_buttons_are_found_by_label_and_work() {
    let (mut h, dir) = window("icons");
    h.get_by_label("Navigateur").click();
    step(&mut h, 3);
    assert!(!h.state().navigator && h.query_by_label("NAVIGATEUR").is_none());
    h.get_by_label("Inspecteur").click();
    step(&mut h, 3);
    assert!(!h.state().inspector && h.query_by_label("INSPECTEUR").is_none());
    h.get_by_label("Mode sombre").click();
    step(&mut h, 3);
    assert!(h.state().dark);
    h.get_by_label("Mode clair");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bible_and_rehearsal_are_reachable_from_the_palette() {
    let (mut h, dir) = window("palette-modes");
    for (query, expected) in [("repet", Mode::Rehearsal), ("bible", Mode::Bible)] {
        let press = |h: &mut Window, key: egui::Key, modifiers: egui::Modifiers| {
            h.state_mut().synthetic.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
            step(h, 3);
        };
        press(&mut h, egui::Key::K, egui::Modifiers::COMMAND);
        h.state_mut().synthetic.push(egui::Event::Text(query.to_string()));
        step(&mut h, 3);
        press(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
        assert_eq!(h.state().placeholder, Some(expected), "« {query} » + Enter");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_panel_shortcuts_are_free() {
    let engine = Session::new(Default::default());
    let mut seen = std::collections::BTreeSet::new();
    for (id, _, _, key) in scriptcraft_ui_egui::UI_COMMANDS.iter().filter(|c| !c.3.is_empty()) {
        assert!(seen.insert(key.to_ascii_lowercase()), "{id}: {key} is bound twice among the UI commands");
        // The UI commands that wrap an engine command (Save, Print…) share its key on purpose.
        if matches!(*id, "ui.toggleInspector" | "ui.distractionFree") {
            assert!(engine.registry.by_shortcut(key).is_none(), "{id}: {key} is an engine shortcut");
        }
    }
    assert!(seen.contains("mod+alt+i") && seen.contains("mod+alt+f"));
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_shell -- --ignored renders`
/// (the Liens à vérifier shot, 04, is in `ui_links.rs`: it needs a project).
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the shell"]
fn renders_the_shell_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render");
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 3);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    let mut h = play_window(&dir, Language::French, egui::vec2(1536.0, 960.0));
    shot(&mut h, "01-ecriture-clair.png");
    h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
    shot(&mut h, "02-ecriture-sombre.png");
    h.state_mut().execute("ui.theme.light", json!({})).unwrap();
    h.state_mut().execute("ui.distractionFree", json!({})).unwrap();
    shot(&mut h, "03-sans-distraction.png");
    h.state_mut().execute("ui.distractionFree", json!({})).unwrap();
    h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
    shot(&mut h, "06-plan.png");
    h.state_mut().execute("ui.mode", json!({"mode": "bible"})).unwrap();
    h.state_mut().inspector_tab = 1;
    shot(&mut h, "07-bible-bientot.png");
    let mut small = play_window(&dir, Language::French, egui::vec2(1366.0, 768.0));
    small.state_mut().execute("ui.theme.light", json!({})).unwrap();
    shot(&mut small, "05-1366x768.png");
    let _ = std::fs::remove_dir_all(&dir);
}
