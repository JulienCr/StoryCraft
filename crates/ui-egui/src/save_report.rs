//! What a save relocated or an export left out: the status line says how many, first.

use serde_json::Value;

use crate::ScriptApp;
use crate::i18n::Language;

/// Comments and notes a save moved, from the `normalizations` of its result.
pub fn moved_count(result: &Value) -> usize {
    let moved: u64 = result["normalizations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| matches!(n["kind"].as_str(), Some("boneyardsHoisted" | "inlineNotesMoved")))
        .filter_map(|n| n["count"].as_u64())
        .sum();
    usize::try_from(moved).unwrap_or(usize::MAX)
}

/// After a successful save or export, put what it cost first in the status line: the comments or
/// notes a save moved, the items an export left out. It leads because the status bar truncates the
/// end, and the rest is already in the user's language.
pub(crate) fn announce(app: &mut ScriptApp, id: &str, result: &Value) {
    let lang = app.prefs.appearance.language;
    let report = match id {
        "file.save" | "file.saveAs" | "project.save" => match moved_count(result) {
            0 => return,
            n => lang.format("Comments or notes moved in the file: {n}", &[("n", n.to_string())]),
        },
        "file.exportPdf" | "file.exportFdx" | "file.exportFountain" if result["dryRun"] != true => {
            match crate::report_text::lost(&result["report"]) {
                0 => return,
                n => lang.format("Left out of the export: {n}", &[("n", n.to_string())]),
            }
        }
        _ => return,
    };
    let sep = if lang == Language::French { "\u{202f}; " } else { "; " };
    let text = match app.status.take() {
        Some((saved, _)) => format!("{report}{sep}{}", lang.status(&saved)),
        None => report,
    };
    app.set_status(text);
}
