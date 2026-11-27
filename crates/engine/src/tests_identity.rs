//! SC-004a compatibility gate, conditions 1 and 2 at the session layer: ids through commands,
//! undo and redo, the clipboard and the collaboration entry point `apply_remote`. Ids are set
//! explicitly; the assertions that depend on the stamper test `cfg!(feature = "identity-stamp")`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use scriptcraft_doc::{BlockId, Pos, Script};
use serde_json::{Value, json};

use crate::{Selection, Session, cmd};

const BASE: u128 = 1000;

fn stamped_sample() -> Session {
    let mut s = Session::sample();
    for (i, p) in s.script.paras.iter_mut().enumerate() {
        p.id = Some(BlockId(BASE + i as u128));
    }
    s
}

fn ids(s: &Script) -> Vec<Option<u128>> {
    s.paras.iter().map(|p| p.id.map(|i| i.0)).collect()
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn caret(s: &mut Session, para: usize, off: usize) {
    s.sel = Selection::caret(Pos::new(para, off));
}

fn duplicates(s: &Script) -> Vec<u128> {
    let mut seen = std::collections::HashSet::new();
    let mut dup: Vec<u128> = s.paras.iter().filter_map(|p| p.id).map(|i| i.0).filter(|i| !seen.insert(*i)).collect();
    dup.sort_unstable();
    dup.dedup();
    dup
}

#[test]
fn typing_enter_and_undo_keep_ids_with_their_text() {
    let mut s = stamped_sample();
    let original = s.script.clone();
    let n = original.paras.len();
    let target = 3;
    let len = s.script.paras[target].text.len();
    assert!(len > 2, "{:?}", s.script.paras[target].text);

    caret(&mut s, target, 1);
    run(&mut s, "text.insert", json!({"text": "x"}));
    assert_eq!(ids(&s.script), ids(&original), "typing inside a block keeps every id");

    caret(&mut s, target, 2);
    run(&mut s, "text.enter", json!({}));
    assert_eq!(s.script.paras.len(), n + 1);
    assert_eq!(s.script.paras[target].id, original.paras[target].id, "the head keeps the id");
    assert_eq!(s.script.paras[target + 1].id.is_some(), cfg!(feature = "identity-stamp"), "the tail is a new block");
    assert_eq!(s.script.paras[target + 2].id, original.paras[target + 1].id, "later blocks are untouched");

    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.script, original, "undo restores ids with the text");
    run(&mut s, "edit.redo", json!({}));
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(s.script.paras.len(), n + 1);
    assert_eq!(s.script.paras[target].id, original.paras[target].id);
}

#[test]
fn enter_at_the_start_of_a_block_keeps_the_id_on_the_original_text() {
    let mut s = stamped_sample();
    let original = s.script.clone();
    caret(&mut s, 3, 0);
    run(&mut s, "text.enter", json!({}));
    let moved = s.script.paras.iter().position(|p| p.id == original.paras[3].id).expect("id still present");
    assert_eq!(s.script.paras[moved].text, original.paras[3].text, "the id stays on its text");
}

#[test]
fn scene_move_and_its_undo_carry_ids_with_the_scene() {
    let mut s = stamped_sample();
    let original = s.script.clone();
    run(&mut s, "scene.move", json!({"from": 1, "to": 3}));
    let mut after = ids(&s.script);
    let mut before = ids(&original);
    assert_ne!(after, before);
    after.sort();
    before.sort();
    assert_eq!(after, before, "the same ids, in another order");
    for p in &s.script.paras {
        let o = original.paras.iter().find(|o| o.id == p.id).expect("id from the original");
        assert_eq!(o.text, p.text, "an id never changes text on a move");
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.script, original);
}

#[test]
fn selection_delete_across_blocks_hands_the_id_to_the_surviving_text() {
    let mut s = stamped_sample();
    let heads: Vec<usize> =
        s.script.paras.iter().enumerate().filter(|(_, p)| p.element == scriptcraft_doc::Element::SceneHeading).map(|(i, _)| i).collect();
    let (a, b) = (heads[0], heads[1]);
    let (id_a, id_b) = (s.script.paras[a].id, s.script.paras[b].id);
    let text_b = s.script.paras[b].text.clone();
    s.sel = Selection { anchor: Pos::new(a, 0), focus: Pos::new(b, 0) };
    run(&mut s, "text.delete", json!({}));
    let survivor = &s.script.paras[a];
    assert_eq!(survivor.text, text_b);
    assert_eq!(survivor.id, id_b, "heading-to-heading delete: the id follows the surviving text");
    assert!(!s.script.paras.iter().any(|p| p.id == id_a), "the removed block's id is gone");
}

/// Consequence to know: the clipboard paths leave duplicate ids for the central completion to
/// resolve. Copy/Paste clones ids (the ADR's `paste_paras` point is not implemented here); a cut
/// leaves an emptied or half-cut block that keeps the id the pasted copy also carries.
#[test]
fn clipboard_round_trips_leave_duplicate_ids_for_the_completion_to_resolve() {
    let mut s = stamped_sample();
    s.sel = Selection { anchor: Pos::new(1, 0), focus: Pos::new(3, 2) };
    let clip = run(&mut s, "edit.copy", json!({}));
    caret(&mut s, 6, 0);
    run(&mut s, "edit.paste", json!({"text": clip["text"]}));
    let dup = duplicates(&s.script);
    assert!(!dup.is_empty(), "copy/paste produced no duplicate id; the ADR point may be covered");
    assert!(dup.iter().all(|d| (BASE..BASE + 20).contains(d)));

    let mut partial = stamped_sample();
    partial.sel = Selection { anchor: Pos::new(1, 0), focus: Pos::new(3, 2) };
    let clip = run(&mut partial, "edit.cut", json!({}));
    caret(&mut partial, 3, 0);
    run(&mut partial, "edit.paste", json!({"text": clip["text"]}));
    assert_eq!(duplicates(&partial.script), [BASE + 3], "the block cut in two");

    let mut whole = stamped_sample();
    let end = whole.script.paras[3].text.len();
    whole.sel = Selection { anchor: Pos::new(1, 0), focus: Pos::new(3, end) };
    let clip = run(&mut whole, "edit.cut", json!({}));
    caret(&mut whole, 3, 0);
    run(&mut whole, "edit.paste", json!({"text": clip["text"]}));
    assert_eq!(duplicates(&whole.script), [BASE + 1], "the emptied first block of the cut");
}

/// No command in the catalogue may leave two paragraphs with one id, whatever the parameters.
#[test]
fn no_catalogue_command_leaves_a_duplicate_id() {
    let junk = [
        json!({}),
        json!({"text": "a\nb\n\nc", "para": 1, "off": 1, "index": 1, "from": 0, "to": 2, "element": "action"}),
        json!({"text": "INT. X - DAY\n\nHello.", "from": 3, "to": 1}),
    ];
    let mut offenders: Vec<String> = Vec::new();
    for spec in cmd::registry().all() {
        if spec.id.starts_with("file.") || spec.id.starts_with("collab.") {
            continue;
        }
        for (k, j) in junk.iter().enumerate() {
            for (anchor, focus) in [(Pos::new(1, 0), Pos::new(1, 0)), (Pos::new(1, 2), Pos::new(4, 3))] {
                let mut s = stamped_sample();
                s.sel = Selection { anchor, focus };
                let _ = s.run(spec.id, j);
                if !duplicates(&s.script).is_empty() {
                    offenders.push(format!("{} (params {k})", spec.id));
                }
            }
        }
    }
    offenders.sort();
    offenders.dedup();
    assert_eq!(offenders, Vec::<String>::new(), "commands that leave duplicate ids");
}

fn without_ids(s: &Script) -> Script {
    let mut c = s.clone();
    for p in &mut c.paras {
        p.id = None;
    }
    c
}

/// Identity must not change what a command means: the same command on the same content, with
/// and without ids, gives the same result, content, selection, undo availability and dirty flag.
#[test]
fn every_catalogue_command_behaves_the_same_with_and_without_ids() {
    let junk = [
        json!({}),
        json!({"text": "a
b

c", "para": 1, "off": 1, "index": 1, "from": 0, "to": 2, "element": "action"}),
        json!({"text": "INT. X - DAY

Hello.", "from": 3, "to": 1}),
        json!({"text": "x"}),
    ];
    let mut diverging: Vec<String> = Vec::new();
    let (mut runs, mut changed) = (0, 0);
    for spec in cmd::registry().all() {
        if spec.id.starts_with("file.") || spec.id.starts_with("collab.") {
            continue;
        }
        for (k, j) in junk.iter().enumerate() {
            for (anchor, focus) in [(Pos::new(1, 0), Pos::new(1, 0)), (Pos::new(1, 2), Pos::new(4, 3)), (Pos::new(0, 0), Pos::new(9, 0))] {
                let mut with = stamped_sample();
                let mut plain = Session::sample();
                plain.script = without_ids(&plain.script);
                for s in [&mut with, &mut plain] {
                    s.sel = Selection { anchor, focus };
                }
                let (a, b) = (with.run(spec.id, j), plain.run(spec.id, j));
                runs += 1;
                changed += usize::from(a.is_ok() && with.can_undo());
                let same = a.as_ref().ok() == b.as_ref().ok()
                    && a.is_ok() == b.is_ok()
                    && without_ids(&with.script) == without_ids(&plain.script)
                    && with.sel == plain.sel
                    && with.can_undo() == plain.can_undo()
                    && with.dirty == plain.dirty;
                if !same {
                    diverging.push(format!("{} (params {k})", spec.id));
                }
            }
        }
    }
    diverging.sort();
    diverging.dedup();
    assert!(runs > 1000 && changed > 100, "{runs} runs, {changed} that edited the script");
    assert_eq!(diverging, Vec::<String>::new(), "commands whose behaviour depends on ids");
}

// ---- collaboration entry point ----

/// Consequence to know: a remote script that differs only by ids is not "no change": it replaces
/// the local script (ids included) and marks it dirty.
#[test]
fn apply_remote_with_an_id_only_difference_replaces_the_script_and_marks_it_dirty() {
    let mut s = stamped_sample();
    s.dirty = false;
    let mut remote = s.script.clone();
    for p in &mut remote.paras {
        p.id = None;
    }
    s.apply_remote(remote);
    assert!(s.dirty);
    assert!(s.script.paras.iter().all(|p| p.id.is_none()), "the id-less remote script won");
}

#[test]
fn apply_remote_keeps_ids_and_rebases_undo_snapshots_with_ids() {
    let mut s = stamped_sample();
    caret(&mut s, 3, 0);
    run(&mut s, "text.insert", json!({"text": "Local "}));
    let mut remote = s.script.clone();
    remote.insert_text(Pos::new(1, 0), "Remote ").unwrap();
    let remote_text = remote.paras[1].text.clone();
    let local_text = s.script.paras[3].text.clone();
    s.apply_remote(remote);
    assert_eq!(ids(&s.script).iter().filter(|i| i.is_some()).count(), s.script.paras.len());
    assert_eq!(s.script.paras[1].text, remote_text);
    assert_eq!(s.script.paras[3].text, local_text);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.script.paras[1].text, remote_text, "undo only undoes the local edit");
    assert_ne!(s.script.paras[3].text, local_text);
    assert_eq!(s.script.paras[3].id, Some(BlockId(BASE + 3)));
    assert!(duplicates(&s.script).is_empty());
}

// ---- the stamper (condition 2) ----

#[cfg(feature = "identity-stamp")]
mod stamper {
    use super::*;

    #[test]
    fn every_paragraph_has_a_unique_uuid_v7_after_a_command() {
        let mut s = Session::sample();
        for p in &mut s.script.paras {
            p.id = None;
        }
        caret(&mut s, 3, 1);
        run(&mut s, "text.insert", json!({"text": "x"}));
        run(&mut s, "text.enter", json!({}));
        assert!(s.script.paras.iter().all(|p| p.id.is_some()));
        assert!(duplicates(&s.script).is_empty());
        for p in &s.script.paras {
            let text = p.id.unwrap().to_string();
            assert_eq!(text.as_bytes()[14], b'7', "{text}: version nibble of a UUIDv7");
        }
    }

    /// Consequence to know: stamping on the first command changes the document even when the
    /// command fails, so a snapshot taken before is no longer equal. Stamping at open avoids it.
    #[test]
    fn lazy_stamping_makes_a_failed_command_look_like_a_change() {
        let mut s = Session::sample();
        for p in &mut s.script.paras {
            p.id = None;
        }
        let before = s.script.clone();
        assert!(s.run("no.such.command", &json!({})).is_err());
        assert_eq!(s.script, before, "an unknown command is rejected before anything runs");
        assert!(s.run("element.set", &json!({"element": "bogus"})).is_err());
        assert_ne!(s.script, before);
        assert!(s.script.paras.iter().all(|p| p.id.is_some()));
        let mut eager = before.clone();
        for (i, p) in eager.paras.iter_mut().enumerate() {
            p.id = Some(BlockId(i as u128 + 1));
        }
        let mut t = Session::new(eager.clone());
        assert!(t.run("element.set", &json!({"element": "bogus"})).is_err());
        assert_eq!(t.script, eager, "stamped at open: a failing command changes nothing");
    }
}
