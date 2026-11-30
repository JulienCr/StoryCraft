//! Gate S1 (SC-018), criterion 1: a whole play written, saved as a project and reopened, offline.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use serde_json::{Value, json};
use storycraft_bible::{CanonStatus, Character};

use crate::Session;
use crate::tests_annotation::{block, create, notes, reopen, run, session};

/// Appends one paragraph of `element` holding `text` after the one the caret is in.
fn write(s: &mut Session, element: &str, text: &str) {
    if s.script.paras.iter().any(|p| !p.text.is_empty()) {
        run(s, "text.enter", json!({}));
    }
    run(s, "element.set", json!({"element": element}));
    run(s, "text.insert", json!({"text": text}));
}

/// The play: two acts, three scenes, a stage direction before each speech and one inside.
fn write_the_play(s: &mut Session) {
    run(s, "template.apply", json!({"template": "theatre-fr"}));
    run(s, "title.set", json!({"fields": {"title": "Le Bal", "author": "A. Auteur"}}));
    write(s, "sceneHeading", "SC\u{c8}NE 1.");
    write(s, "action", "Un salon, le soir. Une porte au fond.");
    write(s, "character", "LA COMTESSE");
    write(s, "parenthetical", "\u{e0} Armand");
    write(s, "dialogue", "Quelle chaleur ce soir.");
    write(s, "character", "ARMAND");
    write(s, "dialogue", "Madame la Comtesse.");
    write(s, "action", "Elle sort.");
    write(s, "sceneHeading", "SC\u{c8}NE 2.");
    write(s, "action", "Le jardin.");
    write(s, "character", "ARMAND");
    write(s, "dialogue", "Enfin seul.");
    write(s, "sceneHeading", "SC\u{c8}NE 1.");
    write(s, "action", "Plus tard, dans le salon.");
    write(s, "character", "LA COMTESSE");
    write(s, "dialogue", "O\u{f9} est-il pass\u{e9}\u{a0}?");
    run(s, "structure.add", json!({"kind": "act", "title": "ACTE I.", "before": 0}));
    run(s, "structure.add", json!({"kind": "act", "title": "ACTE II.", "before": 2}));
}

fn character(id: &str, name: &str, aliases: &[&str], description: &str) -> Character {
    let mut c = Character::new(id, name);
    c.aliases = aliases.iter().map(|a| (*a).to_string()).collect();
    c.description = description.into();
    c.standing.status = CanonStatus::Canonical;
    c
}

/// The cast in the bible, a scene sheet, a note in the text, a scene note and a block note.
fn add_the_bible_and_the_notes(s: &mut Session) {
    for c in [character("c-comtesse", "La Comtesse", &["Madame"], "Une femme du monde."), character("c-armand", "Armand", &[], "Son neveu.")] {
        let patches = s.bible().unwrap().unwrap().create_character(c).unwrap();
        run(s, "bible.apply", json!({"patches": patches}));
    }
    let first_scene = block(s, 0);
    run(
        s,
        "scene.setSheet",
        json!({"scene": first_scene, "status": "written", "objective": "Faire entrer Armand", "extra_characters": ["c-armand"]}),
    );
    run(s, "note.add", json!({"text": "dire plus bas", "anchor": {"para": 4, "off": 0}, "focus": {"para": 4, "off": 6}}));
    create(s, json!({"kind": "scene", "scene": first_scene}), "Revoir le rythme de la sc\u{e8}ne");
    let on_speech = block(s, 4);
    create(s, json!({"kind": "block", "block": on_speech}), "Couper la deuxi\u{e8}me phrase");
}

/// Everything an author can see of the play and its side data, read back from a session.
fn what_the_author_sees(s: &mut Session) -> Value {
    let paras: Vec<Value> = s
        .script
        .paras
        .iter()
        .map(|p| json!({"id": p.id.map(|i| i.to_string()), "element": format!("{:?}", p.element), "text": p.text, "notes": p.notes.len()}))
        .collect();
    let acts: Vec<String> = s.script.structure_points().iter().map(|(_, p)| p.title.clone()).collect();
    let scenes: Vec<String> = s.script.scenes().iter().map(|sc| sc.heading.clone()).collect();
    let bible = s.bible().unwrap().unwrap();
    let characters: Vec<Value> = ["c-comtesse", "c-armand"]
        .iter()
        .filter_map(|id| bible.character(id))
        .map(|c| json!({"name": c.name, "aliases": c.aliases, "description": c.description, "canon": format!("{:?}", c.standing.status)}))
        .collect();
    let sheets = s.scene_sheets().unwrap().unwrap();
    let sheets: Vec<Value> =
        sheets.iter().map(|(id, x)| json!({"scene": id, "status": x.status_text(), "objective": x.objective, "extra": x.extra_characters})).collect();
    let project_notes: Vec<Value> =
        notes(s).iter().map(|v| json!({"text": v.note.text, "state": format!("{:?}", v.state), "para": v.para, "scene": v.scene_id})).collect();
    json!({
        "paras": paras, "acts": acts, "scenes": scenes, "characters": characters, "sheets": sheets, "projectNotes": project_notes,
        "theatre": s.script.settings.theatre.map(|t| format!("{t:?}")), "paper": format!("{:?}", s.script.settings.page.paper),
        "title": s.script.title.title, "cast": run(s, "theatre.cast", json!({})),
        "printedPages": run(s, "print.pages", json!({}))["pages"],
    })
}

/// No AI row and no collaboration session: nothing in the scenario could have opened a connection.
fn assert_offline(s: &mut Session) {
    assert_eq!(s.collab.status()["role"], "off");
    for table in [crate::cmd::ai::T_PROPOSALS, crate::cmd::ai::T_DECISIONS, crate::cmd::ai::T_AUDIT, crate::cmd::ai::T_POLICY] {
        assert!(s.side_rows(table).unwrap().unwrap().is_empty(), "{table} holds a row: the AI was reached");
    }
}

#[test]
fn a_play_written_by_commands_comes_back_whole_from_its_saved_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(dir.path());
    write_the_play(&mut s);
    let root: PathBuf = dir.path().join("Bal.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    add_the_bible_and_the_notes(&mut s);
    run(&mut s, "file.save", json!({}));
    let written = what_the_author_sees(&mut s);
    assert_offline(&mut s);

    assert_eq!(written["acts"], json!(["ACTE I.", "ACTE II."]));
    assert_eq!(written["scenes"], json!(["SC\u{c8}NE 1.", "SC\u{c8}NE 2.", "SC\u{c8}NE 1."]));
    assert_eq!((written["theatre"].clone(), written["paper"].clone()), (json!("Centered"), json!("A4")));
    assert_eq!(written["cast"]["bible"], true, "the cast page reads the bible");
    assert_eq!(written["cast"]["cast"][0], json!({"name": "LA COMTESSE", "description": "Une femme du monde."}));
    assert_eq!(written["printedPages"], json!(["title", "cast", "1", "2"]), "title page, cast page, then one page per act");
    let kinds: Vec<&str> = written["paras"].as_array().unwrap().iter().map(|p| p["element"].as_str().unwrap()).collect();
    assert_eq!(kinds[..5], ["SceneHeading", "Action", "Character", "Parenthetical", "Dialogue"], "stage directions are kept apart from speech");
    assert_eq!(written["paras"][3]["text"], "(\u{e0} Armand)");
    assert_eq!(written["paras"][4]["notes"], 1, "the note in the text sits on the speech");
    assert_eq!((written["sheets"].as_array().unwrap().len(), written["projectNotes"].as_array().unwrap().len()), (1, 2));

    run(&mut s, "project.close", json!({}));
    let mut again = reopen(dir.path(), &root, json!({}));
    assert_eq!(what_the_author_sees(&mut again), written, "ids, text, acts, cast, sheet and notes all came back");
    assert_offline(&mut again);
}

#[test]
fn a_play_written_with_sections_is_converted_by_one_click_and_the_project_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("femmes.fountain");
    let play = "Title: Les Femmes\n\n# ACTE I.\n\n## SC\u{c8}NE I.\n\nARNOLPHE\nEh bien, nous voici.\n\n## SC\u{c8}NE II.\n\nAGN\u{c8}S\nMe voici.\n\n# ACTE II.\n\n## SC\u{c8}NE I.\n\nUn salon.\n";
    std::fs::write(&file, play).unwrap();
    let mut s = session(dir.path());
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    assert!(s.script.scenes().is_empty(), "sections are not scenes until the author asks");
    let root = dir.path().join("Femmes.storycraft");
    run(&mut s, "project.create", json!({"path": root.to_str().unwrap()}));
    run(&mut s, "structure.sectionsToScenes", json!({}));
    assert_eq!(s.script.scenes().len(), 3);
    let second = block(&s, s.script.scenes()[1].para);
    run(&mut s, "scene.setSheet", json!({"scene": second, "objective": "Agn\u{e8}s se montre"}));
    create(&mut s, json!({"kind": "scene", "scene": second}), "Rel\u{e8}ve de la sc\u{e8}ne I");
    run(&mut s, "file.save", json!({}));
    let before = what_the_author_sees_of_sections(&mut s);
    assert_eq!(before["acts"], json!(["ACTE I.", "ACTE II."]));
    assert_eq!(before["sheets"].as_array().unwrap().len() + before["notes"].as_array().unwrap().len(), 2);
    assert_offline(&mut s);

    run(&mut s, "project.close", json!({}));
    let mut again = reopen(dir.path(), &root, json!({}));
    assert_eq!(again.script.scenes().len(), 3, "the headings made from the sections are in the saved script");
    assert_eq!(what_the_author_sees_of_sections(&mut again), before, "scene ids, acts, sheet and note all came back");
    assert_offline(&mut again);
}

/// Scenes, acts, the sheet and the note, each reached through the scene's id.
fn what_the_author_sees_of_sections(s: &mut Session) -> Value {
    let scenes: Vec<Value> =
        s.script.scenes().iter().map(|sc| json!({"heading": sc.heading, "id": s.script.paras[sc.para].id.map(|i| i.to_string())})).collect();
    let acts: Vec<String> = s.script.structure_points().iter().map(|(_, p)| p.title.clone()).collect();
    let sheets: Vec<Value> = s.scene_sheets().unwrap().unwrap().iter().map(|(id, x)| json!({"scene": id, "objective": x.objective})).collect();
    let on_scene: Vec<Value> =
        notes(s).iter().map(|v| json!({"text": v.note.text, "state": format!("{:?}", v.state), "scene": v.scene_id})).collect();
    json!({"scenes": scenes, "acts": acts, "sheets": sheets, "notes": on_scene, "paras": s.script.paras.iter().map(|p| p.text.clone()).collect::<Vec<_>>()})
}

/// The page boxes of a PDF, in points, in the order the file lists them.
fn media_boxes(pdf: &[u8]) -> Vec<Vec<f32>> {
    let text = String::from_utf8_lossy(pdf);
    text.match_indices("/MediaBox")
        .filter_map(|(at, _)| {
            let rest = text[at + "/MediaBox".len()..].trim_start().strip_prefix('[')?;
            Some(rest.split(']').next()?.split_whitespace().filter_map(|t| t.parse().ok()).collect())
        })
        .collect()
}

/// The PDF file the export writes, and what each of its sheets draws, line by line.
fn pdf_of(s: &mut Session) -> (Vec<u8>, Vec<Vec<String>>) {
    let bytes = crate::b64::decode(run(s, "document.export", json!({"format": "pdf"}))["data"].as_str().unwrap()).unwrap();
    let job = crate::cmd::theatre::pdf_job(s, &json!({})).unwrap();
    (bytes, scriptcraft_pdf::printed_lines(&job.layout, &job.pages, &job.extras))
}

#[test]
fn the_theatre_pdf_is_a4_and_opens_on_the_cast_page_while_the_film_pdf_is_letter() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = session(dir.path());
    write_the_play(&mut play);
    let (bytes, pages) = pdf_of(&mut play);
    let boxes = media_boxes(&bytes);
    assert_eq!(boxes.len(), 4, "title page, cast page, one page per act");
    assert!(boxes.iter().all(|b| b.len() == 4 && (b[2] - 595.276).abs() < 0.01 && (b[3] - 841.89).abs() < 0.01), "A4: {boxes:?}");
    let on = |page: usize, word: &str| pages[page].iter().any(|l| l.contains(word));
    assert!(on(0, "LE BAL") && on(0, "A. Auteur"), "page 1 is the title page: {:?}", pages[0]);
    assert!(on(1, "DISTRIBUTION") && on(1, "LA COMTESSE") && on(1, "ARMAND"), "page 2 is the cast page: {:?}", pages[1]);
    assert!(on(2, "ACTE I.") && on(2, "Quelle chaleur ce soir.") && !on(2, "ACTE II."), "act I sits on its own page: {:?}", pages[2]);
    assert!(on(3, "ACTE II.") && on(3, "est-il pass"), "act II starts a new page: {:?}", pages[3]);

    let (back, notes) = crate::io::parse_noted(&bytes, crate::io::Format::Pdf).unwrap();
    let read: Vec<(String, &str)> = back.paras.iter().map(|p| (format!("{:?}", p.element), p.text.as_str())).collect();
    for (element, text) in
        [("SceneHeading", "SC\u{c8}NE 2."), ("Action", "Un salon, le soir. Une porte au fond."), ("Character", "ARMAND"), ("Dialogue", "Enfin seul.")]
    {
        assert!(read.contains(&(element.to_string(), text)), "{element} {text} is not in the text of the PDF file: {read:?}");
    }
    assert!(read.iter().any(|(_, t)| *t == "ACTE II."), "the second act is in the file: {read:?}");
    assert!(notes.iter().any(|n| n.contains("1 cast page skipped")), "the importer found the cast page in the file: {notes:?}");

    let src = "Title: Nuit\n\nINT. CUISINE - NUIT\n\nMarta verse le caf\u{e9}.\n\nMARTA\nIl est t\u{f4}t\u{a0}?\n";
    let mut film = Session::new(scriptcraft_fountain::parse(src));
    let (bytes, pages) = pdf_of(&mut film);
    let boxes = media_boxes(&bytes);
    assert!(boxes.len() >= 2 && boxes.iter().all(|b| *b == [0.0, 0.0, 612.0, 792.0]), "US Letter: {boxes:?}");
    assert!(pages[0].iter().any(|l| l.contains("NUIT")) && pages[1].iter().any(|l| l.contains("INT. CUISINE - NUIT")), "{pages:?}");
    let (back, _) = crate::io::parse_noted(&bytes, crate::io::Format::Pdf).unwrap();
    let read: Vec<&str> = back.paras.iter().map(|p| p.text.as_str()).collect();
    assert!(read.iter().any(|t| t.contains("CUISINE")) && read.iter().any(|t| t.contains("verse le caf")), "the file's own text: {read:?}");
}
