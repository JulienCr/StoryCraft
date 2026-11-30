//! A conversion report (`report` of an export, import or foreign-file save) as text in the
//! window's language. The engine names each line by a stable `kind`; the English sentences below
//! are the catalogue keys, and a kind this table does not know falls back to the engine's `text`.

use egui::RichText;
use serde_json::Value;

use crate::i18n::Language;
use crate::theme::Tokens;

/// `(kind, one, many)`: the sentence of an item with a count of one, and with any other count.
#[rustfmt::skip]
const KINDS: &[(&str, &str, &str)] = &[
    ("boneyardsDropped", "{n} comment between /* and */ is not in the file", "{n} comments between /* and */ are not in the file"),
    ("unclosedRegionsDropped", "{n} unclosed comment or note: the text after it is not in the file", "{n} unclosed comments or notes: the text after them is not in the file"),
    ("unknownTitleKeysDropped", "{n} title page key is not in the file", "{n} title page keys are not in the file"),
    ("pageBreaksDropped", "{n} page break (===) is not in the file", "{n} page breaks (===) are not in the file"),
    ("hardLineBreaksJoined", "{n} hard line break was folded into the neighbouring line", "{n} hard line breaks were folded into the neighbouring line"),
    ("truncatedTailDropped", "The unread end of the file is not in the output", "The unread end of the file is not in the output"),
    ("productionTagsDropped", "{n} production tag is not in the file", "{n} production tags are not in the file"),
    ("alternatesDropped", "{n} alternate line is not in the file (only the active text is written)", "{n} alternate lines are not in the file (only the active text is written)"),
    ("revisionMarksDropped", "{n} revision mark is not in the file", "{n} revision marks are not in the file"),
    ("pendingChangesDropped", "{n} pending tracked change is not in the file", "{n} pending tracked changes are not in the file"),
    ("lockedPagesDropped", "{n} locked page is not in the file", "{n} locked pages are not in the file"),
    ("omittedScenesDropped", "{n} omitted scene is not marked as omitted in the file", "{n} omitted scenes are not marked as omitted in the file"),
    ("boardOnEmptyParagraphsDropped", "{n} bookmark or beat link on an empty paragraph is not in the file", "{n} bookmarks or beat links on empty paragraphs are not in the file"),
    ("customSettingsDropped", "{n} custom script setting group is not in the file", "{n} custom script setting groups are not in the file"),
    ("spellLanguageDropped", "The spelling language is not in the file", "The spelling language is not in the file"),
    ("theatreProfileDropped", "The theatre profile (A4, speech layout) is not in the file: save as .fdx or create a project to keep it", "The theatre profile (A4, speech layout) is not in the file: save as .fdx or create a project to keep it"),
    ("boardComment", "{n} beat, bookmark or beat link is written in a private StoryCraft comment", "{n} beats, bookmarks and beat links are written in a private StoryCraft comment"),
    ("boardDropped", "{n} beat, bookmark or beat link is not in the file", "{n} beats, bookmarks and beat links are not in the file"),
    ("notesMoved", "{n} note was moved before its paragraph", "{n} notes were moved before their paragraph"),
    ("emptyParagraphsDropped", "{n} empty paragraph was dropped (Fountain cannot hold it)", "{n} empty paragraphs were dropped (Fountain cannot hold them)"),
    ("verseBlanksDropped", "{n} verse line loses its empty lines or indentation", "{n} verse lines lose their empty lines or indentation"),
    ("textNotesCarried", "{n} note in the text ([[ ]]) goes into the file", "{n} notes in the text ([[ ]]) go into the file"),
    ("textNotesDropped", "{n} note in the text ([[ ]]) is left out of the file at your request", "{n} notes in the text ([[ ]]) are left out of the file at your request"),
    ("textNotesNotPrinted", "{n} note in the text ([[ ]]) is not printed", "{n} notes in the text ([[ ]]) are not printed"),
    ("productionTagsExtension", "{n} production tag is stored in StoryCraft-only data that Final Draft ignores", "{n} production tags are stored in StoryCraft-only data that Final Draft ignores"),
    ("alternatesExtension", "{n} alternate line is stored in StoryCraft-only data that Final Draft ignores", "{n} alternate lines are stored in StoryCraft-only data that Final Draft ignores"),
    ("pendingChangesExtension", "{n} pending tracked change is stored in StoryCraft-only data that Final Draft ignores", "{n} pending tracked changes are stored in StoryCraft-only data that Final Draft ignores"),
    ("lockedPagesExtension", "{n} locked page is stored in StoryCraft-only data that Final Draft ignores", "{n} locked pages are stored in StoryCraft-only data that Final Draft ignores"),
    ("omittedScenesExtension", "{n} omitted scene is stored in StoryCraft-only data that Final Draft ignores", "{n} omitted scenes are stored in StoryCraft-only data that Final Draft ignores"),
    ("theatreProfileExtension", "The theatre profile is stored in StoryCraft-only data that Final Draft ignores", "The theatre profile is stored in StoryCraft-only data that Final Draft ignores"),
    ("beatLinksExtension", "{n} beat link is stored in StoryCraft-only data that Final Draft ignores", "{n} beat links are stored in StoryCraft-only data that Final Draft ignores"),
    ("revisionMarksExtension", "{n} revision mark is carried; Final Draft reads the mark but not the set name and date", "{n} revision marks are carried; Final Draft reads the marks but not the set names and dates"),
    ("verseBreaksUnconfirmed", "{n} speech with line breaks is written as one literal line feed; Final Draft's form is unconfirmed", "{n} speeches with line breaks are written as one literal line feed; Final Draft's form is unconfirmed"),
    ("pages", "{n} page printed", "{n} pages printed"),
    ("castPages", "{n} cast page printed after the title page", "{n} cast pages printed after the title page"),
    ("castDescriptionsFromBible", "{n} bible description printed on the cast page", "{n} bible descriptions printed on the cast page"),
    ("castDescriptionsNotCanonical", "{n} description printed although not canonical", "{n} descriptions printed although not canonical"),
    ("castDescriptionsLeftOut", "{n} description left off the cast page: not canonical", "{n} descriptions left off the cast page: not canonical"),
    ("glyphsMissing", "{n} character is drawn as a missing glyph (no embedded font has it)", "{n} characters are drawn as a missing glyph (no embedded font has them)"),
    ("productionTagsNotPrinted", "{n} production tag is not printed", "{n} production tags are not printed"),
    ("alternatesNotPrinted", "{n} alternate line is not printed (only the active text is)", "{n} alternate lines are not printed (only the active text is)"),
    ("productionTagsListed", "{n} production tag is listed in the breakdown", "{n} production tags are listed in the breakdown"),
    ("layerUnavailable", "{n} project layer could not be counted", "{n} project layers could not be counted"),
    ("fdxParagraphTypesMapped", "{n} paragraph of a Final Draft type StoryCraft has no element for is read as another element", "{n} paragraphs of a Final Draft type StoryCraft has no element for are read as another element"),
    ("fdxRunStylesIgnored", "{n} text run carries a style StoryCraft does not keep; the text is kept", "{n} text runs carry a style StoryCraft does not keep; the text is kept"),
    ("fdxTagsDropped", "{n} tagged text run lost its production tag; the text is kept", "{n} tagged text runs lost their production tag; the text is kept"),
    ("fdxRevisionMarksDropped", "{n} revision mark is not kept: the file defines no revision set", "{n} revision marks are not kept: the file defines no revision set"),
    ("fdxUnanchoredNotesDropped", "{n} script note on no paragraph is not kept", "{n} script notes on no paragraph are not kept"),
    ("fdxWatermarkDropped", "{n} watermark is not kept", "{n} watermarks are not kept"),
    ("fdxDeletedTextDropped", "{n} deleted-text mark is not kept", "{n} deleted-text marks are not kept"),
    ("fdxElementsIgnored", "{n} element of the file is not read, so not kept", "{n} elements of the file are not read, so not kept"),
    ("fdxSettingsIgnored", "{n} Final Draft settings block is not read", "{n} Final Draft settings blocks are not read"),
    ("fdxEntitiesDropped", "{n} reference to an entity is read as nothing: declared entities are never expanded", "{n} references to entities are read as nothing: declared entities are never expanded"),
    ("fdxTextTooLong", "{n} paragraph is longer than 64 KiB: the text past the limit is not kept", "{n} paragraphs are longer than 64 KiB: the text past the limit is not kept"),
    ("fdxNestingIgnored", "{n} element is nested deeper than StoryCraft follows and is not read", "{n} elements are nested deeper than StoryCraft follows and are not read"),
    ("fdxEncodingGuessed", "The file is not valid UTF-8: it was read as Latin-1, accented letters may be wrong", "The file is not valid UTF-8: it was read as Latin-1, accented letters may be wrong"),
    ("docxElementsFromStyles", "Elements were read from the paragraph styles", "Elements were read from the paragraph styles"),
    ("docxElementsFromIndents", "Elements were read from the indents", "Elements were read from the indents"),
    ("docxElementsFromText", "No styles or indents: elements were read from the text", "No styles or indents: elements were read from the text"),
    ("celtxScriptFile", "The screenplay was read from a file of the Celtx project", "The screenplay was read from a file of the Celtx project"),
    ("pdfTheatreLayout", "Read with a theatre layout: speakers told by their look", "Read with a theatre layout: speakers told by their look"),
    ("pdfLayoutGuess", "Not laid out like a screenplay: elements were read from context (cues, speeches, stage directions)", "Not laid out like a screenplay: elements were read from context (cues, speeches, stage directions)"),
    ("pdfNothingRecognised", "No script text was recognised", "No script text was recognised"),
    ("pdfSpeechesJoined", "{n} speech continued across a page break was joined", "{n} speeches continued across a page break were joined"),
    ("pdfCastPagesSkipped", "{n} cast page skipped: a list of roles is not script text", "{n} cast pages skipped: a list of roles is not script text"),
    ("pdfPageFurnitureDropped", "{n} line of page numbers, headers and (MORE)/(CONTINUED) marks left out", "{n} lines of page numbers, headers and (MORE)/(CONTINUED) marks left out"),
    ("pdfActionMargin", "Elements were told by their indent from the action margin", "Elements were told by their indent from the action margin"),
];

/// Kinds whose `detail` is an English sentence or a value the sentence already says.
const HIDDEN_DETAIL: &[&str] = &["pages", "profile", "theatreProfileDropped"];

/// The severities, most serious first, with the heading of each group.
pub(crate) const SEVERITIES: [(&str, &str); 4] = [
    ("lost", "Lost: not in the file"),
    ("approximated", "Changed (report)"),
    ("extension", "Kept, but ignored by other software"),
    ("info", "Good to know"),
];

/// The sentence of one report item, with its detail in parentheses.
pub(crate) fn item_text(lang: Language, item: &Value) -> String {
    let kind = item["kind"].as_str().unwrap_or_default();
    let n = usize::try_from(item["count"].as_u64().unwrap_or(0)).unwrap_or(usize::MAX);
    let text = match KINDS.iter().find(|(k, ..)| *k == kind) {
        Some((_, one, many)) => lang.count(n, one, many),
        None => item["text"].as_str().unwrap_or(kind).to_string(),
    };
    let details: Vec<String> = match HIDDEN_DETAIL.contains(&kind) {
        true => Vec::new(),
        false => item["detail"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|d| detail_text(lang, kind, d)).collect(),
    };
    let mut out = if details.is_empty() { text } else { format!("{text} ({})", details.join(", ")) };
    if item["recoverable"] == "no" {
        out.push_str(lang.text(" — not recoverable once the window closes"));
    }
    out
}

/// A detail sample in the window's language: the engine's English words become catalogue lookups.
fn detail_text(lang: Language, kind: &str, detail: &str) -> String {
    match kind {
        "fdxParagraphTypesMapped" => detail.replacen(" as ", " → ", 1),
        "unclosedRegionsDropped" => {
            for (key, what) in [("comment /* on line {line}", "comment /* on line "), ("note [[ on line {line}", "note [[ on line ")] {
                if let Some(line) = detail.strip_prefix(what) {
                    return lang.format(key, &[("line", line.to_string())]);
                }
            }
            detail.to_string()
        }
        "truncatedTailDropped" => match detail.strip_prefix("from line ").and_then(|r| r.split_once(", ")) {
            Some((line, bytes)) => {
                let bytes = bytes.trim_end_matches(" bytes");
                lang.format("from line {line}, {bytes} bytes", &[("line", line.to_string()), ("bytes", bytes.to_string())])
            }
            None => detail.to_string(),
        },
        "castDescriptionsNotCanonical" | "castDescriptionsLeftOut" => match detail.rsplit_once(" (") {
            Some((name, status)) => {
                let id = status.trim_end_matches(')');
                let label = match id {
                    "hypothesis" => "Hypothesis",
                    "toVerify" => "To verify",
                    "aiProposal" => "AI proposal",
                    "obsolete" => "Obsolete",
                    other => other,
                };
                format!("{name} ({})", lang.text(label))
            }
            None => detail.to_string(),
        },
        "pdfTheatreLayout" => match detail {
            "centered" => lang.text("Centred Name"),
            "inline" => lang.text("Inline Name"),
            "stacked" => lang.text("Bold Name on Its Own Line"),
            other => other,
        }
        .to_string(),
        _ => detail.to_string(),
    }
}

/// The items of `report` with this severity.
pub(crate) fn items<'a>(report: &'a Value, severity: &'a str) -> impl Iterator<Item = &'a Value> {
    report["items"].as_array().into_iter().flatten().filter(move |i| i["severity"] == severity && i["kind"] != "profile")
}

/// Whether the report has anything to show.
pub(crate) fn has_items(report: &Value) -> bool {
    report["items"].as_array().is_some_and(|a| !a.is_empty())
}

/// How many things the output lacks: the `lost` field of the report.
pub(crate) fn lost(report: &Value) -> usize {
    usize::try_from(report["lost"].as_u64().unwrap_or(0)).unwrap_or(usize::MAX)
}

/// One bullet per item, most serious group first, without headings (a pending dialog, a status line).
pub(crate) fn bullets(lang: Language, report: &Value) -> Vec<String> {
    SEVERITIES.iter().flat_map(|(id, _)| items(report, id)).map(|i| item_text(lang, i)).collect()
}

/// The layers a project keeps that no export carries: `Not included: bible 2, project notes 3 (2 private)...`.
/// Only counts, never the text of a note. `versions` has no count yet, so it is named when the report does not.
pub(crate) fn not_included(lang: Language, report: &Value, project: bool) -> Option<String> {
    let layers = report["notIncluded"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    for layer in layers {
        let count = layer["count"].as_u64().unwrap_or(0).to_string();
        let part = match layer["kind"].as_str().unwrap_or_default() {
            "bible" => lang.format("bible {n}", &[("n", count)]),
            "projectNotes" => {
                let private = layer["private"].as_u64().unwrap_or(0).to_string();
                lang.format("project notes {n} ({private} private)", &[("n", count), ("private", private)])
            }
            "sceneSheets" => lang.format("scene sheets {n}", &[("n", count)]),
            "versions" => lang.format("script versions {n}", &[("n", count)]),
            other => format!("{other} {count}"),
        };
        parts.push(part);
    }
    let has_versions = layers.iter().any(|l| l["kind"] == "versions");
    if project && !has_versions {
        parts.push(lang.text("script versions").to_string());
    }
    (!parts.is_empty()).then(|| lang.format("Not included: {list}", &[("list", parts.join(", "))]))
}

/// Draw the report grouped by severity, with the `Not included` line under it.
pub(crate) fn show(ui: &mut egui::Ui, lang: Language, t: &Tokens, report: &Value, project: bool) {
    for (id, heading) in SEVERITIES {
        let group: Vec<&Value> = items(report, id).collect();
        if group.is_empty() {
            continue;
        }
        let color = if id == "lost" || id == "approximated" { t.warn } else { t.text_soft };
        ui.label(RichText::new(lang.text(heading)).strong().color(color));
        for item in group {
            ui.label(format!("• {}", item_text(lang, item)));
        }
        ui.add_space(4.0);
    }
    if let Some(line) = not_included(lang, report, project) {
        ui.label(RichText::new(line).color(t.text_soft));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The kind ids the engine's report builders spell out (the scan of `tests_conversion.rs`).
    fn emitted_kinds() -> std::collections::BTreeSet<String> {
        let sources = [
            include_str!("../../engine/src/conversion/breakdown.rs"),
            include_str!("../../engine/src/conversion/fdx.rs"),
            include_str!("../../engine/src/conversion/import.rs"),
            include_str!("../../engine/src/io.rs"),
            include_str!("../../import/src/celtx.rs"),
            include_str!("../../import/src/docx.rs"),
            include_str!("../../import/src/pdf/mod.rs"),
            include_str!("../../engine/src/conversion/fountain.rs"),
            include_str!("../../engine/src/conversion/layers.rs"),
            include_str!("../../engine/src/conversion/pdf.rs"),
            include_str!("../../engine/src/conversion/source.rs"),
        ];
        let openers = ["Item::lost(", "Item::approximated(", "Item::extension(", "Item::info(", "dropped(", "ext(", "kind: ", "Note::new("];
        let mut kinds = std::collections::BTreeSet::new();
        for src in sources {
            for opener in openers {
                for (at, _) in src.match_indices(opener) {
                    let after = src[at + opener.len()..].trim_start();
                    if let Some(lit) = after.strip_prefix('"').and_then(|r| r.split('"').next()) {
                        kinds.insert(lit.to_string());
                    }
                }
            }
        }
        kinds
    }

    #[test]
    fn every_kind_the_engine_emits_has_a_sentence_in_all_three_languages() {
        let kinds = emitted_kinds();
        assert!(kinds.len() > 40, "the scan found only {kinds:?}");
        for kind in kinds.iter().filter(|k| !matches!(k.as_str(), "profile" | "bible" | "projectNotes" | "sceneSheets" | "versions")) {
            let item = json!({"kind": kind, "severity": "info", "count": 2, "text": "ENGINE FALLBACK"});
            let en = item_text(Language::English, &item);
            assert!(!en.contains("ENGINE FALLBACK"), "{kind} has no sentence in report_text.rs");
            for language in [Language::French, Language::Russian] {
                let said = item_text(language, &item);
                assert_ne!(said, en, "{kind} is not translated into {language:?}");
                assert_eq!(said.contains('2'), en.contains('2'), "{kind}: the count survives in {language:?}");
            }
        }
    }

    #[test]
    fn an_unknown_kind_falls_back_to_the_engine_sentence() {
        let item = json!({"kind": "somethingNew", "severity": "lost", "count": 1, "text": "1 new thing is gone"});
        assert_eq!(item_text(Language::French, &item), "1 new thing is gone");
    }

    #[test]
    fn the_not_included_line_gives_counts_and_never_text() {
        let report = json!({"notIncluded": [{"kind": "bible", "count": 2}, {"kind": "projectNotes", "count": 3, "private": 2, "unreadable": 0}]});
        assert_eq!(not_included(Language::English, &report, true).unwrap(), "Not included: bible 2, project notes 3 (2 private), script versions");
        assert_eq!(not_included(Language::English, &report, false).unwrap(), "Not included: bible 2, project notes 3 (2 private)");
        assert!(not_included(Language::English, &json!({"notIncluded": []}), false).is_none());
    }
}
