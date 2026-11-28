//! Reading the bible: who is in a scene, where a character appears, facts, relations, contradictions.
//! Cues are resolved through the alias rows, so a merged or aliased name finds its character.

use std::collections::BTreeMap;

use scriptcraft_doc::{Element, Script, character_name};

use crate::alias::{alias_key, clean_display};
use crate::model::*;
use crate::script::{scene_index_of, scene_of_paras, scene_ref_of};
use crate::state::Bible;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastMember {
    pub character_id: String,
    pub cues: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneCast {
    pub scene_index: usize,
    pub scene: Option<SceneRef>,
    /// In order of first cue.
    pub characters: Vec<CastMember>,
    /// Cue names that match no character of the bible.
    pub unresolved_cues: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneAppearance {
    pub scene_index: usize,
    pub scene: Option<SceneRef>,
    pub cues: usize,
}

/// Two canonical facts that cannot both hold: shown with both of their sources.
#[derive(Clone, Debug)]
pub struct Contradiction<'a> {
    pub first: &'a Fact,
    pub second: &'a Fact,
    /// The stretch of story time on which both claim to hold.
    pub overlap: Window,
}

/// A bible entry pointing at a scene the script no longer has (DATA-003: shown, never rewired).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DanglingSceneRef {
    pub table: &'static str,
    pub entry_id: String,
    pub scene: SceneRef,
}

fn norm(s: &str) -> String {
    clean_display(s).to_lowercase()
}

impl Bible {
    /// The live character a name or alias belongs to.
    pub fn resolve_name(&self, name: &str) -> Option<&Character> {
        let row = self.alias_row(&alias_key(name).ok()?)?;
        self.characters.get(&row.character_id).filter(|c| c.retired_at_revision.is_none())
    }

    /// The character a script cue (`"MARC (V.O.)"`) speaks for.
    pub fn resolve_cue(&self, cue: &str) -> Option<&Character> {
        self.resolve_name(&character_name(cue))
    }

    /// Cues per scene index for one character.
    pub(crate) fn cue_scenes(&self, script: &Script, id: &str) -> BTreeMap<usize, usize> {
        let scenes = scene_of_paras(script);
        let mut out = BTreeMap::new();
        for (i, p) in script.paras.iter().enumerate().filter(|(_, p)| p.element == Element::Character) {
            if let (Some(scene), Some(c)) = (scenes[i], self.resolve_cue(&p.text))
                && c.id == id
            {
                *out.entry(scene).or_insert(0) += 1;
            }
        }
        out
    }

    /// The cast of scene `scene_index`: who has a cue in it.
    pub fn scene_cast(&self, script: &Script, scene_index: usize) -> Option<SceneCast> {
        let scenes = scene_of_paras(script);
        scenes.iter().flatten().any(|s| *s == scene_index).then_some(())?;
        let mut cast = SceneCast { scene_index, scene: scene_ref_of(script, scene_index), characters: Vec::new(), unresolved_cues: Vec::new() };
        for p in script.paras.iter().enumerate().filter(|(i, p)| p.element == Element::Character && scenes[*i] == Some(scene_index)).map(|(_, p)| p) {
            match self.resolve_cue(&p.text) {
                Some(c) => match cast.characters.iter_mut().find(|m| m.character_id == c.id) {
                    Some(m) => m.cues += 1,
                    None => cast.characters.push(CastMember { character_id: c.id.clone(), cues: 1 }),
                },
                None => {
                    let name = character_name(&p.text);
                    if !name.is_empty() && !cast.unresolved_cues.contains(&name) {
                        cast.unresolved_cues.push(name);
                    }
                }
            }
        }
        Some(cast)
    }

    /// The cast of the scene whose heading block id is `scene`.
    pub fn characters_in_scene(&self, script: &Script, scene: &SceneRef) -> Option<SceneCast> {
        self.scene_cast(script, scene_index_of(script, scene)?)
    }

    /// Every scene where `id` has a cue, in script order.
    pub fn scenes_of_character(&self, script: &Script, id: &str) -> Vec<SceneAppearance> {
        self.cue_scenes(script, id)
            .into_iter()
            .map(|(scene_index, cues)| SceneAppearance { scene_index, scene: scene_ref_of(script, scene_index), cues })
            .collect()
    }

    /// The sheet of `id` as `scope` (an episode id) sees it: the episode's own sheet when it has one,
    /// else the shared sheet, which an episode sheet never erases (DATA-006).
    pub fn effective_character(&self, id: &str, scope: Option<&str>) -> Option<&Character> {
        let shared = self.characters.get(id).filter(|c| c.retired_at_revision.is_none())?;
        scope
            .and_then(|s| {
                self.characters
                    .values()
                    .find(|c| c.retired_at_revision.is_none() && c.overrides.as_deref() == Some(id) && c.scope.as_deref() == Some(s))
            })
            .or(Some(shared))
    }

    /// The live facts `scope` sees: shared facts, replaced by the episode's own version where it has one.
    pub fn effective_facts(&self, scope: Option<&str>) -> Vec<&Fact> {
        let replaced = |shared: &Fact| {
            scope.is_some_and(|s| self.facts().any(|f| f.overrides.as_deref() == Some(shared.id.as_str()) && f.scope.as_deref() == Some(s)))
        };
        self.facts().filter(|f| if f.scope.is_none() { !replaced(f) } else { f.scope.as_deref() == scope }).collect()
    }

    pub fn facts_by_subject(&self, subject: &EntityRef, scope: Option<&str>) -> Vec<&Fact> {
        self.effective_facts(scope).into_iter().filter(|f| f.subject == *subject).collect()
    }

    /// The live relations that start or end at `entity`.
    pub fn relations_of(&self, entity: &EntityRef) -> Vec<&Relation> {
        self.relations().filter(|r| r.from == *entity || r.to == *entity).collect()
    }

    /// Canonical facts of one subject and predicate that disagree on the value while their time windows
    /// overlap. Both facts come back whole, sources included, for the author to arbitrate (DATA-041).
    pub fn contradictions(&self, scope: Option<&str>) -> Vec<Contradiction<'_>> {
        let canon: Vec<&Fact> = self
            .effective_facts(scope)
            .into_iter()
            .filter(|f| f.standing.status == CanonStatus::Canonical && f.standing.validate().is_ok())
            .collect();
        let mut out = Vec::new();
        for (i, a) in canon.iter().enumerate() {
            for b in &canon[i + 1..] {
                if a.subject != b.subject || norm(&a.predicate) != norm(&b.predicate) || norm(&a.value) == norm(&b.value) {
                    continue;
                }
                if let Some(overlap) = a.temporality.window().overlap(&b.temporality.window()) {
                    let (first, second) = if a.id <= b.id { (*a, *b) } else { (*b, *a) };
                    out.push(Contradiction { first, second, overlap });
                }
            }
        }
        out
    }

    /// Entries whose source scene is not in `script`.
    pub fn dangling_scene_refs(&self, script: &Script) -> Vec<DanglingSceneRef> {
        let gone = |s: &Source| s.scene.clone().filter(|r| scene_index_of(script, r).is_none());
        let facts = self.facts().filter_map(|f| gone(&f.source).map(|scene| DanglingSceneRef { table: T_FACT, entry_id: f.id.clone(), scene }));
        let relations =
            self.relations().filter_map(|r| gone(&r.source).map(|scene| DanglingSceneRef { table: T_RELATION, entry_id: r.id.clone(), scene }));
        facts.chain(relations).collect()
    }

    /// Rows that disagree with each other: alias rows without their character, relations or facts
    /// pointing at an entity that is gone. Meant for a "links to check" list, not for refusing a load.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (key, row) in &self.aliases {
            let live = self.characters.get(&row.character_id).is_some_and(|c| c.retired_at_revision.is_none());
            if !live {
                out.push(format!("alias {key} points at {}, which is deleted or missing", row.character_id));
            }
        }
        for c in self.characters() {
            for n in std::iter::once(&c.name).chain(&c.aliases) {
                if alias_key(n).ok().and_then(|k| self.alias_row(&k)).is_none_or(|r| r.character_id != c.id) {
                    out.push(format!("name {n:?} of {} has no alias row", c.id));
                }
            }
        }
        let forged = |s: &Standing| s.status == CanonStatus::Canonical && s.validate().is_err();
        for id in self.facts().filter(|f| forged(&f.standing)).map(|f| &f.id).chain(self.relations().filter(|r| forged(&r.standing)).map(|r| &r.id)) {
            out.push(format!("{id} is canonical without a human confirmation"));
        }
        for r in self.relations() {
            for end in [&r.from, &r.to] {
                if !self.entity_is_live(end) {
                    out.push(format!("relation {} points at {}, which is deleted or missing", r.id, end.id));
                }
            }
        }
        for f in self.facts().filter(|f| !self.entity_is_live(&f.subject)) {
            out.push(format!("fact {} is about {}, which is deleted or missing", f.id, f.subject.id));
        }
        out
    }
}
