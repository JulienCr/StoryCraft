//! The history port behaves like the real `Session` on script-only sequences.

use scriptcraft_doc::{Element, Para, Script};
use scriptcraft_engine::{Selection, Session};
use serde_json::json;
use storycraft_undo_spike::{StorySession, StoryState, replace_all};

fn start() -> Script {
    Script::from_paras(vec![Para::new(Element::Action, "ab")]).expect("script")
}

fn view(s: &Script) -> Vec<(String, String)> {
    s.paras.iter().map(|p| (format!("{:?}", p.element), p.text.clone())).collect()
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Type(&'static str),
    Swap(&'static str, &'static str),
    Caret,
    Undo,
    Redo,
}

struct Pair {
    real: Session,
    port: StorySession,
}

impl Pair {
    fn new() -> Self {
        let mut real = Session::new(start());
        real.sel = Selection::caret(real.script.end());
        Pair { real, port: StorySession::new(start(), StoryState::default(), 0) }
    }

    fn caret_to_end(&mut self) {
        self.real.run("caret.docEnd", &json!({})).expect("caret");
        self.port.non_mutating();
    }

    fn step(&mut self, op: Op) {
        match op {
            Op::Type(t) => {
                self.real.run("text.insert", &json!({"text": t})).expect("type");
                self.port
                    .edit("Type Text", true, |s| {
                        let end = s.end();
                        s.insert_text(end, t).map(|_| ()).map_err(|e| e.to_string())
                    })
                    .expect("type");
            }
            Op::Swap(a, b) => {
                self.real.run("edit.replaceAll", &json!({"find": a, "replace": b, "matchCase": true})).expect("replaceAll");
                self.port
                    .edit("Replace All", false, |s| {
                        replace_all(s, a, b);
                        Ok(())
                    })
                    .expect("replaceAll");
            }
            Op::Caret => self.caret_to_end(),
            Op::Undo => {
                self.real.run("edit.undo", &json!({})).ok();
                self.port.undo().expect("undo");
                self.caret_to_end();
            }
            Op::Redo => {
                self.real.run("edit.redo", &json!({})).ok();
                self.port.redo().expect("redo");
                self.caret_to_end();
            }
        }
    }

    fn assert_same(&self, at: &str) {
        assert_eq!(view(&self.real.script), view(&self.port.script), "{at}: script");
        assert_eq!(self.real.can_undo(), self.port.can_undo(), "{at}: can_undo");
        assert_eq!(self.real.can_redo(), self.port.can_redo(), "{at}: can_redo");
        assert_eq!(self.real.undo_label(), self.port.undo_label(), "{at}: undo_label");
    }

    /// Undo everything, then redo everything, comparing after every step.
    fn unwind(&mut self) {
        let mut n = 0;
        while self.real.can_undo() {
            self.step(Op::Undo);
            self.assert_same(&format!("unwind {n}"));
            n += 1;
        }
        assert!(!self.port.can_undo());
        while self.real.can_redo() {
            self.step(Op::Redo);
            self.assert_same(&format!("rewind {n}"));
            n += 1;
        }
    }
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

#[test]
fn random_sequences_of_typing_replacing_caret_moves_and_undo_redo_agree_with_the_real_session() {
    let mut rng = Lcg(7);
    for seq in 0..200 {
        let mut p = Pair::new();
        for i in 0..60 {
            let op = match rng.next(9) {
                0..=3 => Op::Type(["a", "b", "ab"][rng.next(3) as usize]),
                4 => Op::Swap("a", "b"),
                5 => Op::Swap("b", "a"),
                6 => Op::Caret,
                7 => Op::Undo,
                _ => Op::Redo,
            };
            p.step(op);
            p.assert_same(&format!("seq {seq} step {i} {op:?}"));
        }
        p.unwind();
    }
}

#[test]
fn both_stacks_stop_at_five_hundred_steps_and_drop_the_oldest() {
    let mut p = Pair::new();
    for _ in 0..520 {
        p.step(Op::Type("a"));
        p.step(Op::Caret);
    }
    p.assert_same("filled");
    let mut undone = 0;
    while p.real.can_undo() {
        p.step(Op::Undo);
        undone += 1;
        p.assert_same(&format!("undo {undone}"));
    }
    assert_eq!(undone, 500);
    assert!(!p.port.can_undo());
}
