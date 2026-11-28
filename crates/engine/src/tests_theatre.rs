//! The French theatre profile through the command registry: the speech layout, the print options,
//! and the setting's round trip through projects and `.fountain` files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use scriptcraft_doc::{Element, Para, Script, TheatreStyle};
use scriptcraft_layout::LineKind;
use serde_json::{Value, json};
use storycraft_bible::{Bible, Character};

use crate::Session;
use crate::fountain_file::Pending;

const PLAY: &str = "INT. SALON - NUIT\n\nLA COMTESSE\nQuelle chaleur ce soir.\n\nARMAND\nMadame la Comtesse.\n\nCOMTESSE\nEnfin.\n";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn play() -> Session {
    let mut s = Session::new(
        Script::from_paras(vec![
            Para::new(Element::SceneHeading, "SC\u{c8}NE 1"),
            Para::new(Element::Character, "LA COMTESSE"),
            Para::new(Element::Dialogue, "Quelle chaleur ce soir."),
            Para::new(Element::Character, "ARMAND"),
            Para::new(Element::Dialogue, "Madame la Comtesse."),
        ])
        .unwrap(),
    );
    run(&mut s, "template.apply", json!({"template": "theatre-fr"}));
    s
}

/// The row (`y`) of each body line of paragraph `para`.
fn rows(s: &mut Session, para: usize) -> Vec<f32> {
    s.layout().pages.iter().flat_map(|p| &p.lines).filter(|x| x.kind == LineKind::Body && x.para == Some(para)).map(|x| x.y).collect()
}

#[test]
fn the_speech_layout_is_chosen_per_document_and_changes_the_page() {
    let mut s = Session::new(Script::new());
    assert_eq!(run(&mut s, "theatre.get", json!({}))["profile"], false);
    let err = s.run("theatre.setStyle", &json!({"style": "inline"})).unwrap_err();
    assert!(err.to_string().contains("not a theatre document"), "{err}");

    let mut s = play();
    let got = run(&mut s, "theatre.get", json!({}));
    assert_eq!((got["profile"].clone(), got["style"].clone()), (json!(true), json!("centered")));
    assert_eq!(s.script.settings.page.paper, scriptcraft_doc::Paper::A4);
    assert_eq!(run(&mut s, "template.current", json!({}))["id"], "theatre-fr");
    let (cue, said) = (rows(&mut s, 1)[0], rows(&mut s, 2)[0]);
    assert!(said > cue, "centred: the speech is under the name");

    run(&mut s, "theatre.setStyle", json!({"style": "inline"}));
    assert_eq!(rows(&mut s, 2)[0], rows(&mut s, 1)[0], "inline: the name and the speech share one row");
    assert!(s.run("theatre.setStyle", &json!({"style": "gothic"})).is_err());
    assert_eq!(s.script.settings.theatre, Some(TheatreStyle::Inline), "a refused style changes nothing");

    assert!(s.undo());
    assert_eq!(s.script.settings.theatre, Some(TheatreStyle::Centered));
    assert!(rows(&mut s, 2)[0] > rows(&mut s, 1)[0], "undo puts the layout back");
    run(&mut s, "template.apply", json!({"template": "feature"}));
    assert_eq!(run(&mut s, "theatre.get", json!({}))["profile"], false);
}

#[test]
fn the_print_options_add_the_cast_page_and_highlight_a_role() {
    let mut s = play();
    s.script.title.title = "Le Bal".into();
    assert_eq!(run(&mut s, "print.pages", json!({}))["pages"], json!(["title", "cast", "1"]));
    assert_eq!(run(&mut s, "print.pages", json!({"castPage": false}))["pages"], json!(["title", "1"]));
    assert_eq!(run(&mut s, "print.pages", json!({"from": 1, "titlePage": false}))["pages"], json!(["cast", "1"]));
    assert!(s.run("print.pages", &json!({"from": 2, "titlePage": false})).is_err(), "nothing is left after the only page");
    let plain = run(&mut s, "print.render", json!({"castPage": false}));
    let cast = run(&mut s, "print.render", json!({}));
    let actor = run(&mut s, "print.render", json!({"role": "armand"}));
    let bytes = |v: &Value| v["bytes"].as_u64().unwrap();
    assert!(bytes(&cast) > bytes(&plain), "the cast page is in the PDF");
    assert_ne!(actor["data"], cast["data"], "the highlight changes the page");
    assert_eq!(actor["pages"], cast["pages"]);

    let mut film = Session::sample();
    assert!(!run(&mut film, "print.pages", json!({}))["pages"].as_array().unwrap().iter().any(|p| p == "cast"));
    let unmarked = run(&mut film, "print.render", json!({}));
    assert_eq!(unmarked["data"], run(&mut film, "print.render", json!({"castPage": true}))["data"], "a film script has no cast page to ask for");
}

#[test]
fn cast_entries_come_from_cues_without_a_project() {
    let mut s = play();
    let v = run(&mut s, "theatre.cast", json!({}));
    assert_eq!(v["bible"], false);
    assert_eq!(v["cast"], json!([{"name": "LA COMTESSE", "description": ""}, {"name": "ARMAND", "description": ""}]));
}

fn project_of(dir: &Path, style: Option<&str>) -> (Session, PathBuf) {
    let file = dir.join("play.fountain");
    std::fs::write(&file, PLAY).unwrap();
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(dir.join("data"));
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    if let Some(style) = style {
        run(&mut s, "template.apply", json!({"template": "theatre-fr"}));
        run(&mut s, "theatre.setStyle", json!({"style": style}));
    }
    let root = dir.join("Play.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    (s, root)
}

fn reopen(dir: &Path, root: &Path) -> Session {
    let mut s = Session::new(Script::new());
    s.autosave_dir = Some(dir.join("data"));
    run(&mut s, "file.open", json!({"path": root.to_str().unwrap()}));
    s
}

fn stored(s: &Session) -> Option<Value> {
    let link = s.project.as_ref().unwrap();
    link.side_row(crate::project_file::T_DOC_SETTINGS, &link.doc_id()).unwrap()
}

#[test]
fn a_projects_theatre_style_survives_save_close_and_reopen() {
    let d = tempfile::tempdir().unwrap();
    let (mut s, root) = project_of(d.path(), Some("inline"));
    assert_eq!(stored(&s), Some(json!({"theatre": "inline"})), "creating the project stores the profile");
    run(&mut s, "theatre.setStyle", json!({"style": "stacked"}));
    assert!(s.dirty, "changing the layout makes the save write");
    run(&mut s, "file.save", json!({}));
    assert_eq!(stored(&s), Some(json!({"theatre": "stacked"})));
    run(&mut s, "spell.setLanguage", json!({"lang": "en"}));
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));

    let mut t = reopen(d.path(), &root);
    assert_eq!(t.script.settings.theatre, Some(TheatreStyle::Stacked));
    assert_eq!(t.script.settings.spell_lang, "en", "both settings share the row");
    assert_eq!(t.script.settings.page.paper, scriptcraft_doc::Paper::A4, "the profile's paper and formats come back with it");
    assert_eq!(t.script.settings.elements.get(Element::Character).align, scriptcraft_doc::Align::Left);
    assert!(!t.dirty, "reading the stored profile is not an edit");
    let cue = t.layout().pages[0].lines.iter().find(|x| x.element == Some(Element::Character)).unwrap().clone();
    assert!(cue.spans.iter().all(|sp| sp.style.bold) && !cue.spans.is_empty(), "stacked names are bold again");

    run(&mut t, "theatre.setStyle", json!({"style": "centered"}));
    assert!(t.undo());
    run(&mut t, "file.save", json!({}));
    run(&mut t, "project.close", json!({}));
    assert_eq!(reopen(d.path(), &root).script.settings.theatre, Some(TheatreStyle::Stacked), "the undone change is not stored");
}

#[test]
fn a_film_project_stores_no_theatre_row_and_a_plain_play_is_not_custom_settings() {
    let d = tempfile::tempdir().unwrap();
    let (s, _) = project_of(d.path(), None);
    assert_eq!(stored(&s), None);
    let native = storycraft_fountain_src::native_fields(&play().script);
    assert!(native.theatre && !native.settings_customized, "{native:?}");
    let mut tweaked = play();
    run(&mut tweaked, "page.set", json!({"paper": "letter"}));
    assert!(storycraft_fountain_src::native_fields(&tweaked.script).settings_customized);
}

#[test]
fn a_fountain_save_reports_the_theatre_layout_as_a_loss_and_a_project_save_does_not() {
    let d = tempfile::tempdir().unwrap();
    let mut s = play();
    let path = d.path().join("play.fountain");
    let err = s.run("file.save", &json!({"path": path.to_str().unwrap()})).unwrap_err();
    assert!(err.to_string().contains("a theatre layout"), "{err}");
    assert!(matches!(&s.pending, Some(Pending::NativeFields { native, .. }) if native.theatre && !native.settings_customized));
    run(&mut s, "file.save", json!({"path": path.to_str().unwrap(), "allowNative": true}));

    let (mut p, root) = project_of(d.path(), Some("centered"));
    run(&mut p, "theatre.setStyle", json!({"style": "inline"}));
    run(&mut p, "file.save", json!({}));
    assert!(p.pending.is_none(), "the project keeps the profile itself");
    assert!(root.exists());
}

#[test]
fn the_cast_uses_the_bible_names_descriptions_and_aliases() {
    let d = tempfile::tempdir().unwrap();
    let (mut s, _) = project_of(d.path(), Some("centered"));
    let mut countess = Character::new("c-comtesse", "La Comtesse");
    countess.description = "Une femme du monde.".into();
    countess.aliases = vec!["Comtesse".into()];
    let patches = Bible::empty().create_character(countess).unwrap();
    run(&mut s, "bible.apply", json!({"patches": patches}));
    let v = run(&mut s, "theatre.cast", json!({}));
    assert_eq!(v["bible"], true);
    assert_eq!(v["cast"][0], json!({"name": "LA COMTESSE", "description": "Une femme du monde."}));
    assert_eq!(v["cast"][1], json!({"name": "ARMAND", "description": ""}), "a cue the bible does not know keeps its cue");
    assert_eq!(v["cast"].as_array().unwrap().len(), 2, "COMTESSE is an alias of the same character: one role, once");
    let keys = crate::cmd::theatre::role_keys(&s, "Comtesse");
    assert!(keys.contains("LA COMTESSE") && keys.contains("COMTESSE"), "{keys:?}");
}

#[test]
fn every_pdf_path_prints_the_same_cast_pages_with_the_bible() {
    let d = tempfile::tempdir().unwrap();
    let (mut s, _) = project_of(d.path(), Some("centered"));
    let mut countess = Character::new("c-comtesse", "La Comtesse");
    countess.description = "Une femme du monde.".into();
    countess.aliases = vec!["Comtesse".into()];
    let patches = Bible::empty().create_character(countess).unwrap();
    run(&mut s, "bible.apply", json!({"patches": patches}));
    let printed = run(&mut s, "print.render", json!({}));
    let exported = run(&mut s, "document.export", json!({"format": "pdf"}));
    let file = d.path().join("out.pdf");
    run(&mut s, "file.exportPdf", json!({"path": file.to_str().unwrap()}));
    let on_disk = std::fs::read(&file).unwrap();
    assert_eq!(printed["data"], exported["data"], "print and document.export agree");
    assert_eq!(crate::b64::decode(printed["data"].as_str().unwrap()).unwrap(), on_disk, "so does file.exportPdf");
    let without_bible = scriptcraft_pdf::export(&s.script).unwrap();
    assert_ne!(on_disk, without_bible, "the cast comes from the bible, not from the cues alone");
    assert_eq!(printed["pages"], json!(["cast", "1"]));
}
