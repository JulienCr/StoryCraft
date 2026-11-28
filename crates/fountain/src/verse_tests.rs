//! Hard line breaks inside a speech (D-016): one Dialogue paragraph, its verse lines joined by `\n`.
use super::*;
use scriptcraft_doc::{Element, Script};

const ALEXANDRINE: &str = "INT. SALON - NUIT\n\nCLARA\nQuand je vous aurai dit ce que je viens de voir,\nVous comprendrez, Monsieur, l'effroi qui me dévore ;\nLe jardin s'est tu, la nuit tombe sur le soir,\nEt personne, ici-bas, ne m'écoute plus encore.\n\nARMAND\nSoit.\n";

fn dialogues(s: &Script) -> Vec<&str> {
    s.paras.iter().filter(|p| p.element == Element::Dialogue).map(|p| p.text.as_str()).collect()
}

#[test]
fn a_speech_of_four_verse_lines_is_one_dialogue_with_hard_breaks() {
    let s = parse(ALEXANDRINE);
    let d = dialogues(&s);
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].split('\n').count(), 4, "{:?}", d[0]);
    assert!(d[0].starts_with("Quand je vous aurai dit ce que je viens de voir,\nVous comprendrez"));
    assert_eq!(d[1], "Soit.");
}

#[test]
fn verse_lines_survive_write_and_parse() {
    let s = parse(ALEXANDRINE);
    let out = write(&s);
    assert_eq!(out, ALEXANDRINE);
    assert!(parse(&out).same_content(&s));
}

#[test]
fn action_lines_are_still_joined_with_a_space() {
    let s = parse("INT. A - DAY\n\nLine one\nline two\n");
    assert_eq!(s.paras[1].text, "Line one line two");
}

#[test]
fn a_verse_line_that_looks_like_a_parenthetical_stays_dialogue() {
    let mut s = parse("INT. A - DAY\n\nBOB\nFirst line\nlast.\n");
    s.paras[2].text = "First line\n(not a direction)".into();
    let back = parse(&write(&s));
    assert!(back.same_content(&s), "{:?}", back.paras.iter().map(|p| (p.element, &p.text)).collect::<Vec<_>>());
}

#[test]
fn empty_lines_and_edge_breaks_are_not_written() {
    let mut s = parse("INT. A - DAY\n\nBOB\nOne\ntwo\n");
    s.paras[2].text = "\nOne\n\n  two  \n".into();
    assert_eq!(write(&s), "INT. A - DAY\n\nBOB\nOne\ntwo\n");
}

#[test]
fn emphasis_spans_a_hard_break() {
    let s = parse("INT. A - DAY\n\nBOB\n*first\nsecond* third\n");
    assert_eq!(s.paras[2].text, "first\nsecond third");
    assert_eq!(write(&s), "INT. A - DAY\n\nBOB\n*first\nsecond* third\n");
}
