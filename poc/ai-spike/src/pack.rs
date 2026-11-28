//! Bounded context pack (AI-004, AI-040, AI-041): every span carries its source ids and a per-request alias.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::doc::{Doc, text_hash};

/// Consent class of a span: what kind of project content leaves the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Selection,
    Scene,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Per-request alias (`S1`, `S2`, ...): the only handle the model can cite or target.
    pub alias: String,
    pub role: SpanRole,
    pub scope: Scope,
    pub source: SourceRef,
    pub text: String,
    pub text_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextPack {
    pub base_revision: u64,
    pub spans: Vec<Span>,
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
    #[error("block {0} contains hidden control characters (tags, zero-width or bidi controls)")]
    HiddenCharacters(String),
}

/// True for characters that hide or reorder text: Unicode tags, zero-width and invisible operators, bidi marks,
/// overrides and isolates, BOM. Refused in both directions; a ZWJ emoji sequence in a block is refused too (ADR-005).
pub fn has_hidden_controls(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c,
            '\u{E0000}'..='\u{E007F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{061C}'
            | '\u{FEFF}')
    })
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

    /// A bible fact or a note, identified by the caller's own ids (not a script block).
    pub fn extra(mut self, role: SpanRole, scope: Scope, source: SourceRef, text: &str) -> Result<Self, PackError> {
        if has_hidden_controls(text) {
            return Err(PackError::HiddenCharacters(source.block_id));
        }
        self.push(role, scope, source, text.to_string());
        Ok(self)
    }

    fn block(mut self, block_id: &str, role: SpanRole, scope: Scope) -> Result<Self, PackError> {
        let block = self.doc.block(block_id).ok_or_else(|| PackError::UnknownBlock(block_id.to_string()))?;
        if has_hidden_controls(&block.text) {
            return Err(PackError::HiddenCharacters(block_id.to_string()));
        }
        let source = SourceRef { document_id: self.doc.document_id.clone(), scene_id: block.scene_id.clone(), block_id: block.block_id.clone() };
        self.push(role, scope, source, block.text.clone());
        Ok(self)
    }

    fn push(&mut self, role: SpanRole, scope: Scope, source: SourceRef, text: String) {
        let alias = format!("S{}", self.spans.len() + 1);
        let text_hash = text_hash(&text);
        self.spans.push(Span { alias, role, scope, source, text, text_hash });
    }

    pub fn build(self) -> Result<ContextPack, PackError> {
        let pack = ContextPack { base_revision: self.doc.revision, spans: self.spans };
        if pack.spans.len() > self.limits.max_spans {
            return Err(PackError::TooManySpans { count: pack.spans.len(), max: self.limits.max_spans });
        }
        if pack.total_bytes() > self.limits.max_bytes {
            return Err(PackError::TooLarge { bytes: pack.total_bytes(), max: self.limits.max_bytes });
        }
        Ok(pack)
    }
}
