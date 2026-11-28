//! The row of one note.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::anchor::Anchor;

/// Author side table of the notes: the row id is the note id.
pub const T_ANNOTATION: &str = "annotation";

/// Longest note text, bytes (the upstream script-note limit).
pub const MAX_TEXT_BYTES: usize = 8 * 1024;
/// Most earlier versions of a text a note keeps.
pub const MAX_REVISIONS: usize = 10;
/// Most bytes of earlier versions a note keeps.
pub const MAX_REVISION_BYTES: usize = 32 * 1024;
/// Longest author name, characters.
pub const MAX_AUTHOR_CHARS: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Personal,
    Editorial,
    Staging,
    Production,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Open,
    Resolved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Human,
    Ai,
}

/// An earlier version of a note's text, newest first in [`Annotation::revisions`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    pub text: String,
    pub at_ms: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    pub origin: Origin,
}

/// One project note. Fields a later version adds ride along in `extra` and survive every edit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub id: String,
    pub anchor: Anchor,
    pub text: String,
    pub category: Category,
    /// Private notes never leave in an export; the AI pack sends them as private notes (ADR-005).
    pub private: bool,
    pub status: Status,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    pub origin: Origin,
    pub created_ms: i64,
    pub edited_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<Revision>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Annotation {
    /// The note a stored row holds, `None` when the row is not one (it stays in the table, untouched).
    pub fn from_row(row: &Value) -> Option<Annotation> {
        serde_json::from_value(row.clone()).ok()
    }

    pub fn to_row(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}
