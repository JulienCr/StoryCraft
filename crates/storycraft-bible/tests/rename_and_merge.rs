//! DATA-007: rename with a preview of every occurrence, and a merge that keeps references and can be undone.

mod common;

use common::*;
use scriptcraft_doc::Element;
use storycraft_bible::*;

fn texts(script: &scriptcraft_doc::Script) -> Vec<String> {
    script.paras.iter().map(|p| p.text.clone()).collect()
}

#[test]
fn the_rename_preview_finds_every_cue_and_mention_and_the_plan_is_one_undoable_set() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let script = cafe_script();
    let before = bible.clone();

    let req = RenameRequest { new_name: "Claire".into(), ..Default::default() };
    let plan = bible.plan_rename("c-clara", &script, &req).unwrap();

    let found: Vec<(usize, OccurrenceKind, &str)> = plan.preview.occurrences.iter().map(|o| (o.para, o.kind, o.text.as_str())).collect();
    assert_eq!(
        found,
        [
            (1, OccurrenceKind::Action, "Clara"),
            (1, OccurrenceKind::Action, "CLARA"),
            (2, OccurrenceKind::Cue, "CLARA"),
            (5, OccurrenceKind::Dialogue, "Clara"),
            (7, OccurrenceKind::Action, "Clara"),
            (8, OccurrenceKind::Cue, "CLARA"),
        ],
        "the extension of the last cue is not part of the name"
    );
    assert!(plan.preview.suspects().next().is_none());
    assert_eq!(plan.preview.occurrences[2].scene, Some(scene_id(0)));
    assert_eq!(plan.preview.occurrences[5].scene, Some(scene_id(6)));
    assert_eq!(texts(&script)[8], "CLARA (V.O.)", "planning does not touch the script");

    let mut renamed = script.clone();
    apply_text_edits(&mut renamed, &plan.edits).unwrap();
    let t = texts(&renamed);
    assert_eq!(t[1], "Claire pose sa tasse. Une rose sur la table. Marc-Antoine observe. CLAIRE sourit.");
    assert_eq!((t[2].as_str(), t[8].as_str()), ("CLAIRE", "CLAIRE (V.O.)"));
    assert_eq!((t[5].as_str(), t[7].as_str()), ("Claire, attends.", "Marc suit Claire."));

    // One set of patches: the character row, the new name, the old one released.
    commit(&mut p, &mut bible, plan.patches.clone());
    assert_eq!(bible.character("c-clara").unwrap().name, "Claire");
    assert_eq!(bible.resolve_cue("CLAIRE").unwrap().id, "c-clara");
    assert!(bible.resolve_cue("CLARA").is_none());
    assert_eq!(reopen(dir.path()).1, bible);
    let in_the_new_script = bible.scenes_of_character(&renamed, "c-clara");
    assert_eq!(in_the_new_script.iter().map(|s| s.scene_index).collect::<Vec<_>>(), [0, 1], "the renamed cues still find the character");

    // Undo, even after the save: the inverse patches restore the bible exactly.
    commit(&mut p, &mut bible, undo(&plan.patches));
    assert_eq!(bible, before);
    assert_eq!(reopen(dir.path()).1, before);
}

#[test]
fn false_positives_are_flagged_and_left_alone_unless_the_author_says_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = Bible::empty();
    for c in [character("c-marc", "Marc"), character("c-rose", "Rose"), character("c-marie", "Marie"), character("c-md", "Marie Dubois")] {
        let patches = bible.create_character(c).unwrap();
        commit(&mut p, &mut bible, patches);
    }
    let script = script(&[
        (Element::SceneHeading, "INT. SERRE - JOUR"),
        (Element::Action, "Rose ouvre la porte. Une rose fane. Marc-Antoine sourit. Marie Dubois entre, Marie sort."),
        (Element::Character, "ROSE"),
        (Element::Dialogue, "Une rose, Marc ?"),
    ]);

    let rose = bible.plan_rename("c-rose", &script, &RenameRequest { new_name: "Rosa".into(), ..Default::default() }).unwrap();
    let flagged: Vec<(&str, Option<&Suspicion>)> = rose.preview.occurrences.iter().map(|o| (o.text.as_str(), o.suspicion.as_ref())).collect();
    assert_eq!(
        flagged,
        [("Rose", None), ("rose", Some(&Suspicion::LowercaseWord)), ("ROSE", None), ("rose", Some(&Suspicion::LowercaseWord))],
        "the common word is flagged, the name and the cue are not"
    );
    let mut s = script.clone();
    apply_text_edits(&mut s, &rose.edits).unwrap();
    assert_eq!(texts(&s)[1], "Rosa ouvre la porte. Une rose fane. Marc-Antoine sourit. Marie Dubois entre, Marie sort.");
    assert_eq!(texts(&s)[3], "Une rose, Marc ?");

    // The author overrules the flag on one occurrence.
    let (para, start) = (rose.preview.occurrences[1].para, rose.preview.occurrences[1].start);
    let req = RenameRequest { new_name: "Rosa".into(), toggles: [((para, start), true)].into(), ..Default::default() };
    let forced = bible.plan_rename("c-rose", &script, &req).unwrap();
    let mut s = script.clone();
    apply_text_edits(&mut s, &forced.edits).unwrap();
    assert_eq!(texts(&s)[1], "Rosa ouvre la porte. Une rosa fane. Marc-Antoine sourit. Marie Dubois entre, Marie sort.");

    let marc = bible.plan_rename("c-marc", &script, &RenameRequest { new_name: "Marco".into(), ..Default::default() }).unwrap();
    let compound = marc.preview.occurrences.iter().find(|o| o.text == "Marc" && o.para == 1).unwrap();
    assert_eq!(compound.suspicion, Some(Suspicion::HyphenCompound));
    assert!(!compound.apply);

    let marie = bible.plan_rename("c-marie", &script, &RenameRequest { new_name: "Maria".into(), ..Default::default() }).unwrap();
    let hits: Vec<(&str, Option<&Suspicion>)> = marie.preview.occurrences.iter().map(|o| (o.text.as_str(), o.suspicion.as_ref())).collect();
    let longer = Suspicion::LongerName { character_id: "c-md".into() };
    assert_eq!(hits, [("Marie", Some(&longer)), ("Marie", None)]);
}

#[test]
fn a_mention_inside_a_longer_name_is_flagged_wherever_the_shorter_name_sits_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    for c in [character("c-marie", "Marie"), character("c-am", "Anne Marie")] {
        let patches = bible.create_character(c).unwrap();
        commit(&mut p, &mut bible, patches);
    }
    let script = script(&[(Element::Action, "Anne Marie entre. Marie sort.")]);
    let req = RenameRequest { new_name: "Maria".into(), ..Default::default() };
    let plan = bible.plan_rename("c-marie", &script, &req).unwrap();
    let longer = Suspicion::LongerName { character_id: "c-am".into() };
    let hits: Vec<(usize, Option<&Suspicion>)> = plan.preview.occurrences.iter().map(|o| (o.start, o.suspicion.as_ref())).collect();
    assert_eq!(hits, [(5, Some(&longer)), (18, None)]);
}

#[test]
fn a_rename_that_would_overflow_a_paragraph_is_refused_before_anything_is_edited() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let bible = clara_and_marc(&mut p);
    let filler = "x".repeat(scriptcraft_doc::MAX_PARA_BYTES - "Clara ".len() - 2);
    let mut s = script(&[(Element::Action, &format!("Clara {filler}"))]);
    let req = RenameRequest { new_name: "Clarabelle".into(), ..Default::default() };
    let err = bible.plan_rename("c-clara", &s, &req).unwrap_err();
    assert!(matches!(err, BibleError::Invalid(_)), "{err}");

    let edit = TextEdit { para: 0, start: 0, end: 5, expected: "Clara".into(), replacement: "Clarabelle".into() };
    assert!(apply_text_edits(&mut s, &[edit]).is_err());
    assert!(texts(&s)[0].starts_with("Clara x"), "the script is untouched");
}

#[test]
fn a_rename_keeps_the_style_of_the_name_it_replaces_and_stops_at_a_combining_accent() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.create_character(character("c-andre", "Andre")).unwrap();
    commit(&mut p, &mut bible, patches);
    let italic = scriptcraft_doc::Style { italic: true, ..scriptcraft_doc::Style::PLAIN };
    let plain = scriptcraft_doc::Style::PLAIN;
    let runs = [("Dis ".to_string(), plain), ("Andre".to_string(), italic), (" puis Andre\u{301} entre.".to_string(), plain)];
    let mut s = script(&[(Element::Action, "")]);
    s.paras[0] = scriptcraft_doc::Para::styled(Element::Action, &runs);

    let req = RenameRequest { new_name: "Andrew".into(), ..Default::default() };
    let plan = bible.plan_rename("c-andre", &s, &req).unwrap();
    assert_eq!(plan.edits.len(), 1, "the accented Andre is another name");
    apply_text_edits(&mut s, &plan.edits).unwrap();
    assert_eq!(texts(&s)[0], "Dis Andrew puis Andre\u{301} entre.");
    let styles = s.paras[0].styles();
    assert!(styles[4..10].iter().all(|st| st.italic), "the new name stays italic");
    assert!(!styles[3].italic && !styles[10].italic);
}

#[test]
fn a_rename_can_keep_the_old_name_as_an_alias_and_refuses_a_name_that_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let script = cafe_script();

    let err = bible.plan_rename("c-clara", &script, &RenameRequest { new_name: "marc".into(), ..Default::default() }).unwrap_err();
    assert!(matches!(err, BibleError::AliasTaken { .. }), "{err}");
    assert!(bible.plan_rename("c-clara", &script, &RenameRequest { new_name: " Clara ".into(), ..Default::default() }).is_err());

    let req = RenameRequest { new_name: "Claire".into(), keep_old_as_alias: true, ..Default::default() };
    let plan = bible.plan_rename("c-clara", &script, &req).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let c = bible.character("c-clara").unwrap();
    assert_eq!((c.name.as_str(), c.aliases.as_slice()), ("Claire", ["Clara".to_string()].as_slice()));
    assert_eq!(bible.resolve_cue("CLARA").unwrap().id, "c-clara", "a cue left behind still resolves");
    assert!(!bible.alias_row("CLARA").unwrap().primary);
    assert!(bible.problems().is_empty());
}

#[test]
fn a_stale_rename_plan_is_refused_by_the_script_check() {
    let bible = {
        let dir = tempfile::tempdir().unwrap();
        let mut p = new_project(dir.path());
        clara_and_marc(&mut p)
    };
    let script = cafe_script();
    let plan = bible.plan_rename("c-clara", &script, &RenameRequest { new_name: "Claire".into(), ..Default::default() }).unwrap();
    let mut edited = script.clone();
    edited.paras[2].text = "CLEO".into();
    assert!(apply_text_edits(&mut edited, &plan.edits).is_err());
    assert_eq!(edited.paras[1].text, script.paras[1].text, "nothing was applied");
}

fn clarisse_world(p: &mut storycraft_project::Project) -> Bible {
    let mut bible = clara_and_marc(p);
    let mut clarisse = character("c-clarisse", "Clarisse");
    clarisse.aliases = vec!["Cla".into()];
    clarisse.description = "Doublon importe".into();
    let patches = bible.create_character(clarisse).unwrap();
    commit(p, &mut bible, patches);
    let rel = Relation::new("r-1", EntityRef::character("c-clarisse"), EntityRef::character("c-marc"), "sister");
    let patches = bible.create_relation(rel).unwrap();
    commit(p, &mut bible, patches);
    let rel = Relation::new("r-2", EntityRef::character("c-marc"), EntityRef::character("c-clarisse"), "friend");
    let patches = bible.create_relation(rel).unwrap();
    commit(p, &mut bible, patches);
    let patches = bible.create_fact(fact("f-1", "c-clarisse", "job", "pharmacist")).unwrap();
    commit(p, &mut bible, patches);
    bible
}

#[test]
fn a_merge_keeps_every_reference_and_is_reversible_in_a_later_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let script = script(&[
        (Element::SceneHeading, "INT. CAFE - JOUR"),
        (Element::Character, "CLARISSE"),
        (Element::Dialogue, "Bonjour."),
        (Element::Character, "CLARA"),
        (Element::Dialogue, "Salut."),
        (Element::SceneHeading, "EXT. RUE - NUIT"),
        (Element::Character, "CLA"),
        (Element::Dialogue, "Viens."),
    ]);
    let before = bible.clone();
    assert_eq!(bible.scenes_of_character(&script, "c-clara").len(), 1);

    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, Some(&script)).unwrap();
    assert_eq!(plan.preview.names_moved, ["Clarisse", "Cla"]);
    assert_eq!(plan.preview.relations, ["r-1", "r-2"]);
    assert_eq!(plan.preview.facts, ["f-1"]);
    assert_eq!(plan.preview.shared_scenes, [0], "both have cues in the first scene: worth a look");
    commit(&mut p, &mut bible, plan.patches.clone());

    // Cues need no edit: the absorbed names resolve to the survivor.
    assert_eq!(bible.resolve_cue("CLARISSE").unwrap().id, "c-clara");
    assert_eq!(bible.resolve_cue("CLA").unwrap().id, "c-clara");
    let scenes: Vec<usize> = bible.scenes_of_character(&script, "c-clara").iter().map(|s| s.scene_index).collect();
    assert_eq!(scenes, [0, 1]);
    // Relations and facts follow; nothing points at the absorbed sheet.
    assert_eq!(bible.relation("r-1").unwrap().from, EntityRef::character("c-clara"));
    assert_eq!(bible.relation("r-2").unwrap().to, EntityRef::character("c-clara"));
    assert_eq!(bible.fact("f-1").unwrap().subject, EntityRef::character("c-clara"));
    assert!(bible.problems().is_empty(), "{:?}", bible.problems());
    // The absorbed sheet, notes included, is kept and says where it went.
    let gone = bible.character("c-clarisse").unwrap();
    assert_eq!((gone.merged_into.as_deref(), gone.description.as_str()), (Some("c-clara"), "Doublon importe"));
    assert!(bible.characters().all(|c| c.id != "c-clarisse"));

    // A later session, after the save: the merge is undone from the record it left.
    let (mut p, mut later) = reopen(dir.path());
    assert_eq!(later, bible);
    let undo_plan = later.plan_unmerge("c-clarisse").unwrap();
    assert!(undo_plan.skipped.is_empty(), "{:?}", undo_plan.skipped);
    commit(&mut p, &mut later, undo_plan.patches);
    assert_eq!(later, before, "every row is back where it was");
    assert_eq!(Bible::load(&p).unwrap(), before);
    assert_eq!(later.resolve_cue("CLARISSE").unwrap().id, "c-clarisse");
}

#[test]
fn a_merge_is_also_undone_in_session_by_its_inverse_patches() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let before = bible.clone();
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches.clone());
    commit(&mut p, &mut bible, undo(&plan.patches));
    assert_eq!(bible, before);
}

#[test]
fn an_unmerge_skips_what_changed_since_instead_of_overwriting_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    // The author dropped the alias "Cla" from the survivor in the meantime.
    let patches = bible.remove_alias("c-clara", "Cla").unwrap();
    commit(&mut p, &mut bible, patches);

    let undo_plan = bible.plan_unmerge("c-clarisse").unwrap();
    assert_eq!(undo_plan.skipped.len(), 1, "{:?}", undo_plan.skipped);
    assert!(undo_plan.skipped[0].contains("CLA"));
    commit(&mut p, &mut bible, undo_plan.patches);
    assert_eq!(bible.fact("f-1").unwrap().subject, EntityRef::character("c-clarisse"));
    assert_eq!(bible.resolve_cue("CLARISSE").unwrap().id, "c-clarisse");
    assert!(bible.resolve_cue("CLA").is_none());
}

#[test]
fn merge_refuses_what_would_lose_a_reference() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    assert!(bible.plan_merge("c-clara", "c-clara", 1, None).is_err());
    assert!(bible.plan_merge("c-clara", "c-ghost", 1, None).is_err());

    let patches = bible.override_character("c-clarisse", "ep2", "c-clarisse-ep2", |_| {}).unwrap();
    commit(&mut p, &mut bible, patches);
    assert!(bible.plan_merge("c-clara", "c-clarisse", 1, None).is_err(), "an episode sheet still overrides the absorbed one");

    let plan = bible.plan_merge("c-clara", "c-marc", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    assert!(bible.plan_merge("c-clara", "c-marc", 2, None).is_err(), "already merged away");
    assert!(bible.restore_character("c-marc").is_err(), "a merged sheet comes back by unmerge");
}

#[test]
fn an_unmerge_refuses_when_the_reference_name_of_the_absorbed_sheet_was_taken() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let patches = bible.remove_alias("c-clara", "Clarisse").unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.add_alias("c-marc", "Clarisse").unwrap();
    commit(&mut p, &mut bible, patches);

    let err = bible.plan_unmerge("c-clarisse").unwrap_err();
    assert!(matches!(&err, BibleError::AliasTaken { owner, .. } if owner == "c-marc"), "{err}");
}

#[test]
fn an_unmerge_refuses_when_the_reference_name_of_the_absorbed_sheet_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let patches = bible.remove_alias("c-clara", "Clarisse").unwrap();
    commit(&mut p, &mut bible, patches);

    let err = bible.plan_unmerge("c-clarisse").unwrap_err();
    assert!(matches!(&err, BibleError::NameMissing { .. }), "{err}");
}

#[test]
fn an_unmerge_does_not_take_back_a_name_the_survivor_was_renamed_to() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let rename = |name: &str| RenameRequest { new_name: name.into(), ..Default::default() };
    let renamed = bible.plan_rename("c-clara", &script(&[]), &rename("Cla")).unwrap();
    commit(&mut p, &mut bible, renamed.patches);

    let undo_plan = bible.plan_unmerge("c-clarisse").unwrap();
    assert_eq!(undo_plan.skipped.len(), 1, "{:?}", undo_plan.skipped);
    commit(&mut p, &mut bible, undo_plan.patches);
    assert_eq!(bible.resolve_cue("CLA").unwrap().id, "c-clara", "the survivor keeps its new reference name");
    assert!(bible.problems().is_empty(), "{:?}", bible.problems());
}

#[test]
fn an_unmerge_refuses_when_the_survivor_took_the_absorbed_reference_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let req = RenameRequest { new_name: "Clarisse".into(), ..Default::default() };
    let renamed = bible.plan_rename("c-clara", &script(&[]), &req).unwrap();
    commit(&mut p, &mut bible, renamed.patches);

    let err = bible.plan_unmerge("c-clarisse").unwrap_err();
    assert!(matches!(&err, BibleError::AliasTaken { owner, .. } if owner == "c-clara"), "{err}");
}

/// Change a row behind the bible's back, the way another session or a collaborator would.
fn rewrite_row(p: &mut storycraft_project::Project, bible: &mut Bible, table: &str, id: &str, edit: impl FnOnce(&mut serde_json::Value)) {
    let current = p.side_row(table, id).unwrap().unwrap();
    let mut value = current.clone();
    edit(&mut value);
    let patch = storycraft_project::SidePatch { table: table.into(), id: id.into(), expect: Some(current), value: Some(value) };
    commit(p, bible, vec![patch]);
}

#[test]
fn an_unmerge_leaves_a_name_that_was_given_to_someone_else_in_the_meantime() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let patches = bible.add_alias("c-clarisse", "Clarie").unwrap();
    commit(&mut p, &mut bible, patches);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let patches = bible.remove_alias("c-clara", "Cla").unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.add_alias("c-marc", "Cla").unwrap();
    commit(&mut p, &mut bible, patches);

    let (mut p, mut later) = reopen(dir.path());
    let undo_plan = later.plan_unmerge("c-clarisse").unwrap();
    assert_eq!(undo_plan.skipped.len(), 1, "{:?}", undo_plan.skipped);
    assert!(undo_plan.skipped[0].contains("CLA"));
    commit(&mut p, &mut later, undo_plan.patches);
    assert_eq!(later.resolve_cue("CLA").unwrap().id, "c-marc", "Marc keeps the name he was given");
    assert_eq!(later.resolve_cue("CLARISSE").unwrap().id, "c-clarisse");
    assert_eq!(later.resolve_cue("CLARIE").unwrap().id, "c-clarisse", "the other alias comes back");
    assert!(later.characters().any(|c| c.id == "c-clarisse" && c.aliases == ["Clarie"]), "only the untaken alias is kept");
    assert!(later.problems().is_empty(), "{:?}", later.problems());
}

#[test]
fn an_unmerge_leaves_a_fact_that_now_belongs_to_another_subject() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    rewrite_row(&mut p, &mut bible, T_FACT, "f-1", |v| v["subject"]["id"] = "c-marc".into());

    let (mut p, mut later) = reopen(dir.path());
    let undo_plan = later.plan_unmerge("c-clarisse").unwrap();
    assert_eq!(undo_plan.skipped.len(), 1, "{:?}", undo_plan.skipped);
    assert!(undo_plan.skipped[0].contains("f-1"));
    commit(&mut p, &mut later, undo_plan.patches);
    assert_eq!(later.fact("f-1").unwrap().subject, EntityRef::character("c-marc"));
    assert!(later.characters().any(|c| c.id == "c-clarisse"), "the rest of the merge is still undone");
}

#[test]
fn an_unmerge_takes_an_episode_override_created_after_the_merge_back_with_its_fact() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let patches = bible.override_fact("f-1", "ep2", "f-1-ep2", |f| f.value = "nurse".into()).unwrap();
    commit(&mut p, &mut bible, patches);

    let undo_plan = bible.plan_unmerge("c-clarisse").unwrap();
    commit(&mut p, &mut bible, undo_plan.patches);
    assert_eq!(bible.fact("f-1-ep2").unwrap().subject, EntityRef::character("c-clarisse"));
    assert_eq!(bible.fact("f-1").unwrap().subject, EntityRef::character("c-clarisse"));
}

#[test]
fn an_unmerge_leaves_a_relation_end_that_now_points_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clarisse_world(&mut p);
    let plan = bible.plan_merge("c-clara", "c-clarisse", 1, None).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    rewrite_row(&mut p, &mut bible, T_RELATION, "r-1", |v| v["from"]["id"] = "c-marc".into());
    rewrite_row(&mut p, &mut bible, T_RELATION, "r-2", |v| v["to"]["id"] = "c-marc".into());

    let (mut p, mut later) = reopen(dir.path());
    let undo_plan = later.plan_unmerge("c-clarisse").unwrap();
    assert_eq!(undo_plan.skipped.len(), 2, "{:?}", undo_plan.skipped);
    assert!(undo_plan.skipped.iter().any(|s| s.contains("r-1")) && undo_plan.skipped.iter().any(|s| s.contains("r-2")));
    commit(&mut p, &mut later, undo_plan.patches);
    assert_eq!(later.relation("r-1").unwrap().from, EntityRef::character("c-marc"));
    assert_eq!(later.relation("r-2").unwrap().to, EntityRef::character("c-marc"));
}

#[test]
fn a_mention_written_in_another_normalization_form_is_renamed_at_its_own_byte_range() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = Bible::empty();
    let patches = bible.create_character(character("c-zoe", "Zo\u{e9}")).unwrap();
    commit(&mut p, &mut bible, patches);
    let decomposed = "Zoe\u{301} sourit. Puis ZOE\u{301}, et Zo\u{e9} aussi, mais pas Zoe.";
    let s = script(&[(Element::SceneHeading, "INT. CAFE - JOUR"), (Element::Action, decomposed)]);

    let plan = bible.plan_rename("c-zoe", &s, &RenameRequest { new_name: "Lea".into(), ..Default::default() }).unwrap();
    let hits: Vec<&str> = plan.preview.occurrences.iter().map(|o| o.text.as_str()).collect();
    assert_eq!(hits, ["Zoe\u{301}", "ZOE\u{301}", "Zo\u{e9}"], "the bare ASCII word is another name");

    let mut renamed = s.clone();
    apply_text_edits(&mut renamed, &plan.edits).unwrap();
    assert_eq!(renamed.paras[1].text, "Lea sourit. Puis LEA, et Lea aussi, mais pas Zoe.");
}

#[test]
fn a_decomposed_hangul_name_is_renamed_in_decomposed_prose() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = Bible::empty();
    let name = "\u{1106}\u{1175}\u{11ab}\u{1109}\u{116e}";
    let patches = bible.create_character(character("c-minsu", name)).unwrap();
    commit(&mut p, &mut bible, patches);
    let prose = format!("{name} sourit.");
    let s = script(&[(Element::SceneHeading, "INT. CAFE - JOUR"), (Element::Action, &prose)]);

    let plan = bible.plan_rename("c-minsu", &s, &RenameRequest { new_name: "Lea".into(), ..Default::default() }).unwrap();
    let mut renamed = s.clone();
    apply_text_edits(&mut renamed, &plan.edits).unwrap();
    assert_eq!(renamed.paras[1].text, "Lea sourit.");
}

#[test]
fn a_decomposed_two_part_vowel_name_is_renamed_in_identical_prose() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = Bible::empty();
    let name = "\u{09b8}\u{09c7}\u{09be}\u{09ae}";
    let patches = bible.create_character(character("c-som", name)).unwrap();
    commit(&mut p, &mut bible, patches);
    let prose = format!("{name} sourit.");
    let s = script(&[(Element::SceneHeading, "INT. CAFE - JOUR"), (Element::Action, &prose)]);

    let plan = bible.plan_rename("c-som", &s, &RenameRequest { new_name: "Lea".into(), ..Default::default() }).unwrap();
    let mut renamed = s.clone();
    apply_text_edits(&mut renamed, &plan.edits).unwrap();
    assert_eq!(renamed.paras[1].text, "Lea sourit.");
}

#[test]
fn a_match_ending_inside_a_normalization_expansion_is_another_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = Bible::empty();
    let patches = bible.create_character(character("c-viv", "\u{0935}\u{093f}\u{0935}\u{0947}\u{0915}")).unwrap();
    commit(&mut p, &mut bible, patches);
    let s = script(&[(Element::SceneHeading, "INT. CAFE - JOUR"), (Element::Action, "\u{0935}\u{093f}\u{0935}\u{0947}\u{0958} sourit.")]);

    let plan = bible.plan_rename("c-viv", &s, &RenameRequest { new_name: "Lea".into(), ..Default::default() }).unwrap();
    assert!(plan.preview.occurrences.is_empty());
}

#[test]
fn an_episode_sheet_that_inherited_the_name_follows_the_rename_and_keeps_its_own_values() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-clara-ep2", |c| c.description = "Cheffe de service".into()).unwrap();
    commit(&mut p, &mut bible, patches);

    let req = RenameRequest { new_name: "Claire".into(), keep_old_as_alias: true, ..Default::default() };
    let plan = bible.plan_rename("c-clara", &script(&[]), &req).unwrap();
    assert!(plan.skipped_sheets.is_empty());
    commit(&mut p, &mut bible, plan.patches);

    let sheet = bible.character("c-clara-ep2").unwrap();
    assert_eq!(sheet.name, "Claire");
    assert_eq!(sheet.description, "Cheffe de service", "the episode's own values stay");
    assert!(sheet.aliases.iter().any(|a| a == "Clara"), "the kept old name reaches the sheet too");
    assert_eq!(bible.effective_character("c-clara", Some("ep2")).unwrap().name, "Claire");
    assert_eq!(bible.character("c-clara").unwrap().name, "Claire", "the shared sheet is renamed as before");
}

#[test]
fn an_episode_sheet_with_its_own_name_is_reported_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-clara-ep2", |c| c.name = "Clarita".into()).unwrap();
    commit(&mut p, &mut bible, patches);

    let plan = bible.plan_rename("c-clara", &script(&[]), &RenameRequest { new_name: "Claire".into(), ..Default::default() }).unwrap();
    assert_eq!(plan.skipped_sheets.len(), 1);
    assert_eq!((plan.skipped_sheets[0].sheet_id.as_str(), plan.skipped_sheets[0].scope.as_str()), ("c-clara-ep2", "ep2"));
    assert_eq!(plan.skipped_sheets[0].name, "Clarita");
    commit(&mut p, &mut bible, plan.patches);
    assert_eq!(bible.character("c-clara-ep2").unwrap().name, "Clarita", "an explicit override is never rewritten");
    assert_eq!(bible.character("c-clara").unwrap().name, "Claire");
}

fn rename_to_claire() -> RenameRequest {
    RenameRequest { new_name: "Claire".into(), keep_old_as_alias: true, ..Default::default() }
}

#[test]
fn an_override_created_without_a_new_name_is_marked_and_an_explicit_name_clears_the_marker() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-ep2", |c| c.description = "Cheffe".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.character("c-ep2").unwrap().inherits_name, Some(true));

    let patches = bible.override_character("c-clara", "ep3", "c-ep3", |c| c.name = "Clarita".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.character("c-ep3").unwrap().inherits_name, Some(false));

    let patches = bible.set_episode_name("c-ep2", "Cla").unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!((bible.character("c-ep2").unwrap().name.as_str(), bible.character("c-ep2").unwrap().inherits_name), ("Cla", Some(false)));
}

#[test]
fn a_deliberate_same_name_override_is_not_renamed_and_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible
        .override_character("c-clara", "ep2", "c-ep2", |c| {
            c.inherits_name = Some(false);
            c.description = "Same name on purpose".into();
        })
        .unwrap();
    commit(&mut p, &mut bible, patches);

    let plan = bible.plan_rename("c-clara", &script(&[]), &rename_to_claire()).unwrap();
    assert_eq!(plan.skipped_sheets.len(), 1);
    assert_eq!((plan.skipped_sheets[0].sheet_id.as_str(), plan.skipped_sheets[0].name.as_str()), ("c-ep2", "Clara"));
    commit(&mut p, &mut bible, plan.patches);
    assert_eq!(bible.character("c-ep2").unwrap().name, "Clara");
    assert_eq!(bible.character("c-clara").unwrap().name, "Claire");
}

#[test]
fn a_marked_sheet_follows_the_rename_keeps_its_own_content_and_the_rename_undoes() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible
        .override_character("c-clara", "ep2", "c-ep2", |c| {
            c.description = "Cheffe".into();
            c.aliases.push("Boss".into());
        })
        .unwrap();
    commit(&mut p, &mut bible, patches);
    let before = bible.character("c-ep2").unwrap().clone();

    let plan = bible.plan_rename("c-clara", &script(&[]), &rename_to_claire()).unwrap();
    assert!(plan.skipped_sheets.is_empty());
    let patches = plan.patches;
    commit(&mut p, &mut bible, patches.clone());
    let sheet = bible.character("c-ep2").unwrap();
    assert_eq!((sheet.name.as_str(), sheet.description.as_str(), sheet.inherits_name), ("Claire", "Cheffe", Some(true)));
    assert!(sheet.aliases.iter().any(|a| a == "Boss"));

    commit(&mut p, &mut bible, undo(&patches));
    assert_eq!(bible.character("c-ep2").unwrap(), &before);
    assert_eq!(bible.character("c-clara").unwrap().name, "Clara");
}

#[test]
fn a_legacy_row_without_a_marker_keeps_the_equal_name_heuristic() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-ep2", |_| {}).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.override_character("c-clara", "ep3", "c-ep3", |c| c.name = "Clarita".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    for id in ["c-ep2", "c-ep3"] {
        rewrite_row(&mut p, &mut bible, "bible_character", id, |v| {
            v.as_object_mut().unwrap().remove("inherits_name");
        });
        assert_eq!(bible.character(id).unwrap().inherits_name, None);
    }

    let plan = bible.plan_rename("c-clara", &script(&[]), &rename_to_claire()).unwrap();
    assert_eq!(plan.skipped_sheets.iter().map(|s| s.sheet_id.as_str()).collect::<Vec<_>>(), ["c-ep3"]);
    commit(&mut p, &mut bible, plan.patches);
    assert_eq!(bible.character("c-ep2").unwrap().name, "Claire");
    assert_eq!(bible.character("c-ep3").unwrap().name, "Clarita");
}

#[test]
fn the_marker_can_be_set_and_cleared_explicitly() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-ep2", |c| c.name = "Clarita".into()).unwrap();
    commit(&mut p, &mut bible, patches);

    let patches = bible.set_name_inheritance("c-ep2", true).unwrap();
    commit(&mut p, &mut bible, patches);
    let sheet = bible.character("c-ep2").unwrap();
    assert_eq!((sheet.name.as_str(), sheet.inherits_name), ("Clara", Some(true)));

    let patches = bible.set_name_inheritance("c-ep2", false).unwrap();
    commit(&mut p, &mut bible, patches);
    let plan = bible.plan_rename("c-clara", &script(&[]), &rename_to_claire()).unwrap();
    assert_eq!(plan.skipped_sheets.len(), 1);
    assert!(bible.set_name_inheritance("c-clara", true).is_err(), "a shared sheet has no marker");
}

#[test]
fn restoring_a_retired_inheriting_sheet_re_adopts_the_current_shared_name_and_undoes() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-ep2", |c| c.description = "Cheffe".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.delete_character("c-ep2", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    let plan = bible.plan_rename("c-clara", &script(&[]), &rename_to_claire()).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let retired = bible.character("c-ep2").unwrap().clone();
    assert_eq!(retired.name, "Clara");

    let patches = bible.restore_character("c-ep2").unwrap();
    commit(&mut p, &mut bible, patches.clone());
    let sheet = bible.character("c-ep2").unwrap();
    assert_eq!((sheet.name.as_str(), sheet.inherits_name, sheet.description.as_str()), ("Claire", Some(true), "Cheffe"));

    commit(&mut p, &mut bible, undo(&patches));
    assert_eq!(bible.character("c-ep2").unwrap(), &retired);
}

#[test]
fn restoring_a_retired_deliberate_name_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-ep2", |c| c.name = "Clarita".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.delete_character("c-ep2", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    let plan = bible.plan_rename("c-clara", &script(&[]), &rename_to_claire()).unwrap();
    commit(&mut p, &mut bible, plan.patches);
    let patches = bible.restore_character("c-ep2").unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.character("c-ep2").unwrap().name, "Clarita");
}

#[test]
fn a_shared_sheet_cannot_carry_a_name_marker() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let bible = clara_and_marc(&mut p);
    let mut c = character("c-new", "Nouvelle");
    c.inherits_name = Some(true);
    assert!(bible.create_character(c).is_err());
}
