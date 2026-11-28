//! Output to proposal pipeline: wire answer in, anchored proposals and named rejections out.
//! The model never supplies an offset: the byte range is computed here from a verbatim quote.

use crate::pack::{ContextPack, SourceRef, SpanRole, has_hidden_controls};
use crate::provider::{AiRequest, ProviderInfo, TaskKind};
use crate::wire::{Statement, WireKind, WireProposal, WireResponse};

pub const MAX_PROPOSALS: usize = 5;
pub const MAX_RATIONALE_CHARS: usize = 1_500;
pub const MAX_REPLACEMENT_BYTES: usize = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    AiSuggested,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub origin: Origin,
    pub provider_id: String,
    pub model: String,
    pub request_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCitation {
    pub source: SourceRef,
    pub text_hash: String,
    pub quote: String,
}

/// A replacement anchored on the base text of one block (AI-030).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub source: SourceRef,
    pub block_text_hash: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub expected_text: String,
    pub replacement: String,
}

/// An analysis carries no anchor by construction (AI-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalBody {
    Rewrite(Anchor),
    Analysis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalStatus {
    Pending,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchoredProposal {
    pub proposal_id: String,
    pub base_revision: u64,
    pub body: ProposalBody,
    pub rationale: String,
    pub statement: Statement,
    pub citations: Vec<ResolvedCitation>,
    pub provenance: Provenance,
    pub status: ProposalStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Rejection {
    #[error("unknown span {0}")]
    UnknownSpan(String),
    #[error("span {0} is not an editable target")]
    TargetNotEditable(String),
    #[error("a rewrite needs a target")]
    MissingTarget,
    #[error("a rewrite needs expected_text")]
    MissingExpectedText,
    #[error("a rewrite needs a replacement")]
    MissingReplacement,
    #[error("expected_text does not occur in the target span")]
    ExpectedTextNotFound,
    #[error("expected_text occurs {0} times in the target span")]
    ExpectedTextAmbiguous(usize),
    #[error("the range covers a hidden character removed from the sent copy")]
    RangeCoversHiddenCharacters,
    #[error("replacement equals the original text")]
    NoChange,
    #[error("replacement is {0} bytes, over the limit")]
    ReplacementTooLong(usize),
    #[error("replacement would span several blocks")]
    ReplacementSpansBlocks,
    #[error("hidden control characters in the answer")]
    HiddenControlCharacters,
    #[error("an analysis may not carry a patch")]
    AnalysisCarriesPatch,
    #[error("kind does not match the requested task")]
    KindNotAllowedForTask,
    #[error("a proposal needs at least one citation")]
    NoCitation,
    #[error("quote is not a verbatim excerpt of span {0}")]
    CitationQuoteNotFound(String),
    #[error("rationale is empty or too long")]
    BadRationale,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResponseRejection {
    #[error("{0} proposals returned, limit is {MAX_PROPOSALS}")]
    TooManyProposals(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedProposal {
    pub index: usize,
    pub reason: Rejection,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationReport {
    pub accepted: Vec<AnchoredProposal>,
    pub rejected: Vec<RejectedProposal>,
}

/// Validates every proposal independently against the pack the request was built from.
pub fn validate(request: &AiRequest, response: &WireResponse, info: &ProviderInfo) -> Result<ValidationReport, ResponseRejection> {
    if response.proposals.len() > MAX_PROPOSALS {
        return Err(ResponseRejection::TooManyProposals(response.proposals.len()));
    }
    let mut report = ValidationReport::default();
    for (index, wire) in response.proposals.iter().enumerate() {
        match anchor_one(request, wire, index, info) {
            Ok(proposal) => report.accepted.push(proposal),
            Err(reason) => report.rejected.push(RejectedProposal { index, reason }),
        }
    }
    Ok(report)
}

fn anchor_one(request: &AiRequest, wire: &WireProposal, index: usize, info: &ProviderInfo) -> Result<AnchoredProposal, Rejection> {
    let pack = &request.pack;
    let kind_ok = matches!((request.task, wire.kind), (TaskKind::Rewrite, WireKind::Rewrite) | (TaskKind::Analysis, WireKind::Analysis));
    if !kind_ok {
        return Err(Rejection::KindNotAllowedForTask);
    }
    if wire.rationale.trim().is_empty() || wire.rationale.chars().count() > MAX_RATIONALE_CHARS {
        return Err(Rejection::BadRationale);
    }
    if has_hidden_controls(&wire.rationale) {
        return Err(Rejection::HiddenControlCharacters);
    }
    let citations = resolve_citations(pack, wire)?;
    let body = match wire.kind {
        WireKind::Analysis => {
            if wire.target.is_some() || wire.expected_text.is_some() || wire.replacement.is_some() {
                return Err(Rejection::AnalysisCarriesPatch);
            }
            ProposalBody::Analysis
        }
        WireKind::Rewrite => ProposalBody::Rewrite(anchor_rewrite(pack, wire)?),
    };
    Ok(AnchoredProposal {
        proposal_id: format!("{}-{}", request.request_id, index + 1),
        base_revision: pack.base_revision,
        body,
        rationale: wire.rationale.clone(),
        statement: wire.statement,
        citations,
        provenance: Provenance {
            origin: Origin::AiSuggested,
            provider_id: info.provider_id.clone(),
            model: info.model.clone(),
            request_id: request.request_id.clone(),
        },
        status: ProposalStatus::Pending,
    })
}

fn resolve_citations(pack: &ContextPack, wire: &WireProposal) -> Result<Vec<ResolvedCitation>, Rejection> {
    if wire.citations.is_empty() {
        return Err(Rejection::NoCitation);
    }
    let mut out = Vec::with_capacity(wire.citations.len());
    for citation in &wire.citations {
        let span = pack.span(&citation.span).ok_or_else(|| Rejection::UnknownSpan(citation.span.clone()))?;
        if citation.quote.is_empty() || !span.text.contains(&citation.quote) {
            return Err(Rejection::CitationQuoteNotFound(citation.span.clone()));
        }
        out.push(ResolvedCitation { source: span.source.clone(), text_hash: span.text_hash.clone(), quote: citation.quote.clone() });
    }
    Ok(out)
}

fn anchor_rewrite(pack: &ContextPack, wire: &WireProposal) -> Result<Anchor, Rejection> {
    let alias = wire.target.as_deref().ok_or(Rejection::MissingTarget)?;
    let span = pack.span(alias).ok_or_else(|| Rejection::UnknownSpan(alias.to_string()))?;
    if span.role != SpanRole::Target {
        return Err(Rejection::TargetNotEditable(alias.to_string()));
    }
    let expected = wire.expected_text.as_deref().filter(|s| !s.is_empty()).ok_or(Rejection::MissingExpectedText)?;
    let replacement = wire.replacement.as_deref().ok_or(Rejection::MissingReplacement)?;
    if has_hidden_controls(replacement) {
        return Err(Rejection::HiddenControlCharacters);
    }
    if replacement.contains(['\n', '\r']) {
        return Err(Rejection::ReplacementSpansBlocks);
    }
    if replacement.len() > MAX_REPLACEMENT_BYTES {
        return Err(Rejection::ReplacementTooLong(replacement.len()));
    }
    if replacement == expected {
        return Err(Rejection::NoChange);
    }
    let start = span.text.find(expected).ok_or(Rejection::ExpectedTextNotFound)?;
    let first_char = span.text[start..].chars().next().map_or(1, char::len_utf8);
    let mut total = 1;
    let mut from = start + first_char;
    while let Some(next) = span.text[from..].find(expected) {
        total += 1;
        from += next + span.text[from + next..].chars().next().map_or(1, char::len_utf8);
    }
    if total > 1 {
        return Err(Rejection::ExpectedTextAmbiguous(total));
    }
    let (start_byte, end_byte) = span.offsets.to_real(start, start + expected.len()).ok_or(Rejection::RangeCoversHiddenCharacters)?;
    Ok(Anchor {
        source: span.source.clone(),
        block_text_hash: span.text_hash.clone(),
        start_byte,
        end_byte,
        expected_text: expected.to_string(),
        replacement: replacement.to_string(),
    })
}
