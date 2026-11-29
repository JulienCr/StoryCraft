//! `parse_noted`: what a read of a foreign FDX reports, and the guarantee that `parse` is unchanged.
use super::*;
use scriptcraft_doc::{Flag, Pos, Settings, TheatreStyle};

const HOSTILE: &str = include_str!("../../storycraft-corpus/fixtures/hostile-fd.fdx");

fn rich() -> Script {
    let mut s = Script::from_paras(vec![
        Para::new(Element::SceneHeading, "INT. CAFE - NIGHT"),
        Para::new(Element::Action, "Ada sets down a brass key."),
        Para::new(Element::Character, "ADA"),
        Para::new(Element::Dialogue, "Is it open?"),
    ])
    .unwrap();
    s.paras[0].scene_number = Some("1".into());
    s.paras[0].summary = "Ada arrives.".into();
    s.paras[0].tags = vec!["opening".into()];
    s.add_tag(Pos::new(1, 16), Pos::new(1, 25), "Props");
    s.add_note(Pos::new(1, 4), Pos::new(1, 8), "Gentler?", Some(CardColor::Blue), "Jo");
    s.paras[3].alternates.push(scriptcraft_doc::Alternate::plain("Open?"));
    s.set_flag(Pos::new(3, 0), Pos::new(3, 2), Flag::Italic, true);
    scriptcraft_doc::revision::add_mark(&mut s.paras[1], 0, 3, 1);
    s.settings.pages_locked = true;
    s.settings.revision.tracking = true;
    s.title.title = "Rich".into();
    s.title.author = "Ada".into();
    s
}

fn theatre() -> Script {
    let mut s = Script::from_paras(vec![Para::new(Element::Character, "CLARA"), Para::new(Element::Dialogue, "Quelle chaleur.")]).unwrap();
    s.settings = Settings::for_theatre(TheatreStyle::Inline);
    s
}

/// Every element name of `xml`, counted by a plain second pass (no parser state).
fn census(xml: &str) -> BTreeMap<String, usize> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut out = BTreeMap::new();
    loop {
        match r.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) => *out.entry(String::from_utf8_lossy(e.local_name().as_ref()).into_owned()).or_insert(0) += 1,
            Ok(Event::Eof) | Err(_) => return out,
            _ => {}
        }
    }
}

use std::collections::BTreeMap;

#[test]
fn a_file_scriptcraft_wrote_reports_nothing_to_hear() {
    for s in [rich(), theatre(), Script::new()] {
        let xml = write(&s);
        let (_, report) = parse_noted(&xml).unwrap();
        assert!(report.is_clean(), "{report:?}\n{xml}");
        assert!(report.skipped.is_empty() && report.settings.is_empty(), "{report:?}");
    }
}

#[test]
fn a_foreign_file_reports_what_it_could_not_keep() {
    let (s, r) = parse_noted(HOSTILE).unwrap();
    assert!(!r.is_clean());
    let types: Vec<_> = r.paragraph_types.iter().filter(|t| !t.native).map(|t| (t.ty.as_str(), t.element, t.count)).collect();
    assert_eq!(
        types,
        vec![
            ("Cast List", Element::Action, 1),
            ("New Act", Element::General, 1),
            ("Lyrics", Element::Action, 1),
            ("Voice Over", Element::General, 1)
        ]
    );
    assert_eq!(r.paragraph_types.iter().find(|t| t.ty == "Action").map(|t| t.count), Some(4));
    assert_eq!(r.ignored_styles, BTreeMap::from([("AllCaps".into(), 1), ("SmallCaps".into(), 1), ("Strikeout".into(), 1)]));
    assert_eq!((r.tagged_runs, r.revision_marks_dropped, r.too_deep), (1, 1, 0));
    assert_eq!(r.unanchored_total, 2);
    assert_eq!(r.unanchored_notes, ["Note libre sur le rythme du deuxieme acte.", "Autre note libre, sans auteur."]);
    let skipped: Vec<_> = r.skipped.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        skipped,
        [
            ("Annotation", 2),
            ("CustomAnnotations", 1),
            ("DeletedTextLocation", 2),
            ("ScriptNoteDefinition", 1),
            ("ScriptNoteDefinitions", 1),
            ("Watermark", 1)
        ]
    );
    assert_eq!(r.settings.keys().map(String::as_str).collect::<Vec<_>>(), ["Macros", "SmartType", "SplitState", "TagData"]);
    // The anchored note is kept; the unanchored ones are not in the script.
    assert_eq!(s.paras.iter().flat_map(|p| &p.notes).map(|n| n.text.as_str()).collect::<Vec<_>>(), ["Verifier le prenom."]);
}

#[test]
fn the_census_counts_every_element_the_file_holds() {
    for xml in [HOSTILE.to_string(), write(&rich()), write(&theatre())] {
        let (_, r) = parse_noted(&xml).unwrap();
        assert_eq!(r.elements, census(&xml));
        for (name, n) in &r.skipped {
            assert_eq!(r.elements.get(name), Some(n), "{name} is skipped and counted");
            assert!(!READ_NAMES.contains(&name.as_str()), "{name} is read");
        }
    }
}

const READ_NAMES: &[&str] = &["Paragraph", "Text", "Content", "ScriptNote"];

#[test]
fn the_hostile_fixture_reads_as_it_did_before_the_report() {
    let s = parse(HOSTILE).unwrap();
    let got: Vec<String> = s.paras.iter().map(|p| format!("{:?}|{}|{}|{}", p.element, p.text, p.spans.len(), p.notes.len())).collect();
    let want = [
        "Action|LA COMTESSE, CLARA|0|0",
        "General|ACTE I|0|0",
        "SceneHeading|INT. SALON - JOUR|0|0",
        "Action|Une phrase barree reste lisible.|0|0",
        "Action|Gras puis italique souligne et petites capitales.|2|0",
        "Action|La la la, chante-t-elle.|0|0",
        "Character|CLARA|0|0",
        "Parenthetical|(bas)|0|0",
        "Dialogue|Un texte revise sans jeu de revisions.|0|0",
        "General|Une voix venue d'ailleurs.|0|0",
        "Action|Voir le fusil au mur.|0|0",
        "Action|Une action avec une note ancree. La suite.|0|1",
        "Transition|FONDU AU NOIR.|0|0",
    ];
    assert_eq!(got, want);
}

#[test]
fn nesting_deeper_than_the_parser_follows_is_counted() {
    let depth = MAX_DEPTH + 40;
    let xml = format!("<FinalDraft><Content>{}x{}</Content></FinalDraft>", "<a>".repeat(depth), "</a>".repeat(depth));
    let (_, r) = parse_noted(&xml).unwrap();
    assert_eq!(r.too_deep, depth + 2 - MAX_DEPTH);
    let flat = format!("<FinalDraft>{}<Content/></FinalDraft>", "<b/>".repeat(5));
    assert_eq!(parse_noted(&flat).unwrap().1.too_deep, 0);
}

#[test]
fn a_hostile_census_stays_bounded() {
    let names: String = (0..3000).map(|i| format!("<n{i}/>")).collect();
    let xml = format!("<FinalDraft><Content/>{names}</FinalDraft>");
    let (_, r) = parse_noted(&xml).unwrap();
    assert!(r.skipped.len() <= 257 && r.elements.len() <= 257, "{} {}", r.skipped.len(), r.elements.len());
    assert_eq!(r.skipped.values().sum::<usize>(), 3000);
}

#[test]
fn an_entity_other_than_xmls_own_reads_as_nothing_and_is_counted() {
    let xml = "<!DOCTYPE d [<!ENTITY e \"boom\">]><FinalDraft><Content><Paragraph Type=\"Action\"><Text>a&amp;b&e;c&#65;&nbsp;</Text></Paragraph></Content></FinalDraft>";
    let (s, r) = parse_noted(xml).unwrap();
    assert_eq!(s.paras[0].text, "a&bcA", "declared entities are never expanded");
    assert_eq!(r.entities_dropped, 2);
    assert!(!r.is_clean());
}

#[test]
fn parse_refuses_what_it_refused() {
    assert_eq!(parse("<Other/>"), Err(FdxError::NotFdx("Other".into())));
    assert!(matches!(parse("<FinalDraft><Content></FinalDraft>"), Err(FdxError::Xml(_))));
}

/// The notes of `parse(xml)`, one list per paragraph, with the paragraph's text.
fn notes_of(xml: &str) -> Vec<(String, Vec<String>)> {
    let s = parse(xml).unwrap();
    s.paras.iter().map(|p| (p.text.clone(), p.notes.iter().map(|n| n.text.clone()).collect())).collect()
}

/// Expected values recorded by running `parse` of 3a7e332, before `parse_noted` existed.
#[test]
fn a_note_inside_another_notes_paragraph_reads_as_it_did_before_the_report() {
    let outer_first = "<FinalDraft><Content><Paragraph Type=\"Action\"><Text>Hello</Text><ScriptNote ID=\"1\"><Paragraph><Text>outer</Text><ScriptNote ID=\"2\"><Paragraph><Text>inner</Text></Paragraph></ScriptNote></Paragraph></ScriptNote></Paragraph></Content></FinalDraft>";
    let inner_first = "<FinalDraft><Content><Paragraph Type=\"Action\"><Text>Hello</Text><ScriptNote ID=\"1\"><Paragraph><ScriptNote ID=\"2\"><Paragraph><Text>inner</Text></Paragraph></ScriptNote><Text>outer</Text></Paragraph></ScriptNote></Paragraph></Content></FinalDraft>";
    for xml in [outer_first, inner_first] {
        assert_eq!(notes_of(xml), [("Hello".to_string(), vec!["inner\nouter".to_string()])], "{xml}");
        let (_, r) = parse_noted(xml).unwrap();
        assert_eq!(r.unanchored_total, 0, "the text went into the note: nothing was dropped");
    }
}

#[test]
fn a_note_in_a_summary_or_a_title_page_is_dropped_as_before_and_now_reported() {
    let summary = "<FinalDraft><Content><Paragraph Type=\"Scene Heading\"><SceneProperties><Summary><Paragraph><ScriptNote><Paragraph><Text>lost</Text></Paragraph></ScriptNote><Text>sum</Text></Paragraph></Summary></SceneProperties><Text>INT. A</Text></Paragraph></Content></FinalDraft>";
    let title = "<FinalDraft><Content><Paragraph Type=\"Action\"><Text>a</Text></Paragraph></Content><TitlePage><Content><Paragraph><ScriptNote><Paragraph><Text>tn</Text></Paragraph></ScriptNote><Text>T</Text></Paragraph></Content></TitlePage></FinalDraft>";
    assert_eq!(notes_of(summary), [("INT. A".to_string(), vec![])]);
    assert_eq!(notes_of(title), [("a".to_string(), vec![])]);
    assert_eq!(parse_noted(summary).unwrap().1.unanchored_notes, ["lost"]);
    assert_eq!(parse_noted(title).unwrap().1.unanchored_notes, ["tn"]);
}

#[test]
fn text_past_the_paragraph_limit_is_cut_and_counted() {
    let big = "x".repeat(100 * 1024);
    let one_run = format!("<FinalDraft><Content><Paragraph Type=\"Action\"><Text>{big}</Text></Paragraph></Content></FinalDraft>");
    let (s, r) = parse_noted(&one_run).unwrap();
    assert_eq!((s.paras[0].text.len(), r.text_too_long), (0, 1), "a run past the limit is dropped whole");
    assert!(!r.is_clean());
    // Runs that fit are kept, the one that does not is cut, and the paragraph counts once.
    let runs = format!(
        "<FinalDraft><Content><Paragraph Type=\"Action\"><Text>a</Text><Text>{big}</Text><Text>{big}</Text><Text>b</Text></Paragraph></Content></FinalDraft>"
    );
    let (s, r) = parse_noted(&runs).unwrap();
    assert_eq!((s.paras[0].text.as_str(), r.text_too_long), ("ab", 1));
    let fits =
        format!("<FinalDraft><Content><Paragraph Type=\"Action\"><Text>{}</Text></Paragraph></Content></FinalDraft>", "x".repeat(MAX_PARA_BYTES));
    assert_eq!(parse_noted(&fits).unwrap().1.text_too_long, 0, "exactly the limit fits");
}
