//! Merging two characters without losing a reference, and undoing the merge later (DATA-007).
//!
//! The absorbed sheet is kept as a deleted row that records what moved. Its names now resolve to the
//! survivor, so cues in the script need no edit.

use scriptcraft_doc::Script;
use storycraft_project::SidePatch;

use crate::alias::alias_key;
use crate::error::{BibleError, Result, invalid};
use crate::model::*;
use crate::state::{Bible, Edit};

#[derive(Clone, Debug)]
pub struct MergePreview {
    pub keep: String,
    pub absorb: String,
    /// Names and aliases of the absorbed character that now resolve to the survivor.
    pub names_moved: Vec<String>,
    pub relations: Vec<String>,
    pub facts: Vec<String>,
    /// Scenes (by index) where both characters have cues: worth a look before merging.
    pub shared_scenes: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct MergePlan {
    pub preview: MergePreview,
    pub patches: Vec<SidePatch>,
}

#[derive(Clone, Debug)]
pub struct UnmergePlan {
    pub patches: Vec<SidePatch>,
    /// What could not be moved back because it changed since the merge, with the reason.
    pub skipped: Vec<String>,
}

impl Bible {
    /// Plan merging `absorb` into `keep`. `script`, when given, fills the preview's shared scenes.
    pub fn plan_merge(&self, keep: &str, absorb: &str, at_revision: i64, script: Option<&Script>) -> Result<MergePlan> {
        if keep == absorb {
            return invalid("a character cannot be merged into itself");
        }
        let survivor = self.shared_character(keep)?.clone();
        let mut gone = self.shared_character(absorb)?.clone();
        if self.characters.values().any(|o| o.overrides.as_deref() == Some(absorb) && o.retired_at_revision.is_none()) {
            return invalid(format!("episode sheets still override {absorb}: delete them before merging"));
        }

        let mut edit = Edit::new(self);
        let mut record = MergeRecord::default();
        let mut survivor_keys: Vec<String> = Vec::new();
        for n in std::iter::once(&survivor.name).chain(&survivor.aliases) {
            survivor_keys.push(alias_key(n)?);
        }
        let mut survivor_next = survivor.clone();
        let mut names_moved = Vec::new();
        for display in std::iter::once(&gone.name).chain(&gone.aliases) {
            let key = alias_key(display)?;
            if !self.alias_row(&key).is_some_and(|r| r.character_id == absorb) {
                continue;
            }
            edit.put(T_ALIAS, &key, &AliasRow { character_id: keep.into(), alias: display.clone(), primary: false })?;
            record.alias_keys.push(key.clone());
            names_moved.push(display.clone());
            if !survivor_keys.contains(&key) {
                survivor_keys.push(key);
                survivor_next.aliases.push(display.clone());
                record.added_aliases.push(display.clone());
            }
        }

        let (mut relations, mut facts) = (Vec::new(), Vec::new());
        for r in self.relations.values() {
            let (from, to) = (r.from.kind == EntityKind::Character && r.from.id == absorb, r.to.kind == EntityKind::Character && r.to.id == absorb);
            if from || to {
                let mut moved = r.clone();
                if from {
                    moved.from.id = keep.into();
                }
                if to {
                    moved.to.id = keep.into();
                }
                edit.put(T_RELATION, &r.id, &moved)?;
                record.relations.push(RelationMove { id: r.id.clone(), from, to });
                relations.push(r.id.clone());
            }
        }
        for f in self.facts.values().filter(|f| f.subject.kind == EntityKind::Character && f.subject.id == absorb) {
            let mut moved = f.clone();
            moved.subject.id = keep.into();
            edit.put(T_FACT, &f.id, &moved)?;
            record.facts.push(f.id.clone());
            facts.push(f.id.clone());
        }

        let shared_scenes = match script {
            Some(s) => {
                let theirs = self.cue_scenes(s, absorb);
                self.cue_scenes(s, keep).keys().filter(|i| theirs.contains_key(i)).copied().collect()
            }
            None => Vec::new(),
        };
        gone.retired_at_revision = Some(at_revision);
        gone.merged_into = Some(keep.into());
        gone.merge_record = Some(record);
        edit.put(T_CHARACTER, absorb, &gone)?;
        edit.put(T_CHARACTER, keep, &survivor_next)?;
        let preview = MergePreview { keep: keep.into(), absorb: absorb.into(), names_moved, relations, facts, shared_scenes };
        Ok(MergePlan { preview, patches: edit.finish() })
    }

    /// Plan undoing the merge of `absorb`, from the record the merge left on it. Works in a later session.
    pub fn plan_unmerge(&self, absorb: &str) -> Result<UnmergePlan> {
        let gone = self.characters.get(absorb).ok_or_else(|| BibleError::Unknown { kind: "character", id: absorb.into() })?;
        let (Some(keep), Some(record)) = (&gone.merged_into, &gone.merge_record) else {
            return invalid(format!("character {absorb} was not merged"));
        };
        let mut survivor = self.live_character(keep)?.clone();
        let mut restored = gone.clone();
        restored.retired_at_revision = None;
        restored.merged_into = None;
        restored.merge_record = None;

        let (mut edit, mut skipped) = (Edit::new(self), Vec::new());
        let own_key = alias_key(&gone.name)?;
        let survivor_key = alias_key(&survivor.name)?;
        for key in &record.alias_keys {
            if *key == survivor_key {
                if *key == own_key {
                    return Err(BibleError::AliasTaken { alias: gone.name.clone(), owner: keep.clone() });
                }
                skipped.push(format!("name {key} is now the reference name of {keep}"));
                restored.aliases.retain(|a| alias_key(a).is_ok_and(|k| k != *key));
                continue;
            }
            match self.alias_row(key).filter(|r| r.character_id == *keep) {
                Some(row) => edit.put(T_ALIAS, key, &AliasRow { character_id: absorb.into(), alias: row.alias.clone(), primary: *key == own_key })?,
                None if *key == own_key => {
                    return Err(match self.alias_row(key) {
                        Some(r) => BibleError::AliasTaken { alias: gone.name.clone(), owner: r.character_id.clone() },
                        None => BibleError::NameMissing { alias: gone.name.clone() },
                    });
                }
                None => {
                    skipped.push(format!("name {key} no longer points at {keep}"));
                    restored.aliases.retain(|a| alias_key(a).is_ok_and(|k| k != *key));
                }
            }
        }
        let added: Vec<String> = record.added_aliases.iter().filter_map(|a| alias_key(a).ok()).collect();
        survivor.aliases.retain(|a| alias_key(a).is_ok_and(|k| !added.contains(&k)));
        for m in &record.relations {
            let Some(r) = self.relations.get(&m.id) else {
                skipped.push(format!("relation {} is gone", m.id));
                continue;
            };
            let mut back = r.clone();
            for (moved, end, label) in [(m.from, &mut back.from, "start"), (m.to, &mut back.to, "end")] {
                if !moved {
                    continue;
                }
                if end.id == *keep {
                    end.id = absorb.into();
                } else {
                    skipped.push(format!("relation {} no longer {label}s at {keep}", m.id));
                }
            }
            edit.put(T_RELATION, &m.id, &back)?;
        }
        for id in &record.facts {
            match self.facts.get(id).filter(|f| f.subject.id == *keep) {
                Some(f) => {
                    edit.put(T_FACT, id, &Fact { subject: EntityRef::character(absorb), ..f.clone() })?;
                    let later = self.facts.values().filter(|o| o.overrides.as_deref() == Some(id) && o.subject.id == *keep);
                    for o in later.filter(|o| !record.facts.contains(&o.id)) {
                        edit.put(T_FACT, &o.id, &Fact { subject: EntityRef::character(absorb), ..o.clone() })?;
                    }
                }
                None => skipped.push(format!("fact {id} no longer belongs to {keep}")),
            }
        }
        edit.put(T_CHARACTER, keep, &survivor)?;
        edit.put(T_CHARACTER, absorb, &restored)?;
        Ok(UnmergePlan { patches: edit.finish(), skipped })
    }
}
