//! The verified block index: the source text cut into blank-line separated blocks, grouped into
//! units (a paragraph-bearing block with the blocks that belong to it), and checked against the
//! whole-file upstream parse. The upstream parser stays the only grammar; the segmenter only
//! knows blank lines, protected regions and three families of blocks that hold no paragraph.

use std::ops::Range;

use scriptcraft_doc::{Element, MAX_PARAS, Para, Script, TitlePage};
use scriptcraft_fountain::{MAX_INPUT, parse};

use crate::regions::{self, Region, RegionKind};
use crate::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attach {
    /// Belongs to the next paragraph (own-line note, section and its synopsis).
    Pre,
    /// Belongs to the previous paragraph (synopsis, colour and tags notes).
    Post,
    /// Never owned: kept verbatim (boneyard, page break, title page, unknown).
    Free,
}

#[derive(Clone, Debug)]
pub(crate) struct Seg {
    pub range: Range<usize>,
    pub blank: bool,
    /// Paragraphs the upstream parser reads from this block alone.
    pub paras: usize,
    pub attach: Attach,
}

/// A paragraph-bearing block with the zero-paragraph blocks that belong to it.
#[derive(Clone, Debug)]
pub(crate) struct UnitIdx {
    pub segs: Range<usize>,
    pub paras: Range<usize>,
}

/// Why the end of a file is not read by the upstream parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TruncationCause {
    /// More than `scriptcraft_doc::MAX_PARAS` paragraphs.
    ParagraphLimit,
    /// More than `scriptcraft_fountain::MAX_INPUT` bytes.
    InputLimit,
}

/// The part of a file the upstream parser never reads (kept verbatim, not editable).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tail {
    pub start: usize,
    pub cause: TruncationCause,
}

pub(crate) struct Index {
    pub segs: Vec<Seg>,
    pub units: Vec<UnitIdx>,
    pub regions: Vec<Region>,
    /// `Err`: the isolated block reads do not add up to the whole-file read.
    pub alignment: Result<(), String>,
    pub tail: Option<Tail>,
    pub title_seg: Option<usize>,
    pub board: Option<Range<usize>>,
}

impl Index {
    /// The unit that owns paragraph `p` of the script, if any.
    pub fn unit_of(&self, p: usize) -> Option<usize> {
        let i = self.units.partition_point(|u| u.paras.end <= p);
        self.units.get(i).filter(|u| u.paras.contains(&p)).map(|_| i)
    }
}

fn core_eq(a: &Para, b: &Para) -> bool {
    a.element == b.element && a.text == b.text && a.scene_number == b.scene_number && a.dual == b.dual && a.spans == b.spans
}

fn is_empty_action(p: &Para) -> bool {
    p.element == Element::Action && p.text.is_empty()
}

/// Whether a lone empty Action is the placeholder the parser adds to an empty result, not a
/// paragraph the text spells out (`!`): a following sentinel paragraph tells them apart.
fn is_placeholder(src: &str, parsed: &Script) -> bool {
    parsed.paras.len() == 1 && is_empty_action(&parsed.paras[0]) && parse(&format!("{src}\n\nzzz sentinel")).paras.len() == 1
}

fn visible(text: &str) -> String {
    regions::without(text, &regions::scan(text), &[RegionKind::Boneyard])
}

fn classify(text: &str, prev_pre_section: bool) -> Attach {
    let v = visible(text);
    let first = v.trim_start();
    let note_only = first.lines().filter(|l| !l.trim().is_empty()).all(|l| l.trim().starts_with("[[") && l.trim().ends_with("]]"));
    if first.is_empty() || first.starts_with("===") {
        Attach::Free
    } else if first.starts_with('#') {
        Attach::Pre
    } else if first.starts_with('=') {
        if prev_pre_section { Attach::Pre } else { Attach::Post }
    } else if note_only {
        if first.starts_with("[[color:") || first.starts_with("[[tags:") { Attach::Post } else { Attach::Pre }
    } else {
        Attach::Free
    }
}

/// Cut `body` into blocks and units, and check that they read like the whole file does.
pub(crate) fn build(body: &str, full: &Script) -> Index {
    let regs = regions::scan(body);
    let mut segs: Vec<Seg> = Vec::new();
    let mut ri = 0;
    for l in text::lines(body) {
        while ri < regs.len() && regs[ri].range.end <= l.start {
            ri += 1;
        }
        let inside = regs.get(ri).is_some_and(|r| r.range.start < l.start && l.start < r.range.end);
        let blank = !inside && body[l.clone()].trim().is_empty();
        match segs.last_mut() {
            Some(s) if s.blank == blank => s.range.end = l.end,
            _ => segs.push(Seg { range: l, blank, paras: 0, attach: Attach::Free }),
        }
    }

    let placeholder = is_placeholder(body, full);
    let full_len = if placeholder { 0 } else { full.paras.len() };
    let truncated_input = body.len() > MAX_INPUT;
    let cap_hit = full_len >= MAX_PARAS || truncated_input;
    let cause = if truncated_input { TruncationCause::InputLimit } else { TruncationCause::ParagraphLimit };

    let mut alignment = Ok(());
    let (mut cursor, mut prev_pre_section) = (0, false);
    let (mut units, mut pending): (Vec<UnitIdx>, Option<usize>) = (Vec::new(), None);
    let (mut tail, mut title_seg) = (None, None);
    for si in 0..segs.len() {
        if segs[si].blank {
            continue;
        }
        let block = &body[segs[si].range.clone()];
        let iso_src = if segs[si].range.start == 0 { block.to_string() } else { format!("\n{block}") };
        let iso = parse(&iso_src);
        let n = if is_placeholder(&iso_src, &iso) { 0 } else { iso.paras.len() };
        let take = n.min(full_len.saturating_sub(cursor));
        let mismatch = take != n || !(0..n).all(|k| core_eq(&full.paras[cursor + k], &iso.paras[k]));
        if cap_hit && (cursor >= full_len || (mismatch && cursor + n >= full_len)) {
            tail = Some(Tail { start: segs[si].range.start, cause });
            break;
        }
        if mismatch && alignment.is_ok() {
            alignment = Err(format!("block {si} reads differently alone than in the file"));
        }
        segs[si].paras = n;
        if n > 0 {
            let start = pending.take().unwrap_or(si);
            units.push(UnitIdx { segs: start..si + 1, paras: cursor..cursor + n });
            cursor += n;
            prev_pre_section = false;
            continue;
        }
        let is_title_page = segs[si].range.start == 0 && iso.title != TitlePage::default();
        if is_title_page {
            title_seg = Some(si);
        }
        let attach = if is_title_page { Attach::Free } else { classify(block, prev_pre_section) };
        segs[si].attach = attach;
        prev_pre_section = attach == Attach::Pre && visible(block).trim_start().starts_with(['#', '=']);
        match attach {
            Attach::Pre => {
                pending.get_or_insert(si);
            }
            Attach::Post => match units.last_mut() {
                Some(u) if pending.is_none() && (si == u.segs.end || si == u.segs.end + 1) => u.segs.end = si + 1,
                _ => segs[si].attach = Attach::Free,
            },
            Attach::Free => pending = None,
        }
    }
    if alignment.is_ok() && tail.is_none() && cursor != full_len {
        alignment = Err(format!("blocks read {cursor} paragraphs, the file reads {full_len}"));
    }
    Index { segs, units, regions: regs, alignment, tail, title_seg, board: regions::board_range(body) }
}
