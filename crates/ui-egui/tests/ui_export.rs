//! The export windows and the "Opened with conversion" notice (SC-017c), driven through the headless
//! window: what the report says before anything is written, what Cancel leaves alone, the D-019
//! rules (notes in the text, canonical cast descriptions, project folder) and the three languages.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_engine::fountain_file::Pending;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::{ScriptApp, export_ui};
use serde_json::json;
use storycraft_bible::{CanonStatus, Character};

type Window = egui_kittest::Harness<'static, ScriptApp>;

/// Two boneyards, a page break and one note in the text: what a Final Draft export cannot hold.
const BONEYARDS: &str = "Title: Night\n\n/* cut this */\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee [[check the mug]]. /* and this */\n\n===\n\nMARTA\nIs it morning?\n";

const PLAY: &str = "INT. SALON - NUIT\n\nLA COMTESSE\nQuelle chaleur ce soir.\n\nARMAND\nMadame.\n";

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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-export-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(dir: &Path, language: Language) -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = true;
    app.canvas.blink = false;
    app.prefs.appearance.language = language;
    app
}

/// A window over `text` opened from `name` in `dir`.
fn window_on(dir: &Path, name: &str, text: &str, language: Language) -> Window {
    window_sized(dir, name, text, language, egui::vec2(1280.0, 900.0))
}

fn window_sized(dir: &Path, name: &str, text: &str, language: Language, size: egui::Vec2) -> Window {
    let file = dir.join(name);
    std::fs::write(&file, text).unwrap();
    let mut h = harness(app_in(dir, language), size);
    step(&mut h, 3);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h
}

fn shows(h: &Window, needle: &str) -> bool {
    h.root().children_recursive().any(|n| {
        let a = n.accesskit_node();
        a.label().is_some_and(|l| l.contains(needle)) || a.value().is_some_and(|v| v.contains(needle))
    })
}

fn buttons(h: &Window) -> Vec<String> {
    h.state().dialog_buttons.iter().map(|(n, _)| n.clone()).collect()
}

fn press(h: &mut Window, label: &str) {
    let (_, at) = h.state().dialog_buttons.iter().find(|(n, _)| n == label).cloned().unwrap_or_else(|| panic!("no {label} button: {:?}", buttons(h)));
    h.query_all_by_label(label).find(|n| n.rect() == at).expect("the button is drawn").click();
    step(h, 3);
}

fn ticked(h: &Window, label: &str) -> bool {
    h.get_by_label_contains(label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

/// Open the window of `command` for `target` and let it draw.
fn open_export(h: &mut Window, command: &str, target: &Path) {
    h.state_mut().execute(command, json!({"path": target.to_str().unwrap()})).unwrap();
    step(h, 3);
}

#[test]
fn export_fdx_window_shows_the_boneyard_line_before_writing() {
    let dir = scratch("fdx-boneyards");
    let mut h = window_on(&dir, "night.fountain", BONEYARDS, Language::English);
    let out = dir.join("night.fdx");
    open_export(&mut h, "ui.exportFdx", &out);
    assert!(shows(&h, "2 comments between /* and */ are not in the file"), "the window names the loss before anything is written");
    assert!(shows(&h, "Lost: not in the file"));
    assert!(shows(&h, "Format: US Letter, film script"));
    assert!(!out.exists(), "nothing is written while the window is open");
    assert!(buttons(&h).contains(&"Export".to_string()) && buttons(&h).contains(&"Cancel".to_string()), "{:?}", buttons(&h));
    press(&mut h, "Export");
    assert!(out.exists(), "Export writes the file the report described");
    assert!(!h.state().export_ui.is_open());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cancel_in_the_export_window_writes_nothing() {
    let dir = scratch("cancel");
    let mut h = window_on(&dir, "night.fountain", BONEYARDS, Language::English);
    for (command, name) in [("ui.exportFdx", "a.fdx"), ("ui.exportPdf", "a.pdf"), ("ui.exportFountain", "a.fountain")] {
        let target = dir.join(name);
        std::fs::write(&target, "KEEP ME").unwrap();
        open_export(&mut h, command, &target);
        assert!(h.state().export_ui.is_open(), "{command}");
        press(&mut h, "Cancel");
        assert!(!h.state().export_ui.is_open(), "{command}: the window closes");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "KEEP ME", "{command}: Cancel leaves the file at the target alone");
    }
    let target = dir.join("escape.fdx");
    std::fs::write(&target, "KEEP ME").unwrap();
    open_export(&mut h, "ui.exportFdx", &target);
    h.key_press(egui::Key::Escape);
    step(&mut h, 3);
    assert!(!h.state().export_ui.is_open(), "Escape cancels");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "KEEP ME");
    assert!(
        std::fs::read_dir(dir.join("state")).map_or(true, |d| d.flatten().all(|e| !e.file_name().to_string_lossy().contains("pristine"))),
        "no copy was made either"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_fdx_window_carries_the_text_notes_by_default_and_counts_them() {
    let dir = scratch("fdx-notes");
    let mut h = window_on(&dir, "night.fountain", BONEYARDS, Language::English);
    let out = dir.join("with.fdx");
    open_export(&mut h, "ui.exportFdx", &out);
    assert!(shows(&h, "Carry the notes in the text ([[ ]]) as script notes: 1"), "the window shows the note count");
    assert!(ticked(&h, "Carry the notes in the text"), "checked by default (D-019 d)");
    assert!(shows(&h, "1 note in the text ([[ ]]) goes into the file"));
    press(&mut h, "Export");
    assert!(std::fs::read_to_string(&out).unwrap().contains("check the mug"));

    let off = dir.join("without.fdx");
    open_export(&mut h, "ui.exportFdx", &off);
    h.get_by_label_contains("Carry the notes in the text").click();
    step(&mut h, 3);
    assert!(!ticked(&h, "Carry the notes in the text"));
    assert!(shows(&h, "1 note in the text ([[ ]]) is left out of the file at your request"), "the report follows the checkbox");
    press(&mut h, "Export");
    let written = std::fs::read_to_string(&off).unwrap();
    assert!(!written.contains("check the mug") && written.contains("Marta pours coffee"), "the note is out, the script is not");

    let fountain = dir.join("night-out.fountain");
    open_export(&mut h, "ui.exportFountain", &fountain);
    assert!(!shows(&h, "Carry the notes"), "Fountain always keeps them: no checkbox");
    assert!(shows(&h, "1 note in the text ([[ ]]) goes into the file"));
    press(&mut h, "Export");
    assert!(std::fs::read_to_string(&fountain).unwrap().contains("[[check the mug]]"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn status_line_leads_with_the_lost_count() {
    let dir = scratch("status");
    let mut h = window_on(&dir, "night.fountain", BONEYARDS, Language::English);
    open_export(&mut h, "ui.exportFdx", &dir.join("night.fdx"));
    press(&mut h, "Export");
    let status = h.state().status_message().unwrap().to_string();
    assert!(status.starts_with("Left out of the export: 3; "), "{status}");
    assert!(status.contains("Saved"), "{status}");

    let mut fr = window_on(&dir, "nuit.fountain", BONEYARDS, Language::French);
    open_export(&mut fr, "ui.exportFdx", &dir.join("nuit.fdx"));
    press(&mut fr, "Exporter");
    let status = fr.state().status_message().unwrap().to_string();
    assert!(status.starts_with("Laiss\u{e9} hors de l\u{2019}export\u{202f}: 3\u{202f}; "), "{status}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project over `text` with a bible of two characters, one canonical and one a hypothesis.
fn play_project(dir: &Path, language: Language) -> Window {
    play_project_sized(dir, language, egui::vec2(1280.0, 900.0))
}

fn play_project_sized(dir: &Path, language: Language, size: egui::Vec2) -> Window {
    let mut h = window_sized(dir, "play.fountain", PLAY, language, size);
    h.state_mut().execute("template.apply", json!({"template": "theatre-fr"})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": dir.join("Play.storycraft").to_str().unwrap()})).unwrap();
    for (id, name, status, text) in [
        ("c-comtesse", "La Comtesse", CanonStatus::Canonical, "Une femme du monde."),
        ("c-armand", "Armand", CanonStatus::Hypothesis, "Peut-etre son neveu."),
    ] {
        let mut c = Character::new(id, name);
        c.description = text.into();
        c.standing.status = status;
        let patches = h.state_mut().session.bible().unwrap().unwrap().create_character(c).unwrap();
        h.state_mut().execute("bible.apply", json!({"patches": patches})).unwrap();
    }
    h.state_mut().set_status("");
    h
}

#[test]
fn export_pdf_window_offers_cast_descriptions_and_a4_for_a_play() {
    let dir = scratch("pdf-play");
    let mut h = play_project(&dir, Language::English);
    let out = dir.join("play.pdf");
    open_export(&mut h, "ui.exportPdf", &out);
    assert!(shows(&h, "Format: A4, French theatre, speech layout: Centred Name"), "paper and profile");
    assert!(shows(&h, "Include the cast page") && shows(&h, "Highlight a role"), "the theatre options");
    assert!(shows(&h, "Also print the bible descriptions that are not canonical"));
    assert!(!ticked(&h, "Also print the bible descriptions"), "canonical only by default (D-019 e)");
    assert!(shows(&h, "1 bible description printed on the cast page"));
    assert!(shows(&h, "1 description left off the cast page: not canonical"), "the report counts the ones left out");
    assert!(shows(&h, "ARMAND (Hypothesis)"));
    h.get_by_label_contains("Also print the bible descriptions").click();
    step(&mut h, 3);
    assert!(shows(&h, "2 bible descriptions printed on the cast page"));
    assert!(shows(&h, "1 description printed although not canonical"));
    assert!(!shows(&h, "left off the cast page"));
    h.get_by_label_contains("Also print the bible descriptions").click();
    step(&mut h, 3);
    press(&mut h, "Export");
    let canon_only = std::fs::read(&out).unwrap();
    assert!(canon_only.starts_with(b"%PDF"));

    let film = scratch("pdf-film");
    let mut f = window_on(&film, "night.fountain", BONEYARDS, Language::English);
    open_export(&mut f, "ui.exportPdf", &film.join("night.pdf"));
    assert!(shows(&f, "Format: US Letter, film script"));
    assert!(
        !shows(&f, "Include the cast page") && !shows(&f, "Highlight a role") && !shows(&f, "Also print the bible"),
        "a film script has no cast page options"
    );
    assert!(shows(&f, "Include the title page") && shows(&f, "All pages"));
    let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&film));
}

const PRIVATE: &str = "SENTINEL-PRIVATE-NOTE-9c1d";
const PUBLIC: &str = "SENTINEL-PUBLIC-NOTE-9c1d";
const SHEET: &str = "SENTINEL-SCENE-SHEET-9c1d";
const GOALS: &str = "SENTINEL-BIBLE-GOALS-9c1d";

fn rich_project(dir: &Path, language: Language) -> Window {
    let mut h = play_project(dir, language);
    let mut c = Character::new("c-sol", "Sol");
    c.goals = GOALS.into();
    let patches = h.state_mut().session.bible().unwrap().unwrap().create_character(c).unwrap();
    h.state_mut().execute("bible.apply", json!({"patches": patches})).unwrap();
    for (text, private) in [(PRIVATE, true), ("SENTINEL-PRIVATE-NOTE-9c1d again", true), (PUBLIC, false)] {
        h.state_mut().execute("annotation.create", json!({"anchor": {"kind": "document"}, "text": text, "private": private})).unwrap();
    }
    let scene = h.state().session.script.scenes()[0].para;
    let block = h.state().session.script.paras[scene].id.unwrap().to_string();
    h.state_mut().execute("scene.setSheet", json!({"scene": block, "objective": SHEET})).unwrap();
    // The Inspector shows the sheet on purpose: the sentinels are looked for in the window alone.
    (h.state_mut().inspector, h.state_mut().navigator) = (false, false);
    step(&mut h, 2);
    h
}

#[test]
fn private_note_count_is_listed_but_its_text_is_not() {
    let dir = scratch("private");
    let mut h = rich_project(&dir, Language::English);
    for command in ["ui.exportFountain", "ui.exportFdx", "ui.exportPdf"] {
        open_export(&mut h, command, &dir.join(format!("out-{}", command.len())).with_extension(command["ui.export".len()..].to_lowercase()));
        assert!(shows(&h, "Not included: bible 3, project notes 3 (2 private)"), "{command}: the counts, in the window");
        assert!(shows(&h, "script versions"), "{command}: the versions stay in the project too");
        for sentinel in [PRIVATE, PUBLIC, SHEET, GOALS] {
            assert!(!shows(&h, sentinel), "{command}: {sentinel} must not be rendered");
        }
        press(&mut h, "Cancel");
    }
    let mut fr = rich_project(&scratch("private-fr"), Language::French);
    open_export(&mut fr, "ui.exportFdx", &std::env::temp_dir().join("never-written-017c.fdx"));
    assert!(shows(&fr, "Non inclus\u{202f}: bible 3, notes du projet 3 (dont 2 priv\u{e9}es)"), "the French line");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_project_folder_button_exists_in_a_project_only_and_opens_the_project_folder() {
    let dir = scratch("folder");
    let mut plain = window_on(&dir, "night.fountain", BONEYARDS, Language::English);
    open_export(&mut plain, "ui.exportFdx", &dir.join("a.fdx"));
    assert!(!buttons(&plain).iter().any(|b| b.contains("project folder")), "{:?}", buttons(&plain));
    press(&mut plain, "Cancel");

    let project_dir = scratch("folder-project");
    let mut h = play_project(&project_dir, Language::English);
    let opened = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    let seen = opened.clone();
    h.state_mut().export_ui.set_opener(move |p| {
        seen.lock().unwrap().push(p.to_path_buf());
        Ok(())
    });
    open_export(&mut h, "ui.exportPdf", &project_dir.join("a.pdf"));
    assert_eq!(buttons(&h), ["Export", "Show the project folder", "Cancel"], "in this order");
    press(&mut h, "Show the project folder");
    assert_eq!(*opened.lock().unwrap(), vec![project_dir.join("Play.storycraft")]);
    assert!(h.state().export_ui.is_open(), "the window stays up");
    assert_eq!(h.state().status_message(), Some("Opened the project folder"));

    let mut fr = play_project(&scratch("folder-fr"), Language::French);
    fr.state_mut().export_ui.set_opener(|_| Err("no file manager".into()));
    open_export(&mut fr, "ui.exportPdf", &std::env::temp_dir().join("never-017c.pdf"));
    press(&mut fr, "Afficher le dossier du projet");
    assert!(fr.state().status_message().unwrap().contains("no file manager"));
    let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&project_dir));
}

#[test]
fn every_export_window_button_is_reachable_from_the_keyboard() {
    let dir = scratch("keyboard");
    let mut h = play_project(&dir, Language::English);
    h.state_mut().export_ui.set_opener(|_| Ok(()));
    let out = dir.join("kb.fdx");
    open_export(&mut h, "ui.exportFdx", &out);
    let names = buttons(&h);
    for label in ["Export", "Show the project folder", "Cancel"] {
        assert!(names.contains(&label.to_string()), "{label} is registered for agents: {names:?}");
        let (_, at) = h.state().dialog_buttons.iter().find(|(n, _)| n == label).cloned().unwrap();
        assert!(h.query_all_by_label(label).any(|n| n.rect() == at), "{label} is a node a screen reader can focus");
    }
    let (_, at) = h.state().dialog_buttons.iter().find(|(n, _)| n == "Export").cloned().unwrap();
    h.query_all_by_label("Export").find(|n| n.rect() == at).unwrap().focus();
    step(&mut h, 2);
    h.key_press(egui::Key::Enter);
    step(&mut h, 3);
    assert!(out.exists(), "Enter on the focused Export button writes the file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_picker_starts_in_the_project_exports_folder() {
    let dir = scratch("picker");
    let mut plain = window_on(&dir, "night.fountain", BONEYARDS, Language::English);
    assert_eq!(export_ui::default_target(plain.state(), "pdf"), (None, "night.pdf".to_string()));
    plain.state_mut().execute("title.set", json!({"field": "title", "value": "Night: part 1"})).unwrap();

    let project_dir = scratch("picker-project");
    let mut h = play_project(&project_dir, Language::English);
    h.state_mut().execute("title.set", json!({"field": "title", "value": "La Soiree: acte 1"})).unwrap();
    let (folder, name) = export_ui::default_target(h.state(), "fdx");
    assert_eq!(folder, Some(project_dir.join("Play.storycraft").join("exports")));
    assert_eq!(name, "La Soiree- acte 1.fdx", "the title, without what a file name cannot hold");
    let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&project_dir));
}

#[test]
fn the_report_follows_an_edit_made_while_the_window_is_open() {
    let dir = scratch("stale");
    let mut h = window_on(&dir, "night.fountain", BONEYARDS, Language::English);
    open_export(&mut h, "ui.exportPdf", &dir.join("night.pdf"));
    assert!(shows(&h, "2 pages printed"), "the first report counts the pages");
    let last = h.state().session.script.paras.last().unwrap().clone();
    h.state_mut().session.script.paras.extend(std::iter::repeat_n(last, 200));
    h.state_mut().session.invalidate();
    step(&mut h, 3);
    assert!(!shows(&h, "2 pages printed"), "the report describes the script being exported");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_picker_never_creates_the_exports_folder_and_the_file_manager_gets_an_absolute_path() {
    let root = scratch("cancelled");
    let exports = root.join("exports");
    assert_eq!(export_ui::picker_start(&exports), Some(root.as_path()), "falls back to the project root");
    assert!(!exports.exists(), "a cancelled export leaves nothing behind");
    std::fs::create_dir_all(&exports).unwrap();
    assert_eq!(export_ui::picker_start(&exports), Some(exports.as_path()));
    let abs = export_ui::absolute(Path::new("-rf/proj"));
    assert!(abs.is_absolute() && abs.ends_with("-rf/proj"), "{abs:?}");
    assert_eq!(export_ui::absolute(&root), root);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_export_windows_speak_the_three_languages() {
    let dir = scratch("languages");
    for (language, title, option, report) in [
        (
            Language::English,
            "Export Final Draft (FDX)",
            "Carry the notes in the text ([[ ]]) as script notes: 1",
            "2 comments between /* and */ are not in the file",
        ),
        (
            Language::French,
            "Exporter en Final Draft (FDX)",
            "Garder les notes dans le texte ([[ ]]) comme notes de sc\u{e9}nario\u{202f}: 1",
            "2 commentaires entre /* et */ ne sont pas dans le fichier",
        ),
        (
            Language::Russian,
            "\u{42d}\u{43a}\u{441}\u{43f}\u{43e}\u{440}\u{442} \u{432} Final Draft (FDX)",
            "\u{41f}\u{435}\u{440}\u{435}\u{434}\u{430}\u{442}\u{44c} \u{437}\u{430}\u{43c}\u{435}\u{442}\u{43a}\u{438} \u{432} \u{442}\u{435}\u{43a}\u{441}\u{442}\u{435} ([[ ]]) \u{43a}\u{430}\u{43a} \u{437}\u{430}\u{43c}\u{435}\u{442}\u{43a}\u{438} \u{441}\u{446}\u{435}\u{43d}\u{430}\u{440}\u{438}\u{44f}: 1",
            "\u{41a}\u{43e}\u{43c}\u{43c}\u{435}\u{43d}\u{442}\u{430}\u{440}\u{438}\u{438} \u{43c}\u{435}\u{436}\u{434}\u{443} /* \u{438} */ \u{43d}\u{435} \u{43f}\u{43e}\u{43f}\u{430}\u{43b}\u{438} \u{432} \u{444}\u{430}\u{439}\u{43b}: 2",
        ),
    ] {
        let mut h = window_on(&dir, "night.fountain", BONEYARDS, language);
        open_export(&mut h, "ui.exportFdx", &dir.join("out.fdx"));
        assert!(shows(&h, title), "{language:?}: {title}");
        assert!(shows(&h, option), "{language:?}: {option}");
        assert!(shows(&h, report), "{language:?}: {report}");
        if language != Language::English {
            assert!(!shows(&h, "are not in the file") && !shows(&h, "Lost:"), "{language:?}: no English left in the report");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_overwrite_guard_dialog_is_translated_in_the_three_languages() {
    let dir = scratch("guard");
    let hostile = Path::new(env!("CARGO_MANIFEST_DIR")).join("../storycraft-corpus/fixtures/hostile-fd.fdx");
    for (language, intro, bullet, save) in [
        (Language::English, "holds data that a StoryCraft save does not keep:", "of a Final Draft type StoryCraft has no element for", "Save anyway"),
        (
            Language::French,
            "contient des donn\u{e9}es qu\u{2019}un enregistrement StoryCraft ne garde pas",
            "d\u{2019}un type Final Draft sans \u{e9}quivalent dans StoryCraft",
            "Enregistrer quand m\u{ea}me",
        ),
        (
            Language::Russian,
            "\u{441}\u{43e}\u{434}\u{435}\u{440}\u{436}\u{438}\u{442} \u{434}\u{430}\u{43d}\u{43d}\u{44b}\u{435}, \u{43a}\u{43e}\u{442}\u{43e}\u{440}\u{44b}\u{435} \u{441}\u{43e}\u{445}\u{440}\u{430}\u{43d}\u{435}\u{43d}\u{438}\u{435} StoryCraft \u{43d}\u{435} \u{441}\u{43e}\u{445}\u{440}\u{430}\u{43d}\u{44f}\u{435}\u{442}",
            "\u{442}\u{438}\u{43f}\u{430} Final Draft",
            "Save anyway",
        ),
    ] {
        let file = dir.join(format!("hostile-{}.fdx", language.code()));
        std::fs::copy(&hostile, &file).unwrap();
        let mut h = harness(app_in(&dir, language), egui::vec2(1280.0, 900.0));
        step(&mut h, 3);
        h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
        h.state_mut().execute("title.set", json!({"field": "title", "value": "Edited"})).unwrap();
        assert!(h.state_mut().execute("file.save", json!({})).is_err());
        step(&mut h, 3);
        assert!(matches!(h.state().fountain.waiting.as_ref().map(|w| &w.pending), Some(Pending::ImportLoss { .. })), "{language:?}");
        assert!(shows(&h, intro), "{language:?}: the intro");
        assert!(shows(&h, bullet), "{language:?}: the bullets are translated by kind");
        if language != Language::English {
            assert!(!shows(&h, "holds data") && !shows(&h, "Final Draft type StoryCraft has no"), "{language:?}: no English left");
        }
        assert!(buttons(&h).contains(&save.to_string()), "{language:?}: {:?}", buttons(&h));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn exports_are_written_at_once_when_the_window_has_no_dialogs() {
    let dir = scratch("headless");
    let mut app = app_in(&dir, Language::English);
    app.dialogs = false;
    let file = dir.join("night.fountain");
    std::fs::write(&file, BONEYARDS).unwrap();
    let mut h = harness(app, egui::vec2(1280.0, 900.0));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    let out = dir.join("agent.fdx");
    h.state_mut().execute("ui.exportFdx", json!({"path": out.to_str().unwrap()})).unwrap();
    assert!(out.exists(), "an agent that asks for a path gets the file: the window is for people");
    assert!(!h.state().export_ui.is_open());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two production tags, so that the FDX window has an Extension block to show.
fn tag_the_first_words(h: &mut Window) {
    let para = h.state().session.script.paras.iter().position(|p| p.text.len() > 12 && p.element == scriptcraft_doc::Element::Action).unwrap_or(1);
    for (category, from, to) in [("Props", 0, 4), ("Wardrobe", 5, 9)] {
        let _ = h
            .state_mut()
            .execute("tag.add", json!({"category": category, "anchor": {"para": para, "off": from}, "focus": {"para": para, "off": to}}));
    }
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_export -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the export windows"]
fn renders_the_export_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let hostile = Path::new(env!("CARGO_MANIFEST_DIR")).join("../storycraft-corpus/fixtures/hostile-fd.fdx");
    let boneyards =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../storycraft-corpus/fixtures/boneyard-notes.fountain")).unwrap();
    let theatre = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../storycraft-corpus/fixtures/theatre-fr.fountain")).unwrap();
    for (size, tag) in [(egui::vec2(1366.0, 768.0), "1366x768"), (egui::vec2(1280.0, 720.0), "1280x720")] {
        for (dark, theme) in [(false, "clair"), (true, "sombre")] {
            let shot = |h: &mut Window, name: &str| {
                if dark {
                    h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
                } else {
                    h.state_mut().execute("ui.theme.light", json!({})).unwrap();
                }
                h.state_mut().set_status("");
                step(h, 4);
                h.render().expect("render").save(out.join(format!("{name}-{theme}-{tag}.png"))).expect("save");
            };
            let dir = scratch(&format!("shots-{tag}-{theme}"));
            let on = |text: &str, name: &str| window_sized(&dir, name, text, Language::French, size);
            let mut h = on(&boneyards, "boneyard-notes.fountain");
            open_export(&mut h, "ui.exportFountain", &dir.join("boneyard-notes-export.fountain"));
            shot(&mut h, "01-export-fountain");

            let mut h = on(&theatre, "theatre-fr.fountain");
            h.state_mut().execute("template.apply", json!({"template": "theatre-fr"})).unwrap();
            tag_the_first_words(&mut h);
            open_export(&mut h, "ui.exportFdx", &dir.join("theatre-fr.fdx"));
            shot(&mut h, "02-export-fdx-theatre");

            let mut h = play_project_sized(&dir, Language::French, size);
            open_export(&mut h, "ui.exportPdf", &dir.join("piece.pdf"));
            shot(&mut h, "03-export-pdf-theatre");

            let mut h = window_sized(
                &dir,
                "lampe.fountain",
                "INT. LAMPISTERIE - NUIT

Nell allume la lampe.
",
                Language::French,
                size,
            );
            h.state_mut().execute("ui.open", json!({"path": hostile.to_str().unwrap()})).unwrap();
            shot(&mut h, "04-ouvert-avec-conversion");

            h.state_mut().execute("ui.open", json!({"path": hostile.to_str().unwrap()})).unwrap();
            step(&mut h, 2);
            press(&mut h, "Continuer");
            h.state_mut().execute("title.set", json!({"field": "title", "value": "Modifie"})).unwrap();
            let _ = h.state_mut().execute("file.save", json!({}));
            shot(&mut h, "05-garde-fou-ecrasement");
        }
    }
}
