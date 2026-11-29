//! Compare two drafts, paragraph by paragraph.
//!
//! Paragraphs are aligned by their element and text (longest common subsequence). In each run
//! of differing paragraphs, removed and added paragraphs that are mostly the same words pair up
//! as **changed**, with a word-level diff. A removed paragraph whose exact text comes back
//! elsewhere is **moved**. What remains is **added** or **removed**. Duplicate paragraphs are
//! matched in order, one to one.
//!
//! Two drafts with too little in common for the search to finish (see [`PARAGRAPH_BUDGET`]) give a
//! **coarse** report: no line-by-line differences, only the fact, never a guess.

use std::collections::{HashMap, HashSet, VecDeque};

use scriptcraft_doc::track::{lcs_pairs, lcs_search};
use scriptcraft_doc::{Element, Script};
use serde::Serialize;

/// Work allowed to align the paragraphs of two drafts: about 2 000 changed paragraphs in a script of
/// any length, a few tenths of a second at most.
const PARAGRAPH_BUDGET: usize = 25_000_000;
/// Work allowed to align the words of two paragraphs.
const WORD_BUDGET: usize = 16_000_000;
/// How many added paragraphs a removed one is compared with, counted from the last pair.
const PAIR_WINDOW: usize = 64;

/// What happened to a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DiffKind {
    Added,
    Removed,
    Changed,
    Moved,
}

/// A piece of a word-level diff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    /// `same`, `added` or `removed`.
    pub op: &'static str,
    pub text: String,
}

/// One difference.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub kind: DiffKind,
    /// Paragraph in the older draft.
    pub old: Option<usize>,
    /// Paragraph in the newer draft.
    pub new: Option<usize>,
    pub element: Element,
    /// Changed: the element in the older draft, when it differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_element: Option<Element>,
    /// The paragraph's text (the newer one, or the removed one).
    pub text: String,
    /// Changed: word-level pieces.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
    /// The scene it is in (heading text) in the draft it belongs to.
    pub scene: String,
}

/// The whole comparison.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub moved: usize,
    pub unchanged: usize,
    pub diffs: Vec<Diff>,
    /// The differences by scene, in reading order: runs of `diffs` that share a scene.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneChanges>,
    /// Scenes of the newer draft with no difference in them.
    pub unchanged_scenes: usize,
    /// The drafts have too little in common to be told apart paragraph by paragraph: `diffs` is empty
    /// and `unchanged` counts only the paragraphs that surely match.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub coarse: bool,
}

/// The differences of one scene: `count` consecutive entries of `Report::diffs` from `first`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneChanges {
    pub scene: String,
    pub first: usize,
    pub count: usize,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub moved: usize,
}

/// Word tokens: runs of non-space and runs of space, so joining them gives the text back.
fn tokens(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev_space: Option<bool> = None;
    for (i, c) in s.char_indices() {
        let sp = c.is_whitespace();
        if prev_space.is_some_and(|p| p != sp) {
            out.push(s.get(start..i).unwrap_or(""));
            start = i;
        }
        prev_space = Some(sp);
    }
    if start < s.len() {
        out.push(s.get(start..).unwrap_or(""));
    }
    out
}

/// Word-level diff of two texts.
pub fn word_diff(a: &str, b: &str) -> Vec<Piece> {
    let (x, y) = (tokens(a), tokens(b));
    let pairs = lcs_pairs(&x, &y, |p, q| p == q, WORD_BUDGET);
    let mut out: Vec<Piece> = Vec::new();
    let mut push = |op: &'static str, t: &str| {
        if t.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(l) if l.op == op => l.text.push_str(t),
            _ => out.push(Piece { op, text: t.to_string() }),
        }
    };
    let (mut i, mut j) = (0, 0);
    for (pi, pj) in pairs.into_iter().chain(std::iter::once((x.len(), y.len()))) {
        while i < pi {
            push("removed", x.get(i).copied().unwrap_or(""));
            i += 1;
        }
        while j < pj {
            push("added", y.get(j).copied().unwrap_or(""));
            j += 1;
        }
        if let Some(t) = x.get(pi) {
            push("same", t);
        }
        i = pi + 1;
        j = pj + 1;
    }
    if out.is_empty() && a.is_empty() && !b.is_empty() {
        out.push(Piece { op: "added", text: b.to_string() });
    }
    out
}

/// The lowercase words of a text, sorted: what [`similarity`] compares.
fn bag(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    words.sort_unstable();
    words
}

/// How alike two bags of words are: shared words over all words (0.0-1.0).
fn similarity(wa: &[String], wb: &[String]) -> f32 {
    if wa.is_empty() && wb.is_empty() {
        return 1.0;
    }
    let (mut i, mut j, mut shared) = (0, 0, 0);
    while let (Some(x), Some(y)) = (wa.get(i), wb.get(j)) {
        match x.cmp(y) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                shared += 1;
                i += 1;
                j += 1;
            }
        }
    }
    (2 * shared) as f32 / (wa.len() + wb.len()) as f32
}

/// The bag of words of paragraph `i`, made the first time it is asked for.
fn bag_of<'a>(cache: &'a mut [Option<Vec<String>>], i: usize, text: &str) -> &'a [String] {
    match cache.get_mut(i) {
        Some(slot) => slot.get_or_insert_with(|| bag(text)),
        None => &[],
    }
}

fn scene_names(s: &Script) -> Vec<String> {
    let mut cur = String::new();
    s.paras
        .iter()
        .map(|p| {
            if p.element == Element::SceneHeading {
                cur = p.text.clone();
            }
            cur.clone()
        })
        .collect()
}

/// Compare an older draft with a newer one.
pub fn compare(old: &Script, new: &Script) -> Report {
    let (o, n) = (&old.paras, &new.paras);
    let key_eq = |a: &scriptcraft_doc::Para, b: &scriptcraft_doc::Para| a.element == b.element && a.text == b.text;
    let mut pre = 0;
    while let (Some(a), Some(b)) = (o.get(pre), n.get(pre)) {
        if !key_eq(a, b) {
            break;
        }
        pre += 1;
    }
    let mut suf = 0;
    while suf < o.len() - pre && suf < n.len() - pre {
        match (o.get(o.len() - 1 - suf), n.get(n.len() - 1 - suf)) {
            (Some(a), Some(b)) if key_eq(a, b) => suf += 1,
            _ => break,
        }
    }
    let om = o.get(pre..o.len() - suf).unwrap_or(&[]);
    let nm = n.get(pre..n.len() - suf).unwrap_or(&[]);
    let found = lcs_search(om, nm, key_eq, PARAGRAPH_BUDGET);
    let mut matched: Vec<(usize, usize)> = found.pairs.into_iter().map(|(i, j)| (i + pre, j + pre)).collect();
    let mut rep = Report { unchanged: pre + suf + matched.len(), ..Report::default() };
    if !found.complete {
        rep.coarse = true;
        return rep;
    }
    let (os, ns) = (scene_names(old), scene_names(new));
    let scene = |v: &[String], i: usize| v.get(i).cloned().unwrap_or_default();

    // Runs of differences between matches.
    matched.push((o.len() - suf, n.len() - suf));
    let mut prev = (pre, pre);
    let mut removed: Vec<usize> = Vec::new();
    let mut added: Vec<usize> = Vec::new();
    let mut changed: Vec<(usize, usize)> = Vec::new();
    let mut old_bags: Vec<Option<Vec<String>>> = vec![None; o.len()];
    let mut new_bags: Vec<Option<Vec<String>>> = vec![None; n.len()];
    for &(i, j) in &matched {
        let run_o: Vec<usize> = (prev.0..i).collect();
        let run_n: Vec<usize> = (prev.1..j).collect();
        prev = (i + 1, j + 1);
        // Edited in place: as many paragraphs of the same elements on both sides.
        if !run_o.is_empty()
            && run_o.len() == run_n.len()
            && run_o.iter().zip(&run_n).all(|(&a, &b)| o.get(a).map(|p| p.element) == n.get(b).map(|p| p.element))
        {
            changed.extend(run_o.iter().copied().zip(run_n.iter().copied()));
            continue;
        }
        // Pair in order: each removed paragraph with the most alike added one after the last pair.
        let mut next_n = 0;
        for &a in &run_o {
            let Some(pa) = o.get(a) else { continue };
            let wa = bag_of(&mut old_bags, a, &pa.text);
            let mut best: Option<(usize, usize, f32)> = None;
            for (k, &b) in run_n.iter().enumerate().skip(next_n).take(PAIR_WINDOW) {
                let Some(pb) = n.get(b) else { continue };
                let sim = similarity(wa, bag_of(&mut new_bags, b, &pb.text));
                let better = best.is_none_or(|(_, _, top)| sim.total_cmp(&top).is_ge());
                if better && (sim >= 0.5 || pa.text == pb.text) {
                    best = Some((k, b, sim));
                }
            }
            match best {
                Some((k, b, _)) => {
                    added.extend(run_n.get(next_n..k).unwrap_or(&[]));
                    changed.push((a, b));
                    next_n = k + 1;
                }
                None => removed.push(a),
            }
        }
        added.extend(run_n.get(next_n..).unwrap_or(&[]));
    }
    // Moves: a removed paragraph whose exact text was added elsewhere.
    let mut by_text: HashMap<(Element, &str), VecDeque<usize>> = HashMap::new();
    for &b in &added {
        if let Some(pb) = n.get(b) {
            by_text.entry((pb.element, pb.text.as_str())).or_default().push_back(b);
        }
    }
    let mut moved: Vec<(usize, usize)> = Vec::new();
    let mut taken: HashSet<usize> = HashSet::new();
    removed.retain(|&a| {
        let Some(pa) = o.get(a).filter(|p| !p.text.trim().is_empty()) else { return true };
        match by_text.get_mut(&(pa.element, pa.text.as_str())).and_then(VecDeque::pop_front) {
            Some(b) => {
                taken.insert(b);
                moved.push((a, b));
                false
            }
            None => true,
        }
    });
    added.retain(|b| !taken.contains(b));
    for (a, b) in changed {
        let (Some(pa), Some(pb)) = (o.get(a), n.get(b)) else { continue };
        rep.diffs.push(Diff {
            kind: DiffKind::Changed,
            old: Some(a),
            new: Some(b),
            element: pb.element,
            old_element: (pa.element != pb.element).then_some(pa.element),
            text: pb.text.clone(),
            pieces: word_diff(&pa.text, &pb.text),
            scene: scene(&ns, b),
        });
    }
    for (a, b) in moved {
        let Some(pb) = n.get(b) else { continue };
        rep.diffs.push(Diff {
            kind: DiffKind::Moved,
            old: Some(a),
            new: Some(b),
            element: pb.element,
            old_element: None,
            text: pb.text.clone(),
            pieces: Vec::new(),
            scene: scene(&ns, b),
        });
    }
    for a in removed {
        let Some(pa) = o.get(a) else { continue };
        rep.diffs.push(Diff {
            kind: DiffKind::Removed,
            old: Some(a),
            new: None,
            element: pa.element,
            old_element: None,
            text: pa.text.clone(),
            pieces: Vec::new(),
            scene: scene(&os, a),
        });
    }
    for b in added {
        let Some(pb) = n.get(b) else { continue };
        rep.diffs.push(Diff {
            kind: DiffKind::Added,
            old: None,
            new: Some(b),
            element: pb.element,
            old_element: None,
            text: pb.text.clone(),
            pieces: Vec::new(),
            scene: scene(&ns, b),
        });
    }
    // Reading order of the newer draft (removed ones where they were): the paragraph a difference
    // stands at, and a removed one just after the newer paragraph that matched the one before it.
    let stand = |d: &Diff| -> usize {
        match (d.new, d.old) {
            (Some(b), _) => b,
            (None, Some(a)) => matched.get(..matched.partition_point(|(i, _)| *i < a)).and_then(<[_]>::last).map_or(pre, |(_, j)| j + 1),
            _ => usize::MAX,
        }
    };
    rep.diffs.sort_by_key(|d| (stand(d), d.new.is_some()));
    for d in &rep.diffs {
        match d.kind {
            DiffKind::Added => rep.added += 1,
            DiffKind::Removed => rep.removed += 1,
            DiffKind::Changed => rep.changed += 1,
            DiffKind::Moved => rep.moved += 1,
        }
    }
    group_by_scene(&mut rep, new, &stand);
    rep
}

/// Fill `scenes` and `unchanged_scenes` of a report whose `diffs` are in reading order.
fn group_by_scene(rep: &mut Report, new: &Script, stand: &dyn Fn(&Diff) -> usize) {
    for (index, d) in rep.diffs.iter().enumerate() {
        if rep.scenes.last().is_none_or(|g| g.scene != d.scene) {
            rep.scenes.push(SceneChanges { scene: d.scene.clone(), first: index, ..SceneChanges::default() });
        }
        if let Some(g) = rep.scenes.last_mut() {
            g.count += 1;
            match d.kind {
                DiffKind::Added => g.added += 1,
                DiffKind::Removed => g.removed += 1,
                DiffKind::Changed => g.changed += 1,
                DiffKind::Moved => g.moved += 1,
            }
        }
    }
    let mut last = None;
    let heading_at: Vec<Option<usize>> = new
        .paras
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if p.element == Element::SceneHeading {
                last = Some(i);
            }
            last
        })
        .collect();
    let at = |p: usize| heading_at.get(p.min(new.paras.len().saturating_sub(1))).copied().flatten();
    let touched: HashSet<usize> = rep.diffs.iter().filter_map(|d| at(stand(d))).collect();
    let scenes = new.paras.iter().filter(|p| p.element == Element::SceneHeading).count();
    rep.unchanged_scenes = scenes.saturating_sub(touched.len());
}

/// A plain-text report (the CLI).
pub fn text_report(r: &Report) -> String {
    let mut out = format!("{} changed, {} added, {} removed, {} moved, {} unchanged\n", r.changed, r.added, r.removed, r.moved, r.unchanged);
    if r.coarse {
        out.push_str("too different to compare paragraph by paragraph\n");
    }
    for d in &r.diffs {
        let tag = match d.kind {
            DiffKind::Added => "+",
            DiffKind::Removed => "-",
            DiffKind::Changed => "~",
            DiffKind::Moved => ">",
        };
        let at = match (d.old, d.new) {
            (Some(a), Some(b)) => format!("{}→{}", a + 1, b + 1),
            (Some(a), None) => format!("{}", a + 1),
            (None, Some(b)) => format!("{}", b + 1),
            _ => String::new(),
        };
        let body = if d.pieces.is_empty() {
            d.text.clone()
        } else {
            d.pieces
                .iter()
                .map(|p| match p.op {
                    "added" => format!("{{+{}+}}", p.text),
                    "removed" => format!("[-{}-]", p.text),
                    _ => p.text.clone(),
                })
                .collect()
        };
        let el = match d.old_element {
            Some(e) => format!("{} → {}", e.name(), d.element.name()),
            None => d.element.name().to_string(),
        };
        out.push_str(&format!("{tag} ¶{at} {el}: {body}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use scriptcraft_doc::{Element, Para, Script};

    use super::*;

    fn s(v: &[(Element, &str)]) -> Script {
        Script::from_paras(v.iter().map(|(e, t)| Para::new(*e, *t)).collect()).unwrap_or_default()
    }

    #[test]
    fn added_removed_changed() {
        let a = s(&[
            (Element::SceneHeading, "INT. A"),
            (Element::Action, "The rain falls on the roof."),
            (Element::Action, "Gone soon."),
            (Element::Action, "End."),
        ]);
        let b = s(&[
            (Element::SceneHeading, "INT. A"),
            (Element::Action, "The rain hammers on the tin roof."),
            (Element::Action, "Brand new line."),
            (Element::Action, "Another."),
            (Element::Action, "End."),
        ]);
        let r = compare(&a, &b);
        assert_eq!((r.changed, r.added, r.removed, r.moved, r.unchanged), (1, 2, 1, 0, 2), "{r:#?}");
        let c = r.diffs.iter().find(|d| d.kind == DiffKind::Changed).unwrap();
        assert!(c.pieces.iter().any(|p| p.op == "removed" && p.text.contains("falls")));
        assert!(c.pieces.iter().any(|p| p.op == "added" && p.text.contains("hammers")));
        let joined_new: String = c.pieces.iter().filter(|p| p.op != "removed").map(|p| p.text.as_str()).collect();
        assert_eq!(joined_new, "The rain hammers on the tin roof.");
        let joined_old: String = c.pieces.iter().filter(|p| p.op != "added").map(|p| p.text.as_str()).collect();
        assert_eq!(joined_old, "The rain falls on the roof.");
        assert_eq!(c.scene, "INT. A");
        // As many paragraphs on both sides, same elements: edited in place.
        let b2 = s(&[
            (Element::SceneHeading, "INT. A"),
            (Element::Action, "Totally different."),
            (Element::Action, "Also new."),
            (Element::Action, "End."),
        ]);
        let r = compare(&a, &b2);
        assert_eq!((r.changed, r.added, r.removed), (2, 0, 0));
    }

    #[test]
    fn moved_and_duplicates() {
        let a = s(&[
            (Element::Action, "One."),
            (Element::Action, "Two."),
            (Element::Action, "Three."),
            (Element::Action, "Dup."),
            (Element::Action, "Dup."),
        ]);
        let b = s(&[(Element::Action, "Three."), (Element::Action, "One."), (Element::Action, "Two."), (Element::Action, "Dup.")]);
        let r = compare(&a, &b);
        assert_eq!(r.moved, 1, "{r:#?}");
        assert_eq!(r.removed, 1, "one of the duplicates went");
        assert_eq!(r.added + r.changed, 0);
        // Same draft: nothing.
        let r = compare(&a, &a);
        assert!(r.diffs.is_empty() && r.unchanged == 5);
    }

    #[test]
    fn element_change_and_empty() {
        let a = s(&[(Element::Action, "hello there")]);
        let b = s(&[(Element::Dialogue, "hello there")]);
        let r = compare(&a, &b);
        assert_eq!(r.changed, 1);
        assert_eq!(r.diffs[0].old_element, Some(Element::Action));
        let r = compare(&Script::new(), &a);
        assert!(r.added >= 1);
        assert!(text_report(&r).contains("+ ¶"));
    }

    #[test]
    fn word_diff_edges() {
        assert!(word_diff("", "").is_empty());
        assert_eq!(word_diff("", "hi"), vec![Piece { op: "added", text: "hi".into() }]);
        let p = word_diff("café au lait", "café noir");
        let joined: String = p.iter().filter(|x| x.op != "removed").map(|x| x.text.as_str()).collect();
        assert_eq!(joined, "café noir");
    }

    #[test]
    fn structure_points_bookmarks_and_beats_are_not_differences() {
        use scriptcraft_doc::{Element, Para, Script, StructureKind, StructurePoint};
        let a = Script::from_paras(vec![
            Para::new(Element::SceneHeading, "INT. A - DAY"),
            Para::new(Element::Action, "One."),
            Para::new(Element::SceneHeading, "INT. B - DAY"),
            Para::new(Element::Action, "Two."),
        ])
        .unwrap_or_default();
        let mut b = a.clone();
        b.add_structure(StructurePoint::new(StructureKind::Act, "Act One", "", None), Some(0));
        b.add_structure(StructurePoint::new(StructureKind::Act, "Act Two", "", None), None);
        b.set_bookmark(3, Some("Mark")).ok();
        let id = b.board.add("Beat", "", None, 0.0, 0.0).unwrap_or(0);
        b.link_beat(id, Some(1)).ok();
        let r = compare(&a, &b);
        assert_eq!((r.added, r.removed, r.changed, r.moved), (0, 0, 0, 0));
        assert!(r.diffs.is_empty());
        // With a real edit as well: only that is reported.
        b.paras[3].text = "Two!".into();
        let r = compare(&a, &b);
        assert_eq!(r.changed, 1);
        let _ = text_report(&r);
    }

    /// `scenes` scenes of twelve paragraphs each, every paragraph unique; `edit(scene, line)` may rewrite one.
    fn big(scenes: usize, edit: impl Fn(usize, usize, String) -> String) -> Script {
        let mut paras = Vec::new();
        for i in 0..scenes {
            paras.push(Para::new(Element::SceneHeading, edit(i, 0, format!("INT. LIEU {i} - JOUR"))));
            paras.push(Para::new(
                Element::Action,
                edit(i, 1, format!("Un long paragraphe d'action pour la scene {i}, avec sa lumiere et son bruit.")),
            ));
            for k in 0..5 {
                paras.push(Para::new(Element::Character, edit(i, 2 + 2 * k, format!("PERSONNAGE {i}-{k}"))));
                paras.push(Para::new(
                    Element::Dialogue,
                    edit(i, 3 + 2 * k, format!("Replique numero {i}.{k} : il faut continuer a ecrire jusqu'au bout.")),
                ));
            }
        }
        Script::from_paras(paras).unwrap_or_default()
    }

    #[test]
    fn compare_reports_ten_changes_on_a_five_thousand_paragraph_script() {
        let old = big(420, |_, _, t| t);
        let new = big(420, |i, line, t| if i % 42 == 5 && line == 5 { format!("{t} Revu.") } else { t });
        assert_eq!(old.paras.len(), 5040);
        let r = compare(&old, &new);
        assert_eq!((r.changed, r.added, r.removed, r.moved, r.unchanged), (10, 0, 0, 0, 5030), "{} diffs", r.diffs.len());
        assert!(!r.coarse);
        assert_eq!(r.scenes.len(), 10, "one group per touched scene");
        assert!(r.scenes.iter().all(|g| g.changed == 1 && g.count == 1));
        assert_eq!(r.unchanged_scenes, 410);
    }

    #[test]
    fn compare_finds_a_cut_scene_a_new_scene_and_a_moved_scene_in_a_big_script() {
        let old = big(420, |_, _, t| t);
        let mut paras = old.paras.clone();
        let moved: Vec<Para> = paras.drain(300 * 12..301 * 12).collect();
        let cut: Vec<Para> = paras.drain(100 * 12..101 * 12).collect();
        assert_eq!((moved.len(), cut.len()), (12, 12));
        let fresh: Vec<Para> = (0..12).map(|k| Para::new(Element::Action, format!("Une scene toute neuve, ligne {k}."))).collect();
        paras.splice(200 * 12..200 * 12, fresh);
        paras.splice(50 * 12..50 * 12, moved);
        let new = Script::from_paras(paras).unwrap_or_default();
        let r = compare(&old, &new);
        assert_eq!((r.changed, r.added, r.removed, r.moved), (0, 12, 12, 12), "{:?}", r.scenes);
        assert_eq!(r.unchanged, 5040 - 24);
        assert!(!r.coarse);
    }

    #[test]
    fn two_drafts_with_nothing_in_common_are_too_different_not_changed_line_by_line() {
        let old = big(700, |i, line, t| format!("a{i}.{line} {t}"));
        let new = big(700, |i, line, t| format!("b{i}.{line} {t}"));
        let r = compare(&old, &new);
        assert!(r.coarse, "{} diffs", r.diffs.len());
        assert!(r.diffs.is_empty() && r.scenes.is_empty());
        assert_eq!((r.changed, r.added, r.removed, r.moved), (0, 0, 0, 0));
        assert!(text_report(&r).contains("too different"));
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["coarse"], true);
        assert!(serde_json::to_value(compare(&old, &old)).unwrap().get("coarse").is_none());
    }

    #[test]
    fn a_long_run_of_edited_paragraphs_is_paired_in_linear_time() {
        let said = |n: usize, mark: &str| {
            (0..n).map(|i| (Element::Action, format!("the quick brown fox {i} jumps over the lazy dog{mark}"))).collect::<Vec<_>>()
        };
        let make = |v: Vec<(Element, String)>| Script::from_paras(v.into_iter().map(|(e, t)| Para::new(e, t)).collect()).unwrap_or_default();
        let (old, new) = (make(said(3000, "")), make(said(3001, "!")));
        let started = std::time::Instant::now();
        let r = compare(&old, &new);
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
        assert_eq!((r.changed, r.added, r.removed), (3000, 1, 0));
    }

    #[test]
    fn many_added_paragraphs_without_a_scene_heading_are_grouped_in_linear_time() {
        let old = s(&[(Element::Action, "the only paragraph")]);
        let mut paras = vec![Para::new(Element::Action, "the only paragraph")];
        paras.extend((0..100_000).map(|i| Para::new(Element::Action, format!("added line number {i}"))));
        let new = Script::from_paras(paras).unwrap_or_default();
        let started = std::time::Instant::now();
        let r = compare(&old, &new);
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "took {:?}", started.elapsed());
        assert_eq!(r.added, 100_000);
    }

    #[test]
    fn a_removed_paragraph_is_paired_only_with_the_next_sixty_four_added_ones() {
        let old = s(&[(Element::Action, "alpha beta gamma delta epsilon")]);
        let with_alike_at = |at: usize| {
            let mut v: Vec<(Element, String)> = (0..71).map(|i| (Element::Action, format!("filler{i} unrelated{i}"))).collect();
            v[at] = (Element::Action, "alpha beta gamma delta epsilon zeta".to_string());
            Script::from_paras(v.into_iter().map(|(e, t)| Para::new(e, t)).collect()).unwrap_or_default()
        };
        let last_in_reach = compare(&old, &with_alike_at(63));
        assert_eq!((last_in_reach.changed, last_in_reach.added, last_in_reach.removed), (1, 70, 0));
        let out_of_reach = compare(&old, &with_alike_at(64));
        assert_eq!((out_of_reach.changed, out_of_reach.added, out_of_reach.removed), (0, 71, 1), "reported as removed plus added, not changed");
    }

    #[test]
    fn compare_groups_by_scene_with_counts() {
        let old = s(&[
            (Element::SceneHeading, "INT. A"),
            (Element::Action, "The rain falls on the roof."),
            (Element::Action, "A second line of rain."),
            (Element::SceneHeading, "INT. B"),
            (Element::Action, "Nothing happens here."),
            (Element::SceneHeading, "INT. C"),
            (Element::Action, "Marta pours coffee."),
            (Element::Action, "Gone soon."),
        ]);
        let new = s(&[
            (Element::SceneHeading, "INT. A"),
            (Element::Action, "The rain hammers on the roof."),
            (Element::Action, "A second line of heavy rain."),
            (Element::SceneHeading, "INT. B"),
            (Element::Action, "Nothing happens here."),
            (Element::SceneHeading, "INT. C"),
            (Element::Action, "Marta pours coffee."),
            (Element::Action, "Somebody knocks twice."),
        ]);
        let r = compare(&old, &new);
        let shape: Vec<(&str, usize, usize, usize, usize)> =
            r.scenes.iter().map(|g| (g.scene.as_str(), g.first, g.count, g.changed, g.removed + g.added)).collect();
        assert_eq!(
            shape,
            vec![("INT. A", 0, 2, 2, 0), ("INT. C", 2, 1, 1, 0)],
            "{:?}",
            r.diffs.iter().map(|d| (d.kind, d.scene.clone())).collect::<Vec<_>>()
        );
        assert_eq!(r.unchanged_scenes, 1, "scene B is untouched");
        // A paragraph cut from scene B is counted in B, even though no newer paragraph stands there.
        let cut = s(&[
            (Element::SceneHeading, "INT. A"),
            (Element::Action, "The rain falls on the roof."),
            (Element::Action, "A second line of rain."),
            (Element::SceneHeading, "INT. B"),
            (Element::SceneHeading, "INT. C"),
            (Element::Action, "Marta pours coffee."),
            (Element::Action, "Gone soon."),
        ]);
        let r = compare(&old, &cut);
        assert_eq!(r.scenes.iter().map(|g| (g.scene.as_str(), g.removed)).collect::<Vec<_>>(), vec![("INT. B", 1)]);
        assert_eq!(r.unchanged_scenes, 2);
    }
}
