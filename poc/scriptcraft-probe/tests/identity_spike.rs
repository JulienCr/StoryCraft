//! ADR-001 spike, part 1: the DATA-021 commands run through the real `scriptcraft-doc`
//! primitives, with ids carried by the paragraph and audited by the content matcher.
//! `identity_adversarial.rs` holds the hostile cases and the randomized differential test.

#[path = "identity_proto.rs"]
mod proto;

use proto::*;
use scriptcraft_doc::{Element, Para, Pos, Script};

fn base() -> Script {
    let p = Para::new;
    Script::from_paras(vec![
        p(Element::SceneHeading, "INT. CUISINE - JOUR"),
        p(Element::Action, "Clara entre."),
        p(Element::Character, "Clara"),
        p(Element::Dialogue, "Le théâtre nous attend."),
        p(Element::SceneHeading, "INT. SALON - NUIT"),
        p(Element::Action, "Marc attend."),
        p(Element::Character, "Marc"),
        p(Element::Dialogue, "J'ai trouvé les clés."),
        p(Element::SceneHeading, "EXT. JARDIN - JOUR"),
        p(Element::Action, "Il pleut."),
    ])
    .expect("base script")
}

struct Doc {
    s: Script,
    reg: Registry,
    m: Minter,
}

impl Doc {
    fn new(s: Script) -> Doc {
        let mut d = Doc { s, reg: Registry::default(), m: Minter::new() };
        stamp_initial(&mut d.reg, &mut d.s, &mut d.m);
        d
    }
    fn ids(&self) -> Vec<BlockId> {
        carried_ids(&self.s).into_iter().map(|i| i.expect("every block has an id")).collect()
    }
    /// Run `f` as one command, then the completion pass; the registry must stay consistent.
    fn run(&mut self, f: impl FnOnce(&mut Script)) -> Report {
        let old = self.s.clone();
        f(&mut self.s);
        let rep = complete(&mut self.reg, &old, &mut self.s, &mut self.m);
        check_invariants(&self.reg, &self.s).expect("registry invariants");
        rep
    }
}

/// What the content matcher alone, with no carrier, says about `old -> new`.
fn pure(old: &Script, new: &Script) -> Matching {
    match_blocks(&fingerprints(old), &fingerprints(new), &[])
}

#[test]
fn typing_keeps_every_id() {
    // DATA-021 insert_text.
    let mut d = Doc::new(base());
    let before = d.ids();
    let old = d.s.clone();
    let rep = d.run(|s| {
        s.insert_text(Pos::new(3, 6), "vraiment ").expect("insert");
        s.insert_text(Pos::new(0, 4), "X").expect("insert");
    });
    assert_eq!(d.ids(), before);
    assert!(rep.minted.is_empty() && rep.tombstoned.is_empty() && rep.conflicts.is_empty(), "{rep:?}");
    // Content alone agrees: both edited paragraphs are matched in place, nothing is dropped.
    let m = pure(&old, &d.s);
    for (i, slot) in m.new.iter().enumerate() {
        assert!(matches!(slot, Slot::Matched { old, .. } if *old == i), "paragraph {i}: {slot:?}");
    }
}

#[test]
fn split_in_the_middle_keeps_the_id_on_the_first_half() {
    // DATA-021 split_block, rule: the first half keeps the id, the second gets a new one.
    let mut d = Doc::new(base());
    let before = d.ids();
    let old = d.s.clone();
    let rep = d.run(|s| {
        s.split(Pos::new(3, 8), Element::Dialogue).expect("split");
    });
    let after = d.ids();
    assert_eq!(after[3], before[3]);
    assert_eq!(rep.minted, vec![after[4]]);
    assert_eq!(&after[5..], &before[4..]);
    // The content matcher reaches the same answer from the text alone.
    let m = pure(&old, &d.s);
    assert_eq!(m.new[3], Slot::Matched { old: 3, stage: Stage::Concat });
    assert_eq!(m.new[4], Slot::Fresh);
    assert_eq!(m.split_off, vec![(3, 4)]);
    assert!(rep.conflicts.is_empty());
}

#[test]
fn split_at_the_start_moves_the_id_with_the_text() {
    // Upstream `Script::split` moves the whole text down when split at offset 0 (whole case):
    // the id must follow the text, not stay on the now empty paragraph.
    let mut d = Doc::new(base());
    let before = d.ids();
    let old = d.s.clone();
    d.run(|s| {
        s.split(Pos::new(3, 0), Element::Dialogue).expect("split");
    });
    let after = d.ids();
    assert_eq!(d.s.paras[3].text, "");
    assert_eq!(d.s.paras[4].text, "Le théâtre nous attend.");
    assert_eq!(after[4], before[3], "the id follows the text");
    assert_ne!(after[3], before[3]);
    let m = pure(&old, &d.s);
    assert!(matches!(m.new[4], Slot::Matched { old: 3, stage } if stage.is_exact()), "{:?}", m.new[4]);
}

#[test]
fn split_at_the_end_leaves_the_id_in_place() {
    let mut d = Doc::new(base());
    let before = d.ids();
    d.run(|s| {
        let end = s.paras[3].len();
        s.split(Pos::new(3, end), Element::Action).expect("split");
    });
    let after = d.ids();
    assert_eq!(after[3], before[3]);
    assert_ne!(after[4], before[3]);
    assert_eq!(d.s.paras[4].text, "");
}

#[test]
fn join_keeps_the_first_block_and_tombstones_the_second_as_merged() {
    // DATA-021 join_blocks: survivor = first, the absorbed id is tombstoned "merged into".
    let mut d = Doc::new(base());
    let before = d.ids();
    let old = d.s.clone();
    let rep = d.run(|s| {
        let end = s.paras[1].len();
        s.delete_range(Pos::new(1, end), Pos::new(2, 0));
    });
    assert_eq!(d.s.paras[1].text, "Clara entre.CLARA");
    assert_eq!(d.ids()[1], before[1]);
    assert_eq!(rep.tombstoned, vec![(before[2], Reason::MergedInto(before[1]))]);
    assert!(d.reg.tombstones.contains_key(&before[2]));
    let m = pure(&old, &d.s);
    assert_eq!(m.merged, vec![(2, 1)]);
    assert!(rep.conflicts.is_empty());
}

#[test]
fn move_scene_keeps_all_ids_and_content_alone_follows_it() {
    // DATA-021 move_scene.
    let mut d = Doc::new(base());
    let before = d.ids();
    let old = d.s.clone();
    let rep = d.run(|s| {
        s.move_scene(0, 2).expect("move");
    });
    let after = d.ids();
    let expected: Vec<BlockId> = before[4..8].iter().chain(&before[8..10]).chain(&before[0..4]).copied().collect();
    assert_eq!(after, expected);
    assert!(rep.minted.is_empty() && rep.tombstoned.is_empty() && rep.conflicts.is_empty(), "{rep:?}");
    let scene_order: Vec<BlockId> = scene_ids(&d.s).into_iter().map(|(_, id)| id).collect();
    assert_eq!(scene_order, vec![before[4], before[8], before[0]]);
    // No carrier at all: unique headings and contiguity bind every block of the moved scene.
    let m = pure(&old, &d.s);
    assert!(m.new.iter().all(|s| matches!(s, Slot::Matched { .. })), "{:?}", m.new);
    for (n, slot) in m.new.iter().enumerate() {
        let Slot::Matched { old, .. } = slot else { unreachable!() };
        assert_eq!(after[n], before[*old]);
    }
}

#[test]
fn copy_paste_of_a_scene_gets_new_ids_even_before_the_original() {
    // DATA-025: a duplicate produces new ids. Paste rule mirrored from edit.rs `paste_paras`.
    let mut d = Doc::new(base());
    let before = d.ids();
    let clip: Vec<Para> = d.s.paras[4..8].to_vec();
    let rep = d.run(|s| paste_paras_hooked(s, 0, &clip));
    let after = d.ids();
    assert_eq!(&after[4..], &before[..], "the originals keep their ids and shift down");
    assert_eq!(rep.minted.len(), 4);
    assert!(after[..4].iter().all(|id| !before.contains(id)));
    assert!(rep.conflicts.is_empty() && rep.duplicates_resolved.is_empty());
}

#[test]
fn an_uninstrumented_clone_path_is_resolved_by_context_or_flagged() {
    // A future upstream command that clones paragraphs and forgets the hook: the copies carry
    // the originals' ids. The completion pass must never leave two holders of one id.
    let mut d = Doc::new(base());
    let before = d.ids();
    let clip: Vec<Para> = d.s.paras[4..8].to_vec();
    // Far from the original: neighbours say which one is the original.
    let rep = d.run(|s| {
        for (k, p) in clip.iter().enumerate() {
            s.paras.insert(k, p.clone());
        }
    });
    let after = d.ids();
    assert_eq!(&after[4..], &before[..]);
    assert_eq!(rep.duplicates_resolved.len(), 4);
    assert!(after[..4].iter().all(|id| !before.contains(id)));
    assert!(rep.ambiguous.is_empty());

    // Right after the original: the copy cannot be told from it. Ambiguity is reported and
    // no copy ever receives an original id.
    let mut d = Doc::new(base());
    let before = d.ids();
    let rep = d.run(|s| {
        for (k, p) in clip.iter().enumerate() {
            s.paras.insert(8 + k, p.clone());
        }
    });
    let after = d.ids();
    assert!(after[8..12].iter().all(|id| !before.contains(id)), "a copy took an original id: {after:?}");
    for (id, cands) in &rep.ambiguous {
        assert!(before.contains(id));
        assert!(cands.iter().all(|c| !before.contains(c)), "candidates are fresh ids");
    }
    assert!(!rep.ambiguous.is_empty(), "adjacent duplicates must be flagged, not guessed");
}

#[test]
fn cut_and_paste_is_a_move_that_revives_the_same_ids() {
    // Cut = delete, paste = the same ids come back with the same content.
    let mut d = Doc::new(base());
    let before = d.ids();
    let clip: Vec<Para> = d.s.paras[4..8].to_vec();
    let rep = d.run(|s| delete_range_instrumented(s, Pos::new(4, 0), Pos::new(8, 0)));
    assert_eq!(rep.tombstoned.len(), 4, "{rep:?}");
    assert!(rep.tombstoned.iter().all(|(_, r)| *r == Reason::Deleted));
    // The next scene keeps its own id on its own text.
    assert_eq!(d.ids()[4], before[8]);
    assert_eq!(d.s.paras[4].text, "EXT. JARDIN - JOUR");

    let rep = d.run(|s| paste_paras_hooked(s, 4, &clip));
    assert_eq!(rep.revived.len(), 4, "{rep:?}");
    assert!(rep.minted.is_empty());
    assert!(d.reg.tombstones.is_empty());
    assert_eq!(&d.ids()[4..8], &before[4..8]);
}

#[test]
fn deleting_a_scene_tombstones_it_and_its_ids_are_never_reused() {
    // DATA-020: never reused after deletion. DATA-025: deletion is recoverable (tombstones).
    let mut d = Doc::new(base());
    let before = d.ids();
    d.run(|s| delete_range_instrumented(s, Pos::new(4, 0), Pos::new(8, 0)));
    let dead: Vec<BlockId> = before[4..8].to_vec();
    assert!(dead.iter().all(|id| d.reg.tombstones.contains_key(id)));
    d.run(|s| {
        s.paras.push(Para::new(Element::SceneHeading, "INT. CAVE - NUIT"));
        s.paras.push(Para::new(Element::Action, "Noir."));
    });
    let after = d.ids();
    assert!(after[after.len() - 2..].iter().all(|id| !dead.contains(id) && !before.contains(id)));
    let all: std::collections::HashSet<_> = after.iter().chain(d.reg.tombstones.keys()).collect();
    assert_eq!(all.len(), after.len() + d.reg.tombstones.len(), "live and dead ids are disjoint");
}

#[test]
fn raw_delete_range_from_heading_to_heading_swaps_ids_and_the_audit_flags_it() {
    // The hazard `delete_range_instrumented` removes: upstream keeps the first paragraph's
    // carrier, so after cutting a scene the next heading's text wears the deleted scene's id.
    let mut d = Doc::new(base());
    let before = d.ids();
    let rep = d.run(|s| {
        s.delete_range(Pos::new(4, 0), Pos::new(8, 0));
    });
    assert_eq!(d.s.paras[4].text, "EXT. JARDIN - JOUR");
    assert_eq!(d.ids()[4], before[4], "the swap really happens at the primitive level");
    assert!(!rep.conflicts.is_empty(), "content says paragraph 4 is block {:?}", before[8]);
    // Nothing was rewritten behind the author's back.
    assert!(rep.tombstoned.iter().all(|(id, _)| *id != before[4]));
}

#[test]
fn undo_and_redo_restore_exact_ids_without_minting() {
    // DATA-021 undo/redo: the snapshot carries the ids; the registry follows by completion.
    let mut d = Doc::new(base());
    let mut undo: Vec<Script> = Vec::new();
    let mut states = vec![d.ids()];

    undo.push(d.s.clone());
    d.run(|s| delete_range_instrumented(s, Pos::new(4, 0), Pos::new(8, 0)));
    states.push(d.ids());
    undo.push(d.s.clone());
    d.run(|s| {
        s.split(Pos::new(1, 5), Element::Action).expect("split");
    });
    states.push(d.ids());

    let mut redo: Vec<Script> = Vec::new();
    for k in (0..2).rev() {
        let snap = undo.pop().expect("snapshot");
        let cur = d.s.clone();
        let mut restored = snap;
        let rep = complete_restore(&mut d.reg, &cur, &mut restored, &mut d.m);
        assert!(rep.minted.is_empty() && rep.conflicts.is_empty(), "undo must not mint: {rep:?}");
        redo.push(cur);
        d.s = restored;
        check_invariants(&d.reg, &d.s).expect("invariants");
        assert_eq!(d.ids(), states[k], "state {k}");
    }
    assert_eq!(d.reg.tombstones.len(), 1, "only the block born of the undone split stays dead");

    for k in 1..=2 {
        let snap = redo.pop().expect("snapshot");
        let cur = d.s.clone();
        let mut restored = snap;
        let rep = complete_restore(&mut d.reg, &cur, &mut restored, &mut d.m);
        assert!(rep.minted.is_empty() && rep.conflicts.is_empty(), "redo must not mint: {rep:?}");
        d.s = restored;
        check_invariants(&d.reg, &d.s).expect("invariants");
        assert_eq!(d.ids(), states[k], "state {k}");
    }
    assert_eq!(d.reg.tombstones.len(), 4, "redo revived the split block; the deleted scene is dead again");
}

#[test]
fn demoting_and_promoting_a_heading_keeps_the_block_and_revives_the_scene() {
    // SceneId = the BlockId of its heading paragraph.
    let mut d = Doc::new(base());
    let before = d.ids();
    let scenes = |d: &Doc| scene_ids(&d.s).into_iter().map(|(_, id)| id).collect::<Vec<_>>();
    assert_eq!(scenes(&d), vec![before[0], before[4], before[8]]);

    let rep = d.run(|s| s.set_element(4, Element::Action).expect("demote"));
    assert!(rep.minted.is_empty() && rep.tombstoned.is_empty() && rep.conflicts.is_empty(), "{rep:?}");
    assert_eq!(d.ids(), before, "the block keeps its id");
    assert_eq!(scenes(&d), vec![before[0], before[8]], "the scene no longer exists");

    d.run(|s| s.set_element(4, Element::SceneHeading).expect("promote"));
    assert_eq!(scenes(&d), vec![before[0], before[4], before[8]], "same SceneId when the heading returns");

    // Promoting another block creates a scene whose id is that block's id (no mint).
    let rep = d.run(|s| s.set_element(5, Element::SceneHeading).expect("promote"));
    assert!(rep.minted.is_empty());
    assert_eq!(scenes(&d), vec![before[0], before[4], before[5], before[8]]);
}

#[test]
fn merging_a_heading_into_the_previous_block_dissolves_its_scene() {
    // Backspace at the start of a heading: the previous block survives, the heading id is
    // tombstoned as merged, and the scene id stops existing (it is not given to another scene).
    let mut d = Doc::new(base());
    let before = d.ids();
    let rep = d.run(|s| {
        let end = s.paras[3].len();
        s.delete_range(Pos::new(3, end), Pos::new(4, 0));
    });
    assert_eq!(rep.tombstoned, vec![(before[4], Reason::MergedInto(before[3]))]);
    let scenes: Vec<BlockId> = scene_ids(&d.s).into_iter().map(|(_, id)| id).collect();
    assert_eq!(scenes, vec![before[0], before[8]]);
}

#[test]
fn a_clipboard_from_another_document_never_brings_its_ids() {
    // DATA-025. `Session::clip` survives `replace_script`: paragraphs copied in document 1 and
    // pasted in document 2 still carry document 1's ids, which document 2 does not hold, so the
    // "clear ids the script already has" rule alone would let them in.
    let d1 = Doc::new(base());
    let clip: Vec<Para> = d1.s.paras[4..8].to_vec();
    let clip_ids: Vec<BlockId> = clip.iter().filter_map(carried).collect();
    assert_eq!(clip_ids.len(), 4);

    // Document 2 is another script of the same project: its own registry, ids from one minter.
    let other = Script::from_paras(vec![Para::new(Element::SceneHeading, "INT. CAVE - NUIT"), Para::new(Element::Action, "Noir.")]).expect("script");
    let mut d2 = Doc { s: other, reg: Registry::default(), m: d1.m };
    stamp_initial(&mut d2.reg, &mut d2.s, &mut d2.m);
    let rep = d2.run(|s| paste_paras_hooked(s, 2, &clip));
    assert_eq!(rep.foreign.len(), 4, "{rep:?}");
    assert_eq!(rep.minted.len(), 4);
    assert!(d2.ids()[2..].iter().all(|id| !clip_ids.contains(id)), "a foreign id entered document 2");
    assert!(rep.conflicts.is_empty());
}

#[test]
fn replacing_the_whole_script_inside_a_command_falls_back_to_the_content_matcher() {
    // `report.setFountain` / `report.setFdx` assign `s.script = parse(text)` inside a mutating
    // command (cmd/report.rs:121-130): no carrier survives and no hint can describe it. Both
    // option A and option C are left with content alone.
    let mut d = Doc::new(base());
    let before = d.ids();
    let rep = d.run(|s| {
        let mut fresh = s.clone();
        fresh.paras.iter_mut().for_each(|p| set_carried(p, None));
        fresh.insert_text(Pos::new(3, 4), "xx").expect("edit");
        *s = fresh;
    });
    let after = d.ids();
    assert_eq!(rep.repaired.len(), 9, "unchanged, unique blocks get their ids back: {rep:?}");
    for k in (0..10).filter(|k| *k != 3) {
        assert_eq!(after[k], before[k]);
    }
    assert_ne!(after[3], before[3], "the edited block is orphaned, not guessed");
    assert!(d.reg.tombstones.contains_key(&before[3]));
    assert!(rep.conflicts.is_empty());
}

#[test]
fn renumbering_scenes_never_changes_scene_ids() {
    // DATA-020: a printed scene number is a locator, not an identity. Ids are stamped once on
    // open, then only by commands.
    let mut d = Doc::new(base());
    let before = d.ids();
    let scenes_before = scene_ids(&d.s);
    let rep = d.run(|s| s.number_scenes());
    assert!(d.s.paras.iter().any(|p| p.scene_number.is_some()));
    assert_eq!(d.ids(), before);
    assert_eq!(scene_ids(&d.s), scenes_before);
    assert!(rep.minted.is_empty() && rep.tombstoned.is_empty() && rep.conflicts.is_empty(), "{rep:?}");
    let unique: std::collections::HashSet<_> = before.iter().collect();
    assert_eq!(unique.len(), before.len(), "stamping gives every block its own id");
}
