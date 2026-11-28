//! Reconciliation after an external edit (DATA-022): give every paragraph of a re-read script
//! the id of the saved block it descends from, or none when it does not, and never guess.
//!
//! Stages, each working only on what the previous ones left: (a) persisted explicit
//! correspondences; (b) exact normalized content, unambiguous by itself or by anchored context;
//! then unambiguous splits and merges; (c) a score over content and structure with a
//! threshold, and settled only by both outside neighbours against a look-alike; (d) what stays unclear is `Ambiguous` and assigns
//! nothing. Saved ids that find no paragraph are `orphaned` and are never given to another one.

mod engine;
mod signature;

use std::collections::HashSet;

use scriptcraft_doc::{BlockId, Element, Script};

use crate::event::{Ambiguity, Tombstone};
use crate::ids::{Fingerprint, IdGen, SceneId};

pub use signature::{Signature, normalize};

/// Weight of the content similarity in a score.
pub const WEIGHT_CONTENT: f32 = 0.60;
/// Weight of the scene context: the share of the old scene's matched blocks that landed in the
/// new scene.
pub const WEIGHT_SCENE: f32 = 0.25;
/// Weight of the neighbours: the previous and the next block were matched to each other.
pub const WEIGHT_NEIGHBOURS: f32 = 0.15;
/// A pair at or above this score, with enough content and structure, and no look-alike but in place, is matched.
pub const MATCH_THRESHOLD: f32 = 0.60;
/// A pair between this score and [`MATCH_THRESHOLD`], or a tie, is submitted to review.
pub const REVIEW_THRESHOLD: f32 = 0.50;
/// Content similarity a pair needs to be matched, whatever its structure: below it the block
/// was rewritten. Unrelated sentences of one language share about half their bigrams.
pub const MIN_CONTENT: f32 = 0.70;
/// Content similarity a pair needs to be worth a review; below it the paragraph is simply new.
pub const REVIEW_CONTENT: f32 = 0.55;
/// Structure score (scene context plus neighbours) a pair needs to be matched: a text is never
/// matched on content alone. Both neighbours, or most of the scene, are required.
pub const MIN_STRUCTURE: f32 = 0.10;
/// Structure score a pair needs to be worth a review; below it the paragraph is simply new.
pub const REVIEW_STRUCTURE: f32 = 0.05;
/// A scene heading whose scene body mostly followed is matched on structure: its content
/// counts as at least [`MIN_CONTENT`] when this share of the old scene's matched blocks landed
/// in the new scene, and at least two did.
pub const HEADING_BODY_SHARE: f32 = 0.75;
/// Free old times free new blocks above which scoring only pairs blocks near each other.
pub const PAIR_BUDGET: usize = 400_000;
/// Positions around the expected one that scoring looks at once past [`PAIR_BUDGET`].
pub const WINDOW: usize = 48;

/// One block of the last saved version, as the store keeps it (ADR-003 section 16 plus the
/// [`Signature`] it needs to compare content without the text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedBlock {
    pub id: BlockId,
    /// Fingerprint of the raw text, as `Identity::export_mapping` writes it.
    pub fingerprint: Fingerprint,
    pub kind: Element,
    pub scene_id: Option<SceneId>,
    pub signature: Signature,
}

/// The last saved ordered blocks and the retired ids. Neighbours are the adjacent entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedMapping {
    pub blocks: Vec<SavedBlock>,
    pub tombstones: Vec<Tombstone>,
}

impl SavedMapping {
    /// The mapping of `script` as saved. Paragraphs without an id cannot be followed and are
    /// left out.
    pub fn from_script(script: &Script, tombstones: Vec<Tombstone>) -> Self {
        let mut scene = None;
        let mut blocks = Vec::with_capacity(script.paras.len());
        for p in &script.paras {
            let Some(id) = p.id else { continue };
            if p.element == Element::SceneHeading {
                scene = Some(SceneId(id));
            }
            blocks.push(SavedBlock {
                id,
                fingerprint: Fingerprint::of(&p.text),
                kind: p.element,
                scene_id: scene,
                signature: Signature::of(&p.text),
            });
        }
        SavedMapping { blocks, tombstones }
    }
}

/// The persisted form of a saved block's signature: `<element id>;<signature>`. A store keeps no
/// text, so the element kind that reconciliation compares rides with the signature.
pub fn encode_saved_signature(kind: Element, signature: &Signature) -> String {
    format!("{};{}", kind.id(), signature.encode())
}

/// The inverse of [`encode_saved_signature`]. A bare [`Signature::encode`] text decodes with no
/// kind; `None` for anything else.
pub fn decode_saved_signature(s: &str) -> Option<(Option<Element>, Signature)> {
    match s.split_once(';') {
        Some((kind, sig)) => Some((Some(Element::parse(kind)?), Signature::decode(sig)?)),
        None => Some((None, Signature::decode(s)?)),
    }
}

/// An author's confirmation (DATA-022 a): the paragraph whose raw text has `fingerprint` is
/// block `block_id`. It is persisted and applied before everything else, so a later
/// reconciliation never undoes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Correspondence {
    pub block_id: BlockId,
    pub fingerprint: Fingerprint,
}

impl Correspondence {
    pub fn new(block_id: BlockId, text: &str) -> Self {
        Correspondence { block_id, fingerprint: Fingerprint::of(text) }
    }
}

/// How a paragraph got its id.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolution {
    /// A persisted correspondence named it.
    Explicit,
    /// Same normalized text and kind, and nothing else could be it.
    Exact,
    /// Edited in place or moved with its context: the score is in `[0, 1]`.
    Scored { score: f32 },
    /// The first part of a block that was cut: it keeps the id, the others are `New`.
    Split,
    /// A paragraph that absorbed the blocks after it: it keeps the first block's id.
    Merged,
    /// Nothing in the saved version descends into it.
    New,
    /// Several saved blocks could be it, or the match is below the threshold. No id.
    Ambiguous { candidates: Vec<BlockId> },
}

/// What was decided for one paragraph of the new script.
#[derive(Clone, Debug, PartialEq)]
pub struct Reconciled {
    /// `None` for [`Resolution::New`] and [`Resolution::Ambiguous`]: [`Reconciliation::stamp`]
    /// mints those.
    pub id: Option<BlockId>,
    pub resolution: Resolution,
}

/// A run of blocks that kept their relative order but changed place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub ids: Vec<BlockId>,
    /// Index of the first block in the saved version and in the new script.
    pub from: usize,
    pub to: usize,
}

/// One block cut in several: `parts` are indexes in the new script, the first keeps the id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitGuess {
    pub id: BlockId,
    pub parts: Vec<usize>,
}

/// Blocks joined in one: `into` is the index in the new script of the paragraph that holds
/// them; it keeps the id of the first. `absorbed` are retired as merged into it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeGuess {
    pub into: usize,
    pub kept: BlockId,
    pub absorbed: Vec<BlockId>,
}

/// A saved block that several paragraphs could be: the review item of DATA-022 (d).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub old: BlockId,
    /// Indexes in the new script.
    pub candidates: Vec<usize>,
}

/// The outcome of [`reconcile`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reconciliation {
    /// One entry per paragraph of the new script.
    pub blocks: Vec<Reconciled>,
    /// Saved ids no paragraph descends from, in saved order. Never reassigned.
    pub orphaned: Vec<BlockId>,
    /// Saved blocks several paragraphs could be (DATA-022 d); not in `orphaned`.
    pub review: Vec<Review>,
    pub moves: Vec<Move>,
    pub splits: Vec<SplitGuess>,
    pub merges: Vec<MergeGuess>,
}

/// Reconcile the paragraphs of `new` (their `id` is ignored) with the `saved` version.
/// `explicit` are the persisted correspondences. Deterministic: same input, same output.
pub fn reconcile(saved: &SavedMapping, explicit: &[Correspondence], new: &Script) -> Reconciliation {
    engine::run(saved, explicit, new)
}

impl Reconciliation {
    /// Write the ids into `script` (the paragraphs `reconcile` was given): the matched ones keep
    /// their saved id, `New` and `Ambiguous` ones get a fresh id that no saved block, tombstone
    /// or other paragraph uses. Returns the ambiguities for the registry: each saved block that
    /// several paragraphs could be, with the ids those paragraphs now have.
    ///
    /// # Panics
    /// If `script` does not have as many paragraphs as the reconciliation.
    pub fn stamp(&self, script: &mut Script, saved: &SavedMapping, id_gen: &mut dyn IdGen) -> Vec<Ambiguity> {
        assert_eq!(script.paras.len(), self.blocks.len(), "stamp the script that was reconciled");
        let mut taken: HashSet<BlockId> = saved.blocks.iter().map(|b| b.id).chain(saved.tombstones.iter().map(|t| t.id)).collect();
        taken.extend(self.blocks.iter().filter_map(|b| b.id));
        for (p, r) in script.paras.iter_mut().zip(&self.blocks) {
            p.id = Some(match r.id {
                Some(id) => id,
                None => loop {
                    let id = id_gen.next_id();
                    if taken.insert(id) {
                        break id;
                    }
                },
            });
        }
        self.review
            .iter()
            .map(|r| Ambiguity { old: Some(r.old), candidates: r.candidates.iter().filter_map(|&j| script.paras[j].id).collect() })
            .collect()
    }

    /// How many paragraphs got each kind of resolution: explicit, exact, scored, split or
    /// merged, new, ambiguous.
    pub fn counts(&self) -> Counts {
        let mut c = Counts::default();
        for b in &self.blocks {
            match b.resolution {
                Resolution::Explicit => c.explicit += 1,
                Resolution::Exact => c.exact += 1,
                Resolution::Scored { .. } => c.scored += 1,
                Resolution::Split | Resolution::Merged => c.derived += 1,
                Resolution::New => c.new += 1,
                Resolution::Ambiguous { .. } => c.ambiguous += 1,
            }
        }
        c
    }
}

/// See [`Reconciliation::counts`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub explicit: usize,
    pub exact: usize,
    pub scored: usize,
    pub derived: usize,
    pub new: usize,
    pub ambiguous: usize,
}
