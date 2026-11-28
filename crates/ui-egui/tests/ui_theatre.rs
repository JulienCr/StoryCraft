//! The theatre profile in the window: the Document menu's speech layout and the print options.

use egui_kittest::kittest::NodeT;
use scriptcraft_doc::TheatreStyle;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use serde_json::json;

type Window = egui_kittest::Harness<'static, ScriptApp>;

fn window(theatre: bool) -> Window {
    let mut app = ScriptApp::new(Session::sample());
    app.dialogs = false;
    app.canvas.blink = false;
    app.prefs.appearance.language = scriptcraft_ui_egui::i18n::Language::English;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut ScriptApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    if theatre {
        h.state_mut().execute("template.apply", json!({"template": "theatre-fr"})).unwrap();
        h.run_steps(2);
    }
    h
}

fn click(h: &mut Window, label: &str) -> bool {
    let nodes: Vec<_> = h
        .root()
        .children_recursive()
        .filter(|n| {
            n.accesskit_node()
                .label()
                .is_some_and(|l| l.as_str() == label || l.strip_prefix(label).is_some_and(|r| r.starts_with(' ') && r.contains('⏵')))
        })
        .collect();
    let Some(node) = nodes.last() else { return false };
    node.click();
    h.run_steps(3);
    true
}

#[test]
fn the_document_menu_offers_the_speech_layouts_in_a_play_only() {
    let mut film = window(false);
    assert!(click(&mut film, "Document"));
    assert!(click(&mut film, "Spelling Language"), "the submenus open");
    let labelled =
        |h: &Window, prefix: &str| h.root().children_recursive().any(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with(prefix)));
    assert!(labelled(&film, "Page Setup"), "the Document menu is open, so its items are listed");
    assert!(!labelled(&film, "Speech Layout"));

    let mut play = window(true);
    assert_eq!(play.state().session.script.settings.theatre, Some(TheatreStyle::Centered));
    assert!(click(&mut play, "Document") && click(&mut play, "Speech Layout") && click(&mut play, "Inline Name"));
    assert_eq!(play.state().session.script.settings.theatre, Some(TheatreStyle::Inline));
    assert!(play.state_mut().session.can_undo());
}

#[test]
fn the_print_window_offers_the_cast_page_and_the_actors_role_in_a_play_only() {
    let mut film = window(false);
    film.state_mut().execute("ui.print", json!({})).unwrap();
    film.run_steps(2);
    let form = film.state().production.print.clone().unwrap();
    assert!(!form.theatre && form.params().get("castPage").is_none() && form.params().get("role").is_none());

    let mut play = window(true);
    play.state_mut().execute("ui.print", json!({})).unwrap();
    play.run_steps(2);
    let mut form = play.state().production.print.clone().unwrap();
    assert!(form.theatre && form.cast_page && !form.roles.is_empty(), "{:?}", form.roles);
    assert_eq!(form.params()["castPage"], true);
    form.role = form.roles.first().cloned();
    form.title_page = false;
    let pages = play.state_mut().execute("print.pages", form.params()).unwrap();
    assert_eq!(pages["pages"][0], "cast");
    form.cast_page = false;
    let pages = play.state_mut().execute("print.pages", form.params()).unwrap();
    assert_ne!(pages["pages"][0], "cast");
    assert_eq!(form.params()["role"], json!(form.roles[0]));
}
