//! What reading an FDX leaves behind: the paragraph types it had to map, the run styles and
//! elements it does not keep, and the notes that hang on no paragraph. [`crate::parse_noted`]
//! fills it at the places where the parser decides; [`crate::parse`] drops it.

use std::collections::BTreeMap;

use scriptcraft_doc::Element;

/// Distinct names kept per census (a hostile file can invent any number of them).
const MAX_NAMES: usize = 256;
/// Longest name or excerpt kept, in characters.
const MAX_TEXT: usize = 80;
/// Unanchored notes kept with their text.
const MAX_NOTES: usize = 50;
/// Where names past [`MAX_NAMES`] are counted.
pub const OTHER: &str = "(other)";

/// Elements the parser reads, in any context (the match arms of `parse_noted` and the ancestors
/// it looks for). A name outside this list and [`SETTINGS`] is reported as skipped.
const READ: &[&str] = &[
    "FinalDraft",
    "Content",
    "Paragraph",
    "Text",
    "DualDialogue",
    "SceneProperties",
    "Summary",
    "ScriptNote",
    "UnanchoredScriptNotes",
    "ScriptCraftTag",
    "ScriptCraftAlternate",
    "ScriptCraftChange",
    "ScriptCraftTrackChanges",
    "ScriptCraftFormat",
    "ScriptCraftProduction",
    "ScriptCraftVoices",
    "ElementSettings",
    "FontSpec",
    "ParagraphSpec",
    "Behavior",
    "ListItems",
    "ListItem",
    "DisplayBoards",
    "DisplayBoard",
    "Item",
    "PageLayout",
    "PageSize",
    "HeaderAndFooter",
    "Header",
    "Footer",
    "Tabstops",
    "Tabstop",
    "DynamicLabel",
    "TitlePage",
    "MoresAndContinueds",
    "DialogueBreaks",
    "SceneBreaks",
    "SceneNumberOptions",
    "Revisions",
    "Revision",
    "Cast",
    "Narrator",
    "Member",
    "Actors",
    "Actor",
    "Voice",
];

/// Final Draft's own settings blocks: no script text, and nothing inside them is carried over.
const SETTINGS: &[&str] = &["SmartType", "Macros", "SplitState", "TagData"];

/// Containers Final Draft writes empty in most files: their own presence loses nothing, what
/// they hold is judged element by element.
const CONTAINERS: &[&str] = &["DeletedText", "AltCollection", "Writers", "WriterMarkup", "LockedPages"];

/// How many body paragraphs carry one Final Draft paragraph type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeCount {
    /// The `Type` attribute as written (empty when the paragraph has none).
    pub ty: String,
    /// The element ScriptCraft read it as.
    pub element: Element,
    /// Whether ScriptCraft has an element of that name; `false` for `Cast List`, `New Act`, `Lyrics`.
    pub native: bool,
    pub count: usize,
}

/// What a read of an FDX did not keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Body paragraphs by Final Draft type, in order of first appearance.
    pub paragraph_types: Vec<TypeCount>,
    /// Style tokens of body and title runs that ScriptCraft does not keep, with their run counts.
    pub ignored_styles: BTreeMap<String, usize>,
    /// Text runs tagged for production (`TagNumber`): the tag is dropped, the text kept.
    pub tagged_runs: usize,
    /// Revision marks on runs of a file that defines no revision set: the marks are dropped.
    pub revision_marks_dropped: usize,
    /// How many script notes hang on no paragraph (their text is not kept).
    pub unanchored_total: usize,
    /// The text of the first of them, cut to [`MAX_TEXT`] characters.
    pub unanchored_notes: Vec<String>,
    /// Paragraphs (or runs of an alternate) whose text passed the size limit and was cut.
    pub text_too_long: usize,
    /// Elements nested deeper than the parser follows (they are ignored).
    pub too_deep: usize,
    /// References in text to entities other than the five of XML and character references
    /// (never expanded, so a declared entity cannot grow the text): they read as nothing.
    pub entities_dropped: usize,
    /// Every element name met, with how many times.
    pub elements: BTreeMap<String, usize>,
    /// Names of Final Draft settings blocks, which are not read.
    pub settings: BTreeMap<String, usize>,
    /// Names neither read nor settings: their content is not kept.
    pub skipped: BTreeMap<String, usize>,
    open_note: Option<String>,
    /// Script notes opened and not yet closed outside any paragraph's note (they nest).
    open_depth: usize,
}

/// `name` cut to a short, single-line excerpt.
fn excerpt(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}

fn bump(map: &mut BTreeMap<String, usize>, name: &str) {
    let name = excerpt(name);
    let key = if map.contains_key(&name) || map.len() < MAX_NAMES { name } else { OTHER.to_string() };
    *map.entry(key).or_insert(0) += 1;
}

impl Report {
    /// Whether the read left nothing behind that a user should hear of: no foreign paragraph
    /// type, run style, tag, note, mark or element. Settings blocks alone do not count.
    pub fn is_clean(&self) -> bool {
        self.paragraph_types.iter().all(|t| t.native)
            && self.ignored_styles.is_empty()
            && self.tagged_runs == 0
            && self.revision_marks_dropped == 0
            && self.unanchored_total == 0
            && self.too_deep == 0
            && self.text_too_long == 0
            && self.entities_dropped == 0
            && self.skipped.is_empty()
    }

    /// How many times the element `name` was skipped.
    pub fn skipped_count(&self, name: &str) -> usize {
        self.skipped.get(name).copied().unwrap_or(0)
    }

    /// One element start: counted in the census, and as skipped or settings when not read.
    pub(crate) fn element(&mut self, name: &str, stack: &[String]) {
        bump(&mut self.elements, name);
        if READ.contains(&name) || CONTAINERS.contains(&name) || stack.iter().any(|n| SETTINGS.contains(&n.as_str())) {
            return;
        }
        if SETTINGS.contains(&name) {
            bump(&mut self.settings, name);
        } else {
            bump(&mut self.skipped, name);
        }
    }

    /// A body paragraph read as `element` from the Final Draft type `ty`.
    pub(crate) fn paragraph(&mut self, ty: Option<&str>, element: Element) {
        let native = ty.is_none_or(|t| Element::parse(t).is_some());
        let ty = ty.map(excerpt).unwrap_or_default();
        if let Some(t) = self.paragraph_types.iter_mut().find(|t| t.ty == ty) {
            t.count += 1;
        } else if self.paragraph_types.len() < MAX_NAMES {
            self.paragraph_types.push(TypeCount { ty, element, native, count: 1 });
        }
    }

    /// The `Style` attribute of a run: every token ScriptCraft does not keep.
    pub(crate) fn style(&mut self, value: &str, title: bool) {
        for token in value.split('+').map(str::trim).filter(|t| !t.is_empty()) {
            let kept = matches!(token, "Bold" | "Italic" | "Underline") || (title && token == "AllCaps");
            if !kept {
                bump(&mut self.ignored_styles, token);
            }
        }
    }

    /// A script note outside any paragraph opens.
    pub(crate) fn begin_unanchored(&mut self) {
        if self.open_note.is_none() {
            self.open_note = Some(String::new());
        }
        self.open_depth += 1;
    }

    /// A line of the unanchored note being read.
    pub(crate) fn unanchored_line(&mut self, line: &str) {
        if let Some(note) = self.open_note.as_mut() {
            if !note.is_empty() {
                note.push(' ');
            }
            if note.len() < 4 * MAX_TEXT {
                note.push_str(line.trim());
            }
        }
    }

    /// The unanchored note ends: a note with text is counted and its first words kept.
    pub(crate) fn end_unanchored(&mut self) {
        self.open_depth = self.open_depth.saturating_sub(1);
        if self.open_depth > 0 {
            return;
        }
        let Some(text) = self.open_note.take() else { return };
        if text.trim().is_empty() {
            return;
        }
        self.unanchored_total += 1;
        if self.unanchored_notes.len() < MAX_NOTES {
            self.unanchored_notes.push(excerpt(&text));
        }
    }
}
