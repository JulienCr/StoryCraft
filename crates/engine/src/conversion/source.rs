//! What the open `.fountain` file holds that no export of the script can carry.

use std::path::Path;

use storycraft_fountain_src::RegionKind;

use super::{ConversionReport, Item, Recoverable};
use crate::Session;

/// Where source-only content survives: the kept copy when the export overwrites the source file,
/// else the file itself while it exists on disk, else nowhere.
pub(super) fn recoverable(s: &Session, pristine: Option<&Path>) -> Recoverable {
    match pristine {
        Some(p) => Recoverable::PristineCopy(p.to_path_buf()),
        None if s.source.as_ref().is_some_and(|x| x.path.is_some()) => Recoverable::InSource,
        None => Recoverable::No,
    }
}

/// Add the losses of the Fountain source the script was read from (none without one).
pub(super) fn add(report: &mut ConversionReport, s: &Session, pristine: Option<&Path>) {
    let Some(src) = &s.source else { return };
    let l = src.doc.loss_report();
    let rec = || recoverable(s, pristine);
    report.add(Item::lost("boneyardsDropped", l.boneyards, ("boneyard", "boneyards"), "(comments between /* and */) not in the output", rec()));
    let regions = l.unclosed_regions.iter().map(|r| {
        let what = match r.kind {
            RegionKind::Boneyard => "comment /*",
            RegionKind::Note => "note [[",
        };
        format!("{what} on line {}", r.line)
    });
    report.add(
        Item::lost(
            "unclosedRegionsDropped",
            l.unclosed_regions.len(),
            ("unclosed region", "unclosed regions"),
            "(the text after is not read, so not in the output)",
            rec(),
        )
        .with_detail(regions),
    );
    report.add(
        Item::lost(
            "unknownTitleKeysDropped",
            l.unknown_title_keys.len(),
            ("unknown title page key", "unknown title page keys"),
            "not in the output",
            rec(),
        )
        .with_detail(l.unknown_title_keys.iter().cloned()),
    );
    report.add(Item::lost("pageBreaksDropped", l.page_breaks, ("page break", "page breaks"), "(===) not in the output", rec()));
    report.add(Item::approximated(
        "hardLineBreaksJoined",
        l.joined_lines,
        ("hard line break", "hard line breaks"),
        "folded into the neighbouring line",
        rec(),
    ));
    if let Some(t) = &l.truncated_tail {
        let item = Item::lost("truncatedTailDropped", 1, ("unread end of the file", "unread ends of the file"), "not in the output", rec());
        report.add(item.with_detail([format!("from line {}, {} bytes", t.line, t.bytes)]));
    }
}
