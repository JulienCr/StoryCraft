//! Import round trips: a script exported by ScriptCraft (PDF) comes back with the same elements
//! and text; `.docx` / `.celtx` / `.pdf` open through the file commands.

use scriptcraft_doc::{Element, Script, Span, Style};
use serde_json::json;

use crate::Session;
use crate::io::{self, Format};

fn body(s: &Script) -> Vec<(Element, String)> {
    s.paras.iter().filter(|p| !p.text.trim().is_empty()).map(|p| (p.element, p.text.clone())).collect()
}

/// Paragraphs of `a` matched in order in `b` (longest common subsequence), as a share of `a`.
fn accuracy(a: &[(Element, String)], b: &[(Element, String)]) -> f64 {
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    dp[0][0] as f64 / a.len().max(1) as f64
}

fn through_pdf(s: &Script) -> Script {
    let pdf = io::encode(s, Format::Pdf).unwrap();
    io::parse(&pdf, Format::Pdf).unwrap()
}

#[test]
fn sample_round_trips_through_pdf() {
    let s = crate::sample::script();
    let back = through_pdf(&s);
    assert_eq!(body(&back), body(&s));
    assert_eq!(back.title.author, s.title.author);
    assert_eq!(back.title.credit, s.title.credit);
    assert_eq!(back.title.draft_date, s.title.draft_date);
    let dual = back.paras.iter().filter(|p| p.dual).count();
    assert_eq!(dual, s.paras.iter().filter(|p| p.dual).count());
}

#[test]
fn long_script_with_scene_numbers_and_styles_round_trips() {
    let one = crate::sample::script();
    let mut s = one.clone();
    for _ in 0..3 {
        s.paras.extend(one.paras.iter().cloned());
    }
    // Bold, italic and underline on some action.
    for p in s.paras.iter_mut().filter(|p| p.element == Element::Action).step_by(3) {
        let end = p.text.find(' ').unwrap_or(p.text.len());
        p.spans = vec![Span { start: 0, end, style: Style { bold: true, italic: false, underline: true } }];
    }
    s.settings.show_scene_numbers = true;
    s.normalize().unwrap();
    s.number_scenes();
    let back = through_pdf(&s);
    let acc = accuracy(&body(&s), &body(&back));
    eprintln!("PDF round trip: {:.1}% of {} paragraphs", acc * 100.0, body(&s).len());
    if std::env::var_os("SC_DIFF").is_some() {
        let (a, b) = (body(&s), body(&back));
        for x in &a {
            if !b.contains(x) {
                eprintln!("MISSING {x:?}");
            }
        }
        for x in &b {
            if !a.contains(x) {
                eprintln!("EXTRA   {x:?}");
            }
        }
    }
    assert!(acc >= 0.99, "accuracy {acc}");
    let numbers: Vec<_> = back.paras.iter().filter_map(|p| p.scene_number.clone()).collect();
    assert_eq!(numbers.len(), s.paras.iter().filter(|p| p.element == Element::SceneHeading).count());
    assert_eq!(numbers.first().map(String::as_str), Some("1"));
    let styled = back.paras.iter().filter(|p| p.spans.iter().any(|x| x.style.bold && x.style.underline)).count();
    let want = s.paras.iter().filter(|p| !p.spans.is_empty()).count();
    assert!(styled * 10 >= want * 9, "styled {styled} of {want}");
}

#[test]
fn file_commands_import() {
    let mut s = Session::new(Script::new());
    let pdf = io::encode(&crate::sample::script(), Format::Pdf).unwrap();
    let v = s.run("file.load", &json!({"name": "draft.pdf", "data": crate::b64::encode(&pdf)})).unwrap();
    assert_eq!(v["format"], "PDF");
    assert!(s.dirty && s.path.is_none(), "an imported script starts unsaved, not tied to its file");
    assert!(s.script.paras.len() > 50);
    let html = br#"<p class="sceneheading">INT. A - DAY</p><p class="character">NELL</p><p class="dialog">Hi.</p>"#;
    let v = s.run("file.import", &json!({"name": "x.celtx", "data": crate::b64::encode(html)})).unwrap();
    assert_eq!((v["paragraphs"].as_u64(), v["format"].as_str()), (Some(3), Some("Celtx")));
    assert!(s.run("file.import", &json!({"name": "x.fdx", "data": "AA=="})).is_err());
    assert!(s.run("file.import", &json!({"name": "x.pdf", "data": crate::b64::encode(b"%PDF-1.4 junk")})).is_err());
    // Saving back as .docx is refused; .fdx works.
    let dir = std::env::temp_dir().join(format!("sc-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(s.run("file.saveAs", &json!({"path": dir.join("x.docx")})).is_err());
    s.run("file.saveAs", &json!({"path": dir.join("x.fdx")})).unwrap();
    let pdf_path = dir.join("y.pdf");
    std::fs::write(&pdf_path, &pdf).unwrap();
    s.run("file.open", &json!({"path": pdf_path})).unwrap();
    assert!(s.path.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_template_and_a4_round_trip_through_pdf() {
    use scriptcraft_doc::{Paper, Template};
    for t in Template::ALL {
        for paper in [Paper::Letter, Paper::A4] {
            let mut s = crate::sample::script();
            t.apply(&mut s.settings);
            s.settings.page.paper = paper;
            s.normalize().unwrap();
            s.number_scenes();
            let back = through_pdf(&s);
            let acc = accuracy(&body(&s), &body(&back));
            eprintln!("{} on {paper:?}: {:.1}%", t.id(), acc * 100.0);
            if std::env::var_os("SC_DIFF").is_some() {
                let (a, b) = (body(&s), body(&back));
                for x in a.iter().filter(|x| !b.contains(x)).take(6) {
                    eprintln!("  MISSING {:?}", (x.0, x.1.chars().take(70).collect::<String>()));
                }
                for x in b.iter().filter(|x| !a.contains(x)).take(6) {
                    eprintln!("  EXTRA   {:?}", (x.0, x.1.chars().take(70).collect::<String>()));
                }
            }
            assert!(acc >= 0.98, "{} {paper:?}: {acc}", t.id());
        }
    }
}

/// Every theatre speech layout comes back from its PDF (issue #97): the cast page is skipped and
/// the speakers are told by their look where the layout gives them no indent.
#[test]
fn every_theatre_style_is_read_back_from_its_pdf() {
    use scriptcraft_doc::{Template, TheatreStyle};
    for style in TheatreStyle::ALL {
        let mut s = crate::sample::script();
        Template::TheatreFr.apply(&mut s.settings);
        s.settings.set_theatre_style(style);
        s.normalize().unwrap();
        let acc = accuracy(&body(&s), &body(&through_pdf(&s)));
        assert!(acc >= 0.98, "{style:?}: {acc}");
    }
}

// ---- Import reports and the guard on saving over a foreign file (SC-017b) ----

const HOSTILE_FD: &str = include_str!("../../storycraft-corpus/fixtures/hostile-fd.fdx");

fn load_fdx(s: &mut Session, name: &str, xml: &str) -> Result<serde_json::Value, crate::CmdError> {
    s.run("file.load", &json!({"name": name, "text": xml}))
}

fn items(report: &serde_json::Value) -> &Vec<serde_json::Value> {
    report["items"].as_array().unwrap()
}

fn item<'a>(report: &'a serde_json::Value, kind: &str) -> Option<&'a serde_json::Value> {
    items(report).iter().find(|i| i["kind"] == kind)
}

fn count(report: &serde_json::Value, kind: &str) -> u64 {
    item(report, kind).map_or(0, |i| i["count"].as_u64().unwrap())
}

#[test]
fn fdx_import_reports_dropped_tags_unanchored_notes_and_unknown_types() {
    let mut s = Session::new(Script::new());
    let v = load_fdx(&mut s, "hostile-fd.fdx", HOSTILE_FD).unwrap();
    let r = &v["report"];
    assert_eq!((r["direction"].as_str(), r["from"].as_str()), (Some("import"), Some("fdx")), "{v}");
    assert_eq!(count(r, "fdxParagraphTypesMapped"), 4, "Cast List, New Act, Lyrics, Voice Over");
    let mapped: Vec<&str> = item(r, "fdxParagraphTypesMapped").unwrap()["detail"].as_array().unwrap().iter().filter_map(|d| d.as_str()).collect();
    assert_eq!(mapped, ["Cast List as Action (1)", "New Act as General (1)", "Lyrics as Action (1)", "Voice Over as General (1)"]);
    assert_eq!(count(r, "fdxRunStylesIgnored"), 3, "AllCaps, SmallCaps, Strikeout");
    assert_eq!((count(r, "fdxTagsDropped"), count(r, "fdxRevisionMarksDropped")), (1, 1));
    assert_eq!(count(r, "fdxUnanchoredNotesDropped"), 2);
    let notes = item(r, "fdxUnanchoredNotesDropped").unwrap()["detail"].as_array().unwrap();
    assert_eq!(notes[0], "Note libre sur le rythme du deuxieme acte.", "the text of the note is in the report");
    assert_eq!((count(r, "fdxWatermarkDropped"), count(r, "fdxDeletedTextDropped")), (1, 2));
    assert_eq!(count(r, "fdxElementsIgnored"), 5, "{r}");
    assert_eq!(item(r, "fdxSettingsIgnored").unwrap()["severity"], "info");
    assert!(r["lost"].as_u64().unwrap() >= 12, "{r}");
    assert!(v.get("notes").is_none(), "the legacy sentences are gone: the report carries them");
    // The script itself reads as before.
    assert_eq!(s.script.paras.len(), 13);
}

#[test]
fn a_clean_fdx_reports_nothing() {
    let mut s = Session::new(crate::sample::script());
    let fdx = String::from_utf8(io::encode(&s.script, Format::Fdx).unwrap()).unwrap();
    let v = load_fdx(&mut s, "own.fdx", &fdx).unwrap();
    assert_eq!(items(&v["report"]).len(), 0, "{v}");
    assert_eq!(v["report"]["lost"], 0);
}

/// How many times the element `name` opens in `xml`, by a plain scan for `<name` and a delimiter.
fn tags(xml: &str, name: &str) -> u64 {
    let open = format!("<{name}");
    xml.match_indices(&open).filter(|(i, _)| xml[i + open.len()..].starts_with([' ', '>', '/', '\n'])).count() as u64
}

#[test]
fn fdx_report_counts_equal_an_independent_element_census() {
    let mut s = Session::new(Script::new());
    let v = load_fdx(&mut s, "hostile-fd.fdx", HOSTILE_FD).unwrap();
    let r = &v["report"];
    let ignored: u64 = ["Annotation", "CustomAnnotations", "ScriptNoteDefinition", "ScriptNoteDefinitions"].iter().map(|n| tags(HOSTILE_FD, n)).sum();
    assert_eq!(count(r, "fdxElementsIgnored"), ignored);
    assert_eq!(count(r, "fdxWatermarkDropped"), tags(HOSTILE_FD, "Watermark"));
    assert_eq!(count(r, "fdxDeletedTextDropped"), tags(HOSTILE_FD, "DeletedTextLocation"));
    let settings: u64 = ["SmartType", "Macros", "SplitState", "TagData"].iter().map(|n| tags(HOSTILE_FD, n)).sum();
    assert_eq!(count(r, "fdxSettingsIgnored"), settings);
    assert_eq!(count(r, "fdxTagsDropped"), HOSTILE_FD.matches("TagNumber=").count() as u64);
    assert_eq!(count(r, "fdxUnanchoredNotesDropped"), tags(HOSTILE_FD, "ScriptNote") - 1, "the anchored note is kept");
}

struct Dir(std::path::PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("sc-017b-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn session(&self) -> Session {
        let mut s = Session::new(Script::new());
        s.pristine_dir = Some(self.0.join("pristine"));
        s
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pending(s: &Session) -> &crate::fountain_file::Pending {
    s.pending.as_ref().expect("the save stopped on a pending state")
}

#[test]
fn saving_a_final_draft_file_in_place_asks_first_and_keeps_the_original() {
    for name in ["script.fdx", "SCRIPT.FDX"] {
        guard_flow(name);
    }
}

fn guard_flow(name: &str) {
    use crate::fountain_file::Pending;
    let d = Dir::new("guard");
    let path = d.0.join(name);
    std::fs::write(&path, HOSTILE_FD).unwrap();
    let mut s = d.session();
    let opened = s.run("file.open", &json!({"path": path.display().to_string()})).unwrap();
    assert!(opened["report"]["lost"].as_u64().unwrap() > 0, "{opened}");
    s.run("text.insert", &json!({"text": "x"})).unwrap();

    // First save: it asks, and the file on disk is untouched.
    let e = s.run("file.save", &json!({})).unwrap_err().to_string();
    assert!(e.contains("allowLossy"), "{e}");
    assert!(matches!(pending(&s), Pending::ImportLoss { report, .. } if report.item("fdxUnanchoredNotesDropped").is_some()), "{e}");
    assert_eq!(std::fs::read(&path).unwrap(), HOSTILE_FD.as_bytes());

    // Told to go on: the original is kept byte for byte, outside the rotation.
    let saved = s.run("file.save", &json!({"allowLossy": true})).unwrap();
    let kept = std::path::PathBuf::from(saved["pristine"].as_str().expect("the copy is named"));
    assert_eq!(std::fs::read(&kept).unwrap(), HOSTILE_FD.as_bytes());
    assert!(kept.starts_with(d.0.join("pristine")));
    let written = std::fs::read(&path).unwrap();
    assert_ne!(written, HOSTILE_FD.as_bytes());
    assert!(!s.dirty);

    // Later saves do not ask and do not touch the copy.
    s.run("text.insert", &json!({"text": "y"})).unwrap();
    let again = s.run("file.save", &json!({})).unwrap();
    assert!(again.get("pristine").is_none(), "{again}");
    assert_ne!(std::fs::read(&path).unwrap(), written);
    assert_eq!(std::fs::read(&kept).unwrap(), HOSTILE_FD.as_bytes());
}

#[test]
fn a_file_scriptcraft_wrote_saves_without_a_question() {
    let d = Dir::new("own");
    let path = d.0.join("own.fdx");
    let mut s = d.session();
    s.replace_script(crate::sample::script());
    s.run("file.saveAs", &json!({"path": path.display().to_string()})).unwrap();
    let mut t = d.session();
    t.run("file.open", &json!({"path": path.display().to_string()})).unwrap();
    t.run("text.insert", &json!({"text": "x"})).unwrap();
    let saved = t.run("file.save", &json!({})).unwrap();
    assert!(saved.get("kept").is_none() && t.pending.is_none(), "{saved}");
    assert!(!d.0.join("pristine").exists());
}

#[test]
fn saving_over_a_file_that_is_not_fdx_keeps_it_first() {
    let d = Dir::new("junk");
    let path = d.0.join("notes.fdx");
    std::fs::write(&path, b"not a script at all").unwrap();
    let mut s = d.session();
    s.replace_script(crate::sample::script());
    let saved = s.run("file.saveAs", &json!({"path": path.display().to_string()})).unwrap();
    let kept = std::path::PathBuf::from(saved["pristine"].as_str().unwrap());
    assert_eq!(std::fs::read(&kept).unwrap(), b"not a script at all");
}

#[test]
fn a_foreign_file_changed_meanwhile_is_not_overwritten_silently() {
    let d = Dir::new("race");
    let path = d.0.join("script.fdx");
    std::fs::write(&path, HOSTILE_FD).unwrap();
    let mut s = d.session();
    s.run("file.open", &json!({"path": path.display().to_string()})).unwrap();
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    crate::fountain_file::IN_WRITE_WINDOW.with(|h| {
        let rewrite: Box<dyn FnOnce(&std::path::Path)> = Box::new(|p| std::fs::write(p, b"changed by another program").unwrap());
        *h.borrow_mut() = Some(rewrite);
    });
    let e = s.run("file.save", &json!({"allowLossy": true})).unwrap_err().to_string();
    assert!(e.contains("changed on disk"), "{e}");
    assert_eq!(std::fs::read(&path).unwrap(), b"changed by another program");
}

/// Hostile FDX: every file is refused with an error, or read with a report, within 2 seconds.
#[test]
fn hostile_fdx_never_panics_and_is_bounded() {
    let wrap = |inner: &str| format!("<?xml version=\"1.0\"?><FinalDraft><Content>{inner}</Content></FinalDraft>");
    let para = "<Paragraph Type=\"Action\"><Text>x</Text></Paragraph>";
    let bomb = "<?xml version=\"1.0\"?><!DOCTYPE lolz [<!ENTITY lol \"lol\"><!ENTITY lol2 \"&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;\">\
         <!ENTITY lol3 \"&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;\">]><FinalDraft><Content>\
         <Paragraph Type=\"Action\"><Text>&lol3;</Text></Paragraph></Content></FinalDraft>"
        .to_string();
    let truncated = {
        let whole = wrap(&para.repeat(50));
        whole[..whole.len() - 40].to_string()
    };
    let mut latin1 = wrap("<Paragraph Type=\"Action\"><Text>caf\u{e9}</Text></Paragraph>").into_bytes();
    let at = latin1.windows(3).position(|w| w == [0xC3, 0xA9, b'<']).unwrap();
    latin1.splice(at..at + 2, [0xE9]);
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(wrap(para).encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("entity bomb", bomb.into_bytes()),
        ("10 000 levels deep", wrap(&format!("{}x{}", "<a>".repeat(10_000), "</a>".repeat(10_000))).into_bytes()),
        ("10 000 flat empty elements", wrap(&"<b/>".repeat(10_000)).into_bytes()),
        ("200 000 paragraphs", wrap(&para.repeat(200_000)).into_bytes()),
        ("200 001 paragraphs", wrap(&para.repeat(200_001)).into_bytes()),
        ("truncated tail", truncated.into_bytes()),
        ("5 MB attribute", wrap(&format!("<Paragraph Type=\"{}\"><Text>x</Text></Paragraph>", "A".repeat(5 << 20))).into_bytes()),
        ("5 MB run of text", wrap(&format!("<Paragraph Type=\"Action\"><Text>{}</Text></Paragraph>", "x".repeat(5 << 20))).into_bytes()),
        ("UTF-16", utf16),
        ("Latin-1 bytes", latin1),
        ("NUL bytes", wrap("<Paragraph Type=\"Action\"><Text>a\0b</Text></Paragraph>").into_bytes()),
        ("binary", (0..4096u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect()),
        ("empty", Vec::new()),
        ("another root", b"<html><body/></html>".to_vec()),
    ];
    for (name, bytes) in cases {
        let mut s = Session::new(Script::new());
        let started = std::time::Instant::now();
        let r = s.run("file.load", &json!({"name": "hostile.fdx", "data": crate::b64::encode(&bytes)}));
        // 0.9 s measured for 200 000 paragraphs: the large cases get slow runners' margin.
        let limit = std::time::Duration::from_secs(if name.ends_with("paragraphs") { 8 } else { 2 });
        assert!(started.elapsed() < limit, "{name}: {:?}", started.elapsed());
        match (name, &r) {
            ("10 000 levels deep", Ok(v)) => assert!(count(&v["report"], "fdxNestingIgnored") > 0, "{name}: {}", v["report"]),
            ("10 000 flat empty elements", Ok(v)) => assert_eq!(count(&v["report"], "fdxElementsIgnored"), 10_000, "{name}: {}", v["report"]),
            ("entity bomb", Ok(v)) => {
                assert!(count(&v["report"], "fdxEntitiesDropped") > 0, "{name}: {}", v["report"]);
                assert!(s.script.paras.iter().all(|p| p.text.len() < 100), "{name}: the entity was expanded");
            }
            ("Latin-1 bytes", Ok(v)) => assert_eq!(count(&v["report"], "fdxEncodingGuessed"), 1, "{name}: {}", v["report"]),
            ("UTF-16" | "truncated tail" | "200 001 paragraphs" | "empty" | "another root" | "binary", Ok(_)) => panic!("{name} was read"),
            (_, Ok(v)) => assert!(v["report"]["items"].is_array(), "{name}: read with no report"),
            (_, Err(e)) => assert!(!e.to_string().is_empty(), "{name}: refused with no reason"),
        }
    }
}

#[test]
fn pdf_imports_return_typed_items_and_the_plain_sentences() {
    use scriptcraft_doc::{Template, TheatreStyle};
    let mut s = Session::new(Script::new());
    let pdf = io::encode(&crate::sample::script(), Format::Pdf).unwrap();
    let v = s.run("file.load", &json!({"name": "film.pdf", "data": crate::b64::encode(&pdf)})).unwrap();
    assert_eq!(count(&v["report"], "pdfActionMargin"), 1, "{}", v["report"]);
    assert_eq!(item(&v["report"], "pdfActionMargin").unwrap()["severity"], "info");
    assert!(item(&v["report"], "pdfActionMargin").unwrap()["text"].as_str().unwrap().starts_with("action margin at"), "{v}");
    assert!(item(&v["report"], "pdfLayoutGuess").is_none() && item(&v["report"], "pdfTheatreLayout").is_none());

    // A play in the stacked layout: the layout is named.
    let mut play = crate::sample::script();
    Template::TheatreFr.apply(&mut play.settings);
    play.settings.set_theatre_style(TheatreStyle::Stacked);
    play.normalize().unwrap();
    let mut t = Session::new(play);
    let pdf = t.run("document.export", &json!({"format": "pdf"})).unwrap();
    let mut u = Session::new(Script::new());
    let v = u.run("file.load", &json!({"name": "play.pdf", "data": pdf["data"]})).unwrap();
    let layout = item(&v["report"], "pdfTheatreLayout").expect("the layout is named");
    assert_eq!(layout["detail"][0], "stacked");
}

// ---- Internal review, round 1 ----

fn export_fdx(s: &mut Session, path: &std::path::Path, extra: serde_json::Value) -> Result<serde_json::Value, crate::CmdError> {
    let mut v = json!({"path": path.display().to_string()});
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    s.run("file.exportFdx", &v)
}

#[test]
fn exporting_fdx_over_a_foreign_file_asks_first_and_keeps_the_original() {
    use crate::fountain_file::Pending;
    let d = Dir::new("export");
    let path = d.0.join("h.fdx");
    std::fs::write(&path, HOSTILE_FD).unwrap();

    // The session that opened the file.
    let mut s = d.session();
    s.run("file.open", &json!({"path": path.display().to_string()})).unwrap();
    let e = export_fdx(&mut s, &path, json!({})).unwrap_err().to_string();
    assert!(e.contains("allowLossy"), "{e}");
    assert!(matches!(pending(&s), Pending::ImportLoss { .. }));
    assert_eq!(std::fs::read(&path).unwrap(), HOSTILE_FD.as_bytes());

    // The dry run says so, names the copy, and writes nothing.
    let dry = export_fdx(&mut s, &path, json!({"dryRun": true})).unwrap();
    assert_eq!(dry["requiresAllowLossy"], true, "{dry}");
    let promised = dry["willKeep"][0].as_str().expect("the copy is named").to_string();
    assert_eq!(std::fs::read(&path).unwrap(), HOSTILE_FD.as_bytes());
    assert!(!std::path::Path::new(&promised).exists());

    // With consent: the copy is where the dry run said, byte for byte.
    let done = export_fdx(&mut s, &path, json!({"allowLossy": true})).unwrap();
    assert_eq!(done["pristine"].as_str(), Some(promised.as_str()));
    assert_eq!(std::fs::read(&promised).unwrap(), HOSTILE_FD.as_bytes());
    assert_ne!(std::fs::read(&path).unwrap(), HOSTILE_FD.as_bytes());

    // Over the file ScriptCraft just wrote: no question, no copy asked for.
    let again = export_fdx(&mut s, &path, json!({"dryRun": true})).unwrap();
    assert_eq!((again["requiresAllowLossy"].clone(), again["willKeep"].clone()), (json!(false), json!([])), "{again}");
    export_fdx(&mut s, &path, json!({})).unwrap();

    // A second session that never opened the file is stopped the same way.
    let other = d.0.join("other.fdx");
    std::fs::write(&other, HOSTILE_FD).unwrap();
    let mut t = d.session();
    t.replace_script(crate::sample::script());
    assert!(export_fdx(&mut t, &other, json!({})).is_err());
    assert_eq!(std::fs::read(&other).unwrap(), HOSTILE_FD.as_bytes());
}

#[test]
fn a_file_with_only_final_draft_settings_blocks_is_foreign_too() {
    use crate::fountain_file::Pending;
    let d = Dir::new("settings");
    let mut own = d.session();
    own.replace_script(crate::sample::script());
    let clean = String::from_utf8(io::encode(&own.script, Format::Fdx).unwrap()).unwrap();
    let with_settings = clean.replace("</FinalDraft>", "<SmartType><Characters/></SmartType><Macros/>\n</FinalDraft>");
    assert_ne!(clean, with_settings);
    let path = d.0.join("fd.fdx");
    std::fs::write(&path, &with_settings).unwrap();

    let mut s = d.session();
    let opened = s.run("file.open", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(opened["report"]["lost"], 0, "{opened}");
    assert_eq!(count(&opened["report"], "fdxSettingsIgnored"), 2);
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    let e = s.run("file.save", &json!({})).unwrap_err().to_string();
    assert!(e.contains("settings block") && e.contains("allowLossy"), "{e}");
    assert!(matches!(pending(&s), Pending::ImportLoss { .. }));
    assert_eq!(std::fs::read(&path).unwrap(), with_settings.as_bytes());
    let saved = s.run("file.save", &json!({"allowLossy": true})).unwrap();
    assert_eq!(std::fs::read(saved["pristine"].as_str().unwrap()).unwrap(), with_settings.as_bytes());
}

#[test]
fn a_paragraph_past_64_kib_is_reported_and_the_save_asks() {
    let d = Dir::new("long");
    let big = "x".repeat(100 * 1024);
    let xml = format!(
        "<FinalDraft><Content><Paragraph Type=\"Action\"><Text>short</Text></Paragraph><Paragraph Type=\"Action\"><Text>{big}</Text></Paragraph></Content></FinalDraft>"
    );
    let path = d.0.join("long.fdx");
    std::fs::write(&path, &xml).unwrap();
    let mut s = d.session();
    let opened = s.run("file.open", &json!({"path": path.display().to_string()})).unwrap();
    assert_eq!(count(&opened["report"], "fdxTextTooLong"), 1, "{}", opened["report"]);
    assert_eq!(item(&opened["report"], "fdxTextTooLong").unwrap()["severity"], "lost");
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    assert!(s.run("file.save", &json!({})).unwrap_err().to_string().contains("64 KiB"));
    assert_eq!(std::fs::read(&path).unwrap(), xml.as_bytes());
}

#[test]
fn the_guard_message_reads_as_a_sentence_and_the_pdf_layout_note_has_its_article() {
    let d = Dir::new("wording");
    let path = d.0.join("h.fdx");
    std::fs::write(&path, HOSTILE_FD).unwrap();
    let mut s = d.session();
    s.run("file.open", &json!({"path": path.display().to_string()})).unwrap();
    let e = s.run("file.save", &json!({})).unwrap_err().to_string();
    assert!(e.contains("holds data that a ScriptCraft file does not keep: 1 tagged text run"), "{e}");
    assert!(e.contains("; ") && e.contains("; and "), "the items are set apart: {e}");
    let text = pdf_layout_text();
    assert_eq!(text, "read with the inline theatre layout: speakers told by their look");
}

fn pdf_layout_text() -> String {
    use scriptcraft_doc::{Template, TheatreStyle};
    let mut play = crate::sample::script();
    Template::TheatreFr.apply(&mut play.settings);
    play.settings.set_theatre_style(TheatreStyle::Inline);
    play.normalize().unwrap();
    let pdf = io::encode(&play, Format::Pdf).unwrap();
    let mut s = Session::new(Script::new());
    let v = s.run("file.load", &json!({"name": "play.pdf", "data": crate::b64::encode(&pdf)})).unwrap();
    item(&v["report"], "pdfTheatreLayout").unwrap()["text"].as_str().unwrap().to_string()
}
