//! Encodings, BOM and line-terminator detection (ADR-002 section 7.5).

mod common;

use common::*;
use storycraft_fountain_src::{Encoding, EolStyle, OpenError, SaveOutcome, SourceDoc};

#[test]
fn invalid_utf8_is_never_reinterpreted_silently() {
    // A valid UTF-8 `é` followed by a lone Latin-1 `é`: the engine used to read all of it as Latin-1.
    let bytes = b"INT. A - DAY\n\nOk \xC3\xA9 and bad \xE9.\n";
    let err = SourceDoc::open(bytes).err().expect("must refuse");
    let OpenError::InvalidUtf8 { valid_up_to, line, byte, utf16_bom } = err.clone();
    assert_eq!((valid_up_to, line, byte, utf16_bom), (bytes.iter().position(|&b| b == 0xE9).expect("byte"), 3, 0xE9, false));
    assert!(err.to_string().contains("choose an encoding"), "{err}");

    let with_bom = [&[0xEF, 0xBB, 0xBF][..], bytes].concat();
    let OpenError::InvalidUtf8 { valid_up_to, .. } = SourceDoc::open(&with_bom).err().expect("must refuse");
    assert_eq!(valid_up_to, with_bom.iter().position(|&b| b == 0xE9).expect("byte"), "offsets are in the original bytes");

    let utf16 = b"\xFF\xFEI\x00N\x00T\x00";
    let OpenError::InvalidUtf8 { utf16_bom, .. } = SourceDoc::open(utf16).err().expect("must refuse");
    assert!(utf16_bom, "a UTF-16 file must be recognisable from the error");
}

#[test]
fn a_chosen_legacy_encoding_keeps_untouched_bytes_and_asks_before_converting() {
    let bytes = b"INT. A - DAY\n\nCaf\xE9 au lait.\n\nSecond \xE9t\xE9.\n";
    let doc = SourceDoc::open_with_encoding(bytes, Encoding::Latin1).expect("Latin-1 always decodes");
    assert_eq!(doc.script().paras[1].text, "Café au lait.");
    assert_eq!(doc.save(doc.script()), SaveOutcome::Unchanged);

    let p = patched(doc.save(&edited(doc.script(), 2)));
    assert_eq!(p.bytes, b"INT. A - DAY\n\nCaf\xE9 au lait.\n\nSecond \xE9t\xE9. edited\n", "the encoding and the untouched block are kept");

    let mut new = doc.script().clone();
    new.paras[1].text = "Un œuf.".into();
    match doc.save(&new) {
        SaveOutcome::NeedsEncodingChoice { unrepresentable } => assert_eq!(unrepresentable, vec!['\u{153}']),
        other => panic!("{}", describe(&other)),
    }
    let utf8 = patched(doc.save_as(&new, Encoding::Utf8));
    assert_eq!(utf8.bytes, "INT. A - DAY\n\nUn œuf.\n\nSecond été.\n".as_bytes(), "converted on the author's explicit choice");

    let unchanged_conversion = patched(doc.save_as(doc.script(), Encoding::Utf8));
    assert_eq!(unchanged_conversion.bytes, "INT. A - DAY\n\nCafé au lait.\n\nSecond été.\n".as_bytes());
}

#[test]
fn windows_1252_round_trips_its_extra_characters() {
    let bytes = b"INT. A - DAY\n\nIt\x92s \x80 5\x85\n\nEnd.\n";
    let doc = SourceDoc::open_with_encoding(bytes, Encoding::Windows1252).expect("decodes");
    assert_eq!(doc.script().paras[1].text, "It\u{2019}s \u{20AC} 5\u{2026}");
    let p = patched(doc.save(&edited(doc.script(), 2)));
    assert_eq!(p.bytes, b"INT. A - DAY\n\nIt\x92s \x80 5\x85\n\nEnd. edited\n");
    let mut new = doc.script().clone();
    new.paras[1].text = "\u{201C}Quoted\u{201D}".into();
    assert_eq!(patched(doc.save(&new)).bytes, b"INT. A - DAY\n\n\x93Quoted\x94\n\nEnd.\n");
}

#[test]
fn a_utf8_bom_is_detected_and_not_part_of_the_text() {
    let doc = open_str(&bom("INT. A - DAY\n\nOne.\n"));
    assert!(doc.has_bom());
    assert!(!doc.text().starts_with('\u{feff}'));
    assert_eq!(doc.script().paras[0].element, scriptcraft_doc::Element::SceneHeading, "the heading is not turned into an action by the BOM");
    assert!(!open_str("INT. A - DAY\n").has_bom());
}

#[test]
fn line_terminator_style_is_detected() {
    let style = |s: &str| open_str(s).eol_style();
    assert_eq!(style("A\n\nB\n"), EolStyle::Lf);
    assert_eq!(style("A\r\n\r\nB\r\n"), EolStyle::CrLf);
    assert_eq!(style("A\r\rB\r"), EolStyle::Cr);
    assert_eq!(style("A\r\n\nB\n"), EolStyle::Mixed);
    assert_eq!(style("A"), EolStyle::None);
    assert!(open_str("A\n").has_final_newline() && !open_str("A").has_final_newline());
}

#[test]
fn a_legacy_encoded_file_falls_back_in_its_own_encoding_and_keeps_the_pristine_bytes() {
    let bytes = b"Title: Caf\xE9\n\nINT. A - DAY\n\nOne.\n";
    let doc = SourceDoc::open_with_encoding(bytes, Encoding::Latin1).expect("Latin-1 always decodes");
    let mut new = doc.script().clone();
    new.title.title = "Caf\u{e9} 2".into();
    match doc.save(&new) {
        SaveOutcome::Fallback { bytes: out, reason, .. } => {
            assert_eq!(reason, storycraft_fountain_src::FallbackReason::TitlePageEdited);
            assert!(out.starts_with(b"Title: Caf\xE9 2\n"), "{out:?}");
            assert!(std::str::from_utf8(&out).is_err(), "still Latin-1, not silently converted");
        }
        other => panic!("{}", describe(&other)),
    }
    assert_eq!(doc.original_bytes(), bytes);
}
