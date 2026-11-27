//! Characterization of what `parse` then `write` does to Fountain text (ADR-002, SC-006).
//! Every test pins the CURRENT upstream behaviour; none of them says the behaviour is right.
//! Prefix = verdict: lossless, normalized, semantic_loss, dropped.

#[macro_use]
#[path = "fidelity_corpus.rs"]
mod corpus;

use corpus::Class;
use scriptcraft_doc::{
    Alternate, Change, ChangeKind, Element, MAX_PARA_BYTES, MAX_PARAS, RevMark, RevisionSet, Script, Settings, Tagged,
};
use scriptcraft_fountain::{parse, write};

fn check(class: Class, input: &str, expected: &str, probes: &[&str]) {
    let script = parse(input);
    let out = write(&script);
    assert_eq!(out, expected, "write(parse(input))");
    match class {
        Class::Lossless => assert_eq!(out, input),
        Class::Normalized => {
            assert_ne!(out, input);
            assert_eq!(parse(&out), script, "a normalized output must read back as the same script");
        }
        Class::SemanticLoss => assert_ne!(out, input),
        Class::Dropped => assert_ne!(out, input),
    }
    for p in probes {
        assert!(input.contains(p), "probe {p:?} must be in the input");
        match class {
            Class::Dropped => assert!(!out.contains(p), "probe {p:?} must be gone from the output"),
            _ => assert!(out.contains(p), "probe {p:?} must survive in the output"),
        }
    }
}

macro_rules! row_tests {
    ($($name:ident : $class:ident, $input:expr => $out:expr, [$($probe:expr),*];)*) => {
        $( #[test] fn $name() { check(Class::$class, $input, $out, &[$($probe),*]); } )*
        const ALL: &[(&str, &str)] = &[$((stringify!($name), $input)),*];
    };
}
fidelity_rows!(row_tests);

#[test]
fn every_inventory_input_reaches_a_fixed_point_after_one_save() {
    for (name, input) in ALL {
        let once = write(&parse(input));
        let twice = write(&parse(&once));
        assert_eq!(once, twice, "{name}: a second save must not change the file again");
    }
}

#[test]
fn semantic_loss_inline_note_anchor_offset_is_lost_on_the_second_read() {
    let first = parse("INT. A - DAY\n\nHello [[a note]] world.\n");
    let second = parse(&write(&first));
    let at = |s: &Script| s.paras.get(1).and_then(|p| p.notes.first()).map(|n| (n.start, n.end));
    assert_eq!(at(&first), Some((6, 6)));
    assert_eq!(at(&second), Some((0, 0)));
}

#[test]
fn semantic_loss_first_line_with_colon_swallows_the_scene_heading_into_title_notes() {
    let src = "Note: this is a draft\nINT. A - DAY\n\nHi\n";
    let s = parse(src);
    assert_eq!(s.scenes().len(), 0);
    assert_eq!(s.title.notes, "this is a draft\nINT. A - DAY");
    assert_eq!(write(&s), "Notes:\n    this is a draft\n    INT. A - DAY\n\nHi\n");
}

#[test]
fn dropped_text_past_the_paragraph_byte_limit() {
    let src = format!("INT. A\n\n{}\n", "x".repeat(MAX_PARA_BYTES + 5_000));
    let s = parse(&src);
    assert_eq!(s.paras.get(1).map(|p| p.text.len()), Some(MAX_PARA_BYTES));
    assert!(write(&s).len() < src.len());
}

#[test]
fn dropped_paragraphs_past_the_paragraph_count_limit() {
    let src: String = (0..MAX_PARAS + 100).map(|i| format!("Line {i}\n\n")).collect();
    let s = parse(&src);
    assert_eq!(s.paras.len(), MAX_PARAS);
    let out = write(&s);
    assert!(out.contains(&format!("Line {}\n", MAX_PARAS - 1)));
    assert!(!out.contains(&format!("Line {MAX_PARAS}\n")));
}

#[test]
fn theatre_fixture_loses_only_its_boneyard_line() {
    let src = include_str!("../../fixtures/theatre-fr.fountain");
    let out = write(&parse(src));
    let lines = |t: &str| t.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect::<Vec<_>>();
    let (before, after) = (lines(src), lines(&out));
    let missing: Vec<_> = before.iter().filter(|l| !after.contains(l)).collect();
    assert_eq!(missing.len(), 1);
    assert!(missing[0].contains("BONEYARD_SENTINEL"));
    assert!(after.iter().all(|l| before.contains(l)));
}

fn heading_and_action() -> Script {
    parse("INT. A - DAY\n\nHello there friend.\n")
}

fn reread(s: &Script) -> Script {
    parse(&write(s))
}

#[test]
fn native_production_tags_do_not_survive_a_fountain_save() {
    let mut s = heading_and_action();
    s.paras[1].tagged.push(Tagged { start: 0, end: 5, category: "Props".into() });
    assert!(reread(&s).paras[1].tagged.is_empty());
}

#[test]
fn native_alternate_lines_keep_only_the_active_text_on_a_fountain_save() {
    let mut s = heading_and_action();
    s.paras[1].alternates.push(Alternate::plain("Another take entirely."));
    let out = write(&s);
    assert!(!out.contains("Another take"));
    assert!(reread(&s).paras[1].alternates.is_empty());
}

#[test]
fn native_revision_marks_do_not_survive_a_fountain_save() {
    let mut s = heading_and_action();
    s.settings.revision.sets.push(RevisionSet::new("Zebra", [9, 9, 9]));
    s.paras[1].revs.push(RevMark { start: 0, end: 5, level: 0 });
    let r = reread(&s);
    assert!(r.paras[1].revs.is_empty());
    assert!(!r.settings.revision.sets.iter().any(|x| x.name == "Zebra"));
}

#[test]
fn native_pending_tracked_deletion_is_silently_accepted_by_a_fountain_save() {
    let mut s = heading_and_action();
    s.paras[1].changes.push(Change {
        kind: ChangeKind::Delete,
        start: 5,
        end: 5,
        text: "gone ".into(),
        elements: Vec::new(),
        author: "ann".into(),
    });
    let out = write(&s);
    assert!(!out.contains("gone"));
    assert!(reread(&s).paras[1].changes.is_empty());
}

#[test]
fn native_locked_pages_and_omitted_scene_do_not_survive_a_fountain_save() {
    let mut s = heading_and_action();
    s.paras[0].page_lock.push("12".into());
    s.paras[0].omitted = true;
    let r = reread(&s);
    assert!(r.paras[0].page_lock.is_empty());
    assert!(!r.paras[0].omitted);
}

#[test]
fn native_script_settings_do_not_survive_a_fountain_save() {
    let mut s = heading_and_action();
    s.settings.more_contd = !s.settings.more_contd;
    s.settings.show_scene_numbers = !s.settings.show_scene_numbers;
    assert_eq!(reread(&s).settings, Settings::default());
}

#[test]
fn scene_card_fields_survive_a_fountain_save() {
    let mut s = parse("# ACT I\n\nINT. A - DAY\n\nBOB\nHi\n\nAL ^\nHo\n");
    let h = s.paras.iter().position(|p| p.element == Element::SceneHeading).expect("heading");
    s.paras[h].summary = "The kitchen.".into();
    s.paras[h].scene_number = Some("12A".into());
    s.paras[h].color = Some(scriptcraft_doc::CardColor::Blue);
    s.paras[h].tags = vec!["night".into(), "chase".into()];
    let r = reread(&s);
    assert_eq!(r.paras[h].summary, "The kitchen.");
    assert_eq!(r.paras[h].scene_number.as_deref(), Some("12A"));
    assert_eq!(r.paras[h].color, Some(scriptcraft_doc::CardColor::Blue));
    assert_eq!(r.paras[h].tags, vec!["night".to_string(), "chase".to_string()]);
    assert_eq!(r.paras[h].structure.len(), 1);
    assert!(r.paras.iter().any(|p| p.dual));
}

#[test]
fn bookmarks_and_beat_links_travel_in_a_private_trailing_boneyard_block() {
    let mut s = heading_and_action();
    let id = s.board.add("Opening", "The first beat.", None, 0.0, 0.0).expect("beat");
    s.paras[0].bookmark = Some("Fog".into());
    s.paras[0].beats.push(id);
    let out = write(&s);
    assert!(out.contains("/* ScriptCraft board:"));
    let r = parse(&out);
    assert_eq!(r.paras[0].bookmark.as_deref(), Some("Fog"));
    assert_eq!(r.paras[0].beats, vec![id]);
    assert_eq!(r.board.beats.len(), 1);
}

#[test]
fn board_block_is_not_re_read_when_another_app_rewrites_the_file_around_it() {
    let s = parse("INT. A - DAY\n\nHi.\n\n/* ScriptCraft board: not json */\n");
    assert_eq!(write(&s), "INT. A - DAY\n\nHi.\n");
}
