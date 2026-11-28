//! Document identity for StoryCraft (ADR-001, option A): the id travels in `Para.id`, and the
//! registry here keeps what a paragraph cannot: tombstones, ambiguities and the event journal.
//!
//! The live ids are never copied into the undo history: they ride in every snapshot, and the
//! registry only observes transitions (`complete`). Everything it keeps grows monotonically.

mod complete;
mod event;
mod ids;
mod reconcile;

use scriptcraft_doc::{BlockId, Element, Script};

pub use event::{Ambiguity, Cause, ConflictKind, Event, EventKind, MappedBlock, Mapping, Retirement, Revival, Tombstone};
pub use ids::{CounterGen, Fingerprint, IdGen, SceneId, SeqGen, Uuid7Gen};
pub use reconcile::{
    Correspondence, Counts, MergeGuess, Move, Reconciled, Reconciliation, Resolution, Review, SavedBlock, SavedMapping, Signature, SplitGuess,
    decode_saved_signature, encode_saved_signature, normalize, reconcile,
};

use ids::{IdMap, IdSet, LiveIds};

/// The identity state of one open document.
pub struct Identity {
    id_gen: Box<dyn IdGen>,
    /// The ids of the script as of the last observation.
    live: LiveIds,
    tombs: IdMap<Tombstone>,
    tombs_by_fingerprint: std::collections::HashMap<Fingerprint, Vec<BlockId>>,
    events: Vec<Event>,
    ambiguities: Vec<Ambiguity>,
}

impl Default for Identity {
    fn default() -> Self {
        Identity::with_gen(Box::new(Uuid7Gen::default()))
    }
}

impl Identity {
    pub fn new() -> Self {
        Self::default()
    }

    /// A registry minting ids from `gen` (deterministic tests, a browser's entropy).
    pub fn with_gen(id_gen: Box<dyn IdGen>) -> Self {
        Identity {
            id_gen,
            live: LiveIds::default(),
            tombs: IdMap::default(),
            tombs_by_fingerprint: Default::default(),
            events: Vec::new(),
            ambiguities: Vec::new(),
        }
    }

    /// Start a document: forget the previous one, keep the ids `script` already has (a recovery
    /// file), repair duplicates, and give every other paragraph its first id.
    pub fn open(&mut self, script: &mut Script) {
        self.live.clear();
        self.tombs.clear();
        self.tombs_by_fingerprint.clear();
        self.events.clear();
        self.ambiguities.clear();
        let carried = script.paras.iter().any(|p| p.id.is_some());
        let mut stamped = 0;
        for i in 0..script.paras.len() {
            match script.paras[i].id {
                Some(id) if self.live.insert(id) => {}
                dup => {
                    let fresh = self.fresh(&IdSet::default());
                    self.live.insert(fresh);
                    script.paras[i].id = Some(fresh);
                    if let Some(id) = dup {
                        self.push(EventKind::Conflict { id, other: Some(fresh), kind: ConflictKind::DuplicateOnLoad });
                    } else if carried {
                        self.push(EventKind::MissingIdOnLoad { para: i, fresh });
                    } else {
                        stamped += 1;
                    }
                }
            }
        }
        if stamped > 0 {
            self.push(EventKind::Stamped { count: stamped });
        }
    }

    /// Let the next completion take `id` back for the paragraph whose text has `fingerprint`: a block
    /// of the saved version that this session never saw, which the author says that paragraph is.
    /// Nothing happens when `id` is live. Undo and redo then retire and revive it as any block.
    pub fn expect_revival(&mut self, id: BlockId, fingerprint: Fingerprint) {
        if self.live.contains(&id) {
            return;
        }
        let seq = self.events.len() as u64;
        match self.unretire(id) {
            Some(old) => self.retire(Tombstone { fingerprint, seq, ..old }),
            None => self.retire(Tombstone { id, fingerprint, reason: Retirement::Deleted, prev: None, next: None, text_len: 0, seq }),
        }
    }

    /// Whether `script` carries exactly the ids the registry last saw. It holds after `open` and
    /// after every `complete`; when it does not, the next `complete` repairs the script first.
    pub fn observes(&self, script: &Script) -> bool {
        self.live.matches(script.paras.iter().map(|p| p.id))
    }

    /// The journal since the document was opened.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The events a person should look at.
    pub fn attention(&self) -> impl Iterator<Item = &Event> {
        self.events.iter().filter(|e| e.kind.needs_attention())
    }

    pub fn tombstone(&self, id: BlockId) -> Option<&Tombstone> {
        self.tombs.get(&id)
    }

    pub fn is_retired(&self, id: BlockId) -> bool {
        self.tombs.contains_key(&id)
    }

    /// Whether the registry has ever seen `id` in this document: live or retired.
    pub fn knows(&self, id: BlockId) -> bool {
        self.live.contains(&id) || self.tombs.contains_key(&id)
    }

    pub fn ambiguities(&self) -> &[Ambiguity] {
        &self.ambiguities
    }

    /// The ordered `[(BlockId, fingerprint, scene_id)]`, the tombstones and the ambiguities a
    /// store needs to save `script` (ADR-003 section 16). Hashes every paragraph.
    pub fn export_mapping(&self, script: &Script) -> Mapping {
        let mut scene = None;
        let mut blocks = Vec::with_capacity(script.paras.len());
        for p in &script.paras {
            let Some(id) = p.id else { continue };
            if p.element == Element::SceneHeading {
                scene = Some(SceneId(id));
            }
            blocks.push(MappedBlock { block_id: id, fingerprint: Fingerprint::of(&p.text), scene_id: scene });
        }
        let mut tombstones: Vec<Tombstone> = self.tombs.values().cloned().collect();
        tombstones.sort_by_key(|t| t.seq);
        Mapping { blocks, tombstones, ambiguities: self.ambiguities.clone() }
    }

    fn push(&mut self, kind: EventKind) {
        let seq = self.events.len() as u64;
        self.events.push(Event { seq, kind });
    }

    /// An id used nowhere: not live, not retired, not in `taken`.
    fn fresh(&mut self, taken: &IdSet) -> BlockId {
        loop {
            let id = self.id_gen.next_id();
            if !self.live.contains(&id) && !self.tombs.contains_key(&id) && !taken.contains(&id) {
                return id;
            }
        }
    }

    fn retire(&mut self, t: Tombstone) {
        self.tombs_by_fingerprint.entry(t.fingerprint.clone()).or_default().push(t.id);
        self.tombs.insert(t.id, t);
    }

    fn unretire(&mut self, id: BlockId) -> Option<Tombstone> {
        let t = self.tombs.remove(&id)?;
        if let Some(v) = self.tombs_by_fingerprint.get_mut(&t.fingerprint) {
            v.retain(|x| *x != id);
        }
        Some(t)
    }
}

/// The scene paragraph `para` belongs to: the nearest heading at or before it.
pub fn scene_id_of(script: &Script, para: usize) -> Option<SceneId> {
    let upto = para.min(script.paras.len().checked_sub(1)?);
    script.paras[..=upto].iter().rev().find(|p| p.element == Element::SceneHeading).and_then(|p| p.id).map(SceneId)
}

/// Whether `scene` still exists: its block is still a scene heading.
pub fn scene_exists(script: &Script, scene: SceneId) -> bool {
    script.paras.iter().any(|p| p.id == Some(scene.0) && p.element == Element::SceneHeading)
}

/// The paragraph index holding `id`, if it is in the script.
pub fn resolve(script: &Script, id: BlockId) -> Option<usize> {
    script.paras.iter().position(|p| p.id == Some(id))
}
