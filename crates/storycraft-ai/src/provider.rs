//! The `AiProvider` contract: a bounded request in, an untrusted structured answer out.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::pack::ContextPack;
use crate::wire::WireResponse;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    /// Targeted rewrite: may return anchored patches (AI-013).
    Rewrite,
    /// Analysis: never returns a patch (AI-033).
    Analysis,
}

/// AI-064: `Local` only when inference and all processing stay on the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Locality {
    Local,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    pub provider_id: String,
    pub model: String,
    /// Service endpoint of an HTTP provider; part of the consent key (AI-064). `None` for a process.
    pub endpoint: Option<String>,
    pub locality: Locality,
}

#[derive(Debug, Clone, Copy)]
pub struct RequestLimits {
    pub timeout: Duration,
    pub max_output_bytes: usize,
}

impl Default for RequestLimits {
    /// Proposed values, not measured.
    fn default() -> Self {
        Self { timeout: Duration::from_secs(120), max_output_bytes: 256 * 1024 }
    }
}

#[derive(Debug, Clone)]
pub struct AiRequest {
    pub request_id: String,
    pub task: TaskKind,
    /// The author's own instruction, typed in the UI. The only trusted text of the request.
    pub instruction: String,
    pub pack: ContextPack,
    pub limits: RequestLimits,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

pub struct ProviderOutput {
    pub response: WireResponse,
    pub usage: Option<Usage>,
    /// Facts the adapter observed (for example denied tool requests). Shown in advanced diagnostics only.
    pub diagnostics: Vec<String>,
    /// Number of tool requests the backend denied; audited as an injection signal.
    pub denied_tool_requests: usize,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum ProviderError {
    #[error("provider unavailable: {0}")]
    Unavailable(String),
    #[error("could not start the provider: {0}")]
    SpawnFailed(String),
    #[error("the provider did not answer within the time limit")]
    Timeout,
    #[error("cancelled by the author")]
    Cancelled,
    #[error("the provider exited with status {code:?}")]
    CliFailed { code: Option<i32>, stderr_excerpt: String },
    /// An HTTP provider answered with this status. Only 429 and 5xx are retried, once (ADR-005, star 14).
    #[error("the provider answered with HTTP status {0}")]
    HttpStatus(u16),
    #[error("the provider reported an error: {0}")]
    ReportedError(String),
    #[error("malformed provider output: {0}")]
    MalformedOutput(String),
    #[error("provider output exceeded {limit} bytes")]
    OutputTooLarge { limit: usize },
    #[error("i/o error: {0}")]
    Io(String),
}

#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// An adapter around one model backend. It never sees the document and never applies anything.
pub trait AiProvider: Send + Sync {
    fn info(&self) -> ProviderInfo;

    /// Blocking call. Must honour `cancel` and `request.limits`.
    fn complete(&self, request: &AiRequest, cancel: &CancelToken) -> Result<ProviderOutput, ProviderError>;
}

/// Statuses worth one automatic retry: rate limit and server errors (ADR-005, star 14).
pub fn is_retryable_status(status: u16) -> bool {
    status == 429 || (500..=599).contains(&status)
}
