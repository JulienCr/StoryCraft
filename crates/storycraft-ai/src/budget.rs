//! Budget (ADR-005 decision 8): per-request and daily caps, checked before sending and reserved atomically.

use crate::provider::Usage;

#[derive(Debug, Clone)]
pub struct Budget {
    pub max_tokens_per_request: u64,
    pub max_requests_per_day: u32,
    pub max_tokens_per_day: u64,
    used_requests: u32,
    used_tokens: u64,
    day: Option<i64>,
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

impl Budget {
    pub fn new(max_tokens_per_request: u64, max_requests_per_day: u32, max_tokens_per_day: u64) -> Self {
        Self { max_tokens_per_request, max_requests_per_day, max_tokens_per_day, used_requests: 0, used_tokens: 0, day: None }
    }

    /// Checks the caps and, only when they all hold, counts the request. The caller holds the gateway lock, so two
    /// concurrent requests can never both pass on the same remaining quota.
    pub fn reserve(&mut self, estimate: u64) -> Result<(), BudgetError> {
        if estimate > self.max_tokens_per_request {
            return Err(BudgetError::RequestTooLarge { estimate, max: self.max_tokens_per_request });
        }
        if self.used_requests >= self.max_requests_per_day {
            return Err(BudgetError::DailyRequests { max: self.max_requests_per_day });
        }
        if self.used_tokens.saturating_add(estimate) > self.max_tokens_per_day {
            return Err(BudgetError::DailyTokens { max: self.max_tokens_per_day });
        }
        self.used_requests += 1;
        self.used_tokens += estimate;
        Ok(())
    }

    /// Replaces the reserved estimate by the real count once the provider reports it (input plus output tokens).
    pub fn settle(&mut self, estimate: u64, usage: Option<&Usage>) {
        if let Some(Usage { input_tokens: Some(input), output_tokens: Some(output) }) = usage {
            self.used_tokens = self.used_tokens.saturating_sub(estimate).saturating_add(input.saturating_add(*output));
        }
    }

    /// Starts a new day: the counters reset when `day` differs from the last one seen. `day` is any number that
    /// changes at the author's local midnight (the caller owns the time zone).
    pub fn roll_to(&mut self, day: i64) {
        if self.day.is_some_and(|last| last != day) {
            self.used_requests = 0;
            self.used_tokens = 0;
        }
        self.day = Some(day);
    }

    pub fn used_requests(&self) -> u32 {
        self.used_requests
    }

    pub fn used_tokens(&self) -> u64 {
        self.used_tokens
    }
}
