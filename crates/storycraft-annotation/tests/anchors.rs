//! Anchors: building, resolving and moving a passage anchor, with the boundaries and the Unicode cases.

use storycraft_annotation::*;

const DOC: &str = "doc-1";
const BLOCK: &str = "block-1";

fn sel(text: &str, start: usize, end: usize) -> Anchor {
    Anchor::selection(DOC, BLOCK, text, start, end).unwrap()
}

fn at(text: &str, quote: &str) -> usize {
    text.find(quote).unwrap()
}

#[test]
fn a_selection_is_checked_against_the_block_text() {
    let text = "Marta pours coffee.";
    assert!(Anchor::selection(DOC, BLOCK, text, 0, 5).is_ok(), "start = 0");
    assert!(Anchor::selection(DOC, BLOCK, text, 0, text.len()).is_ok(), "end = len");
    assert!(Anchor::selection(DOC, BLOCK, text, 0, text.len() + 1).is_err(), "end = len + 1");
    assert!(Anchor::selection(DOC, BLOCK, text, 5, 5).is_err(), "an empty passage is a block note");
    assert!(Anchor::selection(DOC, BLOCK, text, 6, 5).is_err(), "start > end");
    let accented = "Éléonore";
    assert!(Anchor::selection(DOC, BLOCK, accented, 1, 4).is_err(), "an offset inside a character is refused");
    assert!(Anchor::selection(DOC, BLOCK, accented, 0, 2).is_ok());
}

#[test]
fn the_quote_has_a_ceiling() {
    let exact = "a".repeat(2048);
    assert!(Anchor::selection(DOC, BLOCK, &exact, 0, 2048).is_ok());
    let over = "a".repeat(2049);
    assert!(Anchor::selection(DOC, BLOCK, &over, 0, 2049).is_err());
}

#[test]
fn context_is_cut_on_characters_and_capped() {
    let text = format!("{}é👨‍👩‍👧 target {}", "x".repeat(40), "y".repeat(40));
    let start = at(&text, "target");
    let a = sel(&text, start, start + 6);
    assert_eq!(a.prefix.as_deref().map(|p| p.chars().count()), Some(32));
    assert_eq!(a.suffix.as_deref().map(|p| p.chars().count()), Some(32));
    assert!(a.prefix.as_deref().unwrap().ends_with("👨‍👩‍👧 "));
    assert!(a.validate().is_ok());
}

/// The scene id of a block note is read from the block map: a stored one is refused so the link scan
/// never sees a sibling block note as a link of an ambiguous block.
#[test]
fn only_a_scene_anchor_may_hold_a_scene_id() {
    let mut block = Anchor::block(DOC, BLOCK);
    assert!(block.validate().is_ok());
    block.scene_id = Some("scene-1".into());
    assert!(block.validate().is_err());
    let mut passage = sel("Marta pours", 0, 5);
    passage.scene_id = Some("scene-1".into());
    assert!(passage.validate().is_err());
    assert!(Anchor::scene(DOC, "scene-1").validate().is_ok());
    assert!(Anchor::document(DOC).validate().is_ok());
    let mut scene = Anchor::scene(DOC, "scene-1");
    scene.block_id = Some(BLOCK.into());
    assert!(scene.validate().is_err());
}

#[test]
fn a_contradictory_selection_anchor_is_refused() {
    let good = sel("Marta pours coffee.", 0, 5);
    let mut bad = good.clone();
    bad.hash = Some("0".repeat(64));
    assert!(bad.validate().is_err(), "hash");
    let mut bad = good.clone();
    bad.end = Some(6);
    assert!(bad.validate().is_err(), "range and quote disagree");
    let mut bad = good.clone();
    bad.prefix = Some("x".repeat(CONTEXT_CHARS + 1));
    assert!(bad.validate().is_err(), "context cap");
    let mut bad = good;
    bad.quote = None;
    assert!(bad.validate().is_err(), "missing quote");
    let mut doc = Anchor::document(DOC);
    doc.quote = Some("x".into());
    assert!(doc.validate().is_err(), "a passage field on a document anchor");
    assert!(Anchor::block("a/b", BLOCK).validate().is_err(), "an unsafe document id");
}

#[test]
fn a_passage_is_found_where_it_stayed_and_where_it_moved() {
    let text = "Marta pours coffee.";
    let a = sel(text, 6, 11);
    assert_eq!(resolve(&a, text), Resolution::At(6..11));
    let moved = "Then, slowly, Marta pours coffee.";
    assert_eq!(resolve(&a, moved), Resolution::At(at(moved, "pours")..at(moved, "pours") + 5));
}

#[test]
fn a_duplicated_quote_is_told_apart_by_its_context() {
    let text = "He said no. She said no. They said no.";
    let second = text.match_indices("no").nth(1).unwrap().0;
    let a = sel(text, second, second + 2);
    assert_eq!(resolve(&a, text), Resolution::At(second..second + 2));
    let longer = format!("Wait. {text}");
    let shifted = longer.match_indices("no").nth(1).unwrap().0;
    assert_eq!(resolve(&a, &longer), Resolution::At(shifted..shifted + 2));
}

/// Two copies with the same context never resolve to the first one: the offset hint cannot break the
/// tie, because an equal copy can sit at the old range after an insertion.
#[test]
fn a_tie_between_copies_is_ambiguous_never_the_first_match() {
    let text = "ab ab";
    let a = sel(text, 3, 5);
    let grown = "ab ab ab";
    match resolve(&a, grown) {
        Resolution::Ambiguous(c) => assert_eq!(c, [3..5, 6..8]),
        other => panic!("{other:?}"),
    }
    let a = sel("A no B", 2, 4);
    assert!(matches!(resolve(&a, "C no D no E"), Resolution::Ambiguous(c) if c == [2..4, 7..9]));
}

#[test]
fn overlapping_copies_are_all_candidates() {
    let a = sel("xaax", 1, 3);
    assert!(matches!(resolve(&a, "aaa"), Resolution::Ambiguous(c) if c == [0..2, 1..3]));
}

#[test]
fn a_quote_that_is_gone_is_lost_and_stays_in_its_block() {
    let text = "Marta pours coffee.";
    let a = sel(text, 6, 11);
    assert_eq!(resolve(&a, "Marta spills coffee."), Resolution::PassageLost);
    assert_eq!(resolve(&a, ""), Resolution::PassageLost);
    assert_eq!(resolve(&Anchor::block(DOC, BLOCK), "anything"), Resolution::Whole);
    assert_eq!(resolve(&Anchor::scene(DOC, "scene-1"), "anything"), Resolution::Whole);
}

#[test]
fn unicode_passages_resolve_on_character_boundaries() {
    for quote in ["é", "e\u{301}", "👨‍👩‍👧", "🇫🇷", "ça"] {
        let text = format!("avant {quote} après");
        let start = at(&text, quote);
        let a = sel(&text, start, start + quote.len());
        let longer = format!("encore avant {quote} après");
        let found = at(&longer, quote);
        assert_eq!(resolve(&a, &longer), Resolution::At(found..found + quote.len()), "{quote}");
        assert!(longer.is_char_boundary(found));
    }
}

fn change(start: usize, end: usize, new_len: usize) -> TextChange {
    TextChange { start, end, new_len }
}

#[test]
fn an_edit_before_inside_or_after_the_passage_moves_it_with_its_text() {
    let text = "Marta pours coffee.";
    let a = sel(text, 6, 11);
    // Before: "Marta" -> "Marthe" (one byte longer).
    match transport(&a, 6..11, &[change(0, 5, 6)], "Marthe pours coffee.") {
        Transport::Moved(m) => assert_eq!((m.start, m.end, m.quote.as_deref()), (Some(7), Some(12), Some("pours"))),
        other => panic!("{other:?}"),
    }
    // After: the passage is where it was, but its context changed.
    match transport(&a, 6..11, &[change(12, 18, 3)], "Marta pours cof.") {
        Transport::Moved(m) => assert_eq!((m.start, m.end, m.suffix.as_deref()), (Some(6), Some(11), Some(" cof."))),
        other => panic!("{other:?}"),
    }
    // The whole passage replaced: it takes the new words.
    match transport(&a, 6..11, &[change(6, 11, 6)], "Marta serves coffee.") {
        Transport::Moved(m) => assert_eq!(m.quote.as_deref(), Some("serves")),
        other => panic!("{other:?}"),
    }
    // Inside: a word of the passage grows.
    let a = sel("Marta pours the coffee.", 6, 15);
    match transport(&a, 6..15, &[change(12, 15, 8)], "Marta pours that one coffee.") {
        Transport::Moved(m) => assert_eq!(m.quote.as_deref(), Some("pours that one")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn moving_a_passage_keeps_the_fields_a_newer_version_added_to_its_anchor() {
    let mut a = sel("Marta pours coffee.", 6, 11);
    a.extra.insert("future".into(), serde_json::json!(1));
    match transport(&a, 6..11, &[change(0, 5, 6)], "Marthe pours coffee.") {
        Transport::Moved(m) => assert_eq!(m.extra.get("future"), Some(&serde_json::json!(1))),
        other => panic!("{other:?}"),
    }
}

#[test]
fn absurd_changes_are_lost_not_a_panic() {
    let a = sel("Marta pours coffee.", 6, 11);
    for c in [change(0, 5, usize::MAX), change(usize::MAX - 1, usize::MAX, 0), change(0, usize::MAX, 0), change(8, 3, 0)] {
        let _ = transport(&a, 6..11, &[c], "Marta pours coffee.");
    }
    assert_eq!(transport(&a, 6..11, &[change(0, 5, usize::MAX)], "Marta pours coffee."), Transport::Lost, "the shifted range would overflow");
}

#[test]
fn an_edit_that_straddles_the_passage_or_overlaps_another_is_lost() {
    let text = "Marta pours coffee.";
    let a = sel(text, 6, 11);
    assert_eq!(transport(&a, 6..11, &[change(4, 8, 1)], "Mart xurs coffee."), Transport::Lost, "straddles the start");
    assert_eq!(transport(&a, 6..11, &[change(9, 14, 1)], "Marta pou coffee."), Transport::Lost, "straddles the end");
    assert_eq!(transport(&a, 6..11, &[change(10, 12, 1)], "Marta pour.coffee."), Transport::Lost, "straddles the end by one byte");
    assert_eq!(transport(&a, 6..11, &[change(5, 7, 1)], "Marta.ours coffee."), Transport::Lost, "straddles the start by one byte");
    assert_eq!(transport(&a, 6..11, &[change(0, 3, 1), change(2, 4, 1)], "x"), Transport::Lost, "overlapping changes");
    assert_eq!(transport(&a, 6..11, &[change(0, 5, 0)], "x"), Transport::Lost, "the new range would leave the text");
    assert_eq!(transport(&Anchor::block(DOC, BLOCK), 0..0, &[change(0, 1, 1)], "x"), Transport::Unchanged);
}

#[test]
fn an_insertion_at_an_edge_goes_before_the_start_and_after_the_end() {
    let a = sel("Marta pours coffee.", 6, 11);
    match transport(&a, 6..11, &[change(6, 6, 4)], "Marta XXXXpours coffee.") {
        Transport::Moved(m) => assert_eq!(m.quote.as_deref(), Some("pours")),
        other => panic!("{other:?}"),
    }
    match transport(&a, 6..11, &[change(11, 11, 5)], "Marta poursABCDE coffee.") {
        Transport::Moved(m) => assert_eq!(m.quote.as_deref(), Some("pours")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn suggestions_name_where_the_quote_occurs_and_change_nothing() {
    let a = sel("Marta pours coffee.", 6, 11);
    let blocks = vec![("b-1".to_string(), "Nothing here.".to_string()), ("b-2".to_string(), "He pours and pours.".to_string())];
    let found = suggest(&a, &blocks);
    assert_eq!(found.iter().map(|s| (s.block_id.as_str(), s.range.clone())).collect::<Vec<_>>(), [("b-2", 3..8), ("b-2", 13..18)]);
    assert!(suggest(&Anchor::block(DOC, BLOCK), &blocks).is_empty());
}
