//! What a store persists of a saved block (SC-005b): its element kind with its signature, and an id the
//! author vouches for.

use scriptcraft_doc::{BlockId, Element, Para, Script};
use storycraft_identity::{Cause, EventKind, Fingerprint, Identity, Revival, Signature, decode_saved_signature, encode_saved_signature};

#[test]
fn the_persisted_signature_round_trips_with_its_element_kind() {
    for kind in Element::ALL {
        let sig = Signature::of("Tu viens ? On t'attend depuis une heure déjà.");
        let text = encode_saved_signature(kind, &sig);
        assert_eq!(decode_saved_signature(&text), Some((Some(kind), sig)), "{text}");
    }
}

#[test]
fn a_bare_signature_decodes_without_a_kind_and_garbage_decodes_to_nothing() {
    let sig = Signature::of("Oui.");
    assert_eq!(decode_saved_signature(&sig.encode()), Some((None, sig)));
    for bad in ["", "nope;s1:0:0:0:0:", "dialogue;s2:0:0:0:0:", "dialogue;", ";", "s1:zz"] {
        assert_eq!(decode_saved_signature(bad), None, "{bad:?}");
    }
}

fn script(texts: &[&str]) -> Script {
    Script::from_paras(texts.iter().map(|t| Para::new(Element::Action, *t)).collect()).unwrap()
}

#[test]
fn a_vouched_id_is_taken_back_only_by_the_paragraph_with_the_vouched_text() {
    let mut id = Identity::new();
    let mut old = script(&["one", "two"]);
    id.open(&mut old);
    let saved = BlockId(0xABCDEF);
    id.expect_revival(saved, Fingerprint::of("two, reworded"));

    let mut elsewhere = old.clone();
    elsewhere.paras[1].text = "something else".into();
    elsewhere.paras[1].id = Some(saved);
    let mut o = old.clone();
    id.complete(&mut o, &mut elsewhere, Cause::Command);
    assert_ne!(elsewhere.paras[1].id, Some(saved), "another text does not take the id");

    let mut again = Identity::new();
    let mut old = script(&["one", "two"]);
    again.open(&mut old);
    again.expect_revival(saved, Fingerprint::of("two, reworded"));
    let mut new = old.clone();
    new.paras[1].text = "two, reworded".into();
    new.paras[1].id = Some(saved);
    let mut o = old.clone();
    again.complete(&mut o, &mut new, Cause::Command);
    assert_eq!(new.paras[1].id, Some(saved));
    assert!(again.events().iter().any(|e| e.kind == EventKind::Revived { id: saved, how: Revival::Fingerprint }));
    assert!(!again.is_retired(saved));
}

#[test]
fn vouching_for_a_live_id_changes_nothing() {
    let mut id = Identity::new();
    let mut s = script(&["one"]);
    id.open(&mut s);
    let live = s.paras[0].id.unwrap();
    id.expect_revival(live, Fingerprint::of("x"));
    assert!(!id.is_retired(live));
}
