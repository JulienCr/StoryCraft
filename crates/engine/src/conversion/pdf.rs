//! The report of a PDF export.

use storycraft_fountain_src::native_fields;

use super::fountain::text_notes;
use super::{ConversionReport, Item, Recoverable, layers, source};
use crate::Session;
use crate::cmd::theatre::{CastDescriptions, PdfJob, cast_roles};
use crate::io::Format;

/// What a PDF of `job` prints: its pages and paper, what it leaves out, the glyphs it cannot draw.
pub(crate) fn pdf(s: &Session, job: &PdfJob) -> ConversionReport {
    let mut out = ConversionReport::export(s, Format::Pdf);
    let sheets = scriptcraft_pdf::sheet_order(&job.layout, &job.pages, job.extras.cast.len());
    let theatre = s.script.settings.theatre;
    out.add(Item::info("pages", sheets.len(), ("page", "pages"), "printed").with_detail([job.layout.paper.name().to_string()]));
    let profile = theatre.map_or_else(|| "film".to_string(), |t| format!("theatre, speech layout {}", t.id()));
    out.add(Item::info("profile", 1, ("profile", "profiles"), "in use").with_detail([profile]));
    out.add(Item::info("castPages", job.extras.cast.len(), ("cast page", "cast pages"), "printed after the title page"));
    if !job.extras.cast.is_empty() {
        add_cast_descriptions(&mut out, s, job.descriptions);
    }
    let missing = scriptcraft_pdf::missing_glyphs(&job.layout, &job.pages, &job.extras);
    let occurrences = missing.iter().map(|(_, n)| n).sum();
    let samples = missing.iter().map(|(c, n)| format!("U+{:04X} x{n}", u32::from(*c)));
    out.add(
        Item::lost(
            "glyphsMissing",
            occurrences,
            ("character", "characters"),
            "drawn as a missing glyph (no embedded font has it)",
            Recoverable::InSource,
        )
        .with_detail(samples),
    );
    let native = native_fields(&s.script);
    out.add(Item::info("textNotesNotPrinted", text_notes(s), ("text note", "text notes"), "not printed"));
    out.add(Item::info("productionTagsNotPrinted", native.production_tags, ("production tag", "production tags"), "not printed"));
    out.add(Item::info("alternatesNotPrinted", native.alternates, ("alternate line", "alternate lines"), "not printed (only the active text is)"));
    source::add(&mut out, s, None);
    layers::add(&mut out, s);
    out
}

/// The bible descriptions the cast page prints, and those the chosen mode leaves out.
fn add_cast_descriptions(out: &mut ConversionReport, s: &Session, mode: CastDescriptions) {
    let (roles, from_bible) = cast_roles(s);
    if !from_bible {
        return;
    }
    let described = roles.iter().filter(|r| !r.entry.description.is_empty());
    let (printed, left_out): (Vec<_>, Vec<_>) = described.partition(|r| mode.prints(r.canon));
    out.add(Item::info("castDescriptionsFromBible", printed.len(), ("description", "descriptions"), "printed on the cast page"));
    let names = |roles: &[&crate::cmd::theatre::CastRole]| -> Vec<String> {
        roles.iter().map(|r| format!("{} ({})", r.entry.name, r.canon.unwrap_or_default())).collect()
    };
    let other: Vec<_> = printed.iter().copied().filter(|r| r.canon.is_some_and(|c| c != "canonical")).collect();
    out.add(
        Item::info("castDescriptionsNotCanonical", other.len(), ("description", "descriptions"), "printed although not canonical")
            .with_detail(names(&other)),
    );
    out.add(
        Item::info("castDescriptionsLeftOut", left_out.len(), ("description", "descriptions"), "left off the cast page: not canonical")
            .with_detail(names(&left_out)),
    );
}
