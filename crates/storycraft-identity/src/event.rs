//! What the registry records: events, tombstones, ambiguities and the export for the store.

use scriptcraft_doc::BlockId;
use serde::Serialize;

use crate::ids::{Fingerprint, SceneId};

/// Why the registry was asked to look at a change; it decides what an unknown id means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// A command ran: an id the document never had is foreign (clipboard, foreign JSON).
    Command,
    /// Undo, redo or rollback: the script comes from the document's own history and is
    /// trusted. Returning ids are revived whatever their content.
    History,
    /// A merged script from collaboration: ids the host minted are adopted, and a retired id
    /// it restores is revived whatever its content (the host is the authority).
    Remote,
}

/// How a retired id came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Revival {
    /// Restored by undo, redo or rollback.
    History,
    /// A paragraph with the same fingerprint came back where the block was (cut and paste,
    /// rejecting a tracked deletion).
    Fingerprint,
    /// The host of a collaboration session restored it, with any content.
    Remote,
}

/// Why a block id was retired.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Retirement {
    Deleted,
    /// Its text was absorbed by `into`, starting at byte `at_byte` of the survivor.
    MergedInto {
        into: BlockId,
        at_byte: usize,
    },
    /// Its copies could not be told apart: see the matching [`Ambiguity`].
    Ambiguous,
}

/// What the audit found wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ConflictKind {
    /// Block `id` now holds exactly the text `other` had, and `other` is gone or changed.
    Exchange,
    /// A retired id came back carrying different content; it was given a fresh id.
    RetiredIdChanged,
    /// A loaded script carried one id twice.
    DuplicateOnLoad,
}

/// One entry of the append-only identity journal. Offsets are UTF-8 bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum EventKind {
    /// A document was opened: `count` paragraphs got their first id.
    Stamped {
        count: usize,
    },
    /// A new block. Also what Enter at offset 0 logs when the block above is empty.
    Created {
        id: BlockId,
    },
    /// `from` was cut at `at_byte`: `head` holds the start of the text, `tail` the rest. One of
    /// the two is `from`. Cutting a block at its end and pressing Enter at the start of the next
    /// one give the same document: both are logged as a cut at the end, unless there is no block
    /// before the new one, which is then logged as a cut of the next block at offset 0.
    Split {
        from: BlockId,
        head: BlockId,
        tail: BlockId,
        at_byte: usize,
    },
    /// `absorbed` was joined into `into`, whose text now has the absorbed text at `at_byte`.
    Merged {
        absorbed: BlockId,
        into: BlockId,
        at_byte: usize,
    },
    Deleted {
        id: BlockId,
    },
    Revived {
        id: BlockId,
        how: Revival,
    },
    /// A block that vanished with its content and came back unchanged, matched by content and
    /// position (a script replaced wholesale, `document.setFountain`).
    Reconciled {
        id: BlockId,
    },
    /// Several candidates fit and none was picked: `candidates` are the live blocks that now
    /// stand for `old`, or the retired blocks a paragraph could have been. Needs attention.
    Ambiguous {
        old: Option<BlockId>,
        candidates: Vec<BlockId>,
    },
    /// An id the document never had (another document's clipboard) was refused for `fresh`.
    /// Needs attention.
    Foreign {
        refused: BlockId,
        fresh: BlockId,
    },
    /// An id of this document appeared twice; `id` stayed where it was, the copy got `fresh`.
    Duplicate {
        id: BlockId,
        fresh: BlockId,
    },
    /// An id from a collaborator or from history that the registry did not know.
    Adopted {
        id: BlockId,
    },
    /// Something the identity rules should have prevented. Needs attention.
    Conflict {
        id: BlockId,
        other: Option<BlockId>,
        kind: ConflictKind,
    },
    /// A paragraph arrived without an id in a document where others have one (a recovery file
    /// with a malformed id, a collaboration replay). It got `fresh`. Needs attention.
    MissingIdOnLoad {
        para: usize,
        fresh: BlockId,
    },
    /// Paragraphs were found without a usable id between two commands (the script was edited
    /// outside `Session::run`) and stamped late. Needs attention.
    LateStamp {
        count: usize,
    },
}

impl EventKind {
    /// Whether a person should look at it.
    pub fn needs_attention(&self) -> bool {
        matches!(
            self,
            EventKind::Ambiguous { .. }
                | EventKind::Foreign { .. }
                | EventKind::Conflict { .. }
                | EventKind::MissingIdOnLoad { .. }
                | EventKind::LateStamp { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Event {
    /// Position in the journal, from 0, reset when a document is opened.
    pub seq: u64,
    pub kind: EventKind,
}

/// A retired block id. It is never given to other content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tombstone {
    pub id: BlockId,
    pub fingerprint: Fingerprint,
    pub reason: Retirement,
    /// Ids of the neighbours at the time, `None` at the edge of the document: how a restored
    /// paragraph is recognised.
    pub prev: Option<BlockId>,
    pub next: Option<BlockId>,
    pub text_len: usize,
    /// Journal position of the retirement.
    pub seq: u64,
}

/// Copies that could not be told apart: nothing was attached silently.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Ambiguity {
    pub old: Option<BlockId>,
    pub candidates: Vec<BlockId>,
}

/// One row of the ordered block list a store keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MappedBlock {
    pub block_id: BlockId,
    pub fingerprint: Fingerprint,
    /// The scene the block belongs to; `None` before the first heading.
    pub scene_id: Option<SceneId>,
}

/// Everything ADR-003's `save` expects from identity.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Mapping {
    pub blocks: Vec<MappedBlock>,
    pub tombstones: Vec<Tombstone>,
    pub ambiguities: Vec<Ambiguity>,
}
