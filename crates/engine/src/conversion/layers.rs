//! The inventory of what a project keeps that no export carries (DATA-014, ADR-002 section 8).

use super::ConversionReport;
use crate::Session;

/// List the project layers the export leaves out. Nothing without a project; the counts are
/// numbers only: no text of a note, a bible entry or a scene sheet is read into the report.
pub(super) fn add(report: &mut ConversionReport, s: &Session) {
    #[cfg(not(target_arch = "wasm32"))]
    project(report, s);
    #[cfg(target_arch = "wasm32")]
    let _ = (report, s);
}

#[cfg(not(target_arch = "wasm32"))]
fn project(report: &mut ConversionReport, s: &Session) {
    use super::{Item, Layer};

    let unavailable = |kind: &str, why: &str| {
        Item::info("layerUnavailable", 1, ("project layer", "project layers"), "could not be counted").with_detail([format!("{kind}: {why}")])
    };
    match s.bible() {
        Some(Ok(b)) => {
            let count = b.characters().count() + b.locations().count() + b.relations().count() + b.facts().count();
            push(report, Layer { kind: "bible", count, private: None, unreadable: None });
        }
        Some(Err(e)) => report.add(unavailable("bible", &e)),
        None => {}
    }
    match s.annotation_counts() {
        Some(Ok(c)) => push(report, Layer { kind: "projectNotes", count: c.total, private: Some(c.private), unreadable: Some(c.unreadable) }),
        Some(Err(e)) => report.add(unavailable("projectNotes", &e)),
        None => {}
    }
    match s.side_rows(crate::project_file::T_SCENE_SHEET) {
        Some(Ok(rows)) => push(report, Layer { kind: "sceneSheets", count: rows.len(), private: None, unreadable: None }),
        Some(Err(e)) => report.add(unavailable("sceneSheets", &e)),
        None => {}
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn push(report: &mut ConversionReport, layer: super::Layer) {
    if layer.count > 0 {
        report.not_included.push(layer);
    }
}
