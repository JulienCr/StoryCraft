//! Everything a bible operation can refuse.

use crate::model::CanonStatus;

#[derive(Debug, thiserror::Error)]
pub enum BibleError {
    /// A rule of the model: malformed value, missing field, unsafe id.
    #[error("{0}")]
    Invalid(String),
    #[error("unknown {kind} {id}")]
    Unknown { kind: &'static str, id: String },
    #[error("{kind} {id} already exists")]
    Duplicate { kind: &'static str, id: String },
    /// The name or alias is already held, in the work, by another character.
    #[error("the name {alias:?} already belongs to character {owner}")]
    AliasTaken { alias: String, owner: String },
    /// The name no longer belongs to anyone, where an operation needed it to still be held.
    #[error("the name {alias:?} is no longer held by anyone")]
    NameMissing { alias: String },
    #[error("{kind} {id} is deleted or merged: restore it first")]
    Retired { kind: &'static str, id: String },
    #[error("cannot go from {from:?} to {to:?}")]
    IllegalTransition { from: CanonStatus, to: CanonStatus },
    /// Canonical status needs a human action ([`crate::HumanConfirmation`]).
    #[error("{0}")]
    NeedsHumanConfirmation(String),
    /// The in-memory rows moved since the patches were planned.
    #[error("{table}/{id} was changed elsewhere; the patch does not apply")]
    Conflict { table: String, id: String },
    #[error("store error: {0}")]
    Store(#[from] storycraft_project::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, BibleError>;

pub(crate) fn invalid<T>(msg: impl Into<String>) -> Result<T> {
    Err(BibleError::Invalid(msg.into()))
}
