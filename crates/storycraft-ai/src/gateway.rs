//! The single door to a provider: ceiling, consent, scene exclusion, budget and audit, then validation.
//!
//! Order matters: nothing reaches `AiProvider::complete` before every check passes, and the checks, the budget
//! reservation and the scene lock happen in one critical section so concurrent requests cannot race past them.

use std::collections::BTreeSet;
use std::ops::RangeBounds;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::audit::{AuditEntry, AuditLog, AuditPolicy, AuditResult, AuditSpan, Clock, SentText, SystemClock};
use crate::budget::{Budget, BudgetError};
use crate::consent::{Grants, ProviderKey};
use crate::pack::{PackWarning, Scope, estimate_tokens};
use crate::prompt::render_prompt;
use crate::proposal::{ResponseRejection, ValidationReport, validate};
use crate::provider::{AiProvider, AiRequest, CancelToken, Locality, ProviderError, ProviderInfo, is_retryable_status};
use crate::settings::AiCeiling;

/// Delay before the single automatic retry of an HTTP provider (ADR-005 star 14).
pub const DEFAULT_RETRY_DELAY: Duration = Duration::from_secs(2);

#[derive(Debug, thiserror::Error)]
pub enum GatewayError {
    #[error("AI is off for this project")]
    AiOff,
    #[error("local-only mode: provider {0} is not local")]
    LocalOnly(String),
    #[error("consent required for {0:?}")]
    ConsentRequired(Vec<Scope>),
    #[error("a request is already in flight on scene {0}")]
    SceneBusy(String),
    #[error(transparent)]
    Budget(#[from] BudgetError),
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error(transparent)]
    Response(#[from] ResponseRejection),
}

pub struct Outcome {
    pub report: ValidationReport,
    pub diagnostics: Vec<String>,
    /// Hidden characters removed from the sent copy, to show with the result (ADR-005 star 16).
    pub warnings: Vec<PackWarning>,
}

struct Inner {
    ceiling: AiCeiling,
    grants: Grants,
    budget: Option<Budget>,
    /// Highest budget epoch ever handed out, so a removed and re-created budget never reuses one.
    epoch_floor: u64,
    audit: AuditLog,
    audit_policy: AuditPolicy,
    retry_delay: Duration,
    in_flight: BTreeSet<String>,
}

impl Inner {
    fn preflight(
        &mut self,
        key: &ProviderKey,
        locality: Locality,
        request: &AiRequest,
        estimate: u64,
        first_attempt: bool,
    ) -> Result<u64, GatewayError> {
        match self.ceiling {
            AiCeiling::Off => return Err(GatewayError::AiOff),
            AiCeiling::LocalOnly if locality != Locality::Local => return Err(GatewayError::LocalOnly(key.provider_id.clone())),
            AiCeiling::LocalOnly | AiCeiling::Allowed => {}
        }
        // Nothing leaves the machine with a declared-local provider, so there is nothing to consent to.
        let missing = if locality == Locality::Local { Vec::new() } else { self.grants.missing(key, &request.pack.scopes()) };
        if !missing.is_empty() {
            return Err(GatewayError::ConsentRequired(missing));
        }
        if first_attempt && let Some(busy) = request.pack.exclusion_scenes().into_iter().find(|s| self.in_flight.contains(s)) {
            return Err(GatewayError::SceneBusy(busy));
        }
        match &mut self.budget {
            Some(budget) => Ok(budget.reserve(estimate)?),
            None => Ok(0),
        }
    }
}

/// Holds the scenes of an in-flight request and frees them when dropped, including when the provider panics.
struct SceneGuard<'a> {
    gateway: &'a Gateway,
    scenes: BTreeSet<String>,
}

impl Drop for SceneGuard<'_> {
    fn drop(&mut self) {
        self.gateway.lock().in_flight.retain(|s| !self.scenes.contains(s));
    }
}

struct Admission<'a> {
    index: usize,
    estimate: u64,
    budget_epoch: u64,
    guard: Option<SceneGuard<'a>>,
}

/// Thread-safe: several requests may be in flight, never two on the same scene (ADR-005 star 13).
pub struct Gateway {
    inner: Mutex<Inner>,
    clock: Arc<dyn Clock>,
}

impl Gateway {
    pub fn new(ceiling: AiCeiling) -> Self {
        let inner = Inner {
            ceiling,
            grants: Grants::default(),
            budget: None,
            epoch_floor: 0,
            audit: AuditLog::default(),
            audit_policy: AuditPolicy::default(),
            retry_delay: DEFAULT_RETRY_DELAY,
            in_flight: BTreeSet::new(),
        };
        Self { inner: Mutex::new(inner), clock: Arc::new(SystemClock) }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_ceiling(&self, ceiling: AiCeiling) {
        self.lock().ceiling = ceiling;
    }

    pub fn set_grants(&self, grants: Grants) {
        self.lock().grants = grants;
    }

    pub fn grant(&self, key: ProviderKey, scopes: impl IntoIterator<Item = Scope>) {
        self.lock().grants.grant(key, scopes);
    }

    pub fn revoke(&self, key: &ProviderKey) {
        self.lock().grants.revoke(key);
    }

    pub fn set_budget(&self, budget: Option<Budget>) {
        let mut inner = self.lock();
        let next = inner.budget.as_ref().map_or(0, Budget::epoch).max(inner.epoch_floor) + 1;
        inner.epoch_floor = next;
        inner.budget = budget.map(|mut b| {
            b.set_epoch(next);
            b
        });
    }

    /// Rolls the daily counters when `day` differs from the last one (see `Budget::roll_to`).
    pub fn roll_day(&self, day: i64) {
        if let Some(budget) = &mut self.lock().budget {
            budget.roll_to(day);
        }
    }

    pub fn budget_snapshot(&self) -> Option<Budget> {
        self.lock().budget.clone()
    }

    pub fn set_audit_policy(&self, policy: AuditPolicy) {
        self.lock().audit_policy = policy;
    }

    pub fn set_retry_delay(&self, delay: Duration) {
        self.lock().retry_delay = delay;
    }

    pub fn audit_snapshot(&self) -> Vec<AuditEntry> {
        self.lock().audit.entries().to_vec()
    }

    /// Replaces the journal by rows read back from the project (the persisted audit of an opened project).
    pub fn load_audit(&self, entries: Vec<AuditEntry>) {
        self.lock().audit = AuditLog::from_entries(entries);
    }

    /// Erases the exact sent text of the rows in `range` (unix seconds), keeping every manifest.
    pub fn purge_sent_text(&self, range: impl RangeBounds<i64>) -> usize {
        self.lock().audit.purge_sent_text(range)
    }

    /// Erases the exact sent text of the rows older than `days` days at `now` (D-016), keeping every manifest.
    pub fn purge_older_than(&self, days: u32, now: i64) -> usize {
        self.lock().audit.purge_older_than(days, now)
    }

    pub fn run(&self, provider: &dyn AiProvider, request: &AiRequest, cancel: &CancelToken) -> Result<Outcome, GatewayError> {
        let info = provider.info();
        let payload = render_prompt(request);
        let mut attempt: u8 = 1;
        let mut _scene_guard = None;
        let mut first_error: Option<ProviderError> = None;
        loop {
            let admission = match self.admit(&info, request, &payload, attempt) {
                Ok(admission) => admission,
                Err(refusal) => return Err(first_error.map_or(refusal, GatewayError::Provider)),
            };
            _scene_guard = _scene_guard.or(admission.guard);
            match provider.complete(request, cancel) {
                Ok(output) => return self.finish(admission.index, (admission.estimate, admission.budget_epoch), request, &info, output),
                Err(error) => {
                    self.set_result(admission.index, AuditResult::Failed(error.to_string()));
                    let retry = matches!(error, ProviderError::HttpStatus(status) if is_retryable_status(status));
                    if !(retry && attempt == 1) {
                        return Err(error.into());
                    }
                    if !self.wait_for_retry(cancel) {
                        return Err(ProviderError::Cancelled.into());
                    }
                    attempt = 2;
                    first_error = Some(error);
                }
            }
        }
    }

    /// Sleeps the retry delay in small steps; false when the author cancelled meanwhile.
    fn wait_for_retry(&self, cancel: &CancelToken) -> bool {
        let deadline = Instant::now() + self.lock().retry_delay;
        while Instant::now() < deadline {
            if cancel.is_cancelled() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        !cancel.is_cancelled()
    }

    fn admit(&self, info: &ProviderInfo, request: &AiRequest, payload: &str, attempt: u8) -> Result<Admission<'_>, GatewayError> {
        let key = ProviderKey { provider_id: info.provider_id.clone(), model: info.model.clone(), endpoint: info.endpoint.clone() };
        let mut entry = self.entry_for(info, request, payload, attempt);
        let estimate = entry.estimated_tokens;
        let mut inner = self.lock();
        let budget_epoch = match inner.preflight(&key, info.locality, request, estimate, attempt == 1) {
            Ok(epoch) => epoch,
            Err(refusal) => {
                entry.result = AuditResult::Refused(refusal.to_string());
                inner.audit.push(entry);
                return Err(refusal);
            }
        };
        if inner.audit_policy.keep_sent_text {
            entry.sent_text = SentText::Kept(payload.to_string());
        }
        let index = inner.audit.push(entry);
        let scenes = request.pack.exclusion_scenes();
        let guard = (attempt == 1).then(|| {
            inner.in_flight.extend(scenes.iter().cloned());
            SceneGuard { gateway: self, scenes }
        });
        Ok(Admission { index, estimate, budget_epoch, guard })
    }

    fn entry_for(&self, info: &ProviderInfo, request: &AiRequest, payload: &str, attempt: u8) -> AuditEntry {
        AuditEntry {
            request_id: request.request_id.clone(),
            attempt,
            at: self.clock.now_unix_secs(),
            provider_id: info.provider_id.clone(),
            model: info.model.clone(),
            endpoint: info.endpoint.clone(),
            locality: info.locality,
            scopes: request.pack.scopes(),
            spans: request.pack.spans.iter().map(|s| AuditSpan { source: s.source.clone(), role: s.role, text_hash: s.text_hash.clone() }).collect(),
            warnings: request.pack.warnings.clone(),
            bytes: payload.len(),
            estimated_tokens: estimate_tokens(payload.len()),
            payload_sha256: hex(&Sha256::digest(payload.as_bytes())),
            sent_text: SentText::NotRecorded,
            result: AuditResult::Sent,
            usage: None,
            denied_tool_requests: 0,
        }
    }

    fn set_result(&self, index: usize, result: AuditResult) {
        if let Some(entry) = self.lock().audit.entry_mut(index) {
            entry.result = result;
        }
    }

    fn finish(
        &self,
        index: usize,
        reservation: (u64, u64),
        request: &AiRequest,
        info: &ProviderInfo,
        output: crate::provider::ProviderOutput,
    ) -> Result<Outcome, GatewayError> {
        {
            let mut inner = self.lock();
            if let Some(budget) = &mut inner.budget {
                budget.settle(reservation.0, reservation.1, output.usage.as_ref());
            }
            if let Some(entry) = inner.audit.entry_mut(index) {
                entry.usage = output.usage.clone();
                entry.denied_tool_requests = output.denied_tool_requests;
            }
        }
        match validate(request, &output.response, info) {
            Ok(report) => {
                self.set_result(index, AuditResult::Done { accepted: report.accepted.len(), rejected: report.rejected.len() });
                Ok(Outcome { report, diagnostics: output.diagnostics, warnings: request.pack.warnings.clone() })
            }
            Err(e) => {
                self.set_result(index, AuditResult::Failed(e.to_string()));
                Err(e.into())
            }
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
