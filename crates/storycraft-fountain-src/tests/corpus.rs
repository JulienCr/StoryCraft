//! Behaviour over the SC-002 corpus: alignment tripwire, byte identity after one edit, and a
//! single-paragraph edit property.

mod common;

use common::*;
use scriptcraft_doc::{Element, Para};
use storycraft_fountain_src::{OpenWarning, SaveOutcome, SourceDoc, expressible_eq};

/// A future upstream parser change that makes a fixture read differently block by block turns
/// this red (ADR-002 D-013). Fixtures that hold an unclosed region still align.
#[test]
fn alignment_rate_on_the_corpus_does_not_regress() {
    let mut total = 0;
    for (name, src) in corpus() {
        for (variant, bytes) in variants(&src) {
            let doc = open(&bytes);
            total += 1;
            assert_eq!(doc.alignment(), Ok(()), "{name} [{variant}] is not aligned");
            assert!(!doc.warnings().iter().any(|w| matches!(w, OpenWarning::NotAligned { .. })), "{name} [{variant}]");
        }
    }
    assert!(total >= 60, "{total}");
}

#[test]
fn unmodified_fountain_is_not_rewritten_across_the_corpus() {
    for (name, src) in corpus() {
        for (variant, bytes) in variants(&src) {
            let doc = open(&bytes);
            assert_eq!(doc.save(doc.script()), SaveOutcome::Unchanged, "{name} [{variant}]");
            assert_eq!(doc.original_bytes(), bytes.as_slice(), "{name} [{variant}]");
        }
    }
}

#[test]
fn unmodified_blocks_stay_byte_identical_after_one_edit() {
    for (name, src) in corpus() {
        for (variant, bytes) in variants(&src) {
            let doc = open(&bytes);
            let at = doc.script().paras.len() / 2;
            let new = edited(doc.script(), at);
            let ctx = format!("{name} [{variant}] paragraph {at}");
            let p = patched(doc.save(&new));
            let bom = if doc.has_bom() { 3 } else { 0 };
            let (first, last) = (p.blocks.first().expect("one block").text_range.start, p.blocks.last().expect("one block").text_range.end);
            assert!(p.bytes.starts_with(&bytes[..bom + first]), "{ctx}: bytes before the rewritten block changed");
            assert!(p.bytes.ends_with(&bytes[bom + last..]), "{ctx}: bytes after the rewritten block changed");
            assert_eq!(p.bytes.starts_with(&[0xEF, 0xBB, 0xBF]), doc.has_bom(), "{ctx}: BOM");
            assert_eq!(p.bytes.ends_with(b"\n"), bytes.ends_with(b"\n"), "{ctx}: final newline");
            if variant.contains("crlf") {
                let lf = p.bytes.iter().filter(|&&b| b == b'\n').count();
                assert_eq!(lf, p.bytes.windows(2).filter(|w| w == b"\r\n").count(), "{ctx}: bare LF in a CRLF file");
            }
            let reopened = open(&p.bytes);
            assert!(expressible_eq(reopened.script(), &new), "{ctx}: the saved file does not read as the edited script");
        }
    }
}

/// For every paragraph of every fixture: a deterministic edit gives a verified patch or a named
/// fallback, never a patch that reads differently.
#[test]
fn single_paragraph_edit_is_patched_and_verified_or_falls_back() {
    let (mut patched_n, mut fallbacks) = (0, Vec::new());
    for (name, src) in corpus() {
        let doc = open_str(&src);
        for i in 0..doc.script().paras.len() {
            let new = edited(doc.script(), i);
            match doc.save(&new) {
                SaveOutcome::Patched { bytes, .. } => {
                    patched_n += 1;
                    let again = SourceDoc::open(&bytes).expect("UTF-8");
                    assert!(expressible_eq(again.script(), &new), "{name} paragraph {i}: patched file reads differently");
                }
                SaveOutcome::Fallback { bytes, reason, .. } => {
                    fallbacks.push(format!("{name}[{i}]: {reason:?}"));
                    assert_eq!(bytes, full_write(&new).into_bytes(), "{name} paragraph {i}: a fallback is the full canonical write");
                }
                other => panic!("{name} paragraph {i}: {}", describe(&other)),
            }
        }
    }
    println!("patched {patched_n}, fallback {}", fallbacks.len());
    for f in &fallbacks {
        println!("  {f}");
    }
    assert_eq!(fallbacks.len(), 1, "only the edit inside the unclosed region may fall back: {fallbacks:?}");
    assert!(fallbacks[0].starts_with("unclosed-region[6]: UnclosedRegionInEditedBlock"), "{fallbacks:?}");
    assert!(patched_n > 100, "{patched_n}");
}

/// Insertion and deletion of one paragraph: whatever comes back reads as the edited script.
#[test]
fn inserting_or_deleting_one_paragraph_never_yields_a_patch_that_reads_differently() {
    let (mut patched_n, mut fallbacks) = (0, Vec::new());
    for (name, src) in corpus() {
        let doc = open_str(&src);
        for (i, unit) in doc.units().iter().enumerate() {
            let mut deleted = doc.script().clone();
            deleted.paras.drain(unit.paragraphs.clone());
            let mut inserted = doc.script().clone();
            inserted.paras.insert(unit.paragraphs.end, Para::new(Element::Action, "Une ligne ajoutée."));
            for (what, new) in [("delete", deleted), ("insert", inserted)] {
                match doc.save(&new) {
                    SaveOutcome::Patched { bytes, .. } => {
                        patched_n += 1;
                        let again = SourceDoc::open(&bytes).expect("UTF-8");
                        assert!(expressible_eq(again.script(), &new), "{name} {what} {i}: patched file reads differently");
                    }
                    SaveOutcome::Fallback { reason, .. } => fallbacks.push(format!("{name} {what} {i}: {reason:?}")),
                    SaveOutcome::Unchanged => {}
                    other => panic!("{name} {what} {i}: {}", describe(&other)),
                }
            }
        }
    }
    println!("patched {patched_n}, fallback {}", fallbacks.len());
    for f in &fallbacks {
        println!("  {}", f.chars().take(200).collect::<String>());
    }
    assert!(fallbacks.iter().all(|f| f.starts_with("unclosed-region ")), "only the unclosed region may fall back: {fallbacks:?}");
    assert!(patched_n > 200, "{patched_n}");
}

/// Two distant single-paragraph edits per fixture and variant (deterministic pairs): whatever lies
/// outside the rewritten blocks is byte-identical, and the result reads as the edited script.
#[test]
fn two_distant_edits_keep_every_byte_outside_the_rewritten_blocks() {
    let (mut seed, mut checked) = (0x2545_F491_4F6C_DD1Du64, 0);
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for (name, src) in corpus() {
        for (variant, bytes) in variants(&src) {
            let doc = open(&bytes);
            let n = doc.script().paras.len();
            if n < 8 {
                continue;
            }
            for _ in 0..6 {
                let i = next(n / 2);
                let j = n / 2 + 1 + next(n - n / 2 - 1);
                let new = edited_many(doc.script(), &[i, j]);
                let ctx = format!("{name} [{variant}] paragraphs {i} and {j}");
                match doc.save(&new) {
                    SaveOutcome::Patched { bytes: out, rewritten_blocks, .. } => {
                        checked += 1;
                        let bom = if doc.has_bom() { 3 } else { 0 };
                        let unit = |p: usize| doc.units().iter().position(|u| u.paragraphs.contains(&p)).expect("unit");
                        if unit(i) + 5 < unit(j) {
                            let runs = rewritten_blocks.iter().filter(|b| b.kind == storycraft_fountain_src::RewriteKind::Units).count();
                            assert!(runs >= 2, "{ctx}: the stretch between the two edits was rewritten as one block");
                        }
                        outside_identical(&bytes, bom, &out, &rewritten_blocks).unwrap_or_else(|e| panic!("{ctx}: {e}"));
                        assert!(expressible_eq(open(&out).script(), &new), "{ctx}: reads differently");
                    }
                    SaveOutcome::Fallback { reason, .. } => {
                        assert!(name == "unclosed-region", "{ctx}: unexpected fallback {reason:?}");
                    }
                    other => panic!("{ctx}: {}", describe(&other)),
                }
            }
        }
    }
    assert!(checked > 200, "{checked}");
}
