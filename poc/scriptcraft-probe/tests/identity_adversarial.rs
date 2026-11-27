//! ADR-001 spike, part 2: hostile cases (duplicated content, external edits, rewrites) and a
//! randomized differential test of the content matcher against the carrier, over real upstream
//! primitives. See `identity_spike.rs` for the per-command scenarios.

#[path = "identity_proto.rs"]
mod proto;

use proto::*;
use scriptcraft_doc::{Element, Para, Pos, Script};
use scriptcraft_fountain::{parse, write};

const ORIGINAL: &str = include_str!("../../fixtures/theatre-fr.fountain");
const REORDERED: &str = include_str!("../../fixtures/reordered-fr.fountain");

fn paras(items: &[(Element, &str)]) -> Script {
    Script::from_paras(items.iter().map(|(e, t)| Para::new(*e, *t)).collect()).expect("script")
}

fn fps(items: &[(Element, &str)]) -> Vec<Fp> {
    fingerprints(&paras(items))
}

/// What the sidecar would hold: the fingerprint of every block, in order, with its id.
fn sidecar(s: &Script) -> Vec<(BlockId, Fp)> {
    s.paras.iter().filter_map(|p| carried(p).map(|id| (id, fingerprint(p)))).collect()
}

/// External edit: reconcile a freshly parsed script with the sidecar. `None` = no id assigned.
fn reconcile_external(entries: &[(BlockId, Fp)], new: &Script) -> (Vec<Option<BlockId>>, Matching) {
    let old: Vec<Fp> = entries.iter().map(|(_, f)| f.clone()).collect();
    let m = match_blocks(&old, &fingerprints(new), &[]);
    let ids = m.new.iter().map(|s| if let Slot::Matched { old, .. } = s { Some(entries[*old].0) } else { None }).collect();
    (ids, m)
}

fn stamped(s: &mut Script) -> (Registry, Minter) {
    let (mut reg, mut m) = (Registry::default(), Minter::new());
    stamp_initial(&mut reg, s, &mut m);
    (reg, m)
}

fn without_carriers(s: &Script) -> Script {
    let mut c = s.clone();
    c.paras.iter_mut().for_each(|p| set_carried(p, None));
    c
}

const SCENE: [(Element, &str); 4] =
    [(Element::SceneHeading, "INT. CUISINE - JOUR"), (Element::Action, "Clara entre."), (Element::Character, "Clara"), (Element::Dialogue, "Oui.")];

#[test]
fn deleting_one_of_two_identical_scenes_externally_is_refused_not_guessed() {
    // 02-DOMAIN-DATA section 8: two scenes with the same title and the same dialogue. After an
    // external edit removes one, nothing can say which one survived: no id is reassigned.
    let items: Vec<(Element, &str)> = SCENE.iter().chain(SCENE.iter()).copied().collect();
    let mut old = paras(&items);
    stamped(&mut old);
    let entries = sidecar(&old);
    let new = paras(&SCENE);
    let (ids, m) = reconcile_external(&entries, &new);
    assert!(ids.iter().all(Option::is_none), "no id may be attached: {:?}", m.new);
    for (k, slot) in m.new.iter().enumerate() {
        let Slot::Ambiguous { candidates } = slot else { panic!("expected a flagged ambiguity, got {slot:?}") };
        assert_eq!(candidates, &vec![k, k + 4], "the same block of either scene is a candidate");
    }
}

#[test]
fn editing_one_of_two_identical_scenes_keeps_both_identities() {
    let items: Vec<(Element, &str)> = SCENE.iter().chain(SCENE.iter()).copied().collect();
    let mut old = paras(&items);
    stamped(&mut old);
    let entries = sidecar(&old);
    let mut new = old.clone();
    new.insert_text(Pos::new(7, 4), "iii").expect("typo");
    let (ids, _) = reconcile_external(&entries, &without_carriers(&new));
    let truth: Vec<Option<BlockId>> = entries.iter().map(|(i, _)| Some(*i)).collect();
    assert_eq!(ids, truth, "the unchanged scene is positional, the typo is an in-place edit");
}

#[test]
fn a_heading_text_is_not_a_key_when_two_scenes_share_it() {
    // DATA-022: never match on the heading text alone. Two scenes share a heading and an
    // external editor swaps them: the bodies, not the heading, decide.
    let heading = (Element::SceneHeading, "INT. CUISINE - JOUR");
    let a = [heading, (Element::Action, "Clara entre."), (Element::Dialogue, "Bonjour.")];
    let b = [heading, (Element::Action, "Marc sort."), (Element::Dialogue, "Adieu.")];
    let old_items: Vec<_> = a.iter().chain(b.iter()).copied().collect();
    let new_items: Vec<_> = b.iter().chain(a.iter()).copied().collect();
    let mut old = paras(&old_items);
    stamped(&mut old);
    let entries = sidecar(&old);
    let (ids, _) = reconcile_external(&entries, &paras(&new_items));
    let want: Vec<Option<BlockId>> = (3..6).chain(0..3).map(|i| Some(entries[i].0)).collect();
    assert_eq!(ids, want);
}

#[test]
fn a_rewritten_block_is_flagged_or_dropped_never_attached_to_something_else() {
    // DATA-022(c): scored signatures with a conservative threshold.
    let old_items = [(Element::Action, "Avant."), (Element::Dialogue, "Le théâtre nous attend."), (Element::Action, "Après.")];
    let mut old = paras(&old_items);
    stamped(&mut old);
    let entries = sidecar(&old);

    // A small edit: matched.
    let small = paras(&[old_items[0], (Element::Dialogue, "Le théâtre nous attend demain."), old_items[2]]);
    let (ids, m) = reconcile_external(&entries, &small);
    assert_eq!(ids[1], Some(entries[1].0), "{:?}", m.new);
    assert!(matches!(m.new[1], Slot::Matched { stage: Stage::Scored, .. }));

    // A full rewrite: refused (flagged or fresh), the old block is not silently re-bound.
    let rewrite = paras(&[old_items[0], (Element::Dialogue, "La répétition peut commencer."), old_items[2]]);
    let (ids, m) = reconcile_external(&entries, &rewrite);
    assert_eq!(ids[1], None, "{:?}", m.new);
    assert!(m.gone.contains(&1) || m.ambiguous_old.iter().any(|(o, _)| *o == 1), "the old block must show up as orphaned or ambiguous");
}

#[test]
fn positional_pairing_would_attach_the_rewrite_and_the_matcher_does_not() {
    // Baseline: upstream's paragraph alignment pairs equal-length runs one to one
    // (crates/doc/src/track.rs `align`). Fine for tracked changes, wrong for identity.
    let old = fps(&[(Element::Action, "Avant."), (Element::Dialogue, "Le théâtre nous attend."), (Element::Action, "Après.")]);
    let new = fps(&[(Element::Action, "Avant."), (Element::Dialogue, "Zut, plus rien."), (Element::Action, "Après.")]);
    // Positional rule: between the two matched ends, one old and one new paragraph pair up.
    let positional = (old[0] == new[0] && old[2] == new[2]).then_some((1usize, 1usize));
    assert_eq!(positional, Some((1, 1)), "the naive rule attaches the id of block 1");
    let m = match_blocks(&old, &new, &[]);
    assert!(!matches!(m.new[1], Slot::Matched { .. }), "{:?}", m.new[1]);
}

#[test]
fn the_upstream_boneyard_anchor_rule_reattaches_by_position_among_duplicates() {
    // crates/fountain/src/board.rs `apply`: anchors find their paragraph again by text, nearest
    // to the paragraph number written. With repeated text that is a silent positional guess,
    // which is why identity must not reuse it.
    let mut s = paras(&[
        (Element::SceneHeading, "INT. CUISINE - JOUR"),
        (Element::Action, "Oui."),
        (Element::Action, "Non."),
        (Element::Action, "Oui."),
        (Element::Action, "Non."),
    ]);
    s.paras[3].bookmark = Some("repere".into());
    let text = write(&s);
    // An external editor adds one more "Oui." right after the heading.
    let edited = text.replacen("INT. CUISINE - JOUR\n\n", "INT. CUISINE - JOUR\n\nOui.\n\n", 1);
    assert_ne!(edited, text);
    let back = parse(&edited);
    let at = back.paras.iter().position(|p| p.bookmark.is_some()).expect("the bookmark survives somewhere");
    // The original "Oui." (marked) is now paragraph 4; the anchor lands on paragraph 2.
    assert_eq!(back.paras[at].text, "Oui.");
    assert_ne!(at, 4, "the anchor attached to a different paragraph than the one that was marked");
}

#[test]
fn fountain_write_then_parse_reconciles_every_block_exactly() {
    // Ids are not written into the .fountain: the sidecar holds (id, fingerprint) and the
    // reconciler gives each parsed block its id back.
    let mut s = parse(ORIGINAL);
    stamped(&mut s);
    let entries = sidecar(&s);
    let text = write(&without_carriers(&s));
    let back = parse(&text);
    let (ids, m) = reconcile_external(&entries, &back);
    assert_eq!(back.paras.len(), entries.len());
    let truth: Vec<Option<BlockId>> = entries.iter().map(|(i, _)| Some(*i)).collect();
    assert_eq!(ids, truth, "{:?}", m.new);
}

#[test]
fn reordered_fountain_fixture_moves_the_ids_with_the_scenes() {
    let mut s = parse(ORIGINAL);
    stamped(&mut s);
    let entries = sidecar(&s);
    let heads: Vec<BlockId> = scene_ids(&s).into_iter().map(|(_, id)| id).collect();
    let back = parse(REORDERED);
    let (ids, m) = reconcile_external(&entries, &back);
    assert!(ids.iter().all(Option::is_some), "{:?}", m.new);
    let new_heads: Vec<BlockId> =
        back.paras.iter().enumerate().filter(|(_, p)| p.element == Element::SceneHeading).filter_map(|(i, _)| ids[i]).collect();
    assert_eq!(new_heads, vec![heads[1], heads[0]], "the two scenes swapped places, their ids followed");
}

#[test]
fn accents_and_emoji_are_matched_by_characters_not_bytes() {
    // 02-DOMAIN-DATA section 8: accented text and emoji; no byte slicing may panic or mis-score.
    let old_items = [(Element::Action, "Avant."), (Element::Action, "Éléonore s’en va 🎭 déjà."), (Element::Action, "Après.")];
    let mut old = paras(&old_items);
    stamped(&mut old);
    let entries = sidecar(&old);
    let new = paras(&[old_items[0], (Element::Action, "Éléonore s’en va 🎭🎭 déjà."), old_items[2]]);
    let (ids, m) = reconcile_external(&entries, &new);
    assert_eq!(ids[1], Some(entries[1].0), "{:?}", m.new);
    assert!(similarity(&fingerprint(&old.paras[1]), &fingerprint(&new.paras[1])) > THRESHOLD);
}

// ---------------------------------------------------------------------------------------------
// Randomized differential test: real primitives, the carrier as the oracle.
// ---------------------------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

const HEADINGS: [&str; 3] = ["INT. CUISINE - JOUR", "INT. SALON - NUIT", "EXT. JARDIN - JOUR"];
const BLOCKS: [(Element, &str); 7] = [
    (Element::Action, "Clara entre."),
    (Element::Action, "Il pleut."),
    (Element::Character, "Clara"),
    (Element::Dialogue, "Oui."),
    (Element::Character, "Marc"),
    (Element::Dialogue, "Non."),
    (Element::Action, "Silence."),
];

/// A script whose scenes repeat headings and blocks on purpose.
fn random_script(rng: &mut Rng) -> Script {
    let mut v = Vec::new();
    for _ in 0..3 + rng.below(3) {
        v.push(Para::new(Element::SceneHeading, HEADINGS[rng.below(HEADINGS.len())]));
        for _ in 0..2 + rng.below(4) {
            let (e, t) = BLOCKS[rng.below(BLOCKS.len())];
            v.push(Para::new(e, t));
        }
    }
    Script::from_paras(v).expect("script")
}

fn boundary(s: &str, off: usize) -> usize {
    let mut o = off.min(s.len());
    while !s.is_char_boundary(o) {
        o -= 1;
    }
    o
}

/// Apply one random command with the id semantics ADR-001 specifies; `None` = not applicable.
fn random_op(s: &mut Script, rng: &mut Rng, undo: &mut Vec<Script>) -> Option<&'static str> {
    let n = s.paras.len();
    let i = rng.below(n);
    let len = s.paras[i].text.len();
    let snapshot = s.clone();
    let name = match rng.below(11) {
        0 => {
            let at = boundary(&s.paras[i].text, rng.below(len + 1));
            let text = ["x", "é", "🎭", " oui"][rng.below(4)];
            s.insert_text(Pos::new(i, at), text).ok()?;
            "type"
        }
        1 if len > 0 => {
            let a = boundary(&s.paras[i].text, rng.below(len));
            let b = boundary(&s.paras[i].text, a + 1 + rng.below(3));
            delete_range_instrumented(s, Pos::new(i, a), Pos::new(i, b));
            "delete-in-paragraph"
        }
        2 => {
            let at = boundary(&s.paras[i].text, rng.below(len + 1));
            let el = s.paras[i].element;
            s.split(Pos::new(i, at), el).ok()?;
            "split"
        }
        3 if i + 1 < n => {
            delete_range_instrumented(s, Pos::new(i, len), Pos::new(i + 1, 0));
            "join"
        }
        4 => {
            let sc = s.scenes();
            let k = sc.get(rng.below(sc.len()))?;
            let (a, b) = (Pos::new(k.para, 0), if k.end < n { Pos::new(k.end, 0) } else { s.end() });
            delete_range_instrumented(s, a, b);
            "delete-scene"
        }
        5 => {
            let sc = s.scenes();
            if sc.len() < 2 {
                return None;
            }
            s.move_scene(rng.below(sc.len()), rng.below(sc.len())).ok()?;
            "move-scene"
        }
        6 => {
            let sc = s.scenes();
            let k = sc.get(rng.below(sc.len()))?;
            let clip: Vec<Para> = s.paras[k.para..k.end].to_vec();
            let at = if rng.below(2) == 0 { 0 } else { n };
            paste_paras_hooked(s, at, &clip);
            "paste-scene"
        }
        7 => {
            let e = Element::ALL[rng.below(Element::ALL.len())];
            s.set_element(i, e).ok()?;
            "set-element"
        }
        8 => {
            let el = s.paras[i].element;
            s.paras.insert(i, Para::new(el, ""));
            "enter-at-start"
        }
        9 => {
            let blank = s.paras.iter().position(|p| p.text.is_empty())?;
            if n < 2 {
                return None;
            }
            s.paras.remove(blank);
            "remove-blank"
        }
        10 => {
            let prev = undo.pop()?;
            *s = prev;
            return Some("undo");
        }
        _ => return None,
    };
    if *s == snapshot {
        return None;
    }
    undo.push(snapshot);
    Some(name)
}

#[derive(Default, Debug)]
struct Tally {
    paragraphs: usize,
    exact: usize,
    flagged: usize,
    lost: usize,
    wrong_tie: usize,
    wrong_hard: usize,
    fresh_ok: usize,
    steps: usize,
    ops: std::collections::BTreeMap<&'static str, usize>,
    /// Per command: (exact, flagged, lost, wrong on identical or empty content).
    by_op: std::collections::BTreeMap<&'static str, [usize; 4]>,
    conflicts: usize,
}

#[test]
fn content_matcher_never_silently_swaps_over_random_command_sequences() {
    let mut t = Tally::default();
    let mut hard_examples: Vec<String> = Vec::new();
    for seed in 0..150u64 {
        let mut rng = Rng(seed * 7919 + 1);
        let mut s = random_script(&mut rng);
        let (mut reg, mut minter) = stamped(&mut s);
        let mut undo: Vec<Script> = Vec::new();
        for _ in 0..40 {
            let old = s.clone();
            let Some(name) = random_op(&mut s, &mut rng, &mut undo) else { continue };
            let new_ids = carried_ids(&s);
            let old_ids = carried_ids(&old);
            let old_pos: std::collections::HashMap<BlockId, usize> = old_ids.iter().enumerate().filter_map(|(i, id)| id.map(|id| (id, i))).collect();
            let (ofp, nfp) = (fingerprints(&old), fingerprints(&s));
            let m = match_blocks(&ofp, &nfp, &[]);
            *t.ops.entry(name).or_default() += 1;
            // A snapshot restore carries its own ids: the matcher is not the mechanism there.
            let restore = name == "undo";
            if !restore {
                t.steps += 1;
            }
            for (i, slot) in m.new.iter().enumerate().filter(|_| !restore) {
                t.paragraphs += 1;
                let truth = new_ids[i].and_then(|id| old_pos.get(&id).copied());
                let row = t.by_op.entry(name).or_default();
                match (slot, truth) {
                    (Slot::Matched { old: j, .. }, Some(tj)) if *j == tj => {
                        t.exact += 1;
                        row[0] += 1;
                    }
                    (Slot::Matched { old: j, stage }, _) => {
                        // Wrong id. If the matched block has the very same content as the true
                        // one (or as this paragraph), no content-only method can tell them apart.
                        let same_as_truth = truth.is_some_and(|tj| ofp[tj] == ofp[*j]);
                        let same_as_para = ofp[*j] == nfp[i];
                        let empty = nfp[i].text.is_empty();
                        if (same_as_truth || (truth.is_none() && same_as_para) || empty) && (stage.is_exact() || empty) {
                            t.wrong_tie += 1;
                            row[3] += 1;
                        } else {
                            t.wrong_hard += 1;
                            let dump = |sc: &Script| {
                                sc.paras.iter().map(|p| format!("{}:{}", carried(p).map_or(0, |i| i.0), p.text)).collect::<Vec<_>>().join(" | ")
                            };
                            hard_examples.push(format!(
                                "seed {seed} op {name} para {i}: {slot:?} truth {truth:?}
  old {}
  new {}",
                                dump(&old),
                                dump(&s)
                            ));
                        }
                    }
                    (Slot::Ambiguous { .. }, _) => {
                        t.flagged += 1;
                        row[1] += 1;
                    }
                    (Slot::Fresh, None) => t.fresh_ok += 1,
                    (Slot::Fresh, Some(_)) => {
                        t.lost += 1;
                        row[2] += 1;
                    }
                }
            }
            // The carrier route: complete() must find nothing to contradict and keep invariants.
            let rep = if restore { complete_restore(&mut reg, &old, &mut s, &mut minter) } else { complete(&mut reg, &old, &mut s, &mut minter) };
            t.conflicts += rep.conflicts.len();
            if !rep.conflicts.is_empty() {
                let dump =
                    |sc: &Script| sc.paras.iter().map(|p| format!("{}:{}", carried(p).map_or(0, |i| i.0), p.text)).collect::<Vec<_>>().join(" | ");
                hard_examples.push(format!(
                    "seed {seed} op {name} conflicts {:?}
  old {}
  new {}",
                    rep.conflicts,
                    dump(&old),
                    dump(&s)
                ));
            }
            if let Err(e) = check_invariants(&reg, &s) {
                panic!("seed {seed} op {name}: {e}");
            }
        }
    }
    println!("{t:#?}");
    assert_eq!(t.wrong_hard, 0, "content matcher attached a block to different content: {:#?}", &hard_examples[..hard_examples.len().min(3)]);
    assert_eq!(t.conflicts, 0, "the carrier and the content disagree on distinguishable blocks: {:#?}", &hard_examples[..hard_examples.len().min(3)]);
    assert!(t.steps > 1000, "the generator must actually exercise commands ({} steps)", t.steps);
    // Content alone cannot be the mechanism for known commands: moving a scene whose twin has
    // identical content swaps ids silently. If this ever reaches zero, revisit ADR-001.
    assert!(t.by_op.get("move-scene").is_some_and(|r| r[3] > 0), "expected identical-content moves to defeat content matching: {t:?}");
    let known = t.exact + t.flagged + t.lost + t.wrong_tie;
    assert!(t.exact * 100 >= known * 80, "unhinted matching resolves at least 80% of the carried blocks exactly: {t:?}");
}
