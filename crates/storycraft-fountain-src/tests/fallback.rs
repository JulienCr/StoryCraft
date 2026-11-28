//! Unclosed regions, misaligned files, fallbacks and the loss report.

mod common;

use common::*;
use scriptcraft_doc::{Alternate, Change, ChangeKind, Element, Para, RevMark, StructureKind, StructurePoint, Tagged};
use storycraft_fountain_src::{FallbackReason, OpenWarning, PatchFault, RegionKind, SaveOutcome, expressible_eq, native_fields};

const UNCLOSED_BONEYARD: &str = "INT. A - DAY\n\nOne.\n\nTwo /* oops\n\nThree.\n\nFour.\n";
const UNCLOSED_NOTE: &str = "INT. A - DAY\n\nOne.\n\nTwo [[oops\n\nThree.\n\nFour.\n";

#[test]
fn unclosed_boneyard_warns_on_open_and_tail_survives_save() {
    let doc = open_str(UNCLOSED_BONEYARD);
    assert!(doc.warnings().contains(&OpenWarning::UnclosedRegion { kind: RegionKind::Boneyard, line: 5 }), "{:?}", doc.warnings());
    assert_eq!(doc.script().paras.len(), 3, "the parser ignores everything after the opener");
    assert_eq!(doc.alignment(), Ok(()));
    let report = doc.loss_report();
    assert_eq!(report.unclosed_regions.len(), 1);
    assert_eq!((report.unclosed_regions[0].kind, report.unclosed_regions[0].line), (RegionKind::Boneyard, 5));
    assert_eq!(report.unclosed_regions[0].ignored_bytes, UNCLOSED_BONEYARD.len() - UNCLOSED_BONEYARD.find("/*").expect("marker"));

    let p = patched(doc.save(&edited(doc.script(), find_para(doc.script(), "One."))));
    let out = String::from_utf8(p.bytes).expect("UTF-8");
    assert!(out.ends_with("Two /* oops\n\nThree.\n\nFour.\n"), "the tail was touched: {out:?}");
    assert!(out.contains("One. edited"));
}

#[test]
fn unclosed_note_warns_on_open_and_tail_survives_save() {
    let doc = open_str(UNCLOSED_NOTE);
    assert!(doc.warnings().contains(&OpenWarning::UnclosedRegion { kind: RegionKind::Note, line: 5 }), "{:?}", doc.warnings());
    let p = patched(doc.save(&edited(doc.script(), find_para(doc.script(), "One."))));
    let out = String::from_utf8(p.bytes).expect("UTF-8");
    assert!(out.ends_with("Two [[oops\n\nThree.\n\nFour.\n"), "the tail was touched: {out:?}");
}

#[test]
fn unclosed_region_warning_counts_lines_in_crlf_files() {
    let doc = open_str(&crlf(UNCLOSED_BONEYARD));
    assert!(doc.warnings().contains(&OpenWarning::UnclosedRegion { kind: RegionKind::Boneyard, line: 5 }));
}

#[test]
fn edit_inside_unclosed_region_triggers_fallback() {
    for (src, kind) in [(UNCLOSED_BONEYARD, RegionKind::Boneyard), (UNCLOSED_NOTE, RegionKind::Note)] {
        let doc = open_str(src);
        let new = edited(doc.script(), find_para(doc.script(), "Two"));
        match doc.save(&new) {
            SaveOutcome::Fallback { bytes, losses, reason } => {
                assert_eq!(reason, FallbackReason::UnclosedRegionInEditedBlock { kind, line: 5 });
                assert_eq!(losses.unclosed_regions.len(), 1, "the tail that a full write drops must be named");
                assert!(!String::from_utf8_lossy(&bytes).contains("Three."), "a full write loses the tail");
            }
            other => panic!("{}", describe(&other)),
        }
        assert_eq!(doc.original_bytes(), src.as_bytes(), "the pristine bytes stay available to the caller");
    }
}

#[test]
fn misaligned_document_falls_back_with_loss_report() {
    let src = "INT. A - DAY\n\n!\n/* oops\n\nMore.\n";
    let doc = open_str(src);
    assert!(doc.alignment().is_err());
    assert!(doc.warnings().iter().any(|w| matches!(w, OpenWarning::NotAligned { .. })), "{:?}", doc.warnings());
    assert_eq!(doc.save(doc.script()), SaveOutcome::Unchanged, "an unmodified misaligned file is still never rewritten");
    match doc.save(&edited(doc.script(), 0)) {
        SaveOutcome::Fallback { reason: FallbackReason::NotAligned(why), losses, .. } => {
            assert!(!why.is_empty());
            assert_eq!(losses.unclosed_regions.len(), 1);
        }
        other => panic!("{}", describe(&other)),
    }
}

#[test]
fn title_page_edit_falls_back_and_names_the_keys_it_would_lose() {
    let src = "Title: Projet\nRevision: 3\nFont: Courier\n\nINT. A - DAY\n\nOne.\n";
    let doc = open_str(src);
    let mut new = doc.script().clone();
    new.title.title = "Autre".into();
    match doc.save(&new) {
        SaveOutcome::Fallback { reason, losses, bytes } => {
            assert_eq!(reason, FallbackReason::TitlePageEdited);
            assert_eq!(losses.unknown_title_keys, vec!["Revision".to_string(), "Font".to_string()]);
            assert!(String::from_utf8_lossy(&bytes).starts_with("Title: Autre\n"));
        }
        other => panic!("{}", describe(&other)),
    }
}

#[test]
fn outline_tail_edit_falls_back() {
    let doc = open_str("INT. A - DAY\n\nOne.\n\n# ACTE II\n");
    assert_eq!(doc.script().structure_tail.len(), 1);
    let mut new = doc.script().clone();
    new.structure_tail.push(StructurePoint::new(StructureKind::Act, "ACTE III", "", None));
    assert!(matches!(doc.save(&new), SaveOutcome::Fallback { reason: FallbackReason::OutlineTailEdited, .. }));
}

#[test]
fn losses_report_what_a_full_write_would_remove() {
    let src = "Title: T\nRevision: 2\n\nINT. A - DAY\n\n/* gone */\n\nFirst line\nsecond line\n\n===\n\nHello [[inline]] there.\n\nBOB\nverse one\nverse two\n";
    let doc = open_str(src);
    let l = doc.loss_report();
    assert_eq!(l.boneyards, 1);
    assert_eq!(l.page_breaks, 1);
    assert_eq!(l.inline_notes, 1);
    assert_eq!(l.joined_lines, 1, "one line folded in the action; the speech keeps its hard line break");
    assert_eq!(l.unknown_title_keys, vec!["Revision".to_string()]);
    assert!(l.unclosed_regions.is_empty() && l.truncated_tail.is_none() && l.native.is_empty());

    let clean = open_str("INT. A - DAY\n\nOne.\n\nBOB\nHello.\n").loss_report();
    assert!(clean.is_empty(), "{clean:?}");
}

#[test]
fn native_fields_are_reported_in_loss_report() {
    let src = "Title: T\n\nINT. A - DAY\n\nOne.\n";
    let doc = open_str(src);
    let mut new = doc.script().clone();
    new.title.title = "U".into();
    new.paras[1].tagged.push(Tagged { start: 0, end: 3, category: "Props".into() });
    new.paras[1].alternates.push(Alternate::plain("Other."));
    new.paras[1].revs.push(RevMark { start: 0, end: 3, level: 1 });
    new.paras[1].changes.push(Change { kind: ChangeKind::Insert, start: 0, end: 1, text: String::new(), elements: Vec::new(), author: "A".into() });
    new.paras[0].page_lock.push("1".into());
    new.paras[0].omitted = true;
    new.settings.show_scene_numbers = !new.settings.show_scene_numbers;
    let want = native_fields(&new);
    assert_eq!(
        (
            want.production_tags,
            want.alternates,
            want.revision_marks,
            want.pending_changes,
            want.locked_pages,
            want.omitted_scenes,
            want.settings_customized
        ),
        (1, 1, 1, 1, 1, 1, new.settings != scriptcraft_doc::Settings::default())
    );
    match doc.save(&new) {
        SaveOutcome::Fallback { losses, .. } => assert_eq!(losses.native, want),
        other => panic!("{}", describe(&other)),
    }
}

#[test]
fn pending_tracked_changes_are_counted_never_accepted_silently() {
    let doc = open_str("INT. A - DAY\n\nOne.\n");
    let mut new = doc.script().clone();
    new.paras[1].changes.push(Change { kind: ChangeKind::Delete, start: 0, end: 0, text: "old".into(), elements: Vec::new(), author: "A".into() });
    assert_eq!(doc.save(&new), SaveOutcome::Unchanged, "a native-only change leaves the file alone");
    assert_eq!(native_fields(&new).pending_changes, 1, "the caller warns before any save");
}

#[test]
fn patch_verification_rejects_an_injected_wrong_patch() {
    let doc = open_str(BASIC);
    let new = edited(doc.script(), find_para(doc.script(), "Hello"));
    assert!(matches!(doc.save(&new), SaveOutcome::Patched { .. }), "the clean patch verifies");
    match doc.save_with_injected_fault(&new, PatchFault::ReplaceBlock) {
        SaveOutcome::Fallback { reason: FallbackReason::PatchNotVerified(why), bytes, .. } => {
            assert!(why.contains("does not read back"), "{why}");
            assert!(!String::from_utf8_lossy(&bytes).contains("INJECTED PATCH"), "the corrupted patch must never reach the output");
            assert_eq!(bytes, full_write(&new).into_bytes());
        }
        other => panic!("a corrupted patch must be rejected, got {}", describe(&other)),
    }
}

const BASIC: &str = "INT. A - DAY\n\nOne.\n\nBOB\nHello there.\n\nTwo.\n";

#[test]
fn a_change_the_blocks_cannot_hold_falls_back_instead_of_corrupting() {
    let doc = open_str(BASIC);
    let mut new = doc.script().clone();
    new.paras.insert(3, Para::new(Element::Dialogue, "Orphan dialogue between a cue and its line."));
    match doc.save(&new) {
        SaveOutcome::Fallback { reason: FallbackReason::PatchNotVerified(why), bytes, .. } => {
            assert!(why.contains("does not read back"), "{why}");
            assert_eq!(bytes, full_write(&new).into_bytes());
        }
        other => panic!("two dialogue paragraphs in a row cannot be written, got {}", describe(&other)),
    }
}

#[test]
fn a_patch_that_drops_a_boneyard_is_rejected_even_when_the_script_still_reads_back() {
    let doc = open_str("INT. A - DAY\n\nHello /* hidden */ world.\n\nTail.\n");
    let new = edited(doc.script(), 1);
    assert!(matches!(doc.save(&new), SaveOutcome::Patched { .. }), "the clean patch keeps the comment");
    match doc.save_with_injected_fault(&new, PatchFault::DropBoneyard) {
        SaveOutcome::Fallback { reason: FallbackReason::PatchNotVerified(why), .. } => assert!(why.contains("boneyard"), "{why}"),
        other => panic!("a patch that loses a boneyard must be rejected, got {}", describe(&other)),
    }
}

#[test]
fn a_patch_that_drops_a_boneyard_nested_in_a_note_is_rejected_too() {
    let doc = open_str("INT. A - DAY\n\nHello [[note /* hidden draft */ text]] world.\n\nTail.\n");
    let new = edited(doc.script(), 1);
    assert!(matches!(doc.save(&new), SaveOutcome::Patched { .. }));
    match doc.save_with_injected_fault(&new, PatchFault::DropBoneyard) {
        SaveOutcome::Fallback { reason: FallbackReason::PatchNotVerified(why), .. } => assert!(why.contains("boneyard"), "{why}"),
        other => panic!("{}", describe(&other)),
    }
}

#[test]
fn widening_to_a_neighbouring_unit_rescues_a_patch_the_edited_unit_alone_cannot_carry() {
    // The synopsis belongs to the heading but sits after the next paragraph's block.
    let doc = open_str("INT. A - DAY\n\nOne.\n\n= Late synopsis.\n\nTwo.\n");
    assert_eq!(doc.script().paras[0].summary, "Late synopsis.");
    let new = edited(doc.script(), 1);
    let p = patched(doc.save(&new));
    assert_eq!(p.blocks[0].units, 0..3, "the heading's unit had to be rewritten with the edited one: {:?}", p.blocks);
    let again = open(&p.bytes);
    assert!(expressible_eq(again.script(), &new));
    assert_eq!(again.script().paras[0].summary, "Late synopsis.");
}

/// Issue #22: a bookmark or beat link on an empty paragraph has no Fountain form (a file holds no
/// empty paragraph to anchor it to), so a save that "changes nothing" must at least say so.
#[test]
fn bookmark_on_an_empty_paragraph_is_reported_as_native_not_dropped_silently() {
    let doc = open_str("INT. A - DAY\n\nOne.\n");
    let mut new = doc.script().clone();
    let mut empty = Para::new(Element::Action, "");
    empty.bookmark = Some("Fog".into());
    new.paras.push(empty);
    let mut linked = Para::new(Element::Action, "");
    linked.beats.push(1);
    new.paras.push(linked);

    assert!(matches!(doc.save(&new), SaveOutcome::Unchanged), "nothing a Fountain file can hold changed");
    assert_eq!(native_fields(&new).board_on_empty_paragraphs, 2);
    assert!(!native_fields(&new).is_empty());
    assert_eq!(doc.loss_report_for(&new).native.board_on_empty_paragraphs, 2);

    // The premise: a full write does not bring them back either.
    let back = scriptcraft_fountain::parse(&scriptcraft_fountain::write(&new));
    assert!(back.paras.iter().all(|p| p.bookmark.is_none() && p.beats.is_empty()), "{:?}", back.paras);
    // On a paragraph that has text they are kept, and are not reported.
    let mut kept = doc.script().clone();
    kept.paras[1].bookmark = Some("Fog".into());
    assert!(native_fields(&kept).is_empty());
}
