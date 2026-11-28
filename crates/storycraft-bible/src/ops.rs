//! Create, update, delete, alias and status operations. Each one is pure: it reads the bible and returns
//! the compare-and-set patches of one undoable action (ADR-004), ready for `SaveRequest::with_patches`.

use std::collections::HashSet;

use serde_json::Value;
use storycraft_project::SidePatch;

use crate::alias::{alias_key, clean_display};
use crate::entry::Entry;
use crate::error::{BibleError, Result, invalid};
use crate::model::*;
use crate::state::{Bible, Edit};

/// The four kinds of entry that carry a status and can be deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Character,
    Location,
    Relation,
    Fact,
}

/// Proof that a person, not a model or an import, asked for a promotion to canon. Only the handler of a
/// user gesture should build one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HumanConfirmation {
    actor: String,
}

impl HumanConfirmation {
    pub fn by(actor: impl Into<String>) -> Result<HumanConfirmation> {
        let actor = clean_display(&actor.into());
        if actor.is_empty() { invalid("a confirmation names who confirmed") } else { Ok(HumanConfirmation { actor }) }
    }
}

/// Which statuses a person may move an entry to without promoting it.
fn transition_allowed(from: CanonStatus, to: CanonStatus) -> bool {
    match to {
        CanonStatus::Canonical | CanonStatus::AiProposal => false,
        CanonStatus::Hypothesis | CanonStatus::ToVerify | CanonStatus::Obsolete => from != to,
    }
}

impl Bible {
    fn alias_rows_for(&self, c: &Character) -> Result<Vec<(String, AliasRow)>> {
        let mut rows: Vec<(String, AliasRow)> = Vec::new();
        for (display, primary) in std::iter::once((&c.name, true)).chain(c.aliases.iter().map(|a| (a, false))) {
            let key = alias_key(display)?;
            if rows.iter().any(|(k, _)| *k == key) {
                return Err(BibleError::AliasTaken { alias: display.clone(), owner: c.id.clone() });
            }
            if let Some(other) = self.alias_row(&key).filter(|r| r.character_id != c.id) {
                return Err(BibleError::AliasTaken { alias: display.clone(), owner: other.character_id.clone() });
            }
            rows.push((key, AliasRow { character_id: c.id.clone(), alias: display.clone(), primary }));
        }
        Ok(rows)
    }

    /// A new shared character, with one alias row for its name and one per alias (unique in the work).
    pub fn create_character(&self, mut c: Character) -> Result<Vec<SidePatch>> {
        if self.characters.contains_key(&c.id) {
            return Err(BibleError::Duplicate { kind: "character", id: c.id });
        }
        if c.scope.is_some() || c.overrides.is_some() || c.merged_into.is_some() || c.merge_record.is_some() || c.retired_at_revision.is_some() {
            return invalid("a new character starts shared, live and unmerged");
        }
        c.name = clean_display(&c.name);
        c.aliases = c.aliases.iter().map(|a| clean_display(a)).collect();
        c.validate(self)?;
        let mut edit = Edit::new(self);
        for (key, row) in self.alias_rows_for(&c)? {
            edit.put(T_ALIAS, &key, &row)?;
        }
        edit.put(T_CHARACTER, &c.id, &c)?;
        Ok(edit.finish())
    }

    /// Add an alias to a live shared character.
    pub fn add_alias(&self, id: &str, alias: &str) -> Result<Vec<SidePatch>> {
        let mut c = self.shared_character(id)?.clone();
        c.aliases.push(clean_display(alias));
        let key = alias_key(alias)?;
        let row = self.alias_rows_for(&c)?.into_iter().find(|(k, _)| *k == key).map(|(_, r)| r);
        let mut edit = Edit::new(self);
        edit.put(T_ALIAS, &key, &row.ok_or_else(|| BibleError::Invalid("alias row missing".into()))?)?;
        edit.put(T_CHARACTER, id, &c)?;
        Ok(edit.finish())
    }

    /// Remove an alias; the reference name is changed by renaming, not here.
    pub fn remove_alias(&self, id: &str, alias: &str) -> Result<Vec<SidePatch>> {
        let mut c = self.shared_character(id)?.clone();
        let key = alias_key(alias)?;
        if key == alias_key(&c.name)? {
            return invalid("the reference name is not an alias: rename the character instead");
        }
        let before = c.aliases.len();
        c.aliases.retain(|a| alias_key(a).ok().as_deref() != Some(key.as_str()));
        if c.aliases.len() == before {
            return invalid(format!("{alias:?} is not an alias of {id}"));
        }
        let mut edit = Edit::new(self);
        edit.remove(T_ALIAS, &key);
        edit.put(T_CHARACTER, id, &c)?;
        Ok(edit.finish())
    }

    /// Delete a character or an episode sheet logically: its names are released, the row stays so that undo
    /// and [`Bible::restore_character`] work after a save. References to it are left, visible as dangling.
    pub fn delete_character(&self, id: &str, at_revision: i64) -> Result<Vec<SidePatch>> {
        let mut c = self.live_character(id)?.clone();
        if self.characters.values().any(|o| o.overrides.as_deref() == Some(id) && o.retired_at_revision.is_none()) {
            return invalid(format!("episode sheets still override {id}: delete them first"));
        }
        c.retired_at_revision = Some(at_revision);
        let mut edit = Edit::new(self);
        for key in self.aliases.iter().filter(|(_, r)| r.character_id == id).map(|(k, _)| k) {
            edit.remove(T_ALIAS, key);
        }
        edit.put(T_CHARACTER, id, &c)?;
        Ok(edit.finish())
    }

    /// Bring a deleted character back, re-claiming its names. Fails when one was taken since.
    pub fn restore_character(&self, id: &str) -> Result<Vec<SidePatch>> {
        let mut c = self.characters.get(id).ok_or_else(|| BibleError::Unknown { kind: "character", id: id.into() })?.clone();
        if c.retired_at_revision.is_none() {
            return invalid(format!("character {id} is not deleted"));
        }
        if c.merged_into.is_some() {
            return invalid(format!("character {id} was merged: undo the merge instead"));
        }
        c.retired_at_revision = None;
        let mut edit = Edit::new(self);
        if let (Some(base), Some(episode)) = (&c.overrides, &c.scope) {
            let shared_name = self.live_character(base)?.name.clone();
            if c.inherits_name == Some(true) {
                c.name = shared_name;
            }
            self.reject_second_override(
                self.characters.values().map(|o| (o.id.as_str(), &o.scope, &o.overrides, o.retired_at_revision)),
                base,
                episode,
            )?;
        } else {
            for (key, row) in self.alias_rows_for(&c)? {
                edit.put(T_ALIAS, &key, &row)?;
            }
        }
        edit.put(T_CHARACTER, id, &c)?;
        Ok(edit.finish())
    }

    pub(crate) fn shared_character(&self, id: &str) -> Result<&Character> {
        let c = self.live_character(id)?;
        if c.scope.is_some() {
            return invalid(format!("{id} is an episode sheet: names and aliases belong to the shared sheet"));
        }
        Ok(c)
    }

    /// A new location, fact or relation (see [`Bible::create_character`] for characters).
    pub fn create_location(&self, l: Location) -> Result<Vec<SidePatch>> {
        self.create_entry(l)
    }

    pub fn create_relation(&self, r: Relation) -> Result<Vec<SidePatch>> {
        self.create_entry(r)
    }

    /// A new fact. A machine-made fact (`ai_suggested`, `extracted`, `imported`) can only enter as a
    /// proposal, hypothesis or to-verify: canonical is refused until [`Bible::promote`].
    pub fn create_fact(&self, f: Fact) -> Result<Vec<SidePatch>> {
        if f.scope.is_some() || f.overrides.is_some() {
            return invalid("an episode fact is created with override_fact");
        }
        self.create_entry(f)
    }

    fn create_entry<T: Entry>(&self, entry: T) -> Result<Vec<SidePatch>> {
        if T::find(self, entry.id()).is_some() {
            return Err(BibleError::Duplicate { kind: T::KIND, id: entry.id().into() });
        }
        if entry.retired().is_some() {
            return invalid(format!("a new {} starts live", T::KIND));
        }
        entry.validate(self)?;
        let mut edit = Edit::new(self);
        edit.put(T::TABLE, entry.id(), &entry)?;
        Ok(edit.finish())
    }

    /// Change the editable fields of a live location, relation or fact; see [`Bible::update_character`].
    pub fn update_location(&self, id: &str, f: impl FnOnce(&mut Location)) -> Result<Vec<SidePatch>> {
        self.update_entry(id, f)
    }

    pub fn update_relation(&self, id: &str, f: impl FnOnce(&mut Relation)) -> Result<Vec<SidePatch>> {
        self.update_entry(id, f)
    }

    pub fn update_fact(&self, id: &str, f: impl FnOnce(&mut Fact)) -> Result<Vec<SidePatch>> {
        self.update_entry(id, f)
    }

    /// Edit description, goals, voice, arcs or `extra` of a live character. Anything else (name, aliases,
    /// status, deletion, merge) has its own action: the closure changing it is refused.
    pub fn update_character(&self, id: &str, f: impl FnOnce(&mut Character)) -> Result<Vec<SidePatch>> {
        self.update_entry(id, f)
    }

    fn update_entry<T: Entry>(&self, id: &str, f: impl FnOnce(&mut T)) -> Result<Vec<SidePatch>> {
        let before = self.live::<T>(id)?;
        let mut after = before.clone();
        f(&mut after);
        let (a, b) = (serde_json::to_value(before)?, serde_json::to_value(&after)?);
        let (Value::Object(a), Value::Object(b)) = (a, b) else { return invalid("entry rows are objects") };
        let keys: HashSet<&String> = a.keys().chain(b.keys()).collect();
        if let Some(k) = keys.into_iter().find(|k| !T::EDITABLE.contains(&k.as_str()) && a.get(*k) != b.get(*k)) {
            return invalid(format!("{k} of a {} is changed by its own action, not by update", T::KIND));
        }
        after.validate(self)?;
        let mut edit = Edit::new(self);
        edit.put(T::TABLE, id, &after)?;
        Ok(edit.finish())
    }

    fn live<T: Entry>(&self, id: &str) -> Result<&T> {
        match T::find(self, id) {
            None => Err(BibleError::Unknown { kind: T::KIND, id: id.into() }),
            Some(e) if e.retired().is_some() => Err(BibleError::Retired { kind: T::KIND, id: id.into() }),
            Some(e) => Ok(e),
        }
    }

    /// Delete a location, relation or fact logically (`at_revision` is the revision the action sits on).
    /// Characters have [`Bible::delete_character`].
    pub fn retire(&self, kind: EntryKind, id: &str, at_revision: i64) -> Result<Vec<SidePatch>> {
        match kind {
            EntryKind::Character => invalid("use delete_character"),
            EntryKind::Location => self.set_retired::<Location>(id, Some(at_revision)),
            EntryKind::Relation => self.set_retired::<Relation>(id, Some(at_revision)),
            EntryKind::Fact => self.set_retired::<Fact>(id, Some(at_revision)),
        }
    }

    /// Bring a deleted location, relation or fact back.
    pub fn restore(&self, kind: EntryKind, id: &str) -> Result<Vec<SidePatch>> {
        match kind {
            EntryKind::Character => invalid("use restore_character"),
            EntryKind::Location => self.set_retired::<Location>(id, None),
            EntryKind::Relation => self.set_retired::<Relation>(id, None),
            EntryKind::Fact => {
                if let Some(Fact { overrides: Some(base), scope: Some(episode), .. }) = self.facts.get(id) {
                    let rows = self.facts.values().map(|o| (o.id.as_str(), &o.scope, &o.overrides, o.retired_at_revision));
                    self.reject_second_override(rows, base, episode)?;
                }
                self.set_retired::<Fact>(id, None)
            }
        }
    }

    fn set_retired<T: Entry>(&self, id: &str, at: Option<i64>) -> Result<Vec<SidePatch>> {
        let mut e = T::find(self, id).ok_or_else(|| BibleError::Unknown { kind: T::KIND, id: id.into() })?.clone();
        if e.retired().is_some() == at.is_some() {
            return invalid(format!("{} {id} is already {}", T::KIND, if at.is_some() { "deleted" } else { "live" }));
        }
        e.set_retired(at);
        if at.is_none() {
            e.validate(self)?;
        }
        let mut edit = Edit::new(self);
        edit.put(T::TABLE, id, &e)?;
        Ok(edit.finish())
    }

    /// Move an entry to hypothesis, to-verify or obsolete. Canonical is not reachable from here.
    pub fn set_status(&self, kind: EntryKind, id: &str, to: CanonStatus) -> Result<Vec<SidePatch>> {
        match kind {
            EntryKind::Character => self.change_status::<Character>(id, to),
            EntryKind::Location => self.change_status::<Location>(id, to),
            EntryKind::Relation => self.change_status::<Relation>(id, to),
            EntryKind::Fact => self.change_status::<Fact>(id, to),
        }
    }

    fn change_status<T: Entry>(&self, id: &str, to: CanonStatus) -> Result<Vec<SidePatch>> {
        let mut e = self.live::<T>(id)?.clone();
        let from = e.standing().status;
        if to == CanonStatus::Canonical {
            return Err(BibleError::NeedsHumanConfirmation("canonical status is set by promote, with a human confirmation".into()));
        }
        if !transition_allowed(from, to) {
            return Err(BibleError::IllegalTransition { from, to });
        }
        let s = e.standing_mut();
        s.status = to;
        s.confirmed_by = None;
        let mut edit = Edit::new(self);
        edit.put(T::TABLE, id, &e)?;
        Ok(edit.finish())
    }

    /// Promote an entry to canon on a person's say-so. The only way to reach `Canonical` besides creating a
    /// manual entry; it records who confirmed.
    pub fn promote(&self, kind: EntryKind, id: &str, by: &HumanConfirmation) -> Result<Vec<SidePatch>> {
        match kind {
            EntryKind::Character => self.promote_entry::<Character>(id, by),
            EntryKind::Location => self.promote_entry::<Location>(id, by),
            EntryKind::Relation => self.promote_entry::<Relation>(id, by),
            EntryKind::Fact => self.promote_entry::<Fact>(id, by),
        }
    }

    fn promote_entry<T: Entry>(&self, id: &str, by: &HumanConfirmation) -> Result<Vec<SidePatch>> {
        let mut e = self.live::<T>(id)?.clone();
        if e.standing().status == CanonStatus::Canonical {
            return Ok(Vec::new());
        }
        let s = e.standing_mut();
        s.status = CanonStatus::Canonical;
        s.confirmed_by = Some(by.actor.clone());
        e.validate(self)?;
        let mut edit = Edit::new(self);
        edit.put(T::TABLE, id, &e)?;
        Ok(edit.finish())
    }

    /// An episode sheet for a shared character: a copy the closure adjusts, kept next to the shared sheet
    /// (DATA-006). It claims no names; cues keep resolving to the shared sheet.
    pub fn override_character(&self, base_id: &str, episode: &str, new_id: &str, f: impl FnOnce(&mut Character)) -> Result<Vec<SidePatch>> {
        let shared_key = alias_key(&self.shared_character(base_id)?.name).ok();
        let mut c = self.shared_character(base_id)?.clone();
        c.inherits_name = Some(true);
        f(&mut c);
        let same_name = alias_key(&c.name).ok() == shared_key;
        c.inherits_name = if same_name { c.inherits_name.or(Some(true)) } else { Some(false) };
        c.id = new_id.to_string();
        c.scope = Some(episode.to_string());
        c.overrides = Some(base_id.to_string());
        c.retired_at_revision = None;
        c.merged_into = None;
        c.merge_record = None;
        self.reject_second_override(
            self.characters.values().map(|o| (o.id.as_str(), &o.scope, &o.overrides, o.retired_at_revision)),
            base_id,
            episode,
        )?;
        self.create_override(c)
    }

    /// Give a live episode sheet an explicit name of its own: it stops following the shared name.
    pub fn set_episode_name(&self, sheet_id: &str, name: &str) -> Result<Vec<SidePatch>> {
        let mut c = self.episode_sheet(sheet_id)?.clone();
        c.name = clean_display(name);
        c.inherits_name = Some(false);
        c.validate(self)?;
        let mut edit = Edit::new(self);
        edit.put(T_CHARACTER, sheet_id, &c)?;
        Ok(edit.finish())
    }

    /// Mark an episode sheet as inheriting the shared name (its name becomes the shared one) or not (the
    /// current name is kept, as a deliberate one).
    pub fn set_name_inheritance(&self, sheet_id: &str, inherits: bool) -> Result<Vec<SidePatch>> {
        let mut c = self.episode_sheet(sheet_id)?.clone();
        if inherits {
            let base = c.overrides.clone().unwrap_or_default();
            c.name = self.live_character(&base)?.name.clone();
        }
        c.inherits_name = Some(inherits);
        c.validate(self)?;
        let mut edit = Edit::new(self);
        edit.put(T_CHARACTER, sheet_id, &c)?;
        Ok(edit.finish())
    }

    fn episode_sheet(&self, id: &str) -> Result<&Character> {
        let c = self.live_character(id)?;
        if c.scope.is_none() {
            return invalid(format!("{id} is a shared sheet, not an episode sheet"));
        }
        Ok(c)
    }

    /// An episode value for a shared fact; the shared fact stays as it was.
    pub fn override_fact(&self, base_id: &str, episode: &str, new_id: &str, f: impl FnOnce(&mut Fact)) -> Result<Vec<SidePatch>> {
        let mut x = self.live::<Fact>(base_id)?.clone();
        if x.scope.is_some() {
            return invalid(format!("{base_id} is already an episode fact"));
        }
        f(&mut x);
        x.id = new_id.to_string();
        x.scope = Some(episode.to_string());
        x.overrides = Some(base_id.to_string());
        x.retired_at_revision = None;
        self.reject_second_override(self.facts.values().map(|o| (o.id.as_str(), &o.scope, &o.overrides, o.retired_at_revision)), base_id, episode)?;
        self.create_override(x)
    }

    fn create_override<T: Entry>(&self, entry: T) -> Result<Vec<SidePatch>> {
        if T::find(self, entry.id()).is_some() {
            return Err(BibleError::Duplicate { kind: T::KIND, id: entry.id().into() });
        }
        entry.validate(self)?;
        let mut edit = Edit::new(self);
        edit.put(T::TABLE, entry.id(), &entry)?;
        Ok(edit.finish())
    }

    fn reject_second_override<'a>(
        &self,
        rows: impl Iterator<Item = (&'a str, &'a Option<String>, &'a Option<String>, Option<i64>)>,
        base: &str,
        episode: &str,
    ) -> Result<()> {
        for (id, scope, overrides, retired) in rows {
            if retired.is_none() && overrides.as_deref() == Some(base) && scope.as_deref() == Some(episode) {
                return invalid(format!("{base} is already overridden in {episode} by {id}"));
            }
        }
        Ok(())
    }
}
