//! The lossless Fountain dialogs through the window (ADR-002 sections 7 and 8).

use std::path::PathBuf;

use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_engine::fountain_file::Pending;
use scriptcraft_ui_egui::{ScriptApp, fountain_dialogs, persist};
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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-fountain-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn buttons(h: &egui_kittest::Harness<'static, ScriptApp>) -> Vec<String> {
    h.state().dialog_buttons.iter().map(|(n, _)| n.clone()).collect()
}

fn press(h: &mut egui_kittest::Harness<'static, ScriptApp>, label: &str) {
    let (_, at) = h.state().dialog_buttons.iter().find(|(n, _)| n == label).cloned().unwrap_or_else(|| panic!("no {label} button"));
    h.query_all_by_label(label).find(|n| n.rect() == at).expect("the button is drawn").click();
    step(h, 3);
}

fn app_in(dir: &std::path::Path) -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = true;
    app.prefs.appearance.language = scriptcraft_ui_egui::i18n::Language::English;
    app
}

#[test]
fn a_lossy_save_asks_first_and_keeps_the_original_outside_the_rotation() {
    let dir = scratch("fallback");
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("title.set", json!({"field": "author", "value": "Someone"})).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    step(&mut h, 3);
    assert!(matches!(h.state().fountain.waiting.as_ref().map(|w| &w.pending), Some(Pending::Fallback { .. })));
    assert_eq!(buttons(&h), ["Save anyway", "Cancel"], "the dialog is on screen");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), NIGHT, "nothing is written before the answer");

    fountain_dialogs::answer(h.state_mut(), 0);
    assert!(!h.state().session.dirty);
    assert!(!std::fs::read_to_string(&file).unwrap().contains("check the mug"));
    let state = dir.join("state");
    let kept = std::fs::read(state.join("pristine").read_dir().unwrap().next().unwrap().unwrap().path().join("original.fountain")).unwrap();
    assert_eq!(kept, NIGHT.as_bytes());

    // Many more saves: the original is still there, and no rotating copy was made of the file.
    for i in 0..7 {
        let s = &mut h.state_mut().session;
        let last = s.script.paras.len() - 1;
        s.sel = scriptcraft_engine::Selection::caret(scriptcraft_doc::Pos::new(last, s.script.paras[last].text.len()));
        h.state_mut().execute("text.insert", json!({"text": format!(" {i}")})).unwrap();
        h.state_mut().execute("ui.save", json!({})).unwrap();
    }
    assert_eq!(state.join("pristine").read_dir().unwrap().count(), 1);
    assert!(!state.join(persist::BACKUPS).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cancel_writes_nothing() {
    let dir = scratch("cancel");
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("title.set", json!({"field": "author", "value": "Someone"})).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    h.state_mut().fountain.waiting = None;
    step(&mut h, 2);
    assert!(h.state().session.dirty);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), NIGHT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_is_not_utf8_asks_for_its_encoding() {
    let dir = scratch("encoding");
    let file = dir.join("cafe.fountain");
    std::fs::write(&file, b"INT. CAFE - DAY\n\nLe caf\xE9.\n").unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    assert!(h.state_mut().execute("ui.openRecent", json!({"path": file.to_str().unwrap()})).is_err());
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Latin-1 (ISO 8859-1)", "Windows-1252", "Cancel"], "UTF-8 with replacement characters is not offered");
    assert!(h.state().session.script.paras.iter().all(|p| !p.text.contains("caf")), "nothing was opened");
    fountain_dialogs::answer(h.state_mut(), 0);
    assert!(h.state().session.script.paras.iter().any(|p| p.text.contains("caf\u{e9}")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_changed_on_disk_can_be_reloaded() {
    let dir = scratch("external");
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    let theirs = format!("{NIGHT}\nTHEIRS\nExtra line.\n");
    std::fs::write(&file, &theirs).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "mine"})).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["Reload from disk", "Overwrite, keeping their version", "Cancel"]);
    fountain_dialogs::answer(h.state_mut(), 0);
    assert!(!h.state().session.dirty);
    assert!(h.state().session.script.paras.iter().any(|p| p.text.contains("Extra line")));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_reload_keeps_the_unsaved_edits_marked_unsaved() {
    let dir = scratch("reload-fails");
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    std::fs::write(&file, b"INT. CAFE - DAY\n\nLe caf\xE9.\n").unwrap();
    h.state_mut().execute("text.insert", json!({"text": "mine"})).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    step(&mut h, 3);
    fountain_dialogs::answer(h.state_mut(), 0);
    assert!(h.state().session.dirty, "the reload failed: the edits were not replaced, so they are still unsaved");
    assert!(h.state().session.script.paras.iter().any(|p| p.text.contains("MINE")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_shows_its_report_before_writing() {
    let dir = scratch("export");
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().session.script.paras[1].page_lock = vec!["2".into()];
    let out = dir.join("export.fountain");
    h.state_mut().execute("ui.exportFountain", json!({"path": out.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(buttons(&h).contains(&"Export".to_string()), "{:?}", buttons(&h));
    assert!(!out.exists(), "the report comes first");
    press(&mut h, "Export");
    assert!(out.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unclosed_comment_warning_is_shown_on_open() {
    let dir = scratch("warn");
    let file = dir.join("a.fountain");
    std::fs::write(&file, "INT. A - DAY\n\nOne.\n\nTwo /* oops\n\nThree.\n").unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert_eq!(buttons(&h), ["OK"]);
    assert!(h.state().fountain.warnings.as_ref().unwrap()[0].contains("line 5"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn exporting_over_the_open_file_names_where_the_original_goes_and_guards_external_changes() {
    let dir = scratch("export-over");
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.exportFountain", json!({"path": file.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(shows(&h, "A copy of what it holds is kept in"), "the window says where the original goes");
    std::fs::write(&file, "changed elsewhere\n").unwrap();
    press(&mut h, "Export");
    assert!(matches!(h.state().fountain.waiting.as_ref().map(|w| &w.pending), Some(Pending::ExternalChange { .. })));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "changed elsewhere\n");
    let _ = std::fs::remove_dir_all(&dir);
}

const FOREIGN_FDX: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<FinalDraft DocumentType=\"Script\" Template=\"No\" Version=\"1\">
<Content>
<Paragraph Type=\"Cast List\"><Text>MARTA</Text></Paragraph>
</Content>
</FinalDraft>
";

#[test]
fn exporting_fdx_over_a_foreign_file_keeps_the_consent_given_in_the_dialog() {
    let dir = scratch("export-fdx-foreign");
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let target = dir.join("theirs.fdx");
    std::fs::write(&target, FOREIGN_FDX).unwrap();
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.exportFdx", json!({"path": target.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), FOREIGN_FDX, "the window comes first");
    press(&mut h, "Export");
    assert!(matches!(h.state().fountain.waiting.as_ref().map(|w| &w.pending), Some(Pending::ImportLoss { .. })));
    assert_eq!(std::fs::read_to_string(&target).unwrap(), FOREIGN_FDX, "nothing is written before the answer");

    fountain_dialogs::answer(h.state_mut(), 0);
    assert!(h.state().fountain.waiting.is_none(), "the answer settles the question");
    assert_ne!(std::fs::read_to_string(&target).unwrap(), FOREIGN_FDX);
    let pristine = dir.join("state").join("pristine");
    let kept = pristine.read_dir().unwrap().next().unwrap().unwrap().path().join("original.fountain");
    assert_eq!(std::fs::read_to_string(kept).unwrap(), FOREIGN_FDX, "the original is kept");
    let _ = std::fs::remove_dir_all(&dir);
}

fn shows(h: &egui_kittest::Harness<'static, ScriptApp>, needle: &str) -> bool {
    h.root().children_recursive().any(|n| {
        let a = n.accesskit_node();
        a.label().is_some_and(|l| l.contains(needle)) || a.value().is_some_and(|v| v.contains(needle))
    })
}

/// A play opened from `.fountain`, in `language`, with `command` (a Fountain save or export) asked.
fn play_asking(name: &str, language: scriptcraft_ui_egui::i18n::Language, command: &str) -> (egui_kittest::Harness<'static, ScriptApp>, PathBuf) {
    let dir = scratch(name);
    let file = dir.join("play.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut app = app_in(&dir);
    app.prefs.appearance.language = language;
    let mut h = harness(app);
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("template.apply", json!({"template": "theatre-fr"})).unwrap();
    let out = if command == "ui.exportFountain" { dir.join("export.fountain") } else { file };
    let _ = h.state_mut().execute(command, json!({"path": out.to_str().unwrap()}));
    step(&mut h, 3);
    (h, dir)
}

#[test]
fn the_export_dialog_lists_the_theatre_layout_as_left_out_in_the_window_language() {
    use scriptcraft_ui_egui::i18n::Language;
    let (h, dir) = play_asking("theatre-export-en", Language::English, "ui.exportFountain");
    assert!(shows(&h, "The theatre profile (A4, speech layout) is not in the file"), "the English window names the loss");
    let (h, dir_fr) = play_asking("theatre-export-fr", Language::French, "ui.exportFountain");
    assert!(shows(&h, "Le profil th\u{e9}\u{e2}tre (A4, mise en page des r\u{e9}pliques)"), "and the French one says it in French");
    assert!(!shows(&h, "The theatre profile"));
    let _ = (std::fs::remove_dir_all(dir), std::fs::remove_dir_all(dir_fr));
}

#[test]
fn a_fountain_save_asks_before_dropping_the_theatre_layout_in_the_window_language() {
    use scriptcraft_ui_egui::i18n::Language;
    let (h, dir) = play_asking("theatre-save-en", Language::English, "file.save");
    assert!(shows(&h, "a theatre layout"));
    let (h, dir_fr) = play_asking("theatre-save-fr", Language::French, "file.save");
    assert!(shows(&h, "une mise en page de th\u{e9}\u{e2}tre"));
    let _ = (std::fs::remove_dir_all(dir), std::fs::remove_dir_all(dir_fr));
}
