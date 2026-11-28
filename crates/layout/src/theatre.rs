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

/// The piece of an inline speech that sits on its first row before the speech text.
#[derive(Clone, Debug)]
pub(crate) struct Lead {
    pub pieces: Vec<LeadPiece>,
    /// Columns the pieces take, which the speech's first row gives up.
    pub cols: usize,
}

/// A paragraph set on the first row of an inline speech, with its display-only text after it.
#[derive(Clone, Debug)]
pub(crate) struct LeadPiece {
    pub para: usize,
    pub el: Element,
    pub suffix: &'static str,
}

/// The inline lead of the block `first..end` (a cue, its parentheticals, then a speech), or
/// `None` when the block cannot open with it: no speech, or a lead wider than half the row.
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
    // The pieces are not clipped to the row: a lead that leaves less than half of it falls back.
    (cols * 2 <= width).then_some((Lead { pieces, cols }, at))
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

/// The cast page: the title, then one block per role (name, description from column 24).
/// Unnumbered, like the title page; it is never part of the on-screen layout.
pub fn cast_page(script: &Script, cast: &[CastEntry]) -> Page {
    let paper = script.settings.page.paper;
    let page_w = paper.width_pt();
    let (left, right) = (inch(scriptcraft_doc::BLOCK_LEFT), page_w - inch(scriptcraft_doc::BLOCK_LEFT));
    let width = chars_between(left, right);
    let rows = crate::body_rows(paper);
    let bold = |text: &str| vec![Span { start: 0, end: text.len(), style: Style::PLAIN.with(Flag::Bold, true) }];
    let mut lines = Vec::new();
    let mut row = 0usize;
    let title_x = (page_w - CAST_TITLE.chars().count() as f32 * CHAR_W) / 2.0;
    lines.push(Line { spans: bold(CAST_TITLE), ..deco(LineKind::Title, title_x, TOP + 3.0 * LINE_H, CAST_TITLE) });
    row += 6;
    'roles: for c in cast {
        let name = c.name.trim();
        let desc = c.description.split_whitespace().collect::<Vec<_>>().join(" ");
        let desc_rows = if desc.is_empty() { Vec::new() } else { wrap(&desc, width.saturating_sub(DESCRIPTION_COL).max(8)) };
        let name_rows = wrap(name, DESCRIPTION_COL - 2);
        for k in 0..name_rows.len().max(desc_rows.len()).max(1) {
            if row >= rows {
                break 'roles;
            }
            let y = TOP + row as f32 * LINE_H;
            if let Some(&(s, e)) = name_rows.get(k) {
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
    lines.retain(|l| !l.text.is_empty());
    Page { number: None, label: String::new(), title_page: false, lines }
}

/// Act titles that print before scene heading `i`: its Act structure points, except one the
/// preceding General paragraph already prints.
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
