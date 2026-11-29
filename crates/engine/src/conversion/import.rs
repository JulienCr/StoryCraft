//! The report of reading a file: what a Final Draft, Word, Celtx or PDF file held that the script
//! does not (DATA-034). The same model as an export's, with `direction: import`.

use std::collections::BTreeMap;

use scriptcraft_fdx::Report;
use scriptcraft_import::{Level, Note};

use super::{ConversionReport, Direction, Item, Recoverable, Severity};
use crate::io::Format;

/// What the read of `from` left behind, as a report to `script`.
fn base(from: Format) -> ConversionReport {
    ConversionReport { direction: Direction::Import, from: Some(from), to: "script", items: Vec::new(), not_included: Vec::new() }
}

/// `name x2` for each entry of a census, in name order.
fn census(map: &BTreeMap<String, usize>) -> Vec<String> {
    map.iter().map(|(name, n)| format!("{name} x{n}")).collect()
}

/// The report of a Final Draft file read with [`scriptcraft_fdx::parse_noted`].
pub(crate) fn fdx(r: &Report) -> ConversionReport {
    let mut out = base(Format::Fdx);
    let there = || Recoverable::InSource;
    let foreign: Vec<_> = r.paragraph_types.iter().filter(|t| !t.native).collect();
    let mapped = foreign.iter().map(|t| format!("{} as {} ({})", t.ty, t.element.name(), t.count));
    out.add(
        Item::approximated(
            "fdxParagraphTypesMapped",
            foreign.iter().map(|t| t.count).sum(),
            ("paragraph", "paragraphs"),
            "of a Final Draft type ScriptCraft has no element for, read as another element",
            there(),
        )
        .with_detail(mapped),
    );
    out.add(
        Item::approximated(
            "fdxRunStylesIgnored",
            r.ignored_styles.values().sum(),
            ("text run", "text runs"),
            "carry a style ScriptCraft does not keep (strike-through, small capitals...); the text is kept",
            there(),
        )
        .with_detail(census(&r.ignored_styles)),
    );
    out.add(Item::lost(
        "fdxTagsDropped",
        r.tagged_runs,
        ("tagged text run", "tagged text runs"),
        "lost the production tag; the text is kept",
        there(),
    ));
    out.add(Item::lost(
        "fdxRevisionMarksDropped",
        r.revision_marks_dropped,
        ("revision mark", "revision marks"),
        "not kept: the file defines no revision set",
        there(),
    ));
    out.add(
        Item::lost(
            "fdxUnanchoredNotesDropped",
            r.unanchored_total,
            ("script note on no paragraph", "script notes on no paragraph"),
            "not kept: a ScriptCraft note sits on a place in the text",
            there(),
        )
        .with_detail(r.unanchored_notes.iter().cloned()),
    );
    let other: BTreeMap<String, usize> =
        r.skipped.iter().filter(|(name, _)| !matches!(name.as_str(), "Watermark" | "DeletedTextLocation")).map(|(k, v)| (k.clone(), *v)).collect();
    out.add(Item::lost("fdxWatermarkDropped", r.skipped_count("Watermark"), ("watermark", "watermarks"), "not kept", there()));
    out.add(Item::lost(
        "fdxDeletedTextDropped",
        r.skipped_count("DeletedTextLocation"),
        ("deleted-text mark", "deleted-text marks"),
        "not kept",
        there(),
    ));
    out.add(
        Item::lost(
            "fdxElementsIgnored",
            other.values().sum(),
            ("element", "elements"),
            "of the file that ScriptCraft does not read, not kept",
            there(),
        )
        .with_detail(census(&other)),
    );
    out.add(
        Item::info("fdxSettingsIgnored", r.settings.values().sum(), ("Final Draft settings block", "Final Draft settings blocks"), "not read")
            .with_detail(census(&r.settings)),
    );
    out.add(Item::lost(
        "fdxEntitiesDropped",
        r.entities_dropped,
        ("reference to an entity", "references to entities"),
        "in the text read as nothing: ScriptCraft never expands declared entities",
        there(),
    ));
    out.add(Item::lost(
        "fdxTextTooLong",
        r.text_too_long,
        ("paragraph", "paragraphs"),
        "longer than 64 KiB: the text past the limit is not kept",
        there(),
    ));
    out.add(Item::lost("fdxNestingIgnored", r.too_deep, ("element", "elements"), "nested deeper than ScriptCraft follows, not read", there()));
    out
}

/// The report of a Word, Celtx or PDF file, from the importer's typed notes.
pub(crate) fn notes(from: Format, notes: &[Note]) -> ConversionReport {
    let mut out = base(from);
    for n in notes {
        let severity = match n.level {
            Level::Lost => Severity::Lost,
            Level::Approximated => Severity::Approximated,
            Level::Info => Severity::Info,
        };
        let recoverable = (severity != Severity::Info).then_some(Recoverable::InSource);
        let item = Item { kind: n.kind, severity, count: n.count, text: n.text.clone(), detail: Vec::new(), recoverable };
        out.add(item.with_detail(n.detail.iter().cloned()));
    }
    out
}
