//! The `.storycraft` project through the window (SC-009c): create, reopen from the recent list,
//! the dialogs for an autosave, an outside edit, a busy file and the original kept after a lossy save.

use std::path::{Path, PathBuf};

use egui_kittest::kittest::Queryable;
use scriptcraft_engine::Session;
use scriptcraft_engine::fountain_file::Pending;
use scriptcraft_ui_egui::{ScriptApp, fountain_dialogs};
use serde_json::json;

const NIGHT: &str = "Title: Night\nAuthor: Jo\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee. /* check the mug */\n\nMARTA\nIs it morning?\n";

fn harness(app: ScriptApp) -> egui_kittest::Harness<'static, ScriptApp> {
    egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    )
}

fn step(h: &mut egui_kittest::Harness<'static, ScriptApp>, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn buttons(h: &egui_kittest::Harness<'static, ScriptApp>) -> Vec<String> {
    h.state().dialog_buttons.iter().map(|(n, _)| n.clone()).collect()
}

fn app_in(dir: &Path) -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = true;
    app.prefs.appearance.language = scriptcraft_ui_egui::i18n::Language::English;
    app
}

/// A window over a new project made from `night.fountain`.
fn project_window(dir: &Path) -> (egui_kittest::Harness<'static, ScriptApp>, PathBuf) {
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let root = dir.join("Night.storycraft");
    let mut h = harness(app_in(dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    (h, root)
}

fn type_end(app: &mut ScriptApp, text: &str) {
    let s = &mut app.session;
    let last = s.script.paras.len() - 1;
    s.sel = scriptcraft_engine::Selection::caret(scriptcraft_doc::Pos::new(last, s.script.paras[last].text.len()));
    app.execute("text.insert", json!({"text": text})).unwrap();
}

#[test]
fn a_project_is_created_reopened_from_the_recent_list_and_closed() {
    let dir = scratch("create");
    let (mut h, root) = project_window(&dir);
    step(&mut h, 2);
    assert!(root.join("scripts/night.fountain").is_file());
    assert_eq!(h.state().session.project_root().as_deref(), Some(root.as_path()));
    assert_eq!(h.state().prefs.files.recent.first().map(String::as_str), Some(root.to_str().unwrap()), "the recent list holds the project folder");
    assert_eq!(std::fs::read_to_string(dir.join("night.fountain")).unwrap(), NIGHT, "the original is untouched");

    h.state_mut().execute("ui.closeProject", json!({})).unwrap();
    assert!(!h.state().session.has_project());
    let recent = h.state().prefs.files.recent[0].clone();
    h.state_mut().execute("ui.openRecent", json!({"path": recent})).unwrap();
    assert_eq!(h.state().session.project_root().as_deref(), Some(root.as_path()));
    assert!(h.state().session.script.paras.iter().any(|p| p.text.contains("Marta pours coffee")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_autosave_left_by_a_crash_is_offered_and_restored_with_a_click() {
    let dir = scratch("autosave");
    let (mut h, root) = project_window(&dir);
    type_end(h.state_mut(), " UNSAVED");
    h.state_mut().execute("project.autosave", json!({})).unwrap();
    drop(h);

    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Restore them", "Discard them", "Decide later"]);
    assert!(!h.state().session.script.paras.iter().any(|p| p.text.contains("UNSAVED")), "nothing is applied before the answer");
    h.get_by_label("Restore them").click();
    step(&mut h, 3);
    assert!(h.state().session.script.paras.iter().any(|p| p.text.ends_with("UNSAVED")));
    assert!(h.state().session.dirty);
    assert!(buttons(&h).is_empty(), "the dialog is gone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_autosave_with_native_only_data_is_offered_and_says_a_fountain_file_cannot_keep_it() {
    let dir = scratch("native");
    let (mut h, root) = project_window(&dir);
    let app = h.state_mut();
    let dialogue = app.session.script.paras.iter().position(|p| p.element == scriptcraft_doc::Element::Dialogue).unwrap();
    app.session.sel = scriptcraft_engine::Selection::caret(scriptcraft_doc::Pos::new(dialogue, 0));
    app.execute("alt.add", json!({"text": "Is it still night?"})).unwrap();
    let text_on_disk = std::fs::read(root.join("scripts/night.fountain")).unwrap();
    h.state_mut().execute("project.autosave", json!({})).unwrap();
    drop(h);

    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert_eq!(std::fs::read(root.join("scripts/night.fountain")).unwrap(), text_on_disk);
    assert_eq!(buttons(&h), ["Restore them", "Discard them", "Decide later"]);
    h.get_by_label_contains("1 alternate line, which a .fountain file cannot keep");
    h.get_by_label("Restore them").click();
    step(&mut h, 3);
    assert!(h.state().session.script.paras.iter().any(|p| p.alternates.iter().any(|a| a.text == "Is it still night?")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deciding_later_keeps_the_autosave_and_never_overwrites_it() {
    let dir = scratch("later");
    let (mut h, root) = project_window(&dir);
    type_end(h.state_mut(), " UNSAVED");
    h.state_mut().execute("project.autosave", json!({})).unwrap();
    drop(h);

    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Decide later").click();
    step(&mut h, 3);
    type_end(h.state_mut(), " NEWER");
    let r = h.state_mut().execute("project.autosave", json!({})).unwrap();
    assert_eq!(r["written"], false, "the crashed work is still the only autosave");
    assert!(h.state().session.project.as_ref().unwrap().autosave_offer().is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_script_changed_outside_asks_before_the_project_opens() {
    let dir = scratch("outside");
    let (mut h, root) = project_window(&dir);
    h.state_mut().execute("ui.closeProject", json!({})).unwrap();
    let script = root.join("scripts/night.fountain");
    std::fs::write(&script, NIGHT.replace("Is it morning?", "Is it late?")).unwrap();

    assert!(h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).is_err());
    step(&mut h, 3);
    assert!(matches!(h.state().fountain.waiting.as_ref().map(|w| &w.pending), Some(Pending::ProjectExternal { .. })));
    assert_eq!(buttons(&h), ["Open the file as it is", "Cancel"]);
    assert!(h.query_all_by_label_contains("A copy of the version the project last saved is kept in").count() >= 1);
    assert!(!h.state().session.has_project(), "nothing opened before the answer");

    fountain_dialogs::answer(h.state_mut(), 0);
    step(&mut h, 3);
    assert!(h.state().session.has_project());
    assert!(h.state().session.script.paras.iter().any(|p| p.text == "Is it late?"));
    assert!(buttons(&h).contains(&"OK".to_string()), "the warning names what happened to the ids");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_busy_script_asks_to_try_again() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = scratch("busy");
    let (mut h, root) = project_window(&dir);
    type_end(h.state_mut(), " BUSY");
    let script = root.join("scripts/night.fountain");
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&script).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Try again", "Cancel"]);
    drop(held);
    fountain_dialogs::answer(h.state_mut(), 0);
    assert!(!h.state().session.dirty);
    assert!(std::fs::read_to_string(&script).unwrap().contains("BUSY"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn keeping_the_file_on_disk_after_a_diverged_save_reloads_it_and_lets_the_next_save_through() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = scratch("diverged");
    let (mut h, root) = project_window(&dir);
    type_end(h.state_mut(), " OURS");
    let script = root.join("scripts/night.fountain");
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&script).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    drop(held);
    std::fs::write(&script, "Written by someone else.\n").unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Keep the file on disk", "Restore the text of the interrupted save", "Cancel"]);
    h.get_by_label("Keep the file on disk").click();
    step(&mut h, 3);
    assert!(buttons(&h).is_empty(), "the dialog is gone: the choice took effect");
    assert_eq!(h.state().session.script.paras[0].text, "Written by someone else.");
    assert!(!h.state().session.dirty);
    assert!(h.state().status_message().unwrap_or("").contains("backups"), "{:?}", h.state().status_message());

    type_end(h.state_mut(), " Then us.");
    h.state_mut().execute("ui.save", json!({})).unwrap();
    assert!(std::fs::read_to_string(&script).unwrap().contains("Then us."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn the_diverged_dialog_offers_to_restore_the_text_of_the_interrupted_save() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = scratch("diverged-restore");
    let (mut h, root) = project_window(&dir);
    type_end(h.state_mut(), " OURS");
    let script = root.join("scripts/night.fountain");
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&script).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    drop(held);
    std::fs::write(&script, "Written by someone else.\n").unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Keep the file on disk", "Restore the text of the interrupted save", "Cancel"]);
    h.get_by_label("Restore the text of the interrupted save").click();
    step(&mut h, 3);
    assert!(buttons(&h).is_empty(), "the dialog is gone: the choice took effect");
    assert!(std::fs::read_to_string(&script).unwrap().contains("OURS"));
    assert!(!h.state().session.dirty);
    let status = h.state().status_message().unwrap_or("").to_string();
    assert!(status.contains("backups") && status.contains("Restored"), "{status:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_diverged_open_offers_only_to_keep_the_file_on_disk() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = scratch("diverged-open");
    let (mut h, root) = project_window(&dir);
    type_end(h.state_mut(), " OURS");
    let script = root.join("scripts/night.fountain");
    let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&script).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    drop(held);
    h.state_mut().session.dirty = false;
    h.state_mut().execute("ui.closeProject", json!({})).unwrap();
    std::fs::write(
        &script,
        "Written by someone else.
",
    )
    .unwrap();

    assert!(h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).is_err());
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Keep the file on disk", "Cancel"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn after_a_lossy_save_the_original_copy_stays_until_the_author_deletes_it() {
    let dir = scratch("pristine");
    let (mut h, root) = project_window(&dir);
    h.state_mut().execute("title.set", json!({"field": "author", "value": "Someone"})).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    fountain_dialogs::answer(h.state_mut(), 0);
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Keep it", "Delete it"]);
    let kept = h.state().session.project.as_ref().unwrap().pristine().unwrap();
    assert!(kept.starts_with(root.join("backups/pristine")) && kept.is_file());
    h.get_by_label("Delete it").click();
    step(&mut h, 3);
    assert!(!kept.exists());
    assert!(buttons(&h).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn collaboration_is_refused_while_a_project_is_open() {
    let dir = scratch("collab");
    let (mut h, _) = project_window(&dir);
    assert!(h.state_mut().execute("collab.host", json!({})).is_err());
    assert!(h.state().status_message().unwrap_or("").contains("project"), "{:?}", h.state().status_message());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_fdx_answer_of_the_native_data_dialog_works_inside_a_project() {
    let dir = scratch("fdx");
    let (mut h, root) = project_window(&dir);
    let fdx = dir.join("copy.fdx");
    assert!(h.state_mut().execute("file.saveAs", json!({"path": fdx.to_str().unwrap()})).is_err(), "a project never saves as elsewhere");
    fountain_dialogs::save_fdx_copy(h.state_mut(), fdx.to_str().unwrap()).unwrap();
    assert!(std::fs::read_to_string(&fdx).unwrap().contains("FinalDraft"), "the copy is an FDX");
    assert_eq!(h.state().session.project_root().as_deref(), Some(root.as_path()), "the project stays open");
    let _ = std::fs::remove_dir_all(&dir);
}
