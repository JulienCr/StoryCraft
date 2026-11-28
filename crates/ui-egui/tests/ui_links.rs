//! The « Liens à vérifier » panel (SC-005b): a project whose script was edited outside StoryCraft
//! opens with the blocks that carry a link in the Inspector's Notes tab, and a click on "Same block"
//! runs the engine command.

use std::path::{Path, PathBuf};

use egui_kittest::kittest::Queryable;
use scriptcraft_doc::BlockId;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use serde_json::json;

const A1: &str = "Clara coupe des oignons sous la lumière crue du néon, sans lever les yeux.";
const A1_EDITED: &str = "Clara coupe des oignons sous la lumière crue du néon blafard, sans lever les yeux.";
const A2: &str = "Marc range les assiettes une par une, en comptant les fêlures de la faïence.";

fn script_text() -> String {
    format!("INT. CUISINE - JOUR\n\n{A1}\n\nCLARA\nTu viens ? On t'attend depuis une heure déjà.\n\nINT. SALON - JOUR\n\n{A2}\n")
}

fn harness(app: ScriptApp) -> egui_kittest::Harness<'static, ScriptApp> {
    harness_sized(app, egui::vec2(1280.0, 800.0))
}

fn harness_sized(app: ScriptApp, size: egui::Vec2) -> egui_kittest::Harness<'static, ScriptApp> {
    egui_kittest::Harness::builder().with_size(size).build_ui_state(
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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-links-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_speaking(dir: &Path, language: Language) -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = true;
    app.prefs.appearance.language = language;
    app
}

fn app_in(dir: &Path) -> ScriptApp {
    app_speaking(dir, Language::English)
}

/// A closed project over `script_text()` with a bible fact on the first scene; returns its folder and block ids.
fn project_with_a_link(dir: &Path, second_scene_too: bool) -> (PathBuf, Vec<BlockId>) {
    let file = dir.join("probe.fountain");
    std::fs::write(&file, script_text()).unwrap();
    let root = dir.join("Probe.storycraft");
    let mut h = harness(app_in(dir));
    step(&mut h, 2);
    let app = h.state_mut();
    app.execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    app.execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    let ids: Vec<BlockId> = app.session.script.paras.iter().map(|p| p.id.unwrap()).collect();
    let fact = json!({"id": "f-1", "subject": {"kind": "character", "id": "clara"}, "predicate": "eyes", "value": "green", "source": {"scene": ids[0].to_string()}});
    let mut patches = vec![json!({"table": "bible_fact", "id": "f-1", "expect": null, "value": fact})];
    if second_scene_too {
        let second = json!({"id": "f-2", "subject": {"kind": "character", "id": "marc"}, "predicate": "hair", "value": "grey", "source": {"scene": ids[4].to_string()}});
        patches.push(json!({"table": "bible_fact", "id": "f-2", "expect": null, "value": second}));
    }
    app.execute("project.applyPatches", json!({"patches": patches})).unwrap();
    app.execute("file.save", json!({})).unwrap();
    app.execute("ui.closeProject", json!({})).unwrap();
    (root, ids)
}

#[test]
fn a_block_that_carries_a_link_is_listed_and_one_click_keeps_its_old_id() {
    let dir = scratch("confirm");
    let (root, ids) = project_with_a_link(&dir, false);
    let script = root.join("scripts/probe.fountain");
    let text = std::fs::read_to_string(&script).unwrap();
    std::fs::write(&script, text.replacen(&format!("{A1}\n\n"), &format!("{A1_EDITED}\n\n{A1}\n\n"), 1)).unwrap();

    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();
    step(&mut h, 3);

    assert_eq!(h.state().status_message(), Some("1 link to check"), "the status bar counts the links");
    h.get_by_label("Links to check");
    h.get_by_label("Linked to it");
    let app = h.state();
    assert!(
        app.inspector && app.inspector_tab == scriptcraft_ui_egui::shell::INSPECTOR_NOTES,
        "the review is the Inspector's Notes tab, not a window"
    );
    assert!(
        h.query_by_label("Clara coupe des oignons sous la lumière crue du néon blafard, sans lever les yeux.").is_some(),
        "the candidate text is shown"
    );
    let before = h.state().session.script.paras[1].id;
    assert_ne!(before, Some(ids[1]), "nothing was attached silently");

    h.get_all_by_label("Same block").next().expect("a button per candidate").click();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.paras[1].id, Some(ids[1]), "the engine command ran: the paragraph has its old id back");
    assert!(h.state().session.dirty);
    assert!(h.query_by_label("Same block").is_none(), "the block is answered, its buttons are gone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unchanged_project_shows_no_review() {
    let dir = scratch("quiet");
    let (root, _) = project_with_a_link(&dir, false);
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("Links to check").is_none());
    assert_eq!(h.state().inspector_tab, 0, "the Inspector stays on the Scene tab");
    assert_ne!(h.state().status_message(), Some("1 link to check"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_blocks_without_a_link_are_only_counted() {
    let dir = scratch("others");
    let (root, _) = project_with_a_link(&dir, false);
    let script = root.join("scripts/probe.fountain");
    let text = std::fs::read_to_string(&script).unwrap();
    let edited = text
        .replacen(
            &format!(
                "{A1}

"
            ),
            &format!(
                "{A1_EDITED}

{A1}

"
            ),
            1,
        )
        .replacen(
            &format!(
                "{A2}
"
            ),
            &format!(
                "{A2} (revised)

{A2}
"
            ),
            1,
        );
    std::fs::write(&script, edited).unwrap();

    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Links to check");
    h.get_by_label("1 other block received a new identifier");
    assert_eq!(h.get_all_by_label("Same block").count(), 2, "only the block with a link is listed, with its two candidates");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_link_orphaned_by_a_delete_in_the_session_shows_up_when_the_save_lands() {
    let dir = scratch("session-delete");
    let (root, _) = project_with_a_link(&dir, false);
    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("1 link without a block").is_none(), "nothing is orphaned yet");
    let s = &mut h.state_mut().session;
    let end = s.script.paras[3].text.len();
    s.sel = scriptcraft_engine::Selection { anchor: scriptcraft_doc::Pos::new(0, 0), focus: scriptcraft_doc::Pos::new(3, end) };
    h.state_mut().execute("text.delete", json!({})).unwrap();
    step(&mut h, 3);
    h.state_mut().execute("file.save", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label("1 link without a block");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_links_left_without_a_block_have_their_own_section_behind_a_button() {
    let dir = scratch("dangling");
    let (root, _) = project_with_a_link(&dir, true);
    let script = root.join("scripts/probe.fountain");
    let text = std::fs::read_to_string(&script).unwrap();
    std::fs::write(&script, text.split("INT. SALON - JOUR").next().unwrap()).unwrap();

    let mut h = harness(app_in(&dir));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("Links left without a block").is_none(), "nothing was asked: the review stays out of sight");
    h.get_by_label("1 link without a block").click();
    step(&mut h, 3);
    h.get_by_label("Links left without a block");
    h.get_by_label("Block deleted");
    h.get_by_label("Bible entry: hair: grey");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_panel_and_the_status_bar_speak_french_with_a_thin_space_before_the_colon() {
    let dir = scratch("french");
    let (root, _) = project_with_a_link(&dir, false);
    let script = root.join("scripts/probe.fountain");
    let text = std::fs::read_to_string(&script).unwrap();
    std::fs::write(&script, text.replacen(&format!("{A1}\n\n"), &format!("{A1_EDITED}\n\n{A1}\n\n"), 1)).unwrap();

    let mut h = harness(app_speaking(&dir, Language::French));
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().status_message(), Some("1 lien à vérifier"));
    h.get_by_label("Liens à vérifier");
    assert_eq!(h.get_all_by_label("Même bloc").count(), 2);
    h.get_by_label("Fiche de la bible\u{202f}: eyes: green · désigne la scène");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project whose script was edited outside, opened in a window of `size` speaking `language`.
fn window_with_a_pending_review(dir: &Path, language: Language, size: egui::Vec2) -> egui_kittest::Harness<'static, ScriptApp> {
    let (root, _) = project_with_a_link(dir, false);
    let script = root.join("scripts/probe.fountain");
    let text = std::fs::read_to_string(&script).unwrap();
    std::fs::write(&script, text.replacen(&format!("{A1}\n\n"), &format!("{A1_EDITED}\n\n{A1}\n\n"), 1)).unwrap();
    let mut h = harness_sized(app_speaking(dir, language), size);
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();
    // The status bar says "1 link to check" too, which would make the pill's label ambiguous.
    h.state_mut().set_status("");
    step(&mut h, 3);
    h
}

#[test]
fn the_pill_stays_while_the_inspector_is_collapsed_and_reopens_it_on_the_notes_tab() {
    let dir = scratch("pill");
    let mut h = window_with_a_pending_review(&dir, Language::English, egui::vec2(1280.0, 800.0));
    let notes = scriptcraft_ui_egui::shell::INSPECTOR_NOTES;
    assert!(h.state().inspector && h.state().inspector_tab == notes, "the review is on screen");
    assert!(h.query_by_label("1 link to check").is_none(), "no pill while the review itself is showing");

    h.state_mut().execute("ui.toggleInspector", json!({})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("Links to check").is_none(), "the Inspector is collapsed");
    h.get_by_label("1 link to check").click();
    step(&mut h, 3);
    assert!(h.state().inspector && h.state().inspector_tab == notes, "the pill opens the Inspector on its Notes tab");
    h.get_by_label("Links to check");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn at_720_by_480_the_switcher_the_pill_and_the_buttons_do_not_overlap() {
    let dir = scratch("narrow");
    let mut h = window_with_a_pending_review(&dir, Language::French, egui::vec2(720.0, 480.0));
    h.state_mut().inspector_tab = 0;
    step(&mut h, 3);
    let shown = ["Écriture", "Plan", "Bible", "Répétition", "1 lien à vérifier", "Navigateur", "Inspecteur", "Mode sombre"];
    let mut rects: Vec<(&str, egui::Rect)> = shown.iter().map(|l| (*l, h.get_by_label(l).rect())).collect();
    // The status bar says "Enregistré" too: only the one in the top bar counts here.
    let in_top_bar: Vec<egui::Rect> = h.query_all_by_label("Enregistré").map(|n| n.rect()).filter(|r| r.top() < 100.0).collect();
    rects.extend(in_top_bar.iter().map(|r| ("Enregistré", *r)));
    for (i, (a, ra)) in rects.iter().enumerate() {
        assert!(ra.left() >= 0.0 && ra.right() <= 720.0, "`{a}` is inside the window: {ra:?}");
        for (b, rb) in &rects[i + 1..] {
            let shared = ra.intersect(*rb);
            assert!(shared.width() <= 0.5 || shared.height() <= 0.5, "`{a}` {ra:?} overlaps `{b}` {rb:?}");
        }
    }
    assert!(in_top_bar.is_empty(), "the save-state text gives way to its dot when the room is short");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_links -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes a PNG of the Inspector with a pending review"]
fn renders_the_review_in_the_inspector() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render");
    let mut h = window_with_a_pending_review(&dir, Language::French, egui::vec2(1536.0, 960.0));
    h.get_by_label("OK").click();
    h.state_mut().set_status("");
    step(&mut h, 4);
    h.render().expect("render").save(out.join("04-liens-a-verifier.png")).expect("save");
    let _ = std::fs::remove_dir_all(&dir);

    // The narrowest window the app allows, with the pill showing.
    let dir = scratch("render-narrow");
    let mut h = window_with_a_pending_review(&dir, Language::French, egui::vec2(720.0, 480.0));
    h.get_by_label("OK").click();
    h.state_mut().inspector_tab = 0;
    h.state_mut().set_status("");
    step(&mut h, 4);
    h.render().expect("render").save(out.join("08-720x480.png")).expect("save");
    let _ = std::fs::remove_dir_all(&dir);
}
