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
