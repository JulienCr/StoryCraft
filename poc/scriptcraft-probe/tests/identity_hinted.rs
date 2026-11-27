//! ADR-001 spike, part 3: option C (identity outside `Para`) given a fair chance. The same random
//! commands as `identity_adversarial.rs`, matched twice: without hints, and with the hint a
//! command bus could derive from the command's own parameters (`generator::random_op`).
//! The carrier is only the oracle here; the hinted matcher never reads it.

#[path = "identity_generator.rs"]
mod generator;

use std::collections::{BTreeMap, HashMap};

use generator::proto::*;
use generator::*;
use scriptcraft_doc::Script;

/// Per command: paragraph-steps judged, then one counter per verdict.
#[derive(Default, Clone, Copy, Debug)]
struct Row {
    judged: usize,
    exact: usize,
    flagged: usize,
    lost: usize,
    tie: usize,
    hard: usize,
    rejected_pairs: usize,
}

impl Row {
    fn add(&mut self, v: Verdict) {
        self.judged += 1;
        match v {
            Verdict::Exact => self.exact += 1,
            Verdict::Flagged => self.flagged += 1,
            Verdict::Lost => self.lost += 1,
            Verdict::Tie => self.tie += 1,
            Verdict::Hard => self.hard += 1,
            Verdict::FreshOk => {}
        }
    }
}

struct Run {
    unhinted: BTreeMap<&'static str, Row>,
    hinted: BTreeMap<&'static str, Row>,
    steps: usize,
}

fn run(drift: bool) -> Run {
    let mut r = Run { unhinted: BTreeMap::new(), hinted: BTreeMap::new(), steps: 0 };
    for seed in 0..150u64 {
        let mut rng = Rng(seed * 7919 + 1);
        let mut s = random_script(&mut rng);
        let (mut reg, mut minter) = (Registry::default(), Minter::new());
        stamp_initial(&mut reg, &mut s, &mut minter);
        let mut undo: Vec<Script> = Vec::new();
        for _ in 0..40 {
            let old = s.clone();
            let Some((name, hint)) = random_op(&mut s, &mut rng, &mut undo, drift) else { continue };
            let new_ids = carried_ids(&s);
            let old_pos: HashMap<BlockId, usize> = carried_ids(&old).iter().enumerate().filter_map(|(i, id)| id.map(|id| (id, i))).collect();
            let (ofp, nfp) = (fingerprints(&old), fingerprints(&s));
            if let Some(hint) = hint {
                r.steps += 1;
                let plain = match_blocks(&ofp, &nfp, &[]);
                let (hinted, rejected) = match_hinted(&ofp, &nfp, &hint);
                r.hinted.entry(name).or_default().rejected_pairs += rejected;
                for i in 0..nfp.len() {
                    let truth = new_ids[i].and_then(|id| old_pos.get(&id).copied());
                    r.unhinted.entry(name).or_default().add(judge(&plain.new[i], truth, &ofp, &nfp[i]));
                    r.hinted.entry(name).or_default().add(judge(&hinted.new[i], truth, &ofp, &nfp[i]));
                }
                complete(&mut reg, &old, &mut s, &mut minter);
            } else {
                complete_restore(&mut reg, &old, &mut s, &mut minter);
            }
        }
    }
    r
}

fn total(m: &BTreeMap<&'static str, Row>) -> Row {
    let mut t = Row::default();
    for r in m.values() {
        t.judged += r.judged;
        t.exact += r.exact;
        t.flagged += r.flagged;
        t.lost += r.lost;
        t.tie += r.tie;
        t.hard += r.hard;
        t.rejected_pairs += r.rejected_pairs;
    }
    t
}

fn report(title: &str, r: &Run) {
    println!("{title}: {} commands", r.steps);
    println!("{:<22}{:>8}  {:>26}  {:>26}", "command", "judged", "unhinted exact/flag/lost/swap", "hinted exact/flag/lost/swap");
    for (name, u) in &r.unhinted {
        let h = &r.hinted[name];
        println!(
            "{name:<22}{:>8}  {:>7}/{:>5}/{:>4}/{:>5}  {:>7}/{:>5}/{:>4}/{:>5}  rejected pairs {}",
            u.judged,
            u.exact,
            u.flagged,
            u.lost,
            u.tie + u.hard,
            h.exact,
            h.flagged,
            h.lost,
            h.tie + h.hard,
            h.rejected_pairs
        );
    }
    let (u, h) = (total(&r.unhinted), total(&r.hinted));
    println!(
        "{:<22}{:>8}  {:>7}/{:>5}/{:>4}/{:>5}  {:>7}/{:>5}/{:>4}/{:>5}  rejected pairs {}",
        "TOTAL",
        u.judged,
        u.exact,
        u.flagged,
        u.lost,
        u.tie + u.hard,
        h.exact,
        h.flagged,
        h.lost,
        h.tie + h.hard,
        h.rejected_pairs
    );
}

#[test]
fn hints_from_command_parameters_remove_the_silent_swaps() {
    let r = run(false);
    report("correct hints", &r);
    let (u, h) = (total(&r.unhinted), total(&r.hinted));
    assert!(u.tie > 0, "the unhinted baseline must show the swaps hints are meant to remove");
    assert_eq!(h.hard, 0);
    assert_eq!(h.tie, 0, "with hints derived from the command's parameters, no block is swapped: {h:?}");
    assert_eq!(h.rejected_pairs, 0, "the derived hints must agree with what the primitives did");
}

#[test]
fn a_hint_that_drifts_from_upstream_semantics_still_swaps_when_content_cannot_object() {
    // Same hints, but `delete_range` survivor rule frozen at upstream's old behaviour.
    let r = run(true);
    report("drifted delete_range hint", &r);
    let h = total(&r.hinted);
    println!("drifted: {h:?}");
    assert!(h.rejected_pairs + h.tie + h.hard > 0, "the drift must be visible somewhere: {h:?}");
}
