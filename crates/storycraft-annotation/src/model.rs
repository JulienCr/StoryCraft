//! The row of one note.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::anchor::Anchor;
use crate::media::Media;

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

/// Defines a string-valued enum that keeps a value it does not know as `Other`, so a row written by a
/// newer version is read, shown and written back untouched.
macro_rules! open_enum {
    ($(#[$doc:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum $name {
            $($variant,)+
            /// A value a later version wrote.
            Other(String),
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                match s.as_str() {
                    $($text => $name::$variant,)+
                    _ => $name::Other(s),
                }
            }
        }

        impl $name {
            /// Whether this version knows the value: only a known one may be written by a command.
            pub fn is_known(&self) -> bool {
                !matches!(self, $name::Other(_))
            }
        }

        impl From<$name> for String {
            fn from(v: $name) -> String {
                match v {
                    $($name::$variant => $text.to_string(),)+
                    $name::Other(s) => s,
                }
            }
        }
    };
}

open_enum!(Category { Personal => "personal", Editorial => "editorial", Staging => "staging", Production => "production" });
open_enum!(Status { Open => "open", Resolved => "resolved" });
open_enum!(Origin { Human => "human", Ai => "ai" });
open_enum!(MediaKind { Image => "image", Link => "link" });

/// An earlier version of a note's text, newest first in [`Annotation::revisions`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    pub text: String,
    pub at_ms: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    pub origin: Origin,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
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
    /// Images and links attached to the note, in the order they were added (`media` module).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<Media>,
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
