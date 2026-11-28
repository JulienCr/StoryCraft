//! The scene sheet of the Inspector's Scene tab (SC-014), driven through the headless window: fields
//! typed with real clicks and keys, undo, closing, saving and reopening, and the bible links.

use std::path::{Path, PathBuf};

use egui::Event;
use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_engine::project_file::SceneSheet;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::shell::Mode;
use serde_json::json;
use storycraft_bible::{Bible, Character, EntityRef, Fact, Relation, SceneRef, Standing};

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str =
    "INT. CUISINE - JOUR\n\nRose entre.\n\nROSE\nIl fait chaud.\n\nMARC\nTu viens ?\n\nINT. SALON - JOUR\n\nMarc s'assoit.\n\nROSE\nJe reste.\n";

const OBJECTIVE: &str = "What the main character of the scene wants";
const CONFLICT: &str = "What stands in the way";
const STAKES: &str = "What can be won or lost";
const TURNING: &str = "What has changed by the end of the scene";
const TIMELINE: &str = "Story day, for example 3";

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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-scene-sheet-{name}-{}", std::process::id()));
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

/// A window over the project `Rose.storycraft` made from `script`.
fn project_with(dir: &Path, language: Language, script: &str, size: egui::Vec2) -> (Window, PathBuf) {
    let file = dir.join("rose.fountain");
    std::fs::write(&file, script).unwrap();
    let root = dir.join("Rose.storycraft");
    let mut h = harness(app_in(dir, language), size);
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    (h, root)
}

fn project_window(dir: &Path) -> (Window, PathBuf) {
    project_with(dir, Language::English, SCRIPT, egui::vec2(1280.0, 800.0))
}

fn click_field(h: &mut Window, hint: &str) {
    h.get_by_label(hint).click();
    step(h, 2);
}

/// Focus the field `hint` and type `text`; the caller moves the focus away to end the edit.
fn type_into(h: &mut Window, hint: &str, text: &str) {
    click_field(h, hint);
    h.state_mut().synthetic.push(Event::Text(text.to_string()));
    step(h, 3);
}

fn goto_scene(h: &mut Window, index: usize) {
    h.state_mut().execute("scene.goto", json!({"index": index})).unwrap();
    step(h, 3);
}

fn scene_id(h: &Window, index: usize) -> String {
    let s = &h.state().session;
    s.scene_id_of(s.script.scenes()[index].para).unwrap().to_string()
}

fn sheet_of(h: &Window, index: usize) -> SceneSheet {
    h.state().session.scene_sheets().unwrap().unwrap().get(&scene_id(h, index)).cloned().unwrap_or_default()
}

fn shown(h: &Window, hint: &str) -> String {
    h.get_by_label(hint).accesskit_node().value().unwrap_or_default().to_string()
}

fn undo(h: &mut Window) {
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(h, 3);
}

#[test]
fn each_field_is_one_undo_step() {
    let dir = scratch("undo");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, OBJECTIVE, "Get the coffee");
    type_into(&mut h, CONFLICT, "The pot is empty");
    type_into(&mut h, STAKES, "Her job");
    click_field(&mut h, TURNING);
    let sheet = sheet_of(&h, 0);
    assert_eq!((sheet.objective.as_str(), sheet.conflict.as_str(), sheet.stakes.as_str()), ("Get the coffee", "The pot is empty", "Her job"));

    undo(&mut h);
    let sheet = sheet_of(&h, 0);
    assert_eq!((sheet.objective.as_str(), sheet.conflict.as_str(), sheet.stakes.as_str()), ("Get the coffee", "The pot is empty", ""));
    undo(&mut h);
    assert_eq!(sheet_of(&h, 0).conflict, "", "the second undo took the conflict only");
    assert_eq!(sheet_of(&h, 0).objective, "Get the coffee");
    assert_eq!(shown(&h, OBJECTIVE), "Get the coffee", "the field shows the stored value again");
    undo(&mut h);
    assert!(sheet_of(&h, 0).is_blank());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_timeline_is_a_whole_number_and_anything_else_is_refused_without_a_step() {
    let dir = scratch("timeline");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, TIMELINE, "12");
    click_field(&mut h, OBJECTIVE);
    assert_eq!(sheet_of(&h, 0).timeline, Some(12));

    let label = h.state().session.undo_label();
    type_into(&mut h, TIMELINE, "x");
    click_field(&mut h, OBJECTIVE);
    assert_eq!(sheet_of(&h, 0).timeline, Some(12), "the draft was dropped, the day is still 12");
    assert_eq!(h.state().session.undo_label(), label, "and nothing was pushed");
    assert!(h.state().status_message().is_some_and(|m| m.contains("whole number")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_focused_field_is_written_when_the_window_asks_to_close() {
    let dir = scratch("close");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, CONFLICT, "The pot is empty");
    assert!(sheet_of(&h, 0).is_blank(), "still a draft: the field has the keyboard");
    h.state_mut().session.dirty = false;
    let close_now = h.state_mut().close_requested();
    assert_eq!(sheet_of(&h, 0).conflict, "The pot is empty");
    assert!(!close_now && h.state().confirm_close, "the window asks to save what the draft just changed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_draft_is_written_before_any_other_command_runs() {
    let dir = scratch("command");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, STAKES, "Her job");
    h.state_mut().execute("scene.goto", json!({"index": 1})).unwrap();
    assert_eq!(sheet_of(&h, 0).stakes, "Her job", "it went to the scene it was typed in, not to the one the caret moved to");
    assert!(sheet_of(&h, 1).is_blank());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_draft_the_engine_refuses_stays_on_screen_until_the_author_decides() {
    let dir = scratch("refused");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, CONFLICT, "The pot is empty");
    let para = h.state().session.script.scenes()[0].para;
    h.state_mut().session.script.paras.remove(para);
    h.state_mut().execute("scene.goto", json!({"index": 0})).unwrap();
    step(&mut h, 3);
    assert!(h.state().status_message().is_some(), "the refusal is reported");
    h.get_by_label("The pot is empty");
    h.get_by_label("Try again");

    h.state_mut().set_status("");
    step(&mut h, 400);
    h.get_by_label("The pot is empty");

    h.get_by_label("Discard").click();
    step(&mut h, 3);
    assert!(h.query_by_label("The pot is empty").is_none(), "discarded on purpose");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn closing_with_a_refused_draft_asks_first_even_when_nothing_else_is_unsaved() {
    let dir = scratch("refused-close");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, CONFLICT, "The pot is empty");
    let para = h.state().session.script.scenes()[0].para;
    h.state_mut().session.script.paras.remove(para);
    h.state_mut().session.dirty = false;
    let close_now = h.state_mut().close_requested();
    assert!(!close_now && h.state().confirm_close, "the typed text would be lost with the window");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saving_from_the_close_dialog_does_not_let_a_refused_draft_go() {
    let dir = scratch("refused-save");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, CONFLICT, "The pot is empty");
    let para = h.state().session.script.scenes()[0].para;
    h.state_mut().session.script.paras.remove(para);
    h.state_mut().session.dirty = false;
    assert!(!h.state_mut().close_requested());
    step(&mut h, 3);
    let (_, at) = h.state().dialog_buttons.iter().find(|(n, _)| n == "Save").cloned().expect("the close dialog is up");
    h.query_all_by_label("Save").find(|n| n.rect() == at).expect("its Save button").click();
    step(&mut h, 3);
    assert!(!h.state().quit_requested, "the typed text would be lost with the window");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_refused_draft_belongs_to_its_project_and_is_not_offered_in_another() {
    let dir = scratch("refused-project");
    let (mut h, root) = project_window(&dir);
    type_into(&mut h, CONFLICT, "The pot is empty");
    let para = h.state().session.script.scenes()[0].para;
    h.state_mut().session.script.paras.remove(para);
    h.state_mut().execute("scene.goto", json!({"index": 0})).unwrap();
    step(&mut h, 3);
    h.get_by_label("The pot is empty");

    let other = dir.join("Copy.storycraft");
    let file = dir.join("copy.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": other.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert_ne!(h.state().session.bible_key().map(|k| k.0), Some(root));
    assert!(h.query_by_label("The pot is empty").is_none(), "another project is not offered text refused by this one");
    assert!(h.query_by_label("Try again").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_sheet_survives_a_save_and_a_reopen() {
    let dir = scratch("reopen");
    let (mut h, root) = project_window(&dir);
    goto_scene(&mut h, 1);
    type_into(&mut h, TURNING, "She stays");
    click_field(&mut h, OBJECTIVE);
    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("project.close", json!({})).unwrap();
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    goto_scene(&mut h, 1);
    assert_eq!(shown(&h, TURNING), "She stays");
    goto_scene(&mut h, 0);
    assert_eq!(shown(&h, TURNING), "", "the other scene has its own sheet");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A sheet keyed by scene index would stay on the second scene while its own moves to the third.
#[test]
fn the_sheet_follows_its_scene_when_an_outside_edit_inserts_a_scene_before_it() {
    let dir = scratch("outside");
    let (mut h, root) = project_window(&dir);
    goto_scene(&mut h, 1);
    type_into(&mut h, OBJECTIVE, "Stay");
    click_field(&mut h, CONFLICT);
    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("project.close", json!({})).unwrap();

    let file = root.join("scripts/rose.fountain");
    let before = std::fs::read_to_string(&file).unwrap();
    let after = before.replacen("INT. CUISINE - JOUR", "INT. CAVE - NUIT\n\nIl fait noir.\n\nINT. CUISINE - JOUR", 1);
    assert_ne!(before, after);
    std::fs::write(&file, after).unwrap();
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();

    let headings: Vec<String> = h.state().session.script.scenes().iter().map(|s| s.heading.clone()).collect();
    assert_eq!(headings, ["INT. CAVE - NUIT", "INT. CUISINE - JOUR", "INT. SALON - JOUR"]);
    goto_scene(&mut h, 2);
    assert_eq!(shown(&h, OBJECTIVE), "Stay", "the salon kept its sheet");
    goto_scene(&mut h, 1);
    assert_eq!(shown(&h, OBJECTIVE), "", "the scene that took its old place has none");
    let _ = std::fs::remove_dir_all(&dir);
}

fn live_bible(h: &Window) -> Bible {
    h.state().session.bible().unwrap().unwrap()
}

fn apply(h: &mut Window, plan: impl FnOnce(&Bible) -> storycraft_bible::Result<Vec<storycraft_project::SidePatch>>) {
    let patches = plan(&live_bible(h)).unwrap();
    h.state_mut().execute("bible.apply", json!({"patches": patches})).unwrap();
    step(h, 3);
}

fn scene_ref(h: &Window, index: usize) -> SceneRef {
    storycraft_bible::scene_ref_of(&h.state().session.script, index).unwrap()
}

#[test]
fn the_characters_present_are_the_cues_plus_the_ones_added_by_hand() {
    let dir = scratch("cast");
    let (mut h, _) = project_window(&dir);
    for (id, name) in [("c-rose", "Rose"), ("c-clara", "Clara"), ("c-zoe", "Zoé")] {
        apply(&mut h, |b| b.create_character(Character::new(id, name)));
    }
    h.get_by_label("Open the sheet of Rose");
    h.get_by_label("MARC");
    assert!(h.query_by_label("Open the sheet of Clara").is_none(), "Clara has no cue and was not added");

    h.get_by_label("+ Add").click();
    step(&mut h, 3);
    assert!(h.query_by_label("Clara").is_some() && h.query_by_label("Zoé").is_some(), "the menu lists the characters not there yet");
    assert!(h.query_by_label("Rose").is_none(), "and not the one the cues already bring");
    h.get_by_label("Clara").click();
    step(&mut h, 3);
    assert_eq!(sheet_of(&h, 0).extra_characters, ["c-clara"]);
    h.get_by_label("Open the sheet of Clara");
    h.get_by_label("Remove Clara");

    goto_scene(&mut h, 1);
    assert!(h.query_by_label("Open the sheet of Clara").is_none(), "the sheet of the first scene is not the second's");
    goto_scene(&mut h, 0);
    undo(&mut h);
    assert!(h.query_by_label("Remove Clara").is_none(), "one undo took the addition away");
    h.get_by_label("+ Add").click();
    step(&mut h, 3);
    h.get_by_label("Clara").click();
    step(&mut h, 3);
    h.get_by_label("Remove Clara").click();
    step(&mut h, 3);
    assert!(sheet_of(&h, 0).extra_characters.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_character_chip_opens_its_bible_sheet() {
    let dir = scratch("chip");
    let (mut h, _) = project_window(&dir);
    apply(&mut h, |b| b.create_character(Character::new("c-rose", "Rose")));
    h.get_by_label("Open the sheet of Rose").click();
    step(&mut h, 3);
    assert_eq!(scriptcraft_ui_egui::shell::mode(h.state()), Mode::Bible);
    assert_eq!(scriptcraft_ui_egui::bible_ui::selected_sheet(h.state()), Some(&EntityRef::character("c-rose")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_bible_links_list_what_the_bible_sourced_to_this_scene() {
    let dir = scratch("links");
    let (mut h, _) = project_window(&dir);
    apply(&mut h, |b| b.create_character(Character::new("c-rose", "Rose")));
    apply(&mut h, |b| b.create_character(Character::new("c-marc", "Marc")));
    let rose = EntityRef::character("c-rose");
    let (first, second) = (scene_ref(&h, 0), scene_ref(&h, 1));
    let mut eyes = Fact::new("f-eyes", rose.clone(), "Eyes", "green");
    eyes.source.scene = Some(first.clone());
    let mut hat = Fact::new("f-hat", rose.clone(), "Hat", "red");
    hat.source.scene = Some(second);
    let unsourced = Fact::new("f-age", rose.clone(), "Age", "54");
    let mut hunch = Relation::new("r-1", rose.clone(), EntityRef::character("c-marc"), "former lover");
    hunch.source.scene = Some(first);
    hunch.standing =
        Standing { status: storycraft_bible::CanonStatus::Hypothesis, provenance: storycraft_bible::Provenance::Manual, confirmed_by: None };
    for f in [eyes, hat, unsourced] {
        apply(&mut h, |b| b.create_fact(f));
    }
    apply(&mut h, |b| b.create_relation(hunch));

    h.get_by_label("Bible links");
    h.get_by_label("Rose · Eyes: green");
    h.get_by_label("Rose — former lover — Marc");
    h.get_by_label("Canon");
    h.get_by_label("Hypothesis");
    assert!(h.query_by_label("Rose · Hat: red").is_none(), "that fact comes from the second scene");
    assert!(h.query_by_label("Rose · Age: 54").is_none(), "and that one from no scene");

    goto_scene(&mut h, 1);
    h.get_by_label("Rose · Hat: red");
    assert!(h.query_by_label("Rose · Eyes: green").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_scene_without_bible_entries_says_so() {
    let dir = scratch("nolinks");
    let (mut h, _) = project_window(&dir);
    step(&mut h, 3);
    h.get_by_label("Nothing in the bible comes from this scene yet.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_project_the_synopsis_colour_and_tags_stay_and_the_rest_needs_a_project() {
    let dir = scratch("plain");
    let file = dir.join("plain.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let mut h = harness(app_in(&dir, Language::French), egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("scene.setTags", json!({"index": 0, "tags": "cuisine, été"})).unwrap();
    h.state_mut().run_log = Some(Vec::new());
    step(&mut h, 3);
    h.get_by_label("Synopsis");
    h.get_by_label("Couleur");
    h.get_by_label("été");
    h.get_by_label_contains("Le reste de la fiche de scène");
    for field in ["Objectif", "Conflit", "Enjeu", "Tournant", "Chronologie"] {
        assert!(h.query_by_label(field).is_none(), "{field} needs a project");
    }
    h.get_by_label("Créer un projet enrichi…").click();
    step(&mut h, 3);
    let log = h.state().run_log.clone().unwrap();
    assert!(log.iter().any(|(id, _)| id == "ui.createProject"), "the button runs the existing command: {log:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_cards_read_the_objective_of_each_scene() {
    let dir = scratch("cards");
    let (mut h, _) = project_window(&dir);
    type_into(&mut h, OBJECTIVE, "Stay");
    click_field(&mut h, CONFLICT);
    scriptcraft_ui_egui::scene_sheet::sync(h.state_mut());
    let paras: Vec<usize> = h.state().session.script.scenes().iter().map(|s| s.para).collect();
    assert_eq!(scriptcraft_ui_egui::scene_sheet::objective_of(h.state(), paras[0]).as_deref(), Some("Stay"));
    assert_eq!(scriptcraft_ui_egui::scene_sheet::objective_of(h.state(), paras[1]), None);
    let _ = std::fs::remove_dir_all(&dir);
}

const BAL: &str = "INT. LE JARDIN - JOUR\n\nUn jardin à la française. La Comtesse s'évente sur un banc de pierre.\n\nLA COMTESSE\nQuelle chaleur, mon cher Armand !\n\nARMAND\nMadame la Comtesse, vous êtes en avance.\n\nINT. LE SALON - JOUR\n\nJuliette apporte un plateau.\n\nJULIETTE\nMadame désire autre chose ?\n";

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_scene_sheet -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the scene sheet"]
fn renders_the_scene_sheet_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render");
    let size = egui::vec2(1536.0, 960.0);
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };

    // Without a project: the synopsis, the colour and the tags, and the way to get a project.
    let plain = dir.join("plain.fountain");
    std::fs::write(&plain, BAL).unwrap();
    let mut bare = harness(app_in(&dir, Language::French), size);
    step(&mut bare, 4);
    bare.state_mut().execute("file.open", json!({"path": plain.to_str().unwrap()})).unwrap();
    bare.state_mut()
        .execute("scene.setSummary", json!({"index": 0, "summary": "La Comtesse s’impatiente dans le jardin et accueille Armand."}))
        .unwrap();
    bare.state_mut().execute("scene.setTags", json!({"index": 0, "tags": "jardin, été"})).unwrap();
    bare.state_mut().execute("scene.setColor", json!({"index": 0, "color": "green"})).unwrap();
    shot(&mut bare, "scene-02-sans-projet.png");

    let sub = dir.join("with-project");
    std::fs::create_dir_all(&sub).unwrap();
    let (mut h, _) = project_with(&sub, Language::French, BAL, size);
    h.state_mut()
        .execute("scene.setSummary", json!({"index": 0, "summary": "La Comtesse s’impatiente dans le jardin et accueille Armand."}))
        .unwrap();
    h.state_mut().execute("scene.setTags", json!({"index": 0, "tags": "jardin, été"})).unwrap();
    h.state_mut().execute("scene.setColor", json!({"index": 0, "color": "green"})).unwrap();
    for (id, name) in [("c-comtesse", "La Comtesse"), ("c-armand", "Armand"), ("c-juliette", "Juliette")] {
        apply(&mut h, |b| b.create_character(Character::new(id, name)));
    }
    let comtesse = EntityRef::character("c-comtesse");
    let mut age = Fact::new("f-age", comtesse.clone(), "Âge", "54 ans");
    age.source.scene = Some(scene_ref(&h, 0));
    let mut ex = Relation::new("r-armand", comtesse, EntityRef::character("c-armand"), "ancien amant");
    ex.source.scene = Some(scene_ref(&h, 0));
    ex.standing =
        Standing { status: storycraft_bible::CanonStatus::Hypothesis, provenance: storycraft_bible::Provenance::Manual, confirmed_by: None };
    apply(&mut h, |b| b.create_fact(age));
    apply(&mut h, |b| b.create_relation(ex));
    let id = scene_id(&h, 0);
    h.state_mut()
        .execute(
            "scene.setSheet",
            json!({"scene": id, "objective": "Affirmer son impatience.", "conflict": "Un décalage dans les attentes.",
                   "stakes": "Préserver la maîtrise de la situation.", "turning_point": "Armand arrive en avance.", "timeline": 1,
                   "extra_characters": ["c-juliette"]}),
        )
        .unwrap();
    step(&mut h, 4);
    shot(&mut h, "scene-01-fiche.png");
    h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
    shot(&mut h, "scene-03-plan.png");
    let _ = std::fs::remove_dir_all(&dir);
}
