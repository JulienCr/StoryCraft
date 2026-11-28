//! Typed bible entities. Each one is stored as a JSON row of a side table: typed core fields plus an
//! `extra` object for anything the model does not know yet (Q-005).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::alias::alias_key;
use crate::error::{BibleError, Result, invalid};

pub const T_CHARACTER: &str = "bible_character";
pub const T_ALIAS: &str = "bible_alias";
pub const T_LOCATION: &str = "bible_location";
pub const T_RELATION: &str = "bible_relation";
pub const T_FACT: &str = "bible_fact";
pub const TABLES: [&str; 5] = [T_CHARACTER, T_ALIAS, T_LOCATION, T_RELATION, T_FACT];

/// Where a piece of knowledge comes from (DATA-041).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provenance {
    Manual,
    Extracted,
    AiSuggested,
    Imported,
}

/// DATA-005: confirmed, hypothesis, extracted but to verify, AI proposal, obsolete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanonStatus {
    Canonical,
    Hypothesis,
    ToVerify,
    AiProposal,
    Obsolete,
}

/// Status, provenance and the human who confirmed it. Canonical needs a manual origin or a confirmation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Standing {
    pub status: CanonStatus,
    pub provenance: Provenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed_by: Option<String>,
}

impl Standing {
    /// A fact the author typed: canonical straight away.
    pub fn manual() -> Standing {
        Standing { status: CanonStatus::Canonical, provenance: Provenance::Manual, confirmed_by: None }
    }

    /// A machine-made entry, never canonical until a human promotes it.
    pub fn machine(provenance: Provenance) -> Standing {
        let status = if provenance == Provenance::AiSuggested { CanonStatus::AiProposal } else { CanonStatus::ToVerify };
        Standing { status, provenance, confirmed_by: None }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if self.status == CanonStatus::Canonical && self.provenance != Provenance::Manual && self.confirmed_by.is_none() {
            return Err(BibleError::NeedsHumanConfirmation(format!(
                "a {:?} entry cannot be canonical without a human confirmation",
                self.provenance
            )));
        }
        if self.status == CanonStatus::AiProposal && self.provenance != Provenance::AiSuggested {
            return invalid("only an ai_suggested entry can be an AI proposal");
        }
        if self.confirmed_by.as_deref().is_some_and(|c| c.trim().is_empty()) {
            return invalid("confirmed_by is empty");
        }
        Ok(())
    }
}

/// Opaque scene id (the heading block id of ADR-001); never an index or a printed number.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SceneRef(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Character,
    Location,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EntityRef {
    pub kind: EntityKind,
    pub id: String,
}

impl EntityRef {
    pub fn character(id: impl Into<String>) -> EntityRef {
        EntityRef { kind: EntityKind::Character, id: id.into() }
    }
    pub fn location(id: impl Into<String>) -> EntityRef {
        EntityRef { kind: EntityKind::Location, id: id.into() }
    }
}

/// Inclusive range on the diegetic axis (an author-chosen integer such as a story day); `None` is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub from: Option<i64>,
    pub to: Option<i64>,
}

impl Window {
    pub const ALWAYS: Window = Window { from: None, to: None };

    pub fn overlap(&self, other: &Window) -> Option<Window> {
        let from = self.from.max(other.from);
        let to = match (self.to, other.to) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        match (from, to) {
            (Some(f), Some(t)) if f > t => None,
            _ => Some(Window { from, to }),
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        match (self.from, self.to) {
            (Some(f), Some(t)) if f > t => invalid(format!("temporal window {f}..{t} ends before it starts")),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Temporality {
    #[default]
    Always,
    During(Window),
}

impl Temporality {
    pub fn window(&self) -> Window {
        match self {
            Temporality::Always => Window::ALWAYS,
            Temporality::During(w) => *w,
        }
    }
}

/// Where a fact or a relation was found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Free reference: a document, a note, an import name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<SceneRef>,
    /// Version of the work the source was read in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// What a merge moved, kept on the absorbed character so the merge can be reverted in a later session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeRecord {
    /// Alias keys that pointed at the absorbed character.
    pub alias_keys: Vec<String>,
    /// Display forms added to the surviving character.
    pub added_aliases: Vec<String>,
    pub relations: Vec<RelationMove>,
    pub facts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationMove {
    pub id: String,
    pub from: bool,
    pub to: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub id: String,
    /// Reference name: what cues and the cast list show.
    pub name: String,
    /// Other names, independent of the display name (DATA-007).
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub goals: String,
    #[serde(default)]
    pub voice: String,
    #[serde(default)]
    pub arcs: Vec<String>,
    #[serde(flatten)]
    pub standing: Standing,
    /// Episode (document id) this sheet belongs to; `None` for the shared series sheet (DATA-006).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// The series sheet this episode sheet overrides, without erasing it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrides: Option<String>,
    /// Episode sheets only: `Some(true)` follows the shared name, `Some(false)` is a deliberate name.
    /// `None` is a legacy row: it counts as inheriting when its name equals the shared name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherits_name: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_into: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_record: Option<MergeRecord>,
    /// Logical deletion: the row stays so that undo and restore work after a save (ADR-004).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at_revision: Option<i64>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Character {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Character {
        Character {
            id: id.into(),
            name: name.into(),
            aliases: Vec::new(),
            description: String::new(),
            goals: String::new(),
            voice: String::new(),
            arcs: Vec::new(),
            standing: Standing::manual(),
            scope: None,
            overrides: None,
            inherits_name: None,
            merged_into: None,
            merge_record: None,
            retired_at_revision: None,
            extra: Map::new(),
        }
    }

    /// Whether this episode sheet takes its name from `shared`. The marker decides; a legacy row without
    /// one falls back to the old heuristic (equal name), so existing projects keep their meaning.
    pub fn inherits_name_from(&self, shared: &Character) -> bool {
        match self.inherits_name {
            Some(marked) => marked,
            None => matches!((alias_key(&self.name), alias_key(&shared.name)), (Ok(a), Ok(b)) if a == b),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Interior,
    Exterior,
    Both,
}

/// A narrative place, not a production set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub place_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setting: Option<Setting>,
    #[serde(default)]
    pub description: String,
    #[serde(flatten)]
    pub standing: Standing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at_revision: Option<i64>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Location {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Location {
        Location {
            id: id.into(),
            name: name.into(),
            aliases: Vec::new(),
            place_type: String::new(),
            setting: None,
            description: String::new(),
            standing: Standing::manual(),
            retired_at_revision: None,
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub id: String,
    pub from: EntityRef,
    pub to: EntityRef,
    pub nature: String,
    #[serde(default)]
    pub temporality: Temporality,
    #[serde(default)]
    pub source: Source,
    #[serde(flatten)]
    pub standing: Standing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at_revision: Option<i64>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Relation {
    pub fn new(id: impl Into<String>, from: EntityRef, to: EntityRef, nature: impl Into<String>) -> Relation {
        Relation {
            id: id.into(),
            from,
            to,
            nature: nature.into(),
            temporality: Temporality::Always,
            source: Source::default(),
            standing: Standing::manual(),
            retired_at_revision: None,
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub id: String,
    pub subject: EntityRef,
    pub predicate: String,
    pub value: String,
    #[serde(default)]
    pub temporality: Temporality,
    #[serde(default)]
    pub source: Source,
    /// Percent, when the origin gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<u8>,
    #[serde(flatten)]
    pub standing: Standing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrides: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at_revision: Option<i64>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Fact {
    pub fn new(id: impl Into<String>, subject: EntityRef, predicate: impl Into<String>, value: impl Into<String>) -> Fact {
        Fact {
            id: id.into(),
            subject,
            predicate: predicate.into(),
            value: value.into(),
            temporality: Temporality::Always,
            source: Source::default(),
            confidence: None,
            standing: Standing::manual(),
            scope: None,
            overrides: None,
            retired_at_revision: None,
            extra: Map::new(),
        }
    }
}

/// An alias row: `row_id` is the normalized key, so two characters cannot hold the same one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AliasRow {
    pub character_id: String,
    /// The text as the author wrote it.
    pub alias: String,
    /// The character's reference name rather than an extra alias.
    pub primary: bool,
}
