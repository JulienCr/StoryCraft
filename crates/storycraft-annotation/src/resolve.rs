//! Finding a passage again after its block's text changed, and carrying it through the edits of a known
//! command. Only the anchor's own block is ever searched: a note never moves to another block here
//! (ADR-001). Elsewhere is a suggestion the author confirms ([`suggest`]).

use std::ops::Range;

use crate::anchor::{Anchor, AnchorKind};

/// Most candidates a result lists.
const MAX_CANDIDATES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// The anchor names no passage (document, scene, block): the whole target.
    Whole,
    /// The passage, at this range of the current text.
    At(Range<usize>),
    /// Several places fit equally well: none is chosen.
    Ambiguous(Vec<Range<usize>>),
    /// The quote is gone from its block: the note stays on the block, flagged.
    PassageLost,
}

/// Every start of `needle` in `text`, overlapping ones included.
fn occurrences(text: &str, needle: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = text.get(from..).and_then(|rest| rest.find(needle)) {
        let at = from + p;
        out.push(at);
        from = at + text[at..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// How many characters of the stored context sit around `at`.
fn context_score(text: &str, at: &Range<usize>, prefix: &str, suffix: &str) -> usize {
    let before = text[..at.start].chars().rev().zip(prefix.chars().rev()).take_while(|(a, b)| a == b).count();
    let after = text[at.end..].chars().zip(suffix.chars()).take_while(|(a, b)| a == b).count();
    before + after
}

/// Where the passage of `anchor` is in `block_text`. The stored offsets are not trusted: an equal copy
/// of the quote at the old range can be a different passage, so the quote is searched and the stored
/// context decides between copies; a tie stays ambiguous.
pub fn resolve(anchor: &Anchor, block_text: &str) -> Resolution {
    if anchor.kind != AnchorKind::Selection {
        return Resolution::Whole;
    }
    let (Some(quote), prefix, suffix) = (anchor.quote.as_deref(), anchor.prefix.as_deref().unwrap_or(""), anchor.suffix.as_deref().unwrap_or(""))
    else {
        return Resolution::PassageLost;
    };
    if quote.is_empty() {
        return Resolution::PassageLost;
    }
    let found: Vec<Range<usize>> = occurrences(block_text, quote).into_iter().map(|s| s..s + quote.len()).collect();
    match found.as_slice() {
        [] => Resolution::PassageLost,
        [one] => Resolution::At(one.clone()),
        many => {
            let scores: Vec<usize> = many.iter().map(|r| context_score(block_text, r, prefix, suffix)).collect();
            let best = scores.iter().copied().max().unwrap_or(0);
            let top: Vec<Range<usize>> = many.iter().zip(&scores).filter(|(_, s)| **s == best).map(|(r, _)| r.clone()).take(MAX_CANDIDATES).collect();
            match top.as_slice() {
                [one] => Resolution::At(one.clone()),
                _ => Resolution::Ambiguous(top),
            }
        }
    }
}

/// One replacement in a block's text, in the coordinates of the text before the edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextChange {
    pub start: usize,
    pub end: usize,
    /// Bytes the replacement is long.
    pub new_len: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transport {
    /// The anchor already says it all.
    Unchanged,
    /// The same passage, now at another range, with its quote, context and hash read again.
    Moved(Box<Anchor>),
    /// An edit cut across the passage: leave the anchor to [`resolve()`].
    Lost,
}

/// Carry a passage anchor, currently at `at`, through `changes` to `new_text` (the block after them).
/// An edit before the passage shifts it, one after leaves it, one inside it resizes it, and one that
/// straddles an edge of it, or two that overlap, give [`Transport::Lost`].
pub fn transport(anchor: &Anchor, at: Range<usize>, changes: &[TextChange], new_text: &str) -> Transport {
    let (AnchorKind::Selection, Some(block_id)) = (anchor.kind, anchor.block_id.as_deref()) else { return Transport::Unchanged };
    let mut sorted = changes.to_vec();
    sorted.sort_by_key(|c| (c.start, c.end));
    if sorted.iter().any(|c| c.start > c.end) || sorted.windows(2).any(|w| w[0].end > w[1].start) {
        return Transport::Lost;
    }
    let (mut start, mut end) = (Some(at.start), Some(at.end));
    for c in &sorted {
        let (old_len, new_len) = (c.end - c.start, c.new_len);
        let shift = |v: Option<usize>| v.and_then(|v| v.checked_add(new_len)?.checked_sub(old_len));
        if c.end <= at.start {
            start = shift(start);
            end = shift(end);
        } else if c.start >= at.end {
            continue;
        } else if c.start >= at.start && c.end <= at.end {
            end = shift(end);
        } else {
            return Transport::Lost;
        }
    }
    let (Some(start), Some(end)) = (start, end) else { return Transport::Lost };
    match Anchor::selection(&anchor.doc_id, block_id, new_text, start, end) {
        Ok(next) => {
            let next = Anchor { extra: anchor.extra.clone(), ..next };
            if next == *anchor { Transport::Unchanged } else { Transport::Moved(Box::new(next)) }
        }
        Err(_) => Transport::Lost,
    }
}

/// A place where the quote of a lost passage occurs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub block_id: String,
    pub range: Range<usize>,
}

/// Blocks, among `blocks` (id, text), that hold the quote of a passage anchor, in the order given. A
/// suggestion changes nothing: the author confirms it with a re-anchor.
pub fn suggest(anchor: &Anchor, blocks: &[(String, String)]) -> Vec<Suggestion> {
    let Some(quote) = anchor.quote.as_deref().filter(|q| anchor.kind == AnchorKind::Selection && !q.is_empty()) else { return Vec::new() };
    blocks
        .iter()
        .flat_map(|(id, text)| occurrences(text, quote).into_iter().map(move |s| Suggestion { block_id: id.clone(), range: s..s + quote.len() }))
        .take(MAX_CANDIDATES)
        .collect()
}
