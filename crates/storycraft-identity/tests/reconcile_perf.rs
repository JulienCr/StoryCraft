//! Cost of a reconciliation on the SC-002 long document (220 scenes: 2452 paragraphs, 131
//! pages) and on one four times as long, after 20 random external edits.
//!
//! `cargo test --release -p storycraft-identity --test reconcile_perf -- --nocapture` prints the
//! timings; the bounds are loose enough for a debug build.

mod common;

use std::time::Instant;

use common::edits::{Item, Rng, edit};
use common::*;
use scriptcraft_doc::Para;
use storycraft_corpus::long_doc;
use storycraft_fountain_src::{SourceDoc, export_fountain};
use storycraft_identity::{SavedMapping, reconcile};

fn measure(scenes: usize, seed: u64, bound_ms: u128) {
    let src = long_doc::fountain(scenes);
    let (script, _) = saved(&src);
    let t = Instant::now();
    let saved = SavedMapping::from_script(&script, Vec::new());
    let build = t.elapsed();

    let mut rng = Rng(seed);
    let mut items: Vec<Item> = script.paras.iter().map(|p| Item { para: p.clone(), truth: p.id, origin: Vec::new() }).collect();
    let mut applied = 0;
    while applied < 20 {
        if edit(&mut items, &mut rng, true) {
            applied += 1;
        }
    }
    let mut edited = script.clone();
    edited.paras = items.iter().map(|it| Para { id: None, ..it.para.clone() }).collect();
    let (bytes, _) = export_fountain(&edited);
    let doc = SourceDoc::open(&bytes).expect("utf-8");

    let t = Instant::now();
    let r = reconcile(&saved, &[], doc.script());
    let took = t.elapsed();
    let c = r.counts();
    eprintln!(
        "{} paragraphs, 20 edits: reconcile {:.1} ms (building the saved mapping: {:.1} ms); exact {}, scored {}, new {}, ambiguous {}, orphaned {}",
        script.paras.len(),
        took.as_secs_f64() * 1000.0,
        build.as_secs_f64() * 1000.0,
        c.exact,
        c.scored,
        c.new,
        c.ambiguous,
        r.orphaned.len()
    );
    assert!(took.as_millis() < bound_ms, "reconcile took {took:?}");
}

#[test]
fn reconcile_the_131_page_document_after_20_random_edits() {
    for seed in [1, 2, 3] {
        measure(220, seed, 3_000);
    }
}

#[test]
fn reconcile_ten_thousand_paragraphs_after_20_random_edits() {
    measure(880, 7, 10_000);
}

#[test]
fn a_file_where_every_paragraph_changed_stays_bounded_and_never_misassigns() {
    let (script, saved) = saved(&long_doc::fountain(220));
    let mut edited = script.clone();
    edited.paras.iter_mut().for_each(|p| {
        p.id = None;
        p.text.push_str(" (version corrigee)");
    });
    let t = Instant::now();
    let r = reconcile(&saved, &[], &edited);
    let took = t.elapsed();
    let c = r.counts();
    eprintln!(
        "every paragraph edited: reconcile {:.1} ms; scored {}, new {}, ambiguous {}",
        took.as_secs_f64() * 1000.0,
        c.scored,
        c.new,
        c.ambiguous
    );
    for (j, b) in r.blocks.iter().enumerate() {
        assert!(b.id.is_none_or(|id| Some(id) == script.paras[j].id), "block {j} took another block's id");
    }
    assert!(took.as_millis() < 5_000, "{took:?}");
}
