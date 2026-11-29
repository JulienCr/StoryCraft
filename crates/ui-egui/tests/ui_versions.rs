//! The versions panel and the comparison view (SC-034b), driven through the headless window: the list,
//! picking a text and comparing it with the draft, closing the view, naming a version, the French labels.

use std::path::{Path, PathBuf};

use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::Queryable;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::versions_ui;
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str = "INT. CUISINE - JOUR\n\nRose entre. La rose se fane sur la table.\n\nROSE\nIl fait chaud.\n\nINT. SALON - JOUR\n\nMarc s'assoit.\n\nINT. JARDIN - NUIT\n\nLa lune se lève.\n";

fn harness(app: ScriptApp, size: egui::Vec2) -> Window {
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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-versions-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A window over a new project made from `script`, with the panel open.
fn project_window(dir: &Path, language: Language, script: &str, size: egui::Vec2) -> Window {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = language;
    let mut h = harness(app, size);
    step(&mut h, 4);
    let file = dir.join("rose.fountain");
    std::fs::write(&file, script).unwrap();
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": dir.join("Rose.storycraft").to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 4);
    h
}

fn type_at(h: &mut Window, para: usize, text: &str) {
    let end = h.state().session.script.paras[para].text.len();
    h.state_mut().session.sel = scriptcraft_engine::Selection::caret(scriptcraft_doc::Pos::new(para, end));
    h.state_mut().execute("text.insert", json!({"text": text})).unwrap();
    step(h, 2);
}

fn save(h: &mut Window) {
    h.state_mut().execute("file.save", json!({})).unwrap();
    step(h, 3);
}

fn press(h: &mut Window, key: Key) {
    h.state_mut().synthetic.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    step(h, 3);
}

#[test]
fn a_version_is_picked_compared_with_the_draft_and_the_page_comes_back() {
    let dir = scratch("compare");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    h.get_by_label("VERSIONS");
    h.get_by_label("Current draft");
    type_at(&mut h, 1, " Une abeille entre.");
    save(&mut h);
    type_at(&mut h, 3, " Encore.");
    assert!(h.state().session.dirty);
    h.get_by_label("Unsaved changes");

    assert!(!versions_ui::showing(h.state()));
    let rows: Vec<_> = h.query_all_by_label("Saved version").collect();
    assert_eq!(rows.len(), 2, "the two saves of the project, one row each");
    rows[1].click();
    step(&mut h, 3);
    h.get_by_label("Compare with the current draft").click();
    step(&mut h, 4);
    assert!(versions_ui::showing(h.state()), "the comparison replaces the page");
    h.get_by_label("Close the comparison");
    h.get_by_label_contains("Version of ");
    h.get_by_label_contains("2 changes");
    assert!(h.query_by_label_contains("INT. SALON - JOUR").is_none(), "an untouched scene is not listed");
    h.get_by_label("2 unchanged scenes");

    h.get_by_label("Close the comparison").click();
    step(&mut h, 3);
    assert!(!versions_ui::showing(h.state()));
    h.get_by_label("Current draft");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_a_project_has_versions() {
    let dir = scratch("plain");
    let mut app = ScriptApp::new(Session::new(Default::default()));
    app.dialogs = false;
    app.canvas.blink = false;
    let mut h = harness(app, egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    let file = dir.join("rose.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 4);
    assert!(h.query_by_label("VERSIONS").is_none(), "a plain file has no versions");
    assert!(versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(1), &versions_ui::Pick::Draft).is_err());
    assert!(!versions_ui::showing(h.state()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_named_version_is_kept_from_the_panel() {
    let dir = scratch("name");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    type_at(&mut h, 3, " Boom.");
    h.get_by_label("Save a version…").click();
    step(&mut h, 3);
    h.get_by_label("Cancel");
    press(&mut h, Key::Escape);
    assert!(h.query_by_label("Cancel").is_none(), "Escape closes the field");
    assert!(h.state().session.dirty, "and keeps the draft as it was");
    h.get_by_label("Save a version…").click();
    step(&mut h, 3);
    h.state_mut().synthetic.push(Event::Text("Before the read".into()));
    step(&mut h, 3);
    press(&mut h, Key::Enter);
    step(&mut h, 3);
    assert!(!h.state().session.dirty, "the draft was saved first");
    h.get_by_label("Before the read");
    h.get_by_label("Named version");
    let listed = h.state_mut().session.run("version.list", &json!({})).unwrap();
    assert_eq!(listed["versions"].as_array().unwrap().iter().filter(|v| v["label"] == "Before the read").count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_texts_with_nothing_in_common_say_so_instead_of_listing_every_paragraph() {
    let dir = scratch("coarse");
    let mut script = String::new();
    for i in 0..2100 {
        script.push_str(&format!("INT. LIEU {i} - JOUR\n\nAction {i} a.\n\nPERSONNAGE {i}\nRéplique {i} a.\n\n"));
    }
    let mut h = project_window(&dir, Language::English, &script, egui::vec2(1280.0, 800.0));
    let mut other = h.state().session.script.clone();
    for (i, p) in other.paras.iter_mut().enumerate() {
        p.text = format!("Tout autre texte {i} sans rapport");
    }
    h.state_mut().session.script = other;
    let id = h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"][0]["id"].as_i64().unwrap();
    versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(id), &versions_ui::Pick::Draft).unwrap();
    step(&mut h, 4);
    h.get_by_label("These two texts are too different to be compared line by line.");
    assert!(h.query_by_label_contains("changes").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_panel_and_the_comparison_speak_french() {
    let dir = scratch("french");
    let mut h = project_window(&dir, Language::French, SCRIPT, egui::vec2(1280.0, 800.0));
    h.get_by_label("Brouillon actuel");
    h.get_by_label("Enregistrer une version…");
    type_at(&mut h, 1, " Une abeille entre.");
    save(&mut h);
    assert_eq!(h.query_all_by_label("Enregistrement").count(), 2);
    let id = h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"][1]["id"].as_i64().unwrap();
    versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(id), &versions_ui::Pick::Draft).unwrap();
    step(&mut h, 4);
    h.get_by_label("Fermer la comparaison");
    h.get_by_label_contains("1 changement");
    h.get_by_label("2 scènes inchangées");
    let _ = std::fs::remove_dir_all(&dir);
}
