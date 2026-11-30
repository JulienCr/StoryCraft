//! The French theatre profile: the three speech layouts, acts, stage directions and the cast page.
use scriptcraft_doc::{Element, Para, Pos, Script, Settings, StructureKind, StructurePoint, TheatreStyle};

use super::*;

const L: f32 = 1.2 * 72.0;

fn play(style: TheatreStyle, paras: Vec<Para>) -> Script {
    let mut s = Script::from_paras(paras).unwrap();
    s.settings = Settings::for_theatre(style);
    s
}

fn speech(style: TheatreStyle, text: &str) -> Script {
    play(style, vec![Para::new(Element::Character, "CLARA"), Para::new(Element::Dialogue, text)])
}

fn body(l: &Layout) -> Vec<&Line> {
    l.body().map(|(_, ln)| ln).collect()
}

fn row(_l: &Layout, n: usize) -> f32 {
    TOP_PT + n as f32 * LINE_H
}

const TOP_PT: f32 = scriptcraft_geom::TOP;

#[test]
fn centered_name_sits_above_its_speech() {
    let l = layout(&speech(TheatreStyle::Centered, "Quelle chaleur ce soir."));
    let lines = body(&l);
    assert_eq!(lines.len(), 2);
    let (cue, said) = (lines[0], lines[1]);
    assert_eq!((cue.y, said.y), (row(&l, 0), row(&l, 1)));
    let (a, b) = (L, 7.07 * 72.0);
    assert!((cue.x - ((a + b - 5.0 * CHAR_W) / 2.0)).abs() < 0.01, "{}", cue.x);
    assert_eq!(said.x, L);
    assert!(cue.spans.is_empty(), "capitals, not bold");
    assert!((cue.x + 2.5 * CHAR_W - l.paper.width_pt() / 2.0).abs() < 1.0, "centred on the A4 page");
}

#[test]
fn stacked_name_is_bold_at_the_left_and_the_speech_follows_on_the_next_row() {
    let l = layout(&speech(TheatreStyle::Stacked, "Quelle chaleur ce soir."));
    let lines = body(&l);
    let (cue, said) = (lines[0], lines[1]);
    assert_eq!((cue.x, said.x), (L, L));
    assert_eq!(said.y - cue.y, LINE_H);
    assert_eq!(cue.spans.len(), 1);
    assert!(cue.spans[0].style.bold && (cue.spans[0].start, cue.spans[0].end) == (0, 5));
    assert!(said.spans.is_empty());
}

#[test]
fn inline_name_opens_the_first_row_of_the_speech() {
    let text = "Il etait une fois un jardin tres ancien ou un vieux banc de pierre attendait que quelqu'un vienne enfin s'y asseoir un soir d'ete.";
    let l = layout(&speech(TheatreStyle::Inline, text));
    let lines = body(&l);
    let cue = lines[0];
    assert_eq!((cue.text.as_str(), cue.suffix.as_str(), cue.x), ("CLARA", ". \u{2014} ", L));
    let first = lines[1];
    assert_eq!(first.y, cue.y, "name and speech share a row");
    assert!((first.x - (L + 9.0 * CHAR_W)).abs() < 0.001, "the speech starts after `CLARA. \u{2014} `");
    assert!(first.text.chars().count() <= 58 - 9);
    for next in &lines[2..] {
        assert_eq!(next.x, L, "later rows are flush left");
        assert!(next.text.chars().count() <= 58);
        assert!(next.y > first.y);
    }
    let joined: Vec<&str> = lines[1..].iter().map(|x| x.text.as_str()).collect();
    assert_eq!(joined.join(" "), text);
    assert!(l.shared_rows);
}

#[test]
fn inline_verse_lines_after_the_first_are_flush_left() {
    let l = layout(&speech(TheatreStyle::Inline, "Quand je vous aurai dit\nce que je viens de voir,\nVous comprendrez"));
    let lines = body(&l);
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[1].y, lines[0].y);
    assert!(lines[1].x > L);
    assert_eq!((lines[2].x, lines[3].x), (L, L));
    assert_eq!(lines[3].y - lines[1].y, 2.0 * LINE_H);
}

#[test]
fn inline_stage_direction_joins_the_first_row_in_italic() {
    let s = play(
        TheatreStyle::Inline,
        vec![
            Para::new(Element::Character, "ARMAND"),
            Para::new(Element::Parenthetical, "(entrant)"),
            Para::new(Element::Dialogue, "Madame la Comtesse."),
        ],
    );
    let l = layout(&s);
    let lines = body(&l);
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|x| x.y == lines[0].y));
    assert_eq!(lines[1].text, "(entrant)");
    assert!(lines[1].spans.iter().all(|sp| sp.style.italic) && !lines[1].spans.is_empty());
    let after_name = L + (6 + 4) as f32 * CHAR_W;
    assert!((lines[1].x - after_name).abs() < 0.001);
    assert!((lines[2].x - (after_name + 10.0 * CHAR_W)).abs() < 0.001, "name, stage direction and a space come first");
}

#[test]
fn a_name_too_long_to_open_the_row_keeps_its_dash_and_the_speech_starts_below() {
    let name = "LA TRES HONORABLE COMTESSE DE LA VALLEE-AUX-LOUPS";
    let s = play(TheatreStyle::Inline, vec![Para::new(Element::Character, name), Para::new(Element::Dialogue, "Bonjour.")]);
    let l = layout(&s);
    let lines = body(&l);
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[0].suffix.as_str(), lines[0].x, lines[1].x), (". \u{2014} ", L, L));
    assert_eq!(lines[1].y - lines[0].y, LINE_H, "no blank row, no stacked name");
    assert!(lines[0].spans.is_empty(), "the name is not set in bold: this is still the inline style");
}

#[test]
fn a_name_and_a_stage_direction_that_fill_the_row_get_their_own_row() {
    let speech_text = "Madame la Comtesse, vous etes en avance et le jardin vous attend depuis le matin, comme chaque soir de cet ete.";
    let s = play(
        TheatreStyle::Inline,
        vec![
            Para::new(Element::Character, "ARMAND"),
            Para::new(Element::Parenthetical, "(entrant par la gauche)"),
            Para::new(Element::Dialogue, speech_text),
        ],
    );
    let l = layout(&s);
    let lines = body(&l);
    let (cue, paren, first) = (lines[0], lines[1], lines[2]);
    assert_eq!((cue.text.as_str(), cue.suffix.as_str(), cue.x), ("ARMAND", ". \u{2014} ", L));
    assert_eq!(paren.y, cue.y, "name and stage direction share their row");
    assert!((paren.x - (L + 10.0 * CHAR_W)).abs() < 0.001);
    assert!(paren.spans.iter().all(|sp| sp.style.italic) && cue.spans.is_empty());
    assert_eq!(first.y - cue.y, LINE_H, "the speech starts on the next row");
    assert_eq!(first.x, L);
    assert!(first.text.chars().count() > 58 - 34, "and has the whole row: {}", first.text);
    let said: Vec<&str> = lines[2..].iter().map(|x| x.text.as_str()).collect();
    assert_eq!(said.join(" "), speech_text);
    assert!(lines[2..].iter().all(|x| x.x == L));
}

#[test]
fn a_lead_wider_than_a_row_wraps_and_the_speech_still_follows() {
    let long = "(il entre par la gauche, s'arrete, regarde longuement le jardin, puis reprend son souffle avant de parler)";
    let s = play(
        TheatreStyle::Inline,
        vec![Para::new(Element::Character, "ARMAND"), Para::new(Element::Parenthetical, long), Para::new(Element::Dialogue, "Bonsoir.")],
    );
    let l = layout(&s);
    let lines = body(&l);
    let paren: Vec<&&Line> = lines.iter().filter(|x| x.para == Some(1)).collect();
    assert!(paren.len() >= 2, "the stage direction wraps");
    let joined: Vec<&str> = paren.iter().map(|x| x.text.as_str()).collect();
    assert_eq!(joined.join(" "), long);
    assert!(paren.iter().all(|x| x.spans.iter().all(|sp| sp.style.italic)));
    let said = lines.iter().find(|x| x.para == Some(2)).unwrap();
    assert!(said.y > paren.last().unwrap().y && said.x == L);
}

#[test]
fn a_lead_with_rows_of_its_own_is_not_left_alone_at_the_bottom_of_a_page() {
    let mut paras = Vec::new();
    for i in 0..30 {
        paras.push(Para::new(Element::Character, "ARMAND"));
        paras.push(Para::new(Element::Parenthetical, format!("(entrant par la gauche {i})")));
        paras.push(Para::new(Element::Dialogue, "Une phrase.\nUne autre."));
    }
    let l = layout(&play(TheatreStyle::Inline, paras));
    assert!(l.pages.len() > 1);
    for p in &l.pages {
        let last = p.lines.iter().filter(|x| x.kind == LineKind::Body).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        assert_eq!(last.element, Some(Element::Dialogue), "a page ends on a speech row, not on its name");
    }
}

#[test]
fn a_speech_that_breaks_across_pages_never_repeats_the_cue_or_prints_more() {
    let long = (0..70).map(|i| format!("vers numero {i}")).collect::<Vec<_>>().join("\n");
    for style in TheatreStyle::ALL {
        let l = layout(&speech(style, &long));
        assert!(l.pages.len() >= 2, "{style:?} {} {}", l.pages.len(), l.pages[0].lines.len());
        let all: Vec<&Line> = l.pages.iter().flat_map(|p| p.lines.iter()).collect();
        assert!(all.iter().all(|x| !matches!(x.kind, LineKind::More | LineKind::Contd)), "{style:?}");
        assert_eq!(all.iter().filter(|x| x.text == "CLARA").count(), 1, "{style:?}");
    }
    let mut film = speech(TheatreStyle::Centered, &long);
    film.settings = Settings::default();
    let l = layout(&film);
    assert!(l.pages.iter().flat_map(|p| p.lines.iter()).any(|x| x.kind == LineKind::More), "screenplays keep (MORE)");
}

#[test]
fn a_cue_is_never_left_alone_at_the_bottom_of_a_page() {
    let mut paras = Vec::new();
    for i in 0..30 {
        paras.push(Para::new(Element::Character, format!("PERSONNAGE {i}")));
        paras.push(Para::new(Element::Dialogue, "Une phrase.\nUne autre."));
    }
    for style in [TheatreStyle::Centered, TheatreStyle::Stacked] {
        let l = layout(&play(style, paras.clone()));
        for p in &l.pages {
            let last = p.lines.iter().filter(|x| x.kind == LineKind::Body).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            assert_ne!(last.element, Some(Element::Character), "{style:?}");
        }
    }
}

fn with_act(style: TheatreStyle) -> Script {
    let mut s = play(
        style,
        vec![Para::new(Element::Action, "Avant."), Para::new(Element::SceneHeading, "SC\u{c8}NE 1"), Para::new(Element::Action, "Un jardin.")],
    );
    s.paras[1].structure.push(StructurePoint::new(StructureKind::Act, "Acte premier", "", None));
    s
}

#[test]
fn an_act_point_prints_a_centred_heading_on_its_own_page_in_the_theatre_profile_only() {
    let l = layout(&with_act(TheatreStyle::Centered));
    let act = l.pages.iter().enumerate().flat_map(|(i, p)| p.lines.iter().map(move |x| (i, x))).find(|(_, x)| x.kind == LineKind::Act).unwrap();
    assert_eq!((act.1.text.as_str(), act.0), ("ACTE PREMIER", 1), "uppercase, after a page break");
    assert!(act.1.spans[0].style.bold && act.1.para.is_none());
    assert!((act.1.x + 6.0 * CHAR_W - l.paper.width_pt() / 2.0).abs() < 1.0);
    let scene = l.body().find(|(_, x)| x.para == Some(1)).unwrap();
    assert_eq!(scene.0, 1, "the scene follows the heading on the same page");
    assert!(scene.1.y > act.1.y);
    let mut film = with_act(TheatreStyle::Centered);
    film.settings = Settings::default();
    assert!(layout(&film).pages.iter().flat_map(|p| &p.lines).all(|x| x.kind != LineKind::Act), "film never prints structure points");
}

#[test]
fn an_act_with_no_scene_yet_and_a_general_heading_already_printed() {
    let mut s = with_act(TheatreStyle::Centered);
    s.structure_tail.push(StructurePoint::new(StructureKind::Act, "Epilogue", "", None));
    let l = layout(&s);
    let acts: Vec<&str> = l.pages.iter().flat_map(|p| &p.lines).filter(|x| x.kind == LineKind::Act).map(|x| x.text.as_str()).collect();
    assert_eq!(acts, ["ACTE PREMIER", "EPILOGUE"]);
    let mut t = with_act(TheatreStyle::Centered);
    t.paras.insert(1, Para::new(Element::General, "ACTE PREMIER"));
    assert!(layout(&t).pages.iter().flat_map(|p| &p.lines).all(|x| x.kind != LineKind::Act), "not printed twice");
}

#[test]
fn an_act_with_text_but_no_scene_heading_after_it_prints_before_its_text() {
    let mut s = with_act(TheatreStyle::Centered);
    s.paras.push(Para::new(Element::Action, "Plus tard."));
    s.paras[3].structure.push(StructurePoint::new(StructureKind::Act, "Acte II", "", None));
    s.normalize().unwrap();
    let l = layout(&s);
    let lines: Vec<&Line> = l.pages.iter().flat_map(|p| &p.lines).collect();
    let act = lines.iter().position(|x| x.kind == LineKind::Act && x.text == "ACTE II").expect("act II prints");
    let text = lines.iter().position(|x| x.para == Some(3)).unwrap();
    assert!(act < text, "and it prints before the text it opens, not after the last line");
}

#[test]
fn an_act_left_on_a_line_of_a_speech_prints_before_the_next_block() {
    let mut s = play(
        TheatreStyle::Centered,
        vec![Para::new(Element::Character, "CLARA"), Para::new(Element::Dialogue, "Bonjour."), Para::new(Element::Action, "Plus tard.")],
    );
    s.paras[1].structure.push(StructurePoint::new(StructureKind::Act, "Acte II", "", None));
    s.normalize().unwrap();
    let l = layout(&s);
    let lines: Vec<&Line> = l.pages.iter().flat_map(|p| &p.lines).collect();
    let act = lines.iter().position(|x| x.kind == LineKind::Act && x.text == "ACTE II").expect("act II prints");
    let at = |para: usize| lines.iter().position(|x| x.para == Some(para)).unwrap();
    assert!(at(1) < act && act < at(2), "after the speech, before the text that follows");
}

#[test]
fn an_act_on_the_second_cue_of_a_dual_dialogue_still_prints() {
    let mut ben = Para::new(Element::Character, "BEN");
    ben.dual = true;
    let paras = vec![
        Para::new(Element::SceneHeading, "INT. SALLE - JOUR"),
        Para::new(Element::Character, "ANA"),
        Para::new(Element::Dialogue, "Bonjour."),
        ben,
        Para::new(Element::Dialogue, "Salut."),
    ];
    let mut s = play(TheatreStyle::Centered, paras);
    s.paras[3].structure.push(StructurePoint::new(StructureKind::Act, "Acte II", "", None));
    s.normalize().unwrap();
    let l = layout(&s);
    assert!(l.pages.iter().flat_map(|p| &p.lines).any(|x| x.kind == LineKind::Act && x.text == "ACTE II"), "the act is not lost");
}

#[test]
fn a_film_script_prints_no_act_heading_for_any_act_point_even_one_after_its_last_scene() {
    let mut film = with_act(TheatreStyle::Centered);
    film.settings = Settings::default();
    film.structure_tail.push(StructurePoint::new(StructureKind::Act, "Epilogue", "", None));
    let l = layout(&film);
    assert!(l.pages.iter().flat_map(|p| &p.lines).all(|x| x.kind != LineKind::Act), "film structure points never print");
    assert_eq!(l.pages.len(), 1, "and they add no page");
    let mut play = film.clone();
    play.settings = Settings::for_theatre(TheatreStyle::Centered);
    let acts = layout(&play).pages.iter().flat_map(|p| &p.lines).filter(|x| x.kind == LineKind::Act).count();
    assert_eq!(acts, 2, "while a play prints both");
}

#[test]
fn stage_directions_are_italic_on_screen_only_in_the_theatre_profile() {
    let paras = vec![
        Para::new(Element::Action, "Le jardin, un soir."),
        Para::new(Element::Character, "CLARA"),
        Para::new(Element::Parenthetical, "(a part)"),
    ];
    let l = layout(&play(TheatreStyle::Stacked, paras.clone()));
    for x in body(&l).into_iter().filter(|x| matches!(x.element, Some(Element::Action | Element::Parenthetical))) {
        assert_eq!((x.spans.len(), x.spans[0].style.italic), (1, true), "{x:?}");
        assert_eq!((x.spans[0].start, x.spans[0].end), (0, x.text.len()));
    }
    let mut film = play(TheatreStyle::Stacked, paras);
    film.settings = Settings::default();
    assert!(layout(&film).pages[0].lines.iter().all(|x| x.spans.is_empty()));
}

#[test]
fn up_and_down_move_by_row_across_an_inline_name() {
    let s = play(
        TheatreStyle::Inline,
        vec![
            Para::new(Element::Character, "CLARA"),
            Para::new(Element::Dialogue, "Premiere."),
            Para::new(Element::Character, "ARMAND"),
            Para::new(Element::Dialogue, "Seconde."),
        ],
    );
    let l = layout(&s);
    let (down, gx) = l.vertical(Pos::new(1, 2), 1, None).unwrap();
    assert_eq!(down.para, 3, "the next row, not the name beside the text");
    let (up, _) = l.vertical(Pos::new(3, 2), -1, Some(gx)).unwrap();
    assert_eq!(up.para, 1);
    assert!(l.vertical(Pos::new(1, 2), -1, None).is_none());
    assert!(l.vertical(Pos::new(3, 2), 1, None).is_none());
}

#[test]
fn the_cast_page_lists_roles_with_their_descriptions() {
    let s = speech(TheatreStyle::Centered, "x");
    let cast = [
        CastEntry { name: "LA COMTESSE".into(), description: "Une femme du monde, lasse et lucide.".into() },
        CastEntry { name: "ARMAND".into(), description: String::new() },
    ];
    let pages = cast_pages(&s, &cast);
    assert_eq!(pages.len(), 1);
    let p = &pages[0];
    assert!(!p.title_page && p.number.is_none());
    assert_eq!(p.lines[0].text, CAST_TITLE);
    assert!((p.lines[0].x + 6.0 * CHAR_W - 595.276 / 2.0).abs() < 1.0);
    let name = p.lines.iter().find(|x| x.text == "LA COMTESSE").unwrap();
    let desc = p.lines.iter().find(|x| x.text.starts_with("Une femme")).unwrap();
    assert_eq!((name.x, desc.y), (L, name.y));
    assert!((desc.x - (L + 24.0 * CHAR_W)).abs() < 0.001);
    let armand = p.lines.iter().find(|x| x.text == "ARMAND").unwrap();
    assert!(armand.y > name.y);
    let empty = cast_pages(&s, &[]);
    assert!(empty.len() == 1 && empty[0].lines.len() == 1, "no role: just the title");
}

#[test]
fn a_long_cast_flows_onto_more_pages_and_prints_every_role_in_order() {
    let s = speech(TheatreStyle::Centered, "x");
    let desc = "Un personnage dont la description tient sur deux lignes.";
    let cast: Vec<CastEntry> = (0..60).map(|i| CastEntry { name: format!("ROLE {i:02}"), description: desc.into() }).collect();
    let pages = cast_pages(&s, &cast);
    assert!(pages.len() >= 3, "60 two-line roles need several pages, got {}", pages.len());
    let rows = body_rows(s.settings.page.paper);
    let mut seen = Vec::new();
    for (i, p) in pages.iter().enumerate() {
        let title = if i == 0 { CAST_TITLE.to_string() } else { format!("{CAST_TITLE} (SUITE)") };
        assert_eq!(p.lines[0].text, title);
        assert!(p.lines.iter().all(|x| x.y < TOP_PT + rows as f32 * LINE_H), "page {i} stays inside the body");
        seen.extend(p.lines.iter().filter(|x| x.text.starts_with("ROLE ")).map(|x| x.text.clone()));
        let described = p.lines.iter().filter(|x| x.text.starts_with("Un personnage")).count();
        let named = p.lines.iter().filter(|x| x.text.starts_with("ROLE ")).count();
        assert_eq!(described, named, "a role is not split from its description across pages");
    }
    assert_eq!(seen, (0..60).map(|i| format!("ROLE {i:02}")).collect::<Vec<_>>());
    let one_page = cast_pages(&s, &cast[..10]);
    assert_eq!(one_page.len(), 1);
}

#[test]
fn a_role_taller_than_a_page_still_prints_in_full() {
    let s = speech(TheatreStyle::Centered, "x");
    let long = "mot ".repeat(1000);
    let cast = [CastEntry { name: "ROLE LONG".into(), description: long }, CastEntry { name: "ROLE SUIVANT".into(), description: String::new() }];
    let pages = cast_pages(&s, &cast);
    let words: usize = pages.iter().flat_map(|p| &p.lines).filter(|x| x.text.starts_with("mot")).map(|x| x.text.split(' ').count()).sum();
    assert_eq!(words, 1000);
    assert!(pages.last().unwrap().lines.iter().any(|x| x.text == "ROLE SUIVANT"));
}

#[test]
fn a_dual_speech_over_a_page_break_prints_no_more_and_no_contd_in_a_play() {
    let words = |n: usize| (0..n).map(|i| format!("Phrase numero {i} est ici.")).collect::<Vec<_>>().join(" ");
    let mut ben = Para::new(Element::Character, "BEN");
    ben.dual = true;
    let paras = vec![Para::new(Element::Character, "ANA"), Para::new(Element::Dialogue, words(150)), ben, Para::new(Element::Dialogue, words(60))];
    let mut film = Script::from_paras(paras.clone()).unwrap();
    assert!(layout(&film).pages.iter().flat_map(|p| &p.lines).any(|x| x.kind == LineKind::More), "a film still prints (MORE)");
    film.settings = Settings::for_theatre(TheatreStyle::Centered);
    let l = layout(&film);
    assert!(l.pages.len() >= 2);
    assert!(l.pages.iter().flat_map(|p| &p.lines).all(|x| !matches!(x.kind, LineKind::More | LineKind::Contd)), "no (MORE) or (CONT'D) in a play");
}

#[test]
fn locking_the_pages_of_a_play_keeps_an_act_on_its_scene_page() {
    let mut s = with_act(TheatreStyle::Centered);
    s.paras.remove(0);
    assert_eq!(layout(&s).pages.len(), 1);
    s.settings.pages_locked = true;
    s.paras[0].page_lock = vec!["1".into()];
    let l = layout(&s);
    assert_eq!(l.pages.len(), 1, "the act heading is not left alone on a page of its own");
    assert_eq!(l.pages[0].label, "1");
    assert!(l.pages[0].lines.iter().any(|x| x.kind == LineKind::Act));
}
