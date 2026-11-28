//! Hard line breaks inside a speech: one row per verse line, wrapping inside each.
use scriptcraft_doc::{Element, Para, Pos, Script};

use super::*;

const VERSES: &str = "Quand je vous aurai dit\nce que je viens de voir,\nVous comprendrez, Monsieur\nl'effroi qui me dévore.";

fn speech(text: &str) -> Script {
    Script::from_paras(vec![Para::new(Element::Character, "CLARA"), Para::new(Element::Dialogue, text)]).unwrap()
}

fn rows(l: &Layout) -> Vec<(usize, usize, String)> {
    l.body().filter(|(_, ln)| ln.element == Some(Element::Dialogue)).map(|(_, ln)| (ln.start, ln.end, ln.text.clone())).collect()
}

#[test]
fn each_verse_line_is_its_own_row() {
    let sc = speech(VERSES);
    let r = rows(&layout(&sc));
    assert_eq!(r.len(), 4, "{r:?}");
    let texts: Vec<&str> = r.iter().map(|(_, _, t)| t.as_str()).collect();
    assert_eq!(texts, VERSES.split('\n').collect::<Vec<_>>());
    assert!(r.iter().all(|(_, _, t)| !t.contains('\n')));
}

#[test]
fn a_long_verse_line_wraps_inside_its_row_group() {
    let long = "Il était une fois dans un jardin très ancien un vieux banc de pierre";
    let sc = speech(&format!("{long}\nshort"));
    let r = rows(&layout(&sc));
    assert!(r.len() >= 3, "{r:?}");
    assert_eq!(r.last().map(|(_, _, t)| t.as_str()), Some("short"));
    assert_eq!(r[0].2.split(' ').next(), Some("Il"));
}

#[test]
fn trailing_and_doubled_breaks_make_empty_rows() {
    let sc = speech("one\n\ntwo\n");
    let r = rows(&layout(&sc));
    assert_eq!(r.iter().map(|(_, _, t)| t.as_str()).collect::<Vec<_>>(), vec!["one", "", "two", ""]);
}

#[test]
fn caret_moves_down_across_hard_lines_and_home_end_stay_on_the_row() {
    let sc = speech(VERSES);
    let l = layout(&sc);
    let first_end = VERSES.find('\n').unwrap();
    // The end of verse 1 and the start of verse 2 are different rows.
    let end1 = l.caret(Pos::new(1, first_end)).unwrap();
    let start2 = l.caret(Pos::new(1, first_end + 1)).unwrap();
    assert!(start2.y > end1.y);
    assert_eq!(l.line_edge(Pos::new(1, 3), true), Some(Pos::new(1, first_end)));
    assert_eq!(l.line_edge(Pos::new(1, first_end + 4), false), Some(Pos::new(1, first_end + 1)));
    let (down, _) = l.vertical(Pos::new(1, 3), 1, None).unwrap();
    assert_eq!(down.para, 1);
    assert!(down.off > first_end, "{down:?}");
    let (up, _) = l.vertical(down, -1, None).unwrap();
    assert!(up.off <= first_end, "{up:?}");
}

#[test]
fn a_click_on_the_second_verse_lands_in_it() {
    let sc = speech(VERSES);
    let l = layout(&sc);
    let first_end = VERSES.find('\n').unwrap();
    let c = l.caret(Pos::new(1, first_end + 1)).unwrap();
    let hit = l.hit(c.page, c.x + 2.0, c.y + 3.0).unwrap();
    assert_eq!(hit, Pos::new(1, first_end + 1));
}

#[test]
fn verse_in_dual_dialogue_keeps_one_row_per_line_in_both_columns() {
    let mut b = Para::new(Element::Character, "ARMAND");
    b.dual = true;
    let sc = Script::from_paras(vec![
        Para::new(Element::Character, "CLARA"),
        Para::new(Element::Dialogue, "Un vers\nDeux vers\nTrois vers"),
        b,
        Para::new(Element::Dialogue, "Autre\nvers"),
    ])
    .unwrap();
    let l = layout(&sc);
    let rows = |para: usize| l.body().filter(|(_, ln)| ln.para == Some(para)).map(|(_, ln)| (ln.text.clone(), ln.y)).collect::<Vec<_>>();
    let (left, right) = (rows(1), rows(3));
    assert_eq!(left.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["Un vers", "Deux vers", "Trois vers"]);
    assert_eq!(right.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["Autre", "vers"]);
    assert!(left.windows(2).all(|w| w[1].1 > w[0].1) && right[1].1 > right[0].1);
    assert_eq!(left[0].1, right[0].1, "the columns start on the same row");
}

#[test]
fn wrap_breaks_splits_on_the_break_and_wraps_each_part() {
    assert_eq!(wrap_breaks("ab\ncd", 10), vec![(0, 2), (3, 5)]);
    assert_eq!(wrap_breaks("aaa bbb\nc", 4), vec![(0, 3), (4, 7), (8, 9)]);
    assert_eq!(wrap_breaks("a\n", 5), vec![(0, 1), (2, 2)]);
    assert_eq!(wrap_breaks("", 5), vec![(0, 0)]);
    assert_eq!(wrap_breaks("no break here", 5), wrap("no break here", 5));
}
