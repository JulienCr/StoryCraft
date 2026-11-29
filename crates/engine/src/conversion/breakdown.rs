//! The report of a breakdown CSV export (`file.exportBreakdown`, `document.export` csv).

use storycraft_fountain_src::native_fields;

use super::{ConversionReport, Item, layers};
use crate::Session;

/// A breakdown lists the production tags and nothing else of the script.
pub(crate) fn breakdown(s: &Session) -> ConversionReport {
    let mut out = ConversionReport::export_as(s, "csv");
    let tags = native_fields(&s.script).production_tags;
    out.add(Item::info("productionTagsListed", tags, ("production tag", "production tags"), "listed in the breakdown"));
    layers::add(&mut out, s);
    out
}
