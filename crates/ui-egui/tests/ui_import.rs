//! The "Opened with conversion" notice (SC-017c): what a Final Draft, PDF or Word file changes or
//! leaves out is shown before it replaces the open script, and Cancel leaves the script alone.

use std::path::{Path, PathBuf};

use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const OPEN_SCRIPT: &str = "INT. LAMP ROOM - NIGHT\n\nNell lights the lamp.\n";

fn hostile() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../storycraft-corpus/fixtures/hostile-fd.fdx")
}

fn harness(app: ScriptApp) -> Window {
    egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 900.0)).build_ui_state(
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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-import-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A window with `OPEN_SCRIPT` open, in `language`.
fn window(dir: &Path, language: Language) -> Window {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = true;
    app.prefs.appearance.language = language;
    let mut h = harness(app);
    step(&mut h, 3);
    let file = dir.join("lamp.fountain");
    std::fs::write(&file, OPEN_SCRIPT).unwrap();
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    step(&mut h, 2);
    h
}

fn shows(h: &Window, needle: &str) -> bool {
    h.root().children_recursive().any(|n| {
        let a = n.accesskit_node();
        a.label().is_some_and(|l| l.contains(needle)) || a.value().is_some_and(|v| v.contains(needle))
    })
}

fn press(h: &mut Window, label: &str) {
    let (_, at) = h.state().dialog_buttons.iter().find(|(n, _)| n == label).cloned().unwrap_or_else(|| panic!("no {label} button"));
    h.query_all_by_label(label).find(|n| n.rect() == at).expect("the button is drawn").click();
    step(h, 3);
}

#[test]
fn import_of_a_hostile_fdx_shows_the_conversion_window() {
    let dir = scratch("hostile");
    let mut h = window(&dir, Language::English);
    let before = h.state().session.script.clone();
    let path_before = h.state().session.path.clone();
    h.state_mut().execute("ui.open", json!({"path": hostile().to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(h.state().import_ui.is_open(), "the notice comes first");
    assert!(shows(&h, "Opened with conversion"));
    assert!(shows(&h, "hostile-fd.fdx is not a StoryCraft file"));
    assert!(shows(&h, "of a Final Draft type StoryCraft has no element for"), "the paragraph types read as another element");
    assert!(shows(&h, "script note on no paragraph is not kept") || shows(&h, "script notes on no paragraph are not kept"), "the unanchored notes");
    assert!(shows(&h, "Saving over this file asks first, and keeps a copy of the original."));
    assert_eq!(h.state().session.script, before, "nothing is replaced before the answer");

    press(&mut h, "Cancel");
    assert!(!h.state().import_ui.is_open());
    assert_eq!((&h.state().session.script, &h.state().session.path), (&before, &path_before), "Cancel leaves the open script untouched");

    h.state_mut().execute("ui.open", json!({"path": hostile().to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    press(&mut h, "Continue");
    assert_ne!(h.state().session.script, before, "Continue opens the file as before");
    assert!(h.state().session.path.as_ref().is_some_and(|p| p.ends_with("hostile-fd.fdx")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_notice_after_dont_save_keeps_the_edits_flagged_on_cancel_and_opens_on_continue() {
    let dir = scratch("dirty");
    let mut h = window(&dir, Language::English);
    h.state_mut().execute("title.set", json!({"field": "title", "value": "Edited"})).unwrap();
    assert!(h.state().session.dirty);
    h.state_mut().execute("ui.open", json!({"path": hostile().to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Don't Save").click();
    step(&mut h, 3);
    assert!(h.state().import_ui.is_open(), "the notice follows the unsaved-changes prompt");
    press(&mut h, "Cancel");
    assert!(h.state().session.dirty, "the edits are still unsaved, so closing still asks");

    h.state_mut().execute("ui.open", json!({"path": hostile().to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Don't Save").click();
    step(&mut h, 3);
    press(&mut h, "Continue");
    assert!(h.state().session.path.as_ref().is_some_and(|p| p.ends_with("hostile-fd.fdx")), "Continue opens without asking a second time");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_edit_made_while_the_notice_is_open_is_still_asked_about() {
    let dir = scratch("edit-under-notice");
    let mut h = window(&dir, Language::English);
    h.state_mut().execute("ui.open", json!({"path": hostile().to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(h.state().import_ui.is_open() && !h.state().session.dirty);
    h.state_mut().execute("title.set", json!({"field": "title", "value": "Edited"})).unwrap();
    press(&mut h, "Continue");
    assert!(h.state().confirm_replace.is_some(), "the unsaved-changes prompt comes up");
    assert!(h.state().session.path.as_ref().is_none_or(|p| !p.ends_with("hostile-fd.fdx")), "nothing was replaced yet");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_continue_that_fails_leaves_the_unsaved_edits_flagged() {
    let dir = scratch("continue-fails");
    let mut h = window(&dir, Language::English);
    let copy = dir.join("gone.fdx");
    std::fs::copy(hostile(), &copy).unwrap();
    h.state_mut().execute("title.set", json!({"field": "title", "value": "Edited"})).unwrap();
    h.state_mut().execute("ui.open", json!({"path": copy.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Don't Save").click();
    step(&mut h, 3);
    std::fs::remove_file(&copy).unwrap();
    press(&mut h, "Continue");
    assert!(h.state().session.dirty, "the script was not replaced, so its edits are still unsaved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_the_reader_changes_nothing_in_opens_without_a_notice() {
    let dir = scratch("clean");
    let mut h = window(&dir, Language::English);
    let fdx = dir.join("lamp.fdx");
    h.state_mut().execute("file.exportFdx", json!({"path": fdx.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.open", json!({"path": fdx.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(!h.state().import_ui.is_open(), "an FDX that StoryCraft wrote reports nothing");
    assert!(h.state().session.path.as_ref().is_some_and(|p| p.ends_with("lamp.fdx")));
    h.state_mut().execute("ui.open", json!({"path": dir.join("lamp.fountain").to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(!h.state().import_ui.is_open(), "a Fountain file has its own warnings, not this notice");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pdf_import_names_what_it_read_from_and_how_to_keep_it() {
    let dir = scratch("pdf");
    let mut h = window(&dir, Language::French);
    let pdf = dir.join("lamp.pdf");
    h.state_mut().execute("file.exportPdf", json!({"path": pdf.to_str().unwrap()})).unwrap();
    let before = h.state().session.script.clone();
    h.state_mut().execute("ui.import", json!({"path": pdf.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(shows(&h, "Ouvert avec conversion"));
    assert!(shows(&h, "Enregistrez-le en .fdx ou .fountain pour le garder."), "the advice of the import status line");
    assert!(shows(&h, "Les \u{e9}l\u{e9}ments ont \u{e9}t\u{e9} reconnus"), "the PDF items, in French");
    assert_eq!(h.state().session.script, before);
    press(&mut h, "Continuer");
    assert!(h.state().session.dirty && h.state().session.path.is_none(), "an import starts as an unsaved script");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_dropped_on_the_window_gets_the_same_notice() {
    let dir = scratch("inbox");
    let mut h = window(&dir, Language::English);
    let before = h.state().session.script.clone();
    h.state().inbox.lock().unwrap().push(("hostile-fd.fdx".into(), std::fs::read(hostile()).unwrap()));
    step(&mut h, 3);
    assert!(h.state().import_ui.is_open(), "the host's file waits for the answer too");
    assert_eq!(h.state().session.script, before);
    press(&mut h, "Cancel");
    assert_eq!(h.state().session.script, before);
    let _ = std::fs::remove_dir_all(&dir);
}
