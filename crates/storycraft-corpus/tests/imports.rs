//! Imports over the corpus (SC-017b): theatre PDFs read back, foreign files report what they lose.

use scriptcraft_doc::{Element, Script, Settings, TheatreStyle};
use scriptcraft_engine::io::{self, Format};
use storycraft_corpus::FOUNTAIN_FIXTURES;

const THEATRE: [&str; 3] = ["theatre-fr", "poc-theatre-fr", "verse-fr"];

fn body(s: &Script) -> Vec<(Element, String)> {
    s.paras.iter().filter(|p| !p.text.trim().is_empty()).map(|p| (p.element, p.text.clone())).collect()
}

/// Paragraphs of `a` found in order in `b` (longest common subsequence), by element and text or by text alone.
fn matched(a: &[(Element, String)], b: &[(Element, String)], text_only: bool) -> usize {
    let eq = |x: &(Element, String), y: &(Element, String)| if text_only { x.1 == y.1 } else { x == y };
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if eq(&a[i], &b[j]) { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    dp[0][0]
}

#[test]
fn every_theatre_style_round_trips_through_pdf() {
    for (name, src) in FOUNTAIN_FIXTURES.iter().filter(|(n, _)| THEATRE.contains(n)) {
        for style in TheatreStyle::ALL {
            let mut s = scriptcraft_fountain::parse(src);
            s.settings = Settings::for_theatre(style);
            let pdf = scriptcraft_pdf::export(&s).unwrap();
            let back = io::parse(&pdf, Format::Pdf).unwrap();
            let (a, b) = (body(&s), body(&back));
            let (elements, text) = (matched(&a, &b, false), matched(&a, &b, true));
            assert!(elements * 100 >= a.len() * 95, "{name} {style:?}: elements {elements}/{}", a.len());
            assert_eq!(text, a.len(), "{name} {style:?}: text in order");
        }
    }
}

/// What a read of `xml` reports, one line per item, the way a terminal shows them.
fn report_lines(xml: &str) -> String {
    let mut s = scriptcraft_engine::Session::new(Script::new());
    let v = s.run("file.load", &serde_json::json!({"name": "hostile-fd.fdx", "text": xml})).unwrap();
    let mut out = String::new();
    for i in v["report"]["items"].as_array().unwrap() {
        let detail = i["detail"].as_array().map(|d| d.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("; ")).unwrap_or_default();
        out.push_str(&format!(
            "{}: {}{}\n",
            i["severity"].as_str().unwrap(),
            i["text"].as_str().unwrap(),
            if detail.is_empty() { String::new() } else { format!(" ({detail})") }
        ));
    }
    out
}

#[test]
fn a_foreign_final_draft_file_reports_what_it_could_not_keep() {
    storycraft_corpus::golden::check("imports/hostile-fd.txt", &report_lines(storycraft_corpus::HOSTILE_FDX));
}

#[test]
fn every_fdx_scriptcraft_writes_reads_back_with_nothing_to_report() {
    for (name, src) in FOUNTAIN_FIXTURES {
        let film = scriptcraft_fountain::parse(src);
        let mut variants = vec![("film".to_string(), film.clone())];
        for style in TheatreStyle::ALL {
            let mut s = film.clone();
            s.settings = Settings::for_theatre(style);
            variants.push((format!("{style:?}"), s));
        }
        for (variant, s) in variants {
            let xml = scriptcraft_fdx::write(&s);
            let (_, report) = scriptcraft_fdx::parse_noted(&xml).unwrap();
            assert!(report.is_clean() && report.skipped.is_empty() && report.settings.is_empty(), "{name} {variant}: {report:?}");
        }
    }
}
