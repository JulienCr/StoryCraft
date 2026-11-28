//! Hard line breaks inside a speech survive an FDX round trip (one literal LF inside `<Text>`).
//! That form is unconfirmed against Final Draft. Other elements read a break as a space.
use super::*;
use scriptcraft_doc::Style;

const VERSES: &str = "Quand je vous aurai dit ce que je viens de voir,\nVous comprendrez, Monsieur, l'effroi qui me dévore ;\nLe jardin s'est tu, la nuit tombe sur le soir,\nEt personne, ici-bas, ne m'écoute plus encore.";

fn speech() -> Script {
    Script::from_paras(vec![
        Para::new(Element::SceneHeading, "INT. SALON - NUIT"),
        Para::new(Element::Character, "CLARA"),
        Para::new(Element::Dialogue, VERSES),
        Para::new(Element::Action, "Elle sort."),
    ])
    .unwrap()
}

#[test]
fn a_four_line_speech_round_trips_as_one_paragraph() {
    let s = speech();
    let xml = write(&s);
    assert!(xml.contains("Quand je vous aurai dit ce que je viens de voir,\nVous comprendrez"), "{xml}");
    let back = parse(&xml).unwrap();
    assert_eq!(back.paras.len(), 4);
    assert_eq!(back.paras[2].element, Element::Dialogue);
    assert_eq!(back.paras[2].text, VERSES);
    assert!(back.same_content(&s));
}

#[test]
fn styled_verse_lines_keep_their_styles_across_the_break() {
    let mut s = speech();
    s.set_flag(scriptcraft_doc::Pos::new(2, 40), scriptcraft_doc::Pos::new(2, 60), scriptcraft_doc::Flag::Italic, true);
    let back = parse(&write(&s)).unwrap();
    assert_eq!(back.paras[2].text, VERSES);
    assert_eq!(back.paras[2].spans, s.paras[2].spans);
    assert!(back.paras[2].spans.iter().any(|sp| sp.style != Style::PLAIN));
}

#[test]
fn crlf_in_a_dialogue_is_one_break_and_other_elements_join_with_a_space() {
    let xml = "<?xml version=\"1.0\"?><FinalDraft><Content>\
        <Paragraph Type=\"Character\"><Text>CLARA</Text></Paragraph>\
        <Paragraph Type=\"Dialogue\"><Text>one\r\ntwo</Text></Paragraph>\
        <Paragraph Type=\"Action\"><Text>one\ntwo</Text></Paragraph>\
        </Content></FinalDraft>";
    let s = parse(xml).unwrap();
    assert_eq!(s.paras[1].text, "one\ntwo");
    assert_eq!(s.paras[2].text, "one two");
}
