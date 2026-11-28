//! The AI assistant in the window (SC-019c), driven through the headless window with the crate's simulated
//! provider: nothing here reaches a model, a network or a paid service.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui_kittest::kittest::Queryable;
use scriptcraft_engine::Session;
use scriptcraft_ui_egui::ScriptApp;
use scriptcraft_ui_egui::ai_ui::proposals::Standing;
use scriptcraft_ui_egui::i18n::Language;
use serde_json::{Value, json};
use storycraft_ai::pack::{Scope, SpanRole};
use storycraft_ai::provider::{AiProvider, AiRequest, Locality, ProviderError, ProviderInfo};
use storycraft_ai::settings::AiCeiling;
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
    let dir = std::env::temp_dir().join(format!("storycraft-ui-ai-{name}-{}", std::process::id()));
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

/// A window over a project made from `SCRIPT`, with the assistant allowed on it.
fn project_window(dir: &Path, language: Language) -> (Window, PathBuf) {
    let file = dir.join("rose.fountain");
    std::fs::write(&file, SCRIPT).unwrap();
    let root = dir.join("Rose.storycraft");
    let mut h = harness(app_in(dir, language), egui::vec2(1280.0, 800.0));
    step(&mut h, 4);
    h.state_mut().execute("file.open", json!({"path": file.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    (h, root)
}

fn info(local: bool) -> ProviderInfo {
    ProviderInfo { provider_id: "fake".into(), model: "m1".into(), endpoint: None, locality: if local { Locality::Local } else { Locality::Remote } }
}

/// The JSON a model would answer: one rewrite per `(expected, replacement)` on the first target.
fn rewrite_answer(req: &AiRequest, variants: &[(&str, &str)]) -> String {
    let target = req.pack.spans.iter().find(|s| s.role == SpanRole::Target).expect("a target");
    let proposals: Vec<Value> = variants
        .iter()
        .map(|(from, to)| {
            json!({"kind": "rewrite", "target": target.alias, "expected_text": from, "replacement": to, "rationale": "Plus sec.", "statement": "suggestion",
                   "citations": [{"span": target.alias, "quote": from}]})
        })
        .collect();
    json!({"proposals": proposals}).to_string()
}

fn provider(local: bool, answer: impl Fn(&AiRequest) -> Result<String, ProviderError> + Send + Sync + 'static) -> Arc<SimulatedProvider> {
    Arc::new(SimulatedProvider::new(info(local), answer))
}

fn use_provider(h: &mut Window, p: &Arc<SimulatedProvider>) {
    let dynamic: Arc<dyn AiProvider> = p.clone();
    h.state_mut().ai.provider_override = Some(dynamic);
}

fn allow(h: &mut Window, ceiling: &str) {
    h.state_mut().execute("ai.ceiling.set", json!({"ceiling": ceiling})).unwrap();
    step(h, 2);
}

fn para_of(h: &Window, text: &str) -> usize {
    h.state().session.script.paras.iter().position(|p| p.text == text).unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

fn select_line(h: &mut Window, text: &str) {
    let para = para_of(h, text);
    h.state_mut().execute("caret.set", json!({"para": para, "off": 0})).unwrap();
    step(h, 2);
}

fn texts(h: &Window) -> Vec<String> {
    h.state().session.script.paras.iter().map(|p| p.text.clone()).collect()
}

/// Waits for every request in flight to come back, then lets the window settle.
fn settle(h: &mut Window) {
    for _ in 0..500 {
        step(h, 1);
        if h.state().ai.in_flight() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    step(h, 3);
}

/// Opens the request window, picks a predefined request and sends it.
fn ask(h: &mut Window, preset: &str) {
    h.state_mut().execute("ui.ai.ask", json!({})).unwrap();
    step(h, 3);
    h.get_by_label(preset).click();
    step(h, 2);
    h.get_by_label("Send").click();
    step(h, 3);
}

/// Clicks the first widget with this label: the card in the page and the AI tab can show the same button.
fn click(h: &mut Window, label: &str) {
    h.get_all_by_label(label).next().unwrap_or_else(|| panic!("no widget labelled {label:?}")).click();
    step(h, 3);
}

fn has(h: &Window, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

fn has_part(h: &Window, label: &str) -> bool {
    h.query_all_by_label_contains(label).next().is_some()
}

fn dump(h: &Window) -> String {
    h.state().session.script.paras.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("|")
}

fn chaud_answer(req: &AiRequest) -> Result<String, ProviderError> {
    Ok(rewrite_answer(req, &[("chaud", "torride")]))
}

/// A project with the assistant allowed, a local fake provider, and the caret on "Il fait chaud.".
fn ready(name: &str, local: bool) -> (Window, Arc<SimulatedProvider>) {
    let dir = scratch(name);
    let (mut h, _) = project_window(&dir, Language::English);
    let p = provider(local, chaud_answer);
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    (h, p)
}

// ---- consent, ceiling ----

#[test]
fn nothing_reaches_the_provider_before_the_author_consents() {
    let (mut h, p) = ready("consent", false);
    ask(&mut h, "Tighten");
    assert!(h.state().ai.consent_pending(), "a remote provider needs the author's consent first");
    assert_eq!((p.calls(), h.state().ai.in_flight()), (0, 0));
    click(&mut h, "Cancel");
    step(&mut h, 3);
    assert_eq!(p.calls(), 0, "declining sends nothing");
    assert!(h.state().ai.audit().is_empty(), "a declined dialog is not a request");
    ask(&mut h, "Tighten");
    click(&mut h, "Allow and send");
    settle(&mut h);
    assert_eq!(p.calls(), 1, "after consent, and only then");
    assert_eq!(h.state().ai.entries().len(), 1);
}

#[test]
fn a_consent_given_for_the_project_is_not_asked_again_and_is_per_provider() {
    let (mut h, p) = ready("remember", false);
    ask(&mut h, "Tighten");
    click(&mut h, "Allow and send");
    settle(&mut h);
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Make it clearer");
    assert!(!h.state().ai.consent_pending(), "already allowed for this provider and these scopes");
    settle(&mut h);
    assert_eq!(p.calls(), 2);
    let other = provider(false, chaud_answer);
    let changed: Arc<dyn AiProvider> = Arc::new(SimulatedProvider::new(ProviderInfo { model: "m2".into(), ..info(false) }, |req: &AiRequest| {
        Ok(rewrite_answer(req, &[("chaud", "brulant")]))
    }));
    h.state_mut().ai.provider_override = Some(changed);
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    assert!(h.state().ai.consent_pending(), "another model is another consent (AI-064)");
    assert_eq!(other.calls(), 0);
}

#[test]
fn the_ceiling_off_blocks_everything_and_local_only_blocks_a_remote_provider() {
    let (mut h, p) = ready("ceiling", false);
    allow(&mut h, "off");
    ask(&mut h, "Tighten");
    h.get_by_label_contains("AI is off for this project");
    assert_eq!((p.calls(), h.state().ai.consent_pending()), (0, false));
    allow(&mut h, "local_only");
    assert_eq!(h.state().ai.ceiling(), Some(AiCeiling::LocalOnly));
    click(&mut h, "Send");
    h.get_by_label_contains("local providers only");
    assert_eq!((p.calls(), h.state().ai.consent_pending()), (0, false), "a remote provider is refused even before it could be asked");
}

#[test]
fn local_only_lets_a_local_provider_through_without_a_consent_dialog() {
    let (mut h, p) = ready("local", true);
    allow(&mut h, "local_only");
    ask(&mut h, "Tighten");
    assert!(!h.state().ai.consent_pending(), "nothing leaves the machine");
    settle(&mut h);
    assert_eq!(p.calls(), 1);
}

#[test]
fn a_new_project_has_the_assistant_off_and_a_plain_script_is_told_it_needs_a_project() {
    let dir = scratch("off");
    let (mut h, _) = project_window(&dir, Language::English);
    assert_eq!(h.state().ai.ceiling(), Some(AiCeiling::Off), "off is the default of a new project (AI-061)");
    let mut plain = harness(app_in(&scratch("plain"), Language::English), egui::vec2(1280.0, 800.0));
    step(&mut plain, 4);
    plain.state_mut().inspector_tab = 3;
    step(&mut plain, 3);
    plain.get_by_label("The assistant needs a project: create or open one first.");
    step(&mut h, 1);
}

// ---- concurrency ----

#[test]
fn two_requests_on_different_scenes_run_together_and_the_same_scene_is_refused() {
    let dir = scratch("scenes");
    let (mut h, _) = project_window(&dir, Language::English);
    let gate = Arc::new(AtomicBool::new(false));
    let g = gate.clone();
    let p = provider(true, move |req: &AiRequest| {
        for _ in 0..1000 {
            if g.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let from = req.pack.spans.iter().find(|s| s.role == SpanRole::Target).map(|s| s.text.clone()).unwrap_or_default();
        Ok(rewrite_answer(req, &[(&from, "Autre.")]))
    });
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    for _ in 0..100 {
        step(&mut h, 1);
        if p.calls() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!((p.calls(), h.state().ai.in_flight()), (1, 1));
    select_line(&mut h, "Tu viens ?");
    ask(&mut h, "Tighten");
    for _ in 0..100 {
        step(&mut h, 1);
        if h.state().ai.audit().iter().any(|a| matches!(a.result, storycraft_ai::audit::AuditResult::Refused(_))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    h.get_by_label_contains("already running on this scene");
    assert_eq!(p.calls(), 1, "the second request on the same scene never reached the provider");
    select_line(&mut h, "Marc s'assoit.");
    ask(&mut h, "Tighten");
    for _ in 0..100 {
        step(&mut h, 1);
        if p.calls() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!((p.calls(), h.state().ai.in_flight()), (2, 2), "a request on another scene runs at the same time");
    gate.store(true, Ordering::SeqCst);
    settle(&mut h);
    assert_eq!(h.state().ai.entries().len(), 2);
    assert_eq!(dump(&h), dump_script(), "nothing changed while requests came and went");
}

fn dump_script() -> String {
    "INT. CUISINE - JOUR|Rose entre. La rose se fane sur la table.|ROSE|Il fait chaud.|MARC|Tu viens ?|INT. SALON - JOUR|Marc s'assoit.|ROSE|Je reste.".into()
}

// ---- proposals in the page ----

#[test]
fn an_ai_proposal_never_changes_the_text_without_the_accept_click() {
    let (mut h, _) = ready("never", true);
    let before = texts(&h);
    let steps = h.state().session.undo_depth();
    ask(&mut h, "Tighten");
    settle(&mut h);
    assert_eq!(h.state().ai.entries().len(), 1);
    step(&mut h, 20);
    assert_eq!(texts(&h), before, "a finished request only records a proposal");
    assert_eq!((h.state().session.undo_depth(), h.state().session.dirty), (steps, false));
    click(&mut h, "Accept");
    assert_eq!(texts(&h)[para_of(&h, "Il fait torride.")], "Il fait torride.");
}

#[test]
fn accepting_is_one_undo_step_and_undo_brings_the_text_and_the_card_back() {
    let (mut h, _) = ready("accept", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    let steps = h.state().session.undo_depth();
    click(&mut h, "Accept");
    assert_eq!(h.state().session.undo_depth(), steps + 1);
    assert!(texts(&h).contains(&"Il fait torride.".to_string()));
    assert_eq!(h.state().ai.entries()[0].standing, Standing::Accepted);
    h.state_mut().execute("edit.undo", json!({})).unwrap();
    step(&mut h, 3);
    assert!(texts(&h).contains(&"Il fait chaud.".to_string()), "one Ctrl+Z restores the passage");
    assert_eq!(h.state().ai.entries()[0].standing, Standing::Pending, "and the proposal is pending again");
    h.get_by_label("Accept");
}

#[test]
fn a_passage_that_changed_makes_the_proposal_stale_and_nothing_is_applied() {
    let (mut h, _) = ready("stale", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    let para = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("caret.set", json!({"para": para, "off": 0})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Dehors, "})).unwrap();
    step(&mut h, 3);
    assert_eq!(h.state().ai.entries()[0].standing, Standing::Stale);
    assert!(h.query_by_label("Accept").is_none(), "a stale proposal is not drawn in the page");
    let before = texts(&h);
    let e = h.state().ai.entries()[0].proposal.clone();
    let r = h.state_mut().execute(
        "ai.proposal.accept",
        json!({"proposalId": e.id, "blockId": e.row.block_id, "blockHash": e.row.block_hash, "start": e.row.start, "end": e.row.end,
               "expected": e.row.expected, "replacement": e.row.replacement}),
    );
    assert!(r.is_err(), "the compare-and-set refuses it");
    assert_eq!(texts(&h), before);
}

#[test]
fn rebasing_a_stale_proposal_shows_the_diff_again_and_accepting_it_applies_it() {
    let (mut h, _) = ready("rebase", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    let para = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("caret.set", json!({"para": para, "off": 0})).unwrap();
    h.state_mut().execute("text.insert", json!({"text": "Dehors, "})).unwrap();
    h.state_mut().inspector_tab = 3;
    step(&mut h, 3);
    click(&mut h, "Rebase");
    assert_eq!(h.state().ai.entries()[0].standing, Standing::Pending);
    click(&mut h, "Accept rebased");
    assert!(texts(&h).contains(&"Dehors, Il fait torride.".to_string()), "{:?}", texts(&h));
}

#[test]
fn refusing_leaves_the_text_untouched_and_records_it() {
    let (mut h, _) = ready("refuse", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    let before = texts(&h);
    click(&mut h, "Refuse");
    assert_eq!(texts(&h), before);
    assert_eq!(h.state().ai.entries()[0].standing, Standing::Refused);
    assert!(h.query_by_label("Accept").is_none(), "a refused proposal is no longer drawn");
}

#[test]
fn the_card_is_drawn_in_the_page_under_the_line_it_concerns_and_can_be_collapsed() {
    let (mut h, _) = ready("card", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    let para = para_of(&h, "Il fait chaud.");
    let layout = h.state_mut().session.view_layout();
    let (page, line) = layout
        .pages
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.lines.iter().map(move |l| (i, l.clone())))
        .filter(|(_, l)| l.para == Some(para))
        .last()
        .unwrap();
    let page_rect = h.state().canvas.page_rects[page];
    let line_bottom = page_rect.top() + (line.y + scriptcraft_geom::LINE_H) * h.state().canvas.zoom;
    let accept = h.get_by_label("Accept").rect();
    assert!(accept.top() >= line_bottom, "the buttons sit under the line: {} < {line_bottom}", accept.top());
    assert!(accept.top() < line_bottom + 220.0, "and close to it");
    assert!(accept.left() > page_rect.left() && accept.right() < page_rect.right(), "inside the page");
    h.get_by_label("Refuse");
    h.get_by_label_contains("No change is applied");
    click(&mut h, "Collapse");
    assert!(h.query_by_label("Accept").is_none(), "collapsed to a tab: the text below is free again");
    click(&mut h, "Expand");
    h.get_by_label("Accept");
}

#[test]
fn next_variant_cycles_through_the_siblings_of_a_request() {
    let dir = scratch("variants");
    let (mut h, _) = project_window(&dir, Language::English);
    let p = provider(true, |req| Ok(rewrite_answer(req, &[("chaud", "torride"), ("chaud", "etouffant"), ("chaud", "brulant")])));
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    settle(&mut h);
    let shown = |h: &Window| {
        h.query_by_label_contains("variant 1 of 3").is_some() as u8
            + 2 * h.query_by_label_contains("variant 2 of 3").is_some() as u8
            + 4 * h.query_by_label_contains("variant 3 of 3").is_some() as u8
    };
    assert_eq!(shown(&h), 1);
    for expected in [2, 4, 1] {
        click(&mut h, "Next variant");
        assert_eq!(shown(&h), expected, "variants cycle 1, 2, 3 and back to 1");
    }
    click(&mut h, "Accept");
    assert!(texts(&h).contains(&"Il fait torride.".to_string()));
    assert!(h.state().ai.entries().iter().filter(|e| e.standing == Standing::Stale).count() == 2, "accepting one makes its siblings stale");
}

#[test]
fn an_analysis_has_no_card_and_changes_nothing() {
    let dir = scratch("analysis");
    let (mut h, _) = project_window(&dir, Language::English);
    let p = provider(true, |req| {
        let target = req.pack.spans.iter().find(|s| s.role == SpanRole::Target).unwrap();
        Ok(json!({"proposals": [{"kind": "analysis", "rationale": "Le conflit est faible.", "statement": "hypothesis", "citations": [{"span": target.alias, "quote": "Il fait"}]}]}).to_string())
    });
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    let before = texts(&h);
    ask(&mut h, "Script doctor");
    settle(&mut h);
    h.state_mut().inspector_tab = 3;
    step(&mut h, 3);
    assert!(h.query_by_label("Accept").is_none());
    assert!(has_part(&h, "Le conflit est faible."));
    assert_eq!(texts(&h), before);
}

// ---- sources, history, provenance ----

#[test]
fn the_ai_tab_lists_the_cited_sources_the_history_and_the_context_sent() {
    let (mut h, _) = ready("tab", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    h.state_mut().inspector_tab = 3;
    step(&mut h, 3);
    h.get_by_label("Cited sources");
    assert!(has_part(&h, "Scene 1"));
    h.get_by_label_contains("Context sent:");
    h.get_by_label("History");
    click(&mut h, "Refuse");
    h.get_by_label_contains("Refused ·");
}

#[test]
fn the_provenance_view_is_off_by_default_highlights_accepted_text_and_leaves_the_file_unmarked() {
    let (mut h, _) = ready("provenance", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    click(&mut h, "Accept");
    assert!(h.state().ai.provenance_marks().is_empty(), "off by default");
    let exported = |h: &mut Window| h.state_mut().session.run("document.export", &json!({"format": "fountain"})).unwrap()["data"].clone();
    let (before, rev, dirty) = (exported(&mut h), h.state().session.revision(), h.state().session.dirty);
    h.state_mut().execute("ui.ai.provenance", json!({"on": true})).unwrap();
    step(&mut h, 3);
    let para = para_of(&h, "Il fait torride.");
    assert_eq!(h.state().ai.provenance_marks(), [(para, 8, 15)], "exactly the inserted word");
    assert_eq!(exported(&mut h), before, "the Fountain file is unmarked");
    assert_eq!((h.state().session.revision(), h.state().session.dirty), (rev, dirty), "the view writes nothing");
    h.state_mut().execute("ui.ai.provenance", json!({"on": false})).unwrap();
    step(&mut h, 3);
    assert!(h.state().ai.provenance_marks().is_empty());
}

// ---- the sent copy ----

#[test]
fn hidden_characters_are_stripped_from_the_sent_copy_with_a_warning_and_the_script_keeps_them() {
    let dir = scratch("hidden");
    let (mut h, _) = project_window(&dir, Language::English);
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    let p = provider(false, move |req| {
        log.lock().unwrap().extend(req.pack.spans.iter().map(|s| s.text.clone()));
        Ok(json!({"proposals": []}).to_string())
    });
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    let para = para_of(&h, "Il fait chaud.");
    h.state_mut().session.script.paras[para].text = "Il\u{200B} fait chaud.".into();
    select_line(&mut h, "Il\u{200B} fait chaud.");
    ask(&mut h, "Tighten");
    h.get_by_label_contains("1 hidden characters were removed");
    click(&mut h, "Allow and send");
    settle(&mut h);
    assert!(seen.lock().unwrap().iter().all(|t| !t.contains('\u{200B}')), "the sent copy has none");
    assert!(texts(&h).contains(&"Il\u{200B} fait chaud.".to_string()), "the manuscript is never modified");
    let a = &h.state().ai.audit()[0];
    assert_eq!(a.warnings.iter().map(|w| w.stripped_chars).sum::<usize>(), 1, "the warning is in the audit");
}

#[test]
fn script_notes_are_sent_in_the_notes_section_under_the_consent_with_their_own_row() {
    let dir = scratch("notes");
    let (mut h, _) = project_window(&dir, Language::English);
    let seen: Arc<Mutex<Vec<(Scope, String)>>> = Arc::default();
    let log = seen.clone();
    let p = provider(false, move |req| {
        log.lock().unwrap().extend(req.pack.spans.iter().map(|s| (s.scope, s.text.clone())));
        Ok(json!({"proposals": []}).to_string())
    });
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    let para = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("select.range", json!({"anchor": {"para": para, "off": 0}, "focus": {"para": para, "off": 2}})).unwrap();
    h.state_mut().execute("note.add", json!({"text": "Elle ment ici."})).unwrap();
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    h.get_by_label_contains("Your script notes");
    click(&mut h, "Allow and send");
    settle(&mut h);
    assert!(seen.lock().unwrap().contains(&(Scope::PrivateNotes, "Elle ment ici.".to_string())));
}

// ---- audit ----

#[test]
fn the_audit_is_persisted_with_the_project_and_reloaded_and_the_retention_purges_old_texts() {
    let dir = scratch("audit");
    let (mut h, root) = project_window(&dir, Language::English);
    let p = provider(true, chaud_answer);
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    settle(&mut h);
    let stored = h.state().session.side_rows("ai_audit").unwrap().unwrap();
    assert_eq!(stored.len(), 1, "written at once, in the project, without waiting for a save");
    assert!(!h.state().session.dirty, "and without marking it edited");
    // An old row, as a past session would have left it.
    let mut old: storycraft_ai::audit::AuditEntry = serde_json::from_value(stored[0].1.clone()).unwrap();
    old.request_id = "old".into();
    old.at = 1_000;
    h.state_mut().session.run("ai.audit.write", &json!({"rows": [{"id": "a00000001", "value": serde_json::to_value(&old).unwrap()}]})).unwrap();
    h.state_mut().prefs.ai.retention = scriptcraft_ui_egui::persist::Retention::PurgeOlder;
    h.state_mut().prefs.ai.retention_days = 3;
    h.state_mut().execute("project.close", json!({"discardAutosave": true})).unwrap();
    step(&mut h, 3);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    let log = h.state().ai.audit();
    assert_eq!(log.len(), 2, "the journal came back with the project");
    let kept = |id: &str| matches!(log.iter().find(|a| a.request_id == id).unwrap().sent_text, storycraft_ai::audit::SentText::Kept(_));
    assert!(!kept("old"), "older than the retention: the text is erased");
    assert!(log.iter().find(|a| a.request_id == "old").unwrap().payload_sha256 == old.payload_sha256, "the manifest stays");
    assert!(log.iter().any(|a| a.request_id != "old" && kept(&a.request_id)), "a recent row keeps its text");
    let row = h.state().session.project.as_ref().unwrap().side_row("ai_audit", "a00000001").unwrap().unwrap();
    assert!(row.to_string().contains("Purged"), "and the erasure reached the stored row: {row}");
}

#[test]
fn manifest_only_never_records_the_exact_text() {
    let (mut h, _) = ready("manifest", true);
    h.state_mut().prefs.ai.retention = scriptcraft_ui_egui::persist::Retention::ManifestOnly;
    step(&mut h, 2);
    ask(&mut h, "Tighten");
    settle(&mut h);
    assert_eq!(h.state().ai.audit()[0].sent_text, storycraft_ai::audit::SentText::NotRecorded);
}

// ---- who may accept ----

#[test]
fn the_control_channel_cannot_accept_refuse_or_write_ai_rows() {
    let (mut h, _) = ready("control", true);
    ask(&mut h, "Tighten");
    settle(&mut h);
    let e = h.state().ai.entries()[0].proposal.clone();
    let before = texts(&h);
    let ctx = egui::Context::default();
    for (command, params) in [
        (
            "ai.proposal.accept",
            json!({"proposalId": e.id, "blockId": e.row.block_id, "blockHash": e.row.block_hash, "start": e.row.start, "end": e.row.end, "expected": e.row.expected, "replacement": e.row.replacement}),
        ),
        ("ai.proposal.refuse", json!({"proposalId": e.id})),
        ("ai.ceiling.set", json!({"ceiling": "off"})),
    ] {
        let (req, _) = scriptcraft_ui_egui::ControlRequest::new("engine.execute", json!({"command": command, "params": params}));
        let reply = scriptcraft_ui_egui::control::handle(h.state_mut(), &ctx, &req);
        assert!(reply.to_string().contains("person at the keyboard"), "{command}: {reply}");
    }
    assert_eq!(texts(&h), before);
    assert_eq!(h.state().ai.entries()[0].standing, Standing::Pending);
    let (req, _) = scriptcraft_ui_egui::ControlRequest::new("engine.commands", json!({}));
    let listed = scriptcraft_ui_egui::control::handle(h.state_mut(), &ctx, &req).to_string();
    assert!(!listed.contains("ai.proposal.accept") && listed.contains("text.insert"));
}

// ---- settings ----

#[test]
fn the_settings_window_says_claude_p_is_unavailable_without_the_feature_and_never_enables_it_alone() {
    let dir = scratch("settings");
    let (mut h, _) = project_window(&dir, Language::French);
    h.state_mut().execute("ui.ai.settings", json!({})).unwrap();
    step(&mut h, 4);
    assert_eq!(h.state().prefs.ai.settings.provider.provider_id, None, "never enabled automatically");
    if scriptcraft_ui_egui::ai_ui::settings::built_with_claude_cli() {
        return;
    }
    h.get_by_label_contains("Indisponible\u{202f}: cette version n’inclut pas claude -p");
    assert_eq!(scriptcraft_ui_egui::ai_ui::settings::detect(&h.state().prefs.ai), scriptcraft_ui_egui::ai_ui::settings::Status::NotBuilt);
}

#[cfg(feature = "claude-cli")]
#[test]
fn a_build_with_the_feature_reports_a_missing_binary_without_calling_anything() {
    use scriptcraft_ui_egui::ai_ui::settings::{Status, detect};
    let mut prefs = scriptcraft_ui_egui::persist::AiPrefs::default();
    prefs.claude_path = "no-such-claude-binary".into();
    assert_eq!(detect(&prefs), Status::Missing);
}

#[test]
fn the_ai_settings_round_trip_through_the_application_config_and_not_through_the_project() {
    let dir = scratch("roundtrip");
    let folders = scriptcraft_control_key::Folders {
        config: Some(dir.join("cfg")),
        data: Some(dir.join("data")),
        rule: "override".into(),
        legacy: None,
        ..Default::default()
    };
    let (mut store, _) = scriptcraft_ui_egui::persist::open_settings(&folders);
    let key = storycraft_ai::consent::ProviderKey { provider_id: "claude-cli".into(), model: "sonnet".into(), endpoint: None };
    let mut prefs = store.get().clone();
    prefs.ai.settings.provider.provider_id = Some("claude-cli".into());
    prefs.ai.settings.provider.model = Some("sonnet".into());
    prefs.ai.settings.grant("project-1", key.clone(), [Scope::Selection, Scope::PrivateNotes]);
    prefs.ai.timeout_secs = 45;
    prefs.ai.retention = scriptcraft_ui_egui::persist::Retention::PurgeOlder;
    prefs.ai.retention_days = 7;
    let saved = prefs.clone();
    store.update(move |s| *s = prefs);
    store.flush().unwrap();
    let (again, _) = scriptcraft_ui_egui::persist::open_settings(&folders);
    assert_eq!(again.get(), &saved);
    let grants = again.get().ai.settings.grants_for("project-1");
    assert!(grants.missing(&key, &[Scope::Selection, Scope::PrivateNotes].into_iter().collect()).is_empty());
    assert!(
        !again.get().ai.settings.grants_for("another-project").missing(&key, &[Scope::Selection].into_iter().collect()).is_empty(),
        "a grant belongs to its project"
    );
    let (_h, root) = project_window(&scratch("roundtrip-project"), Language::English);
    let db = std::fs::read(root.join("project.sqlite")).unwrap_or_default();
    assert!(!String::from_utf8_lossy(&db).contains("sonnet"), "the project carries no provider setting");
}

// ---- screenshots ----

/// `STORYCRAFT_SHOTS=<folder> cargo test -p scriptcraft-ui-egui --test ui_ai -- --ignored renders`
#[test]
#[ignore = "needs a GPU adapter; writes PNGs of the AI screens"]
fn renders_the_ai_screenshots() {
    let out = PathBuf::from(std::env::var("STORYCRAFT_SHOTS").expect("set STORYCRAFT_SHOTS to an output folder"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = scratch("render");
    let (mut h, _) = project_window(&dir, Language::French);
    h.set_size(egui::vec2(1536.0, 960.0));
    let p = provider(false, |req| Ok(rewrite_answer(req, &[("chaud", "étouffant"), ("chaud", "torride")])));
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    let shot = |h: &mut Window, name: &str| {
        h.state_mut().set_status("");
        step(h, 4);
        h.render().expect("render").save(out.join(name)).expect("save");
    };
    h.state_mut().execute("ui.ai.ask", json!({})).unwrap();
    step(&mut h, 3);
    click(&mut h, "Resserrer");
    click(&mut h, "Envoyer");
    shot(&mut h, "ia-02-consentement.png");
    click(&mut h, "Autoriser et envoyer");
    settle(&mut h);
    shot(&mut h, "ia-01-diff-dans-la-page.png");
    h.state_mut().inspector_tab = 3;
    shot(&mut h, "ia-03-onglet-ia.png");
}

// ---- pure pieces ----

#[test]
fn claude_p_is_preselected_when_detected_and_never_enabled_unasked() {
    use scriptcraft_ui_egui::ai_ui::settings::{CLAUDE_CLI, Status, suggested};
    let mut prefs = scriptcraft_ui_egui::persist::AiPrefs::default();
    assert_eq!(prefs.settings.provider.provider_id, None, "nothing is enabled by default");
    assert_eq!(suggested(&Status::Available("2.1".into()), &prefs), Some(CLAUDE_CLI));
    for not_detected in [Status::Unknown, Status::NotBuilt, Status::Missing, Status::Shim, Status::MissingFlags(vec![])] {
        assert_eq!(suggested(&not_detected, &prefs), None, "{not_detected:?}");
    }
    prefs.settings.provider.provider_id = Some(CLAUDE_CLI.into());
    assert_eq!(suggested(&Status::Available("2.1".into()), &prefs), None, "already chosen: nothing to suggest");
}

fn proposal_on(text: &str, expected: &str) -> (scriptcraft_doc::Script, scriptcraft_ui_egui::ai_ui::proposals::Proposal) {
    use scriptcraft_doc::{BlockId, Element, Para, Script};
    use scriptcraft_ui_egui::ai_ui::proposals::{Kind, Proposal, Row};
    let mut para = Para::new(Element::Dialogue, text);
    para.id = Some(BlockId(7));
    let script = Script::from_paras(vec![para]).unwrap();
    let row = Row {
        request_id: "q".into(),
        variant: 1,
        kind: Kind::Rewrite,
        block_id: BlockId(7).to_string(),
        scene_id: String::new(),
        block_hash: String::new(),
        start: 0,
        end: 0,
        expected: expected.into(),
        replacement: "x".into(),
        rationale: "r".into(),
        statement: "fact".into(),
        citations: vec![],
        provider: "p".into(),
        model: "m".into(),
        instruction: "i".into(),
        at: 0,
    };
    (script, Proposal { id: "q-1".into(), row, decision: None })
}

#[test]
fn a_rebase_relocates_a_unique_passage_and_refuses_a_missing_or_repeated_one() {
    use scriptcraft_ui_egui::ai_ui::proposals::rebase;
    let (script, p) = proposal_on("Dehors, il fait chaud.", "chaud");
    let a = rebase(&p, &script).unwrap();
    assert_eq!((a.start, a.end, a.rebased), (16, 21, true));
    assert!(rebase(&proposal_on("chaud et chaud", "chaud").1, &proposal_on("chaud et chaud", "chaud").0).is_none(), "twice: not guessed");
    assert!(rebase(&proposal_on("froid", "chaud").1, &proposal_on("froid", "chaud").0).is_none(), "gone");
}
