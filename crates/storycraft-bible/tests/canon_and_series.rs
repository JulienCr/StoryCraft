//! DATA-005 and DATA-041: what may become canon and who decides; contradictions; DATA-006 series overrides.

mod common;

use common::*;
use storycraft_bible::*;
use storycraft_project::SidePatch;

fn machine_fact(id: &str, provenance: Provenance) -> Fact {
    let mut f = fact(id, "c-clara", "eye_color", "green");
    f.standing = Standing::machine(provenance);
    f
}

#[test]
fn a_machine_fact_enters_as_a_proposal_and_never_as_canon() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);

    for provenance in [Provenance::AiSuggested, Provenance::Extracted, Provenance::Imported] {
        let mut f = machine_fact("f-1", provenance);
        f.standing.status = CanonStatus::Canonical;
        let err = bible.create_fact(f).unwrap_err();
        assert!(matches!(err, BibleError::NeedsHumanConfirmation(_)), "{provenance:?}: {err}");
    }
    let patches = bible.create_fact(machine_fact("f-1", Provenance::AiSuggested)).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.fact("f-1").unwrap().standing.status, CanonStatus::AiProposal);
    assert_eq!(machine_fact("x", Provenance::Extracted).standing.status, CanonStatus::ToVerify);
    // A manual fact is the author's own word: canonical at once.
    assert_eq!(Standing::manual().status, CanonStatus::Canonical);
}

#[test]
fn only_the_promote_api_with_a_human_confirmation_reaches_canon() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.create_fact(machine_fact("f-1", Provenance::AiSuggested)).unwrap();
    commit(&mut p, &mut bible, patches);

    // Every other road is shut.
    let err = bible.set_status(EntryKind::Fact, "f-1", CanonStatus::Canonical).unwrap_err();
    assert!(matches!(err, BibleError::NeedsHumanConfirmation(_)), "{err}");
    assert!(bible.update_fact("f-1", |f| f.standing.status = CanonStatus::Canonical).is_err());
    assert!(bible.update_fact("f-1", |f| f.standing.confirmed_by = Some("me".into())).is_err());
    assert!(bible.set_status(EntryKind::Fact, "f-1", CanonStatus::AiProposal).is_err());
    assert!(HumanConfirmation::by("  ").is_err());

    // A hypothesis is not canon either.
    let patches = bible.set_status(EntryKind::Fact, "f-1", CanonStatus::Hypothesis).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.contradictions(None).len(), 0);
    assert!(bible.set_status(EntryKind::Fact, "f-1", CanonStatus::Hypothesis).is_err(), "no move to the same status");

    // A forged row, with no confirmation, is refused by `apply` and reported by `problems`.
    let current = serde_json::to_value(bible.fact("f-1").unwrap()).unwrap();
    let mut forged = current.clone();
    forged["status"] = "canonical".into();
    let patch = SidePatch { table: T_FACT.into(), id: "f-1".into(), expect: Some(current), value: Some(forged) };
    assert!(matches!(bible.apply(&[patch]), Err(BibleError::NeedsHumanConfirmation(_))));

    let human = HumanConfirmation::by("Julien").unwrap();
    let patches = bible.promote(EntryKind::Fact, "f-1", &human).unwrap();
    commit(&mut p, &mut bible, patches);
    let (_, later) = reopen(dir.path());
    let f = later.fact("f-1").unwrap();
    assert_eq!((f.standing.status, f.standing.provenance), (CanonStatus::Canonical, Provenance::AiSuggested));
    assert_eq!(f.standing.confirmed_by.as_deref(), Some("Julien"), "the row says who decided");
    assert!(bible.promote(EntryKind::Fact, "f-1", &human).unwrap().is_empty(), "already canon");

    // Demoting drops the confirmation: canon again needs a new human decision.
    let patches = bible.set_status(EntryKind::Fact, "f-1", CanonStatus::ToVerify).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.fact("f-1").unwrap().standing.confirmed_by, None);
    assert!(bible.set_status(EntryKind::Fact, "f-1", CanonStatus::Canonical).is_err());
}

#[test]
fn promoting_is_one_undoable_action_and_obsolete_can_be_reached_from_canon() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.create_fact(machine_fact("f-1", Provenance::Extracted)).unwrap();
    commit(&mut p, &mut bible, patches);
    let before = bible.clone();

    let promote = bible.promote(EntryKind::Fact, "f-1", &HumanConfirmation::by("Julien").unwrap()).unwrap();
    commit(&mut p, &mut bible, promote.clone());
    commit(&mut p, &mut bible, undo(&promote));
    assert_eq!(bible, before);

    let patches = bible.promote(EntryKind::Fact, "f-1", &HumanConfirmation::by("Julien").unwrap()).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.set_status(EntryKind::Fact, "f-1", CanonStatus::Obsolete).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.fact("f-1").unwrap().standing.status, CanonStatus::Obsolete);
}

fn windowed(id: &str, value: &str, from: Option<i64>, to: Option<i64>, reference: &str) -> Fact {
    let mut f = fact(id, "c-clara", "eye_color", value);
    f.temporality = Temporality::During(Window { from, to });
    f.source.reference = Some(reference.into());
    f
}

#[test]
fn two_canonical_facts_on_one_subject_and_predicate_that_overlap_in_time_contradict() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    for f in [
        windowed("f-a", "green", Some(1), Some(10), "scene 3, page 12"),
        windowed("f-b", "brown", Some(8), None, "bible notes"),
        windowed("f-c", "blue", Some(11), Some(20), "episode 2"),
        windowed("f-d", "GREEN ", Some(1), None, "synopsis"),
    ] {
        let patches = bible.create_fact(f).unwrap();
        commit(&mut p, &mut bible, patches);
    }
    let found: Vec<(&str, &str, Window)> =
        bible.contradictions(None).iter().map(|c| (c.first.id.as_str(), c.second.id.as_str(), c.overlap)).collect();
    assert_eq!(
        found,
        [
            ("f-a", "f-b", Window { from: Some(8), to: Some(10) }),
            ("f-b", "f-c", Window { from: Some(11), to: Some(20) }),
            ("f-b", "f-d", Window { from: Some(8), to: None }),
            ("f-c", "f-d", Window { from: Some(11), to: Some(20) }),
        ],
        "f-a/f-d agree (same value), f-a/f-c do not overlap"
    );
    let c = &bible.contradictions(None)[0];
    assert_eq!((c.first.source.reference.as_deref(), c.second.source.reference.as_deref()), (Some("scene 3, page 12"), Some("bible notes")));

    // Edges: windows are inclusive, so touching ends overlap and adjacent ones do not.
    let touching = Window { from: Some(1), to: Some(5) }.overlap(&Window { from: Some(5), to: Some(9) });
    assert_eq!(touching, Some(Window { from: Some(5), to: Some(5) }));
    assert_eq!(Window { from: Some(1), to: Some(4) }.overlap(&Window { from: Some(5), to: None }), None);

    // A hypothesis, another predicate or another subject never contradicts.
    let patches = bible.set_status(EntryKind::Fact, "f-b", CanonStatus::Hypothesis).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.set_status(EntryKind::Fact, "f-c", CanonStatus::Hypothesis).unwrap();
    commit(&mut p, &mut bible, patches);
    assert!(bible.contradictions(None).is_empty());
    let other_subject = Fact::new("f-e", EntityRef::character("c-marc"), "eye_color", "blue");
    let patches = bible.create_fact(other_subject).unwrap();
    commit(&mut p, &mut bible, patches);
    assert!(bible.contradictions(None).is_empty());
}

#[test]
fn a_fact_with_a_backwards_window_or_an_unknown_subject_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let bible = clara_and_marc(&mut p);
    assert!(bible.create_fact(windowed("f-1", "x", Some(5), Some(4), "r")).is_err());
    let mut over = fact("f-2", "c-clara", "p", "v");
    over.confidence = Some(101);
    assert!(bible.create_fact(over).is_err());
    assert!(bible.create_fact(fact("f-3", "c-clara", " ", "v")).is_err());
}

#[test]
fn an_episode_value_overrides_the_series_value_without_erasing_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.update_character("c-clara", |c| c.description = "Pharmacienne".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.create_fact(fact("f-1", "c-clara", "job", "pharmacist")).unwrap();
    commit(&mut p, &mut bible, patches);

    let patches = bible.override_character("c-clara", "ep2", "c-clara-ep2", |c| c.description = "Cheffe de service".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.override_fact("f-1", "ep2", "f-1-ep2", |f| f.value = "head of ward".into()).unwrap();
    commit(&mut p, &mut bible, patches);

    let (_, later) = reopen(dir.path());
    assert_eq!(later, bible);
    assert_eq!(later.effective_character("c-clara", Some("ep2")).unwrap().description, "Cheffe de service");
    assert_eq!(later.effective_character("c-clara", Some("ep1")).unwrap().description, "Pharmacienne", "another episode sees the series sheet");
    assert_eq!(later.effective_character("c-clara", None).unwrap().description, "Pharmacienne");
    assert_eq!(later.character("c-clara").unwrap().description, "Pharmacienne", "the series sheet is untouched");

    let subject = EntityRef::character("c-clara");
    let value = |scope| later.facts_by_subject(&subject, scope).iter().map(|f| f.value.clone()).collect::<Vec<_>>();
    assert_eq!(value(Some("ep2")), ["head of ward"]);
    assert_eq!(value(Some("ep1")), ["pharmacist"]);
    assert_eq!(value(None), ["pharmacist"]);
    // The episode sheet claims no name: cues still resolve to the series sheet, and there is one cast.
    assert_eq!(later.resolve_name("Clara").unwrap().id, "c-clara");
    assert_eq!(later.characters().count(), 2);
    assert!(later.problems().is_empty(), "{:?}", later.problems());
}

#[test]
fn an_episode_override_settles_a_contradiction_only_in_its_episode() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    for f in [windowed("f-a", "green", None, None, "a"), windowed("f-b", "brown", None, None, "b")] {
        let patches = bible.create_fact(f).unwrap();
        commit(&mut p, &mut bible, patches);
    }
    assert_eq!(bible.contradictions(None).len(), 1);
    let patches = bible.override_fact("f-b", "ep2", "f-b-ep2", |f| f.value = "green".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.contradictions(None).len(), 1, "the series is as it was");
    assert!(bible.contradictions(Some("ep2")).is_empty(), "in ep2 both say green");
}

#[test]
fn overrides_need_a_shared_base_and_come_once_per_episode() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-clara-ep2", |_| {}).unwrap();
    commit(&mut p, &mut bible, patches);

    assert!(bible.override_character("c-clara", "ep2", "c-clara-ep2b", |_| {}).is_err(), "one sheet per episode");
    assert!(bible.override_character("c-clara-ep2", "ep3", "c-x", |_| {}).is_err(), "an episode sheet is not a base");
    assert!(bible.add_alias("c-clara-ep2", "Clarou").is_err(), "names belong to the shared sheet");
    assert!(bible.delete_character("c-clara", 1).is_err(), "an episode sheet still depends on it");
    let mut forged = character("c-forged", "Forged");
    forged.scope = Some("ep2".into());
    assert!(bible.create_character(forged).is_err());
}

#[test]
fn no_update_closure_can_change_status_provenance_or_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.create_fact(machine_fact("f-1", Provenance::AiSuggested)).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.set_status(EntryKind::Fact, "f-1", CanonStatus::Hypothesis).unwrap();
    commit(&mut p, &mut bible, patches);

    // Each of these is a valid standing on its own, so only the frozen-field check can refuse it.
    let moves: Vec<Box<dyn Fn(&mut Standing)>> = vec![
        Box::new(|s| s.status = CanonStatus::ToVerify),
        Box::new(|s| s.provenance = Provenance::Extracted),
        Box::new(|s| s.confirmed_by = Some("Julien".into())),
        Box::new(|s| *s = Standing::machine(Provenance::Imported)),
    ];
    for change in &moves {
        let err = bible.update_fact("f-1", |f| change(&mut f.standing)).unwrap_err();
        assert!(matches!(err, BibleError::Invalid(_)), "{err}");
        assert!(bible.update_character("c-clara", |c| change(&mut c.standing)).is_err());
    }
}

#[test]
fn an_episode_sheet_can_be_deleted_and_restored_but_never_twice_for_one_episode() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.override_character("c-clara", "ep2", "c-clara-ep2", |_| {}).unwrap();
    commit(&mut p, &mut bible, patches);

    let patches = bible.delete_character("c-clara-ep2", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    assert_eq!(bible.resolve_cue("CLARA").unwrap().id, "c-clara", "the shared sheet keeps its names");
    let patches = bible.delete_character("c-clara", 2).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.restore_character("c-clara").unwrap();
    commit(&mut p, &mut bible, patches);

    let patches = bible.override_character("c-clara", "ep2", "c-clara-ep2b", |_| {}).unwrap();
    commit(&mut p, &mut bible, patches);
    assert!(bible.restore_character("c-clara-ep2").is_err(), "the episode already has a live sheet");
    assert_eq!(bible.resolve_cue("CLARA").unwrap().id, "c-clara");
}

#[test]
fn restoring_an_episode_fact_cannot_make_a_second_override_for_the_episode() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = new_project(dir.path());
    let mut bible = clara_and_marc(&mut p);
    let patches = bible.create_fact(windowed("f-a", "green", None, None, "a")).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.override_fact("f-a", "ep2", "f-a-ep2", |f| f.value = "blue".into()).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.retire(EntryKind::Fact, "f-a-ep2", 1).unwrap();
    commit(&mut p, &mut bible, patches);
    let patches = bible.override_fact("f-a", "ep2", "f-a-ep2b", |f| f.value = "red".into()).unwrap();
    commit(&mut p, &mut bible, patches);

    assert!(bible.restore(EntryKind::Fact, "f-a-ep2").is_err());
    assert_eq!(bible.effective_facts(Some("ep2")).iter().filter(|f| f.id.starts_with("f-a-ep2")).count(), 1);
}
