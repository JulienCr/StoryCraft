//! Conversion reports over the corpus: every export of every fixture says what it loses (SC-017a).
//! Regenerate the goldens with `UPDATE_GOLDEN=1 cargo test -p storycraft-corpus --test conversion`.

use scriptcraft_doc::{Element, Para, Script};
use scriptcraft_engine::{Session, b64};
use serde_json::{Value, json};
use storycraft_corpus::golden::check;
use storycraft_corpus::{FOUNTAIN_FIXTURES, long_doc};

const FORMATS: [&str; 3] = ["fountain", "fdx", "pdf"];

fn loaded(src: &str) -> Session {
    let mut s = Session::new(Script::new());
    s.run("file.load", &json!({"name": "fixture.fountain", "text": src})).unwrap();
    s
}

fn export(s: &mut Session, format: &str, dry: bool) -> Value {
    s.run("document.export", &json!({"format": format, "dryRun": dry})).unwrap()
}

fn items(report: &Value) -> &Vec<Value> {
    report["items"].as_array().unwrap()
}

fn count(report: &Value, kind: &str) -> usize {
    items(report).iter().find(|i| i["kind"] == kind).map_or(0, |i| i["count"].as_u64().unwrap() as usize)
}

/// One line per item and per layer, the way a terminal shows them.
fn lines(report: &Value) -> String {
    let mut out = String::new();
    for i in items(report) {
        let detail = i["detail"].as_array().map(|d| d.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        let recoverable = i["recoverable"].as_str().map(|r| format!(" [{r}]")).unwrap_or_default();
        out.push_str(&format!(
            "{}: {}{recoverable}{}\n",
            i["severity"].as_str().unwrap(),
            i["text"].as_str().unwrap(),
            if detail.is_empty() { String::new() } else { format!(" ({detail})") }
        ));
    }
    for l in report["notIncluded"].as_array().unwrap() {
        out.push_str(&format!("not included: {} {}\n", l["count"], l["kind"].as_str().unwrap()));
    }
    out
}

/// Closed `/* */` regions of `src` and whether one is left open, found by a plain scan (no parser).
fn boneyards(src: &str) -> (usize, usize) {
    let (mut closed, mut open, mut at) = (0, 0, 0);
    while let Some(i) = src[at..].find("/*") {
        match src[at + i + 2..].find("*/") {
            Some(j) => {
                closed += 1;
                at += i + 2 + j + 2;
            }
            None => {
                open += 1;
                break;
            }
        }
    }
    (closed, open)
}

/// The source with its closed boneyards cut out and what follows an unclosed one dropped.
fn without_boneyards(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        match rest[i + 2..].find("*/") {
            Some(j) => rest = &rest[i + 2 + j + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn page_breaks(src: &str) -> usize {
    without_boneyards(src).lines().filter(|l| l.trim().len() >= 3 && l.trim().bytes().all(|b| b == b'=')).count()
}

fn text_notes(src: &str) -> usize {
    without_boneyards(src).matches("[[").count()
}

/// Notes with text on their own line before or after them: a rewrite moves those before their paragraph.
fn inline_notes(src: &str) -> usize {
    let flat = without_boneyards(src);
    flat.lines().map(|l| l.matches("[[").count() * usize::from(!(l.trim_start().starts_with("[[") && l.trim_end().ends_with("]]")))).sum()
}

#[test]
fn export_report_counts_equal_an_independent_recount() {
    for (name, src) in FOUNTAIN_FIXTURES {
        let (closed, open) = boneyards(src);
        let mut s = loaded(src);
        for format in FORMATS {
            let report = export(&mut s, format, true)["report"].clone();
            assert_eq!(count(&report, "boneyardsDropped"), closed, "{name} {format}: boneyards");
            assert_eq!(count(&report, "unclosedRegionsDropped"), open, "{name} {format}: unclosed regions");
            assert_eq!(count(&report, "pageBreaksDropped"), page_breaks(src), "{name} {format}: page breaks");
            let notes = match format {
                "pdf" => count(&report, "textNotesNotPrinted"),
                _ => count(&report, "textNotesCarried"),
            };
            assert_eq!(notes, text_notes(src), "{name} {format}: text notes");
            if format == "fountain" {
                assert_eq!(count(&report, "notesMoved"), inline_notes(src), "{name}: notes moved");
            }
        }
    }
}

#[test]
fn every_export_of_every_fixture_reads_the_same_in_a_golden() {
    for format in FORMATS {
        let mut golden = String::new();
        for (name, src) in FOUNTAIN_FIXTURES {
            let report = export(&mut loaded(src), format, true)["report"].clone();
            golden.push_str(&format!("== {name} (lost {})\n{}", report["lost"], lines(&report)));
        }
        check(&format!("conversion/{format}.txt"), &golden);
    }
}

#[test]
fn a_dry_run_reports_what_the_export_then_writes() {
    for (name, src) in FOUNTAIN_FIXTURES {
        let mut s = loaded(src);
        for format in FORMATS {
            let dry = export(&mut s, format, true);
            let real = export(&mut s, format, false);
            assert_eq!(dry["report"], real["report"], "{name} {format}");
            assert_eq!(dry["bytes"], real["bytes"], "{name} {format}");
            assert!(dry.get("data").is_none() && real.get("data").is_some());
        }
    }
}

/// The page boxes of a PDF, in points, in the order the file lists them.
fn media_boxes(pdf: &[u8]) -> Vec<[f32; 4]> {
    let text = String::from_utf8_lossy(pdf);
    text.match_indices("/MediaBox").filter_map(|(at, _)| parse_box(&text[at + "/MediaBox".len()..])).collect()
}

fn parse_box(rest: &str) -> Option<[f32; 4]> {
    let inner = rest.trim_start().strip_prefix('[')?.split(']').next()?;
    let n: Vec<f32> = inner.split_whitespace().filter_map(|t| t.parse().ok()).collect();
    <[f32; 4]>::try_from(n).ok()
}

fn pdf_of(s: &mut Session) -> (Vec<u8>, Value) {
    let r = export(s, "pdf", false);
    (b64::decode(r["data"].as_str().unwrap()).unwrap(), r["report"].clone())
}

fn fixture(name: &str) -> &'static str {
    FOUNTAIN_FIXTURES.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).unwrap()
}

#[test]
fn theatre_pdf_boxes_are_a4_and_film_boxes_are_letter() {
    let mut play = loaded(fixture("theatre-fr"));
    play.run("template.apply", &json!({"template": "theatre-fr"})).unwrap();
    let (bytes, report) = pdf_of(&mut play);
    let boxes = media_boxes(&bytes);
    let pages = count(&report, "pages");
    assert!(pages > 1 && count(&report, "castPages") > 0, "a play prints its cast page: {pages} pages");
    assert_eq!(boxes.len(), pages, "one box per printed page: laid-out pages plus cast pages");
    assert!(boxes.iter().all(|b| (b[2] - 595.276).abs() < 0.01 && (b[3] - 841.89).abs() < 0.01), "{boxes:?}");
    assert_eq!(items(&report).iter().find(|i| i["kind"] == "pages").unwrap()["detail"], json!(["A4"]));
    for style in ["inline", "stacked"] {
        play.run("theatre.setStyle", &json!({"style": style})).unwrap();
        let boxes = media_boxes(&pdf_of(&mut play).0);
        assert!(boxes.iter().all(|b| (b[2] - 595.276).abs() < 0.01), "{style}");
    }

    for name in ["film-en", "film-fr", "unicode"] {
        let (bytes, report) = pdf_of(&mut loaded(fixture(name)));
        let boxes = media_boxes(&bytes);
        assert_eq!(boxes.len(), count(&report, "pages"), "{name}");
        assert!(boxes.iter().all(|b| *b == [0.0, 0.0, 612.0, 792.0]), "{name}: {boxes:?}");
        assert_eq!(items(&report).iter().find(|i| i["kind"] == "pages").unwrap()["detail"], json!(["US Letter"]), "{name}");
    }
}

#[test]
fn pdf_reports_glyphs_the_font_lacks() {
    let mut all = String::new();
    for (name, src) in FOUNTAIN_FIXTURES {
        let report = export(&mut loaded(src), "pdf", true)["report"].clone();
        if let Some(missing) = items(&report).iter().find(|i| i["kind"] == "glyphsMissing") {
            all.push_str(&format!("{name}: {} {}\n", missing["count"], missing["detail"]));
        }
    }
    assert_eq!(all, "unicode: 2 [\"U+1F1EB x1\",\"U+1F1F7 x1\"]\n", "only the flag of unicode.fountain has no glyph in any embedded font");
}

/// A speech long enough to cross a page: an action block, then one cue with a long speech.
fn crossing_speech() -> Script {
    let mut paras = vec![Para::new(Element::SceneHeading, "INT. PHARE - NUIT")];
    paras.extend((0..22).map(|i| Para::new(Element::Action, format!("Le vent siffle autour de la lanterne, ligne {i}."))));
    paras.push(Para::new(Element::Character, "NELL"));
    let speech: Vec<String> = (0..160).map(|i| format!("mot{i}")).collect();
    paras.push(Para::new(Element::Dialogue, speech.join(" ")));
    paras.push(Para::new(Element::Action, "Elle se tait."));
    Script::from_paras(paras).unwrap()
}

#[test]
fn a_speech_that_crosses_a_page_prints_more_and_contd_in_the_pdf() {
    let script = crossing_speech();
    let layout = scriptcraft_layout::layout(&script);
    let pages: Vec<usize> = (0..layout.pages.len()).collect();
    let printed = scriptcraft_pdf::printed_lines(&layout, &pages, &scriptcraft_pdf::Extras::default());
    let more: Vec<usize> = printed.iter().enumerate().filter(|(_, p)| p.iter().any(|l| l == "(MORE)")).map(|(i, _)| i).collect();
    let contd: Vec<usize> = printed.iter().enumerate().filter(|(_, p)| p.iter().any(|l| l == "NELL (CONT'D)")).map(|(i, _)| i).collect();
    assert!(!more.is_empty() && more.len() == contd.len(), "(MORE) on {more:?}, (CONT'D) on {contd:?}");
    assert!(more.iter().zip(&contd).all(|(m, c)| c == &(m + 1)), "each (MORE) is followed by the cue with (CONT'D) on the next page");

    let mut s = Session::new(script.clone());
    let (bytes, _) = pdf_of(&mut s);
    let (back, _) = scriptcraft_engine::io::parse_noted(&bytes, scriptcraft_engine::io::Format::Pdf).unwrap();
    let cues = back.paras.iter().filter(|p| p.element == Element::Character).count();
    assert_eq!(cues, 1, "read back from the PDF text, the speech is one block again: (MORE) and (CONT'D) are in the file");
}

#[test]
fn a_report_on_the_long_document_stays_cheap() {
    let mut s = loaded(&long_doc::fountain(220));
    for format in FORMATS {
        let t = std::time::Instant::now();
        let r = export(&mut s, format, true);
        let total = t.elapsed();
        assert!(r["report"]["items"].is_array());
        assert!(total.as_secs() < 5, "{format}: {total:?} for the whole dry run");
    }
}
