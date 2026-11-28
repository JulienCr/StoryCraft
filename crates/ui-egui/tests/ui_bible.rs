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
    h.state_mut().nav_tab = 1;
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
    assert!(h.query_by_label("Camille").is_none() && h.query_by_label("la Rouquine").is_none(), "the screen follows the undo");
    h.state_mut().execute("edit.redo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(names(&h), ["Camille"], "redo brings the sheet back");
    assert!(h.query_by_label("Camille").is_some(), "the Navigator lists it again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_alias_is_removed_with_the_cross_of_its_chip_and_one_undo_brings_it_back() {
    let dir = scratch("alias-cross");
    let (mut h, _) = project_window(&dir, Language::English);
    new_character(&mut h, "Camille");
    type_into(&mut h, "Add an alias…", "Cam");
    click(&mut h, "Add alias");
    type_into(&mut h, "Add an alias…", "Mimi");
    click(&mut h, "Add alias");
    assert_eq!(live_bible(&h).resolve_name("Camille").unwrap().aliases, ["Cam", "Mimi"]);

    h.get_all_by_label("×").next().expect("a cross on the first chip").click();
    step(&mut h, 3);
    let bible = live_bible(&h);
    assert_eq!(bible.resolve_name("Camille").unwrap().aliases, ["Mimi"]);
    assert!(bible.resolve_name("Cam").is_none(), "the name is free again");
    assert!(h.query_by_label("Cam").is_none(), "and the chip is gone");
    undo(&mut h);
    assert_eq!(live_bible(&h).resolve_name("Camille").unwrap().aliases, ["Cam", "Mimi"]);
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

/// Every `.rs` file of the repository, tests included, without `target` and the bible crate that defines the type.
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                let skipped = matches!(p.file_name().and_then(|n| n.to_str()), Some("target" | ".git" | ".claude" | "storycraft-bible"));
                if !skipped {
                    walk(&p, out);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."), &mut files);
    let read = |p: PathBuf| std::fs::read_to_string(&p).ok().map(|s| (p.to_string_lossy().replace('\\', "/"), s));
    files.into_iter().filter_map(read).collect()
}

/// The lines of `text` outside the allowed places of the canon click's file: its module-level `use`
/// and the body of `promote_to_canon`. Everywhere else every line counts.
fn lines_outside_the_handler(path: &str, text: &str) -> Vec<(usize, String)> {
    let handler_file = path.ends_with("crates/ui-egui/src/bible_ui.rs");
    let (mut in_use, mut in_fn) = (false, false);
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        in_use |= handler_file && line.starts_with("    use ");
        in_fn |= handler_file && line.contains("fn promote_to_canon");
        if !(in_use || in_fn) {
            out.push((n + 1, line.to_string()));
        }
        in_use &= !line.trim_end().ends_with(';');
        in_fn &= line != "    }";
    }
    out
}

/// Whether `line` uses `word` as an identifier, or calls it as a function when `call` is set.
fn uses_word(line: &str, word: &str, call: bool) -> bool {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(word).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + word.len()..].chars().next();
        let whole = !before.is_some_and(ident) && !after.is_some_and(ident);
        if call { whole && after == Some('(') && before.is_some_and(|c| c == '.' || c == ':') } else { whole }
    })
}

#[test]
fn the_confirmation_type_is_named_only_in_the_canon_click_handler() {
    // Spelled in two halves so that this file does not name the type, nor the call, itself.
    let token = ["Human", "Confirmation"].concat();
    let promote = ["prom", "ote"].concat();
    let mut stray = Vec::new();
    let mut named_in_the_handler = 0;
    for (path, text) in sources() {
        for (n, line) in lines_outside_the_handler(&path, &text) {
            if uses_word(&line, &token, false) || uses_word(&line, &promote, true) {
                stray.push(format!("{path}:{n}"));
            }
        }
        if path.ends_with("crates/ui-egui/src/bible_ui.rs") {
            named_in_the_handler = text.lines().filter(|l| uses_word(l, &token, false)).count();
        }
    }
    assert!(stray.is_empty(), "the confirmation is named, or `promote` called, outside promote_to_canon: {stray:?}");
    assert!(named_in_the_handler >= 2, "the scan found the handler's own `use` and body ({named_in_the_handler})");
}

#[test]
fn the_scan_catches_an_aliased_confirmation_in_another_handler() {
    let token = ["Human", "Confirmation"].concat();
    let mutant = format!("fn demote() {{\n    use storycraft_bible::{token} as Hc;\n    let by = Hc::by(\"mallory\");\n}}\n");
    let flagged = lines_outside_the_handler("crates/ui-egui/src/bible_ui/sheet.rs", &mutant);
    assert!(flagged.iter().any(|(_, l)| uses_word(l, &token, false)), "an alias in the sheet is flagged");
    assert!(!uses_word("NeedsXConfirmation(_)", "Confirmation", false) && uses_word("use a::Confirmation as C;", "Confirmation", false));
    let flagged = lines_outside_the_handler(
        "crates/ui-egui/src/bible_ui.rs",
        &format!("    use storycraft_bible::{token};\n    fn other() {{\n        {token}::by(\"x\");\n    }}\n"),
    );
    assert!(flagged.iter().any(|(_, l)| l.contains("::by(")), "and so is a use of it in another function of the handler's file");
}

#[test]
fn a_typed_fact_is_canon_by_the_authors_own_act_and_going_back_to_hypothesis_names_nobody() {
    let dir = scratch("typed");
    let (mut h, _) = project_window(&dir, Language::English);
    h.state_mut().execute("title.set", json!({"field": "author", "value": "Ada Lovelace"})).unwrap();
    new_character(&mut h, "Camille");
    type_into(&mut h, "Fact, e.g. Age", "Age");
    type_into(&mut h, "Value", "54");
    click(&mut h, "Add fact");
    let fact = |h: &Window| live_bible(h).facts().next().expect("the fact").standing.clone();
    let typed = fact(&h);
    assert_eq!(typed.status, CanonStatus::Canonical, "an unchecked hypothesis box means canon");
    assert_eq!(typed.provenance, storycraft_bible::Provenance::Manual);
    assert_eq!(typed.confirmed_by.as_deref(), Some("Ada Lovelace"), "with the author's name on it, as the confirm button does");

    click(&mut h, "Mark as hypothesis");
    let back = fact(&h);
    assert_eq!((back.status, back.confirmed_by), (CanonStatus::Hypothesis, None), "no confirmer survives the way back");
    assert_eq!(back.provenance, storycraft_bible::Provenance::Manual);
    let _ = std::fs::remove_dir_all(&dir);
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

/// Make a character through the creation form; its sheet is then on screen.
fn new_character(h: &mut Window, name: &str) {
    open_bible(h);
    h.state_mut().nav_tab = 1;
    step(h, 3);
    click(h, "+ Character");
    type_into(h, "Name", name);
    click(h, "Create");
}

/// Run a bible action planned from the live bible, as one `bible.apply`.
fn apply(h: &mut Window, plan: impl FnOnce(&storycraft_bible::Bible) -> storycraft_bible::Result<Vec<storycraft_project::SidePatch>>) {
    let patches = plan(&live_bible(h)).unwrap();
    h.state_mut().execute("bible.apply", json!({"patches": patches})).unwrap();
    step(h, 3);
}

fn live_bible(h: &Window) -> storycraft_bible::Bible {
    h.state().session.bible().unwrap().unwrap()
}

#[test]
fn identity_fields_are_written_when_they_lose_the_keyboard_as_one_undo_step() {
    let dir = scratch("identity");
    let (mut h, _) = project_window(&dir, Language::English);
    new_character(&mut h, "Camille");
    type_into(&mut h, "Who this character is", "Une pianiste.");
    assert_eq!(live_bible(&h).resolve_name("Camille").unwrap().description, "", "still being typed");
    click(&mut h, "Delete");
    assert!(names(&h).is_empty(), "the click elsewhere first wrote the field, then deleted the sheet");
    undo(&mut h);
    assert_eq!(live_bible(&h).resolve_name("Camille").unwrap().description, "Une pianiste.", "the description was its own step");
    undo(&mut h);
    assert_eq!(live_bible(&h).resolve_name("Camille").unwrap().description, "");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn closing_the_window_writes_a_field_still_being_typed_and_asks_before_leaving() {
    let dir = scratch("close-draft");
    let (mut h, _) = project_window(&dir, Language::English);
    new_character(&mut h, "Camille");
    h.state_mut().execute("file.save", json!({})).unwrap();
    type_into(&mut h, "Who this character is", "Une pianiste.");
    assert!(!h.state().session.dirty, "the draft alone does not mark the project unsaved");
    assert!(!h.state_mut().close_requested(), "the typed text is unsaved work: the window asks first");
    assert_eq!(live_bible(&h).resolve_name("Camille").unwrap().description, "Une pianiste.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_deleted_place_stays_restorable_after_a_reopen() {
    let dir = scratch("deleted");
    let (mut h, root) = project_window(&dir, Language::English);
    open_bible(&mut h);
    h.state_mut().nav_tab = 1;
    step(&mut h, 3);
    click(&mut h, "+ Place");
    type_into(&mut h, "Name", "Le jardin");
    click(&mut h, "Create");
    click(&mut h, "Delete");
    assert_eq!(live_bible(&h).locations().count(), 0);
    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("ui.closeProject", json!({})).unwrap();
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    open_bible(&mut h);
    h.state_mut().nav_tab = 1;
    step(&mut h, 3);
    click(&mut h, "DELETED (1)");
    click(&mut h, "Restore");
    assert_eq!(live_bible(&h).locations().map(|l| l.name.clone()).collect::<Vec<_>>(), ["Le jardin"]);
    assert!(h.query_by_label("DELETED (1)").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_dangling_source_and_a_broken_row_are_listed_in_the_bible_view() {
    let dir = scratch("problems");
    let (mut h, _) = project_window(&dir, Language::English);
    new_character(&mut h, "Camille");
    let fact = storycraft_bible::Fact::new("f-1", EntityRef::character(live_bible(&h).resolve_name("Camille").unwrap().id.clone()), "eyes", "green");
    let mut fact = fact;
    fact.source.scene = Some(storycraft_bible::SceneRef("gone-scene".into()));
    apply(&mut h, |b| b.create_fact(fact));
    h.get_by_label_contains("points at a scene that is no longer in the script");
    h.get_by_label("To check (1)");
    // A relation to a character who was deleted afterwards is a broken row the bible reports too.
    new_character(&mut h, "Marc");
    let ids: Vec<String> = live_bible(&h).characters().map(|c| c.id.clone()).collect();
    let relation = storycraft_bible::Relation::new("r-1", EntityRef::character(&ids[0]), EntityRef::character(&ids[1]), "knows");
    apply(&mut h, |b| b.create_relation(relation));
    h.get_all_by_label("Delete").next().expect("the sheet's own button comes first").click();
    step(&mut h, 3);
    h.get_by_label("To check (2)");
    h.get_by_label_contains("relation r-1 points at");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn episode_sheets_are_shown_on_the_shared_sheet_and_a_rename_reports_the_one_it_leaves() {
    let dir = scratch("episodes");
    let (mut h, _) = project_window(&dir, Language::English);
    new_character(&mut h, "Rose");
    let rose = live_bible(&h).resolve_name("Rose").unwrap().id.clone();
    apply(&mut h, |b| b.override_character(&rose, "ep-2", "c-rose-ep2", |c| c.name = "La Baronne".into()));
    h.get_by_label("Episode sheets");
    h.get_by_label_contains("ep-2 · La Baronne · Has its own name");
    click(&mut h, "Rename…");
    type_focused(&mut h, "Camille");
    h.get_by_label("Episode sheets left as they are");
    h.get_by_label("La Baronne (episode ep-2) keeps its own name.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_rename_to_a_name_another_character_holds_is_refused_in_the_dialog() {
    let dir = scratch("taken");
    let (mut h, _) = project_window(&dir, Language::English);
    new_character(&mut h, "Rose");
    new_character(&mut h, "Marc");
    h.state_mut().nav_tab = 1;
    step(&mut h, 3);
    h.get_by_label("Rose").click();
    step(&mut h, 3);
    click(&mut h, "Rename…");
    type_focused(&mut h, "Marc");
    h.get_by_label_contains("already belongs to another character");
    assert!(h.get_by_label("Rename").accesskit_node().is_disabled(), "nothing can be applied");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_project_the_characters_tab_keeps_listing_the_script_cues() {
    let dir = scratch("cues");
    let file = dir.join("plain.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let mut h = harness(app_in(&dir, Language::English), egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().nav_tab = 1;
    h.state_mut().inspector_tab = 1;
    step(&mut h, 3);
    h.get_by_label("ROSE");
    h.get_by_label("The bible needs a project");
    let _ = std::fs::remove_dir_all(&dir);
}

const COMTESSE_SCRIPT: &str = "INT. LE JARDIN - JOUR\n\nUn jardin à la française. La Comtesse s'évente sur un banc de pierre ; on dirait que la comtesse a trop chaud.\n\nLA COMTESSE\nQuelle chaleur, mon cher Armand !\n\nARMAND\nMadame la Comtesse, vous êtes en avance.\n\nLA COMTESSE\nJe suis toujours en avance sur mes regrets.\n\nINT. LE SALON - JOUR\n\nJuliette apporte un plateau. La Comtesse se tait.\n\nJULIETTE\nMadame désire autre chose ?\n\nINT. LA CAVE - NUIT\n\nArmand descend l'escalier.\n";

/// A French window over a project whose bible holds the mock-up's cast, built with the bible's own operations.
fn comtesse_window(dir: &Path, size: egui::Vec2) -> Window {
    use storycraft_bible::{Character, Fact, Location, Relation, Source, Standing};
    let file = dir.join("bal.fountain");
    std::fs::write(&file, COMTESSE_SCRIPT).unwrap();
    let mut h = harness(app_in(dir, Language::French), size);
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": dir.join("Bal.storycraft").to_str().unwrap()})).unwrap();
    let scene = |h: &Window, i| storycraft_bible::scene_ref_of(&h.state().session.script, i);
    let (first, second) = (scene(&h, 0), scene(&h, 1));
    let apply = |h: &mut Window, build: &dyn Fn(&storycraft_bible::Bible) -> Vec<storycraft_project::SidePatch>| {
        let bible = h.state().session.bible().unwrap().unwrap();
        h.state_mut().execute("bible.apply", json!({"patches": build(&bible)})).unwrap();
    };
    let mut comtesse = Character::new("c-comtesse", "La Comtesse");
    comtesse.aliases = vec!["Madame de Valmont".into(), "Hélène".into(), "Comtesse".into()];
    comtesse.description = "Maîtresse de maison, elle maîtrise les apparences.".into();
    comtesse.arcs =
        vec!["Acte I · Le masque : elle maîtrise les apparences".into(), "Acte II · La fissure : trois ans plus tard, elle perd le contrôle".into()];
    for c in [comtesse, Character::new("c-armand", "Armand"), Character::new("c-juliette", "Juliette"), Character::new("c-comte", "Le Comte")] {
        apply(&mut h, &|b| b.create_character(c.clone()).unwrap());
    }
    for (id, name) in [("l-jardin", "Le jardin"), ("l-salon", "Le salon"), ("l-cave", "La cave")] {
        apply(&mut h, &|b| b.create_location(Location::new(id, name)).unwrap());
    }
    let me = EntityRef::character("c-comtesse");
    for (id, predicate, value) in [("f-age", "Âge", "54 ans"), ("f-role", "Fonction", "Maîtresse de maison")] {
        apply(&mut h, &|b| b.create_fact(Fact::new(id, me.clone(), predicate, value)).unwrap());
    }
    // A source scene that is no longer in the script, so the sheet ends on its « À vérifier » section.
    let mut orphan = Fact::new("f-eyes", me.clone(), "Yeux", "verts");
    orphan.source.scene = Some(storycraft_bible::SceneRef("scene-disparue".into()));
    apply(&mut h, &|b| b.create_fact(orphan.clone()).unwrap());
    let relations = [
        ("r-armand", "c-armand", "ancien amant", first, None, true),
        ("r-juliette", "c-juliette", "servante et confidente", second, None, true),
        ("r-comte", "c-comte", "mari disparu", None, Some("Note n° 3"), false),
    ];
    for (id, other, nature, scene, reference, canon) in relations {
        let mut r = Relation::new(id, me.clone(), EntityRef::character(other), nature);
        r.source = Source { scene, reference: reference.map(str::to_string), version: None };
        if !canon {
            r.standing = Standing { status: CanonStatus::Hypothesis, provenance: storycraft_bible::Provenance::Manual, confirmed_by: None };
        }
        apply(&mut h, &|b| b.create_relation(r.clone()).unwrap());
    }
    step(&mut h, 3);
    h
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_bible -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the bible screens"]
fn renders_the_bible_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render");
    let mut h = comtesse_window(&dir, egui::vec2(1536.0, 960.0));
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    h.state_mut().nav_tab = 1;
    h.state_mut().inspector_tab = 1;
    scriptcraft_ui_egui::bible_ui::open_sheet(h.state_mut(), EntityRef::character("c-comtesse"));
    step(&mut h, 4);
    shot(&mut h, "bible-01-fiche.png");

    click(&mut h, "Renommer…");
    type_focused(&mut h, "Madame de Valmont");
    shot(&mut h, "bible-02-renommer.png");
    click(&mut h, "Annuler");

    open_writing(&mut h);
    let cue = h.state().session.script.paras.iter().position(|p| p.element == Element::Character).unwrap();
    h.state_mut().session.sel = Selection::caret(Pos::new(cue, 3));
    shot(&mut h, "bible-03-inspecteur-personnage.png");

    h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
    scriptcraft_ui_egui::bible_ui::open_sheet(h.state_mut(), EntityRef::character("c-comtesse"));
    shot(&mut h, "bible-05-fiche-sombre.png");
    h.state_mut().execute("ui.theme.light", json!({})).unwrap();

    // The smallest window the shell is checked at.
    let dir_small = scratch("render-small");
    let mut small = comtesse_window(&dir_small, egui::vec2(1280.0, 720.0));
    small.state_mut().nav_tab = 1;
    small.state_mut().inspector_tab = 1;
    scriptcraft_ui_egui::bible_ui::open_sheet(small.state_mut(), EntityRef::character("c-comtesse"));
    shot(&mut small, "bible-06-1280x720.png");
    let _ = std::fs::remove_dir_all(&dir_small);

    // A window tall enough to show the whole sheet, down to what the bible finds wrong with itself.
    let dir_tall = scratch("render-tall");
    let mut tall = comtesse_window(&dir_tall, egui::vec2(1536.0, 1500.0));
    tall.state_mut().nav_tab = 1;
    tall.state_mut().inspector_tab = 1;
    scriptcraft_ui_egui::bible_ui::open_sheet(tall.state_mut(), EntityRef::character("c-comtesse"));
    shot(&mut tall, "bible-04-fiche-bas.png");
    let _ = std::fs::remove_dir_all(&dir_tall);
    let _ = std::fs::remove_dir_all(&dir);
}
