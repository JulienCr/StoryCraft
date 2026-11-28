//! Project notes: rows of the author side table [`T_ANNOTATION`], each pinned to a document, a scene,
//! a block or a passage of a block (ADR-001, DATA-023/024, UX-030).
//!
//! Everything here is pure. The engine reads and patches the rows; [`resolve()`] says where a passage
//! anchor stands in the current text, and [`transport()`] moves it through the edits of a known command.
//! A note's standing is computed from the script and the identity state, never stored.

mod anchor;
mod error;
mod model;
mod ops;
mod resolve;

pub use anchor::{Anchor, AnchorKind, CONTEXT_CHARS, MAX_QUOTE_BYTES};
pub use error::{AnnotationError, Result};
pub use model::{Annotation, Category, MAX_AUTHOR_CHARS, MAX_REVISION_BYTES, MAX_REVISIONS, MAX_TEXT_BYTES, Origin, Revision, Status, T_ANNOTATION};
pub use ops::{Change, NewAnnotation};
pub use resolve::{Resolution, Suggestion, TextChange, Transport, resolve, suggest, transport};
