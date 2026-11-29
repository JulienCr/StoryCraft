//! The report of a full canonical Fountain export (`file.exportFountain`, `document.export`).

use std::path::Path;

use storycraft_fountain_src::ExportReport;

use super::{ConversionReport, Item, Recoverable, layers, source};
use crate::Session;
use crate::io::Format;

/// What `report` (the writer's own count) and the open source say a Fountain export leaves out.
/// `pristine` is the copy kept when the export overwrites the source file.
pub(crate) fn fountain(s: &Session, report: &ExportReport, pristine: Option<&Path>) -> ConversionReport {
    let mut out = ConversionReport::export(s, Format::Fountain);
    let n = &report.native;
    let dropped = |kind, count, names, tail: &str| Item::lost(kind, count, names, tail, Recoverable::InSource);
    out.add(dropped("productionTagsDropped", n.production_tags, ("production tag", "production tags"), "not in the output"));
    out.add(dropped("alternatesDropped", n.alternates, ("alternate line", "alternate lines"), "not in the output (only the active text is written)"));
    out.add(dropped("revisionMarksDropped", n.revision_marks, ("revision mark", "revision marks"), "not in the output"));
    out.add(dropped("pendingChangesDropped", n.pending_changes, ("pending tracked change", "pending tracked changes"), "not in the output"));
    out.add(dropped("lockedPagesDropped", n.locked_pages, ("locked page", "locked pages"), "not in the output"));
    out.add(dropped("omittedScenesDropped", n.omitted_scenes, ("omitted scene", "omitted scenes"), "not marked omitted in the output"));
    out.add(dropped(
        "boardOnEmptyParagraphsDropped",
        n.board_on_empty_paragraphs,
        ("bookmark or beat link on an empty paragraph", "bookmarks or beat links on empty paragraphs"),
        "not in the output",
    ));
    out.add(dropped(
        "customSettingsDropped",
        usize::from(n.settings_customized),
        ("custom script setting group", "custom script setting groups"),
        "not in the output",
    ));
    out.add(dropped("spellLanguageDropped", usize::from(n.spell_lang), ("spelling language", "spelling languages"), "not in the output"));
    out.add(
        dropped("theatreProfileDropped", usize::from(n.theatre), ("theatre profile", "theatre profiles"), "(A4, speech layout) not in the output")
            .with_detail(["save as .fdx or create a project to keep it".to_string()]),
    );
    let board = report.beats + report.bookmarks + report.beat_links;
    if report.board_included {
        let item = Item::extension(
            "boardComment",
            board,
            ("beat, bookmark or beat link", "beats, bookmarks and beat links"),
            "written in a private ScriptCraft comment",
        );
        out.add(item);
    } else {
        out.add(dropped("boardDropped", board, ("beat, bookmark or beat link", "beats, bookmarks and beat links"), "not in the output"));
    }
    let moved = Recoverable::InSource;
    out.add(Item::approximated("notesMoved", report.notes_moved, ("note", "notes"), "moved before their paragraph", moved.clone()));
    out.add(Item::approximated(
        "emptyParagraphsDropped",
        report.empty_paragraphs_dropped,
        ("empty paragraph", "empty paragraphs"),
        "dropped (Fountain cannot hold them)",
        moved,
    ));
    let verse = storycraft_fountain_src::verse_blanks_dropped(&s.script);
    out.add(Item::approximated("verseBlanksDropped", verse, ("verse line", "verse lines"), "lose empty lines or indentation", Recoverable::InSource));
    out.add(Item::info("textNotesCarried", text_notes(s), ("text note", "text notes"), "written as [[ ]]"));
    source::add(&mut out, s, pristine);
    layers::add(&mut out, s);
    out
}

/// The `[[ ]]` notes of the script (not the project notes, which no export carries).
pub(super) fn text_notes(s: &Session) -> usize {
    s.script.paras.iter().map(|p| p.notes.len()).sum()
}
