//! Who is in a scene, where a character appears, references to scenes.

mod common;

use common::*;
use scriptcraft_doc::Element;
use storycraft_bible::*;

#[test]
fn the_cast_of_a_scene_comes_from_its_cues_through_names_and_aliases() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.add_alias("c-marc", "Marco").unwrap();
    commit(&mut p, &mut bible, patches);
    let script = script(&[
        (Element::SceneHeading, "INT. CAFE - JOUR"),
        (Element::Character, "CLARA"),
        (Element::Dialogue, "Salut."),
        (Element::Character, "MARCO (V.O.)"),
        (Element::Dialogue, "Salut."),
        (Element::Character, "CLARA"),
        (Element::Dialogue, "Encore."),
        (Element::Character, "UN SERVEUR"),
        (Element::Dialogue, "Voila."),
        (Element::SceneHeading, "EXT. RUE - NUIT"),
        (Element::Action, "Clara et Marc se taisent."),
        (Element::SceneHeading, "INT. CHAMBRE - NUIT"),
        (Element::Character, "MARC"),
        (Element::Dialogue, "Dors."),
    ]);

    let cast = bible.scene_cast(&script, 0).unwrap();
    assert_eq!(
        cast.characters,
        [CastMember { character_id: "c-clara".into(), cues: 2 }, CastMember { character_id: "c-marc".into(), cues: 1 }],
        "an alias cue with an extension finds Marc; cues are counted"
    );
    assert_eq!(cast.unresolved_cues, ["UN SERVEUR"], "an unknown cue is reported, not dropped");
    assert_eq!(cast.scene, Some(scene_id(0)));

    assert!(bible.scene_cast(&script, 1).unwrap().characters.is_empty(), "mentions in action are not cues");
    assert_eq!(bible.characters_in_scene(&script, &scene_id(11)).unwrap().characters[0].character_id, "c-marc");
    assert!(bible.characters_in_scene(&script, &SceneRef("nope".into())).is_none());
    assert!(bible.scene_cast(&script, 3).is_none());

    let marc: Vec<(usize, usize)> = bible.scenes_of_character(&script, "c-marc").iter().map(|a| (a.scene_index, a.cues)).collect();
    assert_eq!(marc, [(0, 1), (2, 1)]);
    assert_eq!(bible.scenes_of_character(&script, "c-marc")[1].scene, Some(scene_id(11)));
    assert!(bible.scenes_of_character(&script, "c-ghost").is_empty());
}

#[test]
fn a_deleted_character_no_longer_has_cues_resolved() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let script = cafe_script();
    assert_eq!(bible.scenes_of_character(&script, "c-clara").len(), 2);
    let patches = bible.delete_character("c-clara", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    assert!(bible.scenes_of_character(&script, "c-clara").is_empty());
    assert_eq!(bible.scene_cast(&script, 0).unwrap().unresolved_cues, ["CLARA"]);
}

#[test]
fn references_to_scenes_are_ids_and_a_vanished_scene_is_shown_not_rewired() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let mut f = fact("f-1", "c-clara", "job", "pharmacist");
    f.source.scene = Some(scene_id(6));
    let mut r = Relation::new("r-1", EntityRef::character("c-clara"), EntityRef::character("c-marc"), "sister");
    r.source.scene = Some(scene_id(0));
    for patches in [bible.create_fact(f).unwrap(), bible.create_relation(r).unwrap()] {
        commit(&mut p, &mut bible, patches);
    }
    let mut script = cafe_script();
    assert!(bible.dangling_scene_refs(&script).is_empty());

    // The second scene is deleted from the script, and the first moved: ids follow content, not position.
    script.paras.truncate(6);
    script.paras.insert(0, script.paras[1].clone());
    let dangling = bible.dangling_scene_refs(&script);
    assert_eq!(dangling, [DanglingSceneRef { table: T_FACT, entry_id: "f-1".into(), scene: scene_id(6) }]);
    assert_eq!(bible.fact("f-1").unwrap().source.scene, Some(scene_id(6)), "nothing was reassigned");

    assert!(scene_ref_of(&script, 0).is_some());
    assert_eq!(scene_index_of(&script, &scene_id(0)), Some(0));
    let bad = bible.create_fact({
        let mut f = fact("f-2", "c-clara", "job", "x");
        f.source.scene = Some(SceneRef("../x".into()));
        f
    });
    assert!(bad.is_err(), "a scene reference must be a safe opaque id");
}

#[test]
fn relations_of_an_entity_and_facts_by_subject_hide_deleted_rows() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let clara = EntityRef::character("c-clara");
    for r in [
        Relation::new("r-1", clara.clone(), EntityRef::character("c-marc"), "sister"),
        Relation::new("r-2", EntityRef::character("c-marc"), clara.clone(), "friend"),
    ] {
        let patches = bible.create_relation(r).unwrap();
        commit(&mut p, &mut bible, patches);
    }
    assert_eq!(bible.relations_of(&clara).len(), 2);
    let patches = bible.retire(EntryKind::Relation, "r-2", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.relations_of(&clara).iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r-1"]);

    // A relation cannot end at a deleted character, and deleting one leaves a visible dangling reference.
    let patches = bible.delete_character("c-marc", 2).unwrap();
    commit(&mut p, &mut bible, patches);
    assert!(bible.problems().iter().any(|m| m.contains("r-1")), "{:?}", bible.problems());
    assert!(bible.create_relation(Relation::new("r-3", clara.clone(), EntityRef::character("c-marc"), "x")).is_err());
}
