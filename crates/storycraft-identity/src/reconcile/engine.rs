//! The stages of [`super::reconcile`]. Everything is indexed by position: `i` in the saved
//! blocks, `j` in the new script. A pair is never decided on one weak signal.

use std::collections::{HashMap, HashSet};

use scriptcraft_doc::{BlockId, Element, Script};

use super::signature::{AFFIX_CHARS, Signature};
use super::{
    Correspondence, HEADING_BODY_SHARE, MARGIN, MATCH_THRESHOLD, MIN_CONTENT, MIN_STRUCTURE, MergeGuess, Move, PAIR_BUDGET, REVIEW_CONTENT,
    REVIEW_STRUCTURE, REVIEW_THRESHOLD, Reconciled, Reconciliation, Resolution, Review, SavedBlock, SavedMapping, SplitGuess, WEIGHT_CONTENT,
    WEIGHT_NEIGHBOURS, WEIGHT_SCENE, WINDOW,
};
use crate::ids::Fingerprint;

/// Pairs below this content similarity are not even scored (a scene heading is the exception).
const PAIR_FLOOR: f32 = 0.25;
/// Scoring rounds: each accepted pair gives its neighbours a better structure score.
const MAX_ROUNDS: usize = 8;
/// A block is a cut or a merge of at most this many parts.
const MAX_PARTS: usize = 6;
/// Characters a join or a cut may drop between two parts (a space, one or two line breaks).
const SEPARATOR_CHARS: u32 = 2;
/// How much of a text its parts must rebuild to be called a split or a merge.
const CUT_SIMILARITY: f32 = 0.85;
/// Two candidates whose content differs by less than this are told apart by structure only.
const NEAR_CONTENT: f32 = 0.15;
/// Verbatim twins are told apart by scene only when their scenes differ by this much of the
/// saved scene's matched blocks and the loser's scene is explained by another saved scene:
/// neighbours alone never decide between identical texts.
const SCENE_SETTLES: f32 = 0.5;
/// How far apart the parts of a cut block may land.
const CUT_REACH: usize = 3;
/// How much of a block two edited paragraphs side by side must cover to be its pieces.
const CUT_RIVAL_SIMILARITY: f32 = 0.70;
const EPS: f32 = 1e-6;

const LEFT: u8 = 1;
const RIGHT: u8 = 2;

type Key = (u64, Element);

#[derive(Clone, Copy)]
enum How {
    Explicit,
    Exact,
    Scored(f32),
    Split,
    Merged,
}

struct Engine<'a> {
    old: &'a [SavedBlock],
    new_sig: Vec<Signature>,
    new_kind: Vec<Element>,
    new_fp: Vec<Fingerprint>,
    o2n: Vec<Option<usize>>,
    n2o: Vec<Option<usize>>,
    how: Vec<Option<How>>,
    absorbed: Vec<bool>,
    splits: Vec<(usize, Vec<usize>)>,
    merges: Vec<(Vec<usize>, usize)>,
    candidates: Vec<Vec<usize>>,
    /// Texts that occur more than once on one side: never matched by elimination alone.
    repeated: HashSet<Key>,
    /// Saved blocks that some edited paragraphs, side by side, look like the pieces of.
    cut_rivals: HashSet<usize>,
}

pub(super) fn run(saved: &SavedMapping, explicit: &[Correspondence], new: &Script) -> Reconciliation {
    let m = new.paras.len();
    let mut e = Engine {
        old: &saved.blocks,
        new_sig: new.paras.iter().map(|p| Signature::of(&p.text)).collect(),
        new_kind: new.paras.iter().map(|p| p.element).collect(),
        new_fp: new.paras.iter().map(|p| Fingerprint::of(&p.text)).collect(),
        o2n: vec![None; saved.blocks.len()],
        n2o: vec![None; m],
        how: vec![None; m],
        absorbed: vec![false; saved.blocks.len()],
        splits: Vec::new(),
        merges: Vec::new(),
        candidates: vec![Vec::new(); m],
        repeated: HashSet::new(),
        cut_rivals: HashSet::new(),
    };
    e.explicit(explicit);
    e.exact();
    e.cuts();
    e.scored();
    e.finish()
}

impl Engine<'_> {
    fn n(&self) -> usize {
        self.old.len()
    }

    fn m(&self) -> usize {
        self.n2o.len()
    }

    fn okey(&self, i: usize) -> Key {
        (self.old[i].signature.key(), self.old[i].kind)
    }

    fn nkey(&self, j: usize) -> Key {
        (self.new_sig[j].key(), self.new_kind[j])
    }

    fn free_o(&self, i: usize) -> bool {
        self.o2n[i].is_none() && !self.absorbed[i]
    }

    fn free_n(&self, j: usize) -> bool {
        self.n2o[j].is_none()
    }

    fn assign(&mut self, i: usize, j: usize, how: How) {
        self.o2n[i] = Some(j);
        self.n2o[j] = Some(i);
        self.how[j] = Some(how);
    }

    /// Stage (a): a correspondence binds its block to the one paragraph with that fingerprint.
    /// Several such paragraphs are told apart by their neighbours or left alone.
    fn explicit(&mut self, explicit: &[Correspondence]) {
        let by_id: HashMap<BlockId, usize> = self.old.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
        let fps = self.new_fp.clone();
        let mut by_fp: HashMap<&Fingerprint, Vec<usize>> = HashMap::new();
        let mut by_key: HashMap<Key, Vec<usize>> = HashMap::new();
        for (j, fp) in fps.iter().enumerate() {
            by_fp.entry(fp).or_default().push(j);
            by_key.entry(self.nkey(j)).or_default().push(j);
        }
        let mut chosen = Vec::new();
        for c in explicit {
            let Some(&i) = by_id.get(&c.block_id) else { continue };
            if self.o2n[i].is_some() {
                continue;
            }
            let mut js: Vec<usize> = by_fp.get(&c.fingerprint).cloned().unwrap_or_default();
            if c.fingerprint == self.old[i].fingerprint {
                js.extend(by_key.get(&self.okey(i)).into_iter().flatten().copied());
            }
            js.retain(|&j| self.free_n(j) && !chosen.contains(&j));
            js.sort_unstable();
            js.dedup();
            let pick = match js.as_slice() {
                [] => None,
                [j] => Some(*j),
                _ => {
                    let agree = |j: usize| {
                        let prev = i > 0 && j > 0 && self.okey(i - 1) == self.nkey(j - 1);
                        let next = i + 1 < self.n() && j + 1 < self.m() && self.okey(i + 1) == self.nkey(j + 1);
                        usize::from(prev) + usize::from(next)
                    };
                    let best = js.iter().map(|&j| agree(j)).max().unwrap_or(0);
                    let top: Vec<usize> = js.iter().copied().filter(|&j| agree(j) == best).collect();
                    if best > 0 && top.len() == 1 { Some(top[0]) } else { None }
                }
            };
            if let Some(j) = pick {
                chosen.push(j);
                self.assign(i, j, How::Explicit);
            }
        }
    }

    /// Stage (b): same normalized text and kind. A text that is alone on both sides matches;
    /// copies are told apart by [`Engine::anchored`].
    fn exact(&mut self) {
        let mut seen: HashMap<Key, usize> = HashMap::new();
        for i in 0..self.n() {
            *seen.entry(self.okey(i)).or_default() += 1;
        }
        self.repeated.extend(seen.iter().filter(|(_, c)| **c > 1).map(|(k, _)| *k));
        seen.clear();
        for j in 0..self.m() {
            *seen.entry(self.nkey(j)).or_default() += 1;
        }
        self.repeated.extend(seen.iter().filter(|(_, c)| **c > 1).map(|(k, _)| *k));
        self.cut_rivals = self.find_cut_rivals();
        loop {
            let unique = self.unique_exact();
            if !self.anchored() && !unique {
                break;
            }
        }
    }

    /// A text that is alone among the free blocks on both sides. A text that repeats elsewhere
    /// is matched this way only with a matched neighbour beside it.
    fn unique_exact(&mut self) -> bool {
        let mut groups: HashMap<Key, (Vec<usize>, Vec<usize>)> = HashMap::new();
        for i in (0..self.n()).filter(|&i| self.free_o(i) && !self.old[i].signature.is_empty()) {
            groups.entry(self.okey(i)).or_default().0.push(i);
        }
        for j in (0..self.m()).filter(|&j| self.free_n(j) && !self.new_sig[j].is_empty()) {
            groups.entry(self.nkey(j)).or_default().1.push(j);
        }
        let mut pairs: Vec<(usize, usize)> =
            groups.values().filter_map(|(os, ns)| if let ([i], [j]) = (os.as_slice(), ns.as_slice()) { Some((*i, *j)) } else { None }).collect();
        pairs.sort_unstable();
        let old_keys: HashSet<Key> = groups.iter().filter(|(_, g)| !g.0.is_empty()).map(|(k, _)| *k).collect();
        let edited: Vec<usize> = groups.iter().filter(|(k, _)| !old_keys.contains(*k)).flat_map(|(_, g)| g.1.iter().copied()).collect();
        let mut found = false;
        for (i, j) in pairs {
            let side = |step| self.corresponds(i, j, step);
            if self.repeated.contains(&self.okey(i)) && !(side(-1) || side(1)) {
                continue;
            }
            if self.cut_rivals.contains(&i) || self.outflanked(i, j, &edited) {
                continue;
            }
            self.assign(i, j, How::Exact);
            found = true;
        }
        found
    }

    /// The free saved blocks that two edited paragraphs within reach of each other could be the
    /// two pieces of: together about as long, each shorter, and covering its bigrams.
    fn find_cut_rivals(&self) -> HashSet<usize> {
        let old_keys: HashSet<Key> = (0..self.n()).filter(|&i| self.free_o(i)).map(|i| self.okey(i)).collect();
        let edited: Vec<usize> =
            (0..self.m()).filter(|&j| self.free_n(j) && !self.new_sig[j].is_empty() && !old_keys.contains(&self.nkey(j))).collect();
        let long = |i: usize| self.old[i].signature.chars() >= 2 * AFFIX_CHARS as u32;
        let (mut by_prefix, mut by_suffix): (HashMap<u32, Vec<usize>>, HashMap<u32, Vec<usize>>) = (HashMap::new(), HashMap::new());
        for i in (0..self.n()).filter(|&i| self.free_o(i) && long(i)) {
            by_prefix.entry(self.old[i].signature.prefix()).or_default().push(i);
            by_suffix.entry(self.old[i].signature.suffix()).or_default().push(i);
        }
        let mut out = HashSet::new();
        for (a, &k1) in edited.iter().enumerate() {
            for &k2 in edited[a + 1..].iter().take_while(|&&k| k <= k1 + CUT_REACH) {
                let (s1, s2) = (&self.new_sig[k1], &self.new_sig[k2]);
                let heads = by_prefix.get(&s1.prefix()).into_iter().flatten();
                let tails = by_suffix.get(&s2.suffix()).into_iter().flatten();
                for &i in heads.chain(tails) {
                    let o = &self.old[i];
                    let (long_chars, a_chars, b_chars) = (o.signature.chars(), s1.chars(), s2.chars());
                    let pieces = a_chars * 20 < long_chars * 17 && b_chars * 20 < long_chars * 17 && (a_chars + b_chars) * 5 >= long_chars * 4;
                    if pieces
                        && o.kind == self.new_kind[k1]
                        && o.kind == self.new_kind[k2]
                        && o.signature.similarity_to_union(&[s1, s2]) + EPS >= CUT_RIVAL_SIMILARITY
                    {
                        out.insert(i);
                    }
                }
            }
        }
        out
    }

    /// Whether an edited paragraph resembling saved block `i` sits at least as well in its
    /// place as the verbatim `j`: then `j` is a copy, or the edit is the block, and neither is
    /// settled here. A paragraph whose own text no saved block has is `edited`.
    fn outflanked(&self, i: usize, j: usize, edited: &[usize]) -> bool {
        let here = self.anchoring(i, j);
        let o = &self.old[i];
        edited
            .iter()
            .filter(|&&k| k != j && self.new_kind[k] == o.kind && self.anchoring(i, k) >= here)
            .any(|&k| o.signature.similarity(&self.new_sig[k]) + EPS >= MIN_CONTENT)
    }

    /// How many of the two outside neighbours of `j` read like those of `i`.
    fn anchoring(&self, i: usize, j: usize) -> usize {
        [-1isize, 1]
            .into_iter()
            .filter(|&step| match (i.checked_add_signed(step).filter(|&k| k < self.n()), j.checked_add_signed(step).filter(|&k| k < self.m())) {
                (None, None) => true,
                (Some(a), Some(b)) => self.o2n[a] == Some(b) || self.okey(a) == self.nkey(b),
                _ => false,
            })
            .count()
    }

    /// Whether the neighbours of `i` and `j` on one side are matched to each other (or both
    /// are the edge of the document).
    fn corresponds(&self, i: usize, j: usize, step: isize) -> bool {
        match (i.checked_add_signed(step).filter(|&k| k < self.n()), j.checked_add_signed(step).filter(|&k| k < self.m())) {
            (None, None) => true,
            (Some(a), Some(b)) => self.o2n[a] == Some(b),
            _ => false,
        }
    }

    /// Pairs of equal blocks reached from a matched pair (or a document edge) by walking both
    /// sides in step, with the side they were reached from. A pair that is the only best one
    /// for both its blocks is matched; a tie stays open. Returns whether it matched anything.
    fn anchored(&mut self) -> bool {
        let (n, m) = (self.n() as isize, self.m() as isize);
        let mut anchors: Vec<(isize, isize)> = vec![(-1, -1), (n, m)];
        anchors.extend(self.o2n.iter().enumerate().filter_map(|(i, j)| j.map(|j| (i as isize, j as isize))));
        let mut flags: HashMap<(usize, usize), u8> = HashMap::new();
        let walk = |this: &Self, flags: &mut HashMap<(usize, usize), u8>, (a, b): (isize, isize), step: isize, flag: u8| {
            let (mut i, mut j) = (a + step, b + step);
            while i >= 0 && j >= 0 && i < n && j < m {
                let (iu, ju) = (i as usize, j as usize);
                if !this.free_o(iu) || !this.free_n(ju) || this.okey(iu) != this.nkey(ju) {
                    break;
                }
                *flags.entry((iu, ju)).or_insert(0) |= flag;
                i += step;
                j += step;
            }
        };
        for &a in &anchors {
            walk(self, &mut flags, a, 1, LEFT);
            walk(self, &mut flags, a, -1, RIGHT);
        }
        let mut per_o: HashMap<usize, Vec<(usize, u32)>> = HashMap::new();
        let mut per_n: HashMap<usize, Vec<(usize, u32)>> = HashMap::new();
        for (&(i, j), &f) in &flags {
            per_o.entry(i).or_default().push((j, f.count_ones()));
            per_n.entry(j).or_default().push((i, f.count_ones()));
        }
        let top = |v: &Vec<(usize, u32)>| {
            let best = v.iter().map(|x| x.1).max().unwrap_or(0);
            let mut it = v.iter().filter(|x| x.1 == best);
            match (it.next(), it.next()) {
                (Some(x), None) => Some(*x),
                _ => None,
            }
        };
        let mut accepted = Vec::new();
        for (&(i, j), &f) in &flags {
            if f != LEFT | RIGHT {
                continue;
            }
            if top(&per_o[&i]).map(|x| x.0) == Some(j) && top(&per_n[&j]).map(|x| x.0) == Some(i) {
                accepted.push((i, j));
            }
        }
        accepted.sort_unstable();
        for &(i, j) in &accepted {
            self.assign(i, j, How::Exact);
        }
        !accepted.is_empty()
    }

    /// One block cut in several paragraphs, or several joined in one, when the ends and the
    /// bigrams say so and nothing else claims the same blocks.
    fn cuts(&mut self) {
        enum Cut {
            Split(usize, Vec<usize>),
            Merge(Vec<usize>, usize),
        }
        let long = |s: &Signature| s.chars() >= 2 * AFFIX_CHARS as u32;
        let mut found: Vec<Cut> = Vec::new();
        let mut new_by_prefix: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut old_by_prefix: HashMap<u32, Vec<usize>> = HashMap::new();
        for j in (0..self.m()).filter(|&j| self.free_n(j) && !self.new_sig[j].is_empty()) {
            new_by_prefix.entry(self.new_sig[j].prefix()).or_default().push(j);
        }
        for i in (0..self.n()).filter(|&i| self.free_o(i) && !self.old[i].signature.is_empty()) {
            old_by_prefix.entry(self.old[i].signature.prefix()).or_default().push(i);
        }
        for i in (0..self.n()).filter(|&i| self.free_o(i) && long(&self.old[i].signature)) {
            let o = &self.old[i].signature;
            for &j in new_by_prefix.get(&o.prefix()).into_iter().flatten() {
                let mut parts = vec![j];
                let mut sum = self.new_sig[j].chars();
                while sum < o.chars() && parts.len() < MAX_PARTS {
                    let k = j + parts.len();
                    if k >= self.m() || !self.free_n(k) || self.new_kind[k] != self.old[i].kind {
                        break;
                    }
                    parts.push(k);
                    sum += self.new_sig[k].chars();
                    let slack = SEPARATOR_CHARS * (parts.len() as u32 - 1);
                    let sigs: Vec<&Signature> = parts.iter().map(|&p| &self.new_sig[p]).collect();
                    if sum <= o.chars()
                        && sum + slack >= o.chars()
                        && self.new_sig[k].suffix() == o.suffix()
                        && o.similarity_to_union(&sigs) >= CUT_SIMILARITY
                    {
                        found.push(Cut::Split(i, parts.clone()));
                        break;
                    }
                }
            }
        }
        for j in (0..self.m()).filter(|&j| self.free_n(j) && long(&self.new_sig[j])) {
            let nsig = &self.new_sig[j];
            for &i in old_by_prefix.get(&nsig.prefix()).into_iter().flatten() {
                let mut parts = vec![i];
                let mut sum = self.old[i].signature.chars();
                while sum < nsig.chars() && parts.len() < MAX_PARTS {
                    let k = i + parts.len();
                    if k >= self.n() || !self.free_o(k) || self.old[k].kind != self.new_kind[j] {
                        break;
                    }
                    parts.push(k);
                    sum += self.old[k].signature.chars();
                    let slack = SEPARATOR_CHARS * (parts.len() as u32 - 1);
                    let sigs: Vec<&Signature> = parts.iter().map(|&p| &self.old[p].signature).collect();
                    if sum <= nsig.chars()
                        && sum + slack >= nsig.chars()
                        && self.old[k].signature.suffix() == nsig.suffix()
                        && nsig.similarity_to_union(&sigs) >= CUT_SIMILARITY
                    {
                        found.push(Cut::Merge(parts.clone(), j));
                        break;
                    }
                }
            }
        }
        let (mut used_o, mut used_n) = (HashMap::<usize, usize>::new(), HashMap::<usize, usize>::new());
        for c in &found {
            let (os, ns): (Vec<usize>, Vec<usize>) = match c {
                Cut::Split(i, js) => (vec![*i], js.clone()),
                Cut::Merge(is, j) => (is.clone(), vec![*j]),
            };
            os.iter().for_each(|i| *used_o.entry(*i).or_default() += 1);
            ns.iter().for_each(|j| *used_n.entry(*j).or_default() += 1);
        }
        let clear: Vec<Cut> = found
            .into_iter()
            .filter(|c| match c {
                Cut::Split(i, js) => used_o[i] == 1 && js.iter().all(|j| used_n[j] == 1) && !self.has_rival(&[*i], js),
                Cut::Merge(is, j) => used_n[j] == 1 && is.iter().all(|i| used_o[i] == 1) && !self.has_rival(is, &[*j]),
            })
            .collect();
        for c in clear {
            match c {
                Cut::Split(i, js) => {
                    self.assign(i, js[0], How::Split);
                    self.splits.push((i, js));
                }
                Cut::Merge(is, j) => {
                    self.assign(is[0], j, How::Merged);
                    is[1..].iter().for_each(|&i| self.absorbed[i] = true);
                    self.merges.push((is, j));
                }
            }
        }
    }

    /// Whether a free paragraph outside `js` also resembles one of the blocks `is`: a cut or a
    /// join with a rival is a guess, left to scoring.
    fn has_rival(&self, is: &[usize], js: &[usize]) -> bool {
        (0..self.m()).filter(|k| self.free_n(*k) && !js.contains(k)).any(|k| {
            is.iter().any(|&i| self.old[i].kind == self.new_kind[k] && self.old[i].signature.similarity(&self.new_sig[k]) + EPS >= PAIR_FLOOR)
        })
    }

    /// Scene ordinals: 0 before the first heading, then 1, 2... from each heading on.
    fn scenes(kinds: impl Iterator<Item = Element>) -> Vec<usize> {
        let mut s = 0;
        kinds
            .map(|k| {
                if k == Element::SceneHeading {
                    s += 1;
                }
                s
            })
            .collect()
    }

    /// Stage (c) and (d): score the pairs of what is left, accept the clear ones, flag the rest.
    fn scored(&mut self) {
        let free_o: Vec<usize> = (0..self.n()).filter(|&i| self.free_o(i)).collect();
        let matched_keys: HashSet<Key> = (0..self.m()).filter(|&j| !self.free_n(j)).map(|j| self.nkey(j)).collect();
        let free_keys: HashSet<Key> = free_o.iter().map(|&i| self.okey(i)).collect();
        // A paragraph that repeats a matched one, with no saved twin left, is a copy: new.
        let is_copy = |j: usize| matched_keys.contains(&self.nkey(j)) && !free_keys.contains(&self.nkey(j));
        let free_n: Vec<usize> = (0..self.m()).filter(|&j| self.free_n(j) && !is_copy(j)).collect();
        if free_o.is_empty() || free_n.is_empty() {
            return;
        }
        let o_scene = Self::scenes(self.old.iter().map(|b| b.kind));
        let n_scene = Self::scenes(self.new_kind.iter().copied());
        let mut pairs = self.pairs(&free_o, &free_n);
        for _ in 0..MAX_ROUNDS {
            pairs.retain(|p| self.free_o(p.i) && self.free_n(p.j));
            let scored = self.score_pairs(&pairs, &o_scene, &n_scene);
            let accepted = self.clear_winners(&scored);
            if accepted.is_empty() {
                break;
            }
            for s in accepted {
                self.assign(s.i, s.j, How::Scored(s.score.min(1.0)));
            }
        }
        pairs.retain(|p| self.free_o(p.i) && self.free_n(p.j));
        let scored = self.score_pairs(&pairs, &o_scene, &n_scene);
        let mut per_n: HashMap<usize, Vec<Scored>> = HashMap::new();
        for s in scored
            .into_iter()
            .filter(|s| s.score + EPS >= REVIEW_THRESHOLD && s.content + EPS >= REVIEW_CONTENT && s.structure + EPS >= REVIEW_STRUCTURE)
        {
            per_n.entry(s.j).or_default().push(s);
        }
        let mut open: HashSet<(usize, usize)> = HashSet::new();
        for v in per_n.values() {
            let best = v.iter().map(|s| s.score).fold(0.0, f32::max);
            open.extend(v.iter().filter(|s| s.score + EPS >= best - MARGIN).map(|s| (s.i, s.j)));
        }
        self.extend_open(&mut open);
        for &(i, j) in &open {
            self.candidates[j].push(i);
        }
        self.candidates.iter_mut().for_each(|c| c.sort_unstable());
    }

    /// The blocks of a run of equal text next to an open pair are open with it: a scene that
    /// cannot be told from its twin is flagged whole, not by its edges.
    fn extend_open(&self, open: &mut HashSet<(usize, usize)>) {
        let mut stack: Vec<(usize, usize)> = open.iter().copied().collect();
        while let Some((i, j)) = stack.pop() {
            for step in [-1isize, 1] {
                let next = (i.checked_add_signed(step).filter(|&k| k < self.n()), j.checked_add_signed(step).filter(|&k| k < self.m()));
                if let (Some(i2), Some(j2)) = next
                    && self.free_o(i2)
                    && self.free_n(j2)
                    && !self.new_sig[j2].is_empty()
                    && self.okey(i2) == self.nkey(j2)
                    && open.insert((i2, j2))
                {
                    stack.push((i2, j2));
                }
            }
        }
    }

    /// The pairs that clear the threshold and beat every rival of either block. A rival whose
    /// content is nearly as good (a copy, an edit of a copy) is beaten on structure alone, and
    /// a neighbouring block that also resembles the other one (a cut, a join) is never beaten.
    fn clear_winners(&self, scored: &[Scored]) -> Vec<Scored> {
        let (mut per_i, mut per_j): (HashMap<usize, Vec<usize>>, HashMap<usize, Vec<usize>>) = (HashMap::new(), HashMap::new());
        for (k, s) in scored.iter().enumerate() {
            per_i.entry(s.i).or_default().push(k);
            per_j.entry(s.j).or_default().push(k);
        }
        let verbatim = |s: &Scored| s.content + EPS >= 1.0;
        let beats = |s: &Scored, r: &Scored| {
            let settled_in_place = || s.in_place() && !r.in_place() && s.structure - r.structure + EPS >= MARGIN;
            let near = (s.content - r.content).abs() <= NEAR_CONTENT;
            let twin_texts = (verbatim(s) || verbatim(r)) && s.content.min(r.content) + EPS >= REVIEW_CONTENT;
            if r.content + EPS < PAIR_FLOOR {
                true
            } else if self.parts_of_one(s, r) {
                settled_in_place()
            } else if verbatim(s) && verbatim(r) {
                r.elsewhere && s.share - r.share + EPS >= SCENE_SETTLES
            } else if twin_texts || near {
                settled_in_place()
            } else {
                s.score - r.score + EPS >= MARGIN
            }
        };
        scored
            .iter()
            .enumerate()
            .filter(|&(k, s)| {
                s.score + EPS >= MATCH_THRESHOLD
                    && !self.cut_rivals.contains(&s.i)
                    && s.structure + EPS >= MIN_STRUCTURE
                    && s.content + EPS >= MIN_CONTENT
                    && per_i[&s.i].iter().chain(&per_j[&s.j]).filter(|&&o| o != k).all(|&o| beats(s, &scored[o]))
            })
            .map(|(_, s)| *s)
            .collect()
    }

    /// Whether the two pairs share a block and the paragraphs (or blocks) on the other side
    /// are close: possibly the two pieces of a cut, or of a join.
    fn parts_of_one(&self, s: &Scored, r: &Scored) -> bool {
        (r.i == s.i && r.j != s.j && r.j.abs_diff(s.j) <= CUT_REACH) || (r.j == s.j && r.i != s.i && r.i.abs_diff(s.i) <= CUT_REACH)
    }

    /// Same-kind pairs worth scoring. All of them while that is cheap, else those near the
    /// position the nearest earlier match predicts.
    fn pairs(&self, free_o: &[usize], free_n: &[usize]) -> Vec<Pair> {
        let mut out = Vec::new();
        let mut offset = 0isize;
        let mut offsets = Vec::with_capacity(self.m());
        for (j, matched) in self.n2o.iter().enumerate() {
            if let Some(i) = matched {
                offset = *i as isize - j as isize;
            }
            offsets.push(offset);
        }
        let all = free_o.len() * free_n.len() <= PAIR_BUDGET;
        for &j in free_n {
            let range: &[usize] = if all {
                free_o
            } else {
                let e = j as isize + offsets[j];
                let lo = free_o.partition_point(|&i| (i as isize) < e - WINDOW as isize);
                let hi = free_o.partition_point(|&i| (i as isize) <= e + WINDOW as isize);
                &free_o[lo..hi]
            };
            for &i in range {
                if self.old[i].kind != self.new_kind[j] {
                    continue;
                }
                let content = self.old[i].signature.similarity(&self.new_sig[j]);
                if content >= PAIR_FLOOR || self.new_kind[j] == Element::SceneHeading {
                    out.push(Pair { i, j, content });
                }
            }
        }
        out
    }

    fn score_pairs(&self, pairs: &[Pair], o_scene: &[usize], n_scene: &[usize]) -> Vec<Scored> {
        let mut matched = vec![0u32; o_scene.last().map_or(1, |s| s + 1)];
        let mut landed: HashMap<(usize, usize), u32> = HashMap::new();
        for (i, j) in self.o2n.iter().enumerate().filter_map(|(i, j)| j.map(|j| (i, j))) {
            matched[o_scene[i]] += 1;
            *landed.entry((o_scene[i], n_scene[j])).or_default() += 1;
        }
        let mut arrived: HashMap<usize, u32> = HashMap::new();
        for (&(_, t), c) in &landed {
            *arrived.entry(t).or_default() += c;
        }
        let (n, m) = (self.n(), self.m());
        pairs
            .iter()
            .map(|p| {
                let (i, j) = (p.i, p.j);
                let prev = (i == 0 && j == 0) || (i > 0 && j > 0 && self.o2n[i - 1] == Some(j - 1));
                let next = (i + 1 == n && j + 1 == m) || (i + 1 < n && j + 1 < m && self.o2n[i + 1] == Some(j + 1));
                let neighbours = (f32::from(u8::from(prev)) + f32::from(u8::from(next))) / 2.0;
                let total = matched[o_scene[i]];
                let share = if total == 0 { 0.0 } else { landed.get(&(o_scene[i], n_scene[j])).copied().unwrap_or(0) as f32 / total as f32 };
                let heading_follows =
                    p.content < MIN_CONTENT && self.new_kind[j] == Element::SceneHeading && total >= 2 && share + EPS >= HEADING_BODY_SHARE;
                let content = if heading_follows { MIN_CONTENT } else { p.content };
                // Most of the paragraph's scene came from another saved scene.
                let from_here = landed.get(&(o_scene[i], n_scene[j])).copied().unwrap_or(0);
                let arrivals = arrived.get(&n_scene[j]).copied().unwrap_or(0);
                let elsewhere = arrivals > 0 && (arrivals - from_here) as f32 / arrivals as f32 >= 0.5;
                let structure = WEIGHT_SCENE * share + WEIGHT_NEIGHBOURS * neighbours;
                Scored { i, j, content, structure, full_neighbours: prev && next, share, elsewhere, score: WEIGHT_CONTENT * content + structure }
            })
            .collect()
    }

    fn finish(self) -> Reconciliation {
        let mut review_map: HashMap<usize, Vec<usize>> = HashMap::new();
        for (j, is) in self.candidates.iter().enumerate() {
            for &i in is {
                review_map.entry(i).or_default().push(j);
            }
        }
        let blocks = (0..self.m())
            .map(|j| match (self.how[j], self.n2o[j]) {
                (Some(h), Some(i)) => Reconciled {
                    id: Some(self.old[i].id),
                    resolution: match h {
                        How::Explicit => Resolution::Explicit,
                        How::Exact => Resolution::Exact,
                        How::Scored(score) => Resolution::Scored { score },
                        How::Split => Resolution::Split,
                        How::Merged => Resolution::Merged,
                    },
                },
                _ if !self.candidates[j].is_empty() => Reconciled {
                    id: None,
                    resolution: Resolution::Ambiguous { candidates: self.candidates[j].iter().map(|&i| self.old[i].id).collect() },
                },
                _ => Reconciled { id: None, resolution: Resolution::New },
            })
            .collect();
        let mut review: Vec<Review> = review_map
            .iter()
            .map(|(&i, js)| {
                let mut candidates = js.clone();
                candidates.sort_unstable();
                (i, Review { old: self.old[i].id, candidates })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(_, r)| r)
            .collect();
        review.sort_by_key(|r| self.old.iter().position(|b| b.id == r.old));
        let in_review: HashSet<usize> = review_map.keys().copied().collect();
        let orphaned =
            (0..self.n()).filter(|&i| self.o2n[i].is_none() && !self.absorbed[i] && !in_review.contains(&i)).map(|i| self.old[i].id).collect();
        Reconciliation {
            moves: self.moves(),
            splits: self.splits.iter().map(|(i, js)| SplitGuess { id: self.old[*i].id, parts: js.clone() }).collect(),
            merges: self
                .merges
                .iter()
                .map(|(is, j)| MergeGuess { into: *j, kept: self.old[is[0]].id, absorbed: is[1..].iter().map(|&i| self.old[i].id).collect() })
                .collect(),
            blocks,
            orphaned,
            review,
        }
    }

    /// The matched blocks outside a longest run that kept its order, grouped by run.
    fn moves(&self) -> Vec<Move> {
        let seq: Vec<(usize, usize)> = (0..self.m()).filter_map(|j| self.n2o[j].map(|i| (j, i))).collect();
        let mut tails: Vec<usize> = Vec::new();
        let mut prev: Vec<Option<usize>> = vec![None; seq.len()];
        for (k, &(_, i)) in seq.iter().enumerate() {
            let at = tails.partition_point(|&t| seq[t].1 < i);
            prev[k] = at.checked_sub(1).map(|a| tails[a]);
            if at == tails.len() {
                tails.push(k);
            } else {
                tails[at] = k;
            }
        }
        let mut stays = vec![false; seq.len()];
        let mut cur = tails.last().copied();
        while let Some(k) = cur {
            stays[k] = true;
            cur = prev[k];
        }
        let mut out: Vec<Move> = Vec::new();
        for &(j, i) in seq.iter().enumerate().filter(|(k, _)| !stays[*k]).map(|(_, x)| x) {
            match out.last_mut() {
                Some(last) if last.to + last.ids.len() == j && last.from + last.ids.len() == i => last.ids.push(self.old[i].id),
                _ => out.push(Move { ids: vec![self.old[i].id], from: i, to: j }),
            }
        }
        out
    }
}

struct Pair {
    i: usize,
    j: usize,
    content: f32,
}

impl Scored {
    fn in_place(&self) -> bool {
        self.full_neighbours
    }
}

#[derive(Clone, Copy)]
struct Scored {
    i: usize,
    j: usize,
    content: f32,
    /// The part of the score that does not come from the text.
    structure: f32,
    /// Both outside neighbours of the block were matched to those of the paragraph.
    full_neighbours: bool,
    /// Share of the saved scene's matched blocks that landed in the paragraph's scene.
    share: f32,
    elsewhere: bool,
    score: f32,
}
