//! The completion pass: after a change, reconcile the ids of the new script with the registry.
//!
//! Only the window between the longest common prefix and suffix of ids is examined, so typing
//! costs one scan of the ids and a structural command costs what it touched.

use std::collections::{HashMap, HashSet};

use scriptcraft_doc::{BlockId, Para, Script};

use crate::Identity;
use crate::event::{Ambiguity, Cause, ConflictKind, EventKind, Retirement, Revival, Tombstone};
use crate::ids::{Fingerprint, IdMap, IdSet};

fn same_id(a: &Para, b: &Para) -> bool {
    matches!((a.id, b.id), (Some(x), Some(y)) if x == y)
}

/// Same id and same text: only a paragraph that differs can have taken another's identity, so
/// the window starts at the first one that does.
fn same_para(a: &Para, b: &Para) -> bool {
    same_id(a, b) && a.text == b.text
}

/// Why a paragraph of the window does not keep the id it carries.
#[derive(Clone, Copy)]
enum Why {
    Missing,
    Duplicate(BlockId),
    Foreign(BlockId),
    Changed(BlockId),
    Ambiguous,
}

/// Why a paragraph of a script edited outside the session gets a fresh id.
#[derive(Clone, Copy)]
enum Fix {
    Missing,
    /// The id of a live block, carried by several paragraphs.
    Repeated(BlockId),
    /// An id the document never had.
    Foreign(BlockId),
    /// A retired id whose text is not the retired text.
    Retired(BlockId),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Fresh,
    Tomb,
    Gone,
}

struct Cand {
    id: BlockId,
    fp: Fingerprint,
    prev: Option<BlockId>,
    next: Option<BlockId>,
    from_tomb: bool,
    used: bool,
}

enum Nb {
    Edge,
    Id(BlockId),
    Unknown,
}

/// The id next to index `i` of `s`: outer `None` past the edges.
fn neighbour(s: &Script, i: isize) -> Option<Option<BlockId>> {
    usize::try_from(i).ok().and_then(|i| s.paras.get(i)).map(|p| p.id)
}

/// Among copies of one id, the one that stayed where the original was: the best score of
/// (neighbours unchanged, content unchanged), or `None` when two copies tie.
fn pick_winner(old: &Script, new: &Script, j: usize, ks: &[usize]) -> Option<usize> {
    let (po, no) = (neighbour(old, j as isize - 1), neighbour(old, j as isize + 1));
    let o = &old.paras[j];
    let score = |k: usize| {
        let ctx = u8::from(neighbour(new, k as isize - 1) == po) + u8::from(neighbour(new, k as isize + 1) == no);
        let p = &new.paras[k];
        (ctx, p.text == o.text && p.element == o.element)
    };
    let best = ks.iter().map(|&k| score(k)).max()?;
    let mut top = ks.iter().filter(|&&k| score(k) == best);
    let first = top.next().copied();
    if top.next().is_some() { None } else { first }
}

impl Identity {
    /// Reconcile `new` with the registry after a change of `old` into `new`.
    ///
    /// `old` must be the script the registry last saw (it is repaired in place if it was edited
    /// outside the session). Ids of `new` are completed in place: duplicates and foreign ids are
    /// replaced, missing ids are revived from a matching retired block or minted, and what
    /// disappeared is retired. A failing command must not call this.
    pub fn complete(&mut self, old: &mut Script, new: &mut Script, cause: Cause) {
        if !self.live.matches(old.paras.iter().map(|p| p.id)) {
            self.resync(old, new, cause);
        }
        let (ol, nl) = (old.paras.len(), new.paras.len());
        let lim = ol.min(nl);
        let mut pre = 0;
        while pre < lim && same_para(&old.paras[pre], &new.paras[pre]) {
            pre += 1;
        }
        if pre == ol && pre == nl {
            return;
        }
        let mut suf = 0;
        while suf < lim - pre && same_para(&old.paras[ol - 1 - suf], &new.paras[nl - 1 - suf]) {
            suf += 1;
        }
        // One block of margin: a copy next to its original is then a duplicate inside the window.
        let margin = usize::from(suf > 0);
        self.complete_window(old, new, cause, pre.saturating_sub(1), ol - suf + margin, nl - suf + margin);
    }

    /// `old` was edited outside the session, so it no longer carries the ids the registry saw.
    /// Nothing is attached by guesswork: a repeated id keeps no copy (an ambiguity), an id the
    /// document never had is refused, a retired one returns only with its exact text, and a
    /// block that vanished is retired. After a command, `new` follows where it still carries the
    /// old ids; a history or remote script keeps the ids it carries.
    fn resync(&mut self, old: &mut Script, new: &mut Script, cause: Cause) {
        let mut copies: IdMap<usize> = IdMap::default();
        for id in old.paras.iter().filter_map(|p| p.id) {
            *copies.entry(id).or_default() += 1;
        }
        let mut kept = IdSet::default();
        let mut revived = Vec::new();
        let mut fixes: Vec<(usize, Fix)> = Vec::new();
        for (i, p) in old.paras.iter().enumerate() {
            let Some(id) = p.id else {
                fixes.push((i, Fix::Missing));
                continue;
            };
            let single = copies[&id] == 1;
            match (single, self.live.contains(&id), self.tombs.get(&id)) {
                (false, true, _) => fixes.push((i, Fix::Repeated(id))),
                (true, true, _) => {
                    kept.insert(id);
                }
                (true, false, Some(t)) if t.fingerprint == Fingerprint::of(&p.text) => {
                    kept.insert(id);
                    revived.push(id);
                }
                (_, false, Some(_)) => fixes.push((i, Fix::Retired(id))),
                (_, false, None) => fixes.push((i, Fix::Foreign(id))),
            }
        }

        let mut taken = IdSet::default();
        let mut repairs: Vec<(usize, Option<BlockId>, BlockId)> = Vec::new();
        for &(i, _) in &fixes {
            let fresh = self.fresh(&taken);
            taken.insert(fresh);
            repairs.push((i, old.paras[i].id, fresh));
        }
        let mut repeated: Vec<(BlockId, Vec<BlockId>, usize)> = Vec::new();
        let mut ev: Vec<EventKind> = Vec::new();
        for ((i, fix), &(_, _, fresh)) in fixes.iter().zip(&repairs) {
            match *fix {
                Fix::Missing => {}
                Fix::Foreign(refused) => ev.push(EventKind::Foreign { refused, fresh }),
                Fix::Retired(id) => ev.push(EventKind::Conflict { id, other: None, kind: ConflictKind::RetiredIdChanged }),
                Fix::Repeated(id) => match repeated.iter_mut().find(|r| r.0 == id) {
                    Some(r) => r.1.push(fresh),
                    None => repeated.push((id, vec![fresh], *i)),
                },
            }
        }
        let mut retired: Vec<Tombstone> = Vec::new();
        for (id, candidates, first) in &repeated {
            let p = &old.paras[*first];
            // Copies that disagree: no text may claim the id back, or order would pick the original.
            let agree = old.paras.iter().filter(|q| q.id == Some(*id)).all(|q| q.text == p.text);
            retired.push(Tombstone {
                id: *id,
                fingerprint: if agree { Fingerprint::of(&p.text) } else { Fingerprint::unknown() },
                reason: Retirement::Ambiguous,
                prev: first.checked_sub(1).and_then(|k| old.paras[k].id),
                next: old.paras.get(first + 1).and_then(|q| q.id),
                text_len: if agree { p.text.len() } else { 0 },
                seq: 0,
            });
            self.ambiguities.push(Ambiguity { old: Some(*id), candidates: candidates.clone() });
            ev.push(EventKind::Ambiguous { old: Some(*id), candidates: candidates.clone() });
        }
        let repeated_ids: IdSet = repeated.iter().map(|r| r.0).collect();
        let mut lost: Vec<BlockId> = self.live.iter().copied().filter(|id| !kept.contains(id) && !repeated_ids.contains(id)).collect();
        lost.sort();
        for id in lost {
            ev.push(EventKind::Deleted { id });
            retired.push(Tombstone {
                id,
                fingerprint: Fingerprint::unknown(),
                reason: Retirement::Deleted,
                prev: None,
                next: None,
                text_len: 0,
                seq: 0,
            });
        }
        for &id in &revived {
            ev.push(EventKind::Revived { id, how: Revival::Fingerprint });
            self.unretire(id);
        }

        // `new` carries the old ids too: it follows the repair, or forgets an id that was replaced.
        let replaced: IdSet = repairs.iter().filter_map(|r| r.1).collect();
        // Undo, redo and remote scripts carry authoritative ids: only a command's copy follows the repair.
        let follows = cause == Cause::Command;
        let at: HashMap<usize, (Option<BlockId>, BlockId)> = if follows && new.paras.len() == old.paras.len() {
            repairs.iter().map(|&(i, prior, fresh)| (i, (prior, fresh))).collect()
        } else {
            HashMap::new()
        };
        for (k, p) in new.paras.iter_mut().enumerate() {
            match (p.id, at.get(&k)) {
                (id, Some(&(prior, fresh))) if id == prior => p.id = Some(fresh),
                (Some(id), _) if follows && replaced.contains(&id) => p.id = None,
                _ => {}
            }
        }
        for &(i, _, fresh) in &repairs {
            old.paras[i].id = Some(fresh);
        }

        self.live.clear();
        self.live.extend(old.paras.iter().filter_map(|p| p.id));
        if !repairs.is_empty() {
            self.push(EventKind::LateStamp { count: repairs.len() });
        }
        for kind in ev {
            self.push(kind);
        }
        for mut t in retired {
            t.seq = self.events.len() as u64;
            self.retire(t);
        }
    }

    fn complete_window(&mut self, old: &Script, new: &mut Script, cause: Cause, pre: usize, oe: usize, ne: usize) {
        let op = &old.paras;
        let old_pos: IdMap<usize> = (pre..oe).filter_map(|i| op[i].id.map(|id| (id, i))).collect();

        // 1. Group the window's ids and decide which paragraph keeps the id it carries.
        let mut order: Vec<BlockId> = Vec::new();
        let mut groups: IdMap<Vec<usize>> = IdMap::default();
        let mut pending: Vec<(usize, Why)> = Vec::new();
        for (k, p) in new.paras.iter().enumerate().take(ne).skip(pre) {
            match p.id {
                None => pending.push((k, Why::Missing)),
                Some(id) => groups
                    .entry(id)
                    .or_insert_with(|| {
                        order.push(id);
                        Vec::new()
                    })
                    .push(k),
            }
        }
        let mut keep = IdSet::default();
        let mut revived: Vec<(BlockId, Revival)> = Vec::new();
        let mut adopted: Vec<BlockId> = Vec::new();
        let mut ambiguous: Vec<(BlockId, Vec<usize>)> = Vec::new();
        for id in &order {
            let ks = &groups[id];
            let dup = |why: Why, from: usize| ks[from..].iter().map(move |&k| (k, why));
            if let Some(&j) = old_pos.get(id) {
                if ks.len() == 1 {
                    keep.insert(*id);
                } else if let Some(w) = pick_winner(old, new, j, ks) {
                    keep.insert(*id);
                    pending.extend(ks.iter().filter(|&&k| k != w).map(|&k| (k, Why::Duplicate(*id))));
                } else {
                    pending.extend(dup(Why::Ambiguous, 0));
                    ambiguous.push((*id, ks.clone()));
                }
            } else if self.live.contains(id) {
                pending.extend(dup(Why::Duplicate(*id), 0));
            } else if let Some(t) = self.tombs.get(id) {
                if ks.len() > 1 {
                    pending.extend(dup(Why::Ambiguous, 0));
                    ambiguous.push((*id, ks.clone()));
                } else if cause != Cause::Command {
                    keep.insert(*id);
                    revived.push((*id, if cause == Cause::History { Revival::History } else { Revival::Remote }));
                } else if t.fingerprint == Fingerprint::of(&new.paras[ks[0]].text) {
                    keep.insert(*id);
                    revived.push((*id, Revival::Fingerprint));
                } else {
                    pending.push((ks[0], Why::Changed(*id)));
                }
            } else if cause == Cause::Command {
                pending.extend(dup(Why::Foreign(*id), 0));
            } else {
                keep.insert(*id);
                adopted.push(*id);
                pending.extend(dup(Why::Duplicate(*id), 1));
            }
        }
        pending.sort_by_key(|p| p.0);
        let gone: Vec<(usize, BlockId)> = (pre..oe).filter_map(|i| op[i].id.map(|id| (i, id))).filter(|(_, id)| !keep.contains(id)).collect();

        // 2. Give each remaining paragraph an id: a retired or vanished block that fits it
        //    by content and position, else a fresh one.
        let mut assign: HashMap<usize, (BlockId, Source)> = HashMap::new();
        let mut hits: Vec<(usize, Vec<BlockId>)> = Vec::new();
        let ambiguous_ids: IdSet = ambiguous.iter().map(|a| a.0).collect();
        self.match_by_content(old, new, &pending, &gone, &keep, &ambiguous_ids, &mut assign, &mut hits);
        let mut taken: IdSet = assign.values().map(|v| v.0).collect();
        for &(k, _) in &pending {
            if let std::collections::hash_map::Entry::Vacant(e) = assign.entry(k) {
                let id = self.fresh(&taken);
                taken.insert(id);
                e.insert((id, Source::Fresh));
            }
        }
        for (&k, &(id, _)) in &assign {
            new.paras[k].id = Some(id);
        }

        // 3. Describe what happened, from the finished picture.
        let new_pos: IdMap<usize> = (pre..ne).filter_map(|k| new.paras[k].id.map(|id| (id, k))).collect();
        let view = View { old, new: &*new, pre, oe, ne, old_pos: &old_pos, new_pos: &new_pos, keep: &keep };
        let mut ev: Vec<EventKind> = Vec::new();
        ev.extend(adopted.iter().map(|&id| EventKind::Adopted { id }));
        ev.extend(revived.iter().map(|&(id, how)| EventKind::Revived { id, how }));
        let fresh_missing: Vec<usize> =
            pending.iter().filter(|(k, w)| matches!(w, Why::Missing) && assign[k].1 == Source::Fresh).map(|p| p.0).collect();
        for &(k, why) in &pending {
            let (id, src) = assign[&k];
            match (src, why) {
                (Source::Tomb, _) => ev.push(EventKind::Revived { id, how: Revival::Fingerprint }),
                (Source::Gone, _) => ev.push(EventKind::Reconciled { id }),
                (_, Why::Duplicate(old_id)) => ev.push(EventKind::Duplicate { id: old_id, fresh: id }),
                (_, Why::Foreign(refused)) => ev.push(EventKind::Foreign { refused, fresh: id }),
                (_, Why::Changed(retired)) => ev.push(EventKind::Conflict { id: retired, other: None, kind: ConflictKind::RetiredIdChanged }),
                (_, Why::Missing) if cause == Cause::Remote => ev.push(EventKind::MissingIdOnLoad { para: k, fresh: id }),
                (_, Why::Missing | Why::Ambiguous) => {}
            }
        }
        if cause != Cause::Remote {
            view.describe_creations(&fresh_missing, &mut ev);
        }
        let mut ambiguities = Vec::new();
        for (old_id, ks) in &ambiguous {
            let candidates: Vec<BlockId> = ks.iter().map(|k| assign[k].0).collect();
            ambiguities.push(Ambiguity { old: Some(*old_id), candidates });
        }
        for (k, ids) in &hits {
            let mut candidates = ids.clone();
            candidates.push(assign[k].0);
            ambiguities.push(Ambiguity { old: None, candidates });
        }
        ev.extend(ambiguities.iter().map(|a| EventKind::Ambiguous { old: a.old, candidates: a.candidates.clone() }));
        if cause != Cause::History {
            view.audit(&mut ev);
        }
        let matched: IdSet = assign.values().filter(|v| v.1 == Source::Gone).map(|v| v.0).collect();
        let retired: Vec<Tombstone> = gone
            .iter()
            .filter(|(_, id)| !matched.contains(id))
            .map(|&(j, id)| {
                let reason = if ambiguous_ids.contains(&id) { Retirement::Ambiguous } else { view.retirement(j) };
                let p = &old.paras[j];
                Tombstone {
                    id,
                    fingerprint: Fingerprint::of(&p.text),
                    reason,
                    prev: j.checked_sub(1).and_then(|i| old.paras[i].id),
                    next: old.paras.get(j + 1).and_then(|q| q.id),
                    text_len: p.text.len(),
                    seq: 0,
                }
            })
            .collect();
        for t in &retired {
            ev.push(match &t.reason {
                Retirement::MergedInto { into, at_byte } => EventKind::Merged { absorbed: t.id, into: *into, at_byte: *at_byte },
                Retirement::Deleted | Retirement::Ambiguous => EventKind::Deleted { id: t.id },
            });
        }

        // 4. Commit to the registry.
        for (id, _) in &revived {
            self.unretire(*id);
        }
        for (id, src) in assign.values() {
            if *src == Source::Tomb {
                self.unretire(*id);
            }
        }
        for t in &retired {
            self.live.remove(&t.id);
        }
        for (id, _) in &revived {
            self.live.insert(*id);
        }
        self.live.extend(adopted);
        self.live.extend(assign.values().map(|v| v.0));
        for kind in ev {
            self.push(kind);
        }
        for mut t in retired {
            t.seq = self.events.len() as u64;
            self.retire(t);
        }
        self.ambiguities.extend(ambiguities);
    }

    /// Sweep the pending paragraphs left to right (previous neighbour), then right to left
    /// (next neighbour), pairing each with the one vanished or retired block that has the same
    /// fingerprint and the same neighbour. Empty paragraphs never pair: they say nothing.
    #[allow(clippy::too_many_arguments)]
    fn match_by_content(
        &self,
        old: &Script,
        new: &Script,
        pending: &[(usize, Why)],
        gone: &[(usize, BlockId)],
        keep: &IdSet,
        skip: &IdSet,
        assign: &mut HashMap<usize, (BlockId, Source)>,
        hits: &mut Vec<(usize, Vec<BlockId>)>,
    ) {
        let fps: HashMap<usize, Fingerprint> =
            pending.iter().filter(|(k, _)| !new.paras[*k].text.is_empty()).map(|(k, _)| (*k, Fingerprint::of(&new.paras[*k].text))).collect();
        if fps.is_empty() {
            return;
        }
        let wanted: HashSet<&Fingerprint> = fps.values().collect();
        let mut cands: Vec<Cand> = Vec::new();
        for &(j, id) in gone.iter().filter(|(_, id)| !skip.contains(id)) {
            let fp = Fingerprint::of(&old.paras[j].text);
            if wanted.contains(&fp) {
                let prev = j.checked_sub(1).and_then(|i| old.paras[i].id);
                cands.push(Cand { id, fp, prev, next: old.paras.get(j + 1).and_then(|q| q.id), from_tomb: false, used: false });
            }
        }
        for fp in &wanted {
            for id in self.tombs_by_fingerprint.get(*fp).into_iter().flatten().filter(|id| !keep.contains(id) && !skip.contains(id)) {
                let t = &self.tombs[id];
                cands.push(Cand { id: *id, fp: t.fingerprint.clone(), prev: t.prev, next: t.next, from_tomb: true, used: false });
            }
        }
        if cands.is_empty() {
            return;
        }
        let mut by_fp: HashMap<Fingerprint, Vec<usize>> = HashMap::new();
        for (i, c) in cands.iter().enumerate() {
            by_fp.entry(c.fp.clone()).or_default().push(i);
        }
        let pend: HashSet<usize> = pending.iter().map(|p| p.0).collect();
        let nb = |assign: &HashMap<usize, (BlockId, Source)>, k: isize| -> Nb {
            let Some(p) = usize::try_from(k).ok().and_then(|k| new.paras.get(k).map(|p| (k, p))) else { return Nb::Edge };
            if let Some((id, _)) = assign.get(&p.0) {
                Nb::Id(*id)
            } else if pend.contains(&p.0) {
                Nb::Unknown
            } else {
                p.1.id.map_or(Nb::Unknown, Nb::Id)
            }
        };
        let mut sweep = |forward: bool, assign: &mut HashMap<usize, (BlockId, Source)>, cands: &mut Vec<Cand>| {
            let ks: Vec<usize> = if forward { pending.iter().map(|p| p.0).collect() } else { pending.iter().rev().map(|p| p.0).collect() };
            for k in ks {
                let Some(fp) = fps.get(&k) else { continue };
                if assign.contains_key(&k) {
                    continue;
                }
                let around = nb(assign, k as isize + if forward { -1 } else { 1 });
                let want = match around {
                    Nb::Edge => None,
                    Nb::Id(i) => Some(i),
                    Nb::Unknown => continue,
                };
                let fit: Vec<usize> = by_fp
                    .get(fp)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&i| !cands[i].used && (if forward { cands[i].prev } else { cands[i].next }) == want)
                    .collect();
                match fit.as_slice() {
                    [] => {}
                    [i] => {
                        cands[*i].used = true;
                        let src = if cands[*i].from_tomb { Source::Tomb } else { Source::Gone };
                        assign.insert(k, (cands[*i].id, src));
                    }
                    many => {
                        let ids: Vec<BlockId> = many.iter().map(|&i| cands[i].id).collect();
                        if !hits.iter().any(|h| h.0 == k) {
                            hits.push((k, ids));
                        }
                    }
                }
            }
        };
        sweep(true, assign, &mut cands);
        sweep(false, assign, &mut cands);
        hits.retain(|(k, _)| !assign.contains_key(k));
    }
}

/// A text cut down from, or grown out of, the other (capitals aside) is an edit of it.
fn related(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    a.contains(&b) || b.contains(&a)
}

/// The finished window: both scripts and how their indices line up.
struct View<'a> {
    old: &'a Script,
    new: &'a Script,
    pre: usize,
    oe: usize,
    ne: usize,
    old_pos: &'a IdMap<usize>,
    new_pos: &'a IdMap<usize>,
    keep: &'a IdSet,
}

impl View<'_> {
    /// Index in `old` of the block now at `k`, if it was there and kept.
    fn old_of_new(&self, k: usize) -> Option<usize> {
        if k < self.pre {
            Some(k)
        } else if k >= self.ne {
            Some(k - self.ne + self.oe)
        } else {
            let id = self.new.paras.get(k)?.id?;
            self.keep.contains(&id).then(|| self.old_pos.get(&id).copied()).flatten()
        }
    }

    /// Index in `new` of the block that was at `j`, if it stayed.
    fn new_of_old(&self, j: usize) -> Option<usize> {
        if j < self.pre {
            Some(j)
        } else if j >= self.oe {
            Some(j - self.oe + self.ne)
        } else {
            let id = self.old.paras.get(j)?.id?;
            self.keep.contains(&id).then(|| self.new_pos.get(&id).copied()).flatten()
        }
    }

    /// New blocks that are a cut of a kept block, or just new.
    fn describe_creations(&self, fresh: &[usize], ev: &mut Vec<EventKind>) {
        let is_fresh: HashSet<usize> = fresh.iter().copied().collect();
        let mut done: HashSet<usize> = HashSet::new();
        for &k in fresh {
            if done.contains(&k) {
                continue;
            }
            let mut run = vec![k];
            while is_fresh.contains(&(run[run.len() - 1] + 1)) {
                run.push(run[run.len() - 1] + 1);
            }
            done.extend(run.iter().copied());
            let np = &self.new.paras;
            let cut_of = k.checked_sub(1).and_then(|p| self.old_of_new(p).map(|pj| (p, pj))).filter(|&(p, pj)| {
                let joined: String = run.iter().map(|&m| np[m].text.as_str()).collect();
                self.old.paras[pj].text == format!("{}{joined}", np[p].text)
            });
            if let Some((p, _)) = cut_of {
                let (mut from, mut at) = (np[p].id, np[p].text.len());
                for &m in &run {
                    if let (Some(f), Some(tail)) = (from, np[m].id) {
                        ev.push(EventKind::Split { from: f, head: f, tail, at_byte: at });
                    }
                    from = np[m].id;
                    at = np[m].text.len();
                }
                continue;
            }
            for &m in &run {
                let Some(id) = np[m].id else { continue };
                // No kept block before it to cut: the empty block is the head of the one after.
                let moved_down = np[m].text.is_empty()
                    && np
                        .get(m + 1)
                        .is_some_and(|q| !q.text.is_empty() && self.old_of_new(m + 1).is_some_and(|nj| self.old.paras[nj].text == q.text));
                match np.get(m + 1).and_then(|q| q.id) {
                    Some(tail) if moved_down => ev.push(EventKind::Split { from: tail, head: id, tail, at_byte: 0 }),
                    _ => ev.push(EventKind::Created { id }),
                }
            }
        }
    }

    /// Why block `j` of `old`, which did not survive, is gone: joined into a neighbour whose new
    /// text is exactly the concatenation, or deleted.
    fn retirement(&self, j: usize) -> Retirement {
        let y = &self.old.paras[j];
        if !y.text.is_empty() {
            let into = |sj: usize, before: bool| {
                let s = self.old.paras.get(sj)?;
                let ns = self.new_of_old(sj)?;
                let n = &self.new.paras[ns];
                let want = if before { format!("{}{}", s.text, y.text) } else { format!("{}{}", y.text, s.text) };
                (n.id == s.id && n.text == want)
                    .then(|| Retirement::MergedInto { into: s.id.unwrap_or(BlockId(0)), at_byte: if before { s.text.len() } else { 0 } })
            };
            if let Some(r) = j.checked_sub(1).and_then(|sj| into(sj, true)).or_else(|| into(j + 1, false)) {
                return r;
            }
        }
        Retirement::Deleted
    }

    /// Flag a block that took exactly the text of a different block that is gone or changed,
    /// with a text unrelated to its own.
    fn audit(&self, ev: &mut Vec<EventKind>) {
        let mut by_text: HashMap<&str, Vec<BlockId>> = HashMap::new();
        let mut changed: Vec<(BlockId, usize)> = Vec::new();
        for (&id, &j) in self.old_pos {
            let Some(&k) = self.new_pos.get(&id).filter(|_| self.keep.contains(&id)) else { continue };
            let (o, n) = (&self.old.paras[j].text, &self.new.paras[k].text);
            if o != n && !related(o, n) {
                changed.push((id, k));
            }
        }
        if changed.is_empty() {
            return;
        }
        for (&id, &j) in self.old_pos {
            let t = self.old.paras[j].text.as_str();
            if !t.is_empty() {
                by_text.entry(t).or_default().push(id);
            }
        }
        changed.sort_by_key(|c| c.1);
        for (x, k) in changed {
            let nx = self.new.paras[k].text.as_str();
            for y in by_text.get(nx).into_iter().flatten().filter(|&&y| y != x) {
                let moved_on = match (self.keep.contains(y), self.new_pos.get(y)) {
                    (true, Some(&ky)) => self.new.paras[ky].text != self.old.paras[self.old_pos[y]].text,
                    _ => true,
                };
                if moved_on {
                    ev.push(EventKind::Conflict { id: x, other: Some(*y), kind: ConflictKind::Exchange });
                }
            }
        }
    }
}
