//! SC-004a compatibility gate, condition 1 (collaboration patch path) and condition 4 (patch
//! hash). Ids are set explicitly; messages go through the JSON wire format like the transport.

use scriptcraft_collab::{Client, Event, Host, Out, PROTO, Patch, ToHost, ToPeer, apply, decode, diff, encode, hunks, merge3};
use scriptcraft_doc::{BlockId, Element, Para, Pos, Script};
use std::collections::VecDeque;

fn script(items: &[(Element, &str)]) -> Script {
    let mut s = Script::from_paras(items.iter().map(|(e, t)| Para::new(*e, *t)).collect()).unwrap();
    set_ids(&mut s, None);
    s
}

fn set_ids(s: &mut Script, base: Option<u128>) {
    for (i, p) in s.paras.iter_mut().enumerate() {
        p.id = base.map(|b| BlockId(b + i as u128));
    }
}

fn ids(s: &Script) -> Vec<Option<u128>> {
    s.paras.iter().map(|p| p.id.map(|i| i.0)).collect()
}

fn sample() -> Script {
    script(&[
        (Element::SceneHeading, "INT. DINER - NIGHT"),
        (Element::Action, "Margo wipes the counter."),
        (Element::Character, "MARGO"),
        (Element::Dialogue, "Closing time."),
        (Element::SceneHeading, "EXT. PARKING LOT - CONTINUOUS"),
        (Element::Action, "Rain."),
    ])
}

fn wire<T: serde::Serialize + for<'de> serde::Deserialize<'de>>(m: &T) -> T {
    decode(encode(m).as_bytes()).expect("message survives the wire")
}

/// A host and its clients, with every message passed through JSON.
struct Rig {
    host: Host,
    peers: Vec<(u32, Client, Script)>,
}

impl Rig {
    fn new(doc: Script) -> Self {
        Rig { host: Host::new(doc, "key", "host"), peers: Vec::new() }
    }

    /// A peer joins; `strip_ids` simulates a peer that predates the field and drops it.
    fn join(&mut self, id: u32, strip_ids: bool) {
        self.host.opened(id);
        let outs = self.host.receive(id, wire(&ToHost::Hello { proto: PROTO, key: "key".into(), name: format!("p{id}") }));
        let welcome = outs.iter().find_map(|o| match o {
            Out::To(to, ToPeer::Welcome { version, script, .. }) if *to == id => Some((*version, (**script).clone())),
            _ => None,
        });
        let (version, mut script) = welcome.expect("welcome");
        let script_after_wire = {
            let m = wire(&ToPeer::Welcome { id, version, script: Box::new(script.clone()) });
            match m {
                ToPeer::Welcome { script, .. } => *script,
                _ => unreachable!(),
            }
        };
        script = script_after_wire;
        if strip_ids {
            set_ids(&mut script, None);
        }
        self.peers.push((id, Client::new(id, version, script.clone()), script));
    }

    fn local(&mut self, id: u32) -> &mut Script {
        &mut self.peers.iter_mut().find(|p| p.0 == id).expect("peer").2
    }

    fn pump(&mut self, first: Vec<Out>) {
        let mut queue: VecDeque<Out> = first.into();
        while let Some(out) = queue.pop_front() {
            let targets: Vec<(u32, ToPeer)> = match out {
                Out::To(id, m) => vec![(id, m)],
                Out::All(m) => self.host.joined().into_iter().map(|id| (id, m.clone())).collect(),
                Out::Close(_) => Vec::new(),
            };
            for (id, m) in targets {
                let Some((_, client, local)) = self.peers.iter_mut().find(|p| p.0 == id) else { continue };
                let (event, reply) = client.receive(wire(&m), local);
                if let Event::Script(s) = event {
                    *local = *s;
                }
                if let Some(r) = reply {
                    queue.extend(self.host.receive(id, wire(&r)));
                }
            }
        }
    }

    /// Every peer sends what it has, then everything settles.
    fn settle(&mut self) {
        for _ in 0..6 {
            let mut sent = false;
            let ids: Vec<u32> = self.peers.iter().map(|p| p.0).collect();
            for id in ids {
                let Some((_, client, local)) = self.peers.iter_mut().find(|p| p.0 == id) else { continue };
                if let Some(msg) = client.outgoing(local) {
                    sent = true;
                    let outs = self.host.receive(id, wire(&msg));
                    self.pump(outs);
                }
            }
            if !sent {
                break;
            }
        }
    }
}

// ---- condition 1: the patch path ----

#[test]
fn patch_with_ids_round_trips_through_json_and_applies() {
    let mut a = sample();
    set_ids(&mut a, Some(100));
    let mut b = a.clone();
    b.insert_text(Pos::new(1, 6), "slowly ").unwrap();
    b.split(Pos::new(3, 4), Element::Dialogue).unwrap();
    let patch = diff(&a, &b);
    let back: Patch = wire(&patch);
    assert_eq!(back, patch);
    let applied = apply(&a, &back).unwrap();
    assert_eq!(applied, b);
    assert_eq!(ids(&applied), ids(&b));
    assert!(encode(&patch).contains("\"id\":\"00000000-0000-0000-0000-000000000065\""), "{}", encode(&patch));
}

#[test]
fn a_patch_written_before_the_field_existed_still_applies() {
    let old_patch = r#"{"hunks":[{"at":1,"del":1,"ins":[{"element":"action","text":"New."}]}]}"#;
    let p: Patch = serde_json::from_str(old_patch).unwrap();
    let mut base = sample();
    set_ids(&mut base, Some(100));
    let out = apply(&base, &p).unwrap();
    assert_eq!(out.paras[1].text, "New.");
    assert_eq!(out.paras[1].id, None);
    assert_eq!(ids(&out)[0], Some(100));
}

#[test]
fn ids_travel_through_host_and_clients_and_every_window_converges() {
    let mut doc = sample();
    set_ids(&mut doc, Some(100));
    let mut rig = Rig::new(doc.clone());
    rig.join(1, false);
    rig.join(2, false);
    assert_eq!(ids(rig.local(1)), ids(&doc), "the welcome carries the ids");

    rig.local(1).insert_text(Pos::new(1, 6), "slowly ").unwrap();
    rig.local(2).split(Pos::new(3, 4), Element::Dialogue).unwrap();
    rig.settle();

    let host_doc = rig.host.doc().clone();
    assert_eq!(*rig.local(1), host_doc);
    assert_eq!(*rig.local(2), host_doc);
    assert_eq!(host_doc.paras[1].text, "Margo slowly wipes the counter.");
    assert_eq!(host_doc.paras.len(), 7);
    assert_eq!(ids(&host_doc), [Some(100), Some(101), Some(102), Some(103), None, Some(104), Some(105)]);
}

/// Consequence to know: PROTO is unchanged, so a peer that drops the field strips the id of every
/// paragraph it edits, and the host accepts that.
#[test]
fn an_id_less_peer_editing_a_paragraph_strips_its_id_on_the_host() {
    let mut doc = sample();
    set_ids(&mut doc, Some(100));
    let mut rig = Rig::new(doc);
    rig.join(1, true);
    rig.local(1).insert_text(Pos::new(1, 6), "slowly ").unwrap();
    rig.settle();
    let host_ids = ids(rig.host.doc());
    assert_eq!(host_ids[0], Some(100), "untouched paragraphs keep their id");
    assert_eq!(host_ids[1], None, "the edited paragraph lost it");
    assert_eq!(host_ids[2..], [Some(102), Some(103), Some(104), Some(105)]);
}

/// Consequence to know: two peers that mint ids independently converge on content, and the host's
/// ids win.
#[test]
fn peers_that_stamp_independently_converge_and_the_host_ids_win() {
    let mut rig = Rig::new(sample());
    rig.join(1, false);
    rig.join(2, false);
    set_ids(rig.local(1), Some(1000));
    set_ids(rig.local(2), Some(2000));
    rig.local(1).insert_text(Pos::new(1, 6), "slowly ").unwrap();
    rig.local(2).insert_text(Pos::new(5, 0), "Heavy ").unwrap();
    rig.settle();
    let host_doc = rig.host.doc().clone();
    assert_eq!(*rig.local(1), host_doc);
    assert_eq!(*rig.local(2), host_doc);
    assert_eq!(host_doc.paras[1].text, "Margo slowly wipes the counter.");
    assert_eq!(host_doc.paras[5].text, "Heavy Rain.");
    let host_ids = ids(&host_doc);
    assert!(host_ids.iter().all(Option::is_some), "{host_ids:?}");
    let mut uniq = host_ids.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), host_ids.len(), "no duplicated id after the merge: {host_ids:?}");
}

// ---- condition 4: the patch hash and the equality shortcuts ----

/// `para_hash` hashes the serialised paragraph: an id-only difference is a hunk, as a text
/// difference is. With no ids on either side nothing changes.
#[test]
fn hunks_see_an_id_only_difference_but_not_when_both_sides_have_no_ids() {
    let plain = sample();
    assert!(hunks(&plain.paras, &plain.paras.clone()).is_empty());
    let mut a = sample();
    let mut b = sample();
    set_ids(&mut a, Some(100));
    set_ids(&mut b, Some(200));
    assert_eq!(hunks(&a.paras, &b.paras).iter().map(|h| h.ins.len()).sum::<usize>(), 6);
    assert!(hunks(&a.paras, &a.paras.clone()).is_empty());
}

/// Stamping an open session's document is a whole-document patch.
#[test]
fn stamping_a_shared_document_is_a_full_patch() {
    let plain = sample();
    let mut stamped = plain.clone();
    set_ids(&mut stamped, Some(100));
    let p = diff(&plain, &stamped);
    assert_eq!(p.hunks.iter().map(|h| h.ins.len()).sum::<usize>(), plain.paras.len());
    assert_eq!(apply(&plain, &p).unwrap(), stamped);
}

#[test]
fn hunks_for_a_real_edit_are_the_same_with_and_without_ids() {
    let edit = |s: &mut Script| {
        s.insert_text(Pos::new(1, 6), "slowly ").unwrap();
        s.delete_range(Pos::new(3, 0), Pos::new(3, 8));
    };
    let spans = |h: Vec<scriptcraft_collab::Hunk>| h.into_iter().map(|h| (h.at, h.del, h.ins.len())).collect::<Vec<_>>();
    let a = sample();
    let mut b = a.clone();
    edit(&mut b);
    let mut a_ids = a.clone();
    set_ids(&mut a_ids, Some(100));
    let mut b_ids = a_ids.clone();
    edit(&mut b_ids);
    assert_eq!(spans(hunks(&a_ids.paras, &b_ids.paras)), spans(hunks(&a.paras, &b.paras)));
}

#[test]
fn merge3_gives_the_same_text_with_and_without_ids() {
    let base = sample();
    let mut ours = base.clone();
    ours.insert_text(Pos::new(1, 6), "slowly ").unwrap();
    let mut theirs = base.clone();
    theirs.insert_text(Pos::new(3, 0), "Well, ").unwrap();
    let texts = |s: &Script| s.paras.iter().map(|p| p.text.clone()).collect::<Vec<_>>();
    let plain = merge3(&base, &ours, &theirs);

    let (mut b, mut o, mut t) = (base.clone(), ours.clone(), theirs.clone());
    for s in [&mut b, &mut o, &mut t] {
        set_ids(s, Some(100));
    }
    let with_ids = merge3(&b, &o, &t);
    assert_eq!(texts(&with_ids), texts(&plain));
    assert_eq!(ids(&with_ids), (100..106).map(|i| Some(i as u128)).collect::<Vec<_>>());

    // Same content, ids minted separately on each side: the text is unchanged and ours wins.
    let (mut o2, mut t2) = (ours.clone(), theirs.clone());
    set_ids(&mut o2, Some(1000));
    set_ids(&mut t2, Some(2000));
    let split_brain = merge3(&base, &o2, &t2);
    assert_eq!(texts(&split_brain), texts(&plain));
    assert_eq!(ids(&split_brain), (1000..1006).map(|i| Some(i as u128)).collect::<Vec<_>>());
}
