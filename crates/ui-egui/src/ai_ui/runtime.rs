//! The running side of the assistant: one gateway per open project, requests on worker threads, and what becomes
//! of their answers (proposal rows, audit rows, status lines).
//!
//! Nothing here writes to the script. A finished request records proposals and nothing else.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use scriptcraft_engine::cmd::ai::{POLICY_ROW, T_AUDIT, T_POLICY};
use serde_json::json;
use storycraft_ai::audit::{AuditEntry, AuditPolicy};
use storycraft_ai::budget::Budget;
use storycraft_ai::consent::{Grants, ProviderKey};
use storycraft_ai::gateway::{Gateway, GatewayError, Outcome};
use storycraft_ai::pack::ContextPack;
use storycraft_ai::provider::{AiProvider, AiRequest, CancelToken, Locality, ProviderError, ProviderInfo, RequestLimits, TaskKind};
use storycraft_ai::settings::AiCeiling;

use super::{EraseAsk, pack, proposals, settings};
use crate::ScriptApp;
use crate::persist::Retention;

/// Requests that may be in flight at once, on different scenes (ADR-005 star 12; the gateway refuses the same scene).
pub const MAX_IN_FLIGHT: usize = 3;

/// The assistant of the open project.
pub struct Runtime {
    pub root: PathBuf,
    pub project_key: String,
    pub document_id: String,
    pub gateway: Arc<Gateway>,
    /// The grants in force: the saved ones, and those given for this session only.
    pub grants: Grants,
    pub ceiling: AiCeiling,
    persisted: Vec<AuditEntry>,
    /// The stored key of each entry of `persisted`, by position: a corrupt row never shifts them.
    ids: Vec<String>,
    next_id: usize,
    retention: (Retention, u32),
}

/// A request waiting for its answer.
pub struct InFlight {
    pub request_id: String,
    pub heading: String,
    pub cancel: CancelToken,
    project_key: String,
    rx: Receiver<Result<Outcome, GatewayError>>,
    pack: ContextPack,
    instruction: String,
    pub started: Instant,
}

/// A request that passed every check of the window and waits for the author's consent or for a free slot.
pub struct Job {
    pub request: AiRequest,
    pub provider: Arc<dyn AiProvider>,
    pub info: ProviderInfo,
    pub heading: String,
}

impl Job {
    pub fn key(&self) -> ProviderKey {
        ProviderKey { provider_id: self.info.provider_id.clone(), model: self.info.model.clone(), endpoint: self.info.endpoint.clone() }
    }
}

pub fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(feature = "test-hooks")]
fn day_shift_secs(app: &ScriptApp) -> i64 {
    app.ai.day_shift_secs
}
#[cfg(not(feature = "test-hooks"))]
fn day_shift_secs(_: &ScriptApp) -> i64 {
    0
}

/// The day number the budget counts by.
fn today(app: &ScriptApp) -> i64 {
    (now_secs() + day_shift_secs(app)).div_euclid(86_400)
}

fn ceiling_of(app: &ScriptApp) -> AiCeiling {
    let row = app.session.project.as_ref().and_then(|l| l.side_row(T_POLICY, POLICY_ROW).ok().flatten());
    row.and_then(|v| serde_json::from_value::<storycraft_ai::settings::ProjectAiPolicy>(v).ok()).map_or(AiCeiling::Off, |p| p.ceiling)
}

fn audit_id(index: usize) -> String {
    format!("a{index:08}")
}

/// The readable entries of the stored journal with their keys, and the next free key number. A row that cannot be
/// read is left alone in the store and keeps its number.
fn read_audit(app: &ScriptApp) -> (Vec<AuditEntry>, Vec<String>, usize) {
    let rows = app.session.side_rows(T_AUDIT).and_then(Result::ok).unwrap_or_default();
    let next = rows.iter().filter_map(|(id, _)| id.strip_prefix('a')?.parse::<usize>().ok()).max().map_or(0, |n| n + 1);
    let (entries, ids) = rows.into_iter().filter_map(|(id, v)| Some((serde_json::from_value(v).ok()?, id))).unzip();
    (entries, ids, next)
}

fn new_runtime(app: &ScriptApp) -> Option<Runtime> {
    let link = app.session.project.as_ref()?;
    let (project_key, document_id) = (link.with_project(|p| p.project_id().to_string()), link.doc_id());
    let gateway = Arc::new(Gateway::new(ceiling_of(app)));
    let grants = app.prefs.ai.settings.grants_for(&project_key);
    gateway.set_grants(grants.clone());
    gateway.set_budget(Some(Budget::new(30_000, 100, 1_000_000)));
    gateway.roll_day(today(app));
    let (audit, ids, next_id) = read_audit(app);
    gateway.load_audit(audit.clone());
    let ceiling = ceiling_of(app);
    Some(Runtime {
        root: link.root(),
        project_key,
        document_id,
        gateway,
        grants,
        ceiling,
        persisted: audit,
        ids,
        next_id,
        retention: (app.prefs.ai.retention, 0),
    })
}

/// Forgets what was started on the screen that has just gone: running requests, a consent waiting, rebases.
fn drop_pending(app: &mut ScriptApp) {
    for f in &app.ai.inflight {
        f.cancel.cancel();
    }
    app.ai.inflight.clear();
    app.ai.consent = None;
    app.ai.rebased.clear();
}

/// An erasure asked about the previous project is never answered on another one; a retention dragged in for it goes back.
fn drop_erasure(app: &mut ScriptApp) {
    if let Some(EraseAsk::Older { previous, .. }) = app.ai.confirm_erase.take() {
        (app.prefs.ai.retention, app.prefs.ai.retention_days) = previous;
    }
}

/// Opens, switches or drops the runtime so it always belongs to the project and document on screen.
pub fn ensure(app: &mut ScriptApp) {
    let root = app.session.project_root();
    if app.ai.runtime.as_ref().map(|r| &r.root) == root.as_ref() {
        let doc = app.session.project.as_ref().map(|l| l.doc_id());
        let switched = match (&mut app.ai.runtime, doc) {
            (Some(rt), Some(doc)) if rt.document_id != doc => {
                rt.document_id = doc;
                true
            }
            _ => false,
        };
        if switched {
            drop_pending(app);
        }
        return;
    }
    drop_pending(app);
    drop_erasure(app);
    app.ai.runtime = root.and_then(|_| new_runtime(app));
    if app.ai.runtime.is_some() {
        apply_retention(app, true);
    }
}

/// Re-reads the ceiling after `ai.ceiling.set`.
pub fn refresh_ceiling(app: &mut ScriptApp) {
    let ceiling = ceiling_of(app);
    if let Some(rt) = &mut app.ai.runtime {
        rt.ceiling = ceiling;
        rt.gateway.set_ceiling(ceiling);
    }
}

/// Applies the retention setting to new rows. Rows already written are purged only when the project opens
/// (`force`): a value dragged in the settings never erases anything by itself.
pub fn apply_retention(app: &mut ScriptApp, force: bool) {
    let (retention, days) = (app.prefs.ai.retention, app.prefs.ai.retention_days);
    let Some(rt) = &mut app.ai.runtime else { return };
    if !force && rt.retention == (retention, days) {
        return;
    }
    rt.retention = (retention, days);
    rt.gateway.set_audit_policy(AuditPolicy { keep_sent_text: retention != Retention::ManifestOnly });
    if force && retention == Retention::PurgeOlder {
        rt.gateway.purge_older_than(days, now_secs());
    }
    sync_audit(app);
}

/// Writes to the project the audit rows that changed since the last write.
pub fn sync_audit(app: &mut ScriptApp) {
    let Some(rt) = &mut app.ai.runtime else { return };
    let snapshot = rt.gateway.audit_snapshot();
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for (i, e) in snapshot.iter().enumerate() {
        if rt.ids.len() <= i {
            rt.ids.push(audit_id(rt.next_id));
            rt.next_id += 1;
        }
        if rt.persisted.get(i) != Some(e)
            && let Ok(v) = serde_json::to_value(e)
        {
            rows.push(json!({"id": rt.ids[i], "value": v}));
        }
    }
    if rows.is_empty() {
        return;
    }
    if app.session.run("ai.audit.write", &json!({"rows": rows})).is_ok()
        && let Some(rt) = &mut app.ai.runtime
    {
        rt.persisted = snapshot;
    }
}

/// Rows of the journal whose exact text is still kept; with `older_than` days, only those past that age.
pub fn kept_texts(app: &ScriptApp, older_than: Option<u32>) -> usize {
    let Some(rt) = &app.ai.runtime else { return 0 };
    let cutoff = older_than.map(|d| storycraft_ai::audit::older_than_cutoff(d, now_secs()));
    let kept = |e: &&AuditEntry| matches!(e.sent_text, storycraft_ai::audit::SentText::Kept(_));
    rt.gateway.audit_snapshot().iter().filter(kept).filter(|e| cutoff.is_none_or(|c| e.at < c)).count()
}

/// Rows in the journal.
pub fn journal_len(app: &ScriptApp) -> usize {
    app.ai.runtime.as_ref().map_or(0, |rt| rt.gateway.audit_snapshot().len())
}

/// Erases the exact text of the rows older than `days` days, keeping the manifests.
pub fn purge_older(app: &mut ScriptApp, days: u32) -> usize {
    let n = app.ai.runtime.as_ref().map_or(0, |rt| rt.gateway.purge_older_than(days, now_secs()));
    sync_audit(app);
    n
}

/// Erases the exact text of every row of the journal, keeping the manifests.
pub fn purge_sent_text(app: &mut ScriptApp) -> usize {
    let n = app.ai.runtime.as_ref().map_or(0, |rt| rt.gateway.purge_sent_text(..));
    sync_audit(app);
    n
}

/// Erases the whole journal (AI-075): the canon is untouched.
pub fn erase_audit(app: &mut ScriptApp) {
    let stored: Vec<String> = app.session.side_rows(T_AUDIT).and_then(Result::ok).unwrap_or_default().into_iter().map(|(id, _)| id).collect();
    let Some(rt) = &mut app.ai.runtime else { return };
    rt.gateway.load_audit(Vec::new());
    (rt.persisted, rt.ids) = (Vec::new(), Vec::new());
    let _ = app.session.run("ai.audit.write", &json!({"remove": stored}));
}

/// Gives `scopes` to `key` for this project; saved in the settings when `remember`.
pub fn grant(app: &mut ScriptApp, key: ProviderKey, scopes: Vec<storycraft_ai::pack::Scope>, remember: bool) {
    let Some(rt) = &mut app.ai.runtime else { return };
    rt.grants.grant(key.clone(), scopes.clone());
    rt.gateway.set_grants(rt.grants.clone());
    if remember {
        app.prefs.ai.settings.grant(&rt.project_key, key, scopes);
    }
}

pub fn revoke(app: &mut ScriptApp, key: &ProviderKey) {
    let Some(rt) = &mut app.ai.runtime else { return };
    rt.grants.revoke(key);
    rt.gateway.set_grants(rt.grants.clone());
    app.prefs.ai.settings.revoke(&rt.project_key, key);
}

fn provider_of(app: &ScriptApp) -> Result<Arc<dyn AiProvider>, String> {
    let lang = app.prefs.appearance.language;
    #[cfg(feature = "test-hooks")]
    if let Some(p) = &app.ai.provider_override {
        return Ok(p.clone());
    }
    settings::provider(&app.prefs.ai).map_err(|why| lang.text(why).to_string())
}

/// Checks a request against everything the window knows and returns the job, or the reason it cannot go.
pub fn prepare(app: &mut ScriptApp, task: TaskKind, instruction: &str) -> Result<Job, String> {
    let lang = app.prefs.appearance.language;
    ensure(app);
    let rt = app.ai.runtime.as_ref().ok_or_else(|| pack::Refusal::NoProject.message(lang))?;
    let provider = provider_of(app)?;
    let info = provider.info();
    match rt.ceiling {
        AiCeiling::Off => return Err(lang.text("AI is off for this project. Allow it in Tools › AI › Project AI Mode.").into()),
        AiCeiling::LocalOnly if info.locality != Locality::Local => {
            return Err(lang.text("This project allows local providers only, and the chosen provider is not local.").into());
        }
        AiCeiling::LocalOnly | AiCeiling::Allowed => {}
    }
    if app.ai.inflight.len() >= MAX_IN_FLIGHT {
        return Err(lang.format("{n} requests are already running: wait for one to finish.", &[("n", MAX_IN_FLIGHT.to_string())]));
    }
    if instruction.trim().is_empty() {
        return Err(lang.text("Write what you want, or pick one of the requests.").into());
    }
    let sel = pack::selection(&app.session).map_err(|r| r.message(lang))?;
    let bible = app.session.bible().and_then(Result::ok);
    let context = pack::build(&app.session, &sel, &rt.document_id, bible.as_ref()).map_err(|r| r.message(lang))?;
    let request = AiRequest {
        request_id: new_request_id(app),
        task,
        instruction: instruction.trim().to_string(),
        pack: context,
        limits: RequestLimits { timeout: Duration::from_secs(u64::from(app.prefs.ai.timeout_secs)), ..RequestLimits::default() },
    };
    Ok(Job { request, provider, info, heading: sel.heading })
}

fn new_request_id(app: &mut ScriptApp) -> String {
    app.ai.seq += 1;
    format!("q{:x}{:02x}", now_secs(), app.ai.seq)
}

/// The scopes of `job` the author has not allowed for its exact provider: empty when nothing needs asking.
pub fn missing_consent(app: &ScriptApp, job: &Job) -> Vec<storycraft_ai::pack::Scope> {
    let Some(rt) = &app.ai.runtime else { return Vec::new() };
    if job.info.locality == Locality::Local {
        return Vec::new();
    }
    rt.grants.missing(&job.key(), &job.request.pack.scopes())
}

/// Sends the job to its provider on a worker thread. The gateway checks again: ceiling, consent, scene, budget.
pub fn start(app: &mut ScriptApp, job: Job) {
    let Some(rt) = &app.ai.runtime else { return };
    rt.gateway.roll_day(today(app));
    let (tx, rx) = std::sync::mpsc::channel();
    let (gateway, ctx) = (rt.gateway.clone(), app.ai.ctx.clone());
    let cancel = CancelToken::default();
    let worker = (job.provider.clone(), job.request.clone(), cancel.clone());
    std::thread::spawn(move || {
        let (provider, request, cancel) = worker;
        let _ = tx.send(gateway.run(&*provider, &request, &cancel));
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    });
    app.ai.inflight.push(InFlight {
        request_id: job.request.request_id.clone(),
        heading: job.heading,
        cancel,
        project_key: rt.project_key.clone(),
        rx,
        pack: job.request.pack,
        instruction: job.request.instruction,
        started: Instant::now(),
    });
    let lang = app.prefs.appearance.language;
    app.set_status(lang.text("Request sent. The text is not changed unless you accept a proposal."));
}

pub fn cancel_all(app: &mut ScriptApp) {
    for f in &app.ai.inflight {
        f.cancel.cancel();
    }
}

fn error_text(app: &ScriptApp, e: &GatewayError) -> String {
    let lang = app.prefs.appearance.language;
    match e {
        GatewayError::AiOff => lang.text("AI is off for this project.").into(),
        GatewayError::LocalOnly(_) => lang.text("This project allows local providers only.").into(),
        GatewayError::ConsentRequired(_) => lang.text("Consent is required before anything is sent.").into(),
        GatewayError::SceneBusy(_) => lang.text("A request is already running on this scene.").into(),
        GatewayError::Budget(b) => lang.format("Budget limit reached: {detail}", &[("detail", b.to_string())]),
        GatewayError::Provider(ProviderError::Cancelled) => lang.text("Request cancelled.").into(),
        GatewayError::Provider(ProviderError::Timeout) => lang.text("The provider did not answer in time.").into(),
        GatewayError::Provider(other) => lang.format("The provider failed: {detail}", &[("detail", other.to_string())]),
        GatewayError::Response(r) => lang.format("The answer was rejected: {detail}", &[("detail", r.to_string())]),
    }
}

fn finished(app: &mut ScriptApp, flight: InFlight, result: Result<Outcome, GatewayError>) {
    let lang = app.prefs.appearance.language;
    if app.ai.runtime.as_ref().map(|r| &r.project_key) != Some(&flight.project_key) {
        return;
    }
    match result {
        Err(e) => {
            let text = error_text(app, &e);
            app.set_status(text);
        }
        Ok(outcome) => {
            let rows = proposals::rows_of(&outcome.report.accepted, &flight.pack, &flight.instruction, now_secs());
            let payload: Vec<serde_json::Value> =
                rows.iter().filter_map(|(id, row)| serde_json::to_value(row).ok().map(|v| json!({"id": id, "value": v}))).collect();
            if !payload.is_empty() {
                if let Err(e) = app.session.run("ai.proposal.record", &json!({"rows": payload})) {
                    app.set_status(e.to_string());
                    return;
                }
                app.ai.view_gen += 1;
                app.ai.focus = rows.first().map(|(id, _)| id.clone());
            }
            let (n, rejected) = (rows.len(), outcome.report.rejected.len());
            let mut line = match (n, rejected) {
                (0, 0) => lang.text("The assistant had nothing to propose.").to_string(),
                (0, r) => lang.format(
                    "No usable proposal: {r} rejected ({why}).",
                    &[("r", r.to_string()), ("why", outcome.report.rejected.first().map(|x| x.reason.to_string()).unwrap_or_default())],
                ),
                (n, 0) => lang.count(n, "{n} proposal ready for review.", "{n} proposals ready for review."),
                (n, r) => lang.format("{n} proposals ready for review, {r} rejected.", &[("n", n.to_string()), ("r", r.to_string())]),
            };
            let hidden: usize = outcome.warnings.iter().map(|w| w.stripped_chars).sum();
            if hidden > 0 {
                line.push(' ');
                line.push_str(&lang.format("{n} hidden characters were removed from the copy that was sent.", &[("n", hidden.to_string())]));
            }
            app.set_status(line);
        }
    }
}

/// Per frame: collect answers, write what changed to the project, keep the window awake while a request runs.
pub fn poll(app: &mut ScriptApp) {
    if app.ai.inflight.is_empty() {
        return;
    }
    let mut done = Vec::new();
    for (i, f) in app.ai.inflight.iter().enumerate() {
        match f.rx.try_recv() {
            Ok(r) => done.push((i, r)),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                done.push((i, Err(GatewayError::Provider(ProviderError::Io("the request ended unexpectedly".into())))))
            }
        }
    }
    for (i, r) in done.into_iter().rev() {
        let flight = app.ai.inflight.remove(i);
        finished(app, flight, r);
    }
    sync_audit(app);
    if let Some(ctx) = &app.ai.ctx {
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
