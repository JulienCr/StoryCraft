//! The single door to a provider: local-only mode, per-scope consent, budget, audit, then validation.
//! Order matters: nothing reaches `AiProvider::complete` before the first three checks pass.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};

use crate::pack::{Scope, SourceRef, SpanRole, estimate_tokens};
use crate::prompt::render_prompt;
use crate::proposal::{ResponseRejection, ValidationReport, validate};
use crate::provider::{AiProvider, AiRequest, CancelToken, Locality, ProviderError, Usage};

/// A consent is bound to the exact provider and model: changing either asks again (AI-064).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProviderKey {
    pub provider_id: String,
    pub model: String,
}

#[derive(Debug, Clone, Default)]
pub struct Consent {
    /// Project ceiling: when set, only `Locality::Local` providers may run.
    pub local_only: bool,
    grants: BTreeMap<ProviderKey, BTreeSet<Scope>>,
}

impl Consent {
    pub fn grant(&mut self, key: ProviderKey, scopes: impl IntoIterator<Item = Scope>) {
        self.grants.entry(key).or_default().extend(scopes);
    }

    pub fn revoke(&mut self, key: &ProviderKey) {
        self.grants.remove(key);
    }

    fn missing(&self, key: &ProviderKey, wanted: &BTreeSet<Scope>) -> Vec<Scope> {
        let granted = self.grants.get(key);
        wanted.iter().copied().filter(|s| !granted.is_some_and(|g| g.contains(s))).collect()
    }
}

#[derive(Debug, Clone)]
pub struct Budget {
    pub max_tokens_per_request: u64,
    pub max_requests_per_day: u32,
    pub max_tokens_per_day: u64,
    used_requests: u32,
    used_tokens: u64,
}

impl Budget {
    pub fn new(max_tokens_per_request: u64, max_requests_per_day: u32, max_tokens_per_day: u64) -> Self {
        Self { max_tokens_per_request, max_requests_per_day, max_tokens_per_day, used_requests: 0, used_tokens: 0 }
    }

    fn check(&self, estimate: u64) -> Result<(), BudgetError> {
        if estimate > self.max_tokens_per_request {
            return Err(BudgetError::RequestTooLarge { estimate, max: self.max_tokens_per_request });
        }
        if self.used_requests >= self.max_requests_per_day {
            return Err(BudgetError::DailyRequests { max: self.max_requests_per_day });
        }
        if self.used_tokens + estimate > self.max_tokens_per_day {
            return Err(BudgetError::DailyTokens { max: self.max_tokens_per_day });
        }
        Ok(())
    }

    pub fn used_requests(&self) -> u32 {
        self.used_requests
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BudgetError {
    #[error("estimated {estimate} tokens, per-request cap is {max}")]
    RequestTooLarge { estimate: u64, max: u64 },
    #[error("daily request cap of {max} reached")]
    DailyRequests { max: u32 },
    #[error("daily token cap of {max} would be exceeded")]
    DailyTokens { max: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditResult {
    Refused(String),
    Sent,
    Done { accepted: usize, rejected: usize },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditSpan {
    pub source: SourceRef,
    pub role: SpanRole,
    pub text_hash: String,
}

/// What left the machine, user-visible. Holds ids, hashes and counts: never a secret, never stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub request_id: String,
    pub provider_id: String,
    pub model: String,
    pub locality: Locality,
    pub scopes: BTreeSet<Scope>,
    pub spans: Vec<AuditSpan>,
    pub bytes: usize,
    pub estimated_tokens: u64,
    pub payload_sha256: String,
    pub result: AuditResult,
    pub usage: Option<Usage>,
    pub denied_tool_requests: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum GatewayError {
    #[error("local-only mode: provider {0} is not local")]
    LocalOnly(String),
    #[error("consent required for {0:?}")]
    ConsentRequired(Vec<Scope>),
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
}

#[derive(Debug, Default)]
pub struct Gateway {
    pub consent: Consent,
    pub budget: Option<Budget>,
    pub audit: Vec<AuditEntry>,
}

impl Gateway {
    pub fn run(&mut self, provider: &dyn AiProvider, request: &AiRequest, cancel: &CancelToken) -> Result<Outcome, GatewayError> {
        let info = provider.info();
        let key = ProviderKey { provider_id: info.provider_id.clone(), model: info.model.clone() };
        let scopes = request.pack.scopes();
        let payload = render_prompt(request);
        let mut entry = AuditEntry {
            request_id: request.request_id.clone(),
            provider_id: info.provider_id.clone(),
            model: info.model.clone(),
            locality: info.locality,
            scopes: scopes.clone(),
            spans: request.pack.spans.iter().map(|s| AuditSpan { source: s.source.clone(), role: s.role, text_hash: s.text_hash.clone() }).collect(),
            bytes: payload.len(),
            estimated_tokens: estimate_tokens(payload.len()),
            payload_sha256: hex(&Sha256::digest(payload.as_bytes())),
            result: AuditResult::Sent,
            usage: None,
            denied_tool_requests: 0,
        };

        if let Err(e) = self.preflight(&key, info.locality, &scopes, entry.estimated_tokens) {
            entry.result = AuditResult::Refused(e.to_string());
            self.audit.push(entry);
            return Err(e);
        }
        if let Some(budget) = &mut self.budget {
            budget.used_requests += 1;
            budget.used_tokens += entry.estimated_tokens;
        }
        self.audit.push(entry);
        let index = self.audit.len() - 1;

        let output = match provider.complete(request, cancel) {
            Ok(o) => o,
            Err(e) => {
                self.audit[index].result = AuditResult::Failed(e.to_string());
                return Err(e.into());
            }
        };
        self.audit[index].usage = output.usage.clone();
        self.audit[index].denied_tool_requests = output.denied_tool_requests;
        match validate(request, &output.response, &info) {
            Ok(report) => {
                self.audit[index].result = AuditResult::Done { accepted: report.accepted.len(), rejected: report.rejected.len() };
                Ok(Outcome { report, diagnostics: output.diagnostics })
            }
            Err(e) => {
                self.audit[index].result = AuditResult::Failed(e.to_string());
                Err(e.into())
            }
        }
    }

    fn preflight(&self, key: &ProviderKey, locality: Locality, scopes: &BTreeSet<Scope>, estimate: u64) -> Result<(), GatewayError> {
        if self.consent.local_only && locality != Locality::Local {
            return Err(GatewayError::LocalOnly(key.provider_id.clone()));
        }
        // Nothing leaves the machine with a declared-local provider, so there is nothing to consent to.
        let missing = if locality == Locality::Local { Vec::new() } else { self.consent.missing(key, scopes) };
        if !missing.is_empty() {
            return Err(GatewayError::ConsentRequired(missing));
        }
        if let Some(budget) = &self.budget {
            budget.check(estimate)?;
        }
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
