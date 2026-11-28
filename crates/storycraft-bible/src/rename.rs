//! Renaming a character (DATA-007): a preview of every occurrence in the script, false positives flagged,
//! then one action made of the bible patches and the script edits.

use std::collections::BTreeMap;

use scriptcraft_doc::{Element, Pos, Script};
use storycraft_project::SidePatch;
use unicode_normalization::UnicodeNormalization;

use crate::alias::{alias_key, clean_display};
use crate::error::{BibleError, Result, invalid};
use crate::model::*;
use crate::script::{cue_name_range, excerpt, find_words, scene_of_paras, scene_ref_of};
use crate::state::{Bible, Edit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OccurrenceKind {
    Cue,
    Action,
    Dialogue,
    Parenthetical,
}

/// Why a mention may not be the character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suspicion {
    /// Written in lower case while the name is capitalized: probably the common word ("rose", "will").
    LowercaseWord,
    /// Glued to another word by a hyphen: probably a different name ("Marc-Antoine").
    HyphenCompound,
    /// The text continues into the longer name of another character ("Marie Dubois").
    LongerName { character_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub para: usize,
    /// Byte range in the paragraph text.
    pub start: usize,
    pub end: usize,
    pub kind: OccurrenceKind,
    pub scene_index: Option<usize>,
    pub scene: Option<SceneRef>,
    /// The text that matched.
    pub text: String,
    pub context: String,
    pub suspicion: Option<Suspicion>,
    /// Whether the plan rewrites it: certain ones by default, suspects only when asked.
    pub apply: bool,
    pub replacement: String,
}

#[derive(Clone, Debug, Default)]
pub struct RenameRequest {
    pub new_name: String,
    /// Keep the old name as an alias, so a cue or a mention left behind still resolves.
    pub keep_old_as_alias: bool,
    /// Per-occurrence decision, keyed by `(para, start)`, over the default.
    pub toggles: BTreeMap<(usize, usize), bool>,
}

#[derive(Clone, Debug)]
pub struct RenamePreview {
    pub character_id: String,
    pub old_name: String,
    pub new_name: String,
    pub occurrences: Vec<Occurrence>,
}

impl RenamePreview {
    pub fn applied(&self) -> impl Iterator<Item = &Occurrence> {
        self.occurrences.iter().filter(|o| o.apply)
    }
    pub fn suspects(&self) -> impl Iterator<Item = &Occurrence> {
        self.occurrences.iter().filter(|o| o.suspicion.is_some())
    }
}

/// One replacement in the script. `expected` is checked before anything is touched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub para: usize,
    pub start: usize,
    pub end: usize,
    pub expected: String,
    pub replacement: String,
}

/// An episode sheet the rename did not touch because it carries its own name (DATA-006).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkippedSheet {
    pub sheet_id: String,
    /// The episode the sheet belongs to.
    pub scope: String,
    /// The name the sheet keeps.
    pub name: String,
}

/// Everything one rename changes. Run the edits as one editor group and save the patches with it.
#[derive(Clone, Debug)]
pub struct RenamePlan {
    pub preview: RenamePreview,
    pub patches: Vec<SidePatch>,
    pub edits: Vec<TextEdit>,
    /// Episode sheets that override the name and are left as they are: the author decides.
    pub skipped_sheets: Vec<SkippedSheet>,
}

/// Apply `edits` to a script, last first so earlier offsets stay valid. Refuses, touching nothing, when
/// the script no longer holds the expected text at an edit (the plan is stale).
pub fn apply_text_edits(script: &mut Script, edits: &[TextEdit]) -> Result<()> {
    for e in edits {
        let found = script.paras.get(e.para).and_then(|p| p.text.get(e.start..e.end));
        if found != Some(e.expected.as_str()) {
            return invalid(format!("the script changed since the rename was planned (paragraph {})", e.para));
        }
    }
    check_sizes(script, edits)?;
    let mut ordered: Vec<&TextEdit> = edits.iter().collect();
    ordered.sort_by_key(|e| std::cmp::Reverse((e.para, e.start)));
    for e in ordered {
        let style = script.paras[e.para].style_before(e.end);
        script.delete_range(Pos::new(e.para, e.start), Pos::new(e.para, e.end));
        script.insert_styled(Pos::new(e.para, e.start), &e.replacement, style).map_err(|err| BibleError::Invalid(err.to_string()))?;
    }
    Ok(())
}

/// Refuse edits that would push a paragraph past the document limit, which would truncate a name silently.
fn check_sizes(script: &Script, edits: &[TextEdit]) -> Result<()> {
    let mut delta: BTreeMap<usize, isize> = BTreeMap::new();
    for e in edits {
        *delta.entry(e.para).or_default() += e.replacement.len() as isize - (e.end - e.start) as isize;
    }
    for (para, d) in delta {
        let len = script.paras.get(para).map_or(0, |p| p.text.len());
        if len.saturating_add_signed(d) > scriptcraft_doc::MAX_PARA_BYTES {
            return invalid(format!("the rename would make paragraph {para} longer than the document allows"));
        }
    }
    Ok(())
}

fn restyle(hit: &str, new_name: &str) -> String {
    let letters: Vec<char> = hit.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return new_name.to_uppercase();
    }
    match (hit.chars().next(), new_name.chars().next()) {
        (Some(h), Some(n)) if h.is_lowercase() && n.is_uppercase() => n.to_lowercase().chain(new_name.chars().skip(1)).collect(),
        _ => new_name.to_string(),
    }
}

/// Whether the text around a hit of `old_key` spells `key`, a longer name that holds `old_key` as whole words.
fn inside_longer_name(key: &str, old_key: &str, head: &str, rest: &str) -> bool {
    key.match_indices(old_key).any(|(i, _)| {
        let (before, after) = (&key[..i], &key[i + old_key.len()..]);
        (before.is_empty() || before.ends_with(' '))
            && (after.is_empty() || after.starts_with(' '))
            && key.len() > old_key.len()
            && head.ends_with(before)
            && rest.starts_with(&key[i..])
    })
}

impl Bible {
    fn suspicion_of(&self, text: &str, start: usize, end: usize, owner: &str, old_key: &str, old_name: &str) -> Option<Suspicion> {
        let hit = &text[start..end];
        if old_name.chars().next().is_some_and(char::is_uppercase) && hit.chars().next().is_some_and(char::is_lowercase) {
            return Some(Suspicion::LowercaseWord);
        }
        let before = text[..start].chars().rev().take(2).collect::<Vec<_>>();
        let after = text[end..].chars().take(2).collect::<Vec<_>>();
        let glued = |c: &[char]| c.first() == Some(&'-') && c.get(1).is_some_and(|x| x.is_alphanumeric());
        if glued(&before) || glued(&after) {
            return Some(Suspicion::HyphenCompound);
        }
        let upper_nfc = |s: &str| s.nfc().collect::<String>().to_uppercase();
        let (head, rest) = (upper_nfc(&text[..start]), upper_nfc(&text[start..]));
        self.aliases
            .iter()
            .find(|(key, row)| row.character_id != owner && inside_longer_name(key, old_key, &head, &rest))
            .map(|(_, row)| Suspicion::LongerName { character_id: row.character_id.clone() })
    }

    /// The occurrences of the current name of `id` in `script`: its cues, and its mentions in action,
    /// dialogue and parentheticals. Scene headings are left alone: a place named after a person is not one.
    fn occurrences_of(&self, id: &str, script: &Script, new_name: &str, toggles: &BTreeMap<(usize, usize), bool>) -> Result<Vec<Occurrence>> {
        let c = self.live_character(id)?;
        let old_key = alias_key(&c.name)?;
        let scenes = scene_of_paras(script);
        let mut out = Vec::new();
        for (para, p) in script.paras.iter().enumerate() {
            let kind = match p.element {
                Element::Character => OccurrenceKind::Cue,
                Element::Action => OccurrenceKind::Action,
                Element::Dialogue => OccurrenceKind::Dialogue,
                Element::Parenthetical => OccurrenceKind::Parenthetical,
                _ => continue,
            };
            let hits: Vec<(usize, usize)> = if kind == OccurrenceKind::Cue {
                cue_name_range(&p.text).filter(|(s, e)| alias_key(&p.text[*s..*e]).is_ok_and(|k| k == old_key)).into_iter().collect()
            } else {
                find_words(&p.text, &c.name)
            };
            for (start, end) in hits {
                let suspicion = if kind == OccurrenceKind::Cue { None } else { self.suspicion_of(&p.text, start, end, id, &old_key, &c.name) };
                let apply = toggles.get(&(para, start)).copied().unwrap_or(suspicion.is_none());
                let text = p.text[start..end].to_string();
                let scene_index = scenes[para];
                out.push(Occurrence {
                    para,
                    start,
                    end,
                    kind,
                    scene_index,
                    scene: scene_index.and_then(|i| scene_ref_of(script, i)),
                    replacement: if kind == OccurrenceKind::Cue { new_name.to_uppercase() } else { restyle(&text, new_name) },
                    text,
                    context: excerpt(&p.text),
                    suspicion,
                    apply,
                });
            }
        }
        Ok(out)
    }

    /// Plan renaming `id`: the preview, the bible patches (name, alias rows) and the script edits.
    pub fn plan_rename(&self, id: &str, script: &Script, req: &RenameRequest) -> Result<RenamePlan> {
        let mut c = self.shared_character(id)?.clone();
        let shared = c.clone();
        let new_name = clean_display(&req.new_name);
        let (old_name, old_key, new_key) = (c.name.clone(), alias_key(&c.name)?, alias_key(&new_name)?);
        if new_name == old_name {
            return invalid("the new name is the current name");
        }
        if let Some(other) = self.alias_row(&new_key).filter(|r| r.character_id != id) {
            return Err(BibleError::AliasTaken { alias: new_name, owner: other.character_id.clone() });
        }

        let occurrences = self.occurrences_of(id, script, &new_name, &req.toggles)?;
        let edits = occurrences
            .iter()
            .filter(|o| o.apply)
            .map(|o| TextEdit { para: o.para, start: o.start, end: o.end, expected: o.text.clone(), replacement: o.replacement.clone() })
            .collect::<Vec<TextEdit>>();
        check_sizes(script, &edits)?;

        let alias_update = |aliases: &mut Vec<String>| {
            aliases.retain(|a| alias_key(a).ok().as_deref() != Some(new_key.as_str()));
            if req.keep_old_as_alias && old_key != new_key {
                aliases.push(old_name.clone());
            }
        };
        alias_update(&mut c.aliases);
        c.name = new_name.clone();
        let mut edit = Edit::new(self);
        edit.put(T_ALIAS, &new_key, &AliasRow { character_id: id.into(), alias: new_name.clone(), primary: true })?;
        if old_key != new_key {
            if req.keep_old_as_alias {
                edit.put(T_ALIAS, &old_key, &AliasRow { character_id: id.into(), alias: old_name.clone(), primary: false })?;
            } else {
                edit.remove(T_ALIAS, &old_key);
            }
        }
        edit.put(T_CHARACTER, id, &c)?;
        // Episode sheets copy the name: follow it where it was inherited, report where it was overridden.
        let mut skipped_sheets = Vec::new();
        let mut sheets: Vec<&Character> =
            self.characters.values().filter(|s| s.retired_at_revision.is_none() && s.overrides.as_deref() == Some(id) && s.scope.is_some()).collect();
        sheets.sort_by(|a, b| a.id.cmp(&b.id));
        for sheet in sheets {
            if sheet.inherits_name_from(&shared) {
                let mut own = sheet.clone();
                own.name = new_name.clone();
                own.inherits_name = Some(true);
                alias_update(&mut own.aliases);
                edit.put(T_CHARACTER, &own.id, &own)?;
            } else {
                skipped_sheets.push(SkippedSheet {
                    sheet_id: sheet.id.clone(),
                    scope: sheet.scope.clone().unwrap_or_default(),
                    name: sheet.name.clone(),
                });
            }
        }
        Ok(RenamePlan {
            preview: RenamePreview { character_id: id.into(), old_name, new_name, occurrences },
            patches: edit.finish(),
            edits,
            skipped_sheets,
        })
    }
}
