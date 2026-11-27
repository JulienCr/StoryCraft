//! Parser limits (kept verbatim past them) and unit hashes for reconciliation (ADR-002 A4).

mod common;

use common::*;
use scriptcraft_doc::{Element, MAX_PARA_BYTES, MAX_PARAS, Para};
use storycraft_fountain_src::{FallbackReason, OpenWarning, SaveOutcome, TruncationCause};

fn hex(h: &[u8; 32]) -> String {
    h.iter().map(|b| format!("{b:02x}")).collect()
}

/// A heading followed by enough one-line action paragraphs to pass the paragraph limit.
fn over_the_cap(extra: usize) -> String {
    let mut s = String::from("INT. A - DAY\n\n");
    for i in 0..MAX_PARAS + extra {
        s.push_str(&format!("Line {i}.\n\n"));
    }
    s
}

#[test]
fn paragraph_cap_tail_is_preserved_verbatim_when_not_edited() {
    let src = over_the_cap(10);
    let doc = open_str(&src);
    assert_eq!(doc.script().paras.len(), MAX_PARAS);
    assert_eq!(doc.alignment(), Ok(()));
    let tail_start = src.find(&format!("Line {}.", MAX_PARAS - 1)).expect("first ignored line");
    let tail_line = 1 + src[..tail_start].matches('\n').count();
    assert!(doc.warnings().contains(&OpenWarning::TruncatedTail { cause: TruncationCause::ParagraphLimit, line: tail_line }), "{:?}", doc.warnings());
    assert_eq!(doc.loss_report().truncated_tail.as_ref().map(|t| (t.line, t.bytes)), Some((tail_line, src.len() - tail_start)));

    assert_eq!(doc.save(doc.script()), SaveOutcome::Unchanged);
    for at in [1, MAX_PARAS - 1] {
        let p = patched(doc.save(&edited(doc.script(), at)));
        assert!(p.bytes.ends_with(&src.as_bytes()[tail_start..]), "the unread tail must be byte-identical after an edit of paragraph {at}");
        assert_eq!(p.bytes.len(), src.len() + " edited".len());
    }
}

#[test]
fn deleting_a_paragraph_at_the_cap_never_swallows_the_unread_tail_silently() {
    let src = over_the_cap(10);
    let doc = open_str(&src);
    let mut new = doc.script().clone();
    new.paras.remove(5);
    match doc.save(&new) {
        SaveOutcome::Fallback { losses, reason, .. } => {
            assert!(matches!(reason, FallbackReason::PatchNotVerified(_)), "{reason:?}");
            assert!(losses.truncated_tail.is_some(), "the caller must be told the unread tail is lost");
        }
        other => panic!("{}", describe(&other)),
    }
}

#[test]
fn unit_hashes_are_sha256_of_the_unit_bytes() {
    let doc = open_str("abc");
    assert_eq!(doc.units().len(), 1);
    assert_eq!(hex(&doc.units()[0].sha256), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(doc.units()[0].text_range, 0..3);
}

#[test]
fn external_edit_of_one_scene_keeps_the_other_unit_hashes() {
    let before = "INT. A - DAY\n\nOne.\n\nINT. B - DAY\n\nTwo.\n\nINT. C - DAY\n\nThree.\n";
    let after = before.replace("Two.", "Two, rewritten elsewhere.");
    let (a, b) = (open_str(before), open_str(&after));
    assert_eq!(a.units().len(), b.units().len());
    let changed: Vec<usize> = (0..a.units().len()).filter(|&i| a.units()[i].sha256 != b.units()[i].sha256).collect();
    assert_eq!(changed, vec![3], "only the edited paragraph's unit hash changes");

    let shifted = open_str(&format!("INT. 0 - DAY\n\nNew.\n\n{before}"));
    let old: Vec<_> = a.units().iter().map(|u| u.sha256).collect();
    let new: Vec<_> = shifted.units().iter().map(|u| u.sha256).collect();
    assert!(old.iter().all(|h| new.contains(h)), "units match by hash even when their position moved");
}

#[test]
fn units_are_contiguous_and_cover_every_paragraph_of_an_aligned_file() {
    for (name, src) in corpus() {
        let doc = open_str(&src);
        let units = doc.units();
        if units.is_empty() {
            assert_eq!(name, "title-only", "only a file with no paragraph has no unit");
            continue;
        }
        assert_eq!(units[0].paragraphs.start, 0, "{name}");
        assert!(units.windows(2).all(|w| w[0].paragraphs.end == w[1].paragraphs.start && w[0].text_range.end <= w[1].text_range.start), "{name}");
        assert_eq!(units.last().map(|u| u.paragraphs.end), Some(doc.script().paras.len()), "{name}");
    }
}

#[test]
fn a_paragraph_past_the_byte_limit_is_flagged_and_survives_edits_around_it() {
    let long = "word ".repeat(MAX_PARA_BYTES / 5 + 2000).trim_end().to_string();
    assert!(long.len() > MAX_PARA_BYTES + 1000);
    let src = format!("INT. A - DAY\n\nBefore.\n\n{long}\n\nAfter.\n");
    let doc = open_str(&src);
    assert_eq!(doc.alignment(), Ok(()));
    assert!(doc.script().paras[2].text.len() <= MAX_PARA_BYTES, "the parser cuts the paragraph it reads");
    assert!(doc.warnings().contains(&OpenWarning::ParagraphAtByteLimit { paragraph: 2 }), "{:?}", doc.warnings());
    assert_eq!(doc.save(doc.script()), SaveOutcome::Unchanged);

    let mut inserted = doc.script().clone();
    inserted.paras.insert(2, Para::new(Element::Action, "Next to it."));
    for (what, new) in [("before", edited(doc.script(), 1)), ("after", edited(doc.script(), 3)), ("insert", inserted)] {
        let out = String::from_utf8(patched(doc.save(&new)).bytes).expect("UTF-8");
        assert!(out.contains(&format!("\n\n{long}\n\n")), "{what}: the long paragraph changed");
        assert!(out.len() > src.len(), "{what}");
    }
}
