//! Restoring the project database from `backups/db/` through the window (issue #170): the File menu entry,
//! the list, the confirmation, and the offer made by the dialog of a project whose database cannot be opened.

use std::path::{Path, PathBuf};

use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_engine::fountain_file::Pending;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use serde_json::json;
use storycraft_project::BackupPolicy;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str =
    "INT. CUISINE - JOUR\n\nRose entre. La rose se fane sur la table.\n\nROSE\nIl fait chaud.\n\nINT. SALON - JOUR\n\nMarc s'assoit.\n";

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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-restore-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn window(dir: &Path, language: Language, size: egui::Vec2) -> Window {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = true;
    app.canvas.blink = false;
    app.prefs.appearance.language = language;
    let mut h = harness(app, size);
    step(&mut h, 4);
    h
}

fn note(h: &mut Window, text: &str) {
    h.state_mut().execute("annotation.create", json!({"anchor": {"kind": "document"}, "text": text})).unwrap();
    h.state_mut().execute("file.save", json!({})).unwrap();
    step(h, 2);
}

fn notes(h: &Window) -> Vec<String> {
    let mut v: Vec<String> = h.state().session.annotations().unwrap().unwrap().into_iter().map(|n| n.note.text).collect();
    v.sort();
    v
}

/// A project holding the note "Premiere", with a daily copy of that state, then a second note "Seconde".
fn project_with_a_backup(dir: &Path, language: Language, size: egui::Vec2) -> (Window, PathBuf) {
    let mut h = window(dir, language, size);
    let file = dir.join("rose.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let root = dir.join("Rose.storycraft");
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    note(&mut h, "Premiere");
    let link = h.state().session.project.clone().unwrap();
    link.with_project(|p| p.snapshot_database(&BackupPolicy::default(), 86_400_000 * 20_000)).unwrap().unwrap();
    note(&mut h, "Seconde");
    (h, root)
}

fn buttons(h: &Window) -> Vec<String> {
    h.state().dialog_buttons.iter().map(|(n, _)| n.clone()).collect()
}

#[test]
fn the_file_menu_lists_the_backups_and_restoring_brings_the_notes_back() {
    let dir = scratch("menu");
    let (mut h, root) = project_with_a_backup(&dir, Language::English, egui::vec2(1280.0, 800.0));
    assert_eq!(notes(&h), ["Premiere", "Seconde"]);
    let text_before = std::fs::read(root.join("scripts/rose.fountain")).unwrap();

    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Restore a Project Backup");
    h.get_by_label_contains("The script text is not changed;");
    h.get_by_label_contains("A restore is not an undo step");
    assert_eq!(buttons(&h), ["Cancel", "Restore"]);
    h.get_by_label_contains("Daily copy");
    assert!(h.get_by_label("Restore").accesskit_node().is_disabled(), "nothing is picked yet");

    h.get_by_label_contains("Daily copy").click();
    step(&mut h, 2);
    h.get_by_label("Restore").click();
    step(&mut h, 4);

    assert_eq!(notes(&h), ["Premiere"], "the notes of the backup are back");
    assert_eq!(std::fs::read(root.join("scripts/rose.fountain")).unwrap(), text_before, "the text is not written");
    assert!(buttons(&h).is_empty(), "the window is closed");
    h.get_by_label_contains("Project restored from the backup of");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cancel_closes_the_window_and_changes_nothing() {
    let dir = scratch("cancel");
    let (mut h, _) = project_with_a_backup(&dir, Language::English, egui::vec2(1280.0, 800.0));
    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label_contains("Daily copy").click();
    step(&mut h, 2);
    h.get_by_label("Cancel").click();
    step(&mut h, 3);
    assert!(buttons(&h).is_empty());
    assert_eq!(notes(&h), ["Premiere", "Seconde"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unsaved_changes_block_the_restore_and_say_why() {
    let dir = scratch("dirty");
    let (mut h, _) = project_with_a_backup(&dir, Language::English, egui::vec2(1280.0, 800.0));
    h.state_mut().execute("text.insert", json!({"text": "x"})).unwrap();
    assert!(h.state().session.dirty);
    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label_contains("Daily copy").click();
    step(&mut h, 2);
    h.get_by_label_contains("Save the project first");
    assert!(h.get_by_label("Restore").accesskit_node().is_disabled());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_menu_entry_needs_an_enriched_project() {
    let dir = scratch("entry");
    let entry = |h: &Window| scriptcraft_ui_egui::palette::commands(h.state()).into_iter().find(|c| c.1 == "ui.restoreBackup").map(|c| (c.0, c.3));
    let mut h = window(&dir, Language::English, egui::vec2(1280.0, 800.0));
    assert_eq!(entry(&h), Some(("File › Restore a Project Backup…".to_string(), false)), "greyed without a project");
    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    assert!(buttons(&h).is_empty(), "no project, no window");
    let (mut h, _) = project_with_a_backup(&scratch("entry-open"), Language::English, egui::vec2(1280.0, 800.0));
    assert_eq!(entry(&h).map(|e| e.1), Some(true));
    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Cancel", "Restore"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_database_is_offered_the_restore_and_the_project_comes_back() {
    let dir = scratch("corrupt");
    let (mut h, root) = project_with_a_backup(&dir, Language::English, egui::vec2(1280.0, 800.0));
    h.state_mut().execute("project.close", json!({})).unwrap();
    std::fs::write(root.join("storycraft.sqlite"), vec![0x5a_u8; 8192]).unwrap();

    assert!(h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).is_err());
    step(&mut h, 3);
    assert!(matches!(h.state().fountain.waiting.as_ref().map(|w| &w.pending), Some(Pending::ProjectCorrupt { .. })));
    h.get_by_label("The project database cannot be opened");
    h.get_by_label_contains("is damaged or missing. The script text is intact.");
    assert_eq!(buttons(&h), ["Restore a backup…", "Cancel"]);

    h.get_by_label("Restore a backup…").click();
    step(&mut h, 3);
    h.get_by_label("Restore a Project Backup");
    h.query_all_by_label_contains("Daily copy").next().expect("the newest copy").click();
    step(&mut h, 2);
    h.get_by_label("Restore").click();
    step(&mut h, 4);

    assert_eq!(h.state().session.project_root().as_deref(), Some(root.as_path()));
    assert_eq!(notes(&h), ["Premiere", "Seconde"], "the daily copy taken when the project was closed holds both notes");
    assert!(buttons(&h).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_project_is_restored_from_the_dialog_while_another_project_is_open() {
    let dir = scratch("other-open");
    let (mut damaged, root) = project_with_a_backup(&dir.join("b"), Language::English, egui::vec2(1280.0, 800.0));
    damaged.state_mut().execute("project.close", json!({})).unwrap();
    std::fs::write(root.join("storycraft.sqlite"), vec![0x5a_u8; 8192]).unwrap();
    drop(damaged);

    let mut h = window(&dir.join("a"), Language::English, egui::vec2(1280.0, 800.0));
    let file = dir.join("a").join("autre.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let other = dir.join("a").join("Autre.storycraft");
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": other.to_str().unwrap()})).unwrap();
    assert_eq!(h.state().session.project_root().as_deref(), Some(other.as_path()));

    assert!(h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).is_err());
    step(&mut h, 3);
    h.get_by_label("Restore a backup…").click();
    step(&mut h, 3);
    h.query_all_by_label_contains("Daily copy").next().expect("the newest copy").click();
    step(&mut h, 2);
    h.get_by_label("Restore").click();
    step(&mut h, 4);

    assert_eq!(h.state().session.project_root().as_deref(), Some(root.as_path()), "B is open, A was closed");
    assert_eq!(notes(&h), ["Premiere", "Seconde"]);
    assert!(buttons(&h).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_script_that_changed_since_the_backup_is_said_in_the_status_line() {
    let dir = scratch("changed");
    let (mut h, _) = project_with_a_backup(&dir, Language::French, egui::vec2(1280.0, 800.0));
    h.state_mut().execute("text.insert", json!({"text": "x"})).unwrap();
    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label_contains("Copie quotidienne").click();
    step(&mut h, 2);
    h.get_by_label("Restaurer").click();
    step(&mut h, 4);
    h.get_by_label_contains("Projet restauré à partir de la sauvegarde du");
    h.get_by_label_contains("Le texte du script a changé depuis la sauvegarde");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_database_without_backups_only_says_so() {
    let dir = scratch("nobackup");
    let mut h = window(&dir, Language::English, egui::vec2(1280.0, 800.0));
    let file = dir.join("rose.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let root = dir.join("Rose.storycraft");
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    h.state_mut().execute("project.close", json!({"discardAutosave": true})).unwrap();
    for entry in std::fs::read_dir(root.join("backups/db")).unwrap().flatten() {
        std::fs::remove_file(entry.path()).unwrap();
    }
    std::fs::write(root.join("storycraft.sqlite"), vec![0x5a_u8; 8192]).unwrap();
    assert!(h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).is_err());
    step(&mut h, 3);
    h.get_by_label("No backup of the project database was found.");
    assert_eq!(buttons(&h), ["OK"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_labels_are_in_french() {
    let dir = scratch("fr");
    let (mut h, _) = project_with_a_backup(&dir, Language::French, egui::vec2(1280.0, 720.0));
    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Restaurer une sauvegarde du projet");
    h.get_by_label("Le texte du script n’est pas modifié\u{202f}; la bible, les notes, les fiches et l’historique reviennent à l’état de la sauvegarde. Une copie de l’état actuel est gardée.");
    h.get_by_label_contains("Copie quotidienne");
    assert_eq!(buttons(&h), ["Annuler", "Restaurer"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_restore -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the restore window and of the offer made for a damaged database"]
fn renders_the_restore_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let both = |h: &mut Window, name: &str, size: Option<&str>| {
        for (dark, theme) in [(false, "clair"), (true, "sombre")] {
            h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
            h.state_mut().set_status("");
            step(h, 4);
            let suffix = size.map_or(String::new(), |s| format!("-{s}"));
            h.render().expect("render").save(out.join(format!("{name}-{theme}{suffix}.png"))).expect("save");
        }
        h.state_mut().execute("ui.theme.light", json!({})).unwrap();
    };
    let day = 86_400_000_i64;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let build = |name: &str, size: egui::Vec2| {
        let dir = scratch(name);
        let (mut h, root) = project_with_a_backup(&dir, Language::French, size);
        let link = h.state().session.project.clone().unwrap();
        for back in [3, 2] {
            link.with_project(|p| p.snapshot_database(&BackupPolicy::default(), now - back * day)).unwrap();
            note(&mut h, &format!("Note du jour -{back}"));
        }
        (h, root)
    };

    let (mut h, _) = build("shots-window", egui::vec2(1536.0, 960.0));
    h.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut h, 3);
    h.query_all_by_label_contains("Copie quotidienne").nth(1).expect("a copy").click();
    step(&mut h, 3);
    both(&mut h, "restauration-fenetre", None);

    let (mut small, _) = build("shots-small", egui::vec2(1280.0, 720.0));
    small.state_mut().execute("ui.restoreBackup", json!({})).unwrap();
    step(&mut small, 3);
    both(&mut small, "restauration-fenetre", Some("1280x720"));

    let (mut h, root) = build("shots-corrupt", egui::vec2(1536.0, 960.0));
    h.state_mut().execute("project.close", json!({})).unwrap();
    std::fs::write(root.join("storycraft.sqlite"), vec![0x5a_u8; 8192]).unwrap();
    assert!(h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).is_err());
    step(&mut h, 3);
    both(&mut h, "base-illisible", None);
}
