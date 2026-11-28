//! The bible as loaded from a project: raw rows (the compare-and-set reference) and their typed view.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use storycraft_project::{Project, SidePatch};

use crate::error::{BibleError, Result, invalid};
use crate::model::*;

/// An in-memory copy of the five bible tables. Operations read it and return patches; they never mutate it.
/// After the patches are saved (or undone), [`Bible::apply`] or a fresh [`Bible::load`] brings it up to date.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bible {
    raw: HashMap<&'static str, BTreeMap<String, Value>>,
    pub(crate) characters: BTreeMap<String, Character>,
    pub(crate) aliases: BTreeMap<String, AliasRow>,
    pub(crate) locations: BTreeMap<String, Location>,
    pub(crate) relations: BTreeMap<String, Relation>,
    pub(crate) facts: BTreeMap<String, Fact>,
}

fn table_of(name: &str) -> Option<&'static str> {
    TABLES.iter().copied().find(|t| *t == name)
}

impl Bible {
    pub fn empty() -> Bible {
        Bible::default()
    }

    /// The facts about `subject` read through the store's JSON index, without loading the whole bible.
    pub fn stored_facts_about(project: &Project, subject: &EntityRef) -> Result<Vec<Fact>> {
        let rows = project.side_rows_by(T_FACT, storycraft_project::IndexedField::SubjectId, &subject.id)?;
        let facts: Vec<Fact> = rows.into_iter().map(|(_, v)| serde_json::from_value(v)).collect::<std::result::Result<_, _>>()?;
        Ok(facts.into_iter().filter(|f| f.subject == *subject && f.retired_at_revision.is_none()).collect())
    }

    /// Read every bible row of `project`. A row that does not parse fails the load, naming the row.
    pub fn load(project: &Project) -> Result<Bible> {
        let mut bible = Bible::empty();
        for table in TABLES {
            for (id, value) in project.side_rows(table)? {
                bible.set_row(table, &id, Some(value))?;
            }
        }
        Ok(bible)
    }

    /// Bring the copy up to date with `patches` (compare-and-set, all or nothing), as a save or an undo does.
    pub fn apply(&mut self, patches: &[SidePatch]) -> Result<()> {
        let mut next = self.clone();
        for p in patches {
            let table = table_of(&p.table).ok_or_else(|| BibleError::Invalid(format!("{} is not a bible table", p.table)))?;
            let current = next.raw_row(table, &p.id).cloned();
            if current != p.value {
                if current != p.expect {
                    return Err(BibleError::Conflict { table: p.table.clone(), id: p.id.clone() });
                }
                next.set_row(table, &p.id, p.value.clone())?;
                next.check_standing(table, &p.id)?;
            }
        }
        *self = next;
        Ok(())
    }

    pub(crate) fn raw_row(&self, table: &str, id: &str) -> Option<&Value> {
        self.raw.get(table).and_then(|t| t.get(id))
    }

    fn set_row(&mut self, table: &'static str, id: &str, value: Option<Value>) -> Result<()> {
        match &value {
            Some(v) => self.parse_into(table, id, v).map_err(|e| BibleError::Invalid(format!("row {table}/{id}: {e}")))?,
            None => self.drop_typed(table, id),
        }
        let rows = self.raw.entry(table).or_default();
        match value {
            Some(v) => rows.insert(id.to_string(), v),
            None => rows.remove(id),
        };
        Ok(())
    }

    fn parse_into(&mut self, table: &str, id: &str, v: &Value) -> Result<()> {
        fn typed<T: DeserializeOwned>(v: &Value) -> Result<T> {
            Ok(serde_json::from_value(v.clone())?)
        }
        let id_matches = |found: &str| if found == id { Ok(()) } else { invalid(format!("row id {id} holds entity {found}")) };
        match table {
            T_CHARACTER => {
                let c: Character = typed(v)?;
                id_matches(&c.id)?;
                self.characters.insert(id.to_string(), c);
            }
            T_ALIAS => {
                self.aliases.insert(id.to_string(), typed(v)?);
            }
            T_LOCATION => {
                let l: Location = typed(v)?;
                id_matches(&l.id)?;
                self.locations.insert(id.to_string(), l);
            }
            T_RELATION => {
                let r: Relation = typed(v)?;
                id_matches(&r.id)?;
                self.relations.insert(id.to_string(), r);
            }
            T_FACT => {
                let f: Fact = typed(v)?;
                id_matches(&f.id)?;
                self.facts.insert(id.to_string(), f);
            }
            _ => return invalid(format!("{table} is not a bible table")),
        }
        Ok(())
    }

    /// A patch cannot slip a canonical entry past the human-confirmation rule.
    fn check_standing(&self, table: &str, id: &str) -> Result<()> {
        match table {
            T_CHARACTER => self.characters.get(id).map(|e| e.standing.validate()),
            T_LOCATION => self.locations.get(id).map(|e| e.standing.validate()),
            T_RELATION => self.relations.get(id).map(|e| e.standing.validate()),
            T_FACT => self.facts.get(id).map(|e| e.standing.validate()),
            _ => None,
        }
        .unwrap_or(Ok(()))
    }

    fn drop_typed(&mut self, table: &str, id: &str) {
        match table {
            T_CHARACTER => self.characters.remove(id).is_some(),
            T_ALIAS => self.aliases.remove(id).is_some(),
            T_LOCATION => self.locations.remove(id).is_some(),
            T_RELATION => self.relations.remove(id).is_some(),
            _ => self.facts.remove(id).is_some(),
        };
    }

    /// Any character row, deleted or merged ones included.
    pub fn character(&self, id: &str) -> Option<&Character> {
        self.characters.get(id)
    }

    pub fn location(&self, id: &str) -> Option<&Location> {
        self.locations.get(id)
    }

    pub fn relation(&self, id: &str) -> Option<&Relation> {
        self.relations.get(id)
    }

    pub fn fact(&self, id: &str) -> Option<&Fact> {
        self.facts.get(id)
    }

    /// The alias row for a normalized key (see [`crate::alias_key`]).
    pub fn alias_row(&self, key: &str) -> Option<&AliasRow> {
        self.aliases.get(key)
    }

    /// The shared (series level) characters that are neither deleted nor merged.
    pub fn characters(&self) -> impl Iterator<Item = &Character> {
        self.characters.values().filter(|c| c.retired_at_revision.is_none() && c.scope.is_none())
    }

    /// Characters that were deleted or merged away.
    pub fn retired_characters(&self) -> impl Iterator<Item = &Character> {
        self.characters.values().filter(|c| c.retired_at_revision.is_some())
    }

    pub fn locations(&self) -> impl Iterator<Item = &Location> {
        self.locations.values().filter(|l| l.retired_at_revision.is_none())
    }

    pub fn relations(&self) -> impl Iterator<Item = &Relation> {
        self.relations.values().filter(|r| r.retired_at_revision.is_none())
    }

    pub fn facts(&self) -> impl Iterator<Item = &Fact> {
        self.facts.values().filter(|f| f.retired_at_revision.is_none())
    }

    pub(crate) fn live_character(&self, id: &str) -> Result<&Character> {
        match self.characters.get(id) {
            None => Err(BibleError::Unknown { kind: "character", id: id.into() }),
            Some(c) if c.retired_at_revision.is_some() => Err(BibleError::Retired { kind: "character", id: id.into() }),
            Some(c) => Ok(c),
        }
    }

    /// Whether the entity `r` exists and is live.
    pub(crate) fn entity_is_live(&self, r: &EntityRef) -> bool {
        match r.kind {
            EntityKind::Character => self.characters.get(&r.id).is_some_and(|c| c.retired_at_revision.is_none()),
            EntityKind::Location => self.locations.get(&r.id).is_some_and(|l| l.retired_at_revision.is_none()),
        }
    }
}

/// Collects the patches of one action. Several writes to a row collapse into one patch from the row's
/// stored value to its final value, and a row left as it was produces none.
pub(crate) struct Edit<'a> {
    bible: &'a Bible,
    order: Vec<(&'static str, String)>,
    net: HashMap<(&'static str, String), Option<Value>>,
}

impl<'a> Edit<'a> {
    pub(crate) fn new(bible: &'a Bible) -> Edit<'a> {
        Edit { bible, order: Vec::new(), net: HashMap::new() }
    }

    pub(crate) fn put<T: Serialize>(&mut self, table: &'static str, id: &str, value: &T) -> Result<()> {
        self.put_raw(table, id, Some(serde_json::to_value(value)?));
        Ok(())
    }

    pub(crate) fn remove(&mut self, table: &'static str, id: &str) {
        self.put_raw(table, id, None);
    }

    fn put_raw(&mut self, table: &'static str, id: &str, value: Option<Value>) {
        let key = (table, id.to_string());
        if !self.net.contains_key(&key) {
            self.order.push(key.clone());
        }
        self.net.insert(key, value);
    }

    pub(crate) fn finish(self) -> Vec<SidePatch> {
        let mut out = Vec::new();
        for key in &self.order {
            let value = self.net[key].clone();
            let expect = self.bible.raw_row(key.0, &key.1).cloned();
            if expect != value {
                out.push(SidePatch { table: key.0.to_string(), id: key.1.clone(), expect, value });
            }
        }
        out
    }
}
