//! The story bible: characters, locations, relations and facts as typed JSON rows of five author side
//! tables of the project store (schema v2), edited through ADR-004 patches.
//!
//! Load a [`Bible`] from a [`storycraft_project::Project`], call an operation to get `Vec<SidePatch>` (or a
//! plan carrying them), save them with `SaveRequest::with_patches`, then [`Bible::apply`] them to the copy.
//! Ids are opaque and minted by the caller.

mod alias;
mod entry;
mod error;
mod merge;
mod model;
mod ops;
mod query;
mod rename;
mod script;
mod state;

pub use alias::{alias_key, clean_display};
pub use error::{BibleError, Result};
pub use merge::{MergePlan, MergePreview, UnmergePlan};
pub use model::{
    AliasRow, CanonStatus, Character, EntityKind, EntityRef, Fact, Location, MergeRecord, Provenance, Relation, RelationMove, SceneRef, Setting,
    Source, Standing, T_ALIAS, T_CHARACTER, T_FACT, T_LOCATION, T_RELATION, TABLES, Temporality, Window,
};
pub use ops::{EntryKind, HumanConfirmation};
pub use query::{CastMember, Contradiction, DanglingSceneRef, SceneAppearance, SceneCast};
pub use rename::{Occurrence, OccurrenceKind, RenamePlan, RenamePreview, RenameRequest, SkippedSheet, Suspicion, TextEdit, apply_text_edits};
pub use script::{scene_index_of, scene_ref_of};
pub use state::Bible;
