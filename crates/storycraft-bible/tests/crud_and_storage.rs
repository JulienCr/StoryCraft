//! Create, update, delete and restore through a real project store, and the uniqueness of names.

mod common;

use common::*;
use serde_json::json;
use storycraft_bible::*;
use storycraft_project::{Error as StoreError, OpenOptions, Project, SideClass};

#[test]
fn entities_round_trip_through_the_store_and_a_later_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = Bible::empty();

    let mut clara = character("c-clara", "Clara");
    clara.aliases = vec!["Clarou".into()];
    clara.description = "Pharmacienne".into();
    clara.arcs = vec!["Quitte la ville".into()];
    clara.extra.insert("age".into(), json!(34));
    let marc = character("c-marc", "Marc");
    for c in [clara, marc] {
        let patches = bible.create_character(c).unwrap();
        commit(&mut p, &mut bible, patches);
    }
    let mut cafe = Location::new("l-cafe", "Cafe du coin");
    cafe.setting = Some(Setting::Interior);
    let patches = bible.create_location(cafe).unwrap();
    commit(&mut p, &mut bible, patches);

    let mut sister = Relation::new("r-1", EntityRef::character("c-clara"), EntityRef::character("c-marc"), "sister");
    sister.temporality = Temporality::During(Window { from: Some(1), to: None });
    sister.source.scene = Some(scene_id(0));
    let patches = bible.create_relation(sister).unwrap();
    commit(&mut p, &mut bible, patches);
    let mut eyes = fact("f-1", "c-clara", "eye_color", "green");
    eyes.confidence = Some(80);
    let patches = bible.create_fact(eyes).unwrap();
    commit(&mut p, &mut bible, patches);

    let (_, loaded) = reopen(dir.path());
    assert_eq!(loaded, bible, "what a later session loads is what the actions produced");
    let clara = loaded.character("c-clara").unwrap();
    assert_eq!(clara.aliases, ["Clarou"]);
    assert_eq!(clara.extra["age"], json!(34));
    assert_eq!(loaded.resolve_name("clarou").unwrap().id, "c-clara", "an alias resolves to its character");
    assert_eq!(loaded.relation("r-1").unwrap().source.scene, Some(scene_id(0)));
    assert_eq!(loaded.fact("f-1").unwrap().confidence, Some(80));
    assert!(loaded.problems().is_empty(), "{:?}", loaded.problems());
}

#[test]
fn the_bible_tables_are_author_tables_and_a_patch_lands_in_the_json_row() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    for t in TABLES {
        assert_eq!(p.side_class(t).unwrap(), Some(SideClass::Author), "{t}");
    }
    let mut bible = Bible::empty();
    let patches = bible.create_character(character("c-clara", "Clara")).unwrap();
    assert_eq!(patches.len(), 2, "the character row and the row of its name");
    commit(&mut p, &mut bible, patches);
    let row = p.side_row(T_CHARACTER, "c-clara").unwrap().unwrap();
    assert_eq!(row["name"], "Clara");
    assert_eq!(p.side_row(T_ALIAS, "CLARA").unwrap().unwrap()["character_id"], "c-clara");
}

#[test]
fn update_changes_the_editable_fields_and_refuses_the_ones_with_their_own_action() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);

    let patches = bible.update_character("c-clara", |c| c.goals = "Partir".into()).unwrap();
    assert_eq!(patches.len(), 1);
    commit(&mut p, &mut bible, patches);
    assert_eq!(reopen(dir.path()).1.character("c-clara").unwrap().goals, "Partir");

    for sneaky in [
        Box::new(|c: &mut Character| c.name = "Claire".into()) as Box<dyn FnOnce(&mut Character)>,
        Box::new(|c: &mut Character| c.aliases.push("Cla".into())),
        Box::new(|c: &mut Character| c.standing.status = CanonStatus::Obsolete),
        Box::new(|c: &mut Character| c.retired_at_revision = Some(3)),
    ] {
        assert!(matches!(bible.update_character("c-clara", sneaky), Err(BibleError::Invalid(_))));
    }
    assert!(bible.update_character("c-clara", |_| {}).unwrap().is_empty(), "no change, no patch");
}

#[test]
fn a_deleted_character_stays_recoverable_after_a_save_and_a_new_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);

    let patches = bible.delete_character("c-marc", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    assert!(bible.characters().all(|c| c.id != "c-marc"));
    assert!(bible.resolve_name("Marc").is_none(), "the name is released");

    let (mut p, mut later) = reopen(dir.path());
    let gone = later.retired_characters().next().unwrap();
    assert_eq!((gone.id.as_str(), gone.retired_at_revision), ("c-marc", Some(1)));
    assert!(matches!(later.update_character("c-marc", |_| {}), Err(BibleError::Retired { .. })));

    let patches = later.restore_character("c-marc").unwrap();
    commit(&mut p, &mut later, patches);
    assert_eq!(later.resolve_name("MARC").unwrap().id, "c-marc");
    assert_eq!(Bible::load(&p).unwrap(), later);
}

#[test]
fn locations_relations_and_facts_are_deleted_logically_and_restored() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.create_fact(fact("f-1", "c-clara", "job", "pharmacist")).unwrap();
    commit(&mut p, &mut bible, patches);

    let patches = bible.retire(EntryKind::Fact, "f-1", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.facts().count(), 0);
    assert_eq!(bible.fact("f-1").unwrap().retired_at_revision, Some(1), "the row is still there");
    assert!(bible.retire(EntryKind::Fact, "f-1", 2).is_err(), "already deleted");

    let patches = bible.restore(EntryKind::Fact, "f-1").unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(reopen(dir.path()).1.facts().count(), 1);
}

#[test]
fn ids_are_opaque_but_must_be_unique_and_safe() {
    let bible = Bible::empty();
    for bad in ["", "a b", "../x", "c/1", &"x".repeat(65)] {
        assert!(matches!(bible.create_character(character(bad, "Clara")), Err(BibleError::Invalid(_))), "{bad:?}");
    }
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let bible = clara_and_marc(&mut p);
    assert!(matches!(bible.create_character(character("c-clara", "Autre")), Err(BibleError::Duplicate { .. })));
    // A fact must be about something that exists.
    assert!(bible.create_fact(fact("f-1", "c-nobody", "job", "x")).is_err());
}

#[test]
fn an_alias_is_unique_in_the_work_whatever_its_case_or_unicode_form() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);

    let err = bible.create_character(character("c-2", "clara")).unwrap_err();
    assert!(matches!(&err, BibleError::AliasTaken { owner, .. } if owner == "c-clara"), "{err}");
    assert!(matches!(bible.add_alias("c-marc", "  CLARA "), Err(BibleError::AliasTaken { .. })));
    assert!(bible.add_alias("c-marc", "Marc").is_err(), "already his name");

    let patches = bible.add_alias("c-marc", "Zoe\u{301}").unwrap();
    commit(&mut p, &mut bible, patches);
    let err = bible.add_alias("c-clara", "ZO\u{c9}").unwrap_err();
    assert!(matches!(err, BibleError::AliasTaken { .. }), "composed and decomposed forms are the same name: {err}");

    // Two names of one new character that normalize alike are refused too.
    let mut twin = character("c-3", "Lou");
    twin.aliases = vec!["LOU".into()];
    assert!(matches!(bible.create_character(twin), Err(BibleError::AliasTaken { .. })));
}

#[test]
fn adding_and_removing_an_alias_is_one_patch_set_and_undoes_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let before = bible.clone();

    let add = bible.add_alias("c-clara", "Clarou").unwrap();
    commit(&mut p, &mut bible, add.clone());
    assert_eq!(bible.resolve_cue("CLAROU (O.S.)").unwrap().id, "c-clara");
    assert!(bible.remove_alias("c-clara", "Clara").is_err(), "the reference name is renamed, not removed");
    let remove = bible.remove_alias("c-clara", "clarou").unwrap();
    commit(&mut p, &mut bible, remove);
    assert_eq!(bible, before);

    // Undo after a save is a new revision made of inverse patches.
    bible.apply(&add).unwrap();
    let rev_before = p.doc_state(DOC).unwrap().revision;
    save(&mut p, add.clone());
    commit(&mut p, &mut bible, undo(&add));
    assert_eq!(bible, before);
    assert_eq!(Bible::load(&p).unwrap(), before);
    assert_eq!(p.doc_state(DOC).unwrap().revision, rev_before + 2);
}

#[test]
fn patches_planned_on_a_stale_copy_conflict_instead_of_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let mine = bible.update_character("c-clara", |c| c.voice = "grave".into()).unwrap();
    let theirs = bible.update_character("c-clara", |c| c.voice = "aigue".into()).unwrap();

    commit(&mut p, &mut bible, theirs);
    let rev = p.doc_state(DOC).unwrap().revision;
    let req = storycraft_project::SaveRequest::new(b"INT. CAFE - JOUR\n".to_vec(), Default::default()).with_patches(mine.clone());
    let err = p.save(DOC, rev, &req, &Default::default()).err().unwrap();
    assert!(matches!(err, StoreError::SideConflict { .. }), "{err:?}");
    assert!(matches!(bible.apply(&mine), Err(BibleError::Conflict { .. })));
    assert_eq!(bible.character("c-clara").unwrap().voice, "aigue");
}

#[test]
fn a_read_only_open_can_load_the_bible() {
    let dir = tempfile::tempdir().unwrap();
    drop(new_project(dir.path()));
    let ro = Project::open(dir.path(), &OpenOptions { read_only: true, ..OpenOptions::default() }).unwrap();
    assert_eq!(Bible::load(&ro).unwrap(), Bible::empty(), "a read-only open can load the bible");
}

#[test]
fn facts_about_a_subject_come_from_the_json_index_without_loading_the_bible() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    for (id, who) in [("f-1", "c-clara"), ("f-2", "c-marc"), ("f-3", "c-clara")] {
        let patches = bible.create_fact(fact(id, who, "job", id)).unwrap();
        commit(&mut p, &mut bible, patches);
    }
    let patches = bible.retire(EntryKind::Fact, "f-3", 1).unwrap();
    commit(&mut p, &mut bible, patches);

    let stored = Bible::stored_facts_about(&p, &EntityRef::character("c-clara")).unwrap();
    let ids: Vec<&str> = stored.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["f-1"]);
    let in_memory: Vec<&str> = bible.facts_by_subject(&EntityRef::character("c-clara"), None).iter().map(|f| f.id.as_str()).collect();
    assert_eq!(in_memory, ids);
}
