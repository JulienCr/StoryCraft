//! One undo stack for the script and the StoryCraft stores.
//!
//! The stack is a port of `scriptcraft-engine`'s `Session` history (whole-`Script` snapshots,
//! typing coalescing, a 500-step cap) plus two additions: an entry may carry a [`SideEffect`], and
//! a group of edits is recorded as a single entry. `tests/differential.rs` checks the port against
//! the real `Session`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use scriptcraft_doc::{Pos, Script};
use sha2::{Digest, Sha256};

use crate::actions::{ActionError, Applied, Plan, ScriptStep, StoryCraftAction};
use crate::identity::Registry;
use crate::model::{Conflict, Patch, StoryState, inverse_all};
use crate::project::{ProjectDb, SaveError, SaveFault};

pub const UNDO_LIMIT: usize = 500;

/// What an undo step also changed outside the script.
#[derive(Clone, Debug, PartialEq)]
pub struct SideEffect {
    pub forward: Vec<Patch>,
    pub inverse: Vec<Patch>,
}

#[derive(Clone)]
struct Entry {
    script: Script,
    label: &'static str,
    side: Option<Arc<SideEffect>>,
}

struct Group {
    pre: Script,
}

#[derive(Debug, PartialEq)]
pub enum UndoError {
    /// A row the step wrote was changed since: nothing moved.
    Conflict(Conflict),
}

/// Where a test makes an action fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    AfterScriptStep(usize),
    BeforeSide,
    AfterSide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
    Error,
    Panic,
}

pub struct StorySession {
    pub script: Script,
    pub state: StoryState,
    pub registry: Registry,
    pub fault: Option<(Phase, FaultKind)>,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    typing_open: bool,
    group: Option<Group>,
    revision: i64,
    saved_sha: String,
}

pub fn script_text(s: &Script) -> String {
    s.paras.iter().map(|p| format!("{:?}|{}", p.element, p.text)).collect::<Vec<_>>().join("\n")
}

pub fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

impl StorySession {
    pub fn new(script: Script, state: StoryState, revision: i64) -> Self {
        let saved_sha = sha(&script_text(&script));
        StorySession {
            script,
            state,
            registry: Registry::default(),
            fault: None,
            undo: Vec::new(),
            redo: Vec::new(),
            typing_open: false,
            group: None,
            revision,
            saved_sha,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.last().map(|e| e.label)
    }

    pub fn revision(&self) -> i64 {
        self.revision
    }

    /// A command that edits the script, like `Session::run` on a mutating command.
    pub fn edit(&mut self, label: &'static str, typing: bool, f: impl FnOnce(&mut Script) -> Result<(), String>) -> Result<(), String> {
        let coalesce = typing && self.typing_open;
        if !typing {
            self.typing_open = false;
        }
        let old = self.script.clone();
        let r = catch_unwind(AssertUnwindSafe(|| f(&mut self.script))).unwrap_or_else(|_| Err("internal error".into()));
        if let Err(e) = r {
            self.script = old;
            return Err(e);
        }
        if self.script == old {
            return Ok(());
        }
        let _ = self.script.normalize();
        if self.group.is_none() {
            self.registry.follow(&old, &self.script);
            if !coalesce {
                self.undo.push(Entry { script: old, label, side: None });
                if self.undo.len() > UNDO_LIMIT {
                    self.undo.remove(0);
                }
            }
        }
        self.typing_open = typing;
        if self.group.is_none() {
            self.redo.clear();
        }
        Ok(())
    }

    /// A command that does not edit (a caret move): it still ends a typing run.
    pub fn non_mutating(&mut self) {
        self.typing_open = false;
    }

    pub fn undo(&mut self) -> Result<bool, UndoError> {
        let Some(e) = self.undo.pop() else { return Ok(false) };
        if let Some(side) = &e.side
            && let Err(c) = self.state.apply(&side.inverse, false)
        {
            self.undo.push(e);
            return Err(UndoError::Conflict(c));
        }
        let before = std::mem::replace(&mut self.script, e.script);
        self.registry.follow(&before, &self.script);
        self.redo.push(Entry { script: before, label: e.label, side: e.side });
        self.typing_open = false;
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool, UndoError> {
        let Some(e) = self.redo.pop() else { return Ok(false) };
        if let Some(side) = &e.side
            && let Err(c) = self.state.apply(&side.forward, false)
        {
            self.redo.push(e);
            return Err(UndoError::Conflict(c));
        }
        let before = std::mem::replace(&mut self.script, e.script);
        self.registry.follow(&before, &self.script);
        self.undo.push(Entry { script: before, label: e.label, side: e.side });
        self.typing_open = false;
        Ok(true)
    }

    /// Start recording edits as one undo step: the typing run ends, no entry is pushed until commit.
    fn begin_group(&mut self) {
        self.typing_open = false;
        self.group = Some(Group { pre: self.script.clone() });
    }

    fn commit_group(&mut self, label: &'static str, side: SideEffect) {
        let Some(g) = self.group.take() else { return };
        self.registry.follow(&g.pre, &self.script);
        self.undo.push(Entry { script: g.pre, label, side: Some(Arc::new(side)) });
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.typing_open = false;
    }

    fn abort_group(&mut self) {
        if let Some(g) = self.group.take() {
            self.script = g.pre;
        }
        self.typing_open = false;
    }

    pub fn preview(&self, a: &dyn StoryCraftAction) -> Result<Plan, ActionError> {
        a.plan(&self.script, &self.state)
    }

    /// Plan and apply: every store changes, or none does; one undo step.
    pub fn apply(&mut self, a: &dyn StoryCraftAction) -> Result<Applied, ActionError> {
        let plan = self.preview(a)?;
        self.apply_plan(plan, a.label())
    }

    pub fn apply_plan(&mut self, plan: Plan, label: &'static str) -> Result<Applied, ActionError> {
        if sha(&script_text(&self.script)) != plan.base_sha {
            return Err(ActionError::StalePlan);
        }
        self.begin_group();
        let mut side_applied = false;
        let run = catch_unwind(AssertUnwindSafe(|| self.run_plan(&plan, &mut side_applied)));
        let err = match run {
            Ok(Ok(())) => {
                let inverse = inverse_all(&plan.patches);
                self.commit_group(label, SideEffect { forward: plan.patches.clone(), inverse });
                return Ok(Applied { steps: plan.script_steps.len(), patches: plan.patches.len() });
            }
            Ok(Err(e)) => e,
            Err(_) => ActionError::Panicked,
        };
        if side_applied {
            let _ = self.state.apply(&inverse_all(&plan.patches), false);
        }
        self.abort_group();
        Err(err)
    }

    fn run_plan(&mut self, plan: &Plan, side_applied: &mut bool) -> Result<(), ActionError> {
        for (i, step) in plan.script_steps.iter().enumerate() {
            self.exec(step)?;
            self.probe(Phase::AfterScriptStep(i))?;
        }
        self.probe(Phase::BeforeSide)?;
        self.state.apply(&plan.patches, false).map_err(ActionError::Conflict)?;
        *side_applied = true;
        self.probe(Phase::AfterSide)
    }

    fn probe(&self, at: Phase) -> Result<(), ActionError> {
        match self.fault {
            Some((p, FaultKind::Error)) if p == at => Err(ActionError::Injected(at)),
            Some((p, FaultKind::Panic)) if p == at => panic!("injected panic at {at:?}"),
            _ => Ok(()),
        }
    }

    fn exec(&mut self, step: &ScriptStep) -> Result<(), ActionError> {
        let r = match step {
            ScriptStep::ReplaceAll { find, with } => self.edit("Replace All", false, |s| {
                replace_all(s, find, with);
                Ok(())
            }),
            ScriptStep::ReplaceRange { block, start, end, with } => self.edit("Replace", false, |s| {
                let i = block_index(s, block)?;
                s.delete_range(Pos::new(i, *start), Pos::new(i, *end));
                s.insert_text(Pos::new(i, *start), with).map(|_| ()).map_err(|e| e.to_string())
            }),
            ScriptStep::InsertText { block, at, text } => self.edit("Type Text", true, |s| {
                let i = block_index(s, block)?;
                s.insert_text(Pos::new(i, *at), text).map(|_| ()).map_err(|e| e.to_string())
            }),
            ScriptStep::DeleteScene { heading } => self.edit("Delete scene", false, |s| {
                let i = block_index(s, heading)?;
                let end = s.scenes().into_iter().find(|sc| sc.para == i).map(|sc| sc.end).ok_or("not a scene heading")?;
                s.paras.drain(i..end);
                Ok(())
            }),
        };
        r.map_err(ActionError::Step)
    }

    /// True when the script or a store differs from the last checkpoint.
    pub fn needs_save(&self) -> bool {
        sha(&script_text(&self.script)) != self.saved_sha || !self.state.pending().is_empty()
    }

    /// Write a checkpoint: the script text and the net change of the stores since the last one.
    pub fn save(&mut self, db: &mut ProjectDb, fault: Option<SaveFault>) -> Result<i64, SaveError> {
        let text = script_text(&self.script);
        let pending = self.state.pending();
        let rev = db.save(self.revision, &text, &pending, fault)?;
        self.revision = rev;
        self.state.mark_checkpoint();
        self.saved_sha = sha(&text);
        Ok(rev)
    }
}

pub fn block_index(s: &Script, id: &str) -> Result<usize, String> {
    s.paras.iter().position(|p| p.bookmark.as_deref() == Some(id)).ok_or_else(|| format!("no block {id}"))
}

/// Replace every occurrence, case-sensitive, like `edit.replaceAll` with `matchCase`.
pub fn replace_all(s: &mut Script, find: &str, with: &str) -> usize {
    let mut count = 0;
    for i in 0..s.paras.len() {
        let mut at = 0;
        while let Some(a) = s.paras[i].text.get(at..).and_then(|t| t.find(find)).map(|o| o + at) {
            let b = a + find.len();
            s.delete_range(Pos::new(i, a), Pos::new(i, b));
            let Ok(end) = s.insert_text(Pos::new(i, a), with) else { break };
            at = end.off.max(a + 1);
            count += 1;
        }
    }
    count
}
