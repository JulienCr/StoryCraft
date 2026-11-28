//! What the four entity kinds share: their table, status, deletion marker and validation.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::alias::{alias_key, clean_display};
use crate::error::{BibleError, Result, invalid};
use crate::model::*;
use crate::state::Bible;

pub(crate) trait Entry: Serialize + DeserializeOwned + Clone {
    const TABLE: &'static str;
    const KIND: &'static str;
    /// Row keys a closure-based update may change; every other key has a dedicated action.
    const EDITABLE: &'static [&'static str];
    fn id(&self) -> &str;
    fn standing(&self) -> &Standing;
    fn standing_mut(&mut self) -> &mut Standing;
    fn retired(&self) -> Option<i64>;
    fn set_retired(&mut self, at: Option<i64>);
    fn find<'a>(bible: &'a Bible, id: &str) -> Option<&'a Self>;
    /// Intrinsic and referential checks, run before a row is produced.
    fn validate(&self, bible: &Bible) -> Result<()>;
}

pub(crate) fn check_id(what: &str, id: &str) -> Result<()> {
    storycraft_project::ids::validate_id(what, id).map_err(|e| BibleError::Invalid(e.to_string()))
}

fn check_entity(bible: &Bible, what: &str, r: &EntityRef) -> Result<()> {
    check_id(what, &r.id)?;
    if bible.entity_is_live(r) { Ok(()) } else { invalid(format!("{what} {} does not exist or was deleted", r.id)) }
}

fn check_source(s: &Source) -> Result<()> {
    if let Some(scene) = &s.scene {
        check_id("source scene id", &scene.0)?;
    }
    Ok(())
}

fn check_episode_link(scope: &Option<String>, overrides: &Option<String>, own_id: &str, same_kind: impl Fn(&str) -> Option<bool>) -> Result<()> {
    match (scope, overrides) {
        (None, None) => Ok(()),
        (Some(doc), Some(base)) => {
            check_id("episode id", doc)?;
            match same_kind(base) {
                Some(true) if base != own_id => Ok(()),
                _ => invalid(format!("{own_id} overrides {base}, which is not a shared sheet of the same kind")),
            }
        }
        _ => invalid("an episode sheet needs both a scope and the sheet it overrides"),
    }
}

impl Entry for Character {
    const TABLE: &'static str = T_CHARACTER;
    const KIND: &'static str = "character";
    const EDITABLE: &'static [&'static str] = &["description", "goals", "voice", "arcs", "extra"];
    fn id(&self) -> &str {
        &self.id
    }
    fn standing(&self) -> &Standing {
        &self.standing
    }
    fn standing_mut(&mut self) -> &mut Standing {
        &mut self.standing
    }
    fn retired(&self) -> Option<i64> {
        self.retired_at_revision
    }
    fn set_retired(&mut self, at: Option<i64>) {
        self.retired_at_revision = at;
    }
    fn find<'a>(bible: &'a Bible, id: &str) -> Option<&'a Self> {
        bible.character(id)
    }
    fn validate(&self, bible: &Bible) -> Result<()> {
        check_id("character id", &self.id)?;
        alias_key(&self.name)?;
        for a in &self.aliases {
            alias_key(a)?;
        }
        self.standing.validate()?;
        if self.scope.is_none() && self.inherits_name.is_some() {
            return invalid(format!("{} is a shared sheet: only episode sheets carry a name marker", self.id));
        }
        check_episode_link(&self.scope, &self.overrides, &self.id, |base| {
            bible.character(base).map(|b| b.scope.is_none() && b.retired_at_revision.is_none())
        })
    }
}

impl Entry for Location {
    const TABLE: &'static str = T_LOCATION;
    const KIND: &'static str = "location";
    const EDITABLE: &'static [&'static str] = &["name", "aliases", "place_type", "setting", "description", "extra"];
    fn id(&self) -> &str {
        &self.id
    }
    fn standing(&self) -> &Standing {
        &self.standing
    }
    fn standing_mut(&mut self) -> &mut Standing {
        &mut self.standing
    }
    fn retired(&self) -> Option<i64> {
        self.retired_at_revision
    }
    fn set_retired(&mut self, at: Option<i64>) {
        self.retired_at_revision = at;
    }
    fn find<'a>(bible: &'a Bible, id: &str) -> Option<&'a Self> {
        bible.location(id)
    }
    fn validate(&self, bible: &Bible) -> Result<()> {
        check_id("location id", &self.id)?;
        let mut mine = std::collections::HashSet::new();
        for n in std::iter::once(&self.name).chain(&self.aliases) {
            if !mine.insert(alias_key(n)?) {
                return invalid(format!("location {} lists {n:?} twice", self.id));
            }
        }
        for other in bible.locations().filter(|l| l.id != self.id) {
            for n in std::iter::once(&other.name).chain(&other.aliases) {
                if mine.contains(&alias_key(n)?) {
                    return invalid(format!("{n:?} already names location {}", other.id));
                }
            }
        }
        self.standing.validate()
    }
}

impl Entry for Relation {
    const TABLE: &'static str = T_RELATION;
    const KIND: &'static str = "relation";
    const EDITABLE: &'static [&'static str] = &["nature", "temporality", "source", "extra"];
    fn id(&self) -> &str {
        &self.id
    }
    fn standing(&self) -> &Standing {
        &self.standing
    }
    fn standing_mut(&mut self) -> &mut Standing {
        &mut self.standing
    }
    fn retired(&self) -> Option<i64> {
        self.retired_at_revision
    }
    fn set_retired(&mut self, at: Option<i64>) {
        self.retired_at_revision = at;
    }
    fn find<'a>(bible: &'a Bible, id: &str) -> Option<&'a Self> {
        bible.relation(id)
    }
    fn validate(&self, bible: &Bible) -> Result<()> {
        check_id("relation id", &self.id)?;
        if clean_display(&self.nature).is_empty() {
            return invalid("a relation needs a nature");
        }
        check_entity(bible, "relation source", &self.from)?;
        check_entity(bible, "relation target", &self.to)?;
        self.temporality.window().validate()?;
        check_source(&self.source)?;
        self.standing.validate()
    }
}

impl Entry for Fact {
    const TABLE: &'static str = T_FACT;
    const KIND: &'static str = "fact";
    const EDITABLE: &'static [&'static str] = &["predicate", "value", "temporality", "source", "confidence", "extra"];
    fn id(&self) -> &str {
        &self.id
    }
    fn standing(&self) -> &Standing {
        &self.standing
    }
    fn standing_mut(&mut self) -> &mut Standing {
        &mut self.standing
    }
    fn retired(&self) -> Option<i64> {
        self.retired_at_revision
    }
    fn set_retired(&mut self, at: Option<i64>) {
        self.retired_at_revision = at;
    }
    fn find<'a>(bible: &'a Bible, id: &str) -> Option<&'a Self> {
        bible.fact(id)
    }
    fn validate(&self, bible: &Bible) -> Result<()> {
        check_id("fact id", &self.id)?;
        check_entity(bible, "fact subject", &self.subject)?;
        if clean_display(&self.predicate).is_empty() || self.value.trim().is_empty() {
            return invalid("a fact needs a predicate and a value");
        }
        if self.confidence.is_some_and(|c| c > 100) {
            return invalid("confidence is a percentage");
        }
        self.temporality.window().validate()?;
        check_source(&self.source)?;
        self.standing.validate()?;
        check_episode_link(&self.scope, &self.overrides, &self.id, |base| {
            bible.fact(base).map(|b| b.scope.is_none() && b.retired_at_revision.is_none())
        })
    }
}
