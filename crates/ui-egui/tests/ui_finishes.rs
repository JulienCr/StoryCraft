//! SC-011e: the spell-check language of a document, and the small fixes of issue #51.

use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_engine::Session;
use scriptcraft_engine::fountain_file::Pending;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::i18n::Language;
use serde_json::json;

const NIGHT: &str = "Title: Night\nAuthor: Jo\n\nINT. KITCHEN - NIGHT\n\nMarta pours coffee. /* check the mug */\n\nMARTA\nIs it morning?\n";
const ENGLISH: &str = "INT. KITCHEN - DAY\n\nShe checks the barometer twice and frowns at the window.\n";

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

fn english_app() -> ScriptApp {
    let mut app = ScriptApp::new(Session::new(Default::default()));
    app.prefs.appearance.language = Language::English;
    app.dialogs = false;
    app.canvas.blink = false;
    app
}

#[test]
fn the_page_underlines_in_the_language_of_the_script() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    h.state_mut().execute("file.load", json!({"name": "en.fountain", "text": ENGLISH})).unwrap();
    step(&mut h, 3);
    assert!(!h.state().canvas.underlined().is_empty(), "nothing set: the French default flags English text");
    h.state_mut().execute("spell.setLanguage", json!({"lang": "en"})).unwrap();
    step(&mut h, 3);
    assert!(h.state().canvas.underlined().is_empty(), "marked English: no underline");
    h.state_mut().execute("spell.setLanguage", json!({"lang": "default"})).unwrap();
    h.state_mut().prefs.editing.spell_lang = "en".into();
    step(&mut h, 3);
    assert!(h.state().canvas.underlined().is_empty(), "the application default now applies");
}

#[test]
fn the_document_menu_sets_the_spelling_language() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    h.state_mut().run_log = Some(Vec::new());
    for label in ["Document", "Spelling Language", "English"] {
        h.get_by_label_contains(label).click();
        step(&mut h, 3);
    }
    let log = h.state_mut().run_log.take().unwrap_or_default();
    assert_eq!(log.last(), Some(&("spell.setLanguage".to_string(), json!({"lang": "en"}))));
    assert_eq!(h.state().session.script.settings.spell_lang, "en");
}

#[test]
fn a_dialog_that_asks_does_not_also_flood_the_status_bar() {
    let dir = std::env::temp_dir().join(format!("storycraft-ui-finishes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("night.fountain");
    std::fs::write(&file, NIGHT).unwrap();
    let mut app = english_app().with_state_dir(dir.join("state"));
    app.dialogs = true;
    let mut h = harness(app);
    step(&mut h, 2);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("title.set", json!({"field": "author", "value": "Someone"})).unwrap();
    assert!(h.state_mut().execute("ui.save", json!({})).is_err());
    step(&mut h, 3);
    assert!(matches!(h.state().fountain.waiting.as_ref().map(|w| &w.pending), Some(Pending::Fallback { .. })));
    let shown = h.state().status_message().unwrap_or("");
    assert!(!shown.contains("a full rewrite would lose"), "the dialog carries the explanation, not the status bar: {shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_long_status_message_does_not_overlap_the_counts() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    let long = "not saved: no verified patch exists for the file; a full rewrite would lose a production tag, an alternate line, a revision mark and custom script settings. ".repeat(3);
    h.state_mut().set_status(long);
    step(&mut h, 3);
    let node = |starts: &str| h.root().children_recursive().find(|n| n.accesskit_node().value().is_some_and(|v| v.starts_with(starts)));
    let (words, message) = (node("0 words").expect("word count"), node("not saved").expect("the message is in the status bar"));
    assert!(message.rect().left() >= words.rect().right(), "the message must not run over the page and word counts");
    assert!(message.rect().right() <= 1280.0, "nor out of the window");
}

#[test]
fn a_new_script_clears_the_previous_opened_message() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    h.state_mut().execute("file.load", json!({"name": "en.fountain", "text": ENGLISH})).unwrap();
    assert_eq!(h.state().status_message(), Some("Opened en.fountain"));
    h.state_mut().execute("file.new", json!({})).unwrap();
    assert_eq!(h.state().status_message(), None);
}

fn click_path(h: &mut egui_kittest::Harness<'static, ScriptApp>, path: &[&str]) {
    for label in path {
        h.get_by_label_contains(label).click();
        step(h, 3);
    }
}

fn value_of(h: &egui_kittest::Harness<'static, ScriptApp>, text: &str) -> bool {
    h.root().children_recursive().any(|n| n.accesskit_node().value().is_some_and(|v| v == text))
}

#[test]
fn the_tools_menu_sets_the_application_default_language() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    assert_eq!(h.state().prefs.editing.spell_lang, "fr");
    click_path(&mut h, &["Tools", "Default Spelling Language", "English"]);
    assert_eq!(h.state().prefs.editing.spell_lang, "en");
    assert_eq!(h.state().session.app_spell_lang, "en", "the engine follows the preference");
    assert_eq!(h.state().session.script.settings.spell_lang, "", "the document is untouched");
}

#[test]
fn follow_the_default_clears_the_document_language() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    h.state_mut().execute("spell.setLanguage", json!({"lang": "en"})).unwrap();
    step(&mut h, 3);
    click_path(&mut h, &["Document", "Spelling Language", "Follow the Default"]);
    assert_eq!(h.state().session.script.settings.spell_lang, "");
}

#[test]
fn the_status_bar_word_count_agrees_in_number() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    h.state_mut().execute("file.load", json!({"name": "one.fountain", "text": "Hello"})).unwrap();
    step(&mut h, 3);
    assert!(value_of(&h, "1 word"), "one word is singular");
    h.state_mut().execute("file.load", json!({"name": "two.fountain", "text": "Hello there"})).unwrap();
    step(&mut h, 3);
    assert!(value_of(&h, "2 words"));
    h.state_mut().prefs.appearance.language = Language::French;
    h.state_mut().execute("file.load", json!({"name": "one.fountain", "text": "Bonjour"})).unwrap();
    step(&mut h, 3);
    assert!(value_of(&h, "1 mot"));
}

#[test]
fn the_top_bar_wordmark_label_is_drawn_in_the_serif_face() {
    let mut h = harness(english_app());
    step(&mut h, 3);
    let width = h
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().value().is_some_and(|v| v == "StoryCraft"))
        .map(|n| n.rect().width())
        .fold(0.0_f32, f32::max);
    let courier = 10.0 * 0.6 * 19.0;
    assert!(width > 60.0 && width < courier * 0.9, "wordmark label is {width} wide; set in Courier it would be about {courier}");
}
