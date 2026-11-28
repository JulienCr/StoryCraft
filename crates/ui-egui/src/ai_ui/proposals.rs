//! Proposals as the page and the Inspector see them: a row of `ai_proposals`, the decision row of
//! `ai_decisions` if any, and a standing derived from the live script (never stored, ADR-004 decision 3).

use scriptcraft_doc::Script;
use scriptcraft_engine::Session;
use scriptcraft_engine::cmd::ai::{T_DECISIONS, T_PROPOSALS, block_hash};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use storycraft_ai::pack::{ContextPack, Scope};
use storycraft_ai::proposal::{AnchoredProposal, ProposalBody};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Rewrite,
    Analysis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CiteKind {
    Script,
    Bible,
    Note,
}

/// A source the model cited, resolved against the pack of its request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cite {
    pub block_id: String,
    pub scene_id: String,
    pub quote: String,
    pub kind: CiteKind,
}

/// The immutable row of `ai_proposals`. The engine reads `blockId`, `expected` and `replacement` back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub request_id: String,
    /// 1-based rank among the variants of the same request on the same block.
    pub variant: usize,
    pub kind: Kind,
    pub block_id: String,
    pub scene_id: String,
    pub block_hash: String,
    pub start: usize,
    pub end: usize,
    pub expected: String,
    pub replacement: String,
    pub rationale: String,
    pub statement: String,
    pub citations: Vec<Cite>,
    pub provider: String,
    pub model: String,
    pub instruction: String,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Accepted { block_id: String, start: usize, inserted: String },
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub id: String,
    pub row: Row,
    pub decision: Option<Decision>,
}

/// Where a proposal applies now: its recorded anchor, or the one a rebase relocated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub block_hash: String,
    pub start: usize,
    pub end: usize,
    pub rebased: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Pending,
    /// The block changed since the request: not drawn in the page, listed in the Inspector.
    Stale,
    Accepted,
    Refused,
}

impl Proposal {
    pub fn recorded_anchor(&self) -> Anchor {
        Anchor { block_hash: self.row.block_hash.clone(), start: self.row.start, end: self.row.end, rebased: false }
    }

    /// Variants of one request on one block are siblings: the page shows one of them at a time.
    pub fn group(&self) -> String {
        format!("{}|{}", self.row.request_id, self.row.block_id)
    }
}

/// The text of the paragraph with block id `block_id`.
pub fn block_text<'a>(script: &'a Script, block_id: &str) -> Option<&'a str> {
    let id: scriptcraft_doc::BlockId = block_id.parse().ok()?;
    script.paras.iter().find(|p| p.id == Some(id)).map(|p| p.text.as_str())
}

pub fn standing(p: &Proposal, script: &Script, anchor: &Anchor) -> Standing {
    match p.decision {
        Some(Decision::Accepted { .. }) => Standing::Accepted,
        Some(Decision::Refused) => Standing::Refused,
        None if p.row.kind == Kind::Analysis => Standing::Pending,
        None => match block_text(script, &p.row.block_id) {
            Some(text) if block_hash(text) == anchor.block_hash && text.get(anchor.start..anchor.end) == Some(p.row.expected.as_str()) => {
                Standing::Pending
            }
            _ => Standing::Stale,
        },
    }
}

/// Relocates the expected text in the current block when it occurs exactly once (ADR-005 decision 11.7).
pub fn rebase(p: &Proposal, script: &Script) -> Option<Anchor> {
    let text = block_text(script, &p.row.block_id)?;
    let expected = p.row.expected.as_str();
    let start = text.find(expected).filter(|_| !expected.is_empty())?;
    let after_first_char = start + text[start..].chars().next().map_or(1, char::len_utf8);
    (!text[after_first_char..].contains(expected)).then(|| Anchor { block_hash: block_hash(text), start, end: start + expected.len(), rebased: true })
}

fn decision_of(v: &Value) -> Option<Decision> {
    match v.get("status").and_then(Value::as_str)? {
        "refused" => Some(Decision::Refused),
        "accepted" => Some(Decision::Accepted {
            block_id: v.get("blockId")?.as_str()?.to_string(),
            start: usize::try_from(v.get("start")?.as_u64()?).ok()?,
            inserted: v.get("inserted")?.as_str()?.to_string(),
        }),
        _ => None,
    }
}

/// Every proposal of the open project, oldest first, with its decision.
pub fn load(session: &Session) -> Vec<Proposal> {
    let rows = session.side_rows(T_PROPOSALS).and_then(Result::ok).unwrap_or_default();
    let decisions: std::collections::BTreeMap<String, Value> =
        session.side_rows(T_DECISIONS).and_then(Result::ok).unwrap_or_default().into_iter().collect();
    let mut out: Vec<Proposal> = rows
        .into_iter()
        .filter_map(|(id, value)| {
            let row: Row = serde_json::from_value(value).ok()?;
            let decision = decisions.get(&id).and_then(decision_of);
            Some(Proposal { id, row, decision })
        })
        .collect();
    out.sort_by(|a, b| (a.row.at, &a.row.request_id, a.row.variant).cmp(&(b.row.at, &b.row.request_id, b.row.variant)));
    out
}

/// The rows of a finished request, ready for `ai.proposal.record`. Variants are numbered per target block.
pub fn rows_of(accepted: &[AnchoredProposal], pack: &ContextPack, instruction: &str, at: i64) -> Vec<(String, Row)> {
    let scene_id = pack.spans.iter().find(|s| s.role == storycraft_ai::pack::SpanRole::Target).map(|s| s.source.scene_id.clone()).unwrap_or_default();
    let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
    accepted
        .iter()
        .map(|p| {
            let citations = p
                .citations
                .iter()
                .map(|c| {
                    let scope = pack.spans.iter().find(|s| s.source == c.source && s.text_hash == c.text_hash).map(|s| s.scope);
                    let kind = match scope {
                        Some(Scope::Bible) => CiteKind::Bible,
                        Some(Scope::Notes | Scope::PrivateNotes) => CiteKind::Note,
                        _ => CiteKind::Script,
                    };
                    Cite { block_id: c.source.block_id.clone(), scene_id: c.source.scene_id.clone(), quote: c.quote.clone(), kind }
                })
                .collect();
            let (kind, block_id, scene, block_hash, start, end, expected, replacement) = match &p.body {
                ProposalBody::Rewrite(a) => (
                    Kind::Rewrite,
                    a.source.block_id.clone(),
                    a.source.scene_id.clone(),
                    a.block_text_hash.clone(),
                    a.start_byte,
                    a.end_byte,
                    a.expected_text.clone(),
                    a.replacement.clone(),
                ),
                ProposalBody::Analysis => (Kind::Analysis, String::new(), scene_id.clone(), String::new(), 0, 0, String::new(), String::new()),
            };
            let n = seen.entry(block_id.clone()).or_insert(0);
            *n += 1;
            let row = Row {
                request_id: p.provenance.request_id.clone(),
                variant: *n,
                kind,
                block_id,
                scene_id: scene,
                block_hash,
                start,
                end,
                expected,
                replacement,
                rationale: p.rationale.clone(),
                statement: serde_json::to_value(p.statement).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(),
                citations,
                provider: p.provenance.provider_id.clone(),
                model: p.provenance.model.clone(),
                instruction: instruction.to_string(),
                at,
            };
            (p.proposal_id.clone(), row)
        })
        .collect()
}

/// Ranges of the script made of accepted AI text: `(paragraph, start, end)`. A range follows its text: it is where the
/// inserted text still stands, nearest to where it was put, and nothing when the author edited it away.
pub fn accepted_marks(script: &Script, proposals: &[Proposal]) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for p in proposals {
        let Some(Decision::Accepted { block_id, start, inserted }) = &p.decision else { continue };
        let Ok(id) = block_id.parse::<scriptcraft_doc::BlockId>() else { continue };
        let Some(para) = script.paras.iter().position(|q| q.id == Some(id)) else { continue };
        let text = &script.paras[para].text;
        let nearest = text.match_indices(inserted.as_str()).map(|(i, _)| i).min_by_key(|i| i.abs_diff(*start));
        if let Some(i) = nearest.filter(|_| !inserted.is_empty()) {
            out.push((para, i, i + inserted.len()));
        }
    }
    out
}
