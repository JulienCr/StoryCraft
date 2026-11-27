//! Composite actions: one user intention that edits the script and several stores.
//!
//! An action only plans (a pure function of the script and the stores); the session applies the
//! plan as one undoable transaction.

use scriptcraft_doc::Script;
use serde_json::{Value, json};

use crate::model::{Conflict, Patch, StoryState};
use crate::session::{Phase, block_index, script_text, sha};

#[derive(Clone, Debug, PartialEq)]
pub enum ScriptStep {
    ReplaceAll {
        find: String,
        with: String,
    },
    ReplaceRange {
        block: String,
        start: usize,
        end: usize,
        with: String,
    },
    /// Typing-like: coalesces with a running typing step unless a group closed it.
    InsertText {
        block: String,
        at: usize,
        text: String,
    },
    DeleteScene {
        heading: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub script_steps: Vec<ScriptStep>,
    pub patches: Vec<Patch>,
    /// What the author is shown before confirming.
    pub impacts: Vec<String>,
    /// The plan only applies to the script it was made from.
    pub base_sha: String,
}

#[derive(Debug, PartialEq)]
pub struct Applied {
    pub steps: usize,
    pub patches: usize,
}

#[derive(Debug, PartialEq)]
pub enum ActionError {
    /// The script changed between the preview and the apply.
    StalePlan,
    /// A store row changed between the preview and the apply.
    Conflict(Conflict),
    Invalid(String),
    Step(String),
    Injected(Phase),
    Panicked,
}

pub trait StoryCraftAction {
    fn label(&self) -> &'static str;
    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError>;
}

fn base(script: &Script) -> String {
    sha(&script_text(script))
}

fn row(state: &StoryState, table: &str, id: &str) -> Result<Value, ActionError> {
    state.get(table, id).cloned().ok_or_else(|| ActionError::Invalid(format!("no {table}/{id}")))
}

/// Where a byte range ends up after every `find` in `text` becomes `with`; `true` when an
/// occurrence cuts the range, so no new position can be claimed.
fn remap(text: &str, find: &str, with: &str, (s, e): (usize, usize)) -> ((usize, usize), bool) {
    let d = with.len() as isize - find.len() as isize;
    let occ: Vec<(usize, usize)> = text.match_indices(find).map(|(a, _)| (a, a + find.len())).collect();
    let shift = |pos: usize| occ.iter().filter(|(_, b)| *b <= pos).count() as isize * d;
    let cut = occ.iter().any(|&(a, b)| a < e && b > s && !(a >= s && b <= e));
    (((s as isize + shift(s)) as usize, (e as isize + shift(e)) as usize), cut)
}

/// Rename a character: the cues and mentions in the script, the bible entry and its aliases, and
/// the notes anchored in the touched paragraphs.
pub struct RenameCharacter {
    pub character: String,
    pub new_name: String,
}

impl StoryCraftAction for RenameCharacter {
    fn label(&self) -> &'static str {
        "Rename character"
    }

    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError> {
        let ch = row(state, "characters", &self.character)?;
        let old = ch["name"].as_str().unwrap_or_default().to_string();
        if old.is_empty() || self.new_name.is_empty() || old == self.new_name {
            return Err(ActionError::Invalid("nothing to rename".into()));
        }
        let mut passes = vec![(old.to_uppercase(), self.new_name.to_uppercase())];
        if old != old.to_uppercase() {
            passes.push((old.clone(), self.new_name.clone()));
        }
        let mut patches = Vec::new();
        let mut aliases: Vec<Value> = ch["aliases"].as_array().cloned().unwrap_or_default();
        aliases.push(json!(old));
        patches.push(state.patch("characters", &self.character, Some(json!({"name": self.new_name, "aliases": aliases}))));
        let mut hits = 0;
        for note_id in state.ids("notes") {
            let mut n = row(state, "notes", &note_id)?;
            let Some(i) = n["block"].as_str().and_then(|b| block_index(script, b).ok()) else { continue };
            let mut text = script.paras[i].text.clone();
            let mut range = (n["start"].as_u64().unwrap_or(0) as usize, n["end"].as_u64().unwrap_or(0) as usize);
            let mut cut = false;
            for (find, with) in &passes {
                hits += text.matches(find.as_str()).count();
                let (r, c) = remap(&text, find, with, range);
                (range, cut) = (r, cut || c);
                text = text.replace(find.as_str(), with);
            }
            if text == script.paras[i].text {
                continue;
            }
            n["start"] = json!(range.0);
            n["end"] = json!(range.1);
            n["quote"] = json!(text.get(range.0..range.1).unwrap_or(""));
            n["status"] = json!(if cut { "ambiguous" } else { "resolved" });
            patches.push(state.patch("notes", &note_id, Some(n)));
        }
        let steps = passes.iter().map(|(f, w)| ScriptStep::ReplaceAll { find: f.clone(), with: w.clone() }).collect();
        Ok(Plan {
            script_steps: steps,
            patches,
            impacts: vec![format!("{hits} occurrences in anchored paragraphs"), format!("{old} kept as an alias")],
            base_sha: base(script),
        })
    }
}

/// Delete a scene: its paragraphs and its scene card. Notes anchored in it are not patched: their
/// status is derived from the registry.
pub struct DeleteScene {
    pub heading: String,
}

impl StoryCraftAction for DeleteScene {
    fn label(&self) -> &'static str {
        "Delete scene"
    }

    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError> {
        block_index(script, &self.heading).map_err(ActionError::Invalid)?;
        let mut patches = Vec::new();
        if state.get("cards", &self.heading).is_some() {
            patches.push(state.patch("cards", &self.heading, None));
        }
        Ok(Plan {
            script_steps: vec![ScriptStep::DeleteScene { heading: self.heading.clone() }],
            patches,
            impacts: vec!["scene card removed".into()],
            base_sha: base(script),
        })
    }
}

/// Accept an AI proposal: the text change, a canon fact, and the proposal's own status.
pub struct AcceptProposal {
    pub proposal: String,
}

impl StoryCraftAction for AcceptProposal {
    fn label(&self) -> &'static str {
        "Accept proposal"
    }

    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError> {
        let mut p = row(state, "proposals", &self.proposal)?;
        if p["status"] != "pending" {
            return Err(ActionError::Invalid("proposal is not pending".into()));
        }
        let block = p["block"].as_str().unwrap_or_default().to_string();
        let (start, end) = (p["start"].as_u64().unwrap_or(0) as usize, p["end"].as_u64().unwrap_or(0) as usize);
        let i = block_index(script, &block).map_err(ActionError::Invalid)?;
        if script.paras[i].text.get(start..end) != p["expect"].as_str() {
            return Err(ActionError::Invalid("stale proposal: the passage changed".into()));
        }
        let with = p["with"].as_str().unwrap_or_default().to_string();
        let fact = p["fact"].clone();
        p["status"] = json!("accepted");
        let mut patches = vec![state.patch("proposals", &self.proposal, Some(p))];
        if let Some(id) = fact["id"].as_str() {
            patches.push(state.patch("facts", id, Some(json!({"text": fact["text"], "status": "canonical", "source": self.proposal}))));
        }
        Ok(Plan {
            script_steps: vec![ScriptStep::ReplaceRange { block, start, end, with }],
            patches,
            impacts: vec!["one passage rewritten".into()],
            base_sha: base(script),
        })
    }
}
