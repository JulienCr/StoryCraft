//! A script edited outside `Identity::complete` and handed back with the same paragraph count
//! (issue #38): the registry must notice, never keep one id for two blocks, and never take an
//! unknown or retired id back without saying so.

use std::collections::HashSet;

use scriptcraft_doc::{BlockId, Element, Para, Script};
use storycraft_identity::{Ambiguity, Cause, EventKind, Fingerprint, Identity, Retirement, SeqGen, resolve};

fn script(texts: &[&str]) -> Script {
    Script::from_paras(texts.iter().map(|t| Para::new(Element::Action, *t)).collect()).unwrap()
}

fn opened(texts: &[&str]) -> (Identity, Script) {
    let mut id = Identity::with_gen(Box::new(SeqGen(1000)));
    let mut s = script(texts);
    id.open(&mut s);
    (id, s)
}

fn ids(s: &Script) -> Vec<BlockId> {
    s.paras.iter().map(|p| p.id.unwrap()).collect()
}

fn assert_unique(s: &Script) {
    let v = ids(s);
    assert_eq!(v.iter().collect::<HashSet<_>>().len(), v.len(), "duplicate ids: {v:?}");
}

/// A command that edits the last paragraph, run on `old` as the session would.
fn type_at_the_end(id: &mut Identity, old: &mut Script) -> Script {
    let mut new = old.clone();
    new.paras.last_mut().unwrap().text.push('!');
    id.complete(old, &mut new, Cause::Command);
    new
}

#[test]
fn a_clone_made_outside_a_command_leaves_no_id_on_two_blocks() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d", "e", "f"]);
    let before = ids(&old);
    old.paras[1] = old.paras[4].clone();
    let new = type_at_the_end(&mut id, &mut old);

    assert_unique(&old);
    assert_unique(&new);
    assert!(id.events().iter().any(|e| matches!(e.kind, EventKind::LateStamp { count: 2 })), "{:?}", id.events());
    // Which copy is the original cannot be known: neither keeps the id, and the doubt is recorded.
    assert_eq!(resolve(&new, before[4]), None);
    assert_eq!(id.tombstone(before[4]).map(|t| t.reason.clone()), Some(Retirement::Ambiguous));
    let amb: Vec<&Ambiguity> = id.ambiguities().iter().filter(|a| a.old == Some(before[4])).collect();
    assert_eq!(amb.len(), 1, "{:?}", id.ambiguities());
    assert_eq!(amb[0].candidates, vec![old.paras[1].id.unwrap(), old.paras[4].id.unwrap()]);
    // The block that was overwritten is not silently dropped: it is retired.
    assert!(id.is_retired(before[1]));
    let mapped: Vec<BlockId> = id.export_mapping(&new).blocks.iter().map(|b| b.block_id).collect();
    assert_eq!(mapped.iter().collect::<HashSet<_>>().len(), mapped.len());
}

#[test]
fn an_ambiguous_id_is_not_claimed_back_by_the_text_of_one_of_its_copies() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d", "e", "f"]);
    let original = ids(&old)[4];
    old.paras[1] = old.paras[4].clone();
    old.paras[1].text = "e, edited".into();
    let repaired = type_at_the_end(&mut id, &mut old);

    let mut old = repaired;
    let mut new = old.clone();
    let mut back = Para::new(Element::Action, "e, edited");
    back.id = Some(original);
    new.paras.push(back);
    id.complete(&mut old, &mut new, Cause::Command);

    assert_ne!(new.paras.last().unwrap().id, Some(original));
    assert!(id.is_retired(original), "the id stays retired");
}

#[test]
fn a_trusted_script_keeps_its_ids_when_the_old_script_needed_a_repair() {
    for cause in [Cause::History, Cause::Remote] {
        let (mut id, mut old) = opened(&["a", "b", "c", "d", "e", "f"]);
        let mut snapshot = old.clone();
        let before = ids(&old);
        old.paras[1] = old.paras[2].clone();
        id.complete(&mut old, &mut snapshot, cause);

        assert_eq!(ids(&snapshot), before, "{cause:?}: the restored script keeps the ids it carried");
        assert!(id.observes(&snapshot), "{cause:?}: the registry follows the restored script");
    }
}

#[test]
fn identical_copies_of_an_ambiguous_id_keep_their_exact_fingerprint() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d", "e", "f"]);
    let original = ids(&old)[4];
    old.paras[1] = old.paras[4].clone();
    let _ = type_at_the_end(&mut id, &mut old);
    assert_eq!(id.tombstone(original).map(|t| t.fingerprint.clone()), Some(Fingerprint::of("e")));
}

#[test]
fn the_untouched_paragraphs_keep_their_ids_after_the_repair() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d", "e", "f"]);
    let before = ids(&old);
    old.paras[1] = old.paras[4].clone();
    let new = type_at_the_end(&mut id, &mut old);
    for i in [0, 2, 3, 5] {
        assert_eq!(new.paras[i].id, Some(before[i]), "paragraph {i}");
    }
}

#[test]
fn an_id_the_document_never_had_is_refused_not_adopted() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d"]);
    let before = ids(&old);
    let stranger = BlockId(0xDEAD_BEEF);
    old.paras[2].id = Some(stranger);
    let new = type_at_the_end(&mut id, &mut old);

    assert_ne!(new.paras[2].id, Some(stranger));
    assert!(!id.knows(stranger));
    assert!(id.events().iter().any(|e| matches!(e.kind, EventKind::Foreign { refused, .. } if refused == stranger)), "{:?}", id.events());
    assert!(id.is_retired(before[2]), "the replaced block is retired, not forgotten");
    assert_unique(&new);
}

#[test]
fn a_retired_id_written_back_outside_a_command_is_not_revived_by_other_text() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d"]);
    let gone = old.paras[3].id.unwrap();
    let mut cut = old.clone();
    cut.paras.pop();
    id.complete(&mut old, &mut cut, Cause::Command);
    assert!(id.is_retired(gone));

    let mut old = cut;
    let kept = old.paras[1].id.unwrap();
    old.paras[1].id = Some(gone);
    old.paras[1].text = "something else".into();
    let new = type_at_the_end(&mut id, &mut old);

    assert_ne!(new.paras[1].id, Some(gone));
    assert!(id.is_retired(gone), "the id stays retired");
    assert!(id.is_retired(kept));
    assert!(id.events().iter().any(|e| matches!(e.kind, EventKind::Conflict { id: i, .. } if i == gone)), "{:?}", id.events());
}

#[test]
fn a_swap_outside_a_command_changes_no_id_and_raises_nothing() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d"]);
    let before = ids(&old);
    old.paras.swap(0, 2);
    let n = id.events().len();
    let new = type_at_the_end(&mut id, &mut old);
    assert_eq!(ids(&old), vec![before[2], before[1], before[0], before[3]]);
    assert_eq!(ids(&new), ids(&old));
    assert!(id.events()[n..].iter().all(|e| !e.kind.needs_attention()), "{:?}", &id.events()[n..]);
}

/// Marks a registry that is out of step with the script it was just shown: the next `complete`
/// would run its repair pass (`LateStamp` is not raised when that pass finds nothing to fix).
fn assert_in_step(id: &Identity, s: &Script, what: &str) {
    assert!(id.observes(s), "{what}: the registry no longer matches the script, a repair would run");
    assert_unique(s);
}

fn assert_no_repair(id: &Identity, what: &str) {
    assert!(!id.events().iter().any(|e| matches!(e.kind, EventKind::LateStamp { .. })), "{what}: {:?}", id.events());
}

#[test]
fn ordinary_commands_never_trigger_a_repair() {
    let (mut id, mut s) = opened(&["a", "b", "c", "d", "e"]);
    assert_in_step(&id, &s, "open");
    for step in 0..12 {
        let mut new = s.clone();
        match step % 4 {
            0 => new.paras[2].text.push('x'),
            1 => new.paras.insert(1, Para::new(Element::Action, format!("n{step}"))),
            2 => {
                new.paras.remove(3);
            }
            _ => new.paras.swap(0, 1),
        }
        let mut old = s.clone();
        id.complete(&mut old, &mut new, Cause::Command);
        s = new;
        assert_in_step(&id, &s, &format!("step {step}"));
    }
    assert_no_repair(&id, "commands");
}

struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

/// Typing, split, merge, delete, multi-paragraph paste, undo and redo, in random order.
fn random_session(seed: u64) {
    let (mut id, mut s) = opened(&["a", "b", "c", "d", "e", "f"]);
    let (mut undo, mut redo): (Vec<Script>, Vec<Script>) = (Vec::new(), Vec::new());
    let mut rng = Lcg(seed);
    for step in 0..300 {
        let what = format!("seed {seed} step {step}");
        let n = s.paras.len();
        let k = rng.below(n);
        let op = rng.below(8);
        if (op == 6 && undo.is_empty()) || (op == 7 && redo.is_empty()) {
            continue;
        }
        let mut new = s.clone();
        let cause = match op {
            0 | 1 => {
                new.paras[k].text.push('x');
                Cause::Command
            }
            2 => {
                let half = new.paras[k].text.len() / 2;
                let tail = new.paras[k].text.split_off(half);
                new.paras.insert(k + 1, Para::new(Element::Action, tail));
                Cause::Command
            }
            3 if n > 1 => {
                let into = k % (n - 1);
                let next = new.paras.remove(into + 1);
                new.paras[into].text.push_str(&next.text);
                Cause::Command
            }
            4 if n > 2 => {
                new.paras.remove(k);
                Cause::Command
            }
            5 => {
                let at = rng.below(n + 1);
                for (m, t) in ["p1", "p2", "p3"].iter().enumerate() {
                    let mut p = Para::new(Element::Action, format!("{t}-{step}"));
                    p.id = (m == 1).then(|| s.paras[k].id).flatten();
                    new.paras.insert(at + m, p);
                }
                Cause::Command
            }
            6 => {
                new = undo.pop().unwrap();
                Cause::History
            }
            7 => {
                new = redo.pop().unwrap();
                Cause::History
            }
            _ => continue,
        };
        let mut old = s.clone();
        id.complete(&mut old, &mut new, cause);
        match op {
            6 => redo.push(old),
            7 => undo.push(old),
            _ => {
                undo.push(old);
                redo.clear();
            }
        }
        s = new;
        assert_in_step(&id, &s, &what);
    }
    assert_no_repair(&id, &format!("seed {seed}"));
}

#[test]
fn the_registry_stays_in_step_through_splits_merges_pastes_undo_and_redo() {
    for seed in 1..=8 {
        random_session(seed);
    }
}

#[test]
fn a_block_missing_from_a_shorter_script_is_retired_with_a_fingerprint_nothing_matches() {
    let (mut id, mut old) = opened(&["a", "b", "c", "d"]);
    let lost = old.paras[1].id.unwrap();
    old.paras.remove(1);
    let _ = type_at_the_end(&mut id, &mut old);
    let t = id.tombstone(lost).expect("retired");
    assert_eq!(t.reason, Retirement::Deleted);
    assert_ne!(t.fingerprint, Fingerprint::of(""));
}
