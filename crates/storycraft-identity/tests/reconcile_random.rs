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
    /// Ids given to a paragraph while the saved block's own successor, with other text, is still in the file.
    swap_present: usize,
    swap_present_identical: usize,
    /// Of `swap_present`: the paragraph that took the id sits strictly better in the saved block's place.
    swap_settled: usize,
    swap_unsettled: usize,
    /// Ids exchanged between paragraphs with identical text in a file that did not change at all.
    permuted: usize,
    /// Ids given to a copy or a twin of a block whose successor is gone from the file.
    swap_gone: usize,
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
        self.swap_present += o.swap_present;
        self.permuted += o.permuted;
        self.swap_settled += o.swap_settled;
        self.swap_unsettled += o.swap_unsettled;
        self.swap_present_identical += o.swap_present_identical;
        self.swap_gone += o.swap_gone;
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
    let unchanged = new.paras.len() == script.paras.len()
        && new.paras.iter().zip(&script.paras).all(|(a, b)| a.element == b.element && normalize(&a.text) == normalize(&b.text));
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
                let kind = saved.blocks.iter().find(|x| x.id == got).map(|x| x.kind);
                assert_eq!(kind, Some(it.para.element), "{name} seed {seed} block {j}: an id moved to another kind of element");
                if Some(got) == it.truth {
                    stats.correct += 1;
                } else {
                    let same = |q: &Item| q.para.element == it.para.element && normalize(&q.para.text) == normalize(&it.para.text);
                    let present = items.iter().position(|q| q.truth == Some(got));
                    // How many outside neighbours of paragraph `at` are the saved block's neighbours.
                    let placed = |at: usize| {
                        let oi = saved.blocks.iter().position(|x| x.id == got).expect("saved");
                        let side = |step: isize| match (
                            oi.checked_add_signed(step).filter(|&k| k < saved.blocks.len()),
                            at.checked_add_signed(step).filter(|&k| k < r.blocks.len()),
                        ) {
                            (None, None) => true,
                            (Some(a), Some(b)) => r.blocks[b].id == Some(saved.blocks[a].id),
                            _ => false,
                        };
                        usize::from(side(-1)) + usize::from(side(1))
                    };
                    match present {
                        Some(q) if same(&items[q]) && unchanged => stats.permuted += 1,
                        Some(q) => {
                            stats.swap_present += 1;
                            stats.swap_present_identical += usize::from(same(&items[q]));
                            if placed(j) == 2 && placed(q) < 2 {
                                stats.swap_settled += 1;
                                if std::env::var("RECONCILE_SHOW").is_ok_and(|v| v == "settled") {
                                    eprintln!("SETTLED {name} seed {seed} copies={copies} block {j}");
                                }
                            } else {
                                stats.swap_unsettled += 1;
                                eprintln!(
                                    "SWAP {name} seed {seed} block {j}: got {got} truth {:?} {:?} text {:?}",
                                    it.truth, b.resolution, new.paras[j].text
                                );
                            }
                        }
                        None if it.lineage().iter().any(|t| *t == got || twins(&saved, *t, got)) => stats.swap_gone += 1,
                        None => {
                            stats.wrong += 1;
                            eprintln!(
                                "WRONG {name} seed {seed} block {j}: got {got} truth {:?} {:?} text {:?}",
                                it.truth, b.resolution, new.paras[j].text
                            );
                        }
                    }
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
const REGRESSION_SEEDS: &[u64] = &[42, 47, 50, 56, 63, 88, 153, 168, 179, 278, 747, 1021, 1029, 1068, 1144, 1150, 1425, 1532, 1540, 1546, 1559, 1743];

fn pct(a: usize, b: usize) -> f64 {
    if b == 0 { 100.0 } else { 100.0 * a as f64 / b as f64 }
}

fn report(label: &str, t: &Stats) {
    eprintln!(
        "{label}: runs {} (discarded {}), blocks {}, followed {}: precision {:.3}%, recall {:.3}%, ambiguous while followed {:.3}%, new while followed {:.3}%, wrong {}, swaps with the original present {} (identical text {}, settled in place (both neighbours, original fewer) {}, not {}), identical-text exchanges {}, swaps with the original gone {}, ambiguous among new content {} of {}",
        t.runs,
        t.discarded,
        t.blocks,
        t.followed,
        pct(t.correct, t.correct + t.wrong + t.swap_present),
        pct(t.correct, t.followed),
        pct(t.ambiguous_followed, t.followed),
        pct(t.new_followed, t.followed),
        t.wrong,
        t.swap_present,
        t.swap_present_identical,
        t.swap_settled,
        t.swap_unsettled,
        t.permuted,
        t.swap_gone,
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
    assert_eq!(
        plain.swap_unsettled + copies.swap_unsettled,
        0,
        "an id went to a paragraph that sits no better than the block's own successor, which is still in the file"
    );
    assert!(plain.runs > plain.discarded * 2, "too many samples discarded: the generator is broken");
    assert!(pct(plain.correct, plain.followed) > 90.0, "recall without copies");
}
