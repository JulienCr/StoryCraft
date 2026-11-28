//! The theatre profile survives an FDX round trip: the style, the A4 paper and the speech formats.
use super::*;
use scriptcraft_doc::{Settings, TheatreStyle};

fn play(style: TheatreStyle) -> Script {
    let mut s = Script::from_paras(vec![
        Para::new(Element::SceneHeading, "SC\u{c8}NE 1"),
        Para::new(Element::Character, "CLARA"),
        Para::new(Element::Dialogue, "Quelle chaleur."),
    ])
    .unwrap();
    s.settings = Settings::for_theatre(style);
    s
}

#[test]
fn every_style_round_trips_with_its_paper_and_formats() {
    for style in TheatreStyle::ALL {
        let s = play(style);
        let xml = write(&s);
        assert!(xml.contains(&format!("TheatreStyle=\"{}\"", style.id())), "{xml}");
        let back = parse(&xml).unwrap();
        assert_eq!(back.settings.theatre, Some(style));
        assert_eq!(back.settings.page.paper, scriptcraft_doc::Paper::A4);
        assert_eq!(back.settings.elements, s.settings.elements, "{style:?}");
    }
}

#[test]
fn a_film_script_writes_no_theatre_attribute_and_an_unknown_style_reads_as_film() {
    let film = Script::from_paras(vec![Para::new(Element::Action, "Il pleut.")]).unwrap();
    assert!(!write(&film).contains("TheatreStyle"));
    let xml = write(&play(TheatreStyle::Stacked)).replace("TheatreStyle=\"stacked\"", "TheatreStyle=\"gothic\"");
    assert_eq!(parse(&xml).unwrap().settings.theatre, None);
    let mut both = play(TheatreStyle::Inline);
    both.settings.spell_lang = "fr".into();
    let back = parse(&write(&both)).unwrap();
    assert_eq!((back.settings.spell_lang.as_str(), back.settings.theatre), ("fr", Some(TheatreStyle::Inline)));
}
