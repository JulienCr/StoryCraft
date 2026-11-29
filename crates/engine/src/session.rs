//! The editing session: script, selection, undo history, layout cache, file path.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;

use scriptcraft_doc::{BlockId, Element, Pos, Script};
use scriptcraft_layout::Layout;
use serde::Serialize;
use serde_json::Value;
use storycraft_identity::{Cause, Event, Identity, SceneId};

use crate::{CmdError, Registry};

/// The same paragraphs in another order: identical neighbours moved past each other differ by
/// identity only, and the ids must follow the move.
fn ids_permuted(a: &Script, b: &Script) -> bool {
    if a.paras.len() != b.paras.len() || a.paras.iter().zip(&b.paras).all(|(x, y)| x.id == y.id) {
        return false;
    }
    let ids = |s: &Script| s.paras.iter().map(|p| p.id).collect::<Option<std::collections::HashSet<BlockId>>>();
    matches!((ids(a), ids(b)), (Some(x), Some(y)) if x.len() == a.paras.len() && x == y)
}

/// Most undo steps kept.
const UNDO_LIMIT: usize = 500;

/// A selection: `anchor` stays, `focus` moves (the caret).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Selection {
    pub anchor: Pos,
    pub focus: Pos,
}

impl Selection {
    pub const fn caret(p: Pos) -> Self {
        Selection { anchor: p, focus: p }
    }
    pub fn is_caret(&self) -> bool {
        self.anchor == self.focus
    }
    /// (start, end).
    pub fn ordered(&self) -> (Pos, Pos) {
        if self.anchor <= self.focus { (self.anchor, self.focus) } else { (self.focus, self.anchor) }
    }
}

/// What an undo step also changed outside the script (StoryCraft stores). The engine only carries it.
pub type SideEffect = Arc<dyn std::any::Any + Send + Sync>;

/// Applies the side effect of an undo step when history moves. A refusal leaves the history and
/// the script where they were.
pub trait SideEffects: Send {
    fn revert(&mut self, effect: &SideEffect) -> Result<(), String>;
    fn reapply(&mut self, effect: &SideEffect) -> Result<(), String>;
}

/// Why [`Session::group`] did not commit.
#[derive(Debug, PartialEq, Eq)]
pub enum GroupError<E> {
    /// Another group is open: groups do not nest.
    Open,
    /// The closure failed; the script is as it was.
    Failed(E),
    /// The closure panicked; the script is as it was.
    Panicked,
    /// A step with side effects cannot be recorded while collaboration is on (ADR-004, #47).
    Collaboration,
}

#[derive(Clone)]
struct Snapshot {
    script: Script,
    sel: Selection,
    label: &'static str,
    side: Option<SideEffect>,
}

/// The state a group started from.
struct Group {
    script: Script,
    sel: Selection,
    dirty: bool,
}

/// One open script and everything needed to edit it.
pub struct Session {
    pub script: Script,
    pub sel: Selection,
    pub registry: Arc<Registry>,
    /// Where the script was opened from / saved to.
    pub path: Option<PathBuf>,
    /// Changed since the last open or save.
    pub dirty: bool,
    /// The last status message (for the status bar).
    pub status: String,
    /// The column the caret keeps while moving up and down (points).
    pub goal_x: Option<f32>,
    /// The SmartType popup was dismissed for this paragraph (Escape); reset when typing.
    pub suggest_dismissed: bool,
    /// Style for the next typed text, set by Bold/Italic/Underline with no selection.
    pub pending_style: Option<scriptcraft_doc::Style>,
    /// Words Spelling ignores in this session (lowercase).
    pub ignored_words: std::collections::BTreeSet<String>,
    /// The user's own dictionary (lowercase); the app loads and saves it.
    pub user_words: std::collections::BTreeSet<String>,
    /// The application's spell-check language, used while the script sets none (see `cmd::spell::language`).
    pub app_spell_lang: String,
    /// The last multi-paragraph copy: the text put on the clipboard and the paragraphs, so
    /// pasting it back keeps every element, style and flag.
    pub clip: Option<(String, Vec<scriptcraft_doc::Para>)>,
    /// Applies the side effect of an undo step; set while a StoryCraft project is open.
    pub side_effects: Option<Box<dyn SideEffects>>,
    history: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Steps dropped from the oldest end, so a position taken earlier can still be found.
    pruned: usize,
    group: Option<Group>,
    typing_open: bool,
    layout: Option<Arc<Layout>>,
    /// Speed view: the page view shows one continuous page (reports still use real pages).
    pub speed: bool,
    speed_layout: Option<Arc<Layout>>,
    /// Counts changes to the script (anything that drops the layout cache), for caches keyed
    /// on the script's state.
    revision: u64,
    /// Real-time collaboration (off unless hosting or joined).
    pub collab: crate::collab::Collab,
    /// Who is writing: the author of tracked changes (the app sets it from its preferences).
    pub author: String,
    /// The Fountain file the script came from: what the next save patches (ADR-002).
    pub source: Option<crate::fountain_file::Source>,
    /// An open or save waiting for the author's answer; the app shows a dialog for it.
    pub pending: Option<crate::fountain_file::Pending>,
    /// Where originals are kept before a lossy save; `None` = a folder next to the file.
    pub pristine_dir: Option<PathBuf>,
    /// Block and scene identity of the open script (ADR-001); see `storycraft-identity`.
    pub(crate) identity: Identity,
    /// The `.storycraft` project this script is saved into, if any.
    #[cfg(not(target_arch = "wasm32"))]
    pub project: Option<crate::project_file::ProjectLink>,
    /// The app's data folder: where a project's autosave goes (never inside the project).
    pub autosave_dir: Option<PathBuf>,
}

impl Session {
    pub fn new(script: Script) -> Self {
        let mut s = Session {
            script,
            sel: Selection::default(),
            registry: Arc::new(crate::cmd::registry()),
            path: None,
            dirty: false,
            status: String::new(),
            goal_x: None,
            suggest_dismissed: false,
            pending_style: None,
            ignored_words: Default::default(),
            user_words: Default::default(),
            app_spell_lang: String::new(),
            clip: None,
            side_effects: None,
            history: Vec::new(),
            redo: Vec::new(),
            pruned: 0,
            group: None,
            typing_open: false,
            layout: None,
            speed: false,
            speed_layout: None,
            revision: 0,
            collab: Default::default(),
            author: String::new(),
            source: None,
            pending: None,
            pristine_dir: None,
            identity: Identity::new(),
            #[cfg(not(target_arch = "wasm32"))]
            project: None,
            autosave_dir: None,
        };
        let _ = s.script.normalize();
        s.identity.open(&mut s.script);
        s
    }

    /// The sample screenplay.
    pub fn sample() -> Self {
        Session::new(crate::sample::script())
    }

    /// Replace the whole script (open, new): history is cleared, and a project that was open is
    /// closed cleanly first.
    pub fn replace_script(&mut self, script: Script) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.project.is_some()
            && let Err(why) = self.close_project(!self.dirty)
        {
            self.status = why;
        }
        self.reset_script(script);
    }

    /// [`Session::replace_script`] for the same project: the document is reloaded, the project stays.
    pub(crate) fn reset_script(&mut self, script: Script) {
        self.script = script;
        let _ = self.script.normalize();
        self.identity.open(&mut self.script);
        self.sel = Selection::default();
        self.history.clear();
        self.redo.clear();
        self.group = None;
        self.typing_open = false;
        self.invalidate();
        self.dirty = false;
        self.goal_x = None;
        self.pending_style = None;
        self.source = None;
        self.pending = None;
    }

    /// The pagination of the current script (cached until the next change).
    pub fn layout(&mut self) -> Arc<Layout> {
        if let Some(l) = &self.layout {
            return l.clone();
        }
        let l = Arc::new(scriptcraft_layout::layout(&self.script));
        self.layout = Some(l.clone());
        l
    }

    /// The layout the page view shows: real pages, or one continuous page in speed view.
    /// Caret movement follows it.
    pub fn view_layout(&mut self) -> Arc<Layout> {
        if !self.speed {
            return self.layout();
        }
        if let Some(l) = &self.speed_layout {
            return l.clone();
        }
        let l = Arc::new(scriptcraft_layout::layout_with(&self.script, scriptcraft_layout::Mode::Speed));
        self.speed_layout = Some(l.clone());
        l
    }

    /// Drop the cached layout (after changing the script directly).
    pub fn invalidate(&mut self) {
        self.layout = None;
        self.speed_layout = None;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Changes so far (increases whenever the script may have changed).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The caret paragraph's element.
    pub fn element(&self) -> Element {
        self.script.para(self.sel.focus.para).map_or(Element::Action, |p| p.element)
    }

    /// Keep the selection on existing text.
    pub fn clamp_selection(&mut self) {
        self.sel.anchor = self.script.clamp(self.sel.anchor);
        self.sel.focus = self.script.clamp(self.sel.focus);
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }
    /// How many steps Undo can revert.
    pub fn undo_depth(&self) -> usize {
        self.history.len()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// The label of the step Undo would revert.
    pub fn undo_label(&self) -> Option<&'static str> {
        self.history.last().map(|s| s.label)
    }

    /// Rewrite every undo and redo snapshot (collaboration rebases them onto remote changes) and
    /// keep at most `cap` undo steps.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn rebase_history(&mut self, cap: usize, f: &mut dyn FnMut(&Script) -> Script) {
        debug_assert!(
            self.history.iter().chain(&self.redo).all(|s| s.side.is_none()),
            "collaboration is refused on projects whose history carries side effects"
        );
        if self.history.len() > cap {
            let drop = self.history.len() - cap;
            self.history.drain(..drop);
            self.pruned += drop;
        }
        for snap in self.history.iter_mut().chain(self.redo.iter_mut()) {
            snap.script = f(&snap.script);
            snap.sel.anchor = snap.script.clamp(snap.sel.anchor);
            snap.sel.focus = snap.script.clamp(snap.sel.focus);
        }
        self.typing_open = false;
    }

    /// Undo steps kept right now.
    #[cfg(test)]
    pub(crate) fn history_len(&self) -> usize {
        self.history.len()
    }

    /// A position in the history that survives the oldest steps being dropped at the cap: pass
    /// it back as `from` to `squash_history` and `rollback_history`.
    pub(crate) fn history_mark(&self) -> usize {
        self.pruned + self.history.len()
    }

    /// Push an undo step, dropping the oldest past the cap.
    fn push_step(&mut self, snap: Snapshot) {
        self.history.push(snap);
        if self.history.len() > UNDO_LIMIT {
            self.history.remove(0);
            self.pruned += 1;
        }
    }

    /// Merge the undo steps recorded since `from` (a `history_mark`) into one (the oldest), named `label`.
    pub(crate) fn squash_history(&mut self, from: usize, label: &'static str) {
        let from = from.saturating_sub(self.pruned);
        if self.history.len() > from {
            self.history.truncate(from + 1);
            if let Some(s) = self.history.last_mut() {
                s.label = label;
            }
        }
    }

    /// Go back to the state before the steps recorded since `from`, dropping them (no redo).
    pub(crate) fn rollback_history(&mut self, from: usize) {
        let from = from.saturating_sub(self.pruned);
        if let Some(snap) = self.history.get(from).cloned() {
            self.history.truncate(from);
            let mut cur = std::mem::replace(&mut self.script, snap.script);
            self.identity.complete(&mut cur, &mut self.script, Cause::History);
            self.sel = snap.sel;
            self.after_change();
        }
    }

    pub fn undo(&mut self) -> bool {
        if self.refuse_in_group() {
            return false;
        }
        let Some(snap) = self.history.pop() else { return false };
        if !self.move_side(&snap.side, false) {
            self.history.push(snap);
            return false;
        }
        let mut cur = Snapshot { script: std::mem::replace(&mut self.script, snap.script), sel: self.sel, label: snap.label, side: snap.side };
        self.identity.complete(&mut cur.script, &mut self.script, Cause::History);
        self.redo.push(cur);
        self.sel = snap.sel;
        self.after_change();
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.refuse_in_group() {
            return false;
        }
        let Some(snap) = self.redo.pop() else { return false };
        if !self.move_side(&snap.side, true) {
            self.redo.push(snap);
            return false;
        }
        let mut cur = Snapshot { script: std::mem::replace(&mut self.script, snap.script), sel: self.sel, label: snap.label, side: snap.side };
        self.identity.complete(&mut cur.script, &mut self.script, Cause::History);
        self.history.push(cur);
        self.sel = snap.sel;
        self.after_change();
        true
    }

    /// History cannot move while a group is open: its steps are not on the stack yet.
    fn refuse_in_group(&mut self) -> bool {
        let open = self.group.is_some();
        if open {
            self.status = "an action is in progress".into();
        }
        open
    }

    /// Run the side effect of a step before the script moves, the only part that can refuse.
    /// A step that carries an effect with no hook to run it is refused: moving the script alone
    /// would leave the stores behind.
    fn move_side(&mut self, side: &Option<SideEffect>, forward: bool) -> bool {
        let Some(effect) = side else { return true };
        let Some(hook) = self.side_effects.as_mut() else {
            self.status = "this step changed project data that is not open".into();
            return false;
        };
        match if forward { hook.reapply(effect) } else { hook.revert(effect) } {
            Ok(()) => true,
            Err(why) => {
                self.status = why;
                false
            }
        }
    }

    /// Record the commands run from here to `commit_group` as one undo step. They leave no step of
    /// their own, the identity registry is not told until the commit, and the typing run in
    /// progress ends. Returns `false`, changing nothing, when a group is already open.
    pub fn begin_group(&mut self) -> bool {
        if self.group.is_some() {
            return false;
        }
        self.typing_open = false;
        self.group = Some(Group { script: self.script.clone(), sel: self.sel, dirty: self.dirty });
        true
    }

    /// Close the group as one step carrying `side`, even when the script did not change. A step
    /// with a side effect is refused, and the group aborted, while collaboration is on (#47).
    pub fn commit_group(&mut self, label: &'static str, side: Option<SideEffect>) {
        if side.is_some() && self.collab.active() {
            self.abort_group();
            self.status = "project data cannot change while collaboration is on".into();
            return;
        }
        let Some(mut g) = self.group.take() else { return };
        self.identity.complete(&mut g.script, &mut self.script, Cause::Command);
        self.clamp_selection();
        self.push_step(Snapshot { script: g.script, sel: g.sel, label, side });
        self.redo.clear();
        self.typing_open = false;
        self.invalidate();
        self.dirty = true;
    }

    /// Drop the group and put the script, selection and dirty flag back as `begin_group` found
    /// them. The registry never saw the group, so it records nothing.
    pub fn abort_group(&mut self) {
        let Some(g) = self.group.take() else { return };
        self.script = g.script;
        self.sel = g.sel;
        self.dirty = g.dirty;
        self.typing_open = false;
        self.invalidate();
        self.clamp_selection();
    }

    /// Run `f` as one undo step carrying the side effect it returns. An error or a panic aborts
    /// the group. Side effects `f` applied outside the engine are for the caller to undo.
    pub fn group<T, E>(
        &mut self,
        label: &'static str,
        f: impl FnOnce(&mut Session) -> Result<(T, Option<SideEffect>), E>,
    ) -> Result<T, GroupError<E>> {
        if !self.begin_group() {
            return Err(GroupError::Open);
        }
        match catch_unwind(AssertUnwindSafe(|| f(self))) {
            Ok(Ok((out, side))) => {
                if side.is_some() && self.collab.active() {
                    self.abort_group();
                    self.status = "project data cannot change while collaboration is on".into();
                    return Err(GroupError::Collaboration);
                }
                self.commit_group(label, side);
                Ok(out)
            }
            Ok(Err(e)) => {
                self.abort_group();
                Err(GroupError::Failed(e))
            }
            Err(_) => {
                self.abort_group();
                Err(GroupError::Panicked)
            }
        }
    }

    fn after_change(&mut self) {
        self.typing_open = false;
        self.invalidate();
        self.dirty = true;
        self.clamp_selection();
    }

    /// The id of the paragraph at `pos`.
    pub fn block_id_at(&self, pos: Pos) -> Option<BlockId> {
        self.script.block_id(pos.para)
    }

    /// The start of the paragraph that has `id` (a scan: do not call it per keystroke).
    pub fn resolve(&self, id: BlockId) -> Option<Pos> {
        storycraft_identity::resolve(&self.script, id).map(|p| Pos::new(p, 0))
    }

    /// The scene paragraph `para` belongs to; `None` before the first heading.
    pub fn scene_id_of(&self, para: usize) -> Option<SceneId> {
        storycraft_identity::scene_id_of(&self.script, para)
    }

    /// The identity journal of the open script: creations, splits, merges, retirements and what
    /// needs attention.
    pub fn identity_events(&self) -> &[Event] {
        self.identity.events()
    }

    /// Give the live blocks `ids` new ids and retire the old ones (a restored block whose text
    /// changed cannot take back an id the project store retired). Returns (old, new) pairs.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn renew_block_ids(&mut self, ids: &[BlockId]) -> Vec<(BlockId, BlockId)> {
        let mut renewed = Vec::new();
        for &old_id in ids {
            let Some(k) = self.script.paras.iter().position(|p| p.id == Some(old_id)) else { continue };
            // The registry would hand the retired id straight back to a paragraph with the same
            // text: the old copy gets a character no paragraph has.
            let mut old = self.script.clone();
            old.paras[k].text.push('\u{0}');
            let mut new = self.script.clone();
            new.paras[k].id = None;
            self.identity.complete(&mut old, &mut new, Cause::Command);
            if let Some(fresh) = new.paras[k].id {
                self.script.paras[k].id = Some(fresh);
                renewed.push((old_id, fresh));
            }
        }
        self.invalidate();
        renewed
    }

    /// The saved revision of the open project (it moves with every save).
    pub fn project_revision(&self) -> Option<i64> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.project.as_ref().map(crate::project_file::ProjectLink::revision);
        #[cfg(target_arch = "wasm32")]
        None
    }

    /// The folder of the open project.
    pub fn project_root(&self) -> Option<PathBuf> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.project.as_ref().map(crate::project_file::ProjectLink::root);
        #[cfg(target_arch = "wasm32")]
        None
    }

    /// The id of the document open in the project.
    pub fn project_doc(&self) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.project.as_ref().map(crate::project_file::ProjectLink::doc_id);
        #[cfg(target_arch = "wasm32")]
        None
    }

    /// An autosave found at open is waiting for the author's answer.
    pub fn project_offer_pending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.project.as_ref().is_some_and(|l| l.autosave_offer().is_some());
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// A `.storycraft` project is open (always false in the browser build).
    pub fn has_project(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.project.is_some();
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// The ordered block list, tombstones and ambiguities a project store saves with the text.
    pub fn identity_mapping(&self) -> storycraft_identity::Mapping {
        self.identity.export_mapping(&self.script)
    }

    /// [`Session::identity_mapping`] for another script that carries ids (the file as it reads back).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn identity_mapping_for(&self, script: &Script) -> storycraft_identity::Mapping {
        self.identity.export_mapping(script)
    }

    /// Run a command by id. Parameters are hostile: commands validate them and return errors.
    /// A command that fails (or, as a last resort, panics) leaves the script as it was.
    pub fn run(&mut self, id: &str, params: &Value) -> Result<Value, CmdError> {
        let reg = self.registry.clone();
        let Some(spec) = reg.get(id) else { return Err(CmdError::Unknown(id.to_string())) };
        if let Some(why) = (spec.enabled)(self) {
            return Err(CmdError::Disabled(format!("{id}: {why}")));
        }
        let history_cmd = matches!(id, "edit.undo" | "edit.redo");
        // Dictation runs other commands and merges their undo steps into one itself.
        let self_managed = id == "dictation.insert";
        let typing = id == "text.insert";
        // Consecutive typing is one undo step; anything else in between ends it.
        let coalesce = typing && self.typing_open;
        if !typing {
            self.typing_open = false;
        }
        if !matches!(id, "caret.up" | "caret.down") {
            self.goal_x = None;
        }
        if !id.starts_with("format.") && id != "text.insert" && id != "edit.paste" {
            self.pending_style = None;
        }
        if id.starts_with("text.") || id.starts_with("element.") {
            self.suggest_dismissed = false;
        }
        let before = (spec.mutates && !history_cmd && !self_managed).then(|| (self.script.clone(), self.sel));
        let result = catch_unwind(AssertUnwindSafe(|| (spec.run)(self, params)));
        let result = match result {
            Ok(r) => r,
            Err(_) => Err(CmdError::Failed(format!("{id}: internal error (the script was restored)"))),
        };
        self.clamp_selection();
        let Some((mut old, old_sel)) = before else {
            if history_cmd || self_managed {
                self.typing_open = false;
            }
            return result;
        };
        match &result {
            Ok(_) if !self.script.same_content(&old) || ids_permuted(&old, &self.script) => {
                // Revision marks follow the edit; in revision mode the edit is marked.
                scriptcraft_doc::revision::mark_changes(&old, &mut self.script);
                // Tracked changes follow the edit; with track changes on, the edit is recorded
                // (track.* commands resolve changes themselves).
                if !id.starts_with("track.") {
                    let author = self.script.settings.track.on.then(|| self.author.clone());
                    scriptcraft_doc::track::follow(&old, &mut self.script, author.as_deref());
                }
                let _ = self.script.normalize();
                let grouped = self.group.is_some();
                if !grouped {
                    self.identity.complete(&mut old, &mut self.script, Cause::Command);
                }
                self.clamp_selection();
                if !coalesce && !grouped {
                    self.push_step(Snapshot { script: old, sel: old_sel, label: spec.label, side: None });
                }
                self.typing_open = typing;
                if !grouped {
                    self.redo.clear();
                }
                self.invalidate();
                self.dirty = true;
            }
            Ok(_) => {
                // Same content: whatever the command did to the ids, they stay as they were.
                for (n, o) in self.script.paras.iter_mut().zip(&old.paras) {
                    n.id = o.id;
                }
            }
            Err(_) => {
                self.script = old;
                self.sel = old_sel;
                self.invalidate();
            }
        }
        result
    }
}
