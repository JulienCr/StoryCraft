//! DATA-022 behaviour, named after the ADR-001 test plan for SC-005.

mod common;

use common::*;
use scriptcraft_doc::BlockId;
use storycraft_corpus::{FOUNTAIN_FIXTURES, long_doc};
use storycraft_identity::{Correspondence, Fingerprint, Resolution, SavedMapping, SeqGen, normalize, reconcile};
use unicode_normalization::UnicodeNormalization;

const ACTION_1: &str = "Clara coupe des oignons sous la lumière crue du néon, sans lever les yeux.";
const ACTION_2: &str = "Marc range les assiettes une par une, en comptant les fêlures de la faïence.";

fn two_scenes() -> String {
    let a = scene("CUISINE", ACTION_1, &[("CLARA", "Tu viens ? On t'attend depuis une heure déjà."), ("MARC", "Oui, j'arrive dans une minute.")]);
    let b = scene("SALON", ACTION_2, &[("MARC", "Tu as vu l'heure qu'il est ?"), ("CLARA", "Laisse-moi finir mon café tranquille.")]);
    format!("{a}{b}")
}

#[test]
fn an_unchanged_file_matches_every_block_exactly_on_every_fixture() {
    let mut inputs: Vec<(String, String)> = FOUNTAIN_FIXTURES.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect();
    inputs.push(("long-doc".into(), long_doc::fountain(30)));
    for (name, src) in inputs {
        let (script, saved) = saved(&src);
        let r = reconcile(&saved, &[], &parse(&src));
        for (j, b) in r.blocks.iter().enumerate() {
            assert!(is_exact(&r, j) && b.id == script.paras[j].id, "{name}: block {j} is {:?}", b.resolution);
        }
        assert!(r.orphaned.is_empty() && r.review.is_empty() && r.moves.is_empty(), "{name}");
    }
}

#[test]
fn one_dialogue_edited_externally_is_scored_and_the_others_stay_exact() {
    let (_, saved) = saved(&two_scenes());
    let edited = two_scenes().replace("Tu viens ? On t'attend depuis une heure déjà.", "Tu viens ? On t'attend depuis une heure et demie déjà.");
    let r = reconcile(&saved, &[], &parse(&edited));
    assert!(matches!(r.blocks[3].resolution, Resolution::Scored { score } if score > 0.8), "{:?}", r.blocks[3]);
    assert_eq!(r.blocks[3].id, Some(id(3)));
    assert!((0..r.blocks.len()).filter(|&j| j != 3).all(|j| is_exact(&r, j)));
    assert!(r.orphaned.is_empty());
}

#[test]
fn a_rewritten_block_is_new_never_attached_to_something_else() {
    let (_, saved) = saved(&two_scenes());
    let rewritten =
        two_scenes().replace("Tu viens ? On t'attend depuis une heure déjà.", "Personne ne répond à la porte, et le chien aboie sans arrêt.");
    let r = reconcile(&saved, &[], &parse(&rewritten));
    assert!(matches!(r.blocks[3].resolution, Resolution::New | Resolution::Ambiguous { .. }), "{:?}", r.blocks[3]);
    assert_eq!(assigned(&r)[3], None);
    assert!(r.orphaned.contains(&id(3)) || r.review.iter().any(|x| x.old == id(3)));
}

#[test]
fn a_heading_text_is_not_a_key_when_two_scenes_share_it() {
    let a = scene("CUISINE", ACTION_1, &[("CLARA", "Tu viens ?")]);
    let b = scene("CUISINE", ACTION_2, &[("MARC", "Non, pas ce soir.")]);
    let (_, saved) = saved(&format!("{a}{b}"));
    let r = reconcile(&saved, &[], &parse(&format!("{b}{a}")));
    let (n_a, n_b) = (parse(&a).paras.len(), parse(&b).paras.len());
    for (k, b) in r.blocks[..n_b].iter().enumerate() {
        assert_eq!(b.id, Some(id(n_a + k)), "scene B block {k}: {b:?}");
    }
    for k in 0..n_a {
        assert_eq!(r.blocks[n_b + k].id, Some(id(k)), "scene A block {k}");
    }
}

#[test]
fn twin_scenes_reordered_externally_follow_their_unique_content_and_never_swap() {
    let a = scene("CUISINE", "Elle ouvre la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let b = scene("CUISINE", "Il referme la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let (_, saved) = saved(&format!("{a}{b}"));
    let n_a = parse(&a).paras.len();
    let r = reconcile(&saved, &[], &parse(&format!("{b}{a}")));
    let truth = |j: usize| if j < n_a { id(n_a + j) } else { id(j - n_a) };
    for (j, b) in r.blocks.iter().enumerate() {
        assert_eq!(b.id, Some(truth(j)), "block {j} was reassigned: {:?}", b.resolution);
    }
    assert!(r.orphaned.is_empty() && r.review.is_empty());
}

#[test]
fn twin_scenes_with_their_unique_block_rewritten_are_never_given_a_wrong_id() {
    let twin = |u: &str| scene("CUISINE", u, &[("CLARA", "Tu viens ?")]);
    let (_, saved) = saved(&format!("{}{}", twin("Elle ouvre la fenêtre."), twin("Il referme la fenêtre.")));
    let n = parse(&twin("x")).paras.len();
    let new = parse(&format!("{}{}", twin("Un chien aboie quelque part dans la rue voisine."), twin("La pluie commence à tomber sur les toits.")));
    let r = reconcile(&saved, &[], &new);
    for (j, b) in r.blocks.iter().enumerate().filter(|(j, _)| j % n != 1) {
        assert!(b.id.is_none_or(|got| got == id(j)), "block {j} took the id of the other twin: {:?}", b.resolution);
    }
    assert!(r.blocks.iter().enumerate().filter(|(j, _)| j % n == 1).all(|(_, b)| b.id.is_none()));
}

#[test]
fn deleting_one_of_two_identical_scenes_externally_is_flagged_not_guessed() {
    let twin = scene("CUISINE", "Elle ouvre la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let tail = scene("CAVE", "Il descend l'escalier.", &[("MARC", "Personne.")]);
    let (_, saved) = saved(&format!("{twin}{twin}{tail}"));
    let r = reconcile(&saved, &[], &parse(&format!("{twin}{tail}")));
    let n = parse(&twin).paras.len();
    assert!((0..n).all(|j| is_ambiguous(&r, j)), "{:?}", &r.blocks[..n]);
    assert!(r.blocks[n..].iter().all(|b| b.resolution == Resolution::Exact));
    assert!(r.review.iter().all(|x| x.candidates.len() == 1));
    assert!(r.orphaned.is_empty());
}

#[test]
fn an_explicit_correspondence_resolves_the_deletion_of_a_twin_scene() {
    let twin = scene("CUISINE", "Elle ouvre la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let tail = scene("CAVE", "Il descend l'escalier.", &[("MARC", "Personne.")]);
    let (_, saved) = saved(&format!("{twin}{twin}{tail}"));
    let n = parse(&twin).paras.len();
    let new = parse(&format!("{twin}{tail}"));
    let explicit: Vec<Correspondence> = (0..n).map(|k| Correspondence::new(id(n + k), &new.paras[k].text)).collect();
    let r = reconcile(&saved, &explicit, &new);
    for (k, b) in r.blocks[..n].iter().enumerate() {
        assert_eq!((b.id, &b.resolution), (Some(id(n + k)), &Resolution::Explicit));
    }
    assert!(r.blocks[n..].iter().all(|b| b.resolution == Resolution::Exact));
    assert_eq!(r.orphaned, (0..n).map(id).collect::<Vec<_>>());
}

#[test]
fn an_explicit_correspondence_is_applied_again_on_every_later_reconciliation() {
    let (_, saved) = saved(&two_scenes());
    let edited = two_scenes().replace("Oui, j'arrive dans une minute.", "Oui, j'arrive tout de suite.");
    let confirmed = Correspondence::new(id(5), "Oui, j'arrive tout de suite.");
    let r = reconcile(&saved, std::slice::from_ref(&confirmed), &parse(&edited));
    assert_eq!((r.blocks[5].id, &r.blocks[5].resolution), (Some(id(5)), &Resolution::Explicit));
    let later = reconcile(&saved, std::slice::from_ref(&confirmed), &parse(&format!("{edited}\nUne ligne ajoutée.\n")));
    assert_eq!(later.blocks[5].resolution, Resolution::Explicit);
}

#[test]
fn a_scene_moved_externally_takes_its_ids_along() {
    let s = |p: &str, a: &str| scene(p, a, &[("CLARA", &format!("Réplique de {p}.")), ("MARC", &format!("Réponse de {p}."))]);
    let (cuisine, salon, cave) = (s("CUISINE", ACTION_1), s("SALON", ACTION_2), s("CAVE", "Il descend l'escalier."));
    let (_, saved) = saved(&format!("{cuisine}{salon}{cave}"));
    let n = parse(&cuisine).paras.len();
    let r = reconcile(&saved, &[], &parse(&format!("{cave}{cuisine}{salon}")));
    for k in 0..n {
        assert_eq!(r.blocks[k].id, Some(id(2 * n + k)));
        assert_eq!(r.blocks[n + k].id, Some(id(k)));
        assert_eq!(r.blocks[2 * n + k].id, Some(id(n + k)));
    }
    assert!(r.blocks.iter().all(|b| b.resolution == Resolution::Exact));
    assert_eq!(r.moves.len(), 1);
    assert_eq!((r.moves[0].from, r.moves[0].to, r.moves[0].ids.len()), (2 * n, 0, n));
}

#[test]
fn a_scene_deleted_externally_orphans_its_ids_and_they_are_never_reused() {
    let (_, saved) = saved(&two_scenes());
    let kept = scene("SALON", ACTION_2, &[("MARC", "Tu as vu l'heure qu'il est ?"), ("CLARA", "Laisse-moi finir mon café tranquille.")]);
    let mut new = parse(&format!("{kept}\nUne scène toute neuve apparaît ici.\n"));
    let r = reconcile(&saved, &[], &new);
    assert_eq!(r.orphaned, (0..6).map(id).collect::<Vec<_>>());
    assert_eq!(r.blocks[r.blocks.len() - 1].resolution, Resolution::New);
    let amb = r.stamp(&mut new, &saved, &mut SeqGen(BASE - 1));
    assert!(amb.is_empty());
    let ids: Vec<BlockId> = new.paras.iter().filter_map(|p| p.id).collect();
    assert_eq!(ids.len(), new.paras.len());
    assert!(ids.iter().all(|i| !r.orphaned.contains(i)), "an orphaned id was handed out again");
    assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), ids.len());
}

#[test]
fn a_block_split_externally_keeps_its_id_on_the_first_part() {
    let head = "Clara coupe des oignons sous la lumière crue du néon, sans lever les yeux.";
    let tail = "Elle compte les minutes qui restent avant le retour de Marc.";
    let (_, saved) = saved(&format!("INT. CUISINE - JOUR\n\n{head} {tail}\n\nCLARA\nTu viens ?\n"));
    let r = reconcile(&saved, &[], &parse(&format!("INT. CUISINE - JOUR\n\n{head}\n\n{tail}\n\nCLARA\nTu viens ?\n")));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Split));
    assert_eq!((r.blocks[2].id, &r.blocks[2].resolution), (None, &Resolution::New));
    assert_eq!((r.splits[0].id, r.splits[0].parts.clone()), (id(1), vec![1, 2]));
    assert!(r.orphaned.is_empty());
}

#[test]
fn blocks_merged_externally_keep_the_first_id_and_retire_the_others() {
    let a = "Clara coupe des oignons sous la lumière crue du néon, sans lever les yeux.";
    let b = "Elle compte les minutes qui restent avant le retour de Marc.";
    let (_, saved) = saved(&format!("INT. CUISINE - JOUR\n\n{a}\n\n{b}\n\nCLARA\nTu viens ?\n"));
    let r = reconcile(&saved, &[], &parse(&format!("INT. CUISINE - JOUR\n\n{a} {b}\n\nCLARA\nTu viens ?\n")));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Merged));
    assert_eq!((r.merges[0].kept, r.merges[0].absorbed.clone(), r.merges[0].into), (id(1), vec![id(2)], 1));
    assert!(r.orphaned.is_empty(), "an absorbed block is merged, not orphaned: {:?}", r.orphaned);
}

#[test]
fn a_changed_heading_over_the_same_scene_keeps_the_scene_id() {
    let (_, saved) = saved(&two_scenes());
    let r = reconcile(&saved, &[], &parse(&two_scenes().replace("INT. CUISINE - JOUR", "INT. CUISINE - NUIT")));
    assert!(matches!(r.blocks[0].resolution, Resolution::Scored { .. }), "{:?}", r.blocks[0]);
    assert_eq!(r.blocks[0].id, Some(id(0)));
}

#[test]
fn a_renamed_heading_follows_its_unchanged_scene_body() {
    let (_, saved) = saved(&two_scenes());
    let r = reconcile(&saved, &[], &parse(&two_scenes().replace("INT. CUISINE - JOUR", "EXT. TERRASSE DU PHARE - AUBE")));
    assert_eq!(r.blocks[0].id, Some(id(0)), "{:?}", r.blocks[0]);
}

#[test]
fn text_in_another_unicode_form_or_line_ending_is_the_same_text() {
    let src = "INT. CUISINE - JOUR\n\nÀ l'œuvre, déjà prêt 🎬 pour la scène.\n\nCLARA\nÇa va ? 👍\n";
    let (_, saved) = saved(src);
    for variant in [src.nfd().collect::<String>(), src.replace('\n', "\r\n"), src.replace("scène.", "scène.   ")] {
        let r = reconcile(&saved, &[], &parse(&variant));
        assert!(r.blocks.iter().all(|b| b.resolution == Resolution::Exact), "{variant:?}: {:?}", r.blocks);
    }
    assert_eq!(normalize("e\u{301}\r\n"), "é");
}

#[test]
fn the_stored_fingerprint_of_a_block_is_the_raw_text_hash() {
    let (script, saved) = saved(&two_scenes());
    assert_eq!(saved.blocks[3].fingerprint, Fingerprint::of(&script.paras[3].text));
}

#[test]
fn stamping_reports_each_ambiguity_with_the_ids_the_candidates_now_have() {
    let twin = scene("CUISINE", "Elle ouvre la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let (_, saved) = saved(&format!("{twin}{twin}"));
    let mut new = parse(&twin);
    let r = reconcile(&saved, &[], &new);
    let amb = r.stamp(&mut new, &saved, &mut SeqGen(BASE - 1));
    assert_eq!(amb.len(), r.review.len());
    assert!(amb.iter().all(|a| a.old.is_some() && a.candidates.len() == 1));
    let saved_ids: Vec<BlockId> = saved.blocks.iter().map(|b| b.id).collect();
    assert!(new.paras.iter().all(|p| p.id.is_some_and(|i| !saved_ids.contains(&i))), "fresh ids must avoid the saved ones");
}

#[test]
fn a_stored_fingerprint_and_signature_come_back_as_they_were_saved() {
    let (script, saved) = saved(&two_scenes());
    for (b, p) in saved.blocks.iter().zip(&script.paras) {
        assert_eq!(Fingerprint::parse(b.fingerprint.as_str()).as_ref(), Some(&b.fingerprint));
        assert_eq!(storycraft_identity::Signature::decode(&b.signature.encode()), Some(storycraft_identity::Signature::of(&p.text)));
    }
    assert_eq!(Fingerprint::parse("v1:xyz"), None);
    assert_eq!(Fingerprint::parse(&format!("v2:{}", "0".repeat(64))), None);
}

const A1: &str = "Clara coupe des oignons sous la lumière crue du néon, sans lever les yeux.";
const A1_EDITED: &str = "Clara coupe des oignons sous la lumière crue du néon blafard, sans lever les yeux.";
const A2: &str = "Marc range les assiettes une par une, en comptant les fêlures de la faïence.";
const A3: &str = "Un chien aboie quelque part dehors pendant que la pluie tombe sur les toits.";

/// Three scenes of one cue and one line each: CUISINE (A1), SALON (A2), CAVE (A3).
fn probe_scenes() -> [String; 3] {
    [
        scene("CUISINE", A1, &[("CLARA", "Tu viens ? On t'attend depuis une heure déjà.")]),
        scene("SALON", A2, &[("MARC", "Tu as vu l'heure qu'il est ?")]),
        scene("CAVE", A3, &[("CLARA", "Personne ne répond ici.")]),
    ]
}

fn ids_of(r: &storycraft_identity::Reconciliation, range: std::ops::Range<usize>) -> Vec<Option<BlockId>> {
    r.blocks[range].iter().map(|b| b.id).collect()
}

#[test]
fn a_verbatim_copy_elsewhere_never_takes_the_id_of_an_original_edited_in_place() {
    let [a, b, c] = probe_scenes();
    let (_, saved) = saved(&format!("{a}{b}{c}"));
    let edited = a.replace(A1, A1_EDITED);
    let salon_with_copy = format!("INT. SALON - JOUR\n\n{A1}\n\n{A2}\n\nMARC\nTu as vu l'heure qu'il est ?\n\n");
    let r = reconcile(&saved, &[], &parse(&format!("{edited}{salon_with_copy}{c}")));
    assert!(matches!(r.blocks[1].resolution, Resolution::Scored { .. }), "{:?}", r.blocks[1]);
    assert_eq!(r.blocks[1].id, Some(id(1)));
    assert_eq!((r.blocks[5].id, &r.blocks[5].resolution), (None, &Resolution::New), "the copy is a new paragraph");
    assert!(r.review.is_empty());
}

#[test]
fn a_verbatim_copy_beside_an_edited_original_leaves_both_ambiguous() {
    let [a, b, c] = probe_scenes();
    let (_, saved) = saved(&format!("{a}{b}{c}"));
    let (head, tail) = a.split_once(&format!("{A1}\n\n")).expect("action");
    for (label, pair) in [("after", [A1_EDITED, A1]), ("before", [A1, A1_EDITED])] {
        let new = format!("{head}{}\n\n{}\n\n{tail}{b}{c}", pair[0], pair[1]);
        let r = reconcile(&saved, &[], &parse(&new));
        assert!(is_ambiguous(&r, 1) && is_ambiguous(&r, 2), "copy {label}: {:?}", &r.blocks[1..3]);
        assert_eq!(r.review.iter().map(|x| (x.old, x.candidates.clone())).collect::<Vec<_>>(), vec![(id(1), vec![1, 2])], "copy {label}");
        assert!(r.orphaned.is_empty());
    }
}

#[test]
fn an_original_edited_and_moved_while_its_verbatim_copy_stays_is_settled_by_placement() {
    let [a, b, c] = probe_scenes();
    let (_, saved) = saved(&format!("{a}{b}{c}"));
    let moved = b.replacen("\n\n", &format!("\n\n{A1_EDITED}\n\n"), 1);
    let r = reconcile(&saved, &[], &parse(&format!("{a}{moved}{c}")));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Exact));
    assert_eq!((r.blocks[5].id, &r.blocks[5].resolution), (None, &Resolution::New));
}

#[test]
fn a_scene_pasted_above_itself_is_flagged_and_pasted_at_the_end_is_new() {
    let [a, b, c] = probe_scenes();
    let (_, saved) = saved(&format!("{a}{b}{c}"));
    let n = parse(&a).paras.len();
    let above = reconcile(&saved, &[], &parse(&format!("{a}{a}{b}{c}")));
    assert!((0..2 * n).all(|j| is_ambiguous(&above, j)), "{:?}", &above.blocks[..2 * n]);
    assert!(above.blocks[2 * n..].iter().all(|b| b.resolution == Resolution::Exact));
    let end = reconcile(&saved, &[], &parse(&format!("{a}{b}{c}{a}")));
    let total = end.blocks.len();
    assert!(end.blocks[..total - n].iter().all(|b| b.resolution == Resolution::Exact));
    assert!(end.blocks[total - n..].iter().all(|b| b.id.is_none() && b.resolution == Resolution::New));
}

#[test]
fn identical_twin_scenes_reordered_are_flagged_and_never_swapped() {
    let twin = scene("CUISINE", "Elle ouvre la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let tail = scene("CAVE", "Il descend l'escalier.", &[("MARC", "Personne.")]);
    let n = parse(&twin).paras.len();
    let m = parse(&tail).paras.len();
    // T T tail -> T tail T, and T tail T -> T T tail.
    for (before, after) in
        [(format!("{twin}{twin}{tail}"), format!("{twin}{tail}{twin}")), (format!("{twin}{tail}{twin}"), format!("{twin}{twin}{tail}"))]
    {
        let (_, saved) = saved(&before);
        let r = reconcile(&saved, &[], &parse(&after));
        let twins_at: Vec<usize> = (0..r.blocks.len()).filter(|&j| r.blocks[j].resolution != Resolution::Exact).collect();
        assert_eq!(twins_at.len(), 2 * n, "{:?}", r.blocks);
        assert!(twins_at.iter().all(|&j| r.blocks[j].id.is_none()), "a twin took an id by position: {:?}", r.blocks);
        assert!(!r.review.is_empty(), "the twins' ids must wait in review, not vanish");
        assert!(r.blocks.iter().filter(|b| b.resolution == Resolution::Exact).count() == m);
    }
}

#[test]
fn identical_twin_scenes_with_the_tail_moved_above_them_lose_their_ids_but_never_swap() {
    // Known recall loss (P3c): nothing links the twins to their old place.
    let twin = scene("CUISINE", "Elle ouvre la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let tail = scene("CAVE", "Il descend l'escalier.", &[("MARC", "Personne.")]);
    let n = parse(&twin).paras.len();
    let (_, saved) = saved(&format!("{twin}{twin}{tail}"));
    let r = reconcile(&saved, &[], &parse(&format!("{tail}{twin}{twin}")));
    let m = parse(&tail).paras.len();
    assert!(r.blocks[m..].iter().all(|b| b.id.is_none()));
    assert_eq!(r.orphaned.len(), 2 * n);
}

#[test]
fn identical_twin_scenes_left_where_they_are_keep_their_ids() {
    let twin = scene("CUISINE", "Elle ouvre la fenêtre.", &[("CLARA", "Tu viens ?")]);
    let tail = scene("CAVE", "Il descend l'escalier.", &[("MARC", "Personne.")]);
    let src = format!("{twin}{twin}{tail}");
    let (_, saved) = saved(&src);
    let r = reconcile(&saved, &[], &parse(&src));
    assert!(r.blocks.iter().enumerate().all(|(j, b)| b.resolution == Resolution::Exact && b.id == Some(id(j))));
}

#[test]
fn a_block_rewritten_to_two_thirds_similarity_is_flagged_not_matched() {
    let (_, saved) = saved(&two_scenes());
    let rewritten = two_scenes().replace(ACTION_1, "Marc range les oignons sous la lumière du soir, sans oser lever la tête.");
    let sim = storycraft_identity::Signature::of(ACTION_1)
        .similarity(&storycraft_identity::Signature::of("Marc range les oignons sous la lumière du soir, sans oser lever la tête."));
    assert!((0.66..0.69).contains(&sim), "the fixture sentence drifted: {sim}");
    let r = reconcile(&saved, &[], &parse(&rewritten));
    assert!(is_ambiguous(&r, 1), "{:?}", r.blocks[1]);
    assert_eq!(ids_of(&r, 1..2), vec![None]);
}

#[test]
fn a_block_edited_to_three_quarters_similarity_is_matched_in_place() {
    let (_, saved) = saved(&two_scenes());
    let edited = two_scenes().replace(ACTION_1, "Clara coupe des oignons sous la lumière du néon, sans plus rien dire.");
    let r = reconcile(&saved, &[], &parse(&edited));
    assert!(matches!(r.blocks[1].resolution, Resolution::Scored { .. }), "{:?}", r.blocks[1]);
    assert_eq!(r.blocks[1].id, Some(id(1)));
}

#[test]
fn a_verbatim_paragraph_with_one_matched_neighbour_is_flagged_against_its_edited_variant() {
    let [a, b, c] = probe_scenes();
    let (_, saved) = saved(&format!("{a}{b}{c}"));
    // The action keeps its text and its heading, but a line is inserted after it; the edited
    // variant of the same action sits in another scene.
    let a_inserted = a.replacen(&format!("{A1}\n\n"), &format!("{A1}\n\nUne ligne toute neuve s'intercale ici.\n\n"), 1);
    let b_variant = b.replacen("\n\n", &format!("\n\n{A1_EDITED}\n\n"), 1);
    let r = reconcile(&saved, &[], &parse(&format!("{a_inserted}{b_variant}{c}")));
    let variant = parse(&a_inserted).paras.len() + 1;
    assert!(is_ambiguous(&r, 1), "the verbatim paragraph was settled on one neighbour: {:?}", r.blocks[1]);
    assert!(is_ambiguous(&r, variant), "{:?}", r.blocks[variant]);
    assert_eq!(r.review.iter().map(|x| (x.old, x.candidates.clone())).collect::<Vec<_>>(), vec![(id(1), vec![1, variant])]);
}

#[test]
fn a_verbatim_paragraph_with_both_neighbours_matched_keeps_its_id_against_an_edited_variant() {
    let [a, b, c] = probe_scenes();
    let (_, saved) = saved(&format!("{a}{b}{c}"));
    let b_variant = b.replacen("\n\n", &format!("\n\n{A1_EDITED}\n\n"), 1);
    let r = reconcile(&saved, &[], &parse(&format!("{a}{b_variant}{c}")));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Exact));
}

#[test]
fn a_verbatim_copy_never_takes_the_id_of_a_block_whose_pieces_are_still_in_the_file() {
    let [a, b, c] = probe_scenes();
    let (_, saved) = saved(&format!("{a}{b}{c}"));
    let (head, tail) = ("Clara coupe des oignons dans une lumière", "crue du néon, sans jamais lever les yeux.");
    let (o, h, t) = (storycraft_identity::Signature::of(A1), storycraft_identity::Signature::of(head), storycraft_identity::Signature::of(tail));
    assert!(o.similarity(&h) < 0.70 && o.similarity(&t) < 0.70, "the pieces drifted: {} {}", o.similarity(&h), o.similarity(&t));
    let cut = a.replace(A1, &format!("{head}\n\n{tail}"));
    let salon_with_copy = format!("INT. SALON - JOUR\n\n{A1}\n\n{A2}\n\nMARC\nTu as vu l'heure qu'il est ?\n\n");
    let r = reconcile(&saved, &[], &parse(&format!("{cut}{salon_with_copy}{c}")));
    let copy = parse(&cut).paras.len() + 1;
    assert_eq!(parse(&format!("{cut}{salon_with_copy}")).paras[copy].text, A1);
    assert_eq!(r.blocks[copy].id, None, "the copy took the id: {:?}", r.blocks[copy]);
}

#[test]
fn an_edited_templated_line_does_not_put_the_lines_that_look_like_it_in_doubt() {
    let src = long_doc::fountain(8);
    let (_, saved) = saved(&src);
    let edited = src.replace("Réplique numéro 3.1 : « l'œuvre", "Réplique numéro 3.1 : « mais l'œuvre");
    assert_ne!(src, edited);
    let r = reconcile(&saved, &[], &parse(&edited));
    let others = r.blocks.iter().filter(|b| !matches!(b.resolution, Resolution::Exact)).count();
    assert_eq!(others, 1, "{:?}", r.blocks.iter().filter(|b| !matches!(b.resolution, Resolution::Exact)).collect::<Vec<_>>());
    assert!(r.blocks.iter().any(|b| matches!(b.resolution, Resolution::Scored { .. })));
}

#[test]
fn two_scenes_that_swap_their_heading_text_are_flagged_and_never_swapped_silently() {
    let (_, saved) = saved(&two_scenes());
    let swapped = two_scenes().replace("INT. CUISINE", "INT. TMP").replace("INT. SALON", "INT. CUISINE").replace("INT. TMP", "INT. SALON");
    let r = reconcile(&saved, &[], &parse(&swapped));
    for j in [0, 6] {
        assert!(is_ambiguous(&r, j), "heading {j}: {:?}", r.blocks[j]);
        assert_eq!(r.blocks[j].id, None);
    }
    let kept: Vec<_> = (0..12).filter(|j| ![0, 6].contains(j)).map(|j| r.blocks[j].id).collect();
    let expected: Vec<_> = (0..12).filter(|j| ![0, 6].contains(j)).map(|j| Some(id(j))).collect();
    assert_eq!(kept, expected, "the bodies keep their ids");
}

#[test]
fn a_scene_heading_kept_verbatim_over_a_rewritten_body_keeps_its_id() {
    let (_, saved) = saved(&two_scenes());
    let rewritten = two_scenes().replace(ACTION_1, "Elle fixe la fenêtre.").replace("Tu viens ? On t'attend depuis une heure déjà.", "Rien du tout.");
    let r = reconcile(&saved, &[], &parse(&rewritten));
    assert_eq!(r.blocks[0].id, Some(id(0)), "{:?}", r.blocks[0]);
    assert_eq!(r.blocks[6].id, Some(id(6)), "{:?}", r.blocks[6]);
}

fn short_head_script(head: &[&str]) -> String {
    format!("INT. CUISINE - JOUR\n\n{}\n\nCLARA\nTu viens ?\n\n", head.join("\n\n"))
}

#[test]
fn a_block_split_after_a_short_first_sentence_keeps_its_id_on_the_first_part() {
    let (_, saved) = saved(&short_head_script(&[&format!("Il rit. {ACTION_2}")]));
    let r = reconcile(&saved, &[], &parse(&short_head_script(&["Il rit.", ACTION_2])));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Split));
    assert_eq!(r.blocks[2].id, None, "{:?}", r.blocks[2]);
    assert_eq!(r.splits.len(), 1);
}

#[test]
fn blocks_merged_after_a_short_first_sentence_keep_the_first_id() {
    let (_, saved) = saved(&short_head_script(&["Il rit.", ACTION_2]));
    let r = reconcile(&saved, &[], &parse(&short_head_script(&[&format!("Il rit. {ACTION_2}")])));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Merged));
    assert_eq!((r.merges[0].kept, r.merges[0].absorbed.clone()), (id(1), vec![id(2)]));
}

#[test]
fn a_split_part_that_another_saved_block_also_resembles_is_flagged_not_given_that_blocks_id() {
    let head = "Clara coupe des oignons sous la lumière crue du néon.";
    let body = |actions: &[String]| format!("INT. CUISINE - JOUR\n\n{}\n\nCLARA\nTu viens ?\n\n", actions.join("\n\n"));
    let (_, saved) = saved(&body(&[format!("{head} {ACTION_2}"), format!("{ACTION_2} Encore.")]));
    let r = reconcile(&saved, &[], &parse(&body(&[head.to_string(), ACTION_2.to_string()])));
    assert!(r.splits.is_empty(), "{:?}", r.splits);
    for j in [1, 2] {
        assert!(is_ambiguous(&r, j) && r.blocks[j].id.is_none(), "{j}: {:?}", r.blocks[j]);
    }
    assert!(r.orphaned.is_empty(), "{:?}", r.orphaned);
}

#[test]
fn blocks_merged_into_a_paragraph_ending_with_a_short_one_keep_the_first_id() {
    let body = |actions: &[String]| format!("INT. CUISINE - JOUR\n\n{}\n\nCLARA\nTu viens ?\n\n", actions.join("\n\n"));
    let (_, saved) = saved(&body(&[ACTION_2.to_string(), "Il rit.".to_string()]));
    let r = reconcile(&saved, &[], &parse(&body(&[format!("{ACTION_2} Il rit.")])));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Merged));
    assert_eq!((r.merges[0].kept, r.merges[0].absorbed.clone()), (id(1), vec![id(2)]));
    assert!(r.orphaned.is_empty(), "{:?}", r.orphaned);
}

#[test]
fn a_block_split_before_a_short_last_sentence_keeps_its_id_on_the_first_part() {
    let body = |actions: &[String]| format!("INT. CUISINE - JOUR\n\n{}\n\nCLARA\nTu viens ?\n\n", actions.join("\n\n"));
    let (_, saved) = saved(&body(&[format!("{ACTION_2} Il rit.")]));
    let r = reconcile(&saved, &[], &parse(&body(&[ACTION_2.to_string(), "Il rit.".to_string()])));
    assert_eq!((r.blocks[1].id, &r.blocks[1].resolution), (Some(id(1)), &Resolution::Split));
    assert_eq!(r.blocks[2].id, None, "{:?}", r.blocks[2]);
}

fn assert_ids_keep_their_kind(saved: &SavedMapping, r: &storycraft_identity::Reconciliation, new: &scriptcraft_doc::Script) {
    for (j, b) in r.blocks.iter().enumerate() {
        if let Some(old) = b.id.and_then(|g| saved.blocks.iter().find(|s| s.id == g)) {
            assert_eq!(old.kind, new.paras[j].element, "{j}: {b:?}");
        }
    }
}

#[test]
fn a_cut_never_gives_the_id_of_an_action_to_a_paragraph_of_another_kind() {
    let head = "Clara coupe des oignons sous la lumière crue du néon.";
    let (_, saved) = saved(&format!("INT. CUISINE - JOUR\n\n{head} {ACTION_2}\n\nCLARA\nTu viens ?\n\n"));
    let new = parse(&format!("INT. CUISINE - JOUR\n\nCLARA\n{head}\n\n{ACTION_2}\n\nCLARA\nTu viens ?\n\n"));
    let r = reconcile(&saved, &[], &new);
    assert!(r.splits.is_empty(), "{:?}", r.splits);
    assert_ids_keep_their_kind(&saved, &r, &new);
}

#[test]
fn a_join_never_keeps_the_id_of_a_block_of_another_kind() {
    let head = "Clara coupe des oignons sous la lumière crue du néon.";
    let (_, saved) = saved(&format!("INT. CUISINE - JOUR\n\nCLARA\n{head}\n\n{ACTION_2}\n\nCLARA\nTu viens ?\n\n"));
    let new = parse(&format!("INT. CUISINE - JOUR\n\n{head} {ACTION_2}\n\nCLARA\nTu viens ?\n\n"));
    let r = reconcile(&saved, &[], &new);
    assert!(r.merges.is_empty(), "{:?}", r.merges);
    assert_ids_keep_their_kind(&saved, &r, &new);
}
