//! The French theatre profile on the page: inline speaker names, stage-direction typography, act
//! headings and the cast page. Everything here is reached only when `Settings::theatre` is set.

use scriptcraft_doc::{Element, Flag, Para, Script, Span, Style, TheatreStyle};
use scriptcraft_geom::{CHAR_W, LINE_H, TOP, chars_between, inch};
use serde::Serialize;

use crate::{Line, LineKind, Page, deco, wrap, wrap_breaks};

/// Title of the cast page: the play's language, not the window's.
pub const CAST_TITLE: &str = "DISTRIBUTION";

/// What follows an inline speaker's name.
const NAME_END: &str = ". \u{2014} ";
/// The same after a name that already ends with a full stop.
const NAME_END_DOTTED: &str = " \u{2014} ";

/// The name and stage directions that open an inline speech: on its first row before the text,
/// or, when they are too wide for that, on rows of their own above it.
#[derive(Clone, Debug)]
pub(crate) struct Lead {
    pub pieces: Vec<LeadPiece>,
    /// Columns the pieces take on the speech's first row (0 when they have rows of their own).
    pub cols: usize,
    /// The rows of their own, each holding pieces side by side; empty when they open the speech.
    pub rows: Vec<Vec<LeadSeg>>,
}

/// A stretch of a piece's text on a row of the lead, from column `col`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LeadSeg {
    pub piece: usize,
    pub start: usize,
    pub end: usize,
    pub col: usize,
    /// The piece's display-only text follows (the last stretch of a piece).
    pub suffix: bool,
}

/// A paragraph set on the first row of an inline speech, with its display-only text after it.
#[derive(Clone, Debug)]
pub(crate) struct LeadPiece {
    pub para: usize,
    pub el: Element,
    pub suffix: &'static str,
}

/// The inline lead of the block `first..end` (a cue, its parentheticals, then a speech) and the
/// speech's paragraph, or `None` when the block has no speech. A lead wider than half the row
/// gets rows of its own and the speech starts on the next one.
pub(crate) fn lead_of(script: &Script, first: usize, end: usize, width: usize) -> Option<(Lead, usize)> {
    let cue = script.paras.get(first)?;
    let mut pieces =
        vec![LeadPiece { para: first, el: Element::Character, suffix: if cue.text.ends_with('.') { NAME_END_DOTTED } else { NAME_END } }];
    let mut at = first + 1;
    while at < end && script.paras.get(at).is_some_and(|p| p.element == Element::Parenthetical) {
        pieces.push(LeadPiece { para: at, el: Element::Parenthetical, suffix: " " });
        at += 1;
    }
    if at >= end || script.paras.get(at).is_none_or(|p| p.element != Element::Dialogue) {
        return None;
    }
    let cols: usize = pieces.iter().map(|k| script.paras.get(k.para).map_or(0, |p| p.text.chars().count()) + k.suffix.chars().count()).sum();
    if cols * 2 <= width {
        return Some((Lead { pieces, cols, rows: Vec::new() }, at));
    }
    let rows = lead_rows(script, &pieces, width);
    Some((Lead { pieces, cols: 0, rows }, at))
}

/// Lay the pieces out side by side on rows `width` columns wide; a piece that does not fit the
/// rest of a row starts the next one, and a piece wider than a row wraps.
fn lead_rows(script: &Script, pieces: &[LeadPiece], width: usize) -> Vec<Vec<LeadSeg>> {
    let mut rows: Vec<Vec<LeadSeg>> = vec![Vec::new()];
    let mut col = 0;
    for (k, piece) in pieces.iter().enumerate() {
        let text = script.paras.get(piece.para).map_or("", |p| p.text.as_str());
        let parts = wrap(text, width);
        for (j, &(start, end)) in parts.iter().enumerate() {
            let last = j + 1 == parts.len();
            let len = text.get(start..end).map_or(0, |t| t.chars().count()) + if last { piece.suffix.chars().count() } else { 0 };
            if col > 0 && col + len > width {
                rows.push(Vec::new());
                col = 0;
            }
            if let Some(row) = rows.last_mut() {
                row.push(LeadSeg { piece: k, start, end, col, suffix: last });
            }
            col += len;
            if !last {
                rows.push(Vec::new());
                col = 0;
            }
        }
    }
    rows
}

/// [`wrap_breaks`] where the first row has only `first` columns and later rows `width`.
pub(crate) fn wrap_breaks_lead(text: &str, first: usize, width: usize) -> Vec<(usize, usize)> {
    let head_end = text.find('\n').unwrap_or(text.len());
    let head = text.get(..head_end).unwrap_or("");
    let (s, e) = wrap(head, first).first().copied().unwrap_or((0, 0));
    let mut out = vec![(s, e)];
    let mut n = e;
    while head.get(n..).is_some_and(|t| t.starts_with(' ')) {
        n += 1;
    }
    if n < head.len() {
        out.extend(wrap(head.get(n..).unwrap_or(""), width).into_iter().map(|(a, b)| (n + a, n + b)));
    }
    if head_end < text.len() {
        let at = head_end + 1;
        out.extend(wrap_breaks(text.get(at..).unwrap_or(""), width).into_iter().map(|(a, b)| (at + a, at + b)));
    }
    out
}

/// The display styling of theatre text: stage directions in italic, a stacked speaker's name in
/// bold. `spans` come out covering the whole `len` bytes of the line.
pub(crate) fn overlay(style: TheatreStyle, el: Element, spans: Vec<Span>, len: usize) -> Vec<Span> {
    let flag = match el {
        Element::Action | Element::Parenthetical => Flag::Italic,
        Element::Character if style == TheatreStyle::Stacked => Flag::Bold,
        _ => return spans,
    };
    if len == 0 {
        return spans;
    }
    let mut out = Vec::with_capacity(spans.len() * 2 + 1);
    let mut at = 0;
    for sp in &spans {
        if sp.start > at {
            out.push(Span { start: at, end: sp.start, style: Style::PLAIN.with(flag, true) });
        }
        out.push(Span { start: sp.start, end: sp.end, style: sp.style.with(flag, true) });
        at = sp.end.max(at);
    }
    if at < len {
        out.push(Span { start: at, end: len, style: Style::PLAIN.with(flag, true) });
    }
    out
}

/// A role of the cast page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CastEntry {
    pub name: String,
    pub description: String,
}

/// Column where a role's description starts, from the name's left edge.
const DESCRIPTION_COL: usize = 24;

/// Rows above the first role: the title sits on the third, then a gap.
const CAST_FIRST_ROW: usize = 6;

/// The cast pages: a title, then one block per role (name, description from column 24). The
/// cast flows onto as many pages as it needs, the next ones titled `DISTRIBUTION (SUITE)`; a
/// role stays whole when it fits. Unnumbered, like the title page, and never on screen.
pub fn cast_pages(script: &Script, cast: &[CastEntry]) -> Vec<Page> {
    let paper = script.settings.page.paper;
    let page_w = paper.width_pt();
    let (left, right) = (inch(scriptcraft_doc::BLOCK_LEFT), page_w - inch(scriptcraft_doc::BLOCK_LEFT));
    let width = chars_between(left, right);
    let rows = crate::body_rows(paper);
    let bold = |text: &str| vec![Span { start: 0, end: text.len(), style: Style::PLAIN.with(Flag::Bold, true) }];
    let head = |n: usize| {
        let title = if n == 0 { CAST_TITLE.to_string() } else { format!("{CAST_TITLE} (SUITE)") };
        let x = (page_w - title.chars().count() as f32 * CHAR_W) / 2.0;
        Line { spans: bold(&title), ..deco(LineKind::Title, x, TOP + 3.0 * LINE_H, &title) }
    };
    let mut pages: Vec<Vec<Line>> = Vec::new();
    let mut lines = vec![head(0)];
    let mut row = CAST_FIRST_ROW;
    for c in cast {
        let name = c.name.trim();
        let desc = c.description.split_whitespace().collect::<Vec<_>>().join(" ");
        let desc_rows = if desc.is_empty() { Vec::new() } else { wrap(&desc, width.saturating_sub(DESCRIPTION_COL).max(8)) };
        let name_rows = wrap(name, DESCRIPTION_COL - 2);
        let height = name_rows.len().max(desc_rows.len()).max(1);
        for k in 0..height {
            if row >= rows || (k == 0 && row > CAST_FIRST_ROW && row + height > rows) {
                pages.push(std::mem::replace(&mut lines, vec![head(pages.len() + 1)]));
                row = CAST_FIRST_ROW;
            }
            let y = TOP + row as f32 * LINE_H;
            if let Some(&(s, e)) = name_rows.get(k).filter(|(s, e)| s != e) {
                let t = name.get(s..e).unwrap_or("");
                lines.push(Line { spans: bold(t), ..deco(LineKind::Title, left, y, t) });
            }
            if let Some(&(s, e)) = desc_rows.get(k) {
                lines.push(deco(LineKind::Title, left + DESCRIPTION_COL as f32 * CHAR_W, y, desc.get(s..e).unwrap_or("")));
            }
            row += 1;
        }
        row += 1;
    }
    pages.push(lines);
    pages.into_iter().map(|lines| Page { number: None, label: String::new(), title_page: false, lines }).collect()
}

/// Act titles that print before paragraph `i` (a heading, or the text an act with no heading
/// after it opens): its Act structure points, except one the preceding General paragraph prints.
pub(crate) fn acts_before(script: &Script, i: usize) -> Vec<String> {
    let Some(p) = script.paras.get(i) else { return Vec::new() };
    let printed: Option<&Para> = i.checked_sub(1).and_then(|k| script.paras.get(k)).filter(|q| q.element == Element::General);
    p.structure
        .iter()
        .filter(|pt| pt.kind == scriptcraft_doc::StructureKind::Act)
        .filter(|pt| !printed.is_some_and(|q| q.text.trim().eq_ignore_ascii_case(pt.title.trim())))
        .map(|pt| pt.title.clone())
        .collect()
}
