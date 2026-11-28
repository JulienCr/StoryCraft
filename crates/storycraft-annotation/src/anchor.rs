//! Where a note is pinned (DATA-023). A block or selection anchor names the block only: the scene is
//! read from the block map, because a scene id on every block note would make any ambiguous sibling
//! block "carry a link" in the review (the link scan lists rows holding the scene id).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use storycraft_fs::sha256_hex;
use storycraft_project::ids::validate_id;

use crate::error::{Result, invalid};

/// Longest quoted passage, bytes.
pub const MAX_QUOTE_BYTES: usize = 2 * 1024;
/// Characters of context kept on each side of a passage.
pub const CONTEXT_CHARS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorKind {
    Document,
    Scene,
    Block,
    Selection,
}

/// The stored anchor. Fields not used by `kind` are absent; `start` and `end` are UTF-8 byte offsets
/// into the block text and only a hint once the text moves (see [`crate::resolve()`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub kind: AnchorKind,
    pub doc_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    /// SHA-256 of `quote`, lowercase hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Fields a later version adds, carried through every edit untouched.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Anchor {
    fn bare(kind: AnchorKind, doc_id: &str) -> Anchor {
        Anchor {
            kind,
            doc_id: doc_id.into(),
            scene_id: None,
            block_id: None,
            start: None,
            end: None,
            quote: None,
            prefix: None,
            suffix: None,
            hash: None,
            extra: Map::new(),
        }
    }

    pub fn document(doc_id: &str) -> Anchor {
        Anchor::bare(AnchorKind::Document, doc_id)
    }

    pub fn scene(doc_id: &str, scene_id: &str) -> Anchor {
        Anchor { scene_id: Some(scene_id.into()), ..Anchor::bare(AnchorKind::Scene, doc_id) }
    }

    pub fn block(doc_id: &str, block_id: &str) -> Anchor {
        Anchor { block_id: Some(block_id.into()), ..Anchor::bare(AnchorKind::Block, doc_id) }
    }

    /// A passage `[start, end)` of `block_text`, with its quote, context and hash taken from the text.
    pub fn selection(doc_id: &str, block_id: &str, block_text: &str, start: usize, end: usize) -> Result<Anchor> {
        if start >= end {
            return invalid("a selection note needs a non-empty passage (use a block note otherwise)");
        }
        let quote = match block_text.get(start..end) {
            Some(q) => q,
            None => return invalid("the passage is outside the block or cuts a character"),
        };
        if quote.len() > MAX_QUOTE_BYTES {
            return invalid(format!("the passage is longer than {MAX_QUOTE_BYTES} bytes: put the note on the block"));
        }
        let mut before: Vec<char> = block_text[..start].chars().rev().take(CONTEXT_CHARS).collect();
        before.reverse();
        Ok(Anchor {
            start: Some(start),
            end: Some(end),
            quote: Some(quote.into()),
            prefix: Some(before.into_iter().collect()),
            suffix: Some(block_text[end..].chars().take(CONTEXT_CHARS).collect()),
            hash: Some(sha256_hex(quote.as_bytes())),
            block_id: Some(block_id.into()),
            ..Anchor::bare(AnchorKind::Selection, doc_id)
        })
    }

    /// The same anchor, pointed at the document (what "keep as a general note" does).
    pub fn to_document(&self) -> Anchor {
        Anchor { extra: self.extra.clone(), ..Anchor::document(&self.doc_id) }
    }

    /// Whether the fields fit the kind and each other: a malformed anchor is never stored.
    pub fn validate(&self) -> Result<()> {
        validate_id("document id", &self.doc_id).map_err(|e| crate::AnnotationError::Invalid(e.to_string()))?;
        let id = |what: &str, v: &Option<String>| match v {
            Some(v) => validate_id(what, v).map_err(|e| crate::AnnotationError::Invalid(e.to_string())),
            None => invalid(format!("{what} is required")),
        };
        let passage = [&self.quote, &self.prefix, &self.suffix, &self.hash].iter().any(|f| f.is_some()) || self.start.is_some() || self.end.is_some();
        match self.kind {
            AnchorKind::Document if self.scene_id.is_none() && self.block_id.is_none() && !passage => Ok(()),
            AnchorKind::Scene if self.block_id.is_none() && !passage => id("scene id", &self.scene_id),
            AnchorKind::Block if self.scene_id.is_none() && !passage => id("block id", &self.block_id),
            AnchorKind::Selection if self.scene_id.is_none() => {
                id("block id", &self.block_id)?;
                self.validate_passage()
            }
            kind => invalid(format!("the fields of this anchor do not fit a {kind:?} anchor")),
        }
    }

    fn validate_passage(&self) -> Result<()> {
        let (Some(start), Some(end), Some(quote), Some(prefix), Some(suffix), Some(hash)) =
            (self.start, self.end, &self.quote, &self.prefix, &self.suffix, &self.hash)
        else {
            return invalid("a selection anchor needs start, end, quote, prefix, suffix and hash");
        };
        let sound = start < end
            && end - start == quote.len()
            && quote.len() <= MAX_QUOTE_BYTES
            && prefix.chars().count() <= CONTEXT_CHARS
            && suffix.chars().count() <= CONTEXT_CHARS
            && *hash == sha256_hex(quote.as_bytes());
        if !sound {
            return invalid("the selection anchor contradicts itself (range, quote, context or hash)");
        }
        Ok(())
    }

    /// The block this anchor names, for the kinds that name one.
    pub fn block_id(&self) -> Option<&str> {
        self.block_id.as_deref()
    }
}
