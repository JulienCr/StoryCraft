//! Patch behaviour on small hand-written files: bytes outside the edited block never move.

mod common;

use common::*;
use scriptcraft_doc::{Element, Para};
use storycraft_fountain_src::{NormalizationKind, RewriteKind, SaveOutcome, expressible_eq, native_fields};

const BASIC: &str = "INT. A - DAY\n\nOne.\n\nBOB\nHello there.\n\nTwo.\n";

#[test]
fn unmodified_fountain_is_not_rewritten() {
    let doc = open_str(BASIC);
    assert_eq!(doc.save(doc.script()), SaveOutcome::Unchanged);

    let mut edit_then_undo = edited(doc.script(), 1);
    edit_then_undo.paras[1] = doc.script().paras[1].clone();
    assert_eq!(doc.save(&edit_then_undo), SaveOutcome::Unchanged);

    let mut native_only = doc.script().clone();
    native_only.paras[0].omitted = true;
    native_only.paras[1].page_lock.push("12".into());
    native_only.paras.push(Para::new(Element::Action, ""));
    assert_eq!(doc.save(&native_only), SaveOutcome::Unchanged, "nothing Fountain can express changed");
    assert_eq!(native_fields(&native_only).omitted_scenes, 1);
    assert_eq!(native_fields(&native_only).locked_pages, 1);
}

#[test]
fn crlf_file_stays_crlf_after_an_edit() {
    let src = crlf(BASIC);
    let doc = open_str(&src);
    let p = patched(doc.save(&edited(doc.script(), find_para(doc.script(), "Hello"))));
    let out = String::from_utf8(p.bytes).expect("UTF-8");
    assert_eq!(out.matches('\n').count(), out.matches("\r\n").count(), "bare LF in a CRLF file");
    assert!(out.contains("BOB\r\nHello there. edited\r\n"));
    assert!(out.starts_with("INT. A - DAY\r\n\r\nOne.\r\n\r\n") && out.ends_with("\r\nTwo.\r\n"));
}

#[test]
fn bom_is_kept_after_an_edit() {
    let doc = open_str(&bom(BASIC));
    assert!(doc.has_bom());
    let p = patched(doc.save(&edited(doc.script(), 1)));
    assert!(p.bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "the BOM was dropped");
    assert_eq!(&p.bytes[3..6], b"INT");
    assert_eq!(p.bytes.iter().filter(|&&b| b == 0xEF).count(), 1, "the BOM must not be doubled");

    let plain = open_str(BASIC);
    assert!(!patched(plain.save(&edited(plain.script(), 1))).bytes.starts_with(&[0xEF]));
}

#[test]
fn final_newline_and_mixed_line_endings_are_kept() {
    let doc = open_str("INT. A - DAY\r\n\r\nOne.\r\n\r\nTwo.\n\nThree.");
    let p = patched(doc.save(&edited(doc.script(), 3)));
    assert_eq!(p.bytes, b"INT. A - DAY\r\n\r\nOne.\r\n\r\nTwo.\n\nThree. edited");
    let p = patched(doc.save(&edited(doc.script(), 1)));
    assert_eq!(p.bytes, b"INT. A - DAY\r\n\r\nOne. edited\r\n\r\nTwo.\n\nThree.");
}

#[test]
fn lone_cr_file_is_patched_with_cr() {
    let doc = open_str("INT. A - DAY\r\rOne.\r\rTwo.\r");
    let p = patched(doc.save(&edited(doc.script(), 1)));
    assert_eq!(p.bytes, b"INT. A - DAY\r\rOne. edited\r\rTwo.\r");
}

#[test]
fn inline_boneyard_survives_edit_of_its_paragraph() {
    let doc = open_str("INT. A - DAY\n\nHello /* hidden */ world.\n\nTail.\n");
    let p = patched(doc.save(&edited(doc.script(), 1)));
    let out = String::from_utf8(p.bytes).expect("UTF-8");
    assert_eq!(out.matches("/* hidden */").count(), 1, "the comment was lost or duplicated: {out:?}");
    assert!(out.find("/* hidden */") < out.find("Hello"), "the comment is hoisted in front of the paragraph");
    assert!(p.normalizations.iter().any(|n| n.kind == NormalizationKind::BoneyardsHoisted && n.count == 1));
    assert!(out.ends_with("\n\nTail.\n"));
}

#[test]
fn boneyard_spanning_blank_lines_survives_edit_of_a_neighbour() {
    for src in [
        "INT. A - DAY\n\nFirst /* start\n\nSecond */ end.\n\nNeighbour.\n".to_string(),
        crlf("INT. A - DAY\n\nFirst /* start\n\nSecond */ end.\n\nNeighbour.\n"),
    ] {
        let doc = open_str(&src);
        assert_eq!(doc.script().paras.len(), 3, "the boneyard joins its two halves");
        let p = patched(doc.save(&edited(doc.script(), 2)));
        let eol = if src.contains('\r') { "\r\n" } else { "\n" };
        let keep = format!("INT. A - DAY{eol}{eol}First /* start{eol}{eol}Second */ end.{eol}{eol}");
        assert!(p.bytes.starts_with(keep.as_bytes()), "bytes before the edited block changed");
        assert!(p.bytes.ends_with(format!("Neighbour. edited{eol}").as_bytes()));
    }
}

#[test]
fn editing_the_paragraph_that_holds_a_multi_line_boneyard_keeps_it_with_unix_and_windows_endings() {
    for src in [
        "INT. A - DAY\n\nFirst /* start\nsecond line\n\nthird */ end.\n\nNext.\n".to_string(),
        crlf("INT. A - DAY\n\nFirst /* start\nsecond line\n\nthird */ end.\n\nNext.\n"),
    ] {
        let doc = open_str(&src);
        let p = patched(doc.save(&edited(doc.script(), 1)));
        let out = String::from_utf8(p.bytes).expect("UTF-8");
        let eol = if src.contains('\r') { "\r\n" } else { "\n" };
        assert!(out.contains(&format!("/* start{eol}second line{eol}{eol}third */")), "{out:?}");
        assert!(!out.contains("\r\r"), "doubled carriage return");
    }
}

#[test]
fn hard_line_breaks_are_preserved_in_untouched_blocks() {
    let src = "INT. A - DAY\n\nLine one of the action\nline two of the action\nline three.\n\nBOB\nFirst verse\nsecond verse\n\nTarget.\n";
    let doc = open_str(src);
    assert_eq!(doc.script().paras[1].text, "Line one of the action line two of the action line three.", "the parser joins the lines");
    let p = patched(doc.save(&edited(doc.script(), find_para(doc.script(), "Target"))));
    let out = String::from_utf8(p.bytes).expect("UTF-8");
    assert!(out.starts_with("INT. A - DAY\n\nLine one of the action\nline two of the action\nline three.\n\nBOB\nFirst verse\nsecond verse\n\n"));
    assert!(out.ends_with("Target. edited\n"));

    let joined = patched(doc.save(&edited(doc.script(), 1)));
    assert!(joined.normalizations.iter().any(|n| n.kind == NormalizationKind::HardLinesJoined && n.count == 2), "{:?}", joined.normalizations);
}

#[test]
fn inline_notes_of_an_edited_block_are_reported_as_moved() {
    let doc = open_str("INT. A - DAY\n\nLéa lit [[vérifier le prénom]] la lettre.\n\nNext.\n");
    let p = patched(doc.save(&edited(doc.script(), 1)));
    assert!(p.normalizations.iter().any(|n| n.kind == NormalizationKind::InlineNotesMoved && n.count == 1));
    let out = String::from_utf8(p.bytes).expect("UTF-8");
    assert!(out.contains("[[vérifier le prénom]]\nLéa lit la lettre. edited"), "{out:?}");
}

#[test]
fn editing_a_heading_regenerates_its_synopsis_and_colour_note_without_duplicating_them() {
    let src = "INT. KITCHEN - DAY\n\n= Clara finds the word.\n\n[[color: blue]]\n\nAction.\n";
    let doc = open_str(src);
    let mut new = doc.script().clone();
    new.paras[0].summary = "A new summary.".into();
    let out = String::from_utf8(patched(doc.save(&new)).bytes).expect("UTF-8");
    assert_eq!(out.matches("= A new summary.").count(), 1);
    assert!(!out.contains("Clara finds the word."));
    assert_eq!(out.matches("[[color: blue]]").count(), 1);
    assert!(out.ends_with("\n\nAction.\n"));
}

#[test]
fn inserting_and_deleting_paragraphs_only_touches_the_neighbouring_units() {
    let doc = open_str(BASIC);
    let mut grown = doc.script().clone();
    grown.paras.insert(2, Para::new(Element::Action, "Inserted."));
    let p = patched(doc.save(&grown));
    let span = diff_span(BASIC.as_bytes(), &p.bytes);
    assert!(span.start >= "INT. A - DAY\n\n".len() && p.bytes.ends_with(b"\n\nBOB\nHello there.\n\nTwo.\n"), "{span:?}");
    assert!(String::from_utf8_lossy(&p.bytes).contains("One.\n\nInserted.\n\nBOB"));

    let mut shrunk = doc.script().clone();
    shrunk.paras.drain(2..4);
    let out = String::from_utf8(patched(doc.save(&shrunk)).bytes).expect("UTF-8");
    assert_eq!(out, "INT. A - DAY\n\nOne.\n\nTwo.\n");

    let mut last = doc.script().clone();
    last.paras.truncate(1);
    assert_eq!(String::from_utf8(patched(doc.save(&last)).bytes).expect("UTF-8"), "INT. A - DAY\n");
}

#[test]
fn appending_after_the_last_paragraph_keeps_a_missing_final_newline() {
    let doc = open_str("INT. A - DAY\n\nOne.");
    let mut grown = doc.script().clone();
    grown.paras.push(Para::new(Element::Action, "Two."));
    assert_eq!(patched(doc.save(&grown)).bytes, b"INT. A - DAY\n\nOne.\n\nTwo.");
}

#[test]
fn a_file_with_only_a_title_page_gets_new_text_appended_and_keeps_its_keys() {
    let src = "Title: Projet\nAuthor: Corpus\nRevision: 1\n";
    let doc = open_str(src);
    assert_eq!(doc.alignment(), Ok(()));
    assert!(doc.units().is_empty());
    let mut new = doc.script().clone();
    new.paras[0].text = "Premier paragraphe.".into();
    let p = patched(doc.save(&new));
    assert_eq!(p.blocks.first().map(|b| b.kind), Some(RewriteKind::Appended));
    assert_eq!(String::from_utf8(p.bytes).expect("UTF-8"), format!("{src}\nPremier paragraphe.\n"));
}

#[test]
fn an_empty_file_gets_text_with_a_final_newline() {
    let doc = open_str("");
    let mut new = doc.script().clone();
    new.paras[0].text = "Hello.".into();
    assert_eq!(patched(doc.save(&new)).bytes, b"Hello.\n");
}

#[test]
fn an_empty_paragraph_is_neither_written_nor_a_reason_to_rewrite() {
    let doc = open_str(BASIC);
    let mut with_blank = doc.script().clone();
    with_blank.paras.insert(2, Para::new(Element::Action, ""));
    assert_eq!(doc.save(&with_blank), SaveOutcome::Unchanged);
    let mut and_edit = edited(&with_blank, 1);
    and_edit.paras[4].text.push('!');
    let out = String::from_utf8(patched(doc.save(&and_edit)).bytes).expect("UTF-8");
    assert!(out.contains("One. edited") && out.contains("Hello there.!"), "{out:?}");
}

#[test]
fn a_forced_empty_paragraph_in_the_source_does_not_spread_a_rewrite() {
    let src = "INT. A - DAY\n\nOne.\n\n!\n\nTwo.\n\nThree.\n";
    let doc = open_str(src);
    assert_eq!(doc.alignment(), Ok(()));
    let p = patched(doc.save(&edited(doc.script(), doc.script().paras.len() - 1)));
    assert_eq!(String::from_utf8(p.bytes).expect("UTF-8"), "INT. A - DAY\n\nOne.\n\n!\n\nTwo.\n\nThree. edited\n");
}

#[test]
fn bookmarks_and_the_board_block_follow_an_edit_of_a_bookmarked_paragraph() {
    let src = "INT. A - DAY\n\nOne.\n\nTwo.\n\n/* ScriptCraft board: {\"anchors\":[{\"para\":2,\"text\":\"Two.\",\"bookmark\":\"Fog\"}]} */\n";
    let doc = open_str(src);
    assert_eq!(doc.script().paras[2].bookmark.as_deref(), Some("Fog"));
    let new = edited(doc.script(), 2);
    let out = String::from_utf8(patched(doc.save(&new)).bytes).expect("UTF-8");
    let again = open_str(&out);
    assert_eq!(again.script().paras[2].bookmark.as_deref(), Some("Fog"), "{out:?}");
    assert!(expressible_eq(again.script(), &new));
    assert_eq!(out.matches("ScriptCraft board").count(), 1);
    assert!(out.starts_with("INT. A - DAY\n\nOne.\n\nTwo. edited\n"));
}

#[test]
fn a_new_bookmark_creates_the_board_block_at_the_end_and_removing_it_drops_the_block() {
    let doc = open_str(BASIC);
    let mut new = doc.script().clone();
    new.paras[1].bookmark = Some("Fog".into());
    let out = String::from_utf8(patched(doc.save(&new)).bytes).expect("UTF-8");
    assert!(out.starts_with(BASIC) && out.contains("\n/* ScriptCraft board:"), "{out:?}");
    assert!(!out.contains("One.\n\n/* ScriptCraft"), "the block must not land inside a paragraph block");
    let with = open_str(&out);
    assert_eq!(with.script().paras[1].bookmark.as_deref(), Some("Fog"));

    let mut cleared = with.script().clone();
    cleared.paras[1].bookmark = None;
    let back = String::from_utf8(patched(with.save(&cleared)).bytes).expect("UTF-8");
    assert!(!back.contains("ScriptCraft board"), "{back:?}");
    assert_eq!(back.trim_end(), BASIC.trim_end());
}

#[test]
fn deleting_across_units_keeps_the_free_blocks_between_them() {
    let src = "INT. A - DAY\n\nOne.\n\n/* keep me */\n\n===\n\nTwo.\n\nThree.\n";
    let doc = open_str(src);
    let mut new = doc.script().clone();
    new.paras.drain(1..3);
    let p = patched(doc.save(&new));
    let out = String::from_utf8(p.bytes).expect("UTF-8");
    assert_eq!(out, "INT. A - DAY\n\n/* keep me */\n\n===\n\nThree.\n");
    assert!(p.normalizations.iter().any(|n| n.kind == NormalizationKind::BoneyardsHoisted && n.count == 2));
}

#[test]
fn a_page_break_inside_a_rewritten_block_is_reported_as_dropped() {
    let doc = open_str("INT. A - DAY\n\nBefore\n===\nafter.\n\nLast.\n");
    let p = patched(doc.save(&edited(doc.script(), 1)));
    assert!(p.normalizations.iter().any(|n| n.kind == NormalizationKind::PageBreaksDropped && n.count == 1), "{:?}", p.normalizations);
}

#[test]
fn an_edit_that_changes_nothing_in_the_script_but_a_bookmark_rewrites_only_the_board_block() {
    let src = format!("{BASIC}\n/* ScriptCraft board: {{\"anchors\":[{{\"para\":1,\"text\":\"One.\",\"bookmark\":\"A\"}}]}} */\n");
    let doc = open_str(&src);
    let mut new = doc.script().clone();
    new.paras[1].bookmark = Some("B".into());
    let p = patched(doc.save(&new));
    assert_eq!(p.blocks.iter().map(|b| b.kind).collect::<Vec<_>>(), vec![RewriteKind::BoardBlock]);
    assert!(p.bytes.starts_with(BASIC.as_bytes()));
    assert!(String::from_utf8_lossy(&p.bytes).contains("\"bookmark\":\"B\""));
}

#[test]
fn nested_boneyard_in_a_note_survives_edit_of_its_paragraph_and_of_a_neighbour() {
    let src = "INT. A - DAY\n\nHello [[note /* hidden draft */ text]] world.\n\nNeighbour.\n";
    for text in [src.to_string(), crlf(src)] {
        let doc = open_str(&text);
        let own = String::from_utf8(patched(doc.save(&edited(doc.script(), 1))).bytes).expect("UTF-8");
        assert_eq!(own.matches("/* hidden draft */").count(), 1, "the nested comment was lost or duplicated: {own:?}");
        assert!(own.contains("Hello world. edited") || own.contains("Hello  world. edited"), "{own:?}");

        let other = patched(doc.save(&edited(doc.script(), 2)));
        let out = String::from_utf8(other.bytes).expect("UTF-8");
        let eol = if text.contains('\r') { "\r\n" } else { "\n" };
        assert!(out.starts_with(&format!("INT. A - DAY{eol}{eol}Hello [[note /* hidden draft */ text]] world.{eol}{eol}")), "{out:?}");
    }
}

#[test]
fn two_and_three_distant_edits_keep_every_untouched_block_byte_identical() {
    let keep1 = "Keep one  \nkeep two\n";
    let keep2 = "Keep three\t\n\n";
    let src = format!("INT. A - DAY\n\nOne.\n\n{keep1}\nTwo.\n\n{keep2}\nThree.\n");
    for text in [src.clone(), crlf(&src), bom(&crlf(&src))] {
        let doc = open_str(&text);
        let crlf_file = text.contains('\r');
        let conv = |s: &str| if crlf_file { crlf(s) } else { s.to_string() };
        for at in [vec![1, 3], vec![1, 5], vec![1, 3, 5], vec![0, 5]] {
            let new = edited_many(doc.script(), &at);
            let p = patched(doc.save(&new));
            let out = String::from_utf8(p.bytes.clone()).expect("UTF-8");
            for keep in [conv(keep1), conv(keep2)] {
                assert!(out.contains(&keep), "{at:?}: an untouched block lost its spacing or line break: {out:?}");
            }
            let bom_len = if doc.has_bom() { 3 } else { 0 };
            outside_identical(text.as_bytes(), bom_len, &p.bytes, &p.blocks).unwrap_or_else(|e| panic!("{at:?}: {e}"));
            assert!(expressible_eq(open(&p.bytes).script(), &new), "{at:?}");
        }
    }
}

#[test]
fn the_board_block_reports_where_it_was_rewritten() {
    let doc = open_str(BASIC);
    let mut new = doc.script().clone();
    new.paras[1].bookmark = Some("Fog".into());
    let p = patched(doc.save(&new));
    assert_eq!(
        p.blocks.iter().map(|b| (b.kind, b.text_range.clone())).collect::<Vec<_>>(),
        vec![(RewriteKind::BoardBlock, BASIC.len()..BASIC.len())]
    );

    let with = open_str(&String::from_utf8(p.bytes).expect("UTF-8"));
    let board_at = with.text().find("/* ScriptCraft board").expect("board");
    let mut changed = with.script().clone();
    changed.paras[1].bookmark = Some("Other".into());
    let q = patched(with.save(&changed));
    assert_eq!(q.blocks.len(), 1);
    assert!(q.blocks[0].text_range.start == board_at && q.blocks[0].text_range.end > board_at, "{:?}", q.blocks);
}

#[test]
fn deleting_the_last_paragraph_of_a_file_without_final_newline_reports_the_trimmed_terminator() {
    let src = "One.\n\nTwo.";
    let doc = open_str(src);
    let mut new = doc.script().clone();
    new.paras.pop();
    let p = patched(doc.save(&new));
    assert_eq!(p.bytes, b"One.");
    let covered = p.blocks.iter().any(|b| b.text_range.start <= 4 && b.text_range.end >= src.len());
    assert!(covered, "{:?}", p.blocks);
}
