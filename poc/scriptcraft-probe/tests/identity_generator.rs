//! Random command generator shared by the identity spike tests. The scripts repeat headings and
//! blocks on purpose (3 headings, 7 block kinds): identical content is the hard case.
//! Each command also returns the hint a command bus could derive from its own parameters and the
//! script before the command, never from ids.
#![allow(dead_code)]

use scriptcraft_doc::{Element, Para, Pos, Script};

#[path = "identity_proto.rs"]
pub mod proto;

use proto::*;

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

pub const HEADINGS: [&str; 3] = ["INT. CUISINE - JOUR", "INT. SALON - NUIT", "EXT. JARDIN - JOUR"];
pub const BLOCKS: [(Element, &str); 7] = [
    (Element::Action, "Clara entre."),
    (Element::Action, "Il pleut."),
    (Element::Character, "Clara"),
    (Element::Dialogue, "Oui."),
    (Element::Character, "Marc"),
    (Element::Dialogue, "Non."),
    (Element::Action, "Silence."),
];

pub fn random_script(rng: &mut Rng) -> Script {
    let mut v = Vec::new();
    for _ in 0..3 + rng.below(3) {
        v.push(Para::new(Element::SceneHeading, HEADINGS[rng.below(HEADINGS.len())]));
        for _ in 0..2 + rng.below(4) {
            let (e, t) = BLOCKS[rng.below(BLOCKS.len())];
            v.push(Para::new(e, t));
        }
    }
    Script::from_paras(v).expect("script")
}

pub fn boundary(s: &str, off: usize) -> usize {
    let mut o = off.min(s.len());
    while !s.is_char_boundary(o) {
        o -= 1;
    }
    o
}

fn identity(n: usize, edited: Option<usize>) -> Hint {
    let pairs = (0..n).map(|j| (j, j, if Some(j) == edited { PairKind::InPlace } else { PairKind::Same })).collect();
    Hint { pairs, ..Hint::default() }
}

/// `old[a..b]` replaced by `m` new paragraphs at `a`; everything else shifts.
fn splice(n: usize, a: usize, b: usize, m: usize) -> Hint {
    let mut pairs: Vec<(usize, usize, PairKind)> = (0..a).map(|j| (j, j, PairKind::Same)).collect();
    pairs.extend((b..n).map(|j| (j, j - b + a + m, PairKind::Same)));
    Hint { pairs, fresh_new: (a..a + m).collect(), gone_old: (a..b).collect() }
}

/// What a `delete_range` did to identities. `drift` simulates a bus whose rules went stale: the
/// first paragraph always survives, as upstream does for its anchors.
pub fn delete_hint(o: &Script, a: Pos, b: Pos, drift: bool) -> Hint {
    let (a, b) = (o.clamp(a), o.clamp(b));
    if a.para == b.para {
        return identity(o.paras.len(), Some(a.para));
    }
    let tail_len = o.paras[b.para].len() - b.off;
    let survivor = if drift || a.off > 0 || tail_len == 0 { a.para } else { b.para };
    let n = o.paras.len();
    let mut pairs: Vec<(usize, usize, PairKind)> = (0..a.para).map(|j| (j, j, PairKind::Same)).collect();
    let kind = if a.off == 0 && tail_len == 0 { PairKind::InPlace } else { PairKind::Joined };
    pairs.push((survivor, a.para, kind));
    pairs.extend((b.para + 1..n).map(|j| (j, j - (b.para - a.para), PairKind::Same)));
    let gone_old = (a.para..=b.para).filter(|j| *j != survivor).collect();
    Hint { pairs, fresh_new: Vec::new(), gone_old }
}

/// Apply one random command with the id semantics ADR-001 specifies. Returns its name and the
/// hint (`None` for a snapshot restore); `None` = not applicable.
pub fn random_op(s: &mut Script, rng: &mut Rng, undo: &mut Vec<Script>, drift: bool) -> Option<(&'static str, Option<Hint>)> {
    let n = s.paras.len();
    let i = rng.below(n);
    let len = s.paras[i].text.len();
    let snapshot = s.clone();
    let (name, hint) = match rng.below(11) {
        0 => {
            let at = boundary(&s.paras[i].text, rng.below(len + 1));
            let text = ["x", "é", "🎭", " oui"][rng.below(4)];
            s.insert_text(Pos::new(i, at), text).ok()?;
            ("type", identity(n, Some(i)))
        }
        1 if len > 0 => {
            let a = boundary(&s.paras[i].text, rng.below(len));
            let b = boundary(&s.paras[i].text, a + 1 + rng.below(3));
            delete_range_instrumented(s, Pos::new(i, a), Pos::new(i, b));
            ("delete-in-paragraph", identity(n, Some(i)))
        }
        2 => {
            let at = boundary(&s.paras[i].text, rng.below(len + 1));
            let el = s.paras[i].element;
            s.split(Pos::new(i, at), el).ok()?;
            let whole = at == 0 && len > 0;
            let mut pairs: Vec<(usize, usize, PairKind)> = (0..i).map(|j| (j, j, PairKind::Same)).collect();
            if whole {
                pairs.push((i, i + 1, PairKind::Same));
            } else {
                pairs.push((i, i, PairKind::InPlace));
            }
            pairs.extend((i + 1..n).map(|j| (j, j + 1, PairKind::Same)));
            ("split", Hint { pairs, fresh_new: vec![if whole { i } else { i + 1 }], gone_old: Vec::new() })
        }
        3 if i + 1 < n => {
            let h = delete_hint(s, Pos::new(i, len), Pos::new(i + 1, 0), drift);
            delete_range_instrumented(s, Pos::new(i, len), Pos::new(i + 1, 0));
            ("join", h)
        }
        4 => {
            let sc = s.scenes();
            let k = sc.get(rng.below(sc.len()))?.clone();
            let (a, b) = (Pos::new(k.para, 0), if k.end < n { Pos::new(k.end, 0) } else { s.end() });
            let h = delete_hint(s, a, b, drift);
            delete_range_instrumented(s, a, b);
            ("delete-scene", h)
        }
        5 => {
            let sc = s.scenes();
            if sc.len() < 2 {
                return None;
            }
            let (from, to) = (rng.below(sc.len()), rng.below(sc.len()));
            let mut order: Vec<usize> = (0..sc.len()).collect();
            let item = order.remove(from);
            order.insert(to, item);
            let mut pairs: Vec<(usize, usize, PairKind)> = (0..sc[0].para).map(|j| (j, j, PairKind::Same)).collect();
            let mut next = sc[0].para;
            for k in order {
                for j in sc[k].para..sc[k].end {
                    pairs.push((j, next, PairKind::Same));
                    next += 1;
                }
            }
            s.move_scene(from, to).ok()?;
            ("move-scene", Hint { pairs, ..Hint::default() })
        }
        6 => {
            let sc = s.scenes();
            let k = sc.get(rng.below(sc.len()))?.clone();
            let clip: Vec<Para> = s.paras[k.para..k.end].to_vec();
            let at = if rng.below(2) == 0 { 0 } else { n };
            paste_paras_hooked(s, at, &clip);
            ("paste-scene", splice(n, at, at, clip.len()))
        }
        7 => {
            let e = Element::ALL[rng.below(Element::ALL.len())];
            s.set_element(i, e).ok()?;
            ("set-element", identity(n, Some(i)))
        }
        8 => {
            let el = s.paras[i].element;
            s.paras.insert(i, Para::new(el, ""));
            ("enter-at-start", splice(n, i, i, 1))
        }
        9 => {
            let blank = s.paras.iter().position(|p| p.text.is_empty())?;
            if n < 2 {
                return None;
            }
            s.paras.remove(blank);
            ("remove-blank", splice(n, blank, blank + 1, 0))
        }
        10 => {
            let prev = undo.pop()?;
            *s = prev;
            return Some(("undo", None));
        }
        _ => return None,
    };
    if *s == snapshot {
        return None;
    }
    undo.push(snapshot);
    Some((name, Some(hint)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Exact,
    Flagged,
    Lost,
    FreshOk,
    /// Attached to another block with identical or empty content: no content method can tell.
    Tie,
    /// Attached to a block with different content.
    Hard,
}

/// Judge one new paragraph's slot against the oracle (`truth` = its old index, if it has one).
pub fn judge(slot: &Slot, truth: Option<usize>, old: &[Fp], para: &Fp) -> Verdict {
    match (slot, truth) {
        (Slot::Matched { old: j, .. }, Some(tj)) if *j == tj => Verdict::Exact,
        (Slot::Matched { old: j, stage }, _) => {
            let same_as_truth = truth.is_some_and(|tj| old[tj] == old[*j]);
            let same_as_para = old[*j] == *para;
            let empty = para.text.is_empty();
            if (same_as_truth || (truth.is_none() && same_as_para) || empty) && (stage.is_exact() || empty) { Verdict::Tie } else { Verdict::Hard }
        }
        (Slot::Ambiguous { .. }, _) => Verdict::Flagged,
        (Slot::Fresh, None) => Verdict::FreshOk,
        (Slot::Fresh, Some(_)) => Verdict::Lost,
    }
}
