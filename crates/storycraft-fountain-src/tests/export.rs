//! "Export Fountain": a full canonical write and its report (ADR-002 section 8).

mod common;

use common::*;
use scriptcraft_doc::{Alternate, Element, Note, Para, Tagged};
use storycraft_fountain_src::{ExportOptions, SourceDoc, export_fountain, export_fountain_with};

fn rich_script() -> scriptcraft_doc::Script {
    let doc = open_str("Title: T\n\nINT. A - DAY\n\nOne.\n\nBOB\nHello.\n\nTwo.\n");
    let mut s = doc.script().clone();
    s.paras[1].bookmark = Some("Fog".into());
    s.paras[1].beats = vec![3, 4];
    s.paras[1].notes.push(Note::new(2, 2, "inline note", None, ""));
    s.paras[2].tagged.push(Tagged { start: 0, end: 3, category: "Cast".into() });
    s.paras[4].alternates.push(Alternate::plain("Another take."));
    s.paras[4].omitted = true;
    s.paras.insert(5, Para::new(Element::Action, ""));
    s
}

#[test]
fn export_fountain_reports_what_is_not_included() {
    let script = rich_script();
    let (bytes, report) = export_fountain(&script);
    let text = String::from_utf8(bytes).expect("UTF-8");
    assert!(!text.starts_with('\u{feff}') && !text.contains('\r'), "canonical: no BOM, LF");
    assert!(text.contains("[[inline note]]\nOne."), "inline notes are written before their paragraph");
    assert!(!text.contains("Another take."), "only the active text of an alternate survives");
    assert!(text.contains("/* ScriptCraft board:"));

    assert_eq!(report.native.production_tags, 1);
    assert_eq!(report.native.alternates, 1);
    assert_eq!(report.native.omitted_scenes, 1);
    assert_eq!((report.bookmarks, report.beat_links, report.beats), (1, 2, 0));
    assert_eq!(report.empty_paragraphs_dropped, 1);
    assert_eq!(report.notes_moved, 1);
    assert!(report.board_included);
}

#[test]
fn the_private_board_block_can_be_left_out_for_other_tools() {
    let script = rich_script();
    let (bytes, report) = export_fountain_with(&script, ExportOptions { include_board: false });
    let text = String::from_utf8(bytes).expect("UTF-8");
    assert!(!text.contains("ScriptCraft board"));
    assert!(!report.board_included);
    assert_eq!(report.bookmarks, 1, "the report still says what the script holds");
    let back = SourceDoc::open(text.as_bytes()).expect("UTF-8");
    assert!(back.script().paras.iter().all(|p| p.bookmark.is_none() && p.beats.is_empty()));
}

#[test]
fn an_export_of_a_plain_script_reports_nothing_lost() {
    let doc = open_str("INT. A - DAY\n\nOne.\n");
    let (bytes, report) = export_fountain(doc.script());
    assert_eq!(bytes, b"INT. A - DAY\n\nOne.\n");
    assert!(report.native.is_empty() && !report.board_included);
    assert_eq!((report.empty_paragraphs_dropped, report.notes_moved), (0, 0));
}
