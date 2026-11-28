//! What a save relocated: the status line says how many comments or notes changed place.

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

/// After a successful save that moved comments or notes, put the count first in the status line.
/// It leads because the status bar truncates the end, and the rest is already in the user's language.
pub(crate) fn announce(app: &mut ScriptApp, id: &str, result: &Value) {
    if !matches!(id, "file.save" | "file.saveAs" | "project.save") {
        return;
    }
    let moved = moved_count(result);
    if moved == 0 {
        return;
    }
    let lang = app.prefs.appearance.language;
    let report = lang.format("Comments or notes moved in the file: {n}", &[("n", moved.to_string())]);
    let sep = if lang == Language::French { "\u{202f}; " } else { "; " };
    let text = match app.status.take() {
        Some((saved, _)) => format!("{report}{sep}{}", lang.status(&saved)),
        None => report,
    };
    app.set_status(text);
}
