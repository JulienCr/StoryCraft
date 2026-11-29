//! Reading back the speech layouts StoryCraft prints for the French theatre profile (issue #97).
//!
//! `stacked`: the speaker's name in bold alone on its line, then the speech, all at the left
//! margin. `inline`: `NAME. — (stage direction) first words of the speech` on one line, the
//! rest of the speech below it at the same margin. Neither gives the importer an indent to tell
//! a name from a line of speech, so names are found by their look instead.

use scriptcraft_doc::{BLOCK_LEFT, BLOCK_RIGHT, Style};

use super::{Line, Page, Seg};
use crate::shape::{self, Styled};

/// A speech layout the importer reads by the look of the speaker's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    Inline,
    Stacked,
}

impl Layout {
    pub fn id(self) -> &'static str {
        match self {
            Layout::Inline => "inline",
            Layout::Stacked => "stacked",
        }
    }
}

/// How far from the left margin a name may start, inches.
const MARGIN_SLACK: f32 = 0.15;
/// Longest speaker name, characters (the same bound the context reader gives a cue).
const MAX_NAME: usize = 45;
/// Offset between the pieces of a split line, inches: they stay on "one line" for the joining rules.
const PIECE_STEP: f32 = 0.001;
/// Names a layout needs before it is believed.
const MIN_NAMES: usize = 2;

fn plain_caps(t: &str) -> bool {
    let t = t.trim();
    shape::is_caps(t)
        && t.chars().count() <= MAX_NAME
        && !t.starts_with('(')
        && !t.ends_with(':')
        && !shape::is_heading(t)
        && !shape::is_transition_text(t)
}

/// Whether every letter of `t` is bold (the spaces between words are never styled).
pub(super) fn all_bold(t: &Styled) -> bool {
    let mut letters = t.0.iter().filter(|(c, _)| !c.is_whitespace()).peekable();
    letters.peek().is_some() && letters.all(|(_, st)| st.bold)
}

/// A bold name alone on its line at the left margin.
fn stacked_name(l: &Line, base: f32) -> bool {
    l.segs.len() == 1 && l.x() <= base + MARGIN_SLACK && l.segs.iter().all(|s| all_bold(&s.text)) && plain_caps(&l.text())
}

/// Where the lead of an inline speech ends: the name, its stage directions and the speech's
/// first words are `(name, directions, rest)` of the line's characters.
fn inline_lead(chars: &[(char, Style)]) -> Option<(usize, Vec<(usize, usize)>, usize)> {
    let is = |i: usize, want: char| chars.get(i).is_some_and(|(c, _)| *c == want);
    let dash = (0..chars.len()).find(|&i| is(i, ' ') && is(i + 1, '\u{2014}') && (i + 2 >= chars.len() || is(i + 2, ' ')))?;
    let name_end = {
        let mut e = dash;
        if e > 0 && chars.get(e - 1).is_some_and(|(c, _)| *c == '.') {
            e -= 1;
        }
        e
    };
    let name: String = chars.get(..name_end)?.iter().map(|(c, _)| *c).collect();
    if name.trim().is_empty() || !plain_caps(&name) {
        return None;
    }
    let mut at = dash + 3;
    let mut directions = Vec::new();
    loop {
        while chars.get(at).is_some_and(|(c, _)| *c == ' ') {
            at += 1;
        }
        if chars.get(at).is_none_or(|(c, _)| *c != '(') {
            return Some((name_end, directions, at));
        }
        let close = chars.get(at..)?.iter().position(|(c, _)| *c == ')')? + at;
        directions.push((at, close + 1));
        at = close + 1;
    }
}

/// The layout the body pages use, if their names tell one.
pub(super) fn detect(pages: &[Page], first_body: usize, base: f32) -> Option<Layout> {
    let lines = || pages.iter().skip(first_body).flat_map(|p| p.lines.iter());
    let inline = lines().filter(|l| l.segs.len() == 1 && l.x() <= base + MARGIN_SLACK && inline_lead(&l.styled().0).is_some()).count();
    let stacked = lines().filter(|l| stacked_name(l, base)).count();
    match (inline >= MIN_NAMES, stacked >= MIN_NAMES) {
        (true, false) => Some(Layout::Inline),
        (false, true) => Some(Layout::Stacked),
        (true, true) => Some(if inline >= stacked { Layout::Inline } else { Layout::Stacked }),
        (false, false) => None,
    }
}

/// The right edge of the speeches in the theatre profile StoryCraft prints (A4, text block from
/// [`BLOCK_LEFT`] in columns of `cw` inches), when `base` and the paper say the PDF is one.
pub(super) fn verse_limit(paper_width: f32, base: f32, cw: f32) -> Option<f32> {
    let a4 = (paper_width - 8.27).abs() < 0.1;
    (a4 && (base - BLOCK_LEFT).abs() < 0.06 && cw > 0.05).then(|| BLOCK_LEFT + ((BLOCK_RIGHT - BLOCK_LEFT) / cw).floor() * cw)
}

/// Whether the line break after a line of a speech ending at `end` is one the author typed: the
/// next line's first word would have fitted on it, which a wrapped line never leaves room for.
pub(super) fn is_verse_break(end: f32, cw: f32, next: &Styled, limit: f32) -> bool {
    let word = next.0.iter().take_while(|(c, _)| !c.is_whitespace()).count();
    word > 0 && end + cw * (1 + word) as f32 <= limit + cw / 2.0
}

/// A piece of `line`'s text from character `from` to `to`, on a line `step` pieces below it.
fn piece(line: &Line, text: &Styled, from: usize, to: usize, step: usize) -> Option<Line> {
    let total = text.0.len().max(1) as f32;
    let slice = Styled(text.0.get(from..to)?.to_vec()).clean();
    if slice.is_blank() {
        return None;
    }
    let (x, end) = (line.x(), line.x_end());
    let at = |i: usize| x + (end - x) * i as f32 / total;
    let seg = Seg { x: at(from), x_end: at(to), text: slice };
    Some(Line { page: line.page, y: line.y + PIECE_STEP * step as f32, segs: vec![seg], scene_number: line.scene_number.clone(), cue: false })
}

/// Mark or split the lines that open a speech, so the context reader sees names as names.
pub(super) fn prepare(pages: &mut [Page], first_body: usize, layout: Layout, base: f32) {
    for p in pages.iter_mut().skip(first_body) {
        match layout {
            Layout::Stacked => {
                for l in &mut p.lines {
                    l.cue = stacked_name(l, base);
                }
            }
            Layout::Inline => {
                let lines = std::mem::take(&mut p.lines);
                for l in lines {
                    let text = l.styled();
                    let lead = (l.segs.len() == 1 && l.x() <= base + MARGIN_SLACK).then(|| inline_lead(&text.0)).flatten();
                    let Some((name_end, directions, rest)) = lead else {
                        p.lines.push(l);
                        continue;
                    };
                    let mut pieces: Vec<Line> = Vec::new();
                    pieces.extend(piece(&l, &text, 0, name_end, 0).map(|x| Line { cue: true, ..x }));
                    for (a, b) in directions {
                        pieces.extend(piece(&l, &text, a, b, pieces.len()));
                    }
                    pieces.extend(piece(&l, &text, rest, text.0.len(), pieces.len()));
                    p.lines.extend(pieces);
                }
            }
        }
    }
}
