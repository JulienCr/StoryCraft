//! Script versions in a session (SC-034b): the list, the comparison of kept texts and of the unsaved
//! draft, naming, and the rule that an agent never reads an old text.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use scriptcraft_doc::Pos;
use serde_json::{Value, json};

use crate::tests_project::{dir, project_from, run, write_story};
use crate::{CmdError, Selection, Session};

fn type_at(s: &mut Session, para: usize, text: &str) {
    let end = s.script.paras[para].text.len();
    s.sel = Selection::caret(Pos::new(para, end));
    run(s, "text.insert", json!({"text": text}));
}

fn project(d: &Path) -> (Session, std::path::PathBuf) {
    let file = write_story(d);
    project_from(d, &file)
}

fn list(s: &mut Session) -> Vec<Value> {
    run(s, "version.list", json!({}))["versions"].as_array().unwrap().clone()
}

fn id_of(row: &Value) -> i64 {
    row["id"].as_i64().expect("a kept version has an id")
}

#[test]
fn comparing_a_stored_version_reads_the_blob_not_the_live_script() {
    let d = dir();
    let (mut s, _) = project(d.path());
    let first = id_of(&list(&mut s)[0]);
    type_at(&mut s, 1, " Steam rises.");
    run(&mut s, "file.save", json!({}));
    let second = id_of(&list(&mut s)[0]);
    assert_ne!(first, second);

    let stored = json!({"a": {"version": first}, "b": {"version": second}});
    let before = run(&mut s, "version.compare", stored.clone());
    assert_eq!((before["changed"].clone(), before["added"].clone(), before["removed"].clone()), (json!(1), json!(0), json!(0)), "{before}");
    assert!(before["diffs"][0]["text"].as_str().unwrap().ends_with("Steam rises."));

    // The live script moves on; two stored texts do not.
    run(&mut s, "select.all", json!({}));
    run(&mut s, "text.delete", json!({}));
    type_at(&mut s, 0, "Nothing is left of the story.");
    assert_eq!(run(&mut s, "version.compare", stored), before, "a comparison of two kept texts does not read the live script");

    // The draft is the newer side: what was typed since shows as added, what is gone as removed.
    let against_draft = run(&mut s, "version.compare", json!({"a": {"version": second}}));
    assert_eq!(against_draft["newer"]["kind"], "draft");
    assert_eq!(against_draft["older"]["id"], second);
    assert_eq!(against_draft["swapped"], false);
    assert!(against_draft["removed"].as_u64().unwrap() >= 14, "{against_draft}");
    assert!(
        against_draft["diffs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["text"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("Nothing is left of the story.")) && x["kind"] != "removed")
    );
}

#[test]
fn the_older_text_is_the_older_side_whatever_the_order_of_the_arguments() {
    let d = dir();
    let (mut s, _) = project(d.path());
    let first = id_of(&list(&mut s)[0]);
    type_at(&mut s, 2, " A new sentence.");
    run(&mut s, "file.save", json!({}));
    let second = id_of(&list(&mut s)[0]);
    let forward = run(&mut s, "version.compare", json!({"a": {"version": first}, "b": {"version": second}}));
    let backward = run(&mut s, "version.compare", json!({"a": {"version": second}, "b": {"version": first}}));
    assert_eq!((forward["swapped"].clone(), backward["swapped"].clone()), (json!(false), json!(true)));
    assert_eq!((&forward["older"], &forward["newer"]), (&backward["older"], &backward["newer"]));
    assert_eq!(forward["older"]["id"], first);
    assert_eq!(forward["diffs"], backward["diffs"]);
    assert_eq!(
        forward["diffs"][0]["pieces"].as_array().unwrap().iter().filter(|p| p["op"] == "added").count(),
        1,
        "the sentence was added, not removed"
    );

    type_at(&mut s, 2, " Tail.");
    let r = run(&mut s, "version.compare", json!({"a": {"version": second}, "b": "draft"}));
    assert_eq!((r["added"].clone(), r["removed"].clone(), r["changed"].clone()), (json!(0), json!(0), json!(1)), "{r}");
    assert!(r["diffs"][0]["pieces"].as_array().unwrap().iter().any(|p| p["op"] == "added" && p["text"].as_str().unwrap().contains("Tail.")));
    assert!(s.run("version.compare", &json!({"a": "draft", "b": "draft"})).is_err(), "a draft against itself is no comparison");
}

#[test]
fn the_list_shows_checkpoints_a_named_version_and_whether_the_draft_has_unsaved_changes() {
    let d = dir();
    let (mut s, _) = project(d.path());
    let listed = run(&mut s, "version.list", json!({}));
    assert_eq!(listed["draft"]["dirty"], false);
    let rows = listed["versions"].as_array().unwrap();
    assert_eq!(
        (rows.len(), rows[0]["kind"].clone(), rows[0]["textKept"].clone(), rows[0]["pinned"].clone()),
        (1, json!("checkpoint"), json!(true), json!(false))
    );
    assert_eq!(rows[0]["revision"], 1);

    type_at(&mut s, 1, " Extra.");
    assert_eq!(run(&mut s, "version.list", json!({}))["draft"]["dirty"], true);
    let made = run(&mut s, "version.save", json!({"label": "  Before the table read  "}));
    assert_eq!(made["version"]["kind"], "manual");
    assert_eq!(made["version"]["label"], "Before the table read");
    assert_eq!(made["version"]["pinned"], true);
    assert_eq!(made["version"]["revision"], 2, "the unsaved draft was saved first");
    assert!(!s.dirty);

    let rows = list(&mut s);
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(rows.iter().filter(|r| r["kind"] == "manual").count(), 1);
    assert_eq!(rows.iter().filter(|r| r["kind"] == "checkpoint").count(), 2);
    let newest = rows.iter().map(|r| r["takenAt"].as_i64().unwrap()).collect::<Vec<_>>();
    assert!(newest.windows(2).all(|w| w[0] >= w[1]), "newest first: {newest:?}");

    let manual = id_of(rows.iter().find(|r| r["kind"] == "manual").unwrap());
    let vs_draft = run(&mut s, "version.compare", json!({"a": {"version": manual}}));
    assert_eq!(
        (vs_draft["changed"].clone(), vs_draft["added"].clone(), vs_draft["removed"].clone()),
        (json!(0), json!(0), json!(0)),
        "the draft is the saved text"
    );
    assert_eq!(vs_draft["older"]["label"], "Before the table read");

    let renamed = run(&mut s, "version.label", json!({"version": manual, "label": "Table read"}));
    assert_eq!(renamed["version"]["label"], "Table read");
    let cleared = run(&mut s, "version.label", json!({"version": manual, "label": null}));
    assert!(cleared["version"]["label"].is_null());
    assert!(s.run("version.label", &json!({"version": manual, "label": ""})).is_ok(), "an empty name clears it");
    assert!(s.run("version.label", &json!({"version": 9999, "label": "x"})).is_err());
    assert!(s.run("version.save", &json!({"label": 3})).is_err());
}

#[test]
fn a_text_that_was_not_kept_is_listed_and_refuses_to_compare() {
    let d = dir();
    let (mut s, root) = project(d.path());
    type_at(&mut s, 1, " Second.");
    run(&mut s, "file.save", json!({}));
    type_at(&mut s, 1, " Third.");
    run(&mut s, "file.save", json!({}));
    run(&mut s, "project.close", json!({}));
    drop(s);

    // Revision 1 predates versions (no row), revision 2 had its text pruned (row says so).
    let conn = rusqlite::Connection::open(root.join("storycraft.sqlite")).unwrap();
    conn.execute("DROP TRIGGER script_versions_never_deleted", []).unwrap();
    conn.execute("DELETE FROM script_versions WHERE revision = 1", []).unwrap();
    conn.execute("UPDATE script_versions SET text_kept = 0 WHERE revision = 2", []).unwrap();
    let first: String = conn.query_row("SELECT text_sha256 FROM revisions WHERE revision = 1", [], |r| r.get(0)).unwrap();
    drop(conn);
    std::fs::remove_file(root.join("versions").join(&first[..2]).join(&first)).unwrap();
    let mut s = Session::new(Default::default());
    s.autosave_dir = Some(d.path().join("data"));
    run(&mut s, "file.open", json!({"path": root.to_str().unwrap()}));

    let rows = list(&mut s);
    let by_revision = |n: i64| rows.iter().find(|r| r["revision"] == n).unwrap().clone();
    let (one, two, three) = (by_revision(1), by_revision(2), by_revision(3));
    assert_eq!((one["kind"].clone(), one["id"].clone(), one["textKept"].clone()), (json!("revision"), Value::Null, json!(false)));
    assert_eq!((two["kind"].clone(), two["textKept"].clone()), (json!("checkpoint"), json!(false)));
    assert_eq!(three["textKept"], true);
    assert_eq!(rows.len(), 3);

    let err = s.run("version.compare", &json!({"a": {"revision": 1}})).unwrap_err();
    assert!(matches!(&err, CmdError::Failed(m) if m.contains("was not kept")), "{err}");
    let err = s.run("version.compare", &json!({"a": {"version": id_of(&two)}})).unwrap_err();
    assert!(matches!(&err, CmdError::Failed(m) if m.contains("was not kept")), "{err}");
    // The revision of a text that is still kept compares through its hash, with or without a row.
    let r = run(&mut s, "version.compare", json!({"a": {"revision": 3}}));
    assert_eq!(r["changed"], 0);
    assert!(s.run("version.compare", &json!({"a": {"revision": 99}})).is_err());
    assert!(s.run("version.compare", &json!({"a": {"version": 99}})).is_err());
    assert!(s.run("version.compare", &json!({"a": 3})).is_err());

    // A text whose file went missing is reported as not kept, even though its row says it is.
    let third: String = rusqlite::Connection::open(root.join("storycraft.sqlite"))
        .unwrap()
        .query_row("SELECT text_sha256 FROM revisions WHERE revision = 3", [], |r| r.get(0))
        .unwrap();
    std::fs::remove_file(root.join("versions").join(&third[..2]).join(&third)).unwrap();
    let rows = list(&mut s);
    assert_eq!(rows.iter().filter(|r| r["textKept"] == true).count(), 0, "{rows:?}");
    assert!(s.run("version.compare", &json!({})).is_err());
}

#[test]
fn version_commands_need_a_project_and_are_for_the_author_only() {
    let d = dir();
    let file = write_story(d.path());
    let mut s = Session::new(Default::default());
    run(&mut s, "file.open", json!({"path": file.to_str().unwrap()}));
    for (id, params) in [
        ("version.list", json!({})),
        ("version.compare", json!({"a": {"version": 1}})),
        ("version.save", json!({})),
        ("version.label", json!({"version": 1, "label": "x"})),
        ("version.restore", json!({"versionId": 1})),
        ("version.pin", json!({"version": 1, "pinned": true})),
        ("version.planPrune", json!({"versionIds": [1]})),
        ("version.prune", json!({"plan": {}})),
    ] {
        assert!(matches!(s.run(id, &params), Err(CmdError::Disabled(_))), "{id} without a project");
        assert!(crate::cmd::is_human_only(id), "{id} is reserved to the person at the keyboard");
    }
    let listed = s.registry.describe(None);
    let humans: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["humanOnly"] == true)
        .filter_map(|c| c["id"].as_str())
        .filter(|id| id.starts_with("version."))
        .collect();
    assert_eq!(humans.len(), 8, "{humans:?}");
}

#[test]
fn a_five_thousand_paragraph_version_compares_with_the_draft_and_reports_the_real_changes() {
    let d = dir();
    let mut text = String::from("Title: Long\n\n");
    for i in 0..420 {
        text.push_str(&format!("INT. LIEU {i} - JOUR\n\nUn long paragraphe d'action pour la scene {i}, avec sa lumiere.\n\n"));
        for k in 0..5 {
            text.push_str(&format!("PERSONNAGE {i} {k}\nReplique numero {i}.{k} : il faut continuer a ecrire.\n\n"));
        }
    }
    let file = d.path().join("long.fountain");
    std::fs::write(&file, text).unwrap();
    let (mut s, _) = project_from(d.path(), &file);
    assert!(s.script.paras.len() >= 5000, "{}", s.script.paras.len());
    let kept = id_of(&list(&mut s)[0]);
    let scenes: Vec<usize> = (0..10).map(|k| 3 + (k * 40 + 5) * 12).collect();
    for &p in &scenes {
        assert_eq!(s.script.paras[p].element, scriptcraft_doc::Element::Dialogue, "paragraph {p}");
        type_at(&mut s, p, " Revu.");
    }
    let r = run(&mut s, "version.compare", json!({"a": {"version": kept}}));
    assert_eq!(
        (r["changed"].clone(), r["added"].clone(), r["removed"].clone(), r["moved"].clone()),
        (json!(10), json!(0), json!(0), json!(0)),
        "{} diffs",
        r["diffs"].as_array().unwrap().len()
    );
    assert!(r.get("coarse").is_none());
    assert_eq!(r["scenes"].as_array().unwrap().len(), 10);
}

#[test]
fn a_stored_text_is_read_in_the_encoding_of_its_file() {
    use storycraft_fountain_src::Encoding;
    let latin1 = b"INT. CAF\xc9 - JOUR\n\nElle sourit.\n";
    assert!(crate::project_file::versions::parse_stored(latin1, None).is_ok(), "falls back to a legacy reading rather than refusing the text");
    let by_hint = crate::project_file::versions::parse_stored(latin1, Some(Encoding::Latin1)).unwrap();
    assert!(by_hint.paras.iter().any(|p| p.text.contains('\u{c9}')));
    let utf8 = "INT. CAF\u{c9} - JOUR\n\nElle sourit.\n".as_bytes();
    assert!(
        crate::project_file::versions::parse_stored(utf8, Some(Encoding::Latin1)).unwrap().paras.iter().any(|p| p.text.contains("CAF\u{c9}")),
        "UTF-8 first"
    );
}

#[test]
fn a_named_version_forwards_the_answer_to_the_save_it_needs() {
    let d = dir();
    let (mut s, _) = project(d.path());
    run(&mut s, "track.toggle", json!({"on": true}));
    type_at(&mut s, 1, " Steam rises.");
    assert!(s.run("version.save", &json!({"label": "Kept"})).is_err(), "the save asks before dropping the tracked changes");
    let made = run(&mut s, "version.save", json!({"label": "Kept", "allowNative": true}));
    assert_eq!(made["version"]["label"], "Kept");
    assert!(!s.dirty);
}
