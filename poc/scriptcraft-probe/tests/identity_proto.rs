//! Prototype of the identity mechanisms weighed by ADR-001 (SC-003). Test support only: not a
//! production resolver, and shared by `identity_spike.rs` and `identity_adversarial.rs` through
//! `#[path]`. Ids are plain counters here; production uses UUIDv7 (see the ADR).
//!
//! Two independent mechanisms live here so the tests can cross-check them:
//! - the *carrier*: an id stored inside the upstream `Para` (the spike borrows `Para::bookmark`,
//!   whose split/join/move/paste rules are the ones an `id` field would inherit);
//! - the *matcher*: a staged, conservative old-to-new paragraph matcher (DATA-022), usable on
//!   its own for external edits and as an audit of the carrier after every command.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};

use scriptcraft_doc::{Element, Para, Script};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u64);

/// Mints ids from a monotonic counter: an id is never handed out twice.
pub struct Minter {
    next: u64,
}

impl Minter {
    pub fn new() -> Self {
        Minter { next: 1 }
    }
    pub fn mint(&mut self) -> BlockId {
        let id = BlockId(self.next);
        self.next += 1;
        id
    }
}

// ---------------------------------------------------------------------------------------------
// Carrier: the id travels inside the upstream paragraph.
// ---------------------------------------------------------------------------------------------

const CARRIER_PREFIX: &str = "sc-";

pub fn carried(p: &Para) -> Option<BlockId> {
    p.bookmark.as_deref()?.strip_prefix(CARRIER_PREFIX)?.parse().ok().map(BlockId)
}

pub fn set_carried(p: &mut Para, id: Option<BlockId>) {
    p.bookmark = id.map(|i| format!("{CARRIER_PREFIX}{}", i.0));
}

pub fn carried_ids(s: &Script) -> Vec<Option<BlockId>> {
    s.paras.iter().map(carried).collect()
}

/// The scene ids of a script: the block id of each heading paragraph (ADR-001: SceneId = the
/// BlockId of its heading). Paragraphs before the first heading belong to no scene.
pub fn scene_ids(s: &Script) -> Vec<(usize, BlockId)> {
    s.paras.iter().enumerate().filter(|(_, p)| p.element == Element::SceneHeading).filter_map(|(i, p)| carried(p).map(|id| (i, id))).collect()
}

// ---------------------------------------------------------------------------------------------
// Fingerprints and similarity.
// ---------------------------------------------------------------------------------------------

/// What the sidecar would store per block (production: element, SHA-256 of the text, length,
/// neighbour hashes; the spike keeps the text itself).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Fp {
    pub element: Element,
    pub text: String,
}

pub fn fingerprint(p: &Para) -> Fp {
    Fp { element: p.element, text: p.text.clone() }
}

pub fn fingerprints(s: &Script) -> Vec<Fp> {
    s.paras.iter().map(fingerprint).collect()
}

fn bigrams(t: &str) -> HashMap<(char, char), usize> {
    let cs: Vec<char> = t.to_lowercase().chars().collect();
    let mut m = HashMap::new();
    for w in cs.windows(2) {
        if let [a, b] = w {
            *m.entry((*a, *b)).or_insert(0) += 1;
        }
    }
    m
}

/// Dice coefficient over character bigrams (chars, never bytes), scaled down when the element
/// differs. 1.0 means same text and element.
pub fn similarity(a: &Fp, b: &Fp) -> f64 {
    let (ta, tb) = (a.text.to_lowercase(), b.text.to_lowercase());
    let base = if ta == tb {
        1.0
    } else if ta.chars().count() < 2 || tb.chars().count() < 2 {
        0.0
    } else {
        let (ba, bb) = (bigrams(&ta), bigrams(&tb));
        let common: usize = ba.iter().map(|(k, n)| (*n).min(bb.get(k).copied().unwrap_or(0))).sum();
        let total: usize = ba.values().sum::<usize>() + bb.values().sum::<usize>();
        2.0 * common as f64 / total as f64
    };
    if a.element == b.element { base } else { base * 0.9 }
}

// ---------------------------------------------------------------------------------------------
// Matcher: old paragraphs -> new paragraphs, staged and conservative (DATA-022).
// ---------------------------------------------------------------------------------------------

/// Accept an in-place edit only above this score, as the unique mutual best.
pub const THRESHOLD: f64 = 0.60;
/// The best candidate must beat the runner-up by at least this much.
pub const MARGIN: f64 = 0.15;
/// Below the threshold but above this, a candidate is flagged for review instead of dropped.
pub const WEAK: f64 = 0.50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Pair supplied by a known command or a trusted carrier.
    Explicit,
    /// Exact content on the monotone backbone (longest common subsequence) and not slidable.
    Aligned,
    /// Exact content moved or copied: a maximal run no other run of equal length competes with.
    Run,
    /// Exact concatenation: one block became two, or two became one.
    Concat,
    /// Edited in place: similar enough, mutual best, with margin, between matched neighbours.
    Scored,
}

impl Stage {
    /// Stages that rely on exact content, safe enough to repair a lost carrier.
    pub fn is_exact(self) -> bool {
        matches!(self, Stage::Explicit | Stage::Aligned | Stage::Run | Stage::Concat)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Matched {
        old: usize,
        stage: Stage,
    },
    Fresh,
    /// Several old paragraphs (or one with several candidates) fit: refused, flagged.
    Ambiguous {
        candidates: Vec<usize>,
    },
}

#[derive(Debug)]
pub struct Matching {
    pub new: Vec<Slot>,
    pub old_to_new: Vec<Option<(usize, Stage)>>,
    /// Old paragraphs with no counterpart and no plausible candidate.
    pub gone: Vec<usize>,
    /// Old paragraphs with several plausible new counterparts: (old, candidates).
    pub ambiguous_old: Vec<(usize, Vec<usize>)>,
    /// Joins: (absorbed old, surviving old).
    pub merged: Vec<(usize, usize)>,
    /// Splits: (old, the new half that did not keep its id).
    pub split_off: Vec<(usize, usize)>,
}

struct State {
    o2n: Vec<Option<(usize, Stage)>>,
    n2o: Vec<Option<(usize, Stage)>>,
    /// Positions whose identity content cannot decide (slidable hunks, tied runs).
    contested_old: Vec<bool>,
    contested_new: Vec<bool>,
    /// Declared by a hint as deleted (old) or freshly created (new): not left to the matcher.
    retired_old: Vec<bool>,
    retired_new: Vec<bool>,
}

impl State {
    fn free_old(&self, o: usize) -> bool {
        self.o2n.get(o).is_some_and(Option::is_none) && !self.contested_old[o] && !self.retired_old[o]
    }
    fn free_new(&self, n: usize) -> bool {
        self.n2o.get(n).is_some_and(Option::is_none) && !self.contested_new[n] && !self.retired_new[n]
    }
    fn bind(&mut self, o: usize, n: usize, st: Stage) {
        if self.free_old(o) && self.free_new(n) {
            self.o2n[o] = Some((n, st));
            self.n2o[n] = Some((o, st));
        }
    }
    fn unbind_old(&mut self, o: usize) {
        if let Some((n, _)) = self.o2n[o].take() {
            self.n2o[n] = None;
        }
    }
    fn paired(&self, o: usize, n: usize) -> bool {
        self.o2n.get(o).copied().flatten().is_some_and(|(x, _)| x == n)
    }
    /// The two paragraphs sit between neighbours that are matched to each other (the document
    /// edges count as matched).
    fn consistent(&self, o: usize, n: usize) -> bool {
        let (no, nn) = (self.o2n.len(), self.n2o.len());
        let left = (o == 0 && n == 0) || (o > 0 && n > 0 && self.paired(o - 1, n - 1));
        let right = (o + 1 == no && n + 1 == nn) || (o + 1 < no && n + 1 < nn && self.paired(o + 1, n + 1));
        left || right
    }
}

fn lower_concat(a: &str, b: &str) -> String {
    format!("{a}{b}").to_lowercase()
}

/// Longest common subsequence of equal fingerprints, as monotone (old, new) pairs.
fn lcs_pairs(old: &[Fp], new: &[Fp]) -> Vec<(usize, usize)> {
    let pre = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suf = old[pre..].iter().rev().zip(new[pre..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (om, nm) = (&old[pre..old.len() - suf], &new[pre..new.len() - suf]);
    let (n, m) = (om.len(), nm.len());
    let mut t = vec![0u32; (n + 1) * (m + 1)];
    let w = m + 1;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i * w + j] = if om[i] == nm[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    let mut out: Vec<(usize, usize)> = (0..pre).map(|i| (i, i)).collect();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if om[i] == nm[j] {
            out.push((pre + i, pre + j));
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out.extend((0..suf).map(|k| (old.len() - suf + k, new.len() - suf + k)));
    out
}

/// Bind maximal exact runs among free paragraphs. A run is bound only when no other run at
/// least as long shares one of its old or new positions.
fn bind_runs(st: &mut State, old: &[Fp], new: &[Fp]) {
    let (no, nn) = (old.len(), new.len());
    loop {
        let mut runs: Vec<(usize, usize, usize)> = Vec::new();
        for o in 0..no {
            for n in 0..nn {
                if st.free_old(o) && st.free_new(n) && old[o] == new[n] {
                    let starts_run = !(o > 0 && n > 0 && st.free_old(o - 1) && st.free_new(n - 1) && old[o - 1] == new[n - 1]);
                    if starts_run {
                        let mut len = 1;
                        while o + len < no && n + len < nn && st.free_old(o + len) && st.free_new(n + len) && old[o + len] == new[n + len] {
                            len += 1;
                        }
                        // An empty paragraph says nothing about which one it is.
                        if (0..len).any(|k| !old[o + k].text.is_empty()) {
                            runs.push((o, n, len));
                        }
                    }
                }
            }
        }
        let overlaps =
            |a: &(usize, usize, usize), b: &(usize, usize, usize)| (a.0 < b.0 + b.2 && b.0 < a.0 + a.2) || (a.1 < b.1 + b.2 && b.1 < a.1 + a.2);
        let winners: Vec<(usize, usize, usize)> =
            runs.iter().copied().filter(|r| !runs.iter().any(|q| q != r && q.2 >= r.2 && overlaps(r, q))).collect();
        if winners.is_empty() {
            return;
        }
        for (o, n, len) in winners {
            for k in 0..len {
                st.bind(o + k, n + k, Stage::Run);
            }
        }
    }
}

pub fn match_blocks(old: &[Fp], new: &[Fp], explicit: &[(usize, usize)]) -> Matching {
    match_core(old, new, explicit, &[], &[])
}

/// How much to trust a hinted pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairKind {
    /// The paragraph did not change: accepted only if the content is equal.
    Same,
    /// Edited in place, known from the command's parameters: accepted as is.
    InPlace,
    /// Survivor of a merge: accepted only if the content is related to the old block.
    Joined,
}

/// Minimum similarity for a `Joined` pair.
pub const HINT_FLOOR: f64 = 0.30;

/// A command's own account of what it did, derived from its id and parameters (never from ids).
#[derive(Clone, Debug, Default)]
pub struct Hint {
    pub pairs: Vec<(usize, usize, PairKind)>,
    pub fresh_new: Vec<usize>,
    pub gone_old: Vec<usize>,
}

/// Match with a hint. A pair is kept only if the content agrees with it; the others are dropped
/// and counted, and the matcher decides alone.
pub fn match_hinted(old: &[Fp], new: &[Fp], hint: &Hint) -> (Matching, usize) {
    let mut rejected = 0;
    let mut explicit = Vec::new();
    for &(o, n, kind) in &hint.pairs {
        let ok = o < old.len()
            && n < new.len()
            && match kind {
                PairKind::Same => old[o] == new[n],
                PairKind::InPlace => true,
                PairKind::Joined => {
                    let (a, b) = (old[o].text.to_lowercase(), new[n].text.to_lowercase());
                    old[o] == new[n] || (!a.is_empty() && (b.starts_with(&a) || b.ends_with(&a))) || similarity(&old[o], &new[n]) >= HINT_FLOOR
                }
            };
        if ok {
            explicit.push((o, n));
        } else {
            rejected += 1;
        }
    }
    (match_core(old, new, &explicit, &hint.fresh_new, &hint.gone_old), rejected)
}

fn match_core(old: &[Fp], new: &[Fp], explicit: &[(usize, usize)], fresh_new: &[usize], gone_old: &[usize]) -> Matching {
    let (no, nn) = (old.len(), new.len());
    let mut st = State {
        o2n: vec![None; no],
        n2o: vec![None; nn],
        contested_old: vec![false; no],
        contested_new: vec![false; nn],
        retired_old: vec![false; no],
        retired_new: vec![false; nn],
    };
    for &n in fresh_new {
        if n < nn {
            st.retired_new[n] = true;
        }
    }
    for &o in gone_old {
        if o < no {
            st.retired_old[o] = true;
        }
    }
    let mut merged = Vec::new();
    let mut split_off = Vec::new();

    // (a) explicit correspondences.
    for &(o, n) in explicit {
        if o < no && n < nn {
            st.bind(o, n, Stage::Explicit);
        }
    }

    // (b1) moved, copied or shifted content: maximal exact runs. A run binds only when no other
    // run at least as long competes for any of its positions; ties stay free and get flagged.
    bind_runs(&mut st, old, new);

    // (b2) the monotone backbone: longest common subsequence over the paragraphs still free.
    let fo: Vec<usize> = (0..no).filter(|o| st.free_old(*o)).collect();
    let fnw: Vec<usize> = (0..nn).filter(|n| st.free_new(*n)).collect();
    let (sub_o, sub_n): (Vec<Fp>, Vec<Fp>) = (fo.iter().map(|o| old[*o].clone()).collect(), fnw.iter().map(|n| new[*n].clone()).collect());
    let pairs = lcs_pairs(&sub_o, &sub_n);
    for &(i, j) in &pairs {
        st.bind(fo[i], fnw[j], Stage::Aligned);
    }
    // An inserted or deleted run that can slide over an identical neighbour has no single
    // alignment: the paragraphs it could swap with are contested, not guessed.
    let mut bounds: Vec<(usize, usize)> = pairs.iter().map(|&(i, j)| (fo[i], fnw[j])).collect();
    bounds.sort_unstable();
    bounds.push((no, nn));
    let mut prev: Option<(usize, usize)> = None;
    for &(o, n) in &bounds {
        let (oa, na) = prev.map_or((0, 0), |(a, b)| (a + 1, b + 1));
        prev = Some((o, n));
        let gap_old: Vec<usize> = (oa..o).filter(|i| st.free_old(*i)).collect();
        let gap_new: Vec<usize> = (na..n).filter(|j| st.free_new(*j)).collect();
        if gap_old.is_empty() == gap_new.is_empty() {
            continue;
        }
        let contiguous = |g: &[usize]| g.last().zip(g.first()).is_none_or(|(l, f)| l - f + 1 == g.len());
        let (seq, gap, is_new) = if gap_old.is_empty() { (new, &gap_new, true) } else { (old, &gap_old, false) };
        if !contiguous(gap) {
            for i in gap {
                if is_new { st.contested_new[*i] = true } else { st.contested_old[*i] = true }
            }
            continue;
        }
        let (a, b) = (gap[0], gap[gap.len() - 1] + 1);
        let matched = |i: usize| if is_new { st.n2o[i].is_some() } else { st.o2n[i].is_some() };
        let mut l = 0;
        while a > l && seq[a - 1 - l] == seq[b - 1 - l] && matched(a - 1 - l) {
            l += 1;
        }
        let mut r = 0;
        while b + r < seq.len() && seq[a + r] == seq[b + r] && matched(b + r) {
            r += 1;
        }
        if l + r > 0 {
            for i in a - l..b + r {
                if is_new {
                    st.contested_new[i] = true;
                    if let Some((p, _)) = st.n2o[i] {
                        st.contested_old[p] = true;
                    }
                } else {
                    st.contested_old[i] = true;
                    if let Some((p, _)) = st.o2n[i] {
                        st.contested_new[p] = true;
                    }
                }
            }
        }
    }
    // Contested paragraphs lose their (arbitrary) alignment.
    // An explicit pair is never undone: it is a decision, not an alignment.
    let pinned = |st: &State, o: usize| matches!(st.o2n[o], Some((_, Stage::Explicit)));
    for o in 0..no {
        if st.contested_old[o] && !pinned(&st, o) {
            st.unbind_old(o);
        }
    }
    for n in 0..nn {
        if st.contested_new[n]
            && let Some((o, _)) = st.n2o[n]
            && !pinned(&st, o)
        {
            st.unbind_old(o);
        }
    }

    // (b2') content the backbone could not place (non-monotone moves): runs once more.
    bind_runs(&mut st, old, new);

    // (b3) exact concatenation: split (one old -> two new) and join (two old -> one new). Unique
    // pairing only; the half that keeps the id follows the text (the first, unless it is empty).
    let todo: Vec<usize> = (0..no).filter(|o| !old[*o].text.is_empty()).collect();
    for o in todo {
        if !st.free_old(o) {
            continue;
        }
        let want = old[o].text.to_lowercase();
        let hits: Vec<usize> = (0..nn.saturating_sub(1))
            .filter(|n| st.free_new(*n) && st.free_new(*n + 1) && lower_concat(&new[*n].text, &new[*n + 1].text) == want)
            .collect();
        if let [n] = hits.as_slice() {
            let rivals = (0..no).filter(|o2| st.free_old(*o2) && old[*o2].text.to_lowercase() == want).count();
            if rivals == 1 {
                let (keep, other) = if new[*n].text.is_empty() { (*n + 1, *n) } else { (*n, *n + 1) };
                st.bind(o, keep, Stage::Concat);
                split_off.push((o, other));
            }
        }
    }
    let todo: Vec<usize> = (0..nn).filter(|n| !new[*n].text.is_empty()).collect();
    for n in todo {
        if !st.free_new(n) {
            continue;
        }
        let want = new[n].text.to_lowercase();
        let hits: Vec<usize> = (0..no.saturating_sub(1))
            .filter(|o| st.free_old(*o) && st.free_old(*o + 1) && lower_concat(&old[*o].text, &old[*o + 1].text) == want)
            .collect();
        if let [o] = hits.as_slice() {
            let rivals = (0..nn).filter(|n2| st.free_new(*n2) && new[*n2].text.to_lowercase() == want).count();
            if rivals == 1 {
                // The survivor is the first block, unless it is empty: the id follows the text.
                if old[*o].text.is_empty() {
                    st.bind(*o + 1, n, Stage::Concat);
                    merged.push((*o, *o + 1));
                } else {
                    st.bind(*o, n, Stage::Concat);
                    merged.push((*o + 1, *o));
                }
            }
        }
    }

    // (c) edited in place: scored, between matched neighbours, mutual best, with margin.
    loop {
        let scored = |o: usize, st: &State| -> Vec<(usize, f64)> {
            let mut v: Vec<(usize, f64)> =
                (0..nn).filter(|n| st.free_new(*n) && st.consistent(o, *n)).map(|n| (n, similarity(&old[o], &new[n]))).collect();
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            v
        };
        let scored_new = |n: usize, st: &State| -> Vec<(usize, f64)> {
            let mut v: Vec<(usize, f64)> =
                (0..no).filter(|o| st.free_old(*o) && st.consistent(*o, n)).map(|o| (o, similarity(&old[o], &new[n]))).collect();
            v.sort_by(|a, b| b.1.total_cmp(&a.1));
            v
        };
        let mut picks = Vec::new();
        for o in (0..no).filter(|o| st.free_old(*o)) {
            let c = scored(o, &st);
            let Some(&(n, s1)) = c.first() else { continue };
            let s2 = c.get(1).map_or(0.0, |x| x.1);
            let back = scored_new(n, &st);
            let back_ok = back.first().is_some_and(|b| b.0 == o) && s1 - back.get(1).map_or(0.0, |x| x.1) >= MARGIN;
            if s1 >= THRESHOLD && s1 - s2 >= MARGIN && back_ok {
                picks.push((o, n));
            }
        }
        let mut bound = false;
        for (o, n) in picks {
            if st.free_old(o) && st.free_new(n) {
                st.bind(o, n, Stage::Scored);
                bound = true;
            }
        }
        if !bound {
            break;
        }
    }

    // Leftovers: flag anything plausible instead of silently dropping or attaching it.
    let mut ambiguous_old: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut amb_new: HashMap<usize, Vec<usize>> = HashMap::new();
    for o in 0..no {
        if st.o2n[o].is_some() || st.retired_old[o] {
            continue;
        }
        let c: Vec<usize> =
            (0..nn).filter(|n| st.n2o[*n].is_none() && !st.retired_new[*n] && (old[o] == new[*n] || similarity(&old[o], &new[*n]) >= WEAK)).collect();
        if !c.is_empty() {
            for n in &c {
                amb_new.entry(*n).or_default().push(o);
            }
            ambiguous_old.push((o, c));
        }
    }
    let new_slots: Vec<Slot> = (0..nn)
        .map(|n| match (st.n2o[n], amb_new.get(&n)) {
            (Some((old, stage)), _) => Slot::Matched { old, stage },
            (None, Some(c)) => Slot::Ambiguous { candidates: c.clone() },
            (None, None) => Slot::Fresh,
        })
        .collect();
    let gone = (0..no).filter(|o| st.o2n[*o].is_none() && !ambiguous_old.iter().any(|(a, _)| a == o)).collect();
    Matching { new: new_slots, old_to_new: st.o2n, gone, ambiguous_old, merged, split_off }
}

// ---------------------------------------------------------------------------------------------
// Registry and the completion pass run after every command (the carrier option).
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    Deleted,
    MergedInto(BlockId),
}

/// Identity state that does not live in the document. The *live* mapping is derived from the
/// script's carriers, so it cannot drift from the text; only history is stored here.
#[derive(Default, Clone)]
pub struct Registry {
    pub live: HashMap<BlockId, Fp>,
    pub tombstones: HashMap<BlockId, (Fp, Reason)>,
    /// An old id whose successor could not be decided: (old id, candidate new ids).
    pub ambiguous: Vec<(BlockId, Vec<BlockId>)>,
    pub ever_minted: HashSet<BlockId>,
}

#[derive(Default, Debug)]
pub struct Report {
    pub minted: Vec<BlockId>,
    pub tombstoned: Vec<(BlockId, Reason)>,
    pub revived: Vec<BlockId>,
    /// Ids that two paragraphs carried and that were resolved to one holder.
    pub duplicates_resolved: Vec<BlockId>,
    /// Carrier lost, restored from an exact content match.
    pub repaired: Vec<BlockId>,
    /// Carrier and content disagree: nothing was rewritten, a human must look.
    pub conflicts: Vec<String>,
    pub ambiguous: Vec<(BlockId, Vec<BlockId>)>,
    /// Ids this document never held (a clipboard from another document): replaced by new ones.
    pub foreign: Vec<BlockId>,
}

fn holders(ids: &[Option<BlockId>]) -> HashMap<BlockId, Vec<usize>> {
    let mut m: HashMap<BlockId, Vec<usize>> = HashMap::new();
    for (i, id) in ids.iter().enumerate() {
        if let Some(id) = id {
            m.entry(*id).or_default().push(i);
        }
    }
    m
}

/// Give every paragraph an id (document creation or first import).
pub fn stamp_initial(reg: &mut Registry, s: &mut Script, minter: &mut Minter) {
    for p in &mut s.paras {
        let id = minter.mint();
        reg.ever_minted.insert(id);
        set_carried(p, Some(id));
    }
    reg.live = s.paras.iter().filter_map(|p| carried(p).map(|i| (i, fingerprint(p)))).collect();
}

/// The central hook (`Session::run`): compare the script before and after a command and make
/// the ids consistent. Never rewrites a carrier that content contradicts; it reports instead.
pub fn complete(reg: &mut Registry, old: &Script, new: &mut Script, minter: &mut Minter) -> Report {
    complete_with(reg, old, new, minter, true)
}

/// Same, after a snapshot restore (undo, redo): the snapshot's ids are exact by construction, so
/// the content audit, which cannot know about history jumps, is skipped.
pub fn complete_restore(reg: &mut Registry, old: &Script, new: &mut Script, minter: &mut Minter) -> Report {
    complete_with(reg, old, new, minter, false)
}

fn complete_with(reg: &mut Registry, old: &Script, new: &mut Script, minter: &mut Minter, audit: bool) -> Report {
    let mut rep = Report::default();
    let old_ids = carried_ids(old);
    let (old_fp, new_fp) = (fingerprints(old), fingerprints(new));
    let old_pos: HashMap<BlockId, usize> = old_ids.iter().enumerate().filter_map(|(i, id)| id.map(|id| (id, i))).collect();

    // Audit: what content alone (no carrier) says about each old paragraph.
    let pure = match_blocks(&old_fp, &new_fp, &[]);

    // Duplicated carriers (a clone path nobody instrumented): keep the one the old script's
    // context points at, otherwise neither and flag.
    let mut new_ids = carried_ids(new);
    let mut ambiguous_dups: Vec<(BlockId, Vec<usize>)> = Vec::new();
    for (id, hs) in holders(&new_ids).into_iter().filter(|(_, h)| h.len() > 1) {
        let keeper = old_pos.get(&id).and_then(|j| {
            let hit: Vec<usize> =
                hs.iter().copied().filter(|h| matches!(pure.new[*h], Slot::Matched { old, stage } if old == *j && stage.is_exact())).collect();
            (hit.len() == 1).then(|| hit[0])
        });
        rep.duplicates_resolved.push(id);
        for h in &hs {
            if Some(*h) != keeper {
                set_carried(&mut new.paras[*h], None);
            }
        }
        if keeper.is_none() {
            ambiguous_dups.push((id, hs));
        }
    }
    new_ids = carried_ids(new);

    // Audit: a carrier that content contradicts is reported, never silently trusted or fixed.
    // New side first: a paragraph that carries X but whose text is exactly another block Y.
    for (i, id) in new_ids.iter().enumerate().filter(|_| audit) {
        let (Some(id), Some(&j)) = (id, id.as_ref().and_then(|x| old_pos.get(x))) else { continue };
        if let Slot::Matched { old: j2, stage } = pure.new[i]
            && stage.is_exact()
            && j2 != j
            && old_fp[j2] != old_fp[j]
            && !new_fp[i].text.is_empty()
        {
            rep.conflicts.push(format!("paragraph {i} carries block {} but its text is exactly block {:?}", id.0, old_ids[j2].map(|b| b.0)));
        }
    }
    let now: HashMap<BlockId, usize> = holders(&new_ids).into_iter().map(|(i, h)| (i, h[0])).collect();
    for (j, id) in old_ids.iter().enumerate().filter(|_| audit) {
        let (Some(id), Some(&c)) = (id, id.as_ref().and_then(|i| now.get(i))) else { continue };
        if let Some((p, stage)) = pure.old_to_new[j]
            && stage.is_exact()
            && p != c
            && new_fp[p] != new_fp[c]
            && !new_fp[c].text.is_empty()
        {
            rep.conflicts.push(format!("block {} is carried by paragraph {c} but its content is at paragraph {p}", id.0));
        }
    }

    // Lost carriers: restore only from an exact, unambiguous match; otherwise mint.
    let in_new: HashSet<BlockId> = new_ids.iter().flatten().copied().collect();
    let skip: HashSet<BlockId> = ambiguous_dups.iter().map(|(i, _)| *i).collect();
    let mut used = in_new.clone();
    let mut fresh_for: Vec<usize> = Vec::new();
    for i in 0..new.paras.len() {
        if new_ids[i].is_some() {
            continue;
        }
        let repair = match pure.new[i] {
            Slot::Matched { old: j, stage } if stage.is_exact() => old_ids[j].filter(|id| !used.contains(id) && !skip.contains(id)),
            _ => None,
        };
        match repair {
            Some(id) => {
                set_carried(&mut new.paras[i], Some(id));
                used.insert(id);
                rep.repaired.push(id);
            }
            None => fresh_for.push(i),
        }
    }

    // Tombstoned ids coming back: revive only with the same content, never for other content.
    for i in 0..new.paras.len() {
        let Some(id) = carried(&new.paras[i]) else { continue };
        if let Some((fp, _)) = reg.tombstones.get(&id).cloned() {
            if fp == new_fp[i] {
                reg.tombstones.remove(&id);
                rep.revived.push(id);
            } else {
                set_carried(&mut new.paras[i], None);
                fresh_for.push(i);
                rep.conflicts.push(format!("tombstoned block {} reappeared with other content", id.0));
            }
        } else if !old_pos.contains_key(&id) && !reg.live.contains_key(&id) {
            set_carried(&mut new.paras[i], None);
            fresh_for.push(i);
            rep.foreign.push(id);
        }
    }

    // Mint for what is left (and for ambiguous duplicates: both sides get new ids).
    fresh_for.sort_unstable();
    fresh_for.dedup();
    let mut minted_at: HashMap<usize, BlockId> = HashMap::new();
    for i in fresh_for {
        let id = minter.mint();
        reg.ever_minted.insert(id);
        set_carried(&mut new.paras[i], Some(id));
        minted_at.insert(i, id);
        rep.minted.push(id);
    }
    for (id, hs) in &ambiguous_dups {
        let cands: Vec<BlockId> = hs.iter().filter_map(|h| minted_at.get(h).copied()).collect();
        reg.ambiguous.push((*id, cands.clone()));
        rep.ambiguous.push((*id, cands));
    }

    // Tombstone what vanished.
    let final_ids = carried_ids(new);
    let live_now: HashSet<BlockId> = final_ids.iter().flatten().copied().collect();
    let amb_old: HashSet<BlockId> = ambiguous_dups.iter().map(|(i, _)| *i).collect();
    for (j, id) in old_ids.iter().enumerate() {
        let Some(id) = id else { continue };
        if live_now.contains(id) || amb_old.contains(id) {
            continue;
        }
        let reason = pure
            .merged
            .iter()
            .find(|(absorbed, _)| *absorbed == j)
            .and_then(|(_, survivor)| old_ids[*survivor])
            .filter(|s| live_now.contains(s))
            .map_or(Reason::Deleted, Reason::MergedInto);
        reg.tombstones.insert(*id, (old_fp[j].clone(), reason.clone()));
        rep.tombstoned.push((*id, reason));
    }
    reg.live = final_ids.iter().enumerate().filter_map(|(i, id)| id.map(|id| (id, fingerprint(&new.paras[i])))).collect();
    rep
}

/// Registry invariants that must hold after every completion.
pub fn check_invariants(reg: &Registry, s: &Script) -> Result<(), String> {
    let ids = carried_ids(s);
    let mut seen = HashSet::new();
    for (i, id) in ids.iter().enumerate() {
        let id = id.ok_or_else(|| format!("paragraph {i} has no id"))?;
        if !seen.insert(id) {
            return Err(format!("id {} carried twice", id.0));
        }
        if reg.tombstones.contains_key(&id) {
            return Err(format!("id {} is both live and tombstoned", id.0));
        }
        if !reg.ever_minted.contains(&id) {
            return Err(format!("id {} was never minted", id.0));
        }
    }
    Ok(())
}

/// Mirror of `paste_paras` (crates/engine/src/cmd/edit.rs): the pasted copy gets no id when the
/// script already holds it, exactly as bookmarks are treated there; a cut-and-paste keeps it.
pub fn paste_paras_hooked(s: &mut Script, at: usize, paras: &[Para]) {
    let live: HashSet<BlockId> = s.paras.iter().filter_map(carried).collect();
    for (k, p) in paras.iter().enumerate() {
        let mut p = p.clone();
        if carried(&p).is_some_and(|id| live.contains(&id)) {
            set_carried(&mut p, None);
        }
        s.paras.insert(at + k, p);
    }
}

/// What `Script::delete_range` must do for ids (crates/doc/src/lib.rs): when the first paragraph
/// loses its whole text and the last keeps a tail, the id follows the surviving text. Upstream
/// keeps the first paragraph's carrier (and `inherit_anchors` hands a missing one to the first
/// removed paragraph), which swaps ids when a scene is cut from heading to heading.
pub fn delete_range_instrumented(s: &mut Script, a: scriptcraft_doc::Pos, b: scriptcraft_doc::Pos) {
    let (a, b) = (s.clamp(a), s.clamp(b));
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    let a_id = s.paras.get(a.para).and_then(carried);
    let b_id = s.paras.get(b.para).and_then(carried);
    let tail_len = s.paras.get(b.para).map_or(0, |p| p.len().saturating_sub(b.off));
    s.delete_range(a, b);
    if a.para < b.para
        && let Some(p) = s.paras.get_mut(a.para)
    {
        let id = if a.off > 0 || tail_len == 0 { a_id } else { b_id };
        set_carried(p, id);
    }
}
