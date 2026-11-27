//! Spike for ADR-004: a single undo stack across the script and the StoryCraft stores.
//!
//! Not production code. It proves the history model, the composite-action transaction and the
//! interplay with save checkpoints; it is not the future crate.

pub mod actions;
pub mod identity;
pub mod model;
pub mod project;
pub mod session;

pub use actions::{AcceptProposal, ActionError, Applied, DeleteScene, Plan, RenameCharacter, ScriptStep, StoryCraftAction};
pub use identity::{Event, Registry};
pub use model::{Conflict, Patch, StoryState, inverse_all};
pub use project::{ProjectDb, Recovery, RevisionRow, SaveError, SaveFault};
pub use session::{FaultKind, Phase, SideEffect, StorySession, UNDO_LIMIT, UndoError, block_index, replace_all, script_text, sha};
