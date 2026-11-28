//! Simulated provider: a closure answers with raw text, parsed by the same strict wire parser as real adapters.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::provider::{AiProvider, AiRequest, CancelToken, ProviderError, ProviderInfo, ProviderOutput};
use crate::wire::WireResponse;

type Responder = Box<dyn Fn(&AiRequest) -> Result<String, ProviderError> + Send + Sync>;

pub struct SimulatedProvider {
    info: ProviderInfo,
    responder: Responder,
    calls: AtomicUsize,
}

impl SimulatedProvider {
    pub fn new(info: ProviderInfo, responder: impl Fn(&AiRequest) -> Result<String, ProviderError> + Send + Sync + 'static) -> Self {
        Self { info, responder: Box::new(responder), calls: AtomicUsize::new(0) }
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl AiProvider for SimulatedProvider {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    fn complete(&self, request: &AiRequest, cancel: &CancelToken) -> Result<ProviderOutput, ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let text = (self.responder)(request)?;
        Ok(ProviderOutput { response: WireResponse::parse(&text)?, usage: None, diagnostics: Vec::new(), denied_tool_requests: 0 })
    }
}
