//! The offer to turn `##` sections into scene headings (D-020): a banner at open, the Navigator line and the
//! menu command, one undo step, and nothing that runs without a click.

use std::path::{Path, PathBuf};

use egui_kittest::kittest::Queryable;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const PLAY: &str =
    "# ACTE I.\n\n## SCÈNE I.\n\nARNOLPHE\nEh bien, nous voici.\n\n## SCÈNE II.\n\nAGNÈS\nMe voici.\n\n# ACTE II.\n\n## SCÈNE I.\n\nUn salon.\n";
const FILM: &str = "INT. KITCHEN - NIGHT\n\nMarta pours coffee.\n\nEXT. STREET - DAY\n\nRain falls.\n";
const BANNER: &str = "This text marks its scenes with ## sections";
const NAVIGATOR_BUTTON: &str = "Turn the ## sections into scenes";

fn step(h: &mut Window, n: usize) {
    for _ in 0..n {
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&mut raw);
        *h.input_mut() = raw;
        h.step();
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-sections-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn window(dir: &Path, language: Language) -> Window {
    let mut app = ScriptApp::new(Session::new(Default::default())).with_state_dir(dir.join("state"));
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = language;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 720.0)).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    step(&mut h, 4);
    h
}

fn open(h: &mut Window, dir: &Path, name: &str, text: &str) {
    let file = dir.join(name);
    std::fs::write(&file, text).unwrap();
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    step(h, 4);
}

fn banner_shown(h: &Window) -> bool {
    h.query_by_label_contains(BANNER).is_some()
}

#[test]
fn the_banner_appears_at_open_and_never_converts_by_itself() {
    let dir = scratch("banner");
    let mut h = window(&dir, Language::English);
    assert!(!banner_shown(&h), "a blank script has nothing to offer");
    open(&mut h, &dir, "play.fountain", PLAY);
    assert!(banner_shown(&h));
    assert!(h.query_by_label_contains("3 sections ##").is_some(), "the count of sections");
    step(&mut h, 10);
    assert_eq!(h.state().session.script.scenes().len(), 0, "waiting does not convert");
    assert!(!h.state().session.dirty);
    open(&mut h, &dir, "film.fountain", FILM);
    assert!(!banner_shown(&h), "a script that has scenes is not offered the conversion");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_banner_speaks_french_in_the_french_window() {
    let dir = scratch("french");
    let mut h = window(&dir, Language::French);
    open(&mut h, &dir, "play.fountain", PLAY);
    assert!(h.query_by_label_contains("Ce texte marque ses scènes avec des sections ##").is_some());
    assert!(h.query_by_label("Transformer").is_some() && h.query_by_label("Pas maintenant").is_some());
    h.get_by_label("Transformer").click();
    step(&mut h, 3);
    assert_eq!(h.state().status_message(), Some("3 scènes créées. Ctrl+Z pour annuler."));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn transform_creates_the_scenes_in_one_undo_step_and_the_banner_goes() {
    let dir = scratch("transform");
    let mut h = window(&dir, Language::English);
    open(&mut h, &dir, "play.fountain", PLAY);
    h.get_by_label("Transform").click();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scenes().len(), 3);
    assert_eq!(h.state().status_message(), Some("3 scenes created. Ctrl+Z to undo."));
    assert!(!banner_shown(&h), "nothing left to offer");
    assert!(h.query_by_label_contains("SCÈNE II.").is_some(), "the Navigator lists the new scenes");
    // One undo gives the sections back, and the offer with them.
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scenes().len(), 0);
    assert!(banner_shown(&h));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn not_now_hides_the_banner_until_another_document_is_opened() {
    let dir = scratch("dismiss");
    let mut h = window(&dir, Language::English);
    open(&mut h, &dir, "play.fountain", PLAY);
    h.get_by_label("Not now").click();
    step(&mut h, 3);
    assert!(!banner_shown(&h));
    assert_eq!(h.state().session.script.scenes().len(), 0, "\"not now\" changes nothing");
    assert!(!h.state().session.dirty);
    step(&mut h, 10);
    assert!(!banner_shown(&h), "it stays hidden");
    open(&mut h, &dir, "play.fountain", PLAY);
    assert!(banner_shown(&h), "a document opened again is offered again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_navigator_and_the_inspector_offer_the_conversion_instead_of_asking_for_a_scene_heading() {
    let dir = scratch("navigator");
    let mut h = window(&dir, Language::English);
    open(&mut h, &dir, "play.fountain", PLAY);
    // Both panels (Navigator, Inspector Scene tab) carry the line and the button.
    assert_eq!(h.get_all_by_label_contains("The ## sections are not counted as scenes.").count(), 2);
    assert!(h.query_by_label_contains("Start a paragraph with INT. or EXT.").is_none(), "the hint no longer contradicts the acts listed");
    assert_eq!(h.get_all_by_label(NAVIGATOR_BUTTON).count(), 2);
    h.get_all_by_label(NAVIGATOR_BUTTON).last().unwrap().click();
    step(&mut h, 3);
    assert_eq!(h.state().session.script.scenes().len(), 3);
    assert!(h.query_by_label(NAVIGATOR_BUTTON).is_none());
    // A play with acts only keeps the plain hint in both.
    open(&mut h, &dir, "acts.fountain", "# ACTE I.\n\nUn salon.\n");
    assert_eq!(h.get_all_by_label_contains("Start a paragraph with INT. or EXT.").count(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_sections -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the offer"]
fn renders_the_sections_offer_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    for dark in [false, true] {
        let name = |what: &str| out.join(format!("sections-{what}-{}-1280x720.png", if dark { "sombre" } else { "clair" }));
        let dir = scratch(if dark { "shots-dark" } else { "shots-light" });
        let mut h = window(&dir, Language::French);
        h.state_mut().execute(if dark { "ui.theme.dark" } else { "ui.theme.light" }, json!({})).unwrap();
        open(&mut h, &dir, "play.fountain", PLAY);
        let shot = |h: &mut Window, what: &str| {
            h.state_mut().set_status("");
            step(h, 4);
            h.render().expect("render").save(name(what)).expect("save");
        };
        shot(&mut h, "banniere");
        h.get_by_label("Pas maintenant").click();
        h.state_mut().execute("ui.mode", json!({"mode": "plan"})).unwrap();
        step(&mut h, 4);
        shot(&mut h, "plan-vide");
        h.state_mut().execute("structure.sectionsToScenes", json!({})).unwrap();
        step(&mut h, 4);
        shot(&mut h, "plan-apres");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_menu_command_is_only_enabled_where_it_applies() {
    let dir = scratch("menu");
    let mut h = window(&dir, Language::English);
    let registry = h.state().session.registry.clone();
    let spec = registry.get("structure.sectionsToScenes").unwrap();
    assert!(spec.human_only);
    open(&mut h, &dir, "film.fountain", FILM);
    assert!((spec.enabled)(&h.state().session).is_some());
    open(&mut h, &dir, "play.fountain", PLAY);
    assert!((spec.enabled)(&h.state().session).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
