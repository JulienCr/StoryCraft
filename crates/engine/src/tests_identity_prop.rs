//! SC-004 property test: random catalogue commands, undo and redo through the real
//! `Session`, with the identity invariants checked after every step.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};

use scriptcraft_doc::{BlockId, Element, Para, Pos, Script};
use serde_json::{Value, json};
use storycraft_identity::{ConflictKind, EventKind};

use crate::tests_identity::ids;
use crate::{Selection, Session};

const SEEDS: u64 = 200;
const STEPS: usize = 60;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
}

const HEADINGS: [&str; 3] = ["INT. KITCHEN - DAY", "EXT. PIER - DAWN", "INT. CAR - NIGHT"];
const BODIES: [&str; 4] = ["Mara pours the coffee.", "Rain on the glass.", "", "A door slams."];

/// Scenes built from few distinct pieces, so twins are the rule, not the exception.
fn random_script(r: &mut Rng) -> Script {
    let mut v = Vec::new();
    for _ in 0..3 + r.below(3) {
        v.push(Para::new(Element::SceneHeading, *r.pick(&HEADINGS)));
        for _ in 0..2 + r.below(4) {
            match r.below(3) {
                0 => v.push(Para::new(Element::Action, *r.pick(&BODIES))),
                1 => {
                    v.push(Para::new(Element::Character, "MARA"));
                    v.push(Para::new(Element::Dialogue, *r.pick(&BODIES)));
                }
                _ => v.push(Para::new(Element::Transition, "CUT TO:")),
            }
        }
    }
    Script::from_paras(v).unwrap()
}

fn random_selection(r: &mut Rng, s: &Session) -> Selection {
    let pos = |r: &mut Rng| {
        let para = r.below(s.script.paras.len());
        let t = &s.script.paras[para].text;
        let mut off = if r.chance(30) {
            0
        } else if r.chance(30) {
            t.len()
        } else {
            r.below(t.len() + 1)
        };
        while !t.is_char_boundary(off) {
            off -= 1;
        }
        Pos::new(para, off)
    };
    let a = pos(r);
    if r.chance(45) { Selection::caret(a) } else { Selection { anchor: a, focus: pos(r) } }
}

const STRUCTURAL: [&str; 21] = [
    "test.cloneBlock",
    "text.insert",
    "text.enter",
    "text.backspace",
    "text.delete",
    "text.tab",
    "edit.cut",
    "edit.paste",
    "edit.copy",
    "scene.move",
    "outline.move",
    "element.set",
    "element.action",
    "element.sceneHeading",
    "element.dialogue",
    "edit.replace",
    "edit.replaceAll",
    "scene.setNumber",
    "track.toggle",
    "track.rejectAll",
    "track.acceptAll",
];

/// What a group may run: the catalogue without the test-only clone, whose tie is checked on its own.
const GROUPED: [&str; 20] = [
    "text.insert",
    "text.enter",
    "text.backspace",
    "text.delete",
    "text.tab",
    "edit.cut",
    "edit.paste",
    "edit.copy",
    "scene.move",
    "outline.move",
    "element.set",
    "element.action",
    "element.sceneHeading",
    "element.dialogue",
    "edit.replace",
    "edit.replaceAll",
    "scene.setNumber",
    "track.toggle",
    "track.rejectAll",
    "track.acceptAll",
];

fn random_params(r: &mut Rng, s: &Session, clip: &Option<String>) -> Value {
    let texts = ["x", "\n", "ab\ncd", "INT. NEW - DAY\n\nHello there.", "Mara pours the coffee.", "", "\n\n"];
    let n = s.script.paras.len();
    let text = match clip {
        Some(c) if r.chance(60) => c.clone(),
        _ => (*r.pick(&texts)).to_string(),
    };
    json!({
        "text": text, "para": r.below(n + 1), "off": r.below(8), "index": r.below(6), "from": r.below(6), "to": r.below(6),
        "element": *r.pick(&["action", "sceneHeading", "character", "dialogue", "transition"]),
        "find": *r.pick(&["Mara", "the", "x"]), "replace": *r.pick(&["", "Sam", "the"]), "number": "7A",
        "on": r.chance(50), "name": "Bo", "author": "Ana",
    })
}

#[derive(Default)]
struct Totals {
    steps: usize,
    commands: usize,
    edits: usize,
    failed: usize,
    undos: usize,
    redos: usize,
    undo_redo_checks: usize,
    ties: usize,
    committed_groups: usize,
    aborted_groups: usize,
    by_kind: HashMap<&'static str, usize>,
}

fn kind_name(k: &EventKind) -> &'static str {
    match k {
        EventKind::Stamped { .. } => "stamped",
        EventKind::Created { .. } => "created",
        EventKind::Split { .. } => "split",
        EventKind::Merged { .. } => "merged",
        EventKind::Deleted { .. } => "deleted",
        EventKind::Revived { .. } => "revived",
        EventKind::Reconciled { .. } => "reconciled",
        EventKind::Ambiguous { .. } => "ambiguous",
        EventKind::Foreign { .. } => "foreign",
        EventKind::Duplicate { .. } => "duplicate",
        EventKind::Adopted { .. } => "adopted",
        EventKind::Conflict { .. } => "conflict",
        EventKind::MissingIdOnLoad { .. } => "missing-id-on-load",
        EventKind::LateStamp { .. } => "late-stamp",
    }
}

/// An id that holds exactly the text another block had, which is gone or changed.
fn silent_swaps(old: &Script, new: &Script) -> Vec<(BlockId, BlockId)> {
    let text_of = |s: &Script| -> HashMap<BlockId, String> { s.paras.iter().map(|p| (p.id.unwrap(), p.text.clone())).collect() };
    let (o, n) = (text_of(old), text_of(new));
    let mut out = Vec::new();
    for (x, nx) in &n {
        let Some(ox) = o.get(x) else { continue };
        let (lo, ln) = (ox.to_lowercase(), nx.to_lowercase());
        if ox == nx || lo.contains(&ln) || ln.contains(&lo) {
            continue;
        }
        for (y, oy) in &o {
            let moved_on = n.get(y).is_none_or(|ny| ny != oy);
            if y != x && !oy.is_empty() && oy == nx && moved_on {
                out.push((*x, *y));
            }
        }
    }
    out
}

#[test]
fn random_commands_with_undo_and_redo_never_break_identity() {
    let reg = crate::tests_identity::clone_registry();
    let allowed: Vec<&'static str> = reg
        .all()
        .iter()
        .map(|c| c.id)
        .filter(|id| {
            !id.starts_with("file.") && !id.starts_with("collab.") && !id.starts_with("speech.") && !matches!(*id, "edit.undo" | "edit.redo")
        })
        .collect();
    let mut t = Totals::default();
    for seed in 0..SEEDS {
        let mut r = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0xC0FFEE);
        let mut s = Session::new(random_script(&mut r));
        s.registry = reg.clone();
        let mut clip: Option<String> = None;
        let mut hist: Vec<Vec<BlockId>> = Vec::new();
        let mut redo: Vec<Vec<BlockId>> = Vec::new();
        let mut ever_dead: HashSet<BlockId> = HashSet::new();
        let mut cursor = s.identity_events().len();
        for step in 0..STEPS {
            t.steps += 1;
            let before_script = s.script.clone();
            let before = ids(&s.script);
            let live_before: HashSet<BlockId> = before.iter().copied().collect();
            let rev = s.revision();
            let hlen = s.history_len();
            let what = r.below(100);
            let mut typed: Vec<String> = Vec::new();
            let label: String;
            if what < 12 && s.can_undo() {
                label = "undo".to_string();
                t.undos += 1;
                let want = hist.pop().expect("mirror of the undo stack");
                s.run("edit.undo", &json!({})).unwrap();
                assert_eq!(ids(&s.script), want, "seed {seed} step {step}: undo restores the exact ids");
                redo.push(before.clone());
                // Redo must give back exactly what undo took away, then undo again to carry on.
                let mid = ids(&s.script);
                s.run("edit.redo", &json!({})).unwrap();
                assert_eq!(ids(&s.script), before, "seed {seed} step {step}: undo then redo returns the exact ids");
                s.run("edit.undo", &json!({})).unwrap();
                assert_eq!(ids(&s.script), mid, "seed {seed} step {step}: redo then undo returns the exact ids");
                t.undo_redo_checks += 1;
            } else if what < 20 && s.can_redo() {
                label = "redo".to_string();
                t.redos += 1;
                let want = redo.pop().expect("mirror of the redo stack");
                s.run("edit.redo", &json!({})).unwrap();
                assert_eq!(ids(&s.script), want, "seed {seed} step {step}: redo restores the exact ids");
                hist.push(before.clone());
            } else if what < 32 {
                // A composite action: two or three commands as one step, sometimes thrown away.
                let abort = r.chance(30);
                label = format!("group (abort {abort})");
                let (n_events, can_redo, hlen) = (s.identity_events().len(), s.can_redo(), s.history_len());
                assert!(s.begin_group());
                for _ in 0..2 + r.below(2) {
                    s.sel = random_selection(&mut r, &s);
                    let id = *r.pick(&GROUPED);
                    let params = random_params(&mut r, &s, &clip);
                    if matches!(id, "text.insert" | "edit.paste" | "edit.replace" | "edit.replaceAll") {
                        typed.extend(params["text"].as_str().unwrap_or("").split('\n').map(str::to_string));
                        typed.push(params["replace"].as_str().unwrap_or("").to_string());
                    }
                    if let Ok(v) = s.run(id, &params)
                        && matches!(id, "edit.copy" | "edit.cut")
                    {
                        clip = v["text"].as_str().map(str::to_string).or(clip);
                    }
                }
                if abort {
                    t.aborted_groups += 1;
                    s.abort_group();
                    assert_eq!(ids(&s.script), before, "seed {seed} step {step}: an aborted group changes no id");
                    assert!(s.script.same_content(&before_script));
                    assert_eq!(s.identity_events().len(), n_events, "seed {seed} step {step}: an aborted group logs nothing");
                    assert_eq!((s.can_redo(), s.history_len()), (can_redo, hlen), "seed {seed} step {step}: an aborted group moves no history");
                } else {
                    t.committed_groups += 1;
                    s.commit_group("Group", None);
                    assert_eq!(s.history_len(), hlen + 1, "seed {seed} step {step}: a group is exactly one step");
                    assert!(!s.can_redo());
                    hist.push(before.clone());
                }
            } else {
                t.commands += 1;
                s.sel = random_selection(&mut r, &s);
                let id: &'static str = if r.chance(55) { r.pick(&STRUCTURAL) } else { r.pick(&allowed) };
                let params = if id == "document.setFountain" {
                    json!({"text": s.run("document.fountain", &json!({})).unwrap()["text"].as_str().unwrap().replacen("Mara", "Marla", 1)})
                } else {
                    random_params(&mut r, &s, &clip)
                };
                label = format!("{id} {params} sel {:?}", s.sel);
                if matches!(id, "text.insert" | "edit.paste" | "edit.replace" | "edit.replaceAll" | "dictation.insert") {
                    typed = params["text"].as_str().unwrap_or("").split('\n').map(str::to_string).collect();
                    typed.push(params["replace"].as_str().unwrap_or("").to_string());
                }
                let n_events = s.identity_events().len();
                // An exact copy right after its original cannot be told from it: a tie.
                let cloned = (id == "test.cloneBlock").then(|| before[s.sel.focus.para.min(before.len() - 1)]);
                match s.run(id, &params) {
                    Ok(v) => {
                        if let Some(x) = cloned {
                            let flagged = s.identity_events()[n_events..]
                                .iter()
                                .any(|e| matches!(&e.kind, EventKind::Ambiguous { old: Some(o), .. } if *o == x));
                            assert!(flagged, "seed {seed} step {step}: a tie between identical neighbours is flagged, never resolved silently");
                            assert!(!ids(&s.script).contains(&x), "seed {seed} step {step}: neither copy takes the old id");
                            t.ties += 1;
                        }
                        if id == "edit.copy" || id == "edit.cut" {
                            clip = v["text"].as_str().map(str::to_string).or(clip);
                        }
                        if s.revision() != rev {
                            t.edits += 1;
                            if s.history_len() > hlen {
                                hist.push(before.clone());
                            }
                        }
                    }
                    Err(_) => {
                        t.failed += 1;
                        assert_eq!(ids(&s.script), before, "seed {seed} step {step} {id}: a failed command changes no id");
                        assert!(s.script.same_content(&before_script));
                        assert_eq!(s.identity_events().len(), n_events, "{id}: a failed command logs nothing");
                    }
                }
            }

            if !s.can_redo() {
                redo.clear();
            }
            let now = ids(&s.script);
            let live: HashSet<BlockId> = now.iter().copied().collect();
            assert_eq!(live.len(), now.len(), "seed {seed} step {step} {label}: ids are unique");
            let new_events: Vec<EventKind> = s.identity_events()[cursor..].iter().map(|e| e.kind.clone()).collect();
            cursor = s.identity_events().len();
            for e in &new_events {
                *t.by_kind.entry(kind_name(e)).or_default() += 1;
            }
            for id in &live {
                if ever_dead.contains(id) {
                    assert!(
                        new_events.iter().any(|e| matches!(e, EventKind::Revived { id: x, .. } if x == id)),
                        "seed {seed} step {step} {label}: retired id {id} is back without a Revived event"
                    );
                    ever_dead.remove(id);
                }
                assert!(!s.identity.is_retired(*id), "seed {seed} step {step} {label}: a live id is retired");
            }
            ever_dead.extend(live_before.difference(&live));
            let text_now = |id: &BlockId| s.script.paras.iter().find(|p| p.id == Some(*id)).map(|p| p.text.clone()).unwrap_or_default();
            // Typing or pasting a line equal to a block that just went away is not an exchange.
            let norm = |t: &str| t.trim_start_matches(['.', '!', '@', '>', '~', '#', '=']).to_lowercase();
            // A group is seen as one change: an exchange it flags is reported, not silent, and
            // that is all the registry promises when the intermediate states are gone.
            let grouped = label.starts_with("group");
            let flagged: HashSet<BlockId> = new_events
                .iter()
                .filter_map(|e| match e {
                    EventKind::Conflict { kind: ConflictKind::Exchange, id, .. } if grouped => Some(*id),
                    _ => None,
                })
                .collect();
            let explained = |id: &BlockId| flagged.contains(id) || typed.iter().any(|l| norm(l) == norm(&text_now(id)));
            for e in &new_events {
                let bad = match e {
                    EventKind::Conflict { kind: ConflictKind::Exchange, id, .. } => !explained(id),
                    EventKind::Conflict { kind: ConflictKind::DuplicateOnLoad, .. } | EventKind::Foreign { .. } | EventKind::LateStamp { .. } => true,
                    _ => false,
                };
                let dump = |sc: &Script| sc.paras.iter().map(|p| (p.id.unwrap().0 % 1000, p.text.clone())).collect::<Vec<_>>();
                assert!(
                    !bad,
                    "seed {seed} step {step} {label}: {e:?}
before {:?}
after {:?}",
                    dump(&before_script),
                    dump(&s.script)
                );
            }
            if !label.starts_with("undo") && !label.starts_with("redo") {
                let swaps: Vec<_> = silent_swaps(&before_script, &s.script).into_iter().filter(|(x, _)| !explained(x)).collect();
                assert!(swaps.is_empty(), "seed {seed} step {step} {label}: silent swaps {swaps:?}");
            }
            for id in ever_dead.iter() {
                assert!(s.identity.knows(*id), "a retired id stays known");
            }
        }
        // Everything undone, everything redone: the ids come back exactly.
        let end = ids(&s.script);
        let mut undone = 0;
        while s.can_undo() {
            s.run("edit.undo", &json!({})).unwrap();
            undone += 1;
        }
        for _ in 0..undone {
            s.run("edit.redo", &json!({})).unwrap();
        }
        assert_eq!(ids(&s.script), end, "seed {seed}: undoing everything then redoing everything returns the exact ids");
    }
    let mut kinds: Vec<_> = t.by_kind.iter().collect();
    kinds.sort();
    eprintln!(
        "identity property test: {SEEDS} seeds x {STEPS} steps = {} steps ({} commands, {} that edited, {} failed, {} undos, {} redos, {} undo/redo round trips, {} flagged ties, {} groups committed, {} aborted); events {kinds:?}",
        t.steps, t.commands, t.edits, t.failed, t.undos, t.redos, t.undo_redo_checks, t.ties, t.committed_groups, t.aborted_groups
    );
    assert!(t.edits > SEEDS as usize * 8, "the generator must really edit: {}", t.edits);
    assert!(t.undos > 500 && t.redos > 100 && t.ties > 50, "{} ties", t.ties);
    assert!(t.committed_groups > 500 && t.aborted_groups > 200, "{} committed, {} aborted", t.committed_groups, t.aborted_groups);
}
