//! Export reports (SC-017a): what each export loses, approximates or carries, the dry run, and the
//! guarantee that no project note leaves in any format.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use scriptcraft_doc::{Alternate, Element, Para, RevMark, Script, Tagged};
use serde_json::{Value, json};

use crate::Session;
use crate::b64;

const SOURCE: &str = "Title: Annotations\nDraft: 2\n\n/* A boneyard before the first scene. */\n\nINT. BUREAU - JOUR\n\nLéa lit [[vérifier le prénom]] la lettre.\n\nLÉA\nCe n'est pas possible. /* boneyard inline */ Pas lui.\n\n===\n\nEXT. RUE - NUIT\n\nLéa court.\n";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn item<'a>(report: &'a Value, kind: &str) -> Option<&'a Value> {
    report["items"].as_array().unwrap().iter().find(|i| i["kind"] == kind)
}

fn count(report: &Value, kind: &str) -> u64 {
    item(report, kind).map_or(0, |i| i["count"].as_u64().unwrap())
}

fn opened(dir: &Path, text: &str) -> Session {
    let file = dir.join("source.fountain");
    std::fs::write(&file, text).unwrap();
    let mut s = Session::new(Script::new());
    s.pristine_dir = Some(dir.join("pristine"));
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    s
}

#[test]
fn exporting_fdx_reports_the_boneyards_it_cannot_hold() {
    let d = tempfile::tempdir().unwrap();
    let mut s = opened(d.path(), SOURCE);
    let out = d.path().join("out.fdx");
    let r = run(&mut s, "file.exportFdx", json!({"path": out.to_str().unwrap()}));
    let report = &r["report"];
    assert_eq!((report["direction"].clone(), report["from"].clone(), report["to"].clone()), (json!("export"), json!("fountain"), json!("fdx")));
    assert_eq!(count(report, "boneyardsDropped"), 2);
    assert_eq!(count(report, "pageBreaksDropped"), 1);
    assert_eq!(item(report, "boneyardsDropped").unwrap()["severity"], "lost");
    assert_eq!(item(report, "boneyardsDropped").unwrap()["recoverable"], "inSource", "the .fountain file still holds them");
    assert_eq!(count(report, "textNotesCarried"), 1, "the [[ ]] note travels in FDX");
    assert_eq!(count(report, "unknownTitleKeysDropped"), 1, "the Draft key has no field");
    assert_eq!(report["lost"], 4);
    assert!(out.exists());
}

#[test]
fn a_loaded_fountain_without_a_file_cannot_promise_to_recover_its_boneyards() {
    let mut s = Session::new(Script::new());
    run(&mut s, "file.load", json!({"name": "draft.fountain", "text": SOURCE}));
    let r = run(&mut s, "document.export", json!({"format": "pdf", "dryRun": true}));
    assert_eq!(item(&r["report"], "boneyardsDropped").unwrap()["recoverable"], "no");
}

fn assert_untouched(path: &Path, before: &(Vec<u8>, std::time::SystemTime)) {
    let meta = std::fs::metadata(path).unwrap();
    assert_eq!((&std::fs::read(path).unwrap(), meta.modified().unwrap()), (&before.0, before.1), "{} was written", path.display());
}

#[test]
fn dry_run_export_fdx_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let mut s = opened(d.path(), SOURCE);
    let (fdx, pdf, fountain) = (d.path().join("out.fdx"), d.path().join("out.pdf"), d.path().join("out.fountain"));
    for (cmd, path) in [("file.exportFdx", &fdx), ("file.exportPdf", &pdf), ("file.exportFountain", &fountain)] {
        let r = run(&mut s, cmd, json!({"path": path.to_str().unwrap(), "dryRun": true}));
        assert!(!path.exists(), "{cmd} created {}", path.display());
        assert_eq!(r["dryRun"], true, "{cmd}");
        assert!(r["report"]["items"].as_array().is_some_and(|i| !i.is_empty()), "{cmd} still reports");
    }
    assert!(!d.path().join("pristine").exists(), "a dry run keeps nothing either");

    for path in [&fdx, &pdf, &fountain] {
        std::fs::write(path, b"the author's earlier export").unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(30));
    let before: Vec<_> = [&fdx, &pdf, &fountain].map(|p| (std::fs::read(p).unwrap(), std::fs::metadata(p).unwrap().modified().unwrap())).into();
    for (cmd, path) in [("file.exportFdx", &fdx), ("file.exportPdf", &pdf), ("file.exportFountain", &fountain)] {
        let r = run(&mut s, cmd, json!({"path": path.to_str().unwrap(), "dryRun": true}));
        assert_eq!(r["dryRun"], true, "{cmd}");
    }
    for (path, was) in [&fdx, &pdf, &fountain].into_iter().zip(&before) {
        assert_untouched(path, was);
    }
    let r = run(&mut s, "file.exportFdx", json!({"path": fdx.to_str().unwrap(), "dryRun": true}));
    // The earlier export is not an FDX: it is kept first, and the dry run names the copy.
    assert_eq!((r["willOverwrite"].clone(), r["requiresAllowLossy"].clone()), (json!(true), json!(false)));
    let kept = r["willKeep"].as_array().unwrap();
    assert_eq!(kept.len(), 1, "{r}");
    assert!(!std::path::Path::new(kept[0].as_str().unwrap()).exists(), "a dry run keeps nothing");
    assert!(!s.status.contains("Saved"), "{}", s.status);
}

#[test]
fn document_export_dry_run_returns_the_report_and_no_data() {
    let mut s = Session::new(Script::new());
    run(&mut s, "file.load", json!({"name": "draft.fountain", "text": SOURCE}));
    for format in ["fountain", "fdx", "pdf"] {
        let dry = run(&mut s, "document.export", json!({"format": format, "dryRun": true}));
        let real = run(&mut s, "document.export", json!({"format": format}));
        assert!(dry.get("data").is_none() && dry["dryRun"] == true, "{format}");
        assert_eq!(
            (&dry["report"], dry["bytes"].clone()),
            (&real["report"], real["bytes"].clone()),
            "{format}: the dry run reports what the export holds"
        );
        assert_eq!(b64::decode(real["data"].as_str().unwrap()).unwrap().len() as u64, real["bytes"].as_u64().unwrap());
    }
}

#[test]
fn a_fountain_export_over_its_source_says_where_the_original_is_kept() {
    let d = tempfile::tempdir().unwrap();
    let mut s = opened(d.path(), SOURCE);
    let source = d.path().join("source.fountain");
    let dry = run(&mut s, "file.exportFountain", json!({"path": source.to_str().unwrap(), "dryRun": true}));
    let boneyards = item(&dry["report"], "boneyardsDropped").unwrap();
    assert_eq!(boneyards["recoverable"], "pristineCopy");
    assert_eq!(json!([boneyards["pristine"]]), dry["willKeep"], "the report and willKeep name the same copy");
    let elsewhere = d.path().join("elsewhere.fountain");
    let other = run(&mut s, "file.exportFountain", json!({"path": elsewhere.to_str().unwrap(), "dryRun": true}));
    assert_eq!(item(&other["report"], "boneyardsDropped").unwrap()["recoverable"], "inSource");
    assert!(dry["report"]["items"].is_array() && dry["report"].get("native").is_none(), "the legacy report keys are gone");
    let real = run(&mut s, "file.exportFountain", json!({"path": source.to_str().unwrap()}));
    let kept = real["kept"][0].as_str().unwrap();
    assert_eq!(kept, boneyards["pristine"].as_str().unwrap());
    assert!(std::fs::read_to_string(kept).unwrap().contains("A boneyard before the first scene"));
}

#[test]
fn a_stale_kept_copy_is_not_promised_as_the_recovery_place() {
    let d = tempfile::tempdir().unwrap();
    let mut s = opened(d.path(), SOURCE);
    let source = d.path().join("source.fountain");
    run(&mut s, "file.exportFountain", json!({"path": source.to_str().unwrap()}));
    std::fs::write(
        &source,
        format!(
            "{SOURCE}
/* added later */
"
        ),
    )
    .unwrap();
    run(&mut s, "file.open", json!({"path": source.to_str().unwrap()}));
    let dry = run(&mut s, "file.exportFountain", json!({"path": source.to_str().unwrap(), "dryRun": true}));
    assert_ne!(item(&dry["report"], "boneyardsDropped").unwrap()["recoverable"], "pristineCopy");
}

fn production_script() -> Session {
    let mut s = Session::new(
        Script::from_paras(vec![
            Para::new(Element::SceneHeading, "INT. SALON - NUIT"),
            Para::new(Element::Character, "CLARA"),
            Para::new(
                Element::Dialogue,
                "Quand je vous aurai dit
ce que je viens de voir,",
            ),
            Para::new(Element::Action, "Elle sort."),
        ])
        .unwrap(),
    );
    s.script.paras[3].tagged.push(Tagged { start: 0, end: 4, category: "Props".into() });
    s.script.paras[3].alternates.push(Alternate::plain("Elle s'en va."));
    s.script.paras[3].revs.push(RevMark { start: 0, end: 4, level: 1 });
    s.script.paras[0].page_lock = vec!["1".into()];
    s.script.paras[0].omitted = true;
    s
}

#[test]
fn fdx_names_what_final_draft_will_ignore_and_fountain_names_what_it_drops() {
    let mut s = production_script();
    let fdx = run(&mut s, "document.export", json!({"format": "fdx", "dryRun": true}))["report"].clone();
    for kind in ["productionTagsExtension", "alternatesExtension", "revisionMarksExtension", "lockedPagesExtension", "omittedScenesExtension"] {
        assert_eq!(item(&fdx, kind).unwrap()["severity"], "extension", "{kind}");
    }
    assert_eq!(count(&fdx, "verseBreaksUnconfirmed"), 1);
    assert_eq!(fdx["lost"], 0, "FDX keeps everything of a ScriptCraft script");

    let fountain = run(&mut s, "document.export", json!({"format": "fountain", "dryRun": true}))["report"].clone();
    for kind in ["productionTagsDropped", "alternatesDropped", "revisionMarksDropped", "lockedPagesDropped", "omittedScenesDropped"] {
        assert_eq!(item(&fountain, kind).unwrap()["severity"], "lost", "{kind}");
    }
    assert_eq!(fountain["lost"], 5);
    assert!(item(&fountain, "productionTagsExtension").is_none());

    let pdf = run(&mut s, "document.export", json!({"format": "pdf", "dryRun": true}))["report"].clone();
    assert_eq!((count(&pdf, "productionTagsNotPrinted"), count(&pdf, "alternatesNotPrinted")), (1, 1));
    assert_eq!(pdf["lost"], 0);
}

#[test]
fn fountain_reports_the_theatre_profile_it_cannot_keep_and_fdx_carries_it() {
    let mut s = production_script();
    run(&mut s, "template.apply", json!({"template": "theatre-fr"}));
    let fountain = run(&mut s, "document.export", json!({"format": "fountain", "dryRun": true}))["report"].clone();
    assert_eq!(item(&fountain, "theatreProfileDropped").unwrap()["severity"], "lost");
    let fdx = run(&mut s, "document.export", json!({"format": "fdx", "dryRun": true}))["report"].clone();
    assert_eq!(item(&fdx, "theatreProfileExtension").unwrap()["severity"], "extension");
    let pdf = run(&mut s, "document.export", json!({"format": "pdf", "dryRun": true}))["report"].clone();
    let pages = item(&pdf, "pages").unwrap();
    assert_eq!(pages["detail"], json!(["A4"]));
    assert_eq!(item(&pdf, "profile").unwrap()["detail"], json!(["theatre, speech layout centered"]));
    assert_eq!(count(&pdf, "castPages"), 1);
}

#[test]
fn the_board_comment_is_carried_or_dropped_as_the_author_chose() {
    let mut s = production_script();
    s.script.paras[1].bookmark = Some("cue".into());
    let with = run(&mut s, "file.exportFountain", json!({"path": "unused.fountain", "dryRun": true}))["report"].clone();
    assert_eq!(item(&with, "boardComment").unwrap()["severity"], "extension");
    let without = run(&mut s, "file.exportFountain", json!({"path": "unused.fountain", "dryRun": true, "includeBoard": false}))["report"].clone();
    assert_eq!((item(&without, "boardDropped").unwrap()["severity"].clone(), item(&without, "boardComment").is_none()), (json!("lost"), true));
}

#[test]
fn pdf_reports_glyphs_the_font_lacks() {
    let mut s = Session::new(Script::from_paras(vec![Para::new(Element::Action, "Caf\u{e9} \u{1F600} et le drapeau \u{1F1EB}\u{1F1F7}.")]).unwrap());
    let pdf = run(&mut s, "document.export", json!({"format": "pdf", "dryRun": true}))["report"].clone();
    let missing = item(&pdf, "glyphsMissing").unwrap();
    assert_eq!((missing["severity"].clone(), missing["count"].clone()), (json!("lost"), json!(2)));
    assert_eq!(missing["detail"], json!(["U+1F1EB x1", "U+1F1F7 x1"]), "the emoji and the accent have glyphs, the flag has none");
    assert_eq!(pdf["lost"], 2);
    let mut clean = Session::new(Script::from_paras(vec![Para::new(Element::Action, "Caf\u{e9} \u{1F600} \u{153}uvre \u{2019}")]).unwrap());
    let none = run(&mut clean, "document.export", json!({"format": "pdf", "dryRun": true}))["report"].clone();
    assert!(item(&none, "glyphsMissing").is_none() && none["lost"] == 0);
}

#[test]
fn the_pdf_report_counts_what_the_cast_page_prints() {
    let mut s = Session::new(Script::from_paras(vec![Para::new(Element::Action, "x")]).unwrap());
    let pdf = run(&mut s, "document.export", json!({"format": "pdf", "dryRun": true}))["report"].clone();
    assert_eq!(item(&pdf, "pages").unwrap()["detail"], json!(["US Letter"]));
    assert_eq!(item(&pdf, "profile").unwrap()["detail"], json!(["film"]));
    assert!(item(&pdf, "castPages").is_none() && item(&pdf, "castDescriptionsFromBible").is_none());
}

#[test]
fn a_dry_run_reports_exactly_what_the_real_export_reports() {
    let d = tempfile::tempdir().unwrap();
    let mut s = opened(d.path(), SOURCE);
    for (cmd, name) in [("file.exportFdx", "out.fdx"), ("file.exportPdf", "out.pdf")] {
        let path = d.path().join(name);
        let dry = run(&mut s, cmd, json!({"path": path.to_str().unwrap(), "dryRun": true}));
        let real = run(&mut s, cmd, json!({"path": path.to_str().unwrap()}));
        assert!(real["report"]["lost"].as_u64().unwrap() > 0, "{cmd}: the source holds boneyards");
        assert_eq!(dry["report"], real["report"], "{cmd}");
    }
}

#[test]
fn the_breakdown_export_honours_dry_run_and_reports() {
    let d = tempfile::tempdir().unwrap();
    let mut s = production_script();
    let (path, csv) = (d.path().join("b.csv"), run(&mut s, "document.export", json!({"format": "csv"})));
    let dry = run(&mut s, "file.exportBreakdown", json!({"path": path.to_str().unwrap(), "dryRun": true}));
    assert!(!path.exists(), "a dry run writes no file");
    assert_eq!((dry["dryRun"].clone(), dry["bytes"].clone(), count(&dry["report"], "productionTagsListed")), (json!(true), csv["bytes"].clone(), 1));
    assert_eq!(dry["report"]["to"], "csv");
    std::fs::write(&path, b"earlier").unwrap();
    let again = run(&mut s, "file.exportBreakdown", json!({"path": path.to_str().unwrap(), "dryRun": true}));
    assert_eq!((again["willOverwrite"].clone(), std::fs::read(&path).unwrap()), (json!(true), b"earlier".to_vec()));
    let real = run(&mut s, "file.exportBreakdown", json!({"path": path.to_str().unwrap()}));
    assert_eq!(real["report"], dry["report"]);
    assert!(std::fs::read_to_string(&path).unwrap().len() > 7);

    let dry = run(&mut s, "document.export", json!({"format": "csv", "dryRun": true}));
    assert!(dry.get("data").is_none() && dry["dryRun"] == true);
    assert_eq!(dry["report"], csv["report"]);
    assert!(csv.get("data").is_some());
}

#[test]
fn fdx_carries_text_notes_by_default_and_leaves_them_out_when_asked() {
    let d = tempfile::tempdir().unwrap();
    let mut s = opened(d.path(), SOURCE);
    let with = d.path().join("with.fdx");
    let without = d.path().join("without.fdx");
    let kept = run(&mut s, "file.exportFdx", json!({"path": with.to_str().unwrap()}));
    assert_eq!((count(&kept["report"], "textNotesCarried"), count(&kept["report"], "textNotesDropped")), (1, 0));
    assert!(std::fs::read_to_string(&with).unwrap().contains("vérifier le prénom"), "the note travels by default");
    let dry = run(&mut s, "file.exportFdx", json!({"path": without.to_str().unwrap(), "textNotes": false, "dryRun": true}));
    assert!(!without.exists(), "a dry run writes nothing");
    let off = run(&mut s, "file.exportFdx", json!({"path": without.to_str().unwrap(), "textNotes": false}));
    assert_eq!(dry["report"], off["report"]);
    let dropped = item(&off["report"], "textNotesDropped").unwrap();
    assert_eq!((dropped["severity"].clone(), dropped["count"].clone(), dropped["recoverable"].clone()), (json!("lost"), json!(1), json!("inSource")));
    assert_eq!(count(&off["report"], "textNotesCarried"), 0);
    assert_eq!(off["report"]["lost"].as_u64().unwrap(), kept["report"]["lost"].as_u64().unwrap() + 1);
    assert!(!std::fs::read_to_string(&without).unwrap().contains("prénom"), "the note is not in the file");
    assert_eq!(s.script.paras.iter().map(|p| p.notes.len()).sum::<usize>(), 1, "the script keeps its note");
    let data = run(&mut s, "document.export", json!({"format": "fdx", "textNotes": false}));
    assert!(!String::from_utf8(b64::decode(data["data"].as_str().unwrap()).unwrap()).unwrap().contains("prénom"));
}

#[test]
fn a_pdf_export_takes_the_print_options_and_reports_the_pages_it_prints() {
    let d = tempfile::tempdir().unwrap();
    let mut s = Session::sample();
    let full = d.path().join("full.pdf");
    let part = d.path().join("part.pdf");
    let all = run(&mut s, "file.exportPdf", json!({"path": full.to_str().unwrap()}));
    let some = json!({"from": 2, "to": 2, "titlePage": false});
    let wanted = run(&mut s, "print.pages", some.clone())["count"].as_u64().unwrap();
    let mut params = some.clone();
    params["path"] = json!(part.to_str().unwrap());
    let one = run(&mut s, "file.exportPdf", params.clone());
    assert_eq!(count(&one["report"], "pages"), wanted);
    assert!(count(&all["report"], "pages") > wanted);
    assert!(std::fs::metadata(&part).unwrap().len() < std::fs::metadata(&full).unwrap().len());
    params["dryRun"] = json!(true);
    params["path"] = json!(d.path().join("never.pdf").to_str().unwrap());
    let dry = run(&mut s, "file.exportPdf", params);
    assert_eq!(dry["report"], one["report"]);
    assert!(!d.path().join("never.pdf").exists());
    let err = s.run("file.exportPdf", &json!({"path": part.to_str().unwrap(), "from": 3, "to": 2})).unwrap_err();
    assert!(err.to_string().contains("backwards"), "{err}");
    let err = s.run("file.exportPdf", &json!({"path": part.to_str().unwrap(), "castDescriptions": "some"})).unwrap_err();
    assert!(err.to_string().contains("castDescriptions"), "{err}");
}

/// The kind ids the report builders spell out: the first string of each item constructor and of the
/// local helpers that wrap them, plus the layer kinds.
fn emitted_kinds() -> std::collections::BTreeSet<String> {
    let sources = [
        include_str!("conversion/breakdown.rs"),
        include_str!("conversion/fdx.rs"),
        include_str!("conversion/import.rs"),
        include_str!("io.rs"),
        include_str!("../../import/src/celtx.rs"),
        include_str!("../../import/src/docx.rs"),
        include_str!("../../import/src/pdf/mod.rs"),
        include_str!("conversion/fountain.rs"),
        include_str!("conversion/layers.rs"),
        include_str!("conversion/pdf.rs"),
        include_str!("conversion/source.rs"),
    ];
    let openers = ["Item::lost(", "Item::approximated(", "Item::extension(", "Item::info(", "dropped(", "ext(", "kind: ", "Note::new("];
    let mut kinds = std::collections::BTreeSet::new();
    for src in sources {
        for opener in openers {
            for (at, _) in src.match_indices(opener) {
                let after = src[at + opener.len()..].trim_start();
                if let Some(lit) = after.strip_prefix('"').and_then(|r| r.split('"').next()) {
                    kinds.insert(lit.to_string());
                }
            }
        }
    }
    kinds
}

#[test]
fn every_kind_id_the_code_emits_is_listed_in_the_mcp_doc() {
    let doc = include_str!("../../../docs/mcp.md");
    let kinds = emitted_kinds();
    assert!(kinds.len() > 40, "the scan found only {kinds:?}");
    let missing: Vec<&String> = kinds.iter().filter(|k| !doc.contains(&format!("`{k}`"))).collect();
    assert!(missing.is_empty(), "docs/mcp.md does not list these kind ids: {missing:?}");
}

#[cfg(not(target_arch = "wasm32"))]
mod project {
    use storycraft_bible::{CanonStatus, Character};

    use super::*;
    use crate::tests_annotation::{NIGHT, block, create, project_with};

    const PRIVATE: &str = "SENTINEL-PRIVATE-NOTE-7f3a";
    const PUBLIC: &str = "SENTINEL-PUBLIC-NOTE-7f3a";
    const GOALS: &str = "SENTINEL-BIBLE-GOALS-7f3a";
    const SHEET: &str = "SENTINEL-SCENE-SHEET-7f3a";
    const AUDIT: &str = "SENTINEL-AI-AUDIT-7f3a";

    /// A project with 2 bible characters, 3 project notes (2 private) and a scene sheet; the sentinels are what must stay home.
    fn rich_project(dir: &Path) -> Session {
        let (mut s, _) = project_with(dir, NIGHT);
        for (id, name, status) in [("c-marta", "Marta", CanonStatus::Canonical), ("c-sol", "Sol", CanonStatus::Hypothesis)] {
            let mut c = Character::new(id, name);
            c.goals = GOALS.into();
            c.description = format!("{name} description.");
            c.standing.status = status;
            let patches = s.bible().unwrap().unwrap().create_character(c).unwrap();
            run(&mut s, "bible.apply", json!({"patches": patches}));
        }
        create(&mut s, json!({"kind": "document"}), PRIVATE);
        create(&mut s, json!({"kind": "document"}), &format!("{PRIVATE} again"));
        run(&mut s, "annotation.create", json!({"anchor": {"kind": "document"}, "text": PUBLIC, "category": "production", "private": false}));
        let scene = block(&s, 0);
        run(&mut s, "scene.setSheet", json!({"scene": scene, "objective": SHEET}));
        run(&mut s, "ai.audit.write", json!({"rows": [{"id": "a0000001", "value": {"result": AUDIT}}]}));
        s
    }

    fn layer<'a>(report: &'a Value, kind: &str) -> Option<&'a Value> {
        report["notIncluded"].as_array().unwrap().iter().find(|l| l["kind"] == kind)
    }

    #[test]
    fn a_project_export_lists_the_layers_it_leaves_out() {
        let d = tempfile::tempdir().unwrap();
        let mut s = rich_project(d.path());
        s.sel = crate::Selection { anchor: scriptcraft_doc::Pos::new(1, 0), focus: scriptcraft_doc::Pos::new(1, 5) };
        run(&mut s, "note.add", json!({"text": "a text note"}));
        let script_notes: usize = s.script.paras.iter().map(|p| p.notes.len()).sum();
        assert_eq!(script_notes, 1);
        for format in ["fountain", "fdx", "pdf"] {
            let r = run(&mut s, "document.export", json!({"format": format, "dryRun": true}))["report"].clone();
            let kind = if format == "pdf" { "textNotesNotPrinted" } else { "textNotesCarried" };
            assert_eq!(count(&r, kind) as usize, script_notes, "{format}: project notes are not text notes, private or not");
            assert_eq!(layer(&r, "bible").unwrap()["count"], 2, "{format}");
            let notes = layer(&r, "projectNotes").unwrap();
            assert_eq!((notes["count"].clone(), notes["private"].clone(), notes["unreadable"].clone()), (json!(3), json!(2), json!(0)), "{format}");
            assert_eq!(layer(&r, "sceneSheets").unwrap()["count"], 1, "{format}");
        }
        let mut plain = opened(d.path(), SOURCE);
        let r = run(&mut plain, "document.export", json!({"format": "fdx", "dryRun": true}))["report"].clone();
        assert!(r["notIncluded"].as_array().unwrap().is_empty(), "no project, no layers");
    }

    #[test]
    fn an_unreadable_note_counts_as_private_in_the_inventory() {
        let d = tempfile::tempdir().unwrap();
        let (mut s, _) = project_with(d.path(), NIGHT);
        let doc = s.project.as_ref().unwrap().doc_id();
        let odd = json!({"id": "n-odd", "anchor": {"kind": "act", "doc_id": doc}, "text": "an anchor kind this version lacks"});
        let patch = json!({"table": storycraft_annotation::T_ANNOTATION, "id": "n-odd", "expect": null, "value": odd});
        run(&mut s, "project.applyPatches", json!({"patches": [patch]}));
        let r = run(&mut s, "document.export", json!({"format": "fdx", "dryRun": true}))["report"].clone();
        let notes = layer(&r, "projectNotes").unwrap();
        assert_eq!((notes["count"].clone(), notes["private"].clone(), notes["unreadable"].clone()), (json!(1), json!(1), json!(1)));
    }

    fn contains(haystack: &[u8], needle: &str) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle.as_bytes())
    }

    #[test]
    fn no_private_note_text_reaches_any_export() {
        let d = tempfile::tempdir().unwrap();
        let mut s = rich_project(d.path());
        let sentinels = [PRIVATE, PUBLIC, GOALS, SHEET, AUDIT];
        for format in ["fountain", "fdx", "pdf"] {
            let r = run(&mut s, "document.export", json!({"format": format}));
            let bytes = b64::decode(r["data"].as_str().unwrap()).unwrap();
            assert!(bytes.len() > 30, "{format}");
            for sentinel in sentinels {
                assert!(!contains(&bytes, sentinel), "{sentinel} is in the {format} export");
                assert!(!r["report"].to_string().contains(sentinel), "{sentinel} is in the {format} report");
            }
        }
        let job = crate::cmd::theatre::pdf_job(&mut s, &json!({})).unwrap();
        let drawn: String = scriptcraft_pdf::printed_lines(&job.layout, &job.pages, &job.extras).concat().concat();
        assert!(drawn.contains("Marta pours coffee") && !drawn.contains("SENTINEL"), "the page text is the script's, nothing else");
        let file = d.path().join("out.fdx");
        run(&mut s, "file.exportFdx", json!({"path": file.to_str().unwrap()}));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("SENTINEL"));
    }

    fn play_project(dir: &Path) -> Session {
        let file = dir.join("play.fountain");
        std::fs::write(&file, "INT. SALON - NUIT\n\nLA COMTESSE\nQuelle chaleur ce soir.\n\nARMAND\nMadame.\n\nSOL\nBonsoir.\n").unwrap();
        let mut s = Session::new(Script::new());
        s.autosave_dir = Some(dir.join("data"));
        run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
        run(&mut s, "template.apply", json!({"template": "theatre-fr"}));
        run(&mut s, "project.create", json!({"path": dir.join("Play.storycraft").to_str().unwrap()}));
        s
    }

    #[test]
    fn the_cast_page_prints_canonical_descriptions_unless_asked_for_all() {
        let d = tempfile::tempdir().unwrap();
        let mut s = play_project(d.path());
        for (id, name, status, text) in [
            ("c-comtesse", "La Comtesse", CanonStatus::Canonical, "Une femme du monde."),
            ("c-armand", "Armand", CanonStatus::Hypothesis, "Peut-etre son neveu."),
            ("c-sol", "Sol", CanonStatus::ToVerify, ""),
        ] {
            let mut c = Character::new(id, name);
            c.description = text.into();
            c.standing.status = status;
            let patches = s.bible().unwrap().unwrap().create_character(c).unwrap();
            run(&mut s, "bible.apply", json!({"patches": patches}));
        }
        let drawn = |s: &mut Session, extra: Value| -> String {
            let job = crate::cmd::theatre::pdf_job(s, &extra).unwrap();
            scriptcraft_pdf::printed_lines(&job.layout, &job.pages, &job.extras).concat().concat()
        };
        let default = run(&mut s, "document.export", json!({"format": "pdf", "dryRun": true}))["report"].clone();
        assert_eq!(count(&default, "castDescriptionsFromBible"), 1, "an empty description prints nothing, a hypothesis is left out");
        let left = item(&default, "castDescriptionsLeftOut").unwrap();
        assert_eq!(
            (left["count"].clone(), left["detail"].clone(), left["severity"].clone()),
            (json!(1), json!(["ARMAND (hypothesis)"]), json!("info"))
        );
        assert!(item(&default, "castDescriptionsNotCanonical").is_none());
        let page = drawn(&mut s, json!({}));
        assert!(page.contains("Une femme du monde.") && !page.contains("Peut-etre son neveu."), "the cast page: {page}");
        assert_eq!(run(&mut s, "theatre.cast", json!({}))["cast"][1]["description"], "", "theatre.cast says what the cast page prints");

        let all = run(&mut s, "document.export", json!({"format": "pdf", "dryRun": true, "castDescriptions": "all"}))["report"].clone();
        assert_eq!(count(&all, "castDescriptionsFromBible"), 2);
        let other = item(&all, "castDescriptionsNotCanonical").unwrap();
        assert_eq!((other["count"].clone(), other["detail"].clone()), (json!(1), json!(["ARMAND (hypothesis)"])));
        assert!(item(&all, "castDescriptionsLeftOut").is_none());
        assert!(drawn(&mut s, json!({"castDescriptions": "all"})).contains("Peut-etre son neveu."));
        assert_eq!(run(&mut s, "theatre.cast", json!({"castDescriptions": "all"}))["cast"][1]["description"], "Peut-etre son neveu.");

        let render = |s: &mut Session, extra: Value| run(s, "print.render", extra)["data"].clone();
        assert_ne!(render(&mut s, json!({})), render(&mut s, json!({"castDescriptions": "all"})), "the Print window prints the same cast page");
        let file = d.path().join("cast.pdf");
        let written = run(&mut s, "file.exportPdf", json!({"path": file.to_str().unwrap()}));
        assert_eq!(written["report"], default, "the real export reports what the dry run did");
    }
}
