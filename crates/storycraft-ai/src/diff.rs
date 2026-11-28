//! Diff preview, staleness and a reversible apply, enough to show the proposal is anchored.
//! In production, accepting goes through the ADR-004 action (one undo group); this is its pure core.

use crate::doc::{Doc, text_hash};
use crate::proposal::{Anchor, AnchoredProposal, ProposalBody};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Stale {
    #[error("the block no longer exists")]
    BlockMissing,
    #[error("the block text changed since the base revision")]
    TextChanged,
    #[error("this proposal carries no patch")]
    NotAPatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffView {
    pub context_before: String,
    pub removed: String,
    pub added: String,
    pub context_after: String,
}

/// What `apply` did, enough to restore the block bit for bit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedChange {
    pub block_id: String,
    pub start_byte: usize,
    pub inserted_len: usize,
    pub removed: String,
}

fn anchor_of(proposal: &AnchoredProposal) -> Result<&Anchor, Stale> {
    match &proposal.body {
        ProposalBody::Rewrite(a) => Ok(a),
        ProposalBody::Analysis => Err(Stale::NotAPatch),
    }
}

/// Staleness is derived from the current block text, never stored (ADR-004, decision 3).
fn fresh_text<'d>(anchor: &Anchor, doc: &'d Doc) -> Result<&'d str, Stale> {
    let block = doc.block(&anchor.source.block_id).ok_or(Stale::BlockMissing)?;
    if text_hash(&block.text) != anchor.block_text_hash {
        return Err(Stale::TextChanged);
    }
    Ok(&block.text)
}

pub fn preview(proposal: &AnchoredProposal, doc: &Doc) -> Result<DiffView, Stale> {
    let anchor = anchor_of(proposal)?;
    let text = fresh_text(anchor, doc)?;
    let before = text.get(..anchor.start_byte).unwrap_or_default();
    let after = text.get(anchor.end_byte..).unwrap_or_default();
    Ok(DiffView {
        context_before: before.to_string(),
        removed: anchor.expected_text.clone(),
        added: anchor.replacement.clone(),
        context_after: after.to_string(),
    })
}

pub fn apply(proposal: &AnchoredProposal, doc: &mut Doc) -> Result<AppliedChange, Stale> {
    let anchor = anchor_of(proposal)?;
    let text = fresh_text(anchor, doc)?;
    if text.get(anchor.start_byte..anchor.end_byte) != Some(anchor.expected_text.as_str()) {
        return Err(Stale::TextChanged);
    }
    let block = doc.block_mut(&anchor.source.block_id).ok_or(Stale::BlockMissing)?;
    block.text.replace_range(anchor.start_byte..anchor.end_byte, &anchor.replacement);
    Ok(AppliedChange {
        block_id: anchor.source.block_id.clone(),
        start_byte: anchor.start_byte,
        inserted_len: anchor.replacement.len(),
        removed: anchor.expected_text.clone(),
    })
}

pub fn undo(change: &AppliedChange, doc: &mut Doc) -> Result<(), Stale> {
    let block = doc.block_mut(&change.block_id).ok_or(Stale::BlockMissing)?;
    let end = change.start_byte + change.inserted_len;
    if block.text.get(change.start_byte..end).is_none() {
        return Err(Stale::TextChanged);
    }
    block.text.replace_range(change.start_byte..end, &change.removed);
    Ok(())
}
