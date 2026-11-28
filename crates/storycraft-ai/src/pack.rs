//! Bounded context pack (AI-004, AI-040, AI-041): every span carries its source ids and a per-request alias.
//!
//! The text sent to the model is a sanitized copy: hidden characters are removed from it (ADR-005, star 16) and the
//! span keeps the offset table needed to map a range of the copy back onto the real text.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::doc::{Doc, text_hash};

/// Consent class of a span: what kind of project content leaves the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Selection,
    Scene,
    /// An act, an episode, the whole work or the series.
    Work,
    Bible,
    Notes,
    PrivateNotes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanRole {
    /// The only role a proposal may edit.
    Target,
    Neighbour,
    Canon,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub document_id: String,
    pub scene_id: String,
    pub block_id: String,
}

/// Where hidden characters were removed from a sent copy: `(offset in the copy, bytes removed there)`, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OffsetMap {
    removed: Vec<(usize, usize)>,
}

impl OffsetMap {
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty()
    }

    /// Real byte range of the range `start..end` of the sent copy, or `None` when it is empty or covers a removed
    /// character. A removal on either border is outside the range: the real range stops at the kept characters.
    pub fn to_real(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        if start >= end {
            return None;
        }
        let start_shift: usize = self.removed.iter().filter(|(at, _)| *at <= start).map(|(_, n)| n).sum();
        let end_shift: usize = self.removed.iter().filter(|(at, _)| *at < end).map(|(_, n)| n).sum();
        (start_shift == end_shift).then_some((start + start_shift, end + end_shift))
    }
}

/// Hidden or reordering characters (ADR-005 decision 7): Unicode tags, zero-width characters and invisible operators,
/// bidi marks, overrides and isolates, BOM.
pub fn is_hidden_control(c: char) -> bool {
    matches!(c,
        '\u{E0000}'..='\u{E007F}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{061C}'
        | '\u{FEFF}')
}

/// True when the text holds a hidden character. Model output containing one is refused.
pub fn has_hidden_controls(text: &str) -> bool {
    text.chars().any(is_hidden_control)
}

/// The copy of `text` without hidden characters, the table to map it back, and the number of characters removed.
pub fn strip_hidden(text: &str) -> (String, OffsetMap, usize) {
    let mut out = String::with_capacity(text.len());
    let mut removed: Vec<(usize, usize)> = Vec::new();
    let mut count = 0;
    for c in text.chars() {
        if !is_hidden_control(c) {
            out.push(c);
            continue;
        }
        count += 1;
        match removed.last_mut() {
            Some((at, bytes)) if *at == out.len() => *bytes += c.len_utf8(),
            _ => removed.push((out.len(), c.len_utf8())),
        }
    }
    (out, OffsetMap { removed }, count)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Per-request alias (`S1`, `S2`, ...): the only handle the model can cite or target.
    pub alias: String,
    pub role: SpanRole,
    pub scope: Scope,
    pub source: SourceRef,
    /// The sent copy, without hidden characters. Citations and anchors are searched here.
    pub text: String,
    /// Hash of the REAL text, not of the sent copy: staleness is judged against the document.
    pub text_hash: String,
    pub offsets: OffsetMap,
    pub stripped_chars: usize,
}

/// A visible notice that hidden characters were removed from the copy of a span (shown before sending, audited).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackWarning {
    pub alias: String,
    pub source: SourceRef,
    pub stripped_chars: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextPack {
    pub base_revision: u64,
    pub spans: Vec<Span>,
    pub warnings: Vec<PackWarning>,
}

impl ContextPack {
    pub fn span(&self, alias: &str) -> Option<&Span> {
        self.spans.iter().find(|s| s.alias == alias)
    }

    pub fn total_bytes(&self) -> usize {
        self.spans.iter().map(|s| s.text.len()).sum()
    }

    pub fn scopes(&self) -> BTreeSet<Scope> {
        self.spans.iter().map(|s| s.scope).collect()
    }

    /// Scenes a request occupies (ADR-005 star 13): the scenes of its targets, or, for a request without
    /// target, every scene of its pack. Two requests may not be in flight on a common scene.
    pub fn exclusion_scenes(&self) -> BTreeSet<String> {
        let targets: BTreeSet<String> = self.spans.iter().filter(|s| s.role == SpanRole::Target).map(|s| s.source.scene_id.clone()).collect();
        if !targets.is_empty() {
            return targets;
        }
        self.spans.iter().filter(|s| !s.source.scene_id.is_empty()).map(|s| s.source.scene_id.clone()).collect()
    }

    /// Rough upper-leaning estimate for French prose; always shown as an estimate (AI-063).
    pub fn estimated_tokens(&self) -> u64 {
        estimate_tokens(self.total_bytes())
    }
}

/// Token estimate for an outgoing payload of `bytes` bytes (same rough rule as the pack estimate).
pub fn estimate_tokens(bytes: usize) -> u64 {
    (bytes as u64).div_ceil(3)
}

#[derive(Debug, Clone, Copy)]
pub struct PackLimits {
    pub max_spans: usize,
    pub max_bytes: usize,
}

impl Default for PackLimits {
    /// Proposed values, not measured.
    fn default() -> Self {
        Self { max_spans: 40, max_bytes: 48 * 1024 }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PackError {
    #[error("unknown block {0}")]
    UnknownBlock(String),
    #[error("context too large: {bytes} bytes (limit {max}); narrow the selection instead of truncating")]
    TooLarge { bytes: usize, max: usize },
    #[error("too many spans: {count} (limit {max})")]
    TooManySpans { count: usize, max: usize },
}

pub struct PackBuilder<'a> {
    doc: &'a Doc,
    limits: PackLimits,
    spans: Vec<Span>,
}

impl<'a> PackBuilder<'a> {
    pub fn new(doc: &'a Doc, limits: PackLimits) -> Self {
        Self { doc, limits, spans: Vec::new() }
    }

    pub fn target(self, block_id: &str) -> Result<Self, PackError> {
        self.block(block_id, SpanRole::Target, Scope::Selection)
    }

    pub fn neighbour(self, block_id: &str) -> Result<Self, PackError> {
        self.block(block_id, SpanRole::Neighbour, Scope::Scene)
    }

    /// A passage of a wider extent than the scene (act, episode, work, series), read-only for the model.
    pub fn work_passage(self, block_id: &str) -> Result<Self, PackError> {
        self.block(block_id, SpanRole::Neighbour, Scope::Work)
    }

    /// A canonical fact of the bible, identified by the caller's own ids.
    pub fn bible_fact(mut self, source: SourceRef, text: &str) -> Self {
        self.push(SpanRole::Canon, Scope::Bible, source, text);
        self
    }

    /// An ordinary note of the author.
    pub fn note(mut self, source: SourceRef, text: &str) -> Self {
        self.push(SpanRole::Note, Scope::Notes, source, text);
        self
    }

    /// A private note of the author (ADR-005 star 11): sent like any other note, under the ceiling and a grant.
    pub fn private_note(mut self, source: SourceRef, text: &str) -> Self {
        self.push(SpanRole::Note, Scope::PrivateNotes, source, text);
        self
    }

    fn block(mut self, block_id: &str, role: SpanRole, scope: Scope) -> Result<Self, PackError> {
        let block = self.doc.block(block_id).ok_or_else(|| PackError::UnknownBlock(block_id.to_string()))?;
        let source = SourceRef { document_id: self.doc.document_id.clone(), scene_id: block.scene_id.clone(), block_id: block.block_id.clone() };
        self.push(role, scope, source, &block.text);
        Ok(self)
    }

    fn push(&mut self, role: SpanRole, scope: Scope, source: SourceRef, real_text: &str) {
        let alias = format!("S{}", self.spans.len() + 1);
        let (text, offsets, stripped_chars) = strip_hidden(real_text);
        let text_hash = text_hash(real_text);
        self.spans.push(Span { alias, role, scope, source, text, text_hash, offsets, stripped_chars });
    }

    pub fn build(self) -> Result<ContextPack, PackError> {
        let warnings = self
            .spans
            .iter()
            .filter(|s| s.stripped_chars > 0)
            .map(|s| PackWarning { alias: s.alias.clone(), source: s.source.clone(), stripped_chars: s.stripped_chars })
            .collect();
        let pack = ContextPack { base_revision: self.doc.revision, spans: self.spans, warnings };
        if pack.spans.len() > self.limits.max_spans {
            return Err(PackError::TooManySpans { count: pack.spans.len(), max: self.limits.max_spans });
        }
        if pack.total_bytes() > self.limits.max_bytes {
            return Err(PackError::TooLarge { bytes: pack.total_bytes(), max: self.limits.max_bytes });
        }
        Ok(pack)
    }
}
