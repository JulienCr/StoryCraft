//! Changing a note: each operation returns the next version of the row, or the same one when nothing
//! would change, so the caller can tell a real edit (one undo step) from a no-op.

use storycraft_project::ids::validate_id;

use crate::anchor::Anchor;
use crate::error::{AnnotationError, Result, invalid};
use crate::model::{Annotation, Category, MAX_AUTHOR_CHARS, MAX_REVISION_BYTES, MAX_REVISIONS, MAX_TEXT_BYTES, Origin, Revision, Status};

/// What `Annotation::create` needs; `private` defaults to true for a personal note and false otherwise.
#[derive(Clone, Debug)]
pub struct NewAnnotation {
    pub anchor: Anchor,
    pub text: String,
    pub category: Option<Category>,
    pub private: Option<bool>,
    pub author: String,
    pub origin: Origin,
}

/// An edit of a note: a field left `None` keeps its value.
#[derive(Clone, Debug, Default)]
pub struct Change {
    pub text: Option<String>,
    pub category: Option<Category>,
    pub private: Option<bool>,
    pub author: Option<String>,
}

/// `text` as a note holds it: line breaks kept, other control characters dropped, trimmed.
pub fn clean_text(text: &str) -> String {
    let unified = text.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let kept: String = unified.chars().filter(|c| *c == '\n' || !c.is_control()).collect();
    kept.trim().to_string()
}

fn clean_author(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").chars().filter(|c| !c.is_control()).take(MAX_AUTHOR_CHARS).collect()
}

fn checked_text(text: &str) -> Result<String> {
    let text = clean_text(text);
    if text.is_empty() {
        return invalid("the note is empty");
    }
    if text.len() > MAX_TEXT_BYTES {
        return invalid(format!("the note is longer than {MAX_TEXT_BYTES} bytes"));
    }
    Ok(text)
}

fn checked_id(id: &str) -> Result<()> {
    validate_id("note id", id).map_err(|e| AnnotationError::Invalid(e.to_string()))
}

/// Push `earlier` as the newest revision and drop the oldest while a cap is exceeded.
fn push_revision(revisions: &mut Vec<Revision>, earlier: Revision) {
    revisions.insert(0, earlier);
    let bytes = |r: &[Revision]| r.iter().map(|x| x.text.len()).sum::<usize>();
    while revisions.len() > MAX_REVISIONS || (revisions.len() > 1 && bytes(revisions) > MAX_REVISION_BYTES) {
        revisions.pop();
    }
}

impl Annotation {
    pub fn create(id: &str, new: NewAnnotation, now_ms: i64) -> Result<Annotation> {
        checked_id(id)?;
        new.anchor.validate()?;
        let category = new.category.unwrap_or(Category::Personal);
        if !category.is_known() || !new.origin.is_known() {
            return invalid("unknown category or origin");
        }
        Ok(Annotation {
            id: id.into(),
            anchor: new.anchor,
            text: checked_text(&new.text)?,
            category: category.clone(),
            private: new.private.unwrap_or(category == Category::Personal),
            status: Status::Open,
            author: clean_author(&new.author),
            origin: new.origin,
            created_ms: now_ms,
            edited_ms: now_ms,
            resolved_ms: None,
            revisions: Vec::new(),
            media: Vec::new(),
            extra: Default::default(),
        })
    }

    /// Apply `change`. A new text pushes the old one onto the history; identical fields change nothing.
    pub fn edited(&self, change: &Change, now_ms: i64) -> Result<Annotation> {
        let mut next = self.clone();
        if let Some(text) = &change.text {
            let text = checked_text(text)?;
            if text != self.text {
                let earlier = Revision {
                    text: self.text.clone(),
                    at_ms: self.edited_ms,
                    author: self.author.clone(),
                    origin: self.origin.clone(),
                    extra: Default::default(),
                };
                push_revision(&mut next.revisions, earlier);
                next.text = text;
            }
        }
        if let Some(category) = &change.category {
            if !category.is_known() {
                return invalid("unknown category");
            }
            next.category = category.clone();
        }
        next.private = change.private.unwrap_or(next.private);
        if let Some(author) = &change.author {
            next.author = clean_author(author);
        }
        if (&next.text, &next.category, next.private, &next.author) == (&self.text, &self.category, self.private, &self.author) {
            return Ok(self.clone());
        }
        next.edited_ms = now_ms;
        Ok(next)
    }

    pub fn with_status(&self, status: Status, now_ms: i64) -> Annotation {
        if self.status == status {
            return self.clone();
        }
        let resolved_ms = (status == Status::Resolved).then_some(now_ms);
        Annotation { status, resolved_ms, ..self.clone() }
    }

    /// Point the note at `anchor` (a repair or a move); the text is not touched.
    pub fn reanchored(&self, anchor: Anchor, now_ms: i64) -> Result<Annotation> {
        anchor.validate()?;
        let mut anchor = anchor;
        if anchor.extra.is_empty() {
            anchor.extra = self.anchor.extra.clone();
        }
        if anchor == self.anchor {
            return Ok(self.clone());
        }
        Ok(Annotation { anchor, edited_ms: now_ms, ..self.clone() })
    }

    /// Put revision `index` (0 = newest) back as the text: an ordinary edit, so the text it replaces is kept.
    pub fn restored(&self, index: usize, now_ms: i64) -> Result<Annotation> {
        let Some(revision) = self.revisions.get(index) else {
            return invalid(format!("this note has no revision {index}"));
        };
        self.edited(&Change { text: Some(revision.text.clone()), ..Default::default() }, now_ms)
    }

    /// Whole-row sanity check, for rows the caller built or read.
    pub fn validate(&self) -> Result<()> {
        checked_id(&self.id)?;
        self.anchor.validate()?;
        checked_text(&self.text).map(|_| ())
    }
}
