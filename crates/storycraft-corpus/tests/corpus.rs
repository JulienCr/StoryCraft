//! Golden tests over the corpus. Regenerate with `UPDATE_GOLDEN=1 cargo test -p storycraft-corpus`.

use scriptcraft_doc::Script;
use scriptcraft_fountain::{parse, write};
use storycraft_corpus::golden::{check, line_diff};
use storycraft_corpus::{FDX_FIXTURES, FOUNTAIN_FIXTURES, long_doc, snapshot, with_bom, with_crlf};

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

#[test]
fn fixtures_are_lf_and_bom_free() {
    for (name, src) in FOUNTAIN_FIXTURES.iter().chain(FDX_FIXTURES) {
        assert!(!src.contains('\r'), "{name}: fixture must be LF-only (CRLF variants are built in code)");
        assert!(!src.starts_with('\u{feff}'), "{name}: fixture must not start with a BOM");
    }
}

#[test]
fn semantic_snapshots() {
    for (name, src) in FOUNTAIN_FIXTURES {
        check(&format!("semantic/{name}.txt"), &snapshot::semantic(&parse(src)));
    }
    for (name, src) in FDX_FIXTURES {
        let script = scriptcraft_fdx::parse(src).expect("fixture FDX parses");
        check(&format!("semantic/{name}.fdx.txt"), &snapshot::semantic(&script));
    }
}

/// Known losses: the line diff between a Fountain source and `write(parse(source))`.
#[test]
fn source_fidelity_known_losses() {
    for (name, src) in FOUNTAIN_FIXTURES {
        let out = write(&parse(src));
        let diff = line_diff(src, &out);
        let report = format!(
            "byte_identical: {}\nsource_lines: {}\nwritten_lines: {}\n--- diff (-source +written)\n{diff}",
            diff.is_empty(),
            src.lines().count(),
            out.lines().count()
        );
        check(&format!("fidelity/{name}.losses.txt"), &report);
    }
}

/// Content that disappears entirely: every sentinel word of the source must survive a write.
#[test]
fn fountain_write_keeps_notes() {
    let out = write(&parse(FOUNTAIN_FIXTURES.iter().find(|(n, _)| *n == "boneyard-notes").map(|(_, s)| *s).unwrap_or("")));
    assert!(out.contains("vérifier le prénom"), "inline note must survive a write");
    assert!(out.contains("Note sur sa propre ligne"), "own-line note must survive a write");
}

#[test]
fn crlf_and_bom_variants() {
    let mut report = String::new();
    for (name, src) in FOUNTAIN_FIXTURES {
        let base = parse(src);
        for (label, variant) in [
            ("crlf", with_crlf(src)),
            ("bom", with_bom(src)),
            ("crlf+bom", with_bom(&with_crlf(src))),
            ("no-final-newline", src.trim_end_matches('\n').to_string()),
        ] {
            let s = parse(&variant);
            let sem = line_diff(&snapshot::semantic(&base), &snapshot::semantic(&s));
            let out = line_diff(&write(&base), &write(&s));
            report.push_str(&format!("== {name} {label}: semantic_same={} written_same={}\n", sem.is_empty(), out.is_empty()));
            for (tag, d) in [("semantic", sem), ("written", out)] {
                if !d.is_empty() {
                    report.push_str(&format!("   {tag} diff lines: {}\n", d.lines().count()));
                }
                for l in d.lines().take(4) {
                    report.push_str(&format!("   {tag} {l}\n"));
                }
            }
        }
    }
    check("fidelity/variants.txt", &report);
}

#[test]
fn write_is_idempotent_or_characterized() {
    let mut report = String::new();
    for (name, src) in FOUNTAIN_FIXTURES {
        let once = write(&parse(src));
        let twice = write(&parse(&once));
        let d = line_diff(&once, &twice);
        report.push_str(&format!("== {name}: idempotent={}\n{d}", d.is_empty()));
    }
    check("fidelity/idempotence.txt", &report);
}

#[test]
fn layout_page_counts() {
    let mut report = String::new();
    for (name, src) in FOUNTAIN_FIXTURES {
        let script = parse(src);
        let l = scriptcraft_layout::layout(&script);
        report.push_str(&format!("{name}: pages={} script_pages={} paras={}\n", l.pages.len(), l.script_pages(), script.paras.len()));
    }
    let long = parse(&long_doc::fountain(LONG_SCENES));
    let l = scriptcraft_layout::layout(&long);
    report.push_str(&format!(
        "long-document({LONG_SCENES} scenes): pages={} script_pages={} paras={}\n",
        l.pages.len(),
        l.script_pages(),
        long.paras.len()
    ));
    let marks: Vec<String> = (0..long.paras.len()).step_by(250).map(|i| format!("{i}->{}", l.para_page[i])).collect();
    report.push_str(&format!("long-document para->page: {}\n", marks.join(" ")));
    check("layout/page-counts.txt", &report);
    assert!(l.script_pages() >= 120, "the long document must reach 120 pages, got {}", l.script_pages());
}

const LONG_SCENES: usize = 220;

#[test]
fn fdx_roundtrip_fidelity() {
    let mut report = String::new();
    for (name, src) in FOUNTAIN_FIXTURES {
        let original = parse(src);
        let fdx = scriptcraft_fdx::write(&original);
        let back = match scriptcraft_fdx::parse(&fdx) {
            Ok(s) => s,
            Err(e) => {
                report.push_str(&format!("== {name}: FDX re-parse failed: {e}\n"));
                continue;
            }
        };
        let d = line_diff(&snapshot::semantic(&original), &snapshot::semantic(&back));
        report.push_str(&format!("== {name}: semantic_equal={}\n{d}", d.is_empty()));
    }
    check("fdx/roundtrip.txt", &report);
}

#[test]
fn fdx_fixture_matches_its_fountain_source() {
    let (_, fdx) = FDX_FIXTURES[0];
    let fountain = FOUNTAIN_FIXTURES.iter().find(|(n, _)| *n == "film-en").map(|(_, s)| *s).unwrap_or("");
    assert_eq!(lf(&scriptcraft_fdx::write(&parse(fountain))), fdx, "film-en.fdx is stale: run the make_fdx_fixture example");
    let from_fdx = scriptcraft_fdx::parse(fdx).expect("parse");
    assert_eq!(snapshot::semantic(&from_fdx), snapshot::semantic(&parse(fountain)));
}

#[test]
fn long_document_sanity_ceiling() {
    let t = std::time::Instant::now();
    let script = parse(&long_doc::fountain(LONG_SCENES));
    let _ = scriptcraft_layout::layout(&script);
    let _ = write(&script);
    assert!(t.elapsed().as_secs() < 60, "parse + layout + write took {:?}", t.elapsed());
}

/// Unterminated `/*` and `[[` swallow the rest of the text; the golden pins how far.
#[test]
fn unterminated_constructs_are_characterized() {
    let cases = [
        ("unclosed-boneyard", "INT. A - DAY\n\nAvant.\n\n/* jamais fermé\n\nINT. B - NIGHT\n\nAprès.\n"),
        ("unclosed-note", "INT. A - DAY\n\nAvant [[jamais fermée\n\nINT. B - NIGHT\n\nAprès.\n"),
    ];
    let mut report = String::new();
    for (name, src) in cases {
        let script = parse(src);
        report.push_str(&format!("== {name}\n{}--- written\n{}", snapshot::semantic(&script), write(&script)));
    }
    check("fidelity/unterminated.txt", &report);
}

#[test]
fn pdf_export_smoke() {
    let mut scripts: Vec<(String, Script)> = FOUNTAIN_FIXTURES.iter().map(|(n, s)| (n.to_string(), parse(s))).collect();
    scripts.push(("long".into(), parse(&long_doc::fountain(LONG_SCENES))));
    for (name, script) in scripts {
        let pdf = scriptcraft_pdf::export(&script).unwrap_or_else(|e| panic!("{name}: PDF export failed: {e}"));
        assert!(pdf.starts_with(b"%PDF"), "{name}: not a PDF");
        assert!(pdf.len() > 1500, "{name}: PDF suspiciously small ({} bytes)", pdf.len());
    }
}

/// FNV-1a, 64 bits: a digest that stays the same across Rust versions.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// Film and TV documents (no theatre profile) must lay out and print exactly as before the
/// theatre profile existed: every line's position, text and style, and the PDF bytes.
#[test]
fn film_layout_and_pdf_stay_byte_identical() {
    let mut scripts: Vec<(String, Script)> = FOUNTAIN_FIXTURES.iter().map(|(n, s)| (n.to_string(), parse(s))).collect();
    for (name, src) in FDX_FIXTURES {
        scripts.push((format!("{name}.fdx"), scriptcraft_fdx::parse(src).expect("fixture FDX parses")));
    }
    scripts.push(("long".into(), parse(&long_doc::fountain(LONG_SCENES))));
    let mut a4 = parse(FOUNTAIN_FIXTURES[0].1);
    a4.settings.page.paper = scriptcraft_doc::Paper::A4;
    scripts.push(("film-en-a4".into(), a4));
    let mut report = String::new();
    for (name, script) in scripts {
        let json = |mode| serde_json::to_string(&scriptcraft_layout::layout_with(&script, mode)).expect("layout serialises");
        let pdf = scriptcraft_pdf::export(&script).expect("PDF export");
        report.push_str(&format!(
            "{name}: pages={:016x} speed={:016x} pdf={:016x} pdf_bytes={}\n",
            fnv(json(scriptcraft_layout::Mode::Pages).as_bytes()),
            fnv(json(scriptcraft_layout::Mode::Speed).as_bytes()),
            fnv(&pdf),
            pdf.len()
        ));
    }
    check("layout/film-stability.txt", &report);
}
