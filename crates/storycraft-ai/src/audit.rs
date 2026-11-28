//! Local audit journal (ADR-005 decision 9, star 7): one row per attempt, the exact sent text kept until purged.
//!
//! A row is a manifest (ids, hashes, counts) plus, optionally, the exact payload. Purging erases the payload and
//! never the manifest, which with its SHA-256 still tells what left the machine. Never holds a key or full stderr.

use std::collections::BTreeSet;
use std::ops::RangeBounds;

use serde::{Deserialize, Serialize};

use crate::pack::{PackWarning, Scope, SourceRef, SpanRole};
use crate::provider::{Locality, Usage};

/// Application setting (star 7). The default keeps the exact text for as long as the project exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPolicy {
    /// `false` keeps only the manifest: new rows never record the sent text.
    pub keep_sent_text: bool,
}

impl Default for AuditPolicy {
    fn default() -> Self {
        Self { keep_sent_text: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditResult {
    Refused(String),
    Sent,
    Done { accepted: usize, rejected: usize },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditSpan {
    pub source: SourceRef,
    pub role: SpanRole,
    /// Hash of the real text of the source, as recorded in the pack.
    pub text_hash: String,
}

/// What became of the exact payload of a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SentText {
    Kept(String),
    /// Erased on request; the manifest and `payload_sha256` remain.
    Purged,
    /// Never recorded: the request was refused (nothing left) or the policy keeps the manifest only.
    NotRecorded,
}

/// What was sent, user-visible. Holds ids, hashes and counts: never a secret, never stderr.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub request_id: String,
    /// 1 for the first attempt, 2 for the single automatic retry.
    pub attempt: u8,
    /// Unix seconds, from the gateway clock.
    pub at: i64,
    pub provider_id: String,
    pub model: String,
    pub endpoint: Option<String>,
    pub locality: Locality,
    pub scopes: BTreeSet<Scope>,
    pub spans: Vec<AuditSpan>,
    /// Hidden characters removed from the sent copy (ADR-005 star 16), per span.
    pub warnings: Vec<PackWarning>,
    pub bytes: usize,
    pub estimated_tokens: u64,
    pub payload_sha256: String,
    pub sent_text: SentText,
    pub result: AuditResult,
    pub usage: Option<Usage>,
    pub denied_tool_requests: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditLog {
    entries: Vec<AuditEntry>,
}

impl AuditLog {
    /// Rebuilds a journal from persisted rows.
    pub fn from_entries(entries: Vec<AuditEntry>) -> Self {
        Self { entries }
    }

    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }

    /// Appends a row and returns its index, stable for the life of the log (purging never removes a row).
    pub fn push(&mut self, entry: AuditEntry) -> usize {
        self.entries.push(entry);
        self.entries.len() - 1
    }

    /// Erases the exact sent text of the rows strictly older than `days` days at `now` (unix seconds), D-016.
    pub fn purge_older_than(&mut self, days: u32, now: i64) -> usize {
        self.purge_sent_text(..older_than_cutoff(days, now))
    }

    pub fn entry_mut(&mut self, index: usize) -> Option<&mut AuditEntry> {
        self.entries.get_mut(index)
    }

    /// Erases the exact sent text of the rows whose time falls in `range` (unix seconds) and returns how many
    /// were erased. Every manifest stays. `purge_older_than` is the thin wrapper the product uses (D-016).
    pub fn purge_sent_text(&mut self, range: impl RangeBounds<i64>) -> usize {
        let mut purged = 0;
        for entry in self.entries.iter_mut().filter(|e| range.contains(&e.at)) {
            if matches!(entry.sent_text, SentText::Kept(_)) {
                entry.sent_text = SentText::Purged;
                purged += 1;
            }
        }
        purged
    }
}

/// Cutoff of "older than `days` days" at `now`: a row exactly `days` days old is not older, so it is kept.
pub fn older_than_cutoff(days: u32, now: i64) -> i64 {
    now.saturating_sub(i64::from(days) * 86_400)
}

/// Source of the row timestamps.
pub trait Clock: Send + Sync {
    fn now_unix_secs(&self) -> i64;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_secs(&self) -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
    }
}
