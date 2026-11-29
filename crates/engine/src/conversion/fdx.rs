//! The report of a Final Draft (`.fdx`) export.

use scriptcraft_doc::Element;
use storycraft_fountain_src::native_fields;

use super::{ConversionReport, Item, Recoverable, layers, source};
use crate::Session;
use crate::io::Format;

const TAIL: &str = "carried in ScriptCraft-only elements that Final Draft ignores";

/// What an FDX export of the open script carries, approximates or leaves out. `text_notes` is
/// whether the `[[ ]]` notes go into the file as script notes.
pub(crate) fn fdx(s: &Session, text_notes: bool) -> ConversionReport {
    let mut out = ConversionReport::export(s, Format::Fdx);
    let n = native_fields(&s.script);
    let ext = |kind, count, names| Item::extension(kind, count, names, TAIL);
    out.add(ext("productionTagsExtension", n.production_tags, ("production tag", "production tags")));
    out.add(ext("alternatesExtension", n.alternates, ("alternate line", "alternate lines")));
    out.add(ext("pendingChangesExtension", n.pending_changes, ("pending tracked change", "pending tracked changes")));
    out.add(ext("lockedPagesExtension", n.locked_pages, ("locked page", "locked pages")));
    out.add(ext("omittedScenesExtension", n.omitted_scenes, ("omitted scene", "omitted scenes")));
    out.add(ext("theatreProfileExtension", usize::from(n.theatre), ("theatre profile", "theatre profiles")));
    out.add(ext("beatLinksExtension", s.script.paras.iter().map(|p| p.beats.len()).sum(), ("beat link", "beat links")));
    out.add(Item::extension(
        "revisionMarksExtension",
        n.revision_marks,
        ("revision mark", "revision marks"),
        "carried; Final Draft reads the marks but not the set names and dates",
    ));
    let notes = ("text note", "text notes");
    if text_notes {
        out.add(Item::info("textNotesCarried", super::fountain::text_notes(s), notes, "carried as script notes"));
    } else {
        let tail = "left out at the author's request";
        out.add(Item::lost("textNotesDropped", super::fountain::text_notes(s), notes, tail, Recoverable::InSource));
    }
    let verse = s.script.paras.iter().filter(|p| p.element == Element::Dialogue && p.text.contains('\n')).count();
    out.add(Item::info(
        "verseBreaksUnconfirmed",
        verse,
        ("speech with line breaks", "speeches with line breaks"),
        "written as one literal line feed; Final Draft's form is unconfirmed",
    ));
    source::add(&mut out, s, None);
    layers::add(&mut out, s);
    out
}
