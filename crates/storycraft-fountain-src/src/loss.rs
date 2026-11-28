//! What a full rewrite of a Fountain file would lose, computed from the source and the script.

use scriptcraft_doc::{Para, Script, Settings};
use scriptcraft_fountain::{parse, write};

use crate::equal::droppable;
use crate::index::{Index, TruncationCause};
use crate::regions::{self, RegionKind};
use crate::text;

/// Script data that has no form in a plain `.fountain` file (ADR-002 section 7.4). Counts are
/// numbers of items, not of paragraphs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeFields {
    /// Production tags (breakdown items).
    pub production_tags: usize,
    /// Alternate versions of a line; only the active text is written.
    pub alternates: usize,
    /// Revision marks.
    pub revision_marks: usize,
    /// Tracked changes still awaiting accept or reject.
    pub pending_changes: usize,
    /// Paragraphs that start a locked page.
    pub locked_pages: usize,
    /// Omitted scenes.
    pub omitted_scenes: usize,
    /// Bookmarks and beat links on empty paragraphs: a file holds no empty paragraph to anchor
    /// them to, so a write and a re-read lose them (issue #22).
    pub board_on_empty_paragraphs: usize,
    /// Script settings differ from the defaults of their profile (the spelling language and the
    /// theatre profile are counted apart).
    pub settings_customized: bool,
    /// The script sets its own spelling language, which a `.fountain` file cannot hold.
    pub spell_lang: bool,
    /// The script is a theatre document: its profile (A4, speech layout) has no form in a `.fountain` file.
    pub theatre: bool,
}

impl NativeFields {
    pub fn is_empty(&self) -> bool {
        *self == NativeFields::default()
    }
}

/// The native data `script` holds. A `.fountain` save never writes it silently: the caller must
/// offer FDX or the enriched project instead.
pub fn native_fields(script: &Script) -> NativeFields {
    let settings = Settings { spell_lang: String::new(), theatre: None, ..script.settings.clone() };
    let baseline = Settings { theatre: None, ..script.settings.theatre.map_or_else(Settings::default, Settings::for_theatre) };
    let mut n = NativeFields {
        settings_customized: settings != baseline,
        spell_lang: !script.settings.spell_lang.is_empty(),
        theatre: script.settings.theatre.is_some(),
        ..NativeFields::default()
    };
    for p in &script.paras {
        n.production_tags += p.tagged.len();
        n.alternates += p.alternates.len();
        n.revision_marks += p.revs.len();
        n.pending_changes += p.changes.len();
        n.locked_pages += usize::from(!p.page_lock.is_empty());
        n.omitted_scenes += usize::from(p.omitted);
        n.board_on_empty_paragraphs += usize::from(droppable(p) && (p.bookmark.is_some() || !p.beats.is_empty()));
    }
    n
}

/// A `/*` or `[[` that is never closed: the upstream parser ignores everything after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnclosedRegion {
    pub kind: RegionKind,
    /// 1-based line of the opening marker.
    pub line: usize,
    /// Bytes from the marker to the end of the text.
    pub ignored_bytes: usize,
}

/// The end of a file the upstream parser never reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TruncatedTail {
    pub cause: TruncationCause,
    /// 1-based line where the unread part starts.
    pub line: usize,
    pub bytes: usize,
}

/// What a full `write` of the document would remove or change in a way that loses information.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LossReport {
    /// Closed boneyards (the private board block is not counted: it is rewritten).
    pub boneyards: usize,
    pub unclosed_regions: Vec<UnclosedRegion>,
    /// Title page keys the model has no field for; their names are lost.
    pub unknown_title_keys: Vec<String>,
    /// Source lines folded into a neighbouring line (hard line breaks), estimated per block.
    pub joined_lines: usize,
    /// `===` page breaks.
    pub page_breaks: usize,
    /// Notes written inside a line of text: a rewrite moves them before their paragraph.
    pub inline_notes: usize,
    pub truncated_tail: Option<TruncatedTail>,
    pub native: NativeFields,
}

impl LossReport {
    pub fn is_empty(&self) -> bool {
        *self == LossReport::default()
    }
}

/// Lines of `s` that carry text once boneyards and notes are removed.
pub(crate) fn content_lines(s: &str) -> usize {
    let stripped = regions::without(s, &regions::scan(s), &[RegionKind::Boneyard, RegionKind::Note]);
    text::to_lf(&stripped).lines().filter(|l| !l.trim().is_empty()).count()
}

fn known_title_key(k: &str) -> bool {
    matches!(
        k.to_lowercase().as_str(),
        "title" | "credit" | "author" | "authors" | "source" | "draft date" | "date" | "contact" | "copyright" | "notes"
    )
}

/// `Key: value` as the upstream title page reads it.
fn title_key(line: &str) -> Option<&str> {
    let (k, _) = line.split_once(':')?;
    let k = k.trim();
    (!k.is_empty() && !line.starts_with([' ', '\t']) && k.len() <= 40 && k.chars().all(|c| c.is_alphanumeric() || c == ' ')).then_some(k)
}

/// `===` lines of `s`, given its regions.
pub(crate) fn page_breaks(s: &str, regs: &[regions::Region]) -> usize {
    let flat = regions::without(s, regs, &[RegionKind::Boneyard, RegionKind::Note]);
    text::to_lf(&flat).lines().filter(|l| l.trim().len() >= 3 && l.trim().bytes().all(|b| b == b'=')).count()
}

/// Hard line breaks of one block: its content lines minus those of its canonical rewrite.
pub(crate) fn joined_in_block(block: &str, first: bool) -> usize {
    let iso = if first { block.to_string() } else { format!("\n{block}") };
    content_lines(block).saturating_sub(content_lines(&write(&parse(&iso))))
}

pub(crate) fn is_inline_note(body: &str, r: &std::ops::Range<usize>) -> bool {
    let inner = body[r.start + 2..r.end.saturating_sub(2).max(r.start + 2)].trim().to_lowercase();
    if inner.starts_with("color:") || inner.starts_with("tags:") || inner == "shot" || inner == "general" {
        return false;
    }
    let ls = body[..r.start].rfind(['\n', '\r']).map_or(0, |i| i + 1);
    let le = body[r.end..].find(['\n', '\r']).map_or(body.len(), |i| r.end + i);
    !(body[ls..r.start].trim().is_empty() && body[r.end..le].trim().is_empty())
}

/// The losses of rewriting `body` with `write`, from the source alone.
pub(crate) fn source_losses(body: &str, index: &Index) -> LossReport {
    let mut r = LossReport::default();
    for reg in &index.regions {
        let is_board = index.board.as_ref().is_some_and(|b| b.start == reg.range.start);
        match (reg.terminated, reg.kind) {
            (false, kind) => r.unclosed_regions.push(UnclosedRegion {
                kind,
                line: text::line_of(body, reg.range.start),
                ignored_bytes: body.len() - reg.range.start,
            }),
            (true, RegionKind::Boneyard) if !is_board => r.boneyards += 1,
            (true, RegionKind::Note) if is_inline_note(body, &reg.range) => r.inline_notes += 1,
            _ => {}
        }
    }
    if let Some(si) = index.title_seg {
        for line in body[index.segs[si].range.clone()].lines() {
            if let Some(k) = title_key(line).filter(|k| !known_title_key(k))
                && !r.unknown_title_keys.iter().any(|u| u == k)
            {
                r.unknown_title_keys.push(k.to_string());
            }
        }
    }
    r.page_breaks = page_breaks(body, &index.regions);
    r.joined_lines = index.segs.iter().filter(|s| s.paras > 0).map(|s| joined_in_block(&body[s.range.clone()], s.range.start == 0)).sum();
    r.truncated_tail = index.tail.map(|t| TruncatedTail { cause: t.cause, line: text::line_of(body, t.start), bytes: body.len() - t.start });
    r
}

/// Notes of `p` that sit inside the text, not at its start.
pub(crate) fn moved_notes(p: &Para) -> usize {
    p.notes.iter().filter(|n| n.start > 0).count()
}
