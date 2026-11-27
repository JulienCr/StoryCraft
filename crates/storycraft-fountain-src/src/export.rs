//! "Export Fountain": a full canonical write with a report of what it leaves out or changes
//! (ADR-002 section 8). The one command where the author consents to a total reformat.

use scriptcraft_doc::{BeatBoard, Script};
use scriptcraft_fountain::write;

use crate::equal::droppable;
use crate::loss::{NativeFields, moved_notes, native_fields};

/// Options of [`export_fountain_with`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportOptions {
    /// Write the private `ScriptCraft board` boneyard (beats, bookmarks, beat links). Turn it off
    /// for other tools.
    pub include_board: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions { include_board: true }
    }
}

/// What an export does not carry or changes. Project-level data (bible, identities, layers) is not
/// in a [`Script`]: the caller adds those lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportReport {
    /// Native fields that have no Fountain form and are not in the output.
    pub native: NativeFields,
    /// Beats, bookmarks and beat links are in the private board block.
    pub board_included: bool,
    pub beats: usize,
    pub bookmarks: usize,
    pub beat_links: usize,
    /// Empty paragraphs, which Fountain cannot hold.
    pub empty_paragraphs_dropped: usize,
    /// Notes anchored inside a text, written before their paragraph instead.
    pub notes_moved: usize,
}

/// Export with the default options.
pub fn export_fountain(script: &Script) -> (Vec<u8>, ExportReport) {
    export_fountain_with(script, ExportOptions::default())
}

/// A canonical UTF-8, LF, BOM-free Fountain text of `script` and the report of what it loses.
pub fn export_fountain_with(script: &Script, options: ExportOptions) -> (Vec<u8>, ExportReport) {
    let report = ExportReport {
        native: native_fields(script),
        board_included: options.include_board
            && (!script.board.is_empty() || script.paras.iter().any(|p| p.bookmark.is_some() || !p.beats.is_empty())),
        beats: script.board.beats.len(),
        bookmarks: script.paras.iter().filter(|p| p.bookmark.is_some()).count(),
        beat_links: script.paras.iter().map(|p| p.beats.len()).sum(),
        empty_paragraphs_dropped: script.paras.iter().filter(|p| droppable(p)).count(),
        notes_moved: script.paras.iter().map(moved_notes).sum(),
    };
    let text = if options.include_board {
        write(script)
    } else {
        let mut bare = script.clone();
        bare.board = BeatBoard::default();
        for p in &mut bare.paras {
            p.bookmark = None;
            p.beats.clear();
        }
        write(&bare)
    };
    (text.into_bytes(), report)
}
