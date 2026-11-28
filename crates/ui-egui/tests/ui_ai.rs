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

/// A provider that tells the test when a request has reached it and holds the answer until released.
fn gated_provider(entered: std::sync::mpsc::Sender<()>, gate: Arc<(Mutex<bool>, std::sync::Condvar)>) -> Arc<SimulatedProvider> {
    let entered = Mutex::new(entered);
    provider(true, move |req: &AiRequest| {
        let _ = entered.lock().unwrap().send(());
        let (open, cv) = &*gate;
        let _held = cv.wait_timeout_while(open.lock().unwrap(), Duration::from_secs(20), |open| !*open).unwrap();
        let from = req.pack.spans.iter().find(|s| s.role == SpanRole::Target).map(|s| s.text.clone()).unwrap_or_default();
        Ok(rewrite_answer(req, &[(&from, "Autre.")]))
    })
}

/// Steps the window until `done` holds; the bound only guards against a hang.
fn step_until(h: &mut Window, what: &str, done: impl Fn(&Window) -> bool) {
    for _ in 0..1000 {
        step(h, 1);
        if done(h) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("gave up waiting for {what}");
}

#[test]
fn two_requests_on_different_scenes_run_together_and_the_same_scene_is_refused() {
    let dir = scratch("scenes");
    let (mut h, _) = project_window(&dir, Language::English);
    let (entered_tx, entered) = std::sync::mpsc::channel();
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let p = gated_provider(entered_tx, gate.clone());
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    entered.recv_timeout(Duration::from_secs(20)).expect("the first request reaches the provider");
    assert_eq!((p.calls(), h.state().ai.in_flight()), (1, 1));
    select_line(&mut h, "Tu viens ?");
    ask(&mut h, "Tighten");
    step_until(&mut h, "the refusal of the second request", |h| h.state().ai.in_flight() == 1 && h.state().ai.audit().len() == 2);
    h.get_by_label_contains("already running on this scene");
    assert_eq!(p.calls(), 1, "the second request on the same scene never reached the provider");
    assert!(matches!(h.state().ai.audit()[1].result, storycraft_ai::audit::AuditResult::Refused(_)), "and the refusal is audited");
    select_line(&mut h, "Marc s'assoit.");
    ask(&mut h, "Tighten");
    entered.recv_timeout(Duration::from_secs(20)).expect("a request on another scene reaches the provider while the first waits");
    assert_eq!((p.calls(), h.state().ai.in_flight()), (2, 2), "both are in flight at the same time");
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    settle(&mut h);
    assert_eq!(h.state().ai.entries().len(), 2);
    assert_eq!(dump(&h), dump_script(), "nothing changed while requests came and went");
}

/// A provider that waits for the author's cancel and says it saw it.
struct Slow {
    entered: Mutex<std::sync::mpsc::Sender<()>>,
    saw_cancel: Arc<AtomicBool>,
}

impl AiProvider for Slow {
    fn info(&self) -> ProviderInfo {
        info(true)
    }

    fn complete(
        &self,
        _request: &AiRequest,
        cancel: &storycraft_ai::provider::CancelToken,
    ) -> Result<storycraft_ai::provider::ProviderOutput, ProviderError> {
        let _ = self.entered.lock().unwrap().send(());
        for _ in 0..4000 {
            if cancel.is_cancelled() {
                self.saw_cancel.store(true, Ordering::SeqCst);
                return Err(ProviderError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(ProviderError::Timeout)
    }
}

#[test]
fn cancelling_stops_the_request_reaches_the_provider_and_is_audited_as_cancelled() {
    let dir = scratch("cancel");
    let (mut h, _) = project_window(&dir, Language::English);
    let (tx, entered) = std::sync::mpsc::channel();
    let saw_cancel = Arc::new(AtomicBool::new(false));
    let slow: Arc<dyn AiProvider> = Arc::new(Slow { entered: Mutex::new(tx), saw_cancel: saw_cancel.clone() });
    h.state_mut().ai.provider_override = Some(slow);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    let before = texts(&h);
    ask(&mut h, "Tighten");
    entered.recv_timeout(Duration::from_secs(20)).expect("the request reaches the provider");
    assert_eq!(h.state().ai.in_flight(), 1);
    h.state_mut().execute("ui.ai.cancel", json!({})).unwrap();
    step_until(&mut h, "the cancelled request to end", |h| h.state().ai.in_flight() == 0);
    assert!(saw_cancel.load(Ordering::SeqCst), "the provider was told");
    let audit = h.state().ai.audit();
    assert!(matches!(&audit[0].result, storycraft_ai::audit::AuditResult::Failed(why) if why.contains("cancelled")), "{:?}", audit[0].result);
    step(&mut h, 3);
    h.get_by_label_contains("Request cancelled.");
    assert!(h.state().ai.entries().is_empty(), "no proposal came of it");
    assert_eq!(texts(&h), before);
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
    let (page, line) =
        layout.pages.iter().enumerate().flat_map(|(i, p)| p.lines.iter().map(move |l| (i, l.clone()))).rfind(|(_, l)| l.para == Some(para)).unwrap();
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
    h.get_by_label_contains("Your notes (in the text and of the project)");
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
    let prefs = scriptcraft_ui_egui::persist::AiPrefs { claude_path: "no-such-claude-binary".into(), ..Default::default() };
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
    assert!(rebase(&proposal_on("aaaa", "aaa").1, &proposal_on("aaaa", "aaa").0).is_none(), "overlapping occurrences count too");
}

// ---- review round 1 ----

fn audit_row(request_id: &str, at: i64, text: &str) -> Value {
    json!({
        "request_id": request_id, "attempt": 1, "at": at, "provider_id": "fake", "model": "m1", "endpoint": null, "locality": "Remote",
        "scopes": [], "spans": [], "warnings": [], "bytes": 3, "estimated_tokens": 1, "payload_sha256": "abc",
        "sent_text": {"Kept": text}, "result": {"Done": {"accepted": 1, "rejected": 0}}, "usage": null, "denied_tool_requests": 0,
    })
}

fn reopen(h: &mut Window, root: &Path) {
    h.state_mut().execute("project.close", json!({"discardAutosave": true})).unwrap();
    step(h, 3);
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(h, 3);
}

fn stored_text(h: &Window, id: &str) -> String {
    h.state().session.project.as_ref().unwrap().side_row("ai_audit", id).unwrap().unwrap()["sent_text"].to_string()
}

#[test]
fn a_retention_value_dragged_through_intermediate_steps_purges_nothing_until_the_author_confirms() {
    let dir = scratch("retention");
    let (mut h, root) = project_window(&dir, Language::English);
    h.state_mut().session.run("ai.audit.write", &json!({"rows": [{"id": "a00000000", "value": audit_row("old", 1_000, "secret")}]})).unwrap();
    reopen(&mut h, &root);
    assert_eq!(h.state().ai.audit().len(), 1);
    // The settings take every intermediate value of a drag: none of them erases anything.
    h.state_mut().prefs.ai.retention = scriptcraft_ui_egui::persist::Retention::PurgeOlder;
    for days in [3650, 400, 30, 5, 1, 2, 3] {
        h.state_mut().prefs.ai.retention_days = days;
        step(&mut h, 3);
        assert!(stored_text(&h, "a00000000").contains("secret"), "{days} days: still kept");
    }
    h.state_mut().prefs.ai.retention = scriptcraft_ui_egui::persist::Retention::Keep;
    // The explicit gesture: choosing the mode asks first, and cancelling erases nothing and restores the setting.
    h.state_mut().execute("ui.ai.settings", json!({})).unwrap();
    step(&mut h, 4);
    click(&mut h, "Erase it when older than");
    h.get_by_label_contains("Erase the exact text of 1 audit entries older than 3 days");
    assert!(stored_text(&h, "a00000000").contains("secret"), "asked, not erased");
    click(&mut h, "Cancel");
    assert_eq!(h.state().prefs.ai.retention, scriptcraft_ui_egui::persist::Retention::Keep, "cancel restores the setting");
    assert!(stored_text(&h, "a00000000").contains("secret"));
    click(&mut h, "Erase it when older than");
    click(&mut h, "Erase");
    assert!(stored_text(&h, "a00000000").contains("Purged"), "erased after the confirmation");
    assert_eq!(h.state().ai.audit()[0].payload_sha256, "abc", "the manifest stays");
}

#[test]
fn erasing_the_exact_texts_or_the_journal_asks_first() {
    let dir = scratch("erase");
    let (mut h, root) = project_window(&dir, Language::English);
    h.state_mut().session.run("ai.audit.write", &json!({"rows": [{"id": "a00000000", "value": audit_row("old", 1_000, "secret")}]})).unwrap();
    reopen(&mut h, &root);
    h.state_mut().execute("ui.ai.settings", json!({})).unwrap();
    step(&mut h, 4);
    click(&mut h, "Erase the exact texts now");
    assert!(stored_text(&h, "a00000000").contains("secret"), "asked, not erased");
    click(&mut h, "Cancel");
    click(&mut h, "Erase the whole journal");
    click(&mut h, "Erase");
    assert!(h.state().ai.audit().is_empty());
    assert!(h.state().session.project.as_ref().unwrap().side_row("ai_audit", "a00000000").unwrap().is_none());
}

#[test]
fn a_corrupt_journal_row_neither_shifts_the_keys_nor_is_overwritten() {
    let dir = scratch("corrupt");
    let (mut h, root) = project_window(&dir, Language::English);
    let rows = json!({"rows": [{"id": "a00000000", "value": {"garbage": 1}}, {"id": "a00000001", "value": audit_row("old", 1_000, "kept")}]});
    h.state_mut().session.run("ai.audit.write", &rows).unwrap();
    reopen(&mut h, &root);
    assert_eq!(h.state().ai.audit().len(), 1, "the corrupt row is skipped");
    let p = provider(true, chaud_answer);
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    settle(&mut h);
    let link = h.state().session.project.as_ref().unwrap();
    assert_eq!(link.side_row("ai_audit", "a00000000").unwrap().unwrap(), json!({"garbage": 1}), "left as it was");
    assert!(link.side_row("ai_audit", "a00000001").unwrap().unwrap()["sent_text"].to_string().contains("kept"), "the old row is not overwritten");
    assert!(link.side_row("ai_audit", "a00000002").unwrap().is_some(), "the new entry took the next free key");
}

#[cfg(feature = "claude-cli")]
#[test]
fn claude_p_is_a_remote_provider_and_its_consent_dialog_says_it_leaves_the_machine() {
    use storycraft_ai::claude_cli::{ClaudeCli, ClaudeCliConfig};
    let cli = ClaudeCli::new(ClaudeCliConfig {
        program: "no-such-claude-binary".into(),
        model: None,
        scratch_root: std::env::temp_dir(),
        parent_env: Vec::new(),
        extra_env: Vec::new(),
    });
    assert_eq!(cli.info().locality, Locality::Remote);
    let dir = scratch("cli-consent");
    let (mut h, _) = project_window(&dir, Language::French);
    let dynamic: Arc<dyn AiProvider> = Arc::new(cli);
    h.state_mut().ai.provider_override = Some(dynamic);
    allow(&mut h, "allowed");
    select_line(&mut h, "Il fait chaud.");
    h.state_mut().execute("ui.ai.ask", json!({})).unwrap();
    step(&mut h, 3);
    click(&mut h, "Resserrer");
    click(&mut h, "Envoyer");
    assert!(h.state().ai.consent_pending(), "a remote provider asks first");
    h.get_by_label_contains("quitte cette machine");
    click(&mut h, "Annuler");
    assert!(h.state().ai.audit().is_empty(), "nothing was started");
}

#[test]
fn a_request_after_switching_document_cites_the_document_on_screen() {
    let dir = scratch("doc-switch");
    let (mut h, root) = project_window(&dir, Language::English);
    h.state_mut().execute("project.close", json!({"discardAutosave": true})).unwrap();
    step(&mut h, 3);
    {
        let mut project = storycraft_project::Project::open(&root, &storycraft_project::OpenOptions::default()).unwrap();
        project.recover().unwrap();
        project.register_document("doc2", "scripts/second.fountain").unwrap();
    }
    std::fs::create_dir_all(root.join("scripts")).unwrap();
    std::fs::write(root.join("scripts/second.fountain"), SCRIPT).unwrap();
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = seen.clone();
    let p = provider(true, move |req| {
        log.lock().unwrap().extend(req.pack.spans.iter().map(|s| s.source.document_id.clone()));
        Ok(rewrite_answer(req, &[("chaud", "torride")]))
    });
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    h.state_mut().execute("file.open", json!({"path": root.to_str().unwrap(), "doc": "doc2", "acceptExternal": true})).unwrap();
    step(&mut h, 3);
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    settle(&mut h);
    let seen = seen.lock().unwrap();
    assert!(!seen.is_empty() && seen.iter().all(|d| d == "doc2"), "every cited source belongs to the document on screen: {seen:?}");
}

#[test]
fn a_pending_erasure_does_not_follow_the_author_into_another_project() {
    use scriptcraft_ui_egui::persist::Retention;
    let dir = scratch("erase-switch");
    let (mut h, root_a) = project_window(&dir, Language::English);
    h.state_mut().execute("project.close", json!({"discardAutosave": true})).unwrap();
    step(&mut h, 3);
    let (file_b, root_b) = (dir.join("b.fountain"), dir.join("B.storycraft"));
    std::fs::write(&file_b, SCRIPT).unwrap();
    h.state_mut().execute("file.open", json!({"path": file_b.to_str().unwrap()})).unwrap();
    h.state_mut().execute("ui.createProject", json!({"path": root_b.to_str().unwrap()})).unwrap();
    step(&mut h, 3);
    h.state_mut().session.run("ai.audit.write", &json!({"rows": [{"id": "a00000000", "value": audit_row("b-old", 1_000, "b-secret")}]})).unwrap();
    reopen(&mut h, &root_a);
    h.state_mut().session.run("ai.audit.write", &json!({"rows": [{"id": "a00000000", "value": audit_row("a-old", 1_000, "a-secret")}]})).unwrap();
    reopen(&mut h, &root_a);
    h.state_mut().prefs.ai.retention = Retention::Keep;
    h.state_mut().prefs.ai.retention_days = 3;
    h.state_mut().execute("ui.ai.settings", json!({})).unwrap();
    step(&mut h, 4);
    click(&mut h, "Erase it when older than");
    h.get_by_label_contains("older than 3 days");
    h.state_mut().execute("file.open", json!({"path": root_b.to_str().unwrap()})).unwrap();
    step(&mut h, 4);
    assert!(stored_text(&h, "a00000000").contains("b-secret"), "the other project's journal is not erased by a question asked elsewhere");
    assert_eq!(h.state().prefs.ai.retention, Retention::Keep, "the setting goes back to what it was");
    assert!(h.query_all_by_label_contains("older than 3 days").next().is_none(), "the question is gone");
}

#[test]
fn the_daily_budget_starts_again_on_the_next_day_without_reopening_the_project() {
    let (mut h, _) = ready("budget-day", true);
    h.state().ai.set_budget(storycraft_ai::budget::Budget::new(30_000, 1, 1_000_000));
    let answered = |h: &Window| h.state().ai.audit().iter().filter(|a| matches!(a.result, storycraft_ai::audit::AuditResult::Done { .. })).count();
    ask(&mut h, "Tighten");
    settle(&mut h);
    assert_eq!(answered(&h), 1, "the first request of the day goes through");
    ask(&mut h, "Tighten");
    settle(&mut h);
    assert_eq!(answered(&h), 1, "the daily cap holds within the day");
    h.state_mut().ai.day_shift_secs = 86_400;
    ask(&mut h, "Tighten");
    settle(&mut h);
    assert_eq!(answered(&h), 2, "a new day, the same open project: the counters are back to zero");
}

#[test]
fn a_consent_given_for_this_session_only_is_listed_and_can_be_revoked() {
    let (mut h, p) = ready("session-grant", false);
    ask(&mut h, "Tighten");
    click(&mut h, "Remember this choice for this project on this machine");
    click(&mut h, "Allow and send");
    settle(&mut h);
    assert_eq!(p.calls(), 1);
    h.state_mut().execute("ui.ai.settings", json!({})).unwrap();
    step(&mut h, 4);
    assert!(h.query_by_label("None given.").is_none(), "the consent in force is shown");
    click(&mut h, "Revoke");
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    assert!(h.state().ai.consent_pending(), "revoked: the author is asked again");
}

#[test]
fn a_citation_of_a_script_note_is_a_note_and_not_the_paragraph_it_hangs_on() {
    use scriptcraft_ui_egui::ai_ui::proposals::CiteKind;
    let dir = scratch("note-cite");
    let (mut h, _) = project_window(&dir, Language::English);
    let p = provider(false, |req| {
        let target = req.pack.spans.iter().find(|s| s.role == SpanRole::Target).expect("a target");
        let note = req.pack.spans.iter().find(|s| s.scope == Scope::PrivateNotes).expect("the note");
        Ok(json!({"proposals": [{"kind": "rewrite", "target": target.alias, "expected_text": "chaud", "replacement": "torride", "rationale": "Plus sec.",
            "statement": "suggestion", "citations": [{"span": note.alias, "quote": "ment"}, {"span": target.alias, "quote": "fait"}]}]})
        .to_string())
    });
    use_provider(&mut h, &p);
    allow(&mut h, "allowed");
    let para = para_of(&h, "Il fait chaud.");
    h.state_mut().execute("select.range", json!({"anchor": {"para": para, "off": 0}, "focus": {"para": para, "off": 2}})).unwrap();
    h.state_mut().execute("note.add", json!({"text": "Elle ment ici."})).unwrap();
    select_line(&mut h, "Il fait chaud.");
    ask(&mut h, "Tighten");
    click(&mut h, "Allow and send");
    settle(&mut h);
    let kinds: Vec<CiteKind> = h.state().ai.entries()[0].proposal.row.citations.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [CiteKind::Note, CiteKind::Script]);
}

#[test]
fn next_variant_moves_the_inspector_to_the_variant_the_page_shows() {
    let (mut h, _) = ready("variant-inspector", true);
    let p = provider(true, |req| Ok(rewrite_answer(req, &[("chaud", "torride"), ("chaud", "etouffant")])));
    use_provider(&mut h, &p);
    ask(&mut h, "Tighten");
    settle(&mut h);
    h.state_mut().inspector_tab = 3;
    step(&mut h, 3);
    let ids: Vec<String> = h.state().ai.entries().iter().map(|e| e.proposal.id.clone()).collect();
    assert_eq!(h.state().ai.focused(), Some(ids[0].as_str()), "the Inspector starts on the first variant, like the page");
    click(&mut h, "Next variant");
    assert_eq!(h.state().ai.focused(), Some(ids[1].as_str()), "and follows the page to the second one");
}

#[test]
fn an_instruction_too_long_to_be_stored_with_its_proposals_is_refused_before_sending() {
    use egui::accesskit::Role;
    let (mut h, p) = ready("long-instruction", true);
    h.state_mut().execute("ui.ai.ask", json!({})).unwrap();
    step(&mut h, 3);
    h.get_all_by_role(Role::MultilineTextInput).last().expect("the request field").type_text(&"x".repeat(2_001));
    step(&mut h, 3);
    click(&mut h, "Send");
    assert_eq!(p.calls(), 0, "nothing was sent");
    h.get_by_label_contains("The request is too long");
}
