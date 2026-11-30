//! The versions panel and the comparison view (SC-034b), driven through the headless window: the list,
//! picking a text and comparing it with the draft, closing the view, naming a version, the French labels.

use std::path::{Path, PathBuf};

use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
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
    assert!(h.query_by_label_contains("INT. SALON - JOUR   ·").is_none(), "an untouched scene is not listed in the comparison");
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
    h.get_by_label("Versions are kept by an enriched project: File › Create Enriched Project…");
    assert!(h.query_by_label("Current draft").is_none(), "a plain file has no versions to list");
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

fn press_ctrl_z(h: &mut Window) {
    let modifiers = Modifiers::COMMAND;
    h.state_mut().synthetic.push(Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers });
    step(h, 3);
}

#[test]
fn a_restore_asks_first_replaces_the_script_and_ctrl_z_brings_the_draft_back() {
    let dir = scratch("restore");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    let first = h.state().session.script.clone();
    type_at(&mut h, 1, " Une abeille entre.");
    save(&mut h);
    type_at(&mut h, 3, " Encore.");
    let before = h.state().session.script.clone();
    let steps = h.state().session.undo_depth();
    assert_ne!(before, first);

    let restore_buttons = |h: &Window| h.query_all_by_label("Restore this version").count();
    assert_eq!(restore_buttons(&h), 0, "a row shows its actions only when picked, hovered or focused");
    h.query_all_by_label("Saved version").nth(1).unwrap().click();
    step(&mut h, 3);
    assert_eq!(restore_buttons(&h), 1, "the picked version offers the restore");
    h.get_by_label("Restore this version").click();
    step(&mut h, 3);
    h.get_by_label("Restore this version?");
    h.get_by_label("Only the text is restored; notes, scene sheets and the bible do not change.");
    assert_eq!(h.state().session.script, before, "nothing moves before the answer");
    h.get_by_label("Cancel").click();
    step(&mut h, 3);
    assert!(h.query_by_label("Restore this version?").is_none());
    assert_eq!((&h.state().session.script, h.state().session.undo_depth()), (&before, steps), "cancelling changes nothing");

    h.get_by_label("Restore this version").click();
    step(&mut h, 3);
    h.get_by_label("Restore").click();
    step(&mut h, 4);
    assert!(h.query_by_label("Restore this version?").is_none());
    assert!(h.state().session.script.same_content(&first), "the first version is back");
    assert_eq!(h.state().session.undo_depth(), steps + 1, "one undo step");
    assert!(h.state().session.dirty);
    h.get_by_label_contains("restored. Ctrl+Z to undo.");
    h.get_by_label("Before restore");

    press_ctrl_z(&mut h);
    assert_eq!(h.state().session.script, before, "Ctrl+Z gives back every block and every id");
    assert_eq!(h.state().session.undo_depth(), steps);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_restore_started_from_the_comparison_closes_it() {
    let dir = scratch("restore-compare");
    let mut h = project_window(&dir, Language::French, SCRIPT, egui::vec2(1280.0, 800.0));
    type_at(&mut h, 1, " Une abeille entre.");
    save(&mut h);
    let id = h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"][1]["id"].as_i64().unwrap();
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(id), &versions_ui::Pick::Draft).unwrap();
    step(&mut h, 4);
    assert!(versions_ui::showing(h.state()));
    h.get_by_label("Restaurer cette version").click();
    step(&mut h, 3);
    h.get_by_label("Restaurer cette version\u{202f}?");
    h.get_by_label("Seul le texte est restauré\u{202f}; notes, fiches de scène et bible ne changent pas.");
    h.get_by_label("Restaurer").click();
    step(&mut h, 4);
    assert!(!versions_ui::showing(h.state()), "the page is the restored script, not a stale comparison");
    h.get_by_label_contains("restaurée. Ctrl+Z pour annuler.");
    assert!(!h.state().session.script.paras[1].text.contains("abeille"));
    let _ = std::fs::remove_dir_all(&dir);
}

const BAL: &str = "INT. LE JARDIN - JOUR\n\nUn jardin à la française. La Comtesse s'évente sur un banc de pierre.\n\nLA COMTESSE\nQuelle chaleur, mon cher Armand !\n\nARMAND\nMadame la Comtesse, vous êtes en avance.\n\nINT. LE SALON - JOUR\n\nJuliette apporte un plateau.\n\nJULIETTE\nMadame désire autre chose ?\n\nINT. LA CUISINE - NUIT\n\nLa cuisinière range les verres un à un.\n\nLA CUISINIÈRE\nLes invités ne partiront donc jamais ?\n";

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_versions -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the versions panel and the comparison"]
fn renders_the_versions_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render");
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    let size = egui::vec2(1536.0, 960.0);

    let fresh = scratch("render-fresh");
    let mut one = project_window(&fresh, Language::French, BAL, size);
    shot(&mut one, "versions-06-projet-neuf.png");

    let mut h = project_window(&dir, Language::French, BAL, size);
    type_at(&mut h, 1, " Une abeille bourdonne près d'elle.");
    save(&mut h);
    h.state_mut().execute("version.save", json!({"label": "Avant la lecture"})).unwrap();
    type_at(&mut h, 9, " (elle sourit)");
    save(&mut h);
    type_at(&mut h, 11, " Dehors, la nuit tombe.");
    save(&mut h);
    let root = h.state().session.project_root().unwrap();
    let store = storycraft_project::Project::open(&root, &storycraft_project::OpenOptions { read_only: true, ..Default::default() }).unwrap();
    let doc = store.documents().unwrap()[0].doc_id.clone();
    let first = store.revisions(&doc).unwrap()[0].text_sha256.clone();
    drop(store);
    std::fs::remove_file(root.join("versions").join(&first[..2]).join(&first)).unwrap();
    type_at(&mut h, 5, " Il s'incline.");
    step(&mut h, 3);
    shot(&mut h, "versions-01-liste-clair.png");
    h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
    shot(&mut h, "versions-01-liste-sombre.png");
    h.state_mut().execute("ui.theme.light", json!({})).unwrap();

    let named = h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["label"] == "Avant la lecture")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(named), &versions_ui::Pick::Draft).unwrap();
    step(&mut h, 4);
    shot(&mut h, "versions-02-comparaison-clair.png");
    h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
    shot(&mut h, "versions-02-comparaison-sombre.png");
    h.state_mut().execute("ui.theme.light", json!({})).unwrap();
    h.query_all_by_label_contains("changement").next().unwrap().click();
    step(&mut h, 4);
    shot(&mut h, "versions-03-scene-depliee-clair.png");
    h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
    shot(&mut h, "versions-03-scene-depliee-sombre.png");
    h.state_mut().execute("ui.theme.light", json!({})).unwrap();

    versions_ui::close_compare(h.state_mut());
    h.set_size(egui::vec2(1280.0, 720.0));
    step(&mut h, 4);
    shot(&mut h, "versions-01-liste-1280x720.png");
    versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(named), &versions_ui::Pick::Draft).unwrap();
    step(&mut h, 4);
    h.query_all_by_label_contains("changement").next().unwrap().click();
    step(&mut h, 4);
    shot(&mut h, "versions-03-scene-depliee-1280x720.png");

    let big = scratch("render-big");
    let mut script = String::new();
    for i in 0..2100 {
        script.push_str(&format!("INT. LIEU {i} - JOUR\n\nAction {i} a.\n\nPERSONNAGE {i}\nRéplique {i} a.\n\n"));
    }
    let mut far = project_window(&big, Language::French, &script, size);
    let mut other = far.state().session.script.clone();
    for (i, p) in other.paras.iter_mut().enumerate() {
        p.text = format!("Tout autre texte {i} sans rapport");
    }
    far.state_mut().session.script = other;
    let id = far.state_mut().session.run("version.list", &json!({})).unwrap()["versions"][0]["id"].as_i64().unwrap();
    versions_ui::compare(far.state_mut(), &versions_ui::Pick::Version(id), &versions_ui::Pick::Draft).unwrap();
    step(&mut far, 4);
    shot(&mut far, "versions-05-trop-different.png");
    for d in [dir, fresh, big] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn the_compare_drafts_window_does_not_call_two_unrelated_drafts_the_same() {
    let dir = scratch("drafts-coarse");
    let make = |tag: &str| {
        let mut script = String::new();
        for i in 0..2100 {
            script.push_str(&format!("INT. LIEU {tag}{i} - JOUR\n\nAction {tag}{i} a.\n\nPERSONNAGE {tag}{i}\nRéplique {tag}{i} a.\n\n"));
        }
        script
    };
    let (mine, theirs) = (dir.join("mine.fountain"), dir.join("theirs.fountain"));
    std::fs::write(&mine, make("a")).unwrap();
    std::fs::write(&theirs, make("b")).unwrap();
    let mut app = ScriptApp::new(Session::new(Default::default()));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = Language::French;
    let mut h = harness(app, egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": mine.to_str().unwrap()})).unwrap();
    let report = h.state_mut().execute("ui.compare", json!({"path": theirs.to_str().unwrap()})).unwrap();
    assert_eq!(report["coarse"], true, "the fixture must be too different to align");
    step(&mut h, 4);
    h.get_by_label("Ces deux textes sont trop différents pour être comparés ligne à ligne.");
    assert!(h.query_by_label_contains("The drafts are the same").is_none());
    assert!(h.query_by_label_contains("unchanged").is_none(), "no counts line for a comparison that did not run");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_text_that_was_not_kept_cannot_be_picked_for_a_comparison() {
    let dir = scratch("not-kept");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    type_at(&mut h, 1, " Une abeille entre.");
    save(&mut h);
    let root = h.state().session.project_root().unwrap();
    let store = storycraft_project::Project::open(&root, &storycraft_project::OpenOptions { read_only: true, ..Default::default() }).unwrap();
    let doc = store.documents().unwrap()[0].doc_id.clone();
    let first = store.revisions(&doc).unwrap()[0].text_sha256.clone();
    drop(store);
    std::fs::remove_file(root.join("versions").join(&first[..2]).join(&first)).unwrap();
    type_at(&mut h, 1, "!");
    step(&mut h, 2);

    assert_eq!(h.query_all_by_label("Restore this version").count(), 0, "no row shows its actions until it is picked, hovered or focused");
    let compare_is_disabled = |h: &Window| h.get_by_label("Compare with the current draft").accesskit_node().is_disabled();
    assert!(compare_is_disabled(&h), "nothing is picked yet");
    h.get_by_label("Text not kept").click();
    step(&mut h, 3);
    assert!(compare_is_disabled(&h), "a text that is gone is not a side of a comparison");
    assert_eq!(h.query_all_by_label("Restore this version").count(), 0, "and it has nothing to restore");
    h.query_all_by_label("Saved version").next().unwrap().click();
    step(&mut h, 3);
    assert!(!compare_is_disabled(&h), "a kept text is");
    assert_eq!(h.query_all_by_label("Restore this version").count(), 1, "only the kept text has a restore button");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn switching_to_another_project_at_the_same_revision_does_not_keep_the_old_rows() {
    let dir = scratch("two-projects");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    h.state_mut().execute("version.save", json!({"label": "Alpha"})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 4);
    h.get_by_label("Alpha");
    let revision = h.state().session.project_revision();

    let other = dir.join("other.fountain");
    std::fs::write(&other, SCRIPT).unwrap();
    h.state_mut().execute("file.open", json!({"path": other.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": dir.join("Other.storycraft").to_str().unwrap()})).unwrap();
    step(&mut h, 4);
    assert_eq!(h.state().session.project_revision(), revision, "the fixture needs the same revision and dirty flag");
    assert!(h.query_by_label("Alpha").is_none(), "the rows of the project that was closed are gone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_named_version_waits_for_the_save_dialog_and_is_kept_once_it_is_answered() {
    let dir = scratch("name-after-dialog");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    h.state_mut().dialogs = true;
    h.state_mut().execute("track.toggle", json!({"on": true})).unwrap();
    type_at(&mut h, 3, " Boom.");
    h.get_by_label("Save a version…").click();
    step(&mut h, 3);
    h.state_mut().synthetic.push(Event::Text("After the dialog".into()));
    step(&mut h, 3);
    press(&mut h, Key::Enter);
    step(&mut h, 3);
    assert!(h.state().fountain.waiting.is_some(), "the save asks before dropping the tracked changes");
    scriptcraft_ui_egui::fountain_dialogs::answer(h.state_mut(), 1);
    step(&mut h, 4);
    assert!(!h.state().session.dirty, "the answer saved the draft");
    let listed = h.state_mut().session.run("version.list", &json!({})).unwrap();
    assert_eq!(listed["versions"].as_array().unwrap().iter().filter(|v| v["label"] == "After the dialog").count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn switching_to_another_document_of_the_project_does_not_keep_the_old_rows() {
    let dir = scratch("two-documents");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    h.state_mut().execute("version.save", json!({"label": "Alpha"})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 4);
    h.get_by_label("Alpha");
    let (root, revision) = (h.state().session.project_root().unwrap(), h.state().session.project_revision());

    let mut store = storycraft_project::Project::open(&root, &storycraft_project::OpenOptions::default()).unwrap();
    store.recover().unwrap();
    store.register_document("doc2", "scripts/second.fountain").unwrap();
    let request = storycraft_project::SaveRequest::new(
        "INT. AUTRE - JOUR
",
        Default::default(),
    );
    store.save("doc2", 0, &request, &storycraft_project::SaveOptions::default()).unwrap();
    drop(store);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "doc": "doc2"})).unwrap();
    step(&mut h, 4);
    assert_eq!(h.state().session.project_revision(), revision, "the fixture needs the same revision and dirty flag");
    assert!(h.query_by_label("Alpha").is_none(), "the rows of the other document are gone");
    let _ = std::fs::remove_dir_all(&dir);
}

fn named_version_waiting_on_the_save_dialog(dir: &Path) -> Window {
    let mut h = project_window(dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    h.state_mut().dialogs = true;
    h.state_mut().execute("track.toggle", json!({"on": true})).unwrap();
    type_at(&mut h, 3, " Boom.");
    h.get_by_label("Save a version…").click();
    step(&mut h, 3);
    h.state_mut().synthetic.push(Event::Text("Pending".into()));
    step(&mut h, 3);
    press(&mut h, Key::Enter);
    step(&mut h, 3);
    assert!(h.state().fountain.waiting.is_some(), "the save asks before dropping the tracked changes");
    h
}

fn named_versions(h: &mut Window) -> usize {
    let listed = h.state_mut().session.run("version.list", &json!({})).unwrap();
    listed["versions"].as_array().unwrap().iter().filter(|v| v["label"] == "Pending").count()
}

#[test]
fn cancelling_the_save_dialog_keeps_no_named_version() {
    let dir = scratch("name-cancelled");
    let mut h = named_version_waiting_on_the_save_dialog(&dir);
    scriptcraft_ui_egui::fountain_dialogs::answer(h.state_mut(), 2);
    step(&mut h, 4);
    assert!(h.state().session.dirty, "nothing was saved");
    assert_eq!(named_versions(&mut h), 0, "a name typed for a save that never happened is dropped");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_name_waiting_on_a_dialog_is_not_pinned_on_another_document() {
    let dir = scratch("name-other-document");
    let mut h = named_version_waiting_on_the_save_dialog(&dir);
    let root = h.state().session.project_root().unwrap();
    let mut store = storycraft_project::Project::open(&root, &storycraft_project::OpenOptions::default()).unwrap();
    store.recover().unwrap();
    store.register_document("doc2", "scripts/second.fountain").unwrap();
    let request = storycraft_project::SaveRequest::new(
        "INT. AUTRE - JOUR
",
        Default::default(),
    );
    store.save("doc2", 0, &request, &storycraft_project::SaveOptions::default()).unwrap();
    drop(store);
    h.state_mut().session.run("file.open", &json!({"path": root.to_str().unwrap(), "doc": "doc2"})).unwrap();
    h.state_mut().fountain.waiting = None;
    step(&mut h, 4);
    assert!(!h.state().session.dirty);
    assert_eq!(named_versions(&mut h), 0, "the name was typed for the first document");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_versions -- --ignored renders_the_restore`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the restore confirmation and its result"]
fn renders_the_restore_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render-restore");
    let shot = |h: &mut Window, name: &str| {
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    let mut h = project_window(&dir, Language::French, BAL, egui::vec2(1536.0, 960.0));
    type_at(&mut h, 1, " Une abeille bourdonne près d'elle.");
    save(&mut h);
    h.state_mut().execute("version.save", json!({"label": "Avant la lecture"})).unwrap();
    type_at(&mut h, 9, " (elle sourit)");
    save(&mut h);
    type_at(&mut h, 11, " Dehors, la nuit tombe.");
    step(&mut h, 3);
    h.query_all_by_label("Restaurer cette version").nth(1).unwrap().click();
    step(&mut h, 3);
    for (dark, name) in [(false, "clair"), (true, "sombre")] {
        h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
        shot(&mut h, &format!("restore-01-confirmation-{name}.png"));
    }
    h.set_size(egui::vec2(1280.0, 720.0));
    shot(&mut h, "restore-01-confirmation-1280x720.png");
    h.state_mut().execute("ui.theme.light", json!({})).unwrap();
    h.get_by_label("Restaurer").click();
    step(&mut h, 4);
    for (dark, name) in [(false, "clair"), (true, "sombre")] {
        h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
        shot(&mut h, &format!("restore-02-apres-liste-{name}.png"));
    }
    h.state_mut().execute("ui.theme.light", json!({})).unwrap();
    shot(&mut h, "restore-02-apres-liste-1280x720.png");
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    h.set_size(egui::vec2(1536.0, 960.0));
    for (dark, name) in [(false, "clair"), (true, "sombre")] {
        h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
        shot(&mut h, &format!("restore-03-script-{name}.png"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- SC-034c2: row actions, the AI trace, the pruning plan and the weight warning ----

/// Record the proposal `id` on `para` (replace `from` by `to`), write its audit row, accept it: what the AI panel does.
fn accept_ai(h: &mut Window, para: usize, id: &str, from: &str, to: &str) {
    use scriptcraft_engine::cmd::ai::block_hash;
    let text = h.state().session.script.paras[para].text.clone();
    let start = text.find(from).unwrap();
    let block = h.state().session.script.paras[para].id.unwrap().to_string();
    let row = json!({
        "blockId": block, "blockHash": block_hash(&text), "start": start, "end": start + from.len(), "expected": from, "replacement": to,
        "requestId": format!("req-{id}"), "provider": "claude-cli", "model": "opus-test",
    });
    let session = &mut h.state_mut().session;
    session.run("ai.proposal.record", &json!({"rows": [{"id": id, "value": row}]})).unwrap();
    let audit = json!({"request_id": format!("req-{id}"), "attempt": 1, "payload_sha256": block_hash(id)});
    session.run("ai.audit.write", &json!({"rows": [{"id": format!("a-{id}"), "value": audit}]})).unwrap();
    let accept = json!({
        "proposalId": id, "blockId": block, "blockHash": block_hash(&text), "start": start, "end": start + from.len(), "expected": from,
        "replacement": to,
    });
    session.run("ai.proposal.accept", &accept).unwrap();
    step(h, 2);
}

fn press_key(h: &mut Window, key: Key) {
    h.state_mut().synthetic.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    step(h, 3);
}

#[test]
fn the_actions_of_a_row_show_on_the_row_that_is_hovered_picked_or_reached_by_the_keyboard() {
    let dir = scratch("row-actions");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    type_at(&mut h, 1, " Une abeille entre.");
    save(&mut h);
    let actions = |h: &Window| ["Restore this version", "Pin", "Rename…"].map(|l| h.query_all_by_label(l).count());
    assert_eq!(actions(&h), [0, 0, 0], "nothing is offered on a row nobody is on");

    h.query_all_by_label("Saved version").nth(1).unwrap().hover();
    step(&mut h, 3);
    assert_eq!(actions(&h), [1, 1, 1], "the hovered row offers restore, pin and rename, and only that row does");
    h.query_all_by_label("Saved version").nth(1).unwrap().click();
    step(&mut h, 3);
    h.get_by_label("Pin").click();
    step(&mut h, 3);
    eprintln!("DBG {:?}", h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"]);
    h.get_by_label("Unpin");
    h.get_by_label("Pinned");
    assert_eq!(h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"][1]["pinned"], true);

    // The keyboard reaches the same actions: a row that holds the focus shows them, and Tab walks into them.
    let dir2 = scratch("row-keys");
    let mut k = project_window(&dir2, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    type_at(&mut k, 1, " Une abeille entre.");
    save(&mut k);
    k.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    k.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut k, 3);
    // The page editor keeps Tab for itself, so the walk starts from a button of the panel.
    k.get_by_label("Free up space…").focus();
    step(&mut k, 2);
    let mut reached = false;
    for _ in 0..12 {
        press_key(&mut k, Key::Tab);
        if k.query_by_label("Restore this version").is_some() {
            reached = true;
            break;
        }
    }
    assert!(reached, "tabbing through the panel stops on a row and offers its actions");
    let mut focused = false;
    for _ in 0..6 {
        press_key(&mut k, Key::Tab);
        focused |= k.query_by_label("Restore this version").is_some_and(|n| n.accesskit_node().is_focused());
        assert!(k.query_by_label("Restore this version").is_some(), "the actions stay while the focus is inside the row");
    }
    assert!(focused, "the focus reaches the restore button itself");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

#[test]
fn an_accepted_proposal_shows_an_ai_chip_on_its_version_and_on_the_differences_it_made() {
    let dir = scratch("ai-chip");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    assert!(h.query_by_label_contains("AI ").is_none(), "no proposal, no chip");
    accept_ai(&mut h, 1, "p1", "rose", "tulipe");
    save(&mut h);
    h.get_by_label("AI 1").hover();
    step(&mut h, 3);
    h.get_by_label_contains("Model: opus-test");
    h.get_by_label_contains("Provider: claude-cli");
    h.get_by_label_contains("Request: req-p1");
    h.get_by_label_contains(&format!("Prompt hash: {}", scriptcraft_engine::cmd::ai::block_hash("p1")));

    let first = h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"][1]["id"].as_i64().unwrap();
    versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(first), &versions_ui::Pick::Draft).unwrap();
    step(&mut h, 4);
    h.get_by_label_contains("AI · opus-test");
    h.get_by_label_contains("1 change").click();
    step(&mut h, 4);
    assert_eq!(h.query_all_by_label("AI · opus-test").count(), 1, "the hunk that holds the accepted text carries its own chip");
    let _ = std::fs::remove_dir_all(&dir);
}

fn ticks(h: &Window) -> Vec<egui_kittest::Node<'_>> {
    h.get_all_by_role(egui::accesskit::Role::CheckBox).collect()
}

#[test]
fn two_ticked_versions_are_planned_confirmed_and_listed_as_text_not_kept() {
    let dir = scratch("prune");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    for word in [" Une abeille.", " Un chat.", " Un chien."] {
        type_at(&mut h, 1, word);
        save(&mut h);
    }
    let before = h.state_mut().session.run("version.list", &json!({})).unwrap();
    assert_eq!(before["versions"].as_array().unwrap().len(), 4);
    assert_eq!(ticks(&h).len(), 4, "one tick on each kept version");

    ticks(&h)[2].click();
    step(&mut h, 2);
    ticks(&h)[3].click();
    step(&mut h, 2);
    h.get_by_label("Free up space…").click();
    step(&mut h, 3);
    h.get_by_label("Free up space");
    h.get_by_label("2 versions will give up their stored text.");
    h.get_by_label_contains("will be freed.");
    h.get_by_label("The versions stay in the list and the history; only their stored text goes. This cannot be undone.");
    assert!(h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"].as_array().unwrap().iter().all(|v| v["textKept"] == true));

    h.get_by_label("Cancel").click();
    step(&mut h, 3);
    assert!(h.query_by_label("Free the space").is_none());
    assert!(
        h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"].as_array().unwrap().iter().all(|v| v["textKept"] == true),
        "cancelling frees nothing"
    );

    h.get_by_label("Free up space…").click();
    step(&mut h, 3);
    h.get_by_label("Free the space").click();
    step(&mut h, 4);
    assert!(h.query_by_label("Free the space").is_none());
    assert_eq!(h.query_all_by_label("Text not kept").count(), 2, "the two rows stay listed without their text");
    let after = h.state_mut().session.run("version.list", &json!({})).unwrap();
    assert_eq!(after["versions"].as_array().unwrap().len(), 4);
    assert!(after["disk"]["bytes"].as_u64() < before["disk"]["bytes"].as_u64());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_plan_names_the_pinned_version_it_leaves_alone_and_the_window_without_ticks_says_what_to_do() {
    let dir = scratch("prune-pinned");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    type_at(&mut h, 1, " Une abeille.");
    save(&mut h);
    type_at(&mut h, 1, " Un chat.");
    save(&mut h);
    h.state_mut().session.run("version.pin", &json!({"version": 1, "pinned": true})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 3);

    h.get_by_label("Free up space…").click();
    step(&mut h, 3);
    h.get_by_label("Tick the versions to free in the list, then open this window again.");
    h.get_by_label("Close").click();
    step(&mut h, 3);

    ticks(&h)[1].click();
    step(&mut h, 2);
    ticks(&h)[2].click();
    step(&mut h, 2);
    h.get_by_label("Free up space…").click();
    step(&mut h, 3);
    h.get_by_label("1 version will give up its stored text.");
    h.get_by_label("1 version is left alone:");
    h.get_by_label_contains("·  Pinned");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_weight_warning_shows_above_200_mb_opens_the_plan_and_frees_nothing() {
    let dir = scratch("banner");
    let mut h = project_window(&dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0));
    type_at(&mut h, 1, " Une abeille.");
    save(&mut h);
    assert!(h.query_by_label_contains("The kept texts take").is_none(), "under the limit nothing is said");

    let root = h.state().session.project_root().unwrap();
    let filler = root.join("versions").join("zz");
    std::fs::create_dir_all(&filler).unwrap();
    std::fs::File::create(filler.join("filler")).unwrap().set_len(storycraft_project::VERSIONS_WARN_BYTES + 1).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 3);
    h.get_by_label_contains("The kept texts take 200.0 MB on disk.");
    assert_eq!(h.query_all_by_label("Free up space…").count(), 2, "the toolbar button and the one in the banner");
    h.query_all_by_label("Free up space…").last().unwrap().click();
    step(&mut h, 3);
    h.get_by_label("Tick the versions to free in the list, then open this window again.");
    h.get_by_label("Close").click();
    step(&mut h, 3);
    let listed = h.state_mut().session.run("version.list", &json!({})).unwrap();
    assert!(listed["versions"].as_array().unwrap().iter().all(|v| v["textKept"] == true), "the warning frees nothing by itself");
    assert_eq!(listed["disk"]["over"], true);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_versions -- --ignored renders_the_ai`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the AI chips, the pruning plan and the weight warning"]
fn renders_the_ai_and_prune_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render-ai");
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    let both = |h: &mut Window, name: &str| {
        for (dark, theme) in [(false, "clair"), (true, "sombre")] {
            h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
            shot(h, &format!("{name}-{theme}.png"));
        }
        h.state_mut().execute("ui.theme.light", json!({})).unwrap();
    };
    let mut h = project_window(&dir, Language::French, BAL, egui::vec2(1536.0, 960.0));
    type_at(&mut h, 1, " Une abeille bourdonne près d'elle.");
    save(&mut h);
    h.state_mut().execute("version.save", json!({"label": "Avant la lecture"})).unwrap();
    accept_ai(&mut h, 3, "p1", "Quelle chaleur", "Quelle chaleur écrasante");
    accept_ai(&mut h, 7, "p2", "un plateau", "un plateau d'argent");
    save(&mut h);
    type_at(&mut h, 11, " Dehors, la nuit tombe.");
    save(&mut h);
    h.state_mut().session.run("version.pin", &json!({"version": 1, "pinned": true})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 3);
    h.query_all_by_label_contains("IA 2").next().unwrap().hover();
    step(&mut h, 4);
    both(&mut h, "trace-ia-01-liste-puce-infobulle");
    h.set_size(egui::vec2(1280.0, 720.0));
    shot(&mut h, "trace-ia-01-liste-puce-infobulle-1280x720.png");
    h.set_size(egui::vec2(1536.0, 960.0));

    let named = h.state_mut().session.run("version.list", &json!({})).unwrap()["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["label"] == "Avant la lecture")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    versions_ui::compare(h.state_mut(), &versions_ui::Pick::Version(named), &versions_ui::Pick::Draft).unwrap();
    step(&mut h, 4);
    h.query_all_by_label_contains("changement").next().unwrap().click();
    step(&mut h, 4);
    h.query_all_by_label_contains("IA · opus-test").last().unwrap().hover();
    step(&mut h, 4);
    both(&mut h, "trace-ia-02-comparaison-puces");
    h.set_size(egui::vec2(1280.0, 720.0));
    shot(&mut h, "trace-ia-02-comparaison-puces-1280x720.png");
    h.set_size(egui::vec2(1536.0, 960.0));
    versions_ui::close_compare(h.state_mut());
    step(&mut h, 3);

    ticks(&h)[2].click();
    step(&mut h, 2);
    ticks(&h)[3].click();
    step(&mut h, 2);
    h.get_by_label("Libérer l’espace…").click();
    step(&mut h, 4);
    both(&mut h, "elagage-01-plan");
    h.set_size(egui::vec2(1280.0, 720.0));
    shot(&mut h, "elagage-01-plan-1280x720.png");
    h.set_size(egui::vec2(1536.0, 960.0));
    h.get_by_label("Annuler").click();
    step(&mut h, 3);

    let root = h.state().session.project_root().unwrap();
    let filler = root.join("versions").join("zz");
    std::fs::create_dir_all(&filler).unwrap();
    std::fs::File::create(filler.join("filler")).unwrap().set_len(storycraft_project::VERSIONS_WARN_BYTES + 30 * 1024 * 1024).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": false})).unwrap();
    h.state_mut().execute("ui.versions", json!({"on": true})).unwrap();
    step(&mut h, 4);
    both(&mut h, "elagage-02-avertissement");
    h.set_size(egui::vec2(1280.0, 720.0));
    shot(&mut h, "elagage-02-avertissement-1280x720.png");
    let _ = std::fs::remove_dir_all(&dir);
}
