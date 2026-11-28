//! The story bible screens (SC-013b), driven through the headless window: sheets, the canon gesture,
//! the rename dialog and the Inspector's Character tab, all through real clicks and typing.

use std::path::{Path, PathBuf};

use egui::Event;
use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_doc::{Element, Pos};
use scriptcraft_engine::{Selection, Session};
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::shell::Mode;
use serde_json::json;
use storycraft_bible::{CanonStatus, EntityRef};

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str = "INT. CUISINE - JOUR\n\nRose entre. La rose se fane sur la table.\n\nROSE\nIl fait chaud.\n\nMARC\nTu viens ?\n\nINT. SALON - JOUR\n\nMarc s'assoit.\n\nROSE\nJe reste.\n";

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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-bible-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(dir: &Path, language: Language) -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = language;
    app.prefs.layout.inspector_open = true;
    app
}

/// A window over the project `Rose.storycraft` made from `SCRIPT`, in `language`.
fn project_window(dir: &Path, language: Language) -> (Window, PathBuf) {
    let file = dir.join("rose.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let root = dir.join("Rose.storycraft");
    let mut h = harness(app_in(dir, language), egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 2);
    (h, root)
}

fn open_bible(h: &mut Window) {
    h.state_mut().execute("ui.mode", json!({"mode": "bible"})).unwrap();
    step(h, 3);
}

/// Focus the text field `hint` (by its hint text) and type `text` into it.
fn type_into(h: &mut Window, hint: &str, text: &str) {
    h.get_by_label(hint).click();
    step(h, 2);
    h.state_mut().synthetic.push(Event::Text(text.to_string()));
    step(h, 3);
}

/// Type into whatever has the keyboard (the rename dialog selects its field's text when it opens).
fn type_focused(h: &mut Window, text: &str) {
    h.state_mut().synthetic.push(Event::Text(text.to_string()));
    step(h, 3);
}

fn click(h: &mut Window, label: &str) {
    h.get_by_label(label).click();
    step(h, 3);
}

fn names(h: &Window) -> Vec<String> {
    let mut v: Vec<String> = h.state().session.bible().unwrap().unwrap().characters().map(|c| c.name.clone()).collect();
    v.sort();
    v
}

fn script_text(h: &Window) -> Vec<String> {
    h.state().session.script.paras.iter().map(|p| p.text.clone()).collect()
}

fn undo(h: &mut Window) {
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(h, 3);
}

#[test]
fn a_plain_script_is_told_the_bible_needs_a_project() {
    let dir = scratch("plain");
    let file = dir.join("plain.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let mut h = harness(app_in(&dir, Language::French), egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().run_log = Some(Vec::new());
    open_bible(&mut h);
    h.get_by_label("La bible a besoin d’un projet");
    h.get_by_label_contains("simple scénario");
    h.get_by_label("Créer un projet enrichi…").click();
    step(&mut h, 3);
    let log = h.state().run_log.clone().unwrap();
    assert!(log.iter().any(|(id, _)| id == "ui.createProject"), "the button runs the existing command: {log:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_character_made_with_an_alias_is_one_undo_step_and_an_alias_alone_is_another() {
    let dir = scratch("create");
    let (mut h, _) = project_window(&dir, Language::English);
    open_bible(&mut h);
    click(&mut h, "New character");
    type_into(&mut h, "Name", "Camille");
    type_into(&mut h, "Aliases, separated by commas", "Cam, la Rouquine");
    click(&mut h, "Create");

    assert_eq!(names(&h), ["Camille"]);
    let bible = h.state().session.bible().unwrap().unwrap();
    let camille = bible.resolve_name("Cam").expect("the alias resolves to the sheet");
    assert_eq!(camille.aliases, ["Cam", "la Rouquine"]);
    assert!(h.query_by_label("la Rouquine").is_some(), "the alias is a chip on the sheet");

    type_into(&mut h, "Add an alias…", "Mimi");
    click(&mut h, "Add alias");
    assert!(h.state().session.bible().unwrap().unwrap().resolve_name("Mimi").is_some());

    undo(&mut h);
    let bible = h.state().session.bible().unwrap().unwrap();
    assert!(bible.resolve_name("Mimi").is_none(), "the first undo takes the alias alone");
    assert!(bible.resolve_name("Cam").is_some(), "and leaves the character");
    undo(&mut h);
    let bible = h.state().session.bible().unwrap().unwrap();
    assert!(bible.resolve_name("Camille").is_none() && bible.resolve_name("Cam").is_none(), "the second undo takes the character and its alias");
    assert!(names(&h).is_empty());
    h.state_mut().execute("edit.redo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(names(&h), ["Camille"], "redo brings the sheet back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_sheet_is_there_after_reopening_the_project() {
    let dir = scratch("persist");
    let (mut h, root) = project_window(&dir, Language::English);
    open_bible(&mut h);
    click(&mut h, "New character");
    type_into(&mut h, "Name", "Camille");
    click(&mut h, "Create");
    h.state_mut().nav_tab = 1;
    step(&mut h, 3);
    click(&mut h, "+ Place");
    type_into(&mut h, "Name", "Le jardin");
    click(&mut h, "Create");
    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("ui.closeProject", json!({})).unwrap();
    step(&mut h, 3);
    assert!(h.state().session.bible().is_none(), "no project, no bible");

    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    open_bible(&mut h);
    assert_eq!(names(&h), ["Camille"]);
    h.state_mut().nav_tab = 1;
    step(&mut h, 3);
    assert!(h.query_by_label("Camille").is_some(), "the Navigator lists the sheet");
    assert!(h.query_by_label("Le jardin").is_some(), "and the place, in its group");
    h.get_by_label("PLACES");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A hypothesis added through the sheet's own form.
fn add_a_hypothesis(h: &mut Window) {
    type_into(h, "Fact, e.g. Age", "Age");
    type_into(h, "Value", "54");
    h.get_all_by_role_and_label(egui::accesskit::Role::CheckBox, "Hypothesis").next().expect("the fact form checkbox").click();
    step(h, 2);
    click(h, "Add fact");
}

#[test]
fn only_the_confirm_as_canon_click_promotes_a_fact() {
    let dir = scratch("canon");
    let (mut h, _) = project_window(&dir, Language::English);
    open_bible(&mut h);
    click(&mut h, "New character");
    type_into(&mut h, "Name", "Camille");
    click(&mut h, "Create");
    add_a_hypothesis(&mut h);

    let fact_status = |h: &Window| {
        let bible = h.state().session.bible().unwrap().unwrap();
        let f = bible.facts().next().expect("the fact");
        (f.standing.status, f.standing.confirmed_by.clone())
    };
    assert_eq!(fact_status(&h), (CanonStatus::Hypothesis, None), "added as a hypothesis: not canon");
    assert!(h.query_all_by_role_and_label(egui::accesskit::Role::Label, "Hypothesis").count() >= 2, "the badge and the legend say so");

    // Nothing else the sheet offers turns it into canon: not saving, not undoing, not reopening.
    h.state_mut().execute("file.save", json!({})).unwrap();
    step(&mut h, 2);
    assert_eq!(fact_status(&h).0, CanonStatus::Hypothesis);

    click(&mut h, "Confirm as canon");
    assert_eq!(fact_status(&h).0, CanonStatus::Canonical, "the click is the confirmation");
    assert_eq!(fact_status(&h).1.as_deref(), Some("author"), "it records who confirmed");
    assert!(h.query_by_label("Confirm as canon").is_none(), "nothing left to confirm");
    undo(&mut h);
    assert_eq!(fact_status(&h).0, CanonStatus::Hypothesis, "one undo takes the confirmation back");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every `.rs` file under the crates and apps, without the bible crate that defines the type.
fn sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if !matches!(p.file_name().and_then(|n| n.to_str()), Some("target" | "storycraft-bible" | "tests")) {
                    walk(&p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for d in ["crates", "apps", "xtask"] {
        walk(&root.join(d), &mut files);
    }
    files.into_iter().filter_map(|p| std::fs::read_to_string(&p).ok().map(|s| (p, s))).collect()
}

#[test]
fn a_human_confirmation_is_built_in_exactly_one_place() {
    let mut builders = Vec::new();
    for (path, text) in sources() {
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("HumanConfirmation::by(") || code.contains("HumanConfirmation {") {
                builders.push(format!("{}:{}", path.file_name().and_then(|f| f.to_str()).unwrap_or("?"), n + 1));
            }
        }
    }
    assert_eq!(builders.len(), 1, "HumanConfirmation is built at {builders:?}");
    assert!(builders[0].starts_with("bible_ui.rs:"), "and it is the canon click's handler: {builders:?}");
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bible_ui.rs")).unwrap();
    let handler = src.split("pub(crate) fn promote_to_canon").nth(1).expect("the handler");
    let body: String = handler.lines().take(8).collect::<Vec<_>>().join("\n");
    assert!(body.contains("HumanConfirmation::by("), "the one builder sits in promote_to_canon");
    // The only caller of the handler is a button click on the sheet.
    let calls: usize =
        sources().iter().flat_map(|(_, t)| t.lines().filter(|l| l.contains("promote_to_canon(app") && !l.contains("fn promote_to_canon"))).count();
    assert_eq!(calls, 2, "the sheet's two confirm buttons (entity, entry) are the callers");
}

fn rename_to_camille(h: &mut Window) {
    open_bible(h);
    h.state_mut().nav_tab = 1;
    step(h, 3);
    // The first cue without a sheet is ROSE's.
    h.get_all_by_label("Create the sheet").next().expect("a cue without a sheet").click();
    step(h, 3);
}

#[test]
fn a_rename_leaves_the_unticked_suspect_alone_and_one_undo_restores_text_and_bible() {
    let dir = scratch("rename");
    let (mut h, _) = project_window(&dir, Language::English);
    let before = script_text(&h);
    rename_to_camille(&mut h);
    assert_eq!(names(&h), ["Rose"], "the sheet was made from the cue");

    click(&mut h, "Rename…");
    type_focused(&mut h, "Camille");
    step(&mut h, 2);
    h.get_by_label("2 cues and 1 mentions will change.");
    assert!(h.query_by_label_contains("La rose se fane").is_some(), "the suspect is listed");
    let suspect = h.get_by_label_contains("La rose se fane");
    assert!(!suspect.accesskit_node().toggled().is_some_and(|t| t == egui::accesskit::Toggled::True), "and it is not ticked");

    let steps_before = h.state().session.undo_label();
    click(&mut h, "Rename");
    let after = script_text(&h);
    assert_eq!(after[1], "Camille entre. La rose se fane sur la table.", "the certain mention changed, the suspect did not");
    assert_eq!((after[2].as_str(), after[8].as_str()), ("CAMILLE", "CAMILLE"), "both cues changed");
    assert_eq!(names(&h), ["Camille"]);
    assert_eq!(h.state().session.undo_label(), Some("Rename character"));
    assert_ne!(steps_before, Some("Rename character"));

    undo(&mut h);
    assert_eq!(script_text(&h), before, "one undo gives the text back");
    assert_eq!(names(&h), ["Rose"], "and the bible with it");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_ticked_suspect_is_renamed_too() {
    let dir = scratch("rename-ticked");
    let (mut h, _) = project_window(&dir, Language::English);
    rename_to_camille(&mut h);
    click(&mut h, "Rename…");
    type_focused(&mut h, "Camille");
    h.get_by_label_contains("La rose se fane").click();
    step(&mut h, 3);
    click(&mut h, "Rename");
    assert_eq!(script_text(&h)[1], "Camille entre. La camille se fane sur la table.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_character_tab_shows_where_the_cue_under_the_caret_appears() {
    let dir = scratch("inspector");
    let (mut h, _) = project_window(&dir, Language::English);
    rename_to_camille(&mut h);
    open_writing(&mut h);
    let cue = h.state().session.script.paras.iter().position(|p| p.element == Element::Character).unwrap();
    h.state_mut().session.sel = Selection::caret(Pos::new(cue, 2));
    h.state_mut().inspector_tab = 1;
    step(&mut h, 3);
    h.get_by_label("Appearances");
    h.get_by_label("Sc.1");
    h.get_by_label("Sc.2");
    assert!(h.query_by_label("Sc.3").is_none());
    assert!(h.get_all_by_label("2").next().is_some(), "two lines");

    // The caret in another speaker's speech: that character has no sheet.
    let marc = h.state().session.script.paras.iter().position(|p| p.text == "Tu viens ?").unwrap();
    h.state_mut().session.sel = Selection::caret(Pos::new(marc, 1));
    step(&mut h, 3);
    h.get_by_label("This name has no sheet in the bible.");
    assert!(h.query_by_label("Sc.1").is_none());

    // Back on Rose, the button opens the sheet in the Bible mode.
    h.state_mut().session.sel = Selection::caret(Pos::new(cue, 2));
    step(&mut h, 3);
    click(&mut h, "Open in the Bible");
    assert_eq!(h.state().placeholder, Some(Mode::Bible));
    assert_eq!(
        scriptcraft_ui_egui::bible_ui::selected_sheet(h.state()).cloned(),
        Some(EntityRef::character(h.state().session.bible().unwrap().unwrap().resolve_name("Rose").unwrap().id.clone()))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn open_writing(h: &mut Window) {
    h.state_mut().execute("ui.mode", json!({"mode": "writing"})).unwrap();
    step(h, 3);
}
