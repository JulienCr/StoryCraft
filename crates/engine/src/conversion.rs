//! One typed report of what a conversion loses, approximates or carries, and of what stays in the
//! project (DATA-034, ARCH-030). Every export builds one; the wire shape follows the save report:
//! stable camelCase `kind` ids, a severity and a count, with the English `text` for agents.

mod breakdown;
mod fdx;
mod fountain;
mod import;
mod layers;
mod pdf;
mod source;

use std::path::PathBuf;

use serde_json::{Value, json};

pub(crate) use breakdown::breakdown;
pub(crate) use fdx::fdx;
pub(crate) use fountain::fountain;
pub(crate) use import::{fdx as fdx_import, notes as import_notes};
pub(crate) use pdf::pdf;

use crate::Session;
use crate::fountain_file::plural;
use crate::io::Format;

/// Most `detail` entries an item carries.
pub const MAX_DETAIL: usize = 5;

/// Which way the conversion goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Import,
    Export,
}

/// How much of the content the output keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The content is absent from the output.
    Lost,
    /// The content is there in another form (a note moved, a line joined).
    Approximated,
    /// ScriptCraft-only data carried where the target format ignores it.
    Extension,
    /// By design: the paper, the pages, what a print leaves out.
    Info,
}

impl Severity {
    pub fn id(self) -> &'static str {
        match self {
            Severity::Lost => "lost",
            Severity::Approximated => "approximated",
            Severity::Extension => "extension",
            Severity::Info => "info",
        }
    }
}

/// Where content that did not make it into the output can still be found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Recoverable {
    /// In the document, project or file the export came from.
    InSource,
    /// In the copy kept before the export overwrote the source file.
    PristineCopy(PathBuf),
    /// Nowhere once the session ends.
    No,
}

/// One line of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Stable id, camelCase: `boneyardsDropped`, `productionTagsExtension`.
    pub kind: &'static str,
    pub severity: Severity,
    pub count: usize,
    /// An English sentence naming the count; windows translate by `kind`.
    pub text: String,
    /// Up to [`MAX_DETAIL`] short samples (names, line numbers, code points).
    pub detail: Vec<String>,
    /// Set on `Lost` and `Approximated` items.
    pub recoverable: Option<Recoverable>,
}

impl Item {
    fn new(kind: &'static str, severity: Severity, count: usize, one: &str, many: &str, tail: &str) -> Item {
        Item { kind, severity, count, text: format!("{} {tail}", plural(count, one, many)), detail: Vec::new(), recoverable: None }
    }

    /// Content absent from the output.
    pub fn lost(kind: &'static str, count: usize, (one, many): (&str, &str), tail: &str, recoverable: Recoverable) -> Item {
        Item { recoverable: Some(recoverable), ..Item::new(kind, Severity::Lost, count, one, many, tail) }
    }

    /// Content present in another form.
    pub fn approximated(kind: &'static str, count: usize, (one, many): (&str, &str), tail: &str, recoverable: Recoverable) -> Item {
        Item { recoverable: Some(recoverable), ..Item::new(kind, Severity::Approximated, count, one, many, tail) }
    }

    /// ScriptCraft-only data carried in the file.
    pub fn extension(kind: &'static str, count: usize, (one, many): (&str, &str), tail: &str) -> Item {
        Item::new(kind, Severity::Extension, count, one, many, tail)
    }

    /// A fact about the output.
    pub fn info(kind: &'static str, count: usize, (one, many): (&str, &str), tail: &str) -> Item {
        Item::new(kind, Severity::Info, count, one, many, tail)
    }

    /// The samples of `detail`, cut to [`MAX_DETAIL`] entries of at most 60 characters.
    pub fn with_detail<I: IntoIterator<Item = String>>(mut self, detail: I) -> Item {
        self.detail = detail.into_iter().take(MAX_DETAIL).map(|d| d.chars().take(60).collect()).collect();
        self
    }

    fn json(&self) -> Value {
        let mut v = json!({"kind": self.kind, "severity": self.severity.id(), "count": self.count, "text": self.text});
        if !self.detail.is_empty() {
            v["detail"] = json!(self.detail);
        }
        match &self.recoverable {
            Some(Recoverable::InSource) => v["recoverable"] = json!("inSource"),
            Some(Recoverable::PristineCopy(p)) => {
                v["recoverable"] = json!("pristineCopy");
                v["pristine"] = json!(p.display().to_string());
            }
            Some(Recoverable::No) => v["recoverable"] = json!("no"),
            None => {}
        }
        v
    }
}

/// A layer of the project that no export carries (DATA-014): the author sees it stays home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// `bible`, `projectNotes` or `sceneSheets`.
    pub kind: &'static str,
    pub count: usize,
    /// Notes the author keeps private; their text never leaves in any export.
    pub private: Option<usize>,
    /// Rows a newer version wrote that this one cannot read (counted as private).
    pub unreadable: Option<usize>,
}

impl Layer {
    fn json(&self) -> Value {
        let mut v = json!({"kind": self.kind, "count": self.count});
        if let Some(n) = self.private {
            v["private"] = json!(n);
        }
        if let Some(n) = self.unreadable {
            v["unreadable"] = json!(n);
        }
        v
    }
}

/// What one conversion loses, approximates or carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversionReport {
    pub direction: Direction,
    /// The format the open document was read from (`None` for a new or loaded-from-data script).
    pub from: Option<Format>,
    /// The extension of the output format: `fountain`, `fdx`, `pdf` or `csv` (the breakdown).
    pub to: &'static str,
    pub items: Vec<Item>,
    /// The project layers this export leaves out; empty without a project.
    pub not_included: Vec<Layer>,
}

impl ConversionReport {
    pub(crate) fn export(s: &Session, to: Format) -> ConversionReport {
        ConversionReport::export_as(s, to.ext())
    }

    /// An export to `to`, named by extension, for outputs that are not a script format.
    pub(crate) fn export_as(s: &Session, to: &'static str) -> ConversionReport {
        let from = if s.source.is_some() { Some(Format::Fountain) } else { s.path.as_deref().and_then(Format::of) };
        ConversionReport { direction: Direction::Export, from, to, items: Vec::new(), not_included: Vec::new() }
    }

    /// Add an item unless its count is zero.
    pub(crate) fn add(&mut self, item: Item) {
        if item.count > 0 {
            self.items.push(item);
        }
    }

    /// Whether writing the script back over the file it was read from would lose or change
    /// something the file holds: an item that is `Lost` or `Approximated`.
    pub fn loses_on_save(&self) -> bool {
        self.items.iter().any(|i| matches!(i.severity, Severity::Lost | Severity::Approximated))
    }

    /// How many things the file held that the script does not: the sum of the counts of the
    /// `Lost` and `Approximated` items.
    pub fn differences(&self) -> usize {
        self.items.iter().filter(|i| matches!(i.severity, Severity::Lost | Severity::Approximated)).map(|i| i.count).sum()
    }

    /// The sentence of each item, `Lost` first, then `Approximated`, `Extension` and `Info`.
    pub fn loss_texts(&self) -> Vec<String> {
        [Severity::Lost, Severity::Approximated, Severity::Extension, Severity::Info]
            .into_iter()
            .flat_map(|sev| self.of(sev))
            .map(|i| i.text.clone())
            .collect()
    }

    /// The items in a few words, for a message: the first four, `; ` apart, and how many more.
    pub fn loss_summary(&self) -> String {
        let mut parts = self.loss_texts();
        let more = parts.len().saturating_sub(4);
        parts.truncate(4);
        let tail = if more > 0 { format!("; and {more} more") } else { String::new() };
        format!("{}{tail}", parts.join("; "))
    }

    /// The items of one severity.
    pub fn of(&self, severity: Severity) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.severity == severity)
    }

    /// The item with this `kind`, if the export has it.
    pub fn item(&self, kind: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.kind == kind)
    }

    /// How many things the output lacks: the sum of the counts of the `Lost` items.
    pub fn lost(&self) -> usize {
        self.of(Severity::Lost).map(|i| i.count).sum()
    }

    /// The report as JSON: `{direction, from, to, lost, items, notIncluded}`.
    pub fn json(&self) -> Value {
        json!({
            "direction": match self.direction { Direction::Import => "import", Direction::Export => "export" },
            "from": self.from.map(Format::ext), "to": self.to, "lost": self.lost(),
            "items": self.items.iter().map(Item::json).collect::<Vec<_>>(),
            "notIncluded": self.not_included.iter().map(Layer::json).collect::<Vec<_>>(),
        })
    }

    /// One line per item and per layer, for a terminal.
    pub fn text_lines(&self) -> Vec<String> {
        let mut out: Vec<String> = [Severity::Lost, Severity::Approximated, Severity::Extension, Severity::Info]
            .into_iter()
            .flat_map(|sev| self.of(sev))
            .map(|i| {
                let detail = if i.detail.is_empty() { String::new() } else { format!(" ({})", i.detail.join(", ")) };
                format!("{}: {}{detail}", i.severity.id(), i.text)
            })
            .collect();
        for l in &self.not_included {
            let private = l.private.map(|n| format!(", {n} private")).unwrap_or_default();
            out.push(format!("not included: {} {}{private}", l.count, l.kind));
        }
        out
    }
}

/// The legacy `report` object of an export with the conversion report's keys added.
pub(crate) fn merged(legacy: Value, report: &ConversionReport) -> Value {
    let mut out = legacy;
    if let (Some(o), Value::Object(extra)) = (out.as_object_mut(), report.json()) {
        o.extend(extra);
    }
    out
}
