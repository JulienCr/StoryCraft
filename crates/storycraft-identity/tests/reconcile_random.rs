//! DATA-022 calibration over the SC-002 corpus: random external edits (edit, rewrite, move,
//! delete, duplicate, split, merge) applied to the text, re-read, reconciled, and judged against
//! the id each paragraph really descends from.
//!
//! `RECONCILE_SEEDS=2000 cargo test --release -p storycraft-identity --test reconcile_random -- --nocapture`
//! measures a larger sample; the default is small enough for the ordinary test run.

mod common;

use std::collections::HashSet;

use common::*;
use scriptcraft_doc::{BlockId, Element, Para};
use storycraft_corpus::{FOUNTAIN_FIXTURES, long_doc};
use storycraft_fountain_src::{SourceDoc, export_fountain};
use storycraft_identity::{Resolution, normalize, reconcile};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
}

const WORDS: &[&str] = &[
    "la", "porte", "claque", "dans", "le", "couloir", "pendant", "que", "Marc", "cherche", "ses", "clés", "sans", "un", "mot", "elle", "regarde",
    "par", "la", "fenêtre", "et", "attend", "que", "la", "pluie", "cesse", "enfin", "le", "chien", "aboie", "quelque", "part", "dehors", "il",
    "fait", "nuit",
];

fn sentence(rng: &mut Rng) -> String {
    let n = 7 + rng.below(8);
    let mut words: Vec<&str> = (0..n).map(|_| *rng.pick(WORDS)).collect();
    words.push("encore");
    let mut s = words.join(" ");
    s.push('.');
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// A paragraph with the id of the saved block it descends from, if any.
#[derive(Clone)]
struct Item {
    para: Para,
    truth: Option<BlockId>,
    /// The saved block this one was copied from, when it is a copy: the file cannot tell which
    /// of a block and its verbatim copy is the original.
    origin: Vec<BlockId>,
}

impl Item {
    /// Every saved block this paragraph's text may come from.
    fn lineage(&self) -> Vec<BlockId> {
        self.truth.into_iter().chain(self.origin.iter().copied()).collect()
    }
}

fn scene_ranges(items: &[Item]) -> Vec<std::ops::Range<usize>> {
    let heads: Vec<usize> = (0..items.len()).filter(|&i| items[i].para.element == Element::SceneHeading).collect();
    heads.iter().enumerate().map(|(k, &h)| h..heads.get(k + 1).copied().unwrap_or(items.len())).collect()
}

fn minor_edit(text: &str, rng: &mut Rng) -> String {
    let words: Vec<&str> = text.split(' ').collect();
    let mut out: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    let k = rng.below(out.len());
    match rng.below(3) {
        0 => out[k] = format!("{}{}", out[k], "s"),
        1 => out.insert(k, rng.pick(WORDS).to_string()),
        _ => {
            out.remove(k);
        }
    }
    out.join(" ")
}

/// Apply one random external edit; `false` when the draw was not applicable.
fn edit(items: &mut Vec<Item>, rng: &mut Rng, copies: bool) -> bool {
    let ranges = scene_ranges(items);
    if ranges.is_empty() {
        return false;
    }
    let actions: Vec<usize> = (0..items.len()).filter(|&i| items[i].para.element == Element::Action && items[i].para.text.len() > 25).collect();
    let dialogues: Vec<usize> = (0..items.len()).filter(|&i| items[i].para.element == Element::Dialogue && items[i].para.text.len() > 25).collect();
    let prose: Vec<usize> = actions.iter().chain(&dialogues).copied().collect();
    match rng.below(11) {
        0 | 1 if !prose.is_empty() => {
            let i = *rng.pick(&prose);
            items[i].para.text = minor_edit(&items[i].para.text, rng);
        }
        2 if !prose.is_empty() => {
            let i = *rng.pick(&prose);
            items[i].para.text = sentence(rng);
            items[i].truth = None;
        }
        3 if !actions.is_empty() => {
            let i = *rng.pick(&actions);
            items.remove(i);
        }
        4 if ranges.len() > 1 => {
            let r = rng.pick(&ranges).clone();
            items.drain(r);
        }
        5 if ranges.len() > 1 => {
            let r = rng.pick(&ranges).clone();
            let moved: Vec<Item> = items.drain(r).collect();
            let at = rng.pick(&scene_ranges(items)).start;
            items.splice(at..at, moved);
        }
        6 if copies => {
            let r = rng.pick(&ranges).clone();
            let copy: Vec<Item> = items[r].iter().map(|it| Item { para: it.para.clone(), truth: None, origin: it.lineage() }).collect();
            let at = rng.pick(&scene_ranges(items)).start;
            items.splice(at..at, copy);
        }
        7 if copies && !actions.is_empty() => {
            let i = *rng.pick(&actions);
            let copy = Item { para: items[i].para.clone(), truth: None, origin: items[i].lineage() };
            let at = *rng.pick(&actions);
            items.insert(at, copy);
        }
        8 if !actions.is_empty() => {
            let at = *rng.pick(&actions);
            items.insert(at, Item { para: Para::new(Element::Action, sentence(rng)), truth: None, origin: Vec::new() });
        }
        9 if !actions.is_empty() => {
            let i = *rng.pick(&actions);
            let text = items[i].para.text.clone();
            let cut = text.match_indices(". ").map(|(k, _)| k + 1).filter(|&k| k >= 20 && text.len() - k >= 20).collect::<Vec<_>>();
            if cut.is_empty() {
                return false;
            }
            let k = *rng.pick(&cut);
            items[i].para.text = text[..k].trim().to_string();
            items.insert(i + 1, Item { para: Para::new(Element::Action, text[k..].trim()), truth: None, origin: items[i].lineage() });
        }
        10 => {
            let pairs: Vec<usize> = (0..items.len().saturating_sub(1))
                .filter(|&i| {
                    items[i].para.element == Element::Action && items[i + 1].para.element == Element::Action && items[i].para.text.len() > 20
                })
                .collect();
            if pairs.is_empty() {
                return false;
            }
            let i = *rng.pick(&pairs);
            let next = items.remove(i + 1);
            let joined = next.lineage();
            items[i].origin.extend(joined);
            items[i].para.text = format!("{} {}", items[i].para.text, next.para.text);
        }
        _ => return false,
    }
    true
}

#[derive(Default, Debug)]
struct Stats {
    runs: usize,
    discarded: usize,
    blocks: usize,
    followed: usize,
    correct: usize,
    wrong: usize,
    ambiguous_followed: usize,
    new_followed: usize,
    new_correct: usize,
    ambiguous_new: usize,
    copy_swaps: usize,
    twin_swaps: usize,
    exact_or_scored: usize,
}

impl Stats {
    fn add(&mut self, o: &Stats) {
        self.runs += o.runs;
        self.discarded += o.discarded;
        self.blocks += o.blocks;
        self.followed += o.followed;
        self.correct += o.correct;
        self.wrong += o.wrong;
        self.ambiguous_followed += o.ambiguous_followed;
        self.new_followed += o.new_followed;
        self.new_correct += o.new_correct;
        self.ambiguous_new += o.ambiguous_new;
        self.copy_swaps += o.copy_swaps;
        self.twin_swaps += o.twin_swaps;
        self.exact_or_scored += o.exact_or_scored;
    }
}

/// Two saved blocks with the same text and kind: nothing in a file can tell them apart.
fn twins(saved: &storycraft_identity::SavedMapping, a: BlockId, b: BlockId) -> bool {
    let find = |id| saved.blocks.iter().find(|s| s.id == id);
    matches!((find(a), find(b)), (Some(x), Some(y)) if x.kind == y.kind && x.signature.key() == y.signature.key())
}

fn run_one(name: &str, src: &str, seed: u64, copies: bool, stats: &mut Stats) {
    let (script, saved) = saved(src);
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut items: Vec<Item> = script.paras.iter().map(|p| Item { para: p.clone(), truth: p.id, origin: Vec::new() }).collect();
    let ops = 1 + rng.below(5);
    let mut applied = 0;
    for _ in 0..ops * 4 {
        if applied < ops && edit(&mut items, &mut rng, copies) {
            applied += 1;
        }
    }
    let mut edited = script.clone();
    edited.paras = items.iter().map(|it| Para { id: None, ..it.para.clone() }).collect();
    let (bytes, _) = export_fountain(&edited);
    let doc = SourceDoc::open(&bytes).expect("exported text is utf-8");
    let new = doc.script();
    let aligned = new.paras.len() == items.len()
        && new.paras.iter().zip(&items).all(|(p, it)| p.element == it.para.element && normalize(&p.text) == normalize(&it.para.text));
    stats.runs += 1;
    if !aligned || applied == 0 {
        stats.discarded += 1;
        return;
    }
    let r = reconcile(&saved, &[], new);
    if std::env::var("RECONCILE_DEBUG").is_ok_and(|v| v == format!("{name}:{seed}")) {
        for (i, b) in saved.blocks.iter().enumerate() {
            eprintln!("OLD {i:>3} {:?} {:?}", b.id.0 - BASE, script.paras[i].text.chars().take(40).collect::<String>());
        }
        for (j, (b, it)) in r.blocks.iter().zip(&items).enumerate() {
            let t = |x: Option<BlockId>| x.map(|i| i.0 - BASE);
            eprintln!(
                "NEW {j:>3} truth {:?} got {:?} {:?} {:?}",
                t(it.truth),
                t(b.id),
                b.resolution,
                new.paras[j].text.chars().take(40).collect::<String>()
            );
        }
        eprintln!("orphaned {:?} review {:?}", r.orphaned.iter().map(|i| i.0 - BASE).collect::<Vec<_>>(), r.review);
    }
    assert_eq!(r.blocks.len(), new.paras.len());
    let assigned: Vec<BlockId> = r.blocks.iter().filter_map(|b| b.id).collect();
    assert_eq!(assigned.iter().collect::<HashSet<_>>().len(), assigned.len(), "{name} seed {seed}: an id was given twice");
    assert!(r.orphaned.iter().all(|o| !assigned.contains(o)), "{name} seed {seed}: an orphan was reassigned");
    let review_old: HashSet<BlockId> = r.review.iter().map(|x| x.old).collect();
    assert!(r.orphaned.iter().all(|o| !review_old.contains(o)), "{name} seed {seed}: orphaned and in review");

    for (j, (b, it)) in r.blocks.iter().zip(&items).enumerate() {
        stats.blocks += 1;
        stats.followed += usize::from(it.truth.is_some());
        match (&b.resolution, b.id) {
            (Resolution::Ambiguous { .. }, _) => {
                if it.truth.is_some() {
                    if std::env::var("RECONCILE_SHOW").is_ok_and(|v| v == name) && !copies {
                        eprintln!("AMBIG {name} seed {seed} block {j}");
                    }
                    stats.ambiguous_followed += 1;
                } else {
                    stats.ambiguous_new += 1;
                }
            }
            (_, None) => {
                if it.truth.is_some() {
                    stats.new_followed += 1;
                } else {
                    stats.new_correct += 1;
                }
            }
            (_, Some(got)) => {
                stats.exact_or_scored += 1;
                if Some(got) == it.truth {
                    stats.correct += 1;
                } else if it.truth.is_none() && it.origin.contains(&got) {
                    stats.copy_swaps += 1;
                } else if it.lineage().iter().any(|t| twins(&saved, *t, got)) {
                    stats.twin_swaps += 1;
                } else {
                    stats.wrong += 1;
                    eprintln!("WRONG {name} seed {seed} block {j}: got {got} truth {:?} {:?} text {:?}", it.truth, b.resolution, new.paras[j].text);
                }
            }
        }
    }
}

fn corpus() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = FOUNTAIN_FIXTURES.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect();
    v.push(("long-doc".into(), long_doc::fountain(10)));
    v
}

fn pct(a: usize, b: usize) -> f64 {
    if b == 0 { 100.0 } else { 100.0 * a as f64 / b as f64 }
}

fn report(label: &str, t: &Stats) {
    eprintln!(
        "{label}: runs {} (discarded {}), blocks {}, followed {}: precision {:.3}%, recall {:.3}%, ambiguous while followed {:.3}%, new while followed {:.3}%,          wrong {}, copy swaps {}, twin swaps {}, ambiguous among new content {} of {}",
        t.runs,
        t.discarded,
        t.blocks,
        t.followed,
        pct(t.correct, t.correct + t.wrong),
        pct(t.correct, t.followed),
        pct(t.ambiguous_followed, t.followed),
        pct(t.new_followed, t.followed),
        t.wrong,
        t.copy_swaps,
        t.twin_swaps,
        t.ambiguous_new,
        t.ambiguous_new + t.new_correct
    );
}

#[test]
fn external_edit_calibration_on_corpus() {
    let seeds: u64 = std::env::var("RECONCILE_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(40);
    let (mut plain, mut copies) = (Stats::default(), Stats::default());
    for (name, src) in corpus() {
        let (mut p, mut c) = (Stats::default(), Stats::default());
        for seed in 1..=seeds {
            run_one(&name, &src, seed, false, &mut p);
            run_one(&name, &src, seed, true, &mut c);
        }
        report(&format!("{name:<16} plain"), &p);
        plain.add(&p);
        copies.add(&c);
    }
    report("without copies", &plain);
    report("with copies   ", &copies);
    assert_eq!(plain.wrong + copies.wrong, 0, "silent mis-assignments");
    assert!(plain.runs > plain.discarded * 2, "too many samples discarded: the generator is broken");
    assert!(pct(plain.correct, plain.followed) > 90.0, "recall without copies");
}
