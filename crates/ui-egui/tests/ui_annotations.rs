//! The project notes in the window (SC-015b), driven through the headless window: the margin pastilles,
//! the Navigator list beside the script notes, the repair cards of the links to check, the plain script
//! that needs a project, the notes in the assistant's context and the editor's undo step.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::Event;
use egui_kittest::kittest::{NodeT, Queryable};
use scriptcraft_doc::Pos;
use scriptcraft_engine::Session;
use scriptcraft_engine::project_file::AnnotationView;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::annotation_ui;
use scriptcraft_ui_egui::i18n::Language;
use scriptcraft_ui_egui::shell::INSPECTOR_NOTES;
use serde_json::{Value, json};
use storycraft_ai::pack::{Scope, SpanRole};
use storycraft_ai::provider::{AiProvider, AiRequest, Locality, ProviderInfo};
use storycraft_ai::sim::SimulatedProvider;

type Window = egui_kittest::Harness<'static, ScriptApp>;

const SCRIPT: &str = "INT. CUISINE - JOUR\n\nRose entre. La rose se fane sur la table.\n\nROSE\nIl fait chaud.\n\nMARC\nTu viens ?\n\nINT. SALON - JOUR\n\nMarc s'assoit.\n\nROSE\nJe reste.\n";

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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-annotations-{name}-{}", std::process::id()));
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

/// A window over a plain script, no project.
fn plain_window(dir: &Path, language: Language, size: egui::Vec2) -> Window {
    plain_window_over(dir, language, size, SCRIPT)
}

fn plain_window_over(dir: &Path, language: Language, size: egui::Vec2, script: &str) -> Window {
    let file = dir.join("rose.fountain");
    std::fs::write(&file, script).unwrap();
    let mut h = harness(app_in(dir, language), size);
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h
}

/// A window over the project `Rose.storycraft` made from `SCRIPT`.
fn project_window(dir: &Path, language: Language, size: egui::Vec2) -> Window {
    project_window_over(dir, language, size, SCRIPT)
}

fn project_window_over(dir: &Path, language: Language, size: egui::Vec2, script: &str) -> Window {
    let mut h = plain_window_over(dir, language, size, script);
    let root = dir.join("Rose.storycraft");
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h
}

fn english(name: &str) -> Window {
    project_window(&scratch(name), Language::English, egui::vec2(1280.0, 800.0))
}

fn para_of(h: &Window, text: &str) -> usize {
    h.state().session.script.paras.iter().position(|p| p.text == text).unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

fn block_id(h: &Window, para: usize) -> String {
    h.state().session.script.paras[para].id.unwrap().to_string()
}

fn on_block(h: &Window, text: &str) -> Value {
    json!({"kind": "block", "block": block_id(h, para_of(h, text))})
}

fn on_passage(h: &Window, text: &str, from: usize, to: usize) -> Value {
    json!({"kind": "selection", "block": block_id(h, para_of(h, text)), "start": from, "end": to})
}

fn on_scene(h: &Window, heading: &str) -> Value {
    let id = h.state().session.scene_id_of(para_of(h, heading)).unwrap().to_string();
    json!({"kind": "scene", "scene": id})
}

fn create(h: &mut Window, anchor: impl FnOnce(&Window) -> Value, text: &str, more: Value) -> String {
    let mut params = json!({"anchor": anchor(h), "text": text});
    for (k, v) in more.as_object().into_iter().flatten() {
        params[k] = v.clone();
    }
    let made = h.state_mut().execute("annotation.create", params).unwrap();
    step(h, 2);
    made["id"].as_str().unwrap().to_string()
}

fn notes(h: &Window) -> Vec<AnnotationView> {
    h.state().session.annotations().unwrap().unwrap()
}

fn note(h: &Window, id: &str) -> Option<AnnotationView> {
    notes(h).into_iter().find(|v| v.note.id == id)
}

fn select(h: &mut Window, text: &str, from: usize, to: usize) {
    let para = para_of(h, text);
    h.state_mut().execute("select.range", json!({"anchor": {"para": para, "off": from}, "focus": {"para": para, "off": to}})).unwrap();
    step(h, 2);
}

fn click_at(h: &mut Window, at: egui::Pos2) {
    for down in [true, false] {
        h.state_mut().synthetic.push(Event::PointerMoved(at));
        h.state_mut().synthetic.push(Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: down,
            modifiers: Default::default(),
        });
        step(h, 2);
    }
}

fn notes_tab(h: &mut Window) {
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(h, 3);
}

/// The button `label` drawn just below the widget `above`: the cards of a list share their button labels.
fn click_below(h: &mut Window, above: &str, label: &str) {
    let top = h.get_by_label(above).rect().top();
    let node = h
        .get_all_by_label(label)
        .filter(|n| n.rect().top() > top)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap_or_else(|| panic!("no `{label}` below `{above}`"));
    node.click();
    step(h, 3);
}

// ---- the margin ----

#[test]
fn margin_pastille_marks_the_anchor_line() {
    let mut h = english("pastille");
    let on_line = create(&mut h, |h| on_block(h, "Il fait chaud."), "Trop sec ?", json!({}));
    let on_words = create(&mut h, |h| on_passage(h, "Je reste.", 3, 8), "Plus ferme", json!({}));
    let on_heading = create(&mut h, |h| on_scene(h, "INT. SALON - JOUR"), "Lumiere du soir", json!({}));
    let orphan = create(&mut h, |h| on_block(h, "Tu viens ?"), "Perdue", json!({}));
    let first = h.state().session.script.paras.iter().position(|p| p.text == "MARC").unwrap();
    h.state_mut().execute("select.range", json!({"anchor": {"para": first, "off": 0}, "focus": {"para": first + 1, "off": 10}})).unwrap();
    h.state_mut().execute("text.delete", json!({})).unwrap();
    step(&mut h, 3);
    assert_eq!(note(&h, &orphan).unwrap().state, scriptcraft_engine::project_file::AnchorState::Orphaned, "its block is gone");

    let layout = h.state_mut().session.layout();
    let zoom = h.state().canvas.zoom;
    let page = |i: usize| h.state().canvas.page_rects[i];
    let marks: Vec<_> = annotation_ui::pastilles(h.state()).to_vec();
    assert_eq!(marks.len(), 3, "one per note that has a place in the script, none for the orphan");
    assert!(marks.iter().all(|m| m.id != orphan));
    for (id, para, off) in
        [(&on_line, para_of(&h, "Il fait chaud."), 0), (&on_words, para_of(&h, "Je reste."), 3), (&on_heading, para_of(&h, "INT. SALON - JOUR"), 0)]
    {
        let mark = marks.iter().find(|m| &m.id == id).unwrap_or_else(|| panic!("no pastille for {id}"));
        let caret = layout.caret(Pos::new(para, off)).unwrap();
        let (top, bottom) = (page(caret.page).top() + caret.y * zoom, page(caret.page).top() + (caret.y + caret.h) * zoom);
        assert!(mark.rect.top() >= top - 0.5 && mark.rect.bottom() <= bottom + 0.5, "{id}: {:?} is not on the line {top}..{bottom}", mark.rect);
        let text_left = page(caret.page).left() + (caret.x - off as f32 * scriptcraft_geom::CHAR_W) * zoom;
        assert!(mark.rect.right() <= text_left, "{id}: the pastille is in the margin, not over the text");
    }

    let target = marks.iter().find(|m| m.id == on_words).unwrap().rect.center();
    click_at(&mut h, target);
    assert!(h.state().inspector && h.state().inspector_tab == INSPECTOR_NOTES, "a click on the pastille opens the Inspector on its Notes tab");
    h.get_by_label("Project note");
    assert_eq!(h.get_by_label("Note").accesskit_node().value().as_deref(), Some("Plus ferme"), "with the note in the editor");
}

#[test]
fn pastilles_stacked_on_one_line_stay_in_the_margin() {
    let mut h = english("pastille-stack");
    for text in ["un", "deux", "trois", "quatre"] {
        create(&mut h, |h| on_block(h, "Rose entre. La rose se fane sur la table."), text, json!({}));
    }
    step(&mut h, 3);
    let layout = h.state_mut().session.layout();
    let caret = layout.caret(Pos::new(para_of(&h, "Rose entre. La rose se fane sur la table."), 0)).unwrap();
    let text_left = h.state().canvas.page_rects[caret.page].left() + caret.x * h.state().canvas.zoom;
    let marks = annotation_ui::pastilles(h.state());
    assert_eq!(marks.len(), 4);
    assert!(marks.iter().all(|m| m.rect.right() <= text_left && m.rect.left() >= h.state().canvas.page_rects[caret.page].left()), "{marks:?}");
}

// ---- the list ----

#[test]
fn notes_tab_lists_project_and_inline_notes_in_script_order() {
    let mut h = english("list");
    let (rose, jereste) = (para_of(&h, "Rose entre. La rose se fane sur la table."), para_of(&h, "Je reste."));
    h.state_mut().execute("select.range", json!({"anchor": {"para": jereste, "off": 0}, "focus": {"para": jereste, "off": 2}})).unwrap();
    h.state_mut().execute("note.add", json!({"text": "inline-late"})).unwrap();
    h.state_mut().execute("select.range", json!({"anchor": {"para": rose, "off": 0}, "focus": {"para": rose, "off": 4}})).unwrap();
    h.state_mut().execute("note.add", json!({"text": "inline-first"})).unwrap();
    let early = create(&mut h, |h| on_block(h, "Il fait chaud."), "project-early", json!({}));
    create(&mut h, |h| on_scene(h, "INT. SALON - JOUR"), "project-scene", json!({"private": false, "category": "staging"}));
    h.state_mut().nav_tab = 2;
    step(&mut h, 3);

    let order = ["inline-first", "project-early", "project-scene", "inline-late"];
    let tops: Vec<f32> = order.iter().map(|t| h.get_by_label(t).rect().top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "script order, whatever the kind: {tops:?}");
    assert_eq!((h.get_all_by_label("text").count(), h.get_all_by_label("project").count()), (2, 2), "each card says what it is");

    h.state_mut().execute("annotation.setStatus", json!({"id": early, "status": "resolved"})).unwrap();
    step(&mut h, 2);
    h.get_by_label("Resolved notes").click();
    step(&mut h, 3);
    h.get_by_label("project-early");
    assert!(["inline-first", "project-scene", "inline-late"].iter().all(|t| h.query_by_label(t).is_none()), "only the resolved note");
    h.get_by_label("Open notes").click();
    step(&mut h, 3);
    assert!(h.query_by_label("project-early").is_none());
    assert!(["inline-first", "project-scene", "inline-late"].iter().all(|t| h.query_by_label(t).is_some()), "script notes count as open");
    let chip = h.get_all_by_label("Staging").min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap();
    chip.click();
    step(&mut h, 3);
    h.get_by_label("project-scene");
    assert!(h.query_by_label("inline-first").is_none(), "a category leaves the script notes out");
}

// ---- the repair cards ----

#[test]
fn dangling_note_card_offers_reanchor_detach_delete_and_the_card_leaves_after_the_click() {
    let mut h = english("dangling");
    let keep = create(&mut h, |h| on_block(h, "Il fait chaud."), "keep-me", json!({}));
    let moved = create(&mut h, |h| on_block(h, "Tu viens ?"), "move-me", json!({}));
    let kept_history = create(&mut h, |h| on_block(h, "Rose entre. La rose se fane sur la table."), "history-me", json!({}));
    h.state_mut().execute("annotation.edit", json!({"id": kept_history, "text": "history-me, edited"})).unwrap();
    let plain = create(&mut h, |h| on_block(h, "ROSE"), "plain-me", json!({}));
    let last = h.state().session.script.paras.iter().position(|p| p.text == "Tu viens ?").unwrap();
    let end = h.state().session.script.paras[last].text.len();
    h.state_mut().execute("select.range", json!({"anchor": {"para": 0, "off": 0}, "focus": {"para": last, "off": end}})).unwrap();
    h.state_mut().execute("text.delete", json!({})).unwrap();
    h.state_mut().execute("file.save", json!({})).unwrap();
    notes_tab(&mut h);
    h.get_by_label("Links left without a block");
    assert!(h.query_by_label_contains("The script changed outside StoryCraft").is_none(), "no outside-edit preamble over links left without a block");
    let (card, again) = ("Note: keep-me", "Note: history-me, edited");
    h.get_by_label(card);
    assert!(h.query_by_label_contains(&keep).is_none(), "the screen names a note by its words, not by its id");
    for label in ["Re-anchor on the selection", "Keep as a general note", "Delete"] {
        assert_eq!(h.get_all_by_label(label).count(), 4, "`{label}` on each of the four cards");
    }

    click_below(&mut h, card, "Keep as a general note");
    assert!(h.query_by_label(card).is_none(), "the card is gone once the note stopped dangling");
    assert_eq!(note(&h, &keep).unwrap().note.anchor.kind, storycraft_annotation::AnchorKind::Document);

    select(&mut h, "Marc s'assoit.", 7, 13);
    click_below(&mut h, "Note: move-me", "Re-anchor on the selection");
    assert!(h.query_by_label("Note: move-me").is_none());
    let v = note(&h, &moved).unwrap();
    assert_eq!((v.note.anchor.quote.as_deref(), v.state), (Some("assoit"), scriptcraft_engine::project_file::AnchorState::Resolved));

    click_below(&mut h, "Note: plain-me", "Delete");
    assert!(note(&h, &plain).is_none(), "a note without history goes at once");

    click_below(&mut h, again, "Delete");
    h.get_by_label("Delete this note and its history?");
    assert!(note(&h, &kept_history).is_some(), "asked first");
    h.get_by_label("Cancel").click();
    step(&mut h, 3);
    assert!(h.query_by_label("Delete this note and its history?").is_none() && note(&h, &kept_history).is_some());
    click_below(&mut h, again, "Delete");
    h.get_by_label("Delete").click();
    step(&mut h, 3);
    assert!(note(&h, &kept_history).is_none() && h.query_by_label(again).is_none());
    assert!(h.query_by_label("Links left without a block").is_none(), "nothing dangles any more");
}

#[test]
fn lost_passage_section_lists_a_note_whose_block_is_alive() {
    let mut h = english("lost");
    let id = create(&mut h, |h| on_passage(h, "Il fait chaud.", 8, 13), "Trop cru", json!({}));
    notes_tab(&mut h);
    assert!(h.query_by_label("Changed passages").is_none(), "the words are there: nothing to say");
    select(&mut h, "Il fait chaud.", 8, 13);
    h.state_mut().execute("text.insert", json!({"text": "torride"})).unwrap();
    step(&mut h, 3);
    assert_eq!(note(&h, &id).unwrap().state, scriptcraft_engine::project_file::AnchorState::PassageLost);
    h.get_by_label("Changed passages");
    h.get_by_label("Earlier words: “chaud”");
    assert!(h.query_by_label("Links to check").is_none(), "the block is alive, the link review has nothing to say");
    for label in ["Re-anchor on the selection", "Keep as a general note", "Delete"] {
        h.get_by_label(label);
    }
    click_below(&mut h, "Changed passages", "Keep as a general note");
    assert!(h.query_by_label("Changed passages").is_none(), "the section leaves with the note's passage");
}

#[test]
fn the_outside_edit_preamble_is_there_when_a_block_is_in_doubt() {
    let dir = scratch("pending");
    let mut h = project_window(&dir, Language::English, egui::vec2(1280.0, 800.0));
    create(&mut h, |h| on_block(h, "Rose entre. La rose se fane sur la table."), "garder la chaleur", json!({}));
    h.state_mut().execute("file.save", json!({})).unwrap();
    h.state_mut().execute("ui.closeProject", json!({})).unwrap();
    let root = dir.join("Rose.storycraft");
    let script = root.join("scripts/rose.fountain");
    let text = std::fs::read_to_string(&script).unwrap();
    let (old, new) = ("Rose entre. La rose se fane sur la table.\n\n", "Rose entre. La rose se fane sur la table de nuit.\n\n");
    let edited = text.replacen(old, &format!("{new}{old}"), 1);
    assert_ne!(text, edited);
    std::fs::write(&script, edited).unwrap();
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();
    step(&mut h, 3);
    notes_tab(&mut h);
    h.get_by_label("Links to check");
    h.get_by_label_contains("The script changed outside StoryCraft");
    h.get_by_label("Note: garder la chaleur");
    assert!(h.query_by_label("Nothing is waiting for your answer.").is_none());
}

#[test]
fn a_note_left_without_a_block_is_listed_when_the_project_is_opened_in_a_fresh_window() {
    let dir = scratch("fresh-open");
    let mut h = project_window(&dir, Language::English, egui::vec2(1280.0, 800.0));
    create(&mut h, |h| on_block(h, "Tu viens ?"), "garder la chaleur", json!({}));
    let (from, to) = (para_of(&h, "MARC"), para_of(&h, "Tu viens ?"));
    h.state_mut().execute("select.range", json!({"anchor": {"para": from, "off": 0}, "focus": {"para": to, "off": 10}})).unwrap();
    h.state_mut().execute("text.delete", json!({})).unwrap();
    h.state_mut().execute("file.save", json!({})).unwrap();
    drop(h);

    let mut fresh = harness(app_in(&dir, Language::English), egui::vec2(1280.0, 800.0));
    step(&mut fresh, 4);
    let root = dir.join("Rose.storycraft");
    fresh.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "acceptExternal": true})).unwrap();
    step(&mut fresh, 3);
    notes_tab(&mut fresh);
    fresh.get_by_label("Links left without a block");
    fresh.get_by_label("Note: garder la chaleur");
}

#[test]
fn a_new_passage_note_is_not_created_on_other_words_once_the_script_moved_under_it() {
    let mut h = english("moved-under");
    select(&mut h, "Il fait chaud.", 8, 13);
    notes_tab(&mut h);
    h.get_by_label("Add Note").click();
    step(&mut h, 3);
    type_in_the_editor(&mut h, "Trop cru");
    let para = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("select.range", json!({"anchor": {"para": para, "off": 0}, "focus": {"para": para, "off": 0}})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Alors "})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Create").click();
    step(&mut h, 3);
    assert!(notes(&h).is_empty(), "the offsets now cover other words: nothing is created");
    h.get_by_label("Create");
    assert_eq!(h.state().status_message(), Some("The passage changed since the note was started: select it again."));
}

// ---- plain .fountain ----

#[test]
fn plain_fountain_shows_the_create_project_prompt_not_a_dead_button() {
    let dir = scratch("plain");
    let mut h = plain_window(&dir, Language::French, egui::vec2(1280.0, 800.0));
    h.state_mut().run_log = Some(Vec::new());
    notes_tab(&mut h);
    assert!(h.state().session.annotations().is_none(), "no project, no project notes");
    h.get_by_label_contains("Les notes du projet (privées par défaut");
    for dead in ["Ajouter une note", "Sur la scène"] {
        assert!(h.query_by_label(dead).is_none(), "`{dead}` would do nothing without a project");
    }
    h.get_by_label("Créer un projet enrichi…").click();
    step(&mut h, 3);
    let log = h.state().run_log.clone().unwrap();
    assert!(log.iter().any(|(id, _)| id == "ui.createProject"), "the button runs the existing command: {log:?}");
}

// ---- the assistant's context ----

fn provider(seen: Arc<Mutex<Vec<(Scope, String)>>>) -> Arc<dyn AiProvider> {
    let info = ProviderInfo { provider_id: "fake".into(), model: "m1".into(), endpoint: None, locality: Locality::Local };
    Arc::new(SimulatedProvider::new(info, move |req: &AiRequest| {
        seen.lock().unwrap().extend(req.pack.spans.iter().filter(|s| s.role == SpanRole::Note).map(|s| (s.scope, s.text.clone())));
        let target = req.pack.spans.iter().find(|s| s.role == SpanRole::Target).unwrap();
        Ok(json!({"proposals": [{"kind": "rewrite", "target": target.alias, "expected_text": "chaud", "replacement": "torride", "rationale": "Plus sec.",
            "statement": "suggestion", "citations": [{"span": target.alias, "quote": "chaud"}]}]})
        .to_string())
    }))
}

/// What the assistant is sent as notes for the scene of "Il fait chaud.", sorted by text.
fn notes_sent(h: &mut Window) -> Vec<(Scope, String)> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    h.state_mut().ai.provider_override = Some(provider(seen.clone()));
    h.state_mut().execute("ai.ceiling.set", json!({"ceiling": "allowed"})).unwrap();
    let chaud = para_of(h, "Il fait chaud.");
    h.state_mut().execute("caret.set", json!({"para": chaud, "off": 0})).unwrap();
    step(h, 2);
    h.state_mut().execute("ui.ai.ask", json!({})).unwrap();
    step(h, 3);
    h.get_by_label("Tighten").click();
    step(h, 2);
    h.get_by_label("Send").click();
    for _ in 0..500 {
        step(h, 1);
        if h.state().ai.in_flight() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut got = seen.lock().unwrap().clone();
    got.sort_by(|a, b| a.1.cmp(&b.1));
    got
}

#[test]
fn private_and_ordinary_project_notes_enter_the_pack_in_the_labelled_sections() {
    let mut h = english("pack");
    let chaud = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("select.range", json!({"anchor": {"para": chaud, "off": 0}, "focus": {"para": chaud, "off": 2}})).unwrap();
    h.state_mut().execute("note.add", json!({"text": "inline: elle ment"})).unwrap();
    create(&mut h, |h| on_block(h, "Il fait chaud."), "secret de Rose", json!({}));
    create(&mut h, |h| on_scene(h, "INT. CUISINE - JOUR"), "verifier la rime", json!({"category": "editorial"}));
    create(&mut h, |h| on_block(h, "Je reste."), "autre scene", json!({"category": "editorial"}));
    assert_eq!(
        notes_sent(&mut h),
        [
            (Scope::PrivateNotes, "inline: elle ment".to_string()),
            (Scope::PrivateNotes, "secret de Rose".to_string()),
            (Scope::Notes, "verifier la rime".to_string()),
        ],
        "a private note is labelled private, an ordinary one is not, and a note of another scene stays home"
    );
}

#[test]
fn a_note_with_a_category_or_status_this_version_does_not_know_is_sent_as_private() {
    let mut h = english("pack-unknown");
    let known = create(&mut h, |h| on_block(h, "Il fait chaud."), "verifier la rime", json!({"category": "editorial", "private": false}));
    let stored = h.state().session.side_rows("annotation").unwrap().unwrap().into_iter().find(|(id, _)| *id == known).unwrap().1;
    let mut odd_category = stored.clone();
    odd_category["text"] = json!("categorie d'une version future");
    odd_category["category"] = json!("rehearsal");
    let mut odd_status = stored;
    odd_status["text"] = json!("statut d'une version future");
    odd_status["status"] = json!("parked");
    let patches: Vec<Value> = [("n-future-category", odd_category), ("n-future-status", odd_status)]
        .into_iter()
        .map(|(id, mut v)| {
            v["id"] = json!(id);
            v["private"] = json!(false);
            json!({"table": "annotation", "id": id, "expect": null, "value": v})
        })
        .collect();
    h.state_mut().execute("project.applyPatches", json!({"patches": patches})).unwrap();
    step(&mut h, 2);
    assert_eq!(notes(&h).len(), 3, "the three rows are readable");
    assert_eq!(
        notes_sent(&mut h),
        [
            (Scope::PrivateNotes, "categorie d'une version future".to_string()),
            (Scope::PrivateNotes, "statut d'une version future".to_string()),
            (Scope::Notes, "verifier la rime".to_string()),
        ],
        "a value this version cannot read is never sent as an ordinary note, even when the row says `private: false`"
    );
}

// ---- the editor ----

fn field_value(h: &Window) -> String {
    h.get_by_label("Note").accesskit_node().value().unwrap_or_default().to_string()
}

fn type_in_the_editor(h: &mut Window, text: &str) {
    h.get_by_label("Note").click();
    step(h, 2);
    h.state_mut().synthetic.push(Event::Text(text.to_string()));
    step(h, 3);
}

#[test]
fn an_edit_saved_in_the_editor_is_one_undo_step() {
    let mut h = english("undo");
    let id = create(&mut h, |h| on_block(h, "Il fait chaud."), "Trop sec", json!({}));
    annotation_ui::open(h.state_mut(), &id);
    step(&mut h, 3);
    let before = h.state().session.undo_label();
    type_in_the_editor(&mut h, ", vraiment");
    let typed = field_value(&h);
    assert!(typed.contains(", vraiment") && typed.contains("Trop sec"), "{typed:?}");
    assert_eq!(h.state().session.undo_label(), before, "typing is a draft: no step");
    assert_eq!(note(&h, &id).unwrap().note.text, "Trop sec", "and nothing stored");

    h.get_by_label("Save").click();
    step(&mut h, 3);
    let v = note(&h, &id).unwrap();
    assert_eq!((v.note.text.as_str(), v.note.revisions.len()), (typed.as_str(), 1));
    assert_eq!(h.state().session.undo_label(), Some("Edit note"));

    assert!(h.state_mut().session.undo());
    step(&mut h, 3);
    let v = note(&h, &id).unwrap();
    assert_eq!((v.note.text.as_str(), v.note.revisions.len()), ("Trop sec", 0), "one undo takes the whole edit back");
    assert_eq!(h.state().session.undo_label(), before);
    assert_eq!(h.get_by_label("Note").accesskit_node().value().as_deref(), Some("Trop sec"), "and the editor follows");
}

#[test]
fn the_editor_adds_a_note_on_the_selection_and_restores_an_earlier_version() {
    let mut h = english("editor");
    select(&mut h, "Il fait chaud.", 8, 13);
    notes_tab(&mut h);
    h.get_by_label("Add Note").click();
    step(&mut h, 3);
    h.get_by_label("New project note");
    h.get_by_label("On “chaud”");
    type_in_the_editor(&mut h, "Trop cru");
    h.get_by_label("Create").click();
    step(&mut h, 3);
    let made = notes(&h);
    assert_eq!(made.len(), 1);
    let id = made[0].note.id.clone();
    assert_eq!((made[0].note.text.as_str(), made[0].note.private, made[0].note.anchor.quote.as_deref()), ("Trop cru", true, Some("chaud")));
    h.get_by_label("Project note");

    h.get_by_label("Editorial").click();
    h.get_by_label("Private").click();
    type_in_the_editor(&mut h, " et sec");
    let typed = field_value(&h);
    assert!(typed.contains(" et sec"), "{typed:?}");
    h.get_by_label("Save").click();
    step(&mut h, 3);
    let v = note(&h, &id).unwrap();
    assert_eq!((v.note.text.as_str(), v.note.private, v.note.category.clone()), (typed.as_str(), false, storycraft_annotation::Category::Editorial));
    h.get_by_label("History");
    h.get_by_label("Trop cru");
    h.get_by_label("Restore").click();
    step(&mut h, 3);
    let v = note(&h, &id).unwrap();
    assert_eq!((v.note.text.as_str(), v.note.revisions.len()), ("Trop cru", 2), "a restore is an edit: the text it replaced is kept");
    h.get_by_label("Mark as resolved").click();
    step(&mut h, 3);
    assert_eq!(note(&h, &id).unwrap().note.status, storycraft_annotation::Status::Resolved);
}

#[test]
fn a_selection_over_two_blocks_is_refused_with_a_hint_and_a_caret_makes_a_block_note() {
    let mut h = english("hint");
    let (a, b) = (para_of(&h, "Il fait chaud."), para_of(&h, "Tu viens ?"));
    h.state_mut().execute("select.range", json!({"anchor": {"para": a, "off": 2}, "focus": {"para": b, "off": 3}})).unwrap();
    notes_tab(&mut h);
    assert!(h.get_by_label("Add Note").accesskit_node().is_disabled(), "the button waits");
    h.get_by_label_contains("The selection covers several blocks");
    h.get_by_label("On the scene").click();
    step(&mut h, 3);
    h.get_by_label_contains("On the scene “");

    h.state_mut().execute("caret.set", json!({"para": a, "off": 3})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Add Note").click();
    step(&mut h, 3);
    h.get_by_label("On the block “Il fait chaud.”");
}

#[test]
fn an_unsaved_draft_is_not_replaced_by_opening_another_note_or_starting_a_new_one() {
    let mut h = english("draft");
    let first = create(&mut h, |h| on_block(h, "Il fait chaud."), "premiere note", json!({}));
    let second = create(&mut h, |h| on_block(h, "Je reste."), "seconde note", json!({}));
    annotation_ui::open(h.state_mut(), &first);
    step(&mut h, 3);
    assert!(h.query_by_label("Save or cancel the current note").is_none(), "nothing to say yet");
    annotation_ui::open(h.state_mut(), &second);
    step(&mut h, 3);
    assert_eq!(field_value(&h), "seconde note", "a clean editor gives way to the other note");
    type_in_the_editor(&mut h, " et plus");
    let draft = field_value(&h);
    assert!(draft.contains(" et plus"));

    annotation_ui::open(h.state_mut(), &first);
    step(&mut h, 3);
    assert_eq!(field_value(&h), draft, "the draft is still there");
    h.get_by_label("Save or cancel the current note");
    h.get_by_label("Cancel").click();
    step(&mut h, 3);
    annotation_ui::open(h.state_mut(), &first);
    step(&mut h, 3);
    assert_eq!(field_value(&h), "premiere note", "once cancelled, the other note opens");

    h.get_by_label("×").click();
    step(&mut h, 3);
    select(&mut h, "Je reste.", 3, 8);
    h.get_by_label("Add Note").click();
    step(&mut h, 3);
    type_in_the_editor(&mut h, "une note neuve");
    annotation_ui::open(h.state_mut(), &first);
    h.get_by_label("Add Note").click();
    step(&mut h, 3);
    assert_eq!(field_value(&h), "une note neuve", "a new note's text is kept too");
    h.get_by_label("Save or cancel the current note");
}

#[test]
fn a_note_changed_elsewhere_keeps_the_draft_and_offers_to_reload() {
    let mut h = english("stale");
    let id = create(&mut h, |h| on_block(h, "Il fait chaud."), "texte stocke", json!({}));
    annotation_ui::open(h.state_mut(), &id);
    step(&mut h, 3);
    h.state_mut().execute("annotation.setStatus", json!({"id": id, "status": "resolved"})).unwrap();
    step(&mut h, 3);
    assert!(h.query_by_label("The note changed elsewhere").is_none(), "no draft: the editor follows the stored note without a word");
    h.get_by_label("Reopen");

    type_in_the_editor(&mut h, " et brouillon");
    let draft = field_value(&h);
    assert!(draft.contains(" et brouillon"));
    h.state_mut().execute("annotation.setStatus", json!({"id": id, "status": "open"})).unwrap();
    step(&mut h, 3);
    assert_eq!(field_value(&h), draft, "an undo or a repair elsewhere does not overwrite what was typed");
    h.get_by_label("The note changed elsewhere");
    assert_eq!(note(&h, &id).unwrap().note.text, "texte stocke");

    h.get_by_label("Reload").click();
    step(&mut h, 3);
    assert_eq!(field_value(&h), "texte stocke");
    assert!(h.query_by_label("The note changed elsewhere").is_none());
}

#[test]
fn a_note_deleted_elsewhere_keeps_the_draft_and_reload_closes_the_editor() {
    let mut h = english("stale-deleted");
    let id = create(&mut h, |h| on_block(h, "Il fait chaud."), "texte stocke", json!({}));
    annotation_ui::open(h.state_mut(), &id);
    step(&mut h, 3);
    type_in_the_editor(&mut h, " et brouillon");
    let draft = field_value(&h);
    h.state_mut().execute("annotation.delete", json!({"id": id})).unwrap();
    step(&mut h, 3);
    assert!(note(&h, &id).is_none());
    assert_eq!(field_value(&h), draft, "a delete elsewhere does not discard what was typed");
    h.get_by_label("The note changed elsewhere");

    h.get_by_label("Reload").click();
    step(&mut h, 3);
    assert!(h.query_by_label("The note changed elsewhere").is_none());
    assert!(h.query_by_label("Note").is_none(), "reloading a deleted note closes the editor");
}

#[test]
fn deleting_a_note_with_history_asks_once_when_the_editor_and_a_card_show_it() {
    let mut h = english("confirm-once");
    let id = create(&mut h, |h| on_block(h, "Tu viens ?"), "avec historique", json!({}));
    h.state_mut().execute("annotation.edit", json!({"id": id, "text": "avec historique, revu"})).unwrap();
    let from = para_of(&h, "MARC");
    let to = para_of(&h, "Tu viens ?");
    h.state_mut().execute("select.range", json!({"anchor": {"para": from, "off": 0}, "focus": {"para": to, "off": 10}})).unwrap();
    h.state_mut().execute("text.delete", json!({})).unwrap();
    h.state_mut().execute("file.save", json!({})).unwrap();
    notes_tab(&mut h);
    annotation_ui::open(h.state_mut(), &id);
    step(&mut h, 3);
    h.get_by_label("Links left without a block");
    click_below(&mut h, "Project note", "Delete");
    assert_eq!(h.get_all_by_label("Delete this note and its history?").count(), 1, "the editor asks, the banner and the card do not");
    assert!(note(&h, &id).is_some());
}

// ---- screenshots ----

const BAL: &str = "INT. LE JARDIN - JOUR

Un jardin à la française. La Comtesse s'évente sur un banc de pierre.

LA COMTESSE
Quelle chaleur, mon cher Armand !

ARMAND
Madame la Comtesse, vous êtes en avance.

INT. LE SALON - JOUR

Juliette apporte un plateau.

JULIETTE
Madame désire autre chose ?
";

/// The Bal script with one note of each kind on it, the caret on Armand's line.
fn bal_with_notes(name: &str, size: egui::Vec2) -> (Window, String) {
    let mut h = project_window_over(&scratch(name), Language::French, size, BAL);
    let passage = create(
        &mut h,
        |h| on_passage(h, "Quelle chaleur, mon cher Armand !", 7, 14),
        "Trop cru : chercher un mot plus sec que « chaleur ».",
        json!({}),
    );
    create(
        &mut h,
        |h| on_block(h, "Un jardin à la française. La Comtesse s'évente sur un banc de pierre."),
        "Montrer l’impatience de la Comtesse avant sa première réplique.",
        json!({"category": "staging"}),
    );
    create(
        &mut h,
        |h| on_scene(h, "INT. LE SALON - JOUR"),
        "Lumière du soir, fenêtre ouverte sur le jardin.",
        json!({"category": "production", "private": false}),
    );
    let general = create(
        &mut h,
        |h| on_scene(h, "INT. LE JARDIN - JOUR"),
        "Garder le ton léger jusqu’au deuxième acte.",
        json!({"category": "editorial", "private": false}),
    );
    h.state_mut().execute("annotation.detach", json!({"id": general})).unwrap();
    let line = para_of(&h, "Madame désire autre chose ?");
    h.state_mut().execute("select.range", json!({"anchor": {"para": line, "off": 0}, "focus": {"para": line, "off": 6}})).unwrap();
    h.state_mut().execute("note.add", json!({"text": "Vérifier avec la costumière."})).unwrap();
    h.state_mut()
        .execute("annotation.edit", json!({"id": passage, "text": "Trop cru : chercher un mot plus sec que « chaleur », sans perdre la fatigue."}))
        .unwrap();
    h.state_mut()
        .execute(
            "annotation.edit",
            json!({"id": passage, "text": "Trop cru : chercher un mot plus sec que « chaleur », sans perdre la fatigue du personnage."}),
        )
        .unwrap();
    let at = para_of(&h, "Quelle chaleur, mon cher Armand !");
    h.state_mut().execute("caret.set", json!({"para": at, "off": 0})).unwrap();
    step(&mut h, 4);
    (h, passage)
}

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_annotations -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the project notes"]
fn renders_the_project_notes_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    let big = egui::vec2(1536.0, 960.0);
    let laptop = egui::vec2(1366.0, 768.0);

    for (dark, name) in [(false, "01-onglet-notes-clair.png"), (true, "02-onglet-notes-sombre.png")] {
        let (mut h, _) = bal_with_notes("shot-list", big);
        h.state_mut().nav_tab = 2;
        h.state_mut().inspector_tab = INSPECTOR_NOTES;
        if dark {
            h.state_mut().execute("ui.theme.dark", json!({})).unwrap();
        }
        shot(&mut h, name);
    }

    let (mut h, passage) = bal_with_notes("shot-editor", big);
    h.state_mut().nav_tab = 2;
    annotation_ui::open(h.state_mut(), &passage);
    shot(&mut h, "03-editeur-avec-historique.png");

    let (mut h, _) = bal_with_notes("shot-margin", big);
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    shot(&mut h, "04-pastille-de-marge.png");

    let (mut h, _) = bal_with_notes("shot-repair", laptop);
    let armand = para_of(&h, "Madame la Comtesse, vous êtes en avance.");
    let cigales = create(
        &mut h,
        |h| on_block(h, "Madame la Comtesse, vous êtes en avance."),
        "Ajouter un bruit de cigales.",
        json!({"category": "staging", "private": false}),
    );
    let _ = (armand, cigales);
    let from = para_of(&h, "ARMAND");
    let to = para_of(&h, "Madame la Comtesse, vous êtes en avance.");
    let end = h.state().session.script.paras[to].text.len();
    h.state_mut().execute("select.range", json!({"anchor": {"para": from, "off": 0}, "focus": {"para": to, "off": end}})).unwrap();
    h.state_mut().execute("text.delete", json!({})).unwrap();
    let words = para_of(&h, "Quelle chaleur, mon cher Armand !");
    h.state_mut().execute("select.range", json!({"anchor": {"para": words, "off": 7}, "focus": {"para": words, "off": 14}})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "canicule"})).unwrap();
    h.state_mut().execute("file.save", json!({})).unwrap();
    let salon = para_of(&h, "Juliette apporte un plateau.");
    h.state_mut().execute("caret.set", json!({"para": salon, "off": 0})).unwrap();
    h.state_mut().nav_tab = 2;
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    step(&mut h, 4);
    shot(&mut h, "05-liens-a-verifier-et-passages-modifies-1366x768.png");

    let dir = scratch("shot-plain");
    let mut h = plain_window_over(&dir, Language::French, laptop, BAL);
    h.state_mut().inspector_tab = INSPECTOR_NOTES;
    shot(&mut h, "06-fountain-simple-sans-projet-1366x768.png");

    let (mut h, passage) = bal_with_notes("shot-draft", big);
    h.state_mut().nav_tab = 2;
    annotation_ui::open(h.state_mut(), &passage);
    step(&mut h, 3);
    type_in_the_editor(&mut h, " Voir avec le décorateur.");
    let other = notes(&h).into_iter().find(|v| v.note.id != passage).unwrap().note.id;
    annotation_ui::open(h.state_mut(), &other);
    shot(&mut h, "08-brouillon-protege.png");

    let (mut h, _) = bal_with_notes("shot-consent", big);
    let info = ProviderInfo { provider_id: "fake".into(), model: "m1".into(), endpoint: None, locality: Locality::Remote };
    let remote: Arc<dyn AiProvider> = Arc::new(SimulatedProvider::new(info, |_: &AiRequest| Ok(json!({"proposals": []}).to_string())));
    h.state_mut().ai.provider_override = Some(remote);
    h.state_mut().execute("ai.ceiling.set", json!({"ceiling": "allowed"})).unwrap();
    h.state_mut().execute("ui.ai.ask", json!({})).unwrap();
    step(&mut h, 3);
    h.get_by_label("Resserrer").click();
    step(&mut h, 2);
    h.get_by_label("Envoyer").click();
    step(&mut h, 3);
    shot(&mut h, "07-consentement-notes-privees.png");
}
