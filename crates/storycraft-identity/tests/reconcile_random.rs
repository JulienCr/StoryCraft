//! DATA-022 calibration over the SC-002 corpus: random external edits (edit, rewrite, move,
//! delete, duplicate, split, merge) applied to the text, re-read, reconciled, and judged against
//! the id each paragraph really descends from.
//!
//! `RECONCILE_SEEDS=2000 cargo test --release -p storycraft-identity --test reconcile_random -- --nocapture`
//! measures a larger sample; the default is small enough for the ordinary test run.

mod common;

use std::collections::HashSet;

use common::edits::{Item, Rng, edit};
use common::*;
use scriptcraft_doc::{BlockId, Para};
use storycraft_corpus::{FOUNTAIN_FIXTURES, long_doc};
use storycraft_fountain_src::{SourceDoc, export_fountain};
use storycraft_identity::{Resolution, normalize, reconcile};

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
                    if std::env::var("RECONCILE_SHOW").is_ok_and(|v| v == "missed") && !copies {
                        let old = script.paras.iter().find(|p| p.id == it.truth).map(|p| p.text.clone()).unwrap_or_default();
                        eprintln!("MISSED {name} seed {seed} block {j}: old {old:?} new {:?}", new.paras[j].text);
                    }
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

/// Seeds that once produced a mis-assignment, kept whatever the sample size.
const REGRESSION_SEEDS: &[u64] = &[42, 47, 50, 56, 63, 88, 168, 179, 278];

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
    let seeds: u64 = std::env::var("RECONCILE_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(100);
    let (mut plain, mut copies) = (Stats::default(), Stats::default());
    for (name, src) in corpus() {
        let (mut p, mut c) = (Stats::default(), Stats::default());
        for seed in (1..=seeds).chain(REGRESSION_SEEDS.iter().copied()) {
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
    let guesses = copies.copy_swaps + copies.twin_swaps;
    assert!(pct(guesses, copies.followed) < 2.0, "{guesses} ids went to a copy or a twin the file cannot tell from the original");
}
