//! A `.storycraft` project inside a session (ADR-003 section 16, ADR-004 decision 5).
//!
//! Opening runs `recover()` before the session sees any text, then loads the script through the
//! lossless source and stamps block ids from the stored mapping. Saving hands the project the
//! patched text, the identity rows and the net edits of the side stores (`pending`) in one call.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use scriptcraft_doc::track::lcs_search;
use scriptcraft_doc::{BlockId, Para, Script};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use storycraft_fountain_src::{Encoding, NativeFields, SaveOutcome, SourceDoc, native_fields};
use storycraft_identity::{EventKind, Fingerprint, IdGen, Retirement, Signature, Uuid7Gen, encode_saved_signature};
use storycraft_project::{
    AmbiguityRow, BackupPolicy, BlockRow, Error as StoreError, FoundAutosave, IdentityEvent, IdentityRows, OpenOptions, Project, RecoveryAction,
    RetireReason, SaveOptions, SaveRequest, SideClass, SidePatch, TombstoneRow, pristine_rel,
};

pub(crate) mod annotation;
pub(crate) mod annotation_media;
pub(crate) mod backups;
mod review;
mod scene_sheet;
mod settings;
pub(crate) mod versions;
pub use annotation::{AnchorState, AnnotationCounts, AnnotationView};
pub use annotation_media::AnchorSuggestion;
use review::{Decision, Plan as ReviewPlan, Retire, Review};
pub use review::{T_CORRESPONDENCE, T_REVIEW};
pub(crate) use scene_sheet::set_sheet as set_scene_sheet;
pub use scene_sheet::{SceneSheet, T_SCENE_SHEET};
use settings::{apply_stored_settings, settings_row};
pub use storycraft_annotation::T_ANNOTATION;

use crate::fountain_file::{Mode, Pending, Plan, SaveOpts, Source, Stop, failed, open_error, pend, plan_from_source, plan_new_file};
use crate::fountain_file::{open_result, refresh_source, requested_encoding, same_path, warnings_status};
use crate::{CmdError, CmdResult, Session, SideEffect, p};

/// Author side table of per-document settings: the row id is the doc id (see `settings` for the value).
pub const T_DOC_SETTINGS: &str = "doc_settings";

/// What a `.fountain` file cannot keep of `script` and the project does not store itself: the project keeps the settings, the spelling language and the theatre profile.
pub(crate) fn project_native(script: &Script) -> NativeFields {
    NativeFields { settings_customized: false, spell_lang: false, theatre: false, ..native_fields(script) }
}

/// Seconds between two rotating copies of the previous text (ADR-003 section 13).
const BACKUP_EVERY: Duration = Duration::from_secs(600);
/// Identity events handed to one save.
const MAX_EVENTS: usize = 50_000;
/// Work allowed to carry block ids across a save, as in `compare`: about 3 000 changed blocks in a script of
/// any length, and 0.2 s at most (release) when the two texts share almost nothing.
const ALIGN_BUDGET: usize = 25_000_000;
const MAX_EVENT_DETAIL: usize = 3_000;

/// What a recovery found and the author has to decide on.
struct Row {
    base: Option<Value>,
    cur: Option<Value>,
}

/// An interrupted save whose file replacement was refused (`TargetBusy`): the journal holds it.
struct Journaled {
    bytes: Vec<u8>,
    encoding: Encoding,
    new_revision: i64,
    patches: Vec<SidePatch>,
    session_rev: u64,
    keep_pristine: bool,
    events_upto: usize,
    /// The save is a diverged restore: finishing it must reload the window from the file.
    restore: Option<Restoring>,
}

/// An autosave found at open, waiting for the author.
#[derive(Clone, Debug)]
pub struct AutosaveOffer {
    /// The document or its revision moved on since the autosave was written.
    pub stale: bool,
    pub bytes: usize,
    pub patches: usize,
    /// Native data of the autosaved script: what a `.fountain` save cannot keep.
    pub native: NativeFields,
    /// The autosaved script, when the autosave carries one (exact content and ids).
    script: Option<Arc<Script>>,
    found: Arc<FoundAutosave>,
}

struct Inner {
    project: Project,
    root: PathBuf,
    doc_id: String,
    script_path: PathBuf,
    revision: i64,
    overlay: BTreeMap<(String, String), Row>,
    pristine: Option<PathBuf>,
    journaled: Option<Journaled>,
    /// A restore whose journal was given up but whose save has not committed: a retry finishes it. The revision is the session's when it was kept.
    unfinished_restore: Option<(Restoring, u64)>,
    events_saved: usize,
    offer: Option<AutosaveOffer>,
    notes: Vec<String>,
    last_backup: Option<Instant>,
    /// The last autosave left the script payload out (too large): the status is said once, not at every autosave.
    payload_skipped: bool,
    /// What reconciling the script with the saved block map found, until the next save settles it.
    review: Review,
    /// How the saved ids no paragraph carries leave the block map at the next save.
    retire: HashMap<String, Retire>,
    /// Old ids whose open ambiguity a stored answer settled at open, until a save marks their rows resolved.
    settled: Vec<String>,
    /// Counts every change of the side rows (an action, an undo, a redo, a save), for cached views of them.
    epoch: u64,
}

/// The open project: shared with the hook that carries side effects through undo and redo.
#[derive(Clone)]
pub struct ProjectLink {
    shared: Arc<Mutex<Inner>>,
}

impl Inner {
    fn current(&self, table: &str, id: &str) -> Result<Option<Value>, String> {
        match self.overlay.get(&(table.to_string(), id.to_string())) {
            Some(r) => Ok(r.cur.clone()),
            None => self.project.side_row(table, id).map_err(|e| e.to_string()),
        }
    }

    /// The patch that brings the stored `doc_settings` row to what `script` holds, if they differ.
    fn settings_patch(&self, script: &Script) -> Option<SidePatch> {
        let expect = self.current(T_DOC_SETTINGS, &self.doc_id).ok().flatten();
        let value = settings_row(script);
        (expect != value).then(|| SidePatch { table: T_DOC_SETTINGS.into(), id: self.doc_id.clone(), expect, value })
    }

    /// Compare-and-set `patches` against the live values, all or nothing.
    fn apply(&mut self, patches: &[SidePatch]) -> Result<(), String> {
        let mut staged: BTreeMap<(String, String), Option<Value>> = BTreeMap::new();
        for p in patches {
            let key = (p.table.clone(), p.id.clone());
            let cur = match staged.get(&key) {
                Some(v) => v.clone(),
                None => self.current(&p.table, &p.id)?,
            };
            if cur != p.value && cur != p.expect {
                return Err(format!("{}/{} was changed elsewhere", p.table, p.id));
            }
            staged.insert(key, p.value.clone());
        }
        for (key, value) in staged {
            let base = match self.overlay.get(&key) {
                Some(r) => r.base.clone(),
                None => self.project.side_row(&key.0, &key.1).map_err(|e| e.to_string())?,
            };
            let row = self.overlay.entry(key).or_insert(Row { base, cur: None });
            row.cur = value;
        }
        self.epoch += 1;
        Ok(())
    }

    /// The net edits since the last checkpoint: a row back at its checkpoint value is no patch.
    fn pending(&self) -> Vec<SidePatch> {
        self.overlay
            .iter()
            .filter(|(_, r)| r.base != r.cur)
            .map(|((table, id), r)| SidePatch { table: table.clone(), id: id.clone(), expect: r.base.clone(), value: r.cur.clone() })
            .collect()
    }

    /// The rows `patches` just saved are now the checkpoint.
    fn checkpoint(&mut self, patches: &[SidePatch]) {
        for p in patches {
            if let Some(r) = self.overlay.get_mut(&(p.table.clone(), p.id.clone())) {
                r.base = p.value.clone();
            }
        }
        self.overlay.retain(|_, r| r.base != r.cur);
        self.epoch += 1;
    }

    /// The author's current answer about the ambiguity of `item`, unsaved ones included. An answer the store
    /// already held when the item was made belongs to an earlier ambiguity and says nothing about this one.
    fn decision(&self, item: &review::ReviewItem) -> Option<Decision> {
        let row = self.current(T_CORRESPONDENCE, &item.old.to_string()).ok().flatten()?;
        if item.inherited.as_ref() == Some(&row) { None } else { Decision::parse(&row) }
    }

    /// Deletions of the answers a new question made stale: left in the store they would bind again at the next open.
    fn stale_answers(&self) -> Vec<SidePatch> {
        let table = T_CORRESPONDENCE;
        let items = self.review.items.iter().filter(|i| i.fresh && !i.links.is_empty());
        let stale = items.filter_map(|i| i.inherited.as_ref().map(|v| (i.old.to_string(), v)));
        stale
            .filter(|(id, v)| self.current(table, id).ok().flatten().as_ref() == Some(*v))
            .map(|(id, v)| SidePatch { table: table.into(), id, expect: Some(v.clone()), value: None })
            .collect()
    }

    /// What the next save writes about the review: the open-time retirements plus the author's answers.
    fn plan(&self, script: &Script) -> ReviewPlan {
        let mut plan = self.review.plan(script, &|item| self.decision(item));
        plan.settled = self.settled.clone();
        for (id, why) in &self.retire {
            plan.retire.entry(id.clone()).or_insert_with(|| why.clone());
        }
        plan
    }

    /// A save made the open-time findings the store's own: the dangling links are read back from it.
    fn after_save(&mut self) {
        self.retire.clear();
        self.settled.clear();
        let rows = self.project.doc_state(&self.doc_id).map(|s| s.rows).unwrap_or_default();
        self.review.refresh_gone(&self.project, &self.doc_id, &rows);
    }
}

impl ProjectLink {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn root(&self) -> PathBuf {
        self.lock().root.clone()
    }

    pub fn doc_id(&self) -> String {
        self.lock().doc_id.clone()
    }

    /// The script file inside the project.
    pub fn script_path(&self) -> PathBuf {
        self.lock().script_path.clone()
    }

    /// The revision the next save is built on.
    pub fn revision(&self) -> i64 {
        self.lock().revision
    }

    /// Net edits of the side stores since the last save (ADR-004 `pending`).
    pub fn pending_patches(&self) -> Vec<SidePatch> {
        self.lock().pending()
    }

    /// Declare a side table so patches can name it (the bible tables of SC-013 will do it at open).
    pub fn declare_side_table(&self, name: &str, class: SideClass) -> Result<(), String> {
        self.lock().project.declare_side_table(name, class).map_err(|e| e.to_string())
    }

    /// The live value of a side row: the checkpoint plus what the author changed since.
    pub fn side_row(&self, table: &str, id: &str) -> Result<Option<Value>, String> {
        self.lock().current(table, id)
    }

    /// Moves with every change of the side rows (an action, an undo, a redo, a save).
    pub fn side_epoch(&self) -> u64 {
        self.lock().epoch
    }

    /// The live rows of a side table: the checkpoint with the author's unsaved edits.
    pub fn live_rows(&self, table: &str) -> Result<Vec<(String, Value)>, String> {
        let g = self.lock();
        let mut rows: BTreeMap<String, Value> = g.project.side_rows(table).map_err(|e| e.to_string())?.into_iter().collect();
        for ((t, id), r) in &g.overlay {
            if t == table {
                match &r.cur {
                    Some(v) => rows.insert(id.clone(), v.clone()),
                    None => rows.remove(id),
                };
            }
        }
        Ok(rows.into_iter().collect())
    }

    /// The story bible as the author sees it now: the saved rows with the unsaved edits applied.
    pub fn load_bible(&self) -> Result<storycraft_bible::Bible, String> {
        let g = self.lock();
        let mut bible = storycraft_bible::Bible::load(&g.project).map_err(|e| e.to_string())?;
        let unsaved: Vec<SidePatch> = g.pending().into_iter().filter(|p| storycraft_bible::TABLES.contains(&p.table.as_str())).collect();
        bible.apply(&unsaved).map_err(|e| e.to_string())?;
        Ok(bible)
    }

    /// The original kept before a lossy save, until the author confirms it can go.
    pub fn pristine(&self) -> Option<PathBuf> {
        self.lock().pristine.clone()
    }

    /// The autosave found at open, if the author has not answered yet.
    pub fn autosave_offer(&self) -> Option<AutosaveOffer> {
        self.lock().offer.clone()
    }

    /// What opening had to say (recovered saves, unmatched blocks, copies kept); taken once.
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut self.lock().notes)
    }

    /// Run `f` on the open store (tests and advanced callers).
    pub fn with_project<T>(&self, f: impl FnOnce(&mut Project) -> T) -> T {
        f(&mut self.lock().project)
    }

    /// Apply side patches without a history step (the hook and the action command use it).
    fn apply(&self, patches: &[SidePatch]) -> Result<(), String> {
        self.lock().apply(patches)
    }
}

struct Hook(ProjectLink);

impl crate::SideEffects for Hook {
    fn revert(&mut self, e: &SideEffect) -> Result<(), String> {
        let patches = e.downcast_ref::<Vec<SidePatch>>().ok_or("an undo step carries data this project cannot read")?;
        let inverse: Vec<SidePatch> = patches.iter().rev().map(SidePatch::inverse).collect();
        self.0.apply(&inverse)
    }
    fn reapply(&mut self, e: &SideEffect) -> Result<(), String> {
        let patches = e.downcast_ref::<Vec<SidePatch>>().ok_or("a redo step carries data this project cannot read")?;
        self.0.apply(patches)
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn new_id() -> String {
    Uuid7Gen::default().next_id().to_string()
}

/// What stamping ids from the stored mapping did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    /// Paragraphs that took the id the project had stored for them.
    pub kept: usize,
    /// Paragraphs left without an id (they get new ones).
    pub fresh: usize,
    /// Stored ids that matched no paragraph.
    pub unmatched: usize,
}

/// Give each paragraph the stored id of the row that has the same position and fingerprint, counted
/// from the start and from the end. Anything in between is left without an id: nothing is guessed.
pub(crate) fn stamp_ids(script: &mut Script, rows: &[BlockRow]) -> Stamp {
    let fps: Vec<String> = script.paras.iter().map(|p| Fingerprint::of(&p.text).as_str().to_string()).collect();
    let (n, m) = (fps.len(), rows.len());
    let mut pre = 0;
    while pre < n.min(m) && fps[pre] == rows[pre].fingerprint {
        pre += 1;
    }
    let mut suf = 0;
    while suf < n.min(m) - pre && fps[n - 1 - suf] == rows[m - 1 - suf].fingerprint {
        suf += 1;
    }
    let mut kept = 0;
    for (i, row) in rows[..pre].iter().enumerate().chain(rows[m - suf..].iter().enumerate().map(|(j, r)| (n - suf + j, r))) {
        script.paras[i].id = row.block_id.parse::<BlockId>().ok();
        kept += usize::from(script.paras[i].id.is_some());
    }
    Stamp { kept, fresh: n - kept, unmatched: m - kept }
}

fn event_row(k: &EventKind) -> Option<IdentityEvent> {
    use EventKind::*;
    let (kind, id) = match k {
        Revived { .. } => return None,
        Stamped { .. } => ("stamped", None),
        Created { id } => ("created", Some(*id)),
        Split { from, .. } => ("split", Some(*from)),
        Merged { into, .. } => ("merged", Some(*into)),
        Deleted { id } => ("deleted", Some(*id)),
        Reconciled { id } => ("reconciled", Some(*id)),
        Ambiguous { old, .. } => ("ambiguous", *old),
        Foreign { fresh, .. } => ("foreign", Some(*fresh)),
        Duplicate { id, .. } => ("duplicate", Some(*id)),
        Adopted { id } => ("adopted", Some(*id)),
        Conflict { id, .. } => ("conflict", Some(*id)),
        MissingIdOnLoad { fresh, .. } => ("missing_id_on_load", Some(*fresh)),
        LateStamp { .. } => ("late_stamp", None),
    };
    let mut detail = serde_json::to_value(k).unwrap_or(Value::Null);
    if detail.to_string().len() > MAX_EVENT_DETAIL {
        detail = json!({"truncated": true});
    }
    Some(IdentityEvent::Other { kind: kind.into(), block_id: id.map(|i| i.to_string()), detail })
}

/// The identity rows of the next save: the session's mapping against what the store holds.
struct Rows {
    rows: IdentityRows,
    events_upto: usize,
}

/// A paragraph `write` leaves out: no text, no synopsis, no outline point.
fn droppable(p: &Para) -> bool {
    p.text.trim().is_empty() && p.summary.is_empty() && p.structure.is_empty()
}

/// The script a reader gets from `bytes`: what the next open will see. The first encoding that reads wins.
fn readback(bytes: &[u8], encodings: &[Encoding], session: &Script) -> Script {
    encodings.iter().find_map(|e| SourceDoc::open_with_encoding(bytes, *e).ok()).map_or_else(|| session.clone(), |d| d.script().clone())
}

fn same_block(a: &Para, b: &Para) -> bool {
    a.element == b.element && a.text.trim() == b.text.trim()
}

/// The session id each paragraph of `read` stands for. Paragraphs the file cannot hold (blank ones)
/// are skipped; blocks that read the same keep their ids and the others get `None`, so an id is
/// lost rather than moved onto a block with other content, whatever the counts are. A search that
/// spends its budget leaves the stretch it could not align unpaired: those blocks get `None`.
pub(crate) fn ids_for_read(session: &Script, read: &Script) -> Vec<Option<BlockId>> {
    let kept: Vec<&Para> = session.paras.iter().filter(|p| !droppable(p)).collect();
    if kept.len() == read.paras.len() && kept.iter().zip(&read.paras).all(|(a, b)| same_block(a, b)) {
        return kept.iter().map(|p| p.id).collect();
    }
    let (n, m) = (kept.len(), read.paras.len());
    let mut out = vec![None; m];
    let mut pre = 0;
    while pre < n.min(m) && same_block(kept[pre], &read.paras[pre]) {
        out[pre] = kept[pre].id;
        pre += 1;
    }
    let mut suf = 0;
    while suf < n.min(m) - pre && same_block(kept[n - 1 - suf], &read.paras[m - 1 - suf]) {
        out[m - 1 - suf] = kept[n - 1 - suf].id;
        suf += 1;
    }
    let a = &kept[pre..n - suf];
    let b: Vec<&Para> = read.paras[pre..m - suf].iter().collect();
    if a.is_empty() || b.is_empty() {
        return out;
    }
    for (i, j) in lcs_search(a, &b, |x, y| same_block(x, y), ALIGN_BUDGET).pairs {
        out[pre + j] = a[i].id;
    }
    out
}

/// `read` with the ids of the session on it; a paragraph no session block stands for gets a new id,
/// kept in `minted` so every pass agrees.
fn stamped_read(session: &Script, read: &Script, minted: &mut HashMap<usize, BlockId>) -> Script {
    let mut out = read.clone();
    let mut id_gen = Uuid7Gen::default();
    for (i, id) in ids_for_read(session, read).into_iter().enumerate() {
        out.paras[i].id = Some(id.unwrap_or_else(|| *minted.entry(i).or_insert_with(|| id_gen.next_id())));
    }
    out
}

/// Build the rows of a save of `doc_id` from the script as `read` shows it, which is what the file
/// will hold once written. With `renew`, a block that came back by undo and was then edited (its
/// retired id cannot be reused) gets a new id in the session first.
fn build_rows(
    s: &mut Session,
    project: &Project,
    doc_id: &str,
    events_from: usize,
    renew: bool,
    read: &Script,
    plan: &ReviewPlan,
) -> Result<Rows, CmdError> {
    let state = project.doc_state(doc_id).map_err(failed)?;
    let stored: HashMap<&str, &BlockRow> = state.rows.iter().map(|r| (r.block_id.as_str(), r)).collect();
    let mut renewed: Vec<(BlockId, BlockId)> = Vec::new();
    let mut revived: Vec<IdentityEvent> = Vec::new();
    let mut minted: HashMap<usize, BlockId> = HashMap::new();
    let (mapping, stamped) = loop {
        let stamped = stamped_read(&s.script, read, &mut minted);
        let mapping = s.identity_mapping_for(&stamped);
        revived.clear();
        let mut conflicts = Vec::new();
        for b in &mapping.blocks {
            let id = b.block_id.to_string();
            if stored.contains_key(id.as_str()) {
                continue;
            }
            let Some(t) = project.tombstone(&id).map_err(failed)? else { continue };
            if t.revived_at_revision.is_some() {
                continue;
            }
            if t.doc_id == doc_id && t.last_fingerprint == b.fingerprint.as_str() {
                revived.push(IdentityEvent::Revived { block_id: id, fingerprint: t.last_fingerprint });
            } else {
                conflicts.push(b.block_id);
            }
        }
        if conflicts.is_empty() || !renew || renewed.len() > 64 {
            break (mapping, stamped);
        }
        let done = s.renew_block_ids(&conflicts);
        if done.is_empty() {
            break (mapping, stamped);
        }
        renewed.extend(done);
    };
    let mut live: HashSet<String> = mapping.blocks.iter().map(|b| b.block_id.to_string()).collect();
    let in_session: HashSet<String> = s.script.paras.iter().filter_map(|p| p.id).map(|i| i.to_string()).collect();
    // The element kind rides with the signature: a store keeps no text to read it back from.
    let kinds: HashMap<BlockId, &Para> = stamped.paras.iter().filter_map(|p| p.id.map(|id| (id, p))).collect();
    let mut blocks: Vec<BlockRow> = mapping
        .blocks
        .iter()
        .map(|b| BlockRow {
            block_id: b.block_id.to_string(),
            fingerprint: b.fingerprint.as_str().to_string(),
            scene_id: b.scene_id.map(|x| x.to_string()),
            signature: kinds.get(&b.block_id).map(|p| encode_saved_signature(p.element, &Signature::of(&p.text))),
        })
        .collect();
    // An old block whose ambiguity is open keeps its row, just before its candidates, and is not retired.
    for g in &plan.ghosts {
        let at = blocks.iter().position(|b| g.before.contains(&b.block_id)).unwrap_or(blocks.len());
        blocks.insert(at, g.row.clone());
        live.insert(g.row.block_id.clone());
        let back = project.tombstone(&g.row.block_id).map_err(failed)?;
        if let Some(t) = back.filter(|t| t.revived_at_revision.is_none() && t.doc_id == doc_id && t.last_fingerprint == g.row.fingerprint) {
            revived.push(IdentityEvent::Revived { block_id: g.row.block_id.clone(), fingerprint: t.last_fingerprint });
        }
    }
    let mut tombstones = Vec::new();
    let mut seen = HashSet::new();
    let mut events: Vec<IdentityEvent> = revived;
    for t in &mapping.tombstones {
        let id = t.id.to_string();
        // An id the open retired keeps the reason it was given and the fingerprint the store holds.
        if !stored.contains_key(id.as_str()) || live.contains(&id) || plan.retire.contains_key(&id) || !seen.insert(id.clone()) {
            continue;
        }
        let (reason, merged_into) = match &t.reason {
            Retirement::Deleted => (RetireReason::Deleted, None),
            Retirement::MergedInto { into, .. } => (RetireReason::MergedInto, Some(into.to_string())),
            Retirement::Ambiguous => (RetireReason::Ambiguous, None),
        };
        tombstones.push(TombstoneRow { block_id: id, last_fingerprint: t.fingerprint.as_str().to_string(), reason, merged_into, split_from: None });
    }
    for row in &state.rows {
        if !live.contains(&row.block_id) && seen.insert(row.block_id.clone()) {
            let why = plan.retire.get(&row.block_id);
            tombstones.push(TombstoneRow {
                block_id: row.block_id.clone(),
                last_fingerprint: row.fingerprint.clone(),
                reason: why.map_or(RetireReason::Deleted, |r| r.reason),
                merged_into: why.and_then(|r| r.merged_into.clone()),
                split_from: None,
            });
            // A block still in the session but blank cannot be in the file: retired, revivable. Any other is unmatched.
            let (kind, detail) = match why {
                Some(r) => (r.event, r.detail.clone()),
                None if in_session.contains(&row.block_id) => ("unwritten_blank", Value::Null),
                None => ("external_unmatched", Value::Null),
            };
            events.push(IdentityEvent::Other { kind: kind.into(), block_id: Some(row.block_id.clone()), detail });
        }
    }
    for id in minted.values().filter(|id| live.contains(&id.to_string())) {
        events.push(IdentityEvent::Other { kind: "readback_unmatched".into(), block_id: Some(id.to_string()), detail: Value::Null });
    }
    for (old, fresh) in &renewed {
        events.push(IdentityEvent::Other {
            kind: "renewed_after_revive".into(),
            block_id: Some(fresh.to_string()),
            detail: json!({"old": old.to_string()}),
        });
    }
    let all = s.identity_events();
    let from = events_from.min(all.len());
    events.extend(all[from..].iter().filter_map(|e| event_row(&e.kind)));
    events.truncate(MAX_EVENTS);
    let mut ambiguities = project.ambiguities(doc_id).map_err(failed)?;
    let planned: HashSet<&Option<String>> = plan.ambiguities.iter().map(|a| &a.old_block_id).collect();
    ambiguities.retain(|a| !planned.contains(&a.old_block_id));
    for a in ambiguities.iter_mut().filter(|a| a.old_block_id.as_ref().is_some_and(|o| plan.retire.contains_key(o) || plan.settled.contains(o))) {
        a.resolved = true;
    }
    ambiguities.extend(plan.ambiguities.iter().cloned());
    for a in &mapping.ambiguities {
        let row = AmbiguityRow {
            old_block_id: a.old.map(|o| o.to_string()),
            candidates: a.candidates.iter().take(64).map(ToString::to_string).collect(),
            resolved: false,
        };
        if !row.candidates.is_empty() && !ambiguities.contains(&row) {
            ambiguities.push(row);
        }
    }
    Ok(Rows { rows: IdentityRows { blocks, tombstones, ambiguities, events }, events_upto: all.len() })
}

fn busy(s: &mut Session, path: PathBuf) -> CmdError {
    pend(s, Pending::ProjectBusy { path })
}

/// The database cannot be opened: the dialog offers the copies of `backups/db/`, the text is untouched.
fn corrupt(s: &mut Session, root: &Path, reason: String) -> CmdError {
    let backups = storycraft_project::list_db_backups(root).map_or(0, |b| b.len());
    pend(s, Pending::ProjectCorrupt { root: root.to_path_buf(), reason, backups })
}

fn store_error(s: &mut Session, e: StoreError, script_path: &Path, doc: &str) -> CmdError {
    match e {
        StoreError::TargetBusy { path } => busy(s, path),
        StoreError::ExternalChange { .. } => pend(s, Pending::ExternalChange { path: script_path.to_path_buf() }),
        StoreError::Diverged { .. } => pend(s, Pending::ProjectDiverged { path: script_path.to_path_buf(), doc: doc.to_string() }),
        other => failed(other),
    }
}

pub(crate) fn refuse_in_collab(s: &Session) -> Result<(), CmdError> {
    if s.collab.active() {
        return Err(CmdError::Disabled("a project cannot be used while collaboration is on (leave the session first)".into()));
    }
    Ok(())
}

fn offer_json(o: &AutosaveOffer) -> Value {
    json!({"stale": o.stale, "bytes": o.bytes, "patches": o.patches, "exactScript": o.script.is_some(), "native": crate::fountain_file::native_json(&o.native)})
}

/// The document as the file holds it now. An unreadable file stops the command with the open dialog.
fn read_disk(s: &mut Session, path: &Path, v: &Value) -> Result<(Vec<u8>, SourceDoc), CmdError> {
    let bytes = if path.exists() { crate::io::read_bytes(path).map_err(CmdError::Failed)? } else { Vec::new() };
    let opened = match requested_encoding(v)? {
        Some(e) => SourceDoc::open_with_encoding(&bytes, e),
        None => SourceDoc::open(&bytes),
    };
    match opened {
        Ok(doc) => Ok((bytes, doc)),
        Err(e) => Err(pend(s, open_error(Some(path.to_path_buf()), &e))),
    }
}

/// The script of `doc` with the stored ids put back (or reconciled when the file no longer matches
/// them), and the note to give when ids changed.
fn stamped(
    project: &Project,
    doc_id: &str,
    doc: &SourceDoc,
    rows: &[BlockRow],
    changed_outside: bool,
    previous: Option<&Path>,
    notes: &mut Vec<String>,
) -> review::Opened {
    let opened = review::open_script(project, doc_id, doc, rows, previous);
    let stamp = opened.stamp;
    if (stamp.fresh > 0 && !rows.is_empty()) || stamp.unmatched > 0 || changed_outside {
        notes.push(format!(
            "The script changed outside StoryCraft: {} of {} blocks kept their ids, {} got new ids and {} stored ids matched no block (they are retired, never given to other blocks).",
            stamp.kept,
            rows.len(),
            stamp.fresh,
            stamp.unmatched
        ));
    }
    notes.extend(opened.problems.iter().cloned());
    opened
}

/// The offer an autosave makes against the document as opened (`bytes`, `opened`); `None` when it holds nothing new.
fn offer_for(f: FoundAutosave, bytes: &[u8], opened: &Script, notes: &mut Vec<String>) -> Option<AutosaveOffer> {
    let script = match (f.record.extra.is_empty(), decode_payload(&f.record.extra)) {
        (true, _) => None,
        (false, Ok(sc)) => Some(Arc::new(sc)),
        (false, Err(why)) => {
            notes.push(format!("The script kept with the autosave could not be read ({why}): only its text and ids come back."));
            None
        }
    };
    let req = &f.record.request;
    let new = req.text != bytes || !req.side.patches.is_empty() || script.as_ref().is_some_and(|sc| without_ids(sc) != without_ids(opened));
    let (bytes_len, patches) = (req.text.len(), req.side.patches.len());
    new.then(|| AutosaveOffer {
        stale: f.stale,
        bytes: bytes_len,
        patches,
        native: script.as_ref().map(|sc| project_native(sc)).unwrap_or_default(),
        script,
        found: Arc::new(f),
    })
}

/// `file.open` of a `.storycraft` folder.
pub(crate) fn open(s: &mut Session, root: PathBuf, v: &Value) -> CmdResult {
    s.pending = None;
    refuse_in_collab(s)?;
    if !root.join(storycraft_project::MANIFEST_FILE).is_file() {
        return Err(CmdError::Failed(format!("{} is not a StoryCraft project (it has no project.json)", root.display())));
    }
    let mut project = match Project::open(&root, &OpenOptions::default()) {
        Ok(p) => p,
        Err(StoreError::Corrupt(reason)) => return Err(corrupt(s, &root, reason)),
        Err(StoreError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound && !root.join(storycraft_project::DB_FILE).is_file() => {
            return Err(corrupt(s, &root, e.to_string()));
        }
        Err(e) => return Err(failed(e)),
    };
    // Nothing reads the document before recovery has completed.
    let report = match project.recover() {
        Ok(r) => r,
        Err(StoreError::TargetBusy { path }) => return Err(busy(s, path)),
        Err(e) => return Err(failed(e)),
    };
    let docs = project.documents().map_err(failed)?;
    let info = match p::str(v, "doc") {
        Some(id) => docs.iter().find(|d| d.doc_id == id).ok_or_else(|| CmdError::Params(format!("the project has no document `{id}`")))?,
        None => docs.first().ok_or_else(|| CmdError::Failed("the project has no document".into()))?,
    }
    .clone();
    let path = root.join(&info.rel_path);
    let mut notes: Vec<String> = Vec::new();
    declare_identity_tables(&mut project, &mut notes);
    let mut changed_outside = false;
    let mut previous: Option<PathBuf> = None;
    for (doc, action) in &report.actions {
        match action {
            RecoveryAction::Diverged => {
                let at =
                    project.documents().ok().and_then(|d| d.into_iter().find(|x| &x.doc_id == doc)).map_or(path.clone(), |d| root.join(d.rel_path));
                if !p::bool(v, "keepDiskFile").unwrap_or(false) {
                    return Err(pend(s, Pending::ProjectDiverged { path: at, doc: doc.clone() }));
                }
                let done = project.resolve_diverged_keep_file(doc).map_err(failed)?;
                notes.push(format!("The interrupted save of {} was set aside: its text is kept in {}", at.display(), done.journal_copy.display()));
                if *doc == info.doc_id {
                    previous = done.adoption.previous_copy;
                }
                changed_outside |= *doc == info.doc_id;
            }
            RecoveryAction::Finished | RecoveryAction::Redone => notes.push("An interrupted save was completed before opening.".into()),
        }
    }
    if report.external_changes.contains(&info.doc_id) {
        if !p::bool(v, "acceptExternal").unwrap_or(false) {
            let previous_copy = project.previous_text_copy(&info.doc_id).ok().flatten();
            return Err(pend(s, Pending::ProjectExternal { path, previous_copy }));
        }
        let a = project.accept_external(&info.doc_id, false).map_err(failed)?;
        notes.push(match &a.previous_copy {
            Some(c) => format!("The file changed outside StoryCraft; the version the project last saved is kept in {}", c.display()),
            None => "The file changed outside StoryCraft; no copy of the version the project last saved exists.".into(),
        });
        previous = a.previous_copy;
        changed_outside = true;
    }
    let (bytes, doc) = read_disk(s, &path, v)?;
    let state = project.doc_state(&info.doc_id).map_err(failed)?;
    let opened = stamped(&project, &info.doc_id, &doc, &state.rows, changed_outside, previous.as_deref(), &mut notes);
    let review::Opened { mut script, stamp, review, found, retire, settled, .. } = opened;
    apply_stored_settings(&mut script.settings, project.side_row(T_DOC_SETTINGS, &info.doc_id).ok().flatten());
    review::record(&mut project, &info.doc_id, state.revision, &found, &mut notes);
    if let Some(dir) = &s.autosave_dir {
        project.set_autosave_dir(dir);
    }
    let found = match project.read_autosave(&info.doc_id) {
        Ok(f) => f,
        Err(e) => {
            notes.push(format!("An autosave of this project could not be read: {e}"));
            None
        }
    };
    let warn = warnings_status(&doc);
    if let Err(why) = s.close_project(false) {
        notes.push(why);
    }
    s.reset_script(script);
    s.source = Some(Source { path: Some(path.clone()), doc });
    s.path = Some(path.clone());
    let offer = found.and_then(|f| offer_for(f, &bytes, &s.script, &mut notes));
    let link = ProjectLink {
        shared: Arc::new(Mutex::new(Inner {
            project,
            root: root.clone(),
            doc_id: info.doc_id.clone(),
            script_path: path.clone(),
            revision: state.revision,
            overlay: BTreeMap::new(),
            pristine: None,
            journaled: None,
            unfinished_restore: None,
            events_saved: 0,
            offer: offer.clone(),
            notes: notes.clone(),
            last_backup: None,
            payload_skipped: false,
            review,
            retire,
            settled,
            epoch: 0,
        })),
    };
    s.side_effects = Some(Box::new(Hook(link.clone())));
    s.project = Some(link);
    s.status = format!("Opened project {}{warn}", root.display());
    let autosave = offer.map(|o| offer_json(&o));
    let counts = review_value(s).get("counts").cloned();
    Ok(open_result(
        s,
        json!({"project": {"root": root.display().to_string(), "doc": info.doc_id, "path": path.display().to_string(), "revision": state.revision},
        "notes": notes, "autosave": autosave, "idsKept": stamp.kept, "idsFresh": stamp.fresh, "review": counts, "changedOutside": changed_outside}),
    ))
}

/// The tables of the author's answers and of the review record exist in every project that is opened.
pub(crate) fn declare_identity_tables(project: &mut Project, notes: &mut Vec<String>) {
    if project.is_read_only() {
        return;
    }
    let ai = crate::cmd::ai::TABLES;
    let own = [
        (T_CORRESPONDENCE, SideClass::Author),
        (T_REVIEW, SideClass::Machine),
        (T_DOC_SETTINGS, SideClass::Author),
        (T_SCENE_SHEET, SideClass::Author),
        (T_ANNOTATION, SideClass::Author),
    ];
    for (table, class) in own.into_iter().chain(ai) {
        if let Err(e) = project.declare_side_table(table, class) {
            notes.push(format!("The table {table} could not be declared: {e}"));
        }
    }
}

/// `project.create`: turn the open script into a project. The file it came from is not touched.
pub(crate) fn create(s: &mut Session, v: &Value) -> CmdResult {
    s.pending = None;
    refuse_in_collab(s)?;
    if s.project.is_some() {
        return Err(CmdError::Disabled("a project is already open (close it first)".into()));
    }
    let given = PathBuf::from(p::req_str(v, "path")?);
    let mut file = given.file_name().and_then(|n| n.to_str()).unwrap_or("Untitled").to_string();
    if !file.ends_with(".storycraft") {
        file.push_str(".storycraft");
    }
    let root = given.with_file_name(&file);
    let name = p::str(v, "name").map_or_else(|| file.trim_end_matches(".storycraft").to_string(), str::to_string);
    let fresh_dir = !root.exists();
    if !fresh_dir && (!root.is_dir() || std::fs::read_dir(&root).map_err(failed)?.next().is_some()) {
        return Err(CmdError::Failed(format!("{} already exists and is not empty", root.display())));
    }
    let original = s.source.as_ref().and_then(|x| x.path.clone());
    let script_name =
        original.as_ref().and_then(|o| o.file_name()).and_then(|n| n.to_str()).map_or_else(|| format!("{name}.fountain"), str::to_string);
    let rel = format!("scripts/{script_name}");
    let target = root.join(&rel);
    let (bytes, encoding) = plan_new_file(s, &target, original.as_deref().unwrap_or(&target), v)?;

    let (project_id, doc_id) = (new_id(), new_id());
    let mut project = Project::create(&root, &project_id, &name).map_err(failed)?;
    declare_identity_tables(&mut project, &mut Vec::new());
    let saved = (|| -> Result<(i64, IdentityRows, usize), CmdError> {
        project.register_document(&doc_id, &rel).map_err(failed)?;
        let read = readback(&bytes, &[encoding], &s.script);
        let built = build_rows(s, &project, &doc_id, 0, false, &read, &ReviewPlan::default())?;
        let upto = built.events_upto;
        let settings =
            settings_row(&s.script).map(|value| SidePatch { table: T_DOC_SETTINGS.into(), id: doc_id.clone(), expect: None, value: Some(value) });
        let req = SaveRequest::new(bytes.clone(), built.rows.clone()).with_patches(settings.into_iter().collect());
        let out = project.save(&doc_id, 0, &req, &SaveOptions::default()).map_err(failed)?;
        Ok((out.revision, built.rows, upto))
    })();
    let (revision, _, events_upto) = match saved {
        Ok(x) => x,
        Err(e) => {
            drop(project);
            if fresh_dir {
                let _ = std::fs::remove_dir_all(&root);
            }
            return Err(e);
        }
    };
    if let Some(dir) = &s.autosave_dir {
        project.set_autosave_dir(dir);
    }
    refresh_source(s, &target, &bytes, encoding);
    s.path = Some(target.clone());
    s.dirty = false;
    let link = ProjectLink {
        shared: Arc::new(Mutex::new(Inner {
            project,
            root: root.clone(),
            doc_id: doc_id.clone(),
            script_path: target.clone(),
            revision,
            overlay: BTreeMap::new(),
            pristine: None,
            journaled: None,
            unfinished_restore: None,
            events_saved: events_upto,
            offer: None,
            notes: Vec::new(),
            last_backup: None,
            payload_skipped: false,
            review: Review::default(),
            retire: HashMap::new(),
            settled: Vec::new(),
            epoch: 0,
        })),
    };
    s.side_effects = Some(Box::new(Hook(link.clone())));
    s.project = Some(link);
    s.status = format!("Created project {}", root.display());
    Ok(json!({
        "root": root.display().to_string(), "doc": doc_id, "path": target.display().to_string(), "revision": revision,
        "original": original.map(|o| o.display().to_string()),
    }))
}

const PAYLOAD_VERSION: u32 = 1;

#[derive(Serialize)]
struct PayloadOut<'a> {
    version: u32,
    script: &'a Script,
}

#[derive(Deserialize)]
struct PayloadIn {
    version: u32,
    script: Script,
}

/// The whole script as JSON, the way the recovery copy of a standalone file keeps it: native data and ids included.
pub(crate) fn encode_payload(script: &Script) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&PayloadOut { version: PAYLOAD_VERSION, script }).map_err(|e| e.to_string())
}

pub(crate) fn decode_payload(bytes: &[u8]) -> Result<Script, String> {
    let p: PayloadIn = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if p.version != PAYLOAD_VERSION {
        return Err(format!("it was written by another version (format {})", p.version));
    }
    let mut script = p.script;
    script.normalize().map_err(|e| e.to_string())?;
    Ok(script)
}

/// The script as an autosave and the file are compared: no ids, and a hard line break is the space
/// an autosave written before verse existed holds.
fn without_ids(script: &Script) -> Script {
    let mut s = script.clone();
    for p in &mut s.paras {
        p.id = None;
        p.text = p.text.replace('\n', " ");
    }
    s
}

/// What the author is told about native data an autosave brings back; empty when it brings none.
fn native_note(n: &NativeFields) -> String {
    if n.is_empty() { String::new() } else { format!("it holds {}, which a .fountain file cannot keep", crate::fountain_file::native_summary(n)) }
}

/// The text of the document as a recovery copy: patched where possible, a full export otherwise.
fn any_bytes(doc: &SourceDoc, script: &Script) -> Vec<u8> {
    match doc.save(script) {
        SaveOutcome::Unchanged => doc.original_bytes().to_vec(),
        SaveOutcome::Patched { bytes, .. } | SaveOutcome::Fallback { bytes, .. } => bytes,
        SaveOutcome::NeedsEncodingChoice { .. } => match doc.save_as(script, Encoding::Utf8) {
            SaveOutcome::Patched { bytes, .. } | SaveOutcome::Fallback { bytes, .. } => bytes,
            _ => doc.original_bytes().to_vec(),
        },
    }
}

/// Write `bytes` to `at` (folders created); returns the path for the report.
fn keep_copy(at: &Path, bytes: &[u8]) -> Result<String, CmdError> {
    let written = (|| -> Result<(), String> {
        if let Some(dir) = at.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        storycraft_fs::atomic_write(at, bytes).map_err(|e| e.to_string())
    })();
    written.map_err(|e| CmdError::Failed(format!("a copy of this window could not be kept first ({}): {e}", at.display())))?;
    Ok(at.display().to_string())
}

/// Edits made after the interrupted save are in no journal: keep them, native data included, before the session is replaced.
/// Returns the paths of the text copy and of the whole-script copy, when written.
fn keep_session_edits(s: &Session, g: &Inner) -> Result<(Option<String>, Option<String>), CmdError> {
    let (mut session_text, mut session_script) = (None, None);
    if s.dirty
        && let Some(src) = &s.source
    {
        let text = any_bytes(&src.doc, &s.script);
        let text_moved = g.journaled.as_ref().is_none_or(|j| j.bytes != text);
        let native = !native_fields(&s.script).is_empty();
        let stem = g.root.join("backups/diverged").join(&g.doc_id).join(format!("session-{:013x}", now_ms()));
        if text_moved {
            session_text = Some(keep_copy(&stem.with_extension("fountain"), &text)?);
        }
        if text_moved || native {
            let json = encode_payload(&s.script).map_err(CmdError::Failed)?;
            session_script = Some(keep_copy(&stem.with_extension("json"), &json)?);
        }
    }
    Ok((session_text, session_script))
}

/// Everything a diverged restore keeps before the journaled text is written over the file.
#[derive(Clone)]
struct Restoring {
    bytes: Vec<u8>,
    encoding: Encoding,
    /// The identity rows of the journaled save, read before the journal was given up.
    rows: IdentityRows,
    events_upto: Option<usize>,
    disk_copy: Option<String>,
    interrupted_save: String,
    session_text: Option<String>,
    session_script: Option<String>,
}

/// The author restores the journaled text over a diverged file. The file on disk and the edits made since are
/// copied to `backups/diverged/` first; the journal is then given up, so the guarded save that follows is a plain one.
fn prepare_restore(s: &mut Session, g: &mut Inner) -> Result<Restoring, CmdError> {
    let (doc_id, path) = (g.doc_id.clone(), g.script_path.clone());
    let disk_copy = match std::fs::read(&path) {
        Ok(bytes) => {
            let at = g.root.join("backups/diverged").join(&doc_id).join(format!("disk-{:013x}.fountain", now_ms()));
            Some(keep_copy(&at, &bytes)?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(failed(e)),
    };
    let (session_text, session_script) = keep_session_edits(s, g)?;
    let rows =
        g.project.pending_identity_rows(&doc_id).map_err(failed)?.ok_or_else(|| CmdError::Failed("the interrupted save has no journal".into()))?;
    let done = g.project.resolve_diverged_keep_file(&doc_id).map_err(failed)?;
    let journaled = g.journaled.take();
    let events_upto = journaled.as_ref().map(|j| j.events_upto);
    let (bytes, encoding) = match journaled {
        Some(j) => (j.bytes, j.encoding),
        None => {
            let bytes = std::fs::read(&done.journal_copy).map_err(failed)?;
            let encoding = SourceDoc::open(&bytes).map_err(|e| CmdError::Failed(format!("the journaled text cannot be read: {e:?}")))?.encoding();
            (bytes, encoding)
        }
    };
    Ok(Restoring {
        bytes,
        encoding,
        rows,
        events_upto,
        disk_copy,
        interrupted_save: done.journal_copy.display().to_string(),
        session_text,
        session_script,
    })
}

/// The session shows `doc` (the file as it is now) with the ids the project stores for it; `rev` is the revision they belong to.
fn reload_from_file(
    s: &mut Session,
    g: &mut Inner,
    doc: SourceDoc,
    previous: Option<&Path>,
    state: &storycraft_project::DocState,
    notes: &mut Vec<String>,
) -> Stamp {
    let (rev, opened) = (state.revision, stamped(&g.project, &g.doc_id, &doc, &state.rows, true, previous, notes));
    let review::Opened { mut script, stamp, review, found, retire, settled, .. } = opened;
    apply_stored_settings(&mut script.settings, g.current(T_DOC_SETTINGS, &g.doc_id).ok().flatten());
    review::record(&mut g.project, &g.doc_id.clone(), rev, &found, notes);
    (g.review, g.retire, g.settled) = (review, retire, settled);
    s.reset_script(script);
    s.source = Some(Source { path: Some(g.script_path.clone()), doc });
    s.path = Some(g.script_path.clone());
    stamp
}

/// The author keeps the file on disk over a diverged journal: the journaled text goes to `backups/diverged/`
/// and the session reloads the disk version, ids as `open` gives them. Unsaved text edits are replaced.
fn keep_disk_file(s: &mut Session, g: &mut Inner, v: &Value) -> CmdResult {
    let (doc_id, path) = (g.doc_id.clone(), g.script_path.clone());
    // Read first: a file that cannot be opened stops here, with the journal still in place.
    let (_, doc) = read_disk(s, &path, v)?;
    let (session_text, session_script) = keep_session_edits(s, g)?;
    let done = g.project.resolve_diverged_keep_file(&doc_id).map_err(failed)?;
    let state = g.project.doc_state(&doc_id).map_err(failed)?;
    let mut notes = Vec::new();
    let stamp = reload_from_file(s, g, doc, done.adoption.previous_copy.as_deref(), &state, &mut notes);
    (g.revision, g.journaled, g.events_saved) = (state.revision, None, 0);
    s.dirty = !g.pending().is_empty();
    let copy = done.journal_copy.display().to_string();
    s.status = format!("Kept the file on disk; the text of the interrupted save is in {copy}");
    if let Some(c) = session_text.as_ref().or(session_script.as_ref()) {
        s.status.push_str(&format!(", and the edits made since in {c}"));
    }
    Ok(json!({
        "path": path.display().to_string(), "revision": g.revision, "written": false, "outcome": "keptDiskFile",
        "interruptedSave": copy, "sessionText": session_text, "sessionScript": session_script, "notes": notes, "idsKept": stamp.kept, "idsFresh": stamp.fresh,
    }))
}

/// `Project::save` removed the autosave file; an offer nobody answered is still the only copy of the crashed work.
/// Returns the sentence to add to the status when it could not be kept.
fn keep_pending_autosave(s: &Session, g: &Inner) -> Option<String> {
    let (offer, dir) = (g.offer.as_ref()?, s.autosave_dir.as_ref()?);
    storycraft_project::autosave::write(dir, &offer.found.record).err().map(|e| format!("; the pending autosave could not be kept: {e}"))
}

/// The journaled text is on disk: the window shows it, ids as the project stored them, and names the copies.
fn finish_restore(s: &mut Session, g: &mut Inner, r: &Restoring, revision: i64) -> Value {
    let path = g.script_path.clone();
    g.unfinished_restore = None;
    let mut notes = Vec::new();
    let state = g.project.doc_state(&g.doc_id).ok();
    let stamp = match (crate::io::read_bytes(&path).ok().and_then(|b| SourceDoc::open_with_encoding(&b, r.encoding).ok()), &state) {
        (Some(doc), Some(state)) => Some(reload_from_file(s, g, doc, None, state, &mut notes)),
        _ => None,
    };
    if stamp.is_some() {
        // The reload started a new identity event stream.
        g.events_saved = 0;
    }
    s.dirty = !g.pending().is_empty();
    let kept = r.disk_copy.as_deref().map_or("the file on disk was missing".to_string(), |c| format!("the file that was on disk is kept in {c}"));
    s.status = format!("Restored the text of the interrupted save over {}; {kept}", path.display());
    if let Some(c) = r.session_text.as_ref().or(r.session_script.as_ref()) {
        s.status.push_str(&format!(", and the edits made since in {c}"));
    }
    if let Some(why) = keep_pending_autosave(s, g) {
        s.status.push_str(&why);
    }
    json!({
        "path": path.display().to_string(), "revision": revision, "written": true, "outcome": "restoredJournaledText",
        "diskCopy": r.disk_copy, "interruptedSave": r.interrupted_save, "sessionText": r.session_text, "sessionScript": r.session_script,
        "notes": notes, "idsKept": stamp.map(|x| x.kept), "idsFresh": stamp.map(|x| x.fresh),
    })
}

/// `project.save` and `file.save` while a project is open.
pub(crate) fn save(s: &mut Session, v: &Value) -> CmdResult {
    s.pending = None;
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let opts = SaveOpts::from(v)?;
    let mut g = link.lock();
    let (root, doc_id, script_path) = (g.root.clone(), g.doc_id.clone(), g.script_path.clone());
    if let Some(given) = p::str(v, "path")
        && !same_path(Path::new(given), &script_path)
    {
        return Err(CmdError::Params("a project saves into its own folder; use file.exportFountain for a copy elsewhere".into()));
    }
    let mut kept: Vec<PathBuf> = Vec::new();
    let mut restoring: Option<Restoring> = None;
    let mut typed_since = (None, None);
    if let Some((r, at)) = g.unfinished_restore.clone() {
        let mut r = r;
        if at != s.revision() {
            let (text, script) = keep_session_edits(s, &g)?;
            (r.session_text, r.session_script) = (text.or(r.session_text), script.or(r.session_script));
            g.unfinished_restore = Some((r.clone(), s.revision()));
        }
        restoring = Some(r);
    }
    if g.journaled.is_some() || g.project.pending_save(&doc_id).map_err(failed)?.is_some() {
        match g.project.recover() {
            Ok(r) if r.actions.iter().any(|(_, a)| *a == RecoveryAction::Diverged) => {
                if p::bool(v, "keepDiskFile").unwrap_or(false) {
                    return keep_disk_file(s, &mut g, v);
                }
                if !p::bool(v, "restoreJournaledText").unwrap_or(false) {
                    return Err(pend(s, Pending::ProjectDiverged { path: script_path, doc: doc_id }));
                }
                let r = prepare_restore(s, &mut g)?;
                g.unfinished_restore = Some((r.clone(), s.revision()));
                restoring = Some(r);
            }
            Ok(_) => {}
            Err(e) => return Err(store_error(s, e, &script_path, &doc_id)),
        }
        // A retried restore reloads the window: what was typed since the failed attempt must be kept first.
        if restoring.is_none() && g.journaled.as_ref().is_some_and(|j| j.restore.is_some() && j.session_rev != s.revision()) {
            typed_since = keep_session_edits(s, &g)?;
        }
        if restoring.is_none()
            && let Some(j) = g.journaled.take()
        {
            refresh_source(s, &script_path, &j.bytes, j.encoding);
            g.revision = j.new_revision;
            g.checkpoint(&j.patches);
            g.after_save();
            g.events_saved = j.events_upto;
            if j.keep_pristine {
                g.pristine = Some(root.join(pristine_rel(&doc_id)));
            }
            if let Some(r) = &j.restore {
                let revision = g.revision;
                let (session_text, session_script) =
                    (typed_since.0.or_else(|| r.session_text.clone()), typed_since.1.or_else(|| r.session_script.clone()));
                return Ok(finish_restore(s, &mut g, &Restoring { session_text, session_script, ..r.clone() }, revision));
            }
            if s.revision() == j.session_rev {
                s.dirty = false;
                s.status = format!("Saved {} (project, revision {})", script_path.display(), g.revision);
                return Ok(
                    json!({"path": script_path.display().to_string(), "revision": g.revision, "written": true, "outcome": "completed", "recovered": true}),
                );
            }
        }
    }
    if opts.overwrite_external && matches!(g.project.external_state(&doc_id).map_err(failed)?, storycraft_project::ExternalState::Modified { .. }) {
        let a = g.project.accept_external(&doc_id, true).map_err(failed)?;
        kept.extend(a.adopted_copy);
    }
    let native = project_native(&s.script);
    if restoring.is_none() && !native.is_empty() && !opts.allow_native {
        return Err(pend(s, Pending::NativeFields { path: script_path, native }));
    }
    let planned = match (&restoring, &s.source) {
        (Some(r), _) => Ok((r.bytes.clone(), r.encoding, false, "restoredJournaledText", 0, Vec::new())),
        (None, Some(src)) => {
            let at = root.join(pristine_rel(&doc_id));
            plan_from_source(&src.doc, &s.script, Mode::InPlace, &opts, &script_path, &at).map(|plan| match plan {
                Plan::Skip => (src.doc.original_bytes().to_vec(), src.doc.encoding(), false, "unchanged", 0, Vec::new()),
                Plan::Write { bytes, encoding, kind, blocks, pristine, normalizations } => (bytes, encoding, pristine, kind, blocks, normalizations),
            })
        }
        (None, None) => Err(Stop::Failed("the project's script has no source to patch".into())),
    };
    let (bytes, encoding, keep_pristine, kind, blocks, normalizations) = match planned {
        Ok(x) => x,
        Err(Stop::Pending(p)) => return Err(pend(s, *p)),
        Err(Stop::Failed(m)) => return Err(CmdError::Failed(m)),
    };
    let was_written = restoring.is_some() || s.source.as_ref().is_none_or(|x| x.doc.original_bytes() != bytes.as_slice());
    let (rows, events_upto) = match &restoring {
        Some(r) => (r.rows.clone(), r.events_upto.unwrap_or(g.events_saved)),
        None => {
            let read = readback(&bytes, &[encoding], &s.script);
            let plan = g.plan(&s.script);
            let built = build_rows(s, &g.project, &doc_id, g.events_saved, true, &read, &plan)?;
            (built.rows, built.events_upto)
        }
    };
    let mut patches = g.pending();
    patches.extend(g.stale_answers());
    patches.extend(g.settings_patch(&s.script));
    let req = SaveRequest::new(bytes.clone(), rows).with_patches(patches.clone());
    let backup_before = g.last_backup.is_none_or(|t| t.elapsed() >= BACKUP_EVERY);
    let base = g.revision;
    match g.project.save(&doc_id, base, &req, &SaveOptions { backup_before, keep_pristine }) {
        Ok(out) => {
            if backup_before {
                g.last_backup = Some(Instant::now());
            }
            refresh_source(s, &script_path, &bytes, encoding);
            g.revision = out.revision;
            g.checkpoint(&patches);
            g.after_save();
            g.events_saved = events_upto;
            if keep_pristine {
                g.pristine = Some(root.join(pristine_rel(&doc_id)));
            }
            s.dirty = false;
            let (verse, verse_status) = crate::fountain_file::verse_report(&s.script);
            s.status = format!("Saved {} (project, revision {}){verse_status}", script_path.display(), out.revision);
            if let Some(r) = &restoring {
                return Ok(finish_restore(s, &mut g, r, out.revision));
            }
            if let Some(c) = &g.pristine {
                s.status.push_str(&format!("; the original is kept in {}", c.display()));
            }
            for k in &kept {
                s.status.push_str(&format!("; their version is kept in {}", k.display()));
            }
            if let Some(why) = keep_pending_autosave(s, &g) {
                s.status.push_str(&why);
            }
            Ok(json!({
                "path": script_path.display().to_string(), "revision": out.revision, "written": was_written, "outcome": kind,
                "rewrittenBlocks": blocks, "pristine": g.pristine.as_ref().map(|c| c.display().to_string()),
                "verseBlanksDropped": verse.map_or(0, |(_, n)| n),
                "normalizations": crate::fountain_file::normalizations_json(&normalizations),
                "kept": kept.iter().map(|k| k.display().to_string()).collect::<Vec<_>>(),
            }))
        }
        Err(e) => {
            // A journal that committed will be finished by the next recovery, whatever stopped this save.
            if matches!(e, StoreError::TargetBusy { .. }) || g.project.pending_save(&doc_id).ok().flatten().is_some() {
                g.unfinished_restore = None;
                g.journaled = Some(Journaled {
                    bytes,
                    encoding,
                    new_revision: base + 1,
                    patches,
                    session_rev: s.revision(),
                    keep_pristine,
                    events_upto,
                    restore: restoring.clone(),
                });
            }
            Err(store_error(s, e, &script_path, &doc_id))
        }
    }
}

/// `project.autosave`: keep the unsaved state outside the project (never in it).
pub(crate) fn autosave(s: &mut Session) -> CmdResult {
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    if s.autosave_dir.is_none() {
        return Ok(json!({"written": false, "reason": "no autosave folder"}));
    }
    let mut g = link.lock();
    if g.offer.is_some() {
        return Ok(json!({"written": false, "reason": "an autosave is waiting for an answer"}));
    }
    let Some(src) = &s.source else { return Ok(json!({"written": false, "reason": "no source"})) };
    let bytes = any_bytes(&src.doc, &s.script);
    let src_encoding = src.doc.encoding();
    let doc_id = g.doc_id.clone();
    let read = readback(&bytes, &[Encoding::Utf8, src_encoding], &s.script);
    let plan = g.plan(&s.script);
    let built = build_rows(s, &g.project, &doc_id, g.events_saved, false, &read, &plan)?;
    let mut patches = g.pending();
    patches.extend(g.stale_answers());
    patches.extend(g.settings_patch(&s.script));
    let req = SaveRequest::new(bytes, built.rows).with_patches(patches);
    // The text alone cannot carry native data or ids exactly: the whole script rides along (ADR-003 section 13).
    let payload = encode_payload(&s.script).map_err(CmdError::Failed)?;
    let kept = match g.project.write_autosave_with(&doc_id, &req, &payload) {
        Ok(()) => {
            g.payload_skipped = false;
            true
        }
        Err(StoreError::TooLarge { .. }) => {
            g.project.write_autosave(&doc_id, &req).map_err(failed)?;
            if !std::mem::replace(&mut g.payload_skipped, true) {
                s.status = "Autosave: the script is too large to be kept whole; only its text and ids are kept.".into();
            }
            false
        }
        Err(e) => return Err(failed(e)),
    };
    Ok(json!({"written": true, "bytes": req.text.len(), "patches": req.side.patches.len(), "scriptBytes": if kept { payload.len() } else { 0 }}))
}

/// `project.restoreAutosave`: the autosaved text, ids and edits replace what was opened.
pub(crate) fn restore_autosave(s: &mut Session) -> CmdResult {
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let mut g = link.lock();
    let Some(offer) = g.offer.take() else { return Err(CmdError::Failed("there is no autosave to restore".into())) };
    let rec = &offer.found.record.request;
    let (script, stamp, mut note) = match &offer.script {
        Some(exact) => {
            let n = exact.paras.len();
            (
                Script::clone(exact),
                Stamp { kept: n, fresh: 0, unmatched: 0 },
                format!("Restored the autosave: the script is back as it was, ids included ({n} blocks)"),
            )
        }
        None => {
            let encoding = s.source.as_ref().map(|x| x.doc.encoding());
            // Same order as `autosave` read it back to derive the identity rows: an export is UTF-8, a patch keeps the document's encoding.
            let doc = SourceDoc::open_with_encoding(&rec.text, Encoding::Utf8)
                .or_else(|e| encoding.map_or(Err(e), |x| SourceDoc::open_with_encoding(&rec.text, x)))
                .map_err(|e| CmdError::Failed(format!("the autosaved text cannot be read: {e:?}")))?;
            let mut script = doc.script().clone();
            // The row of an old block whose ambiguity is open has no paragraph: a twin must not take its id.
            let rows = review::without_open_ambiguities(&rec.identity.blocks, &rec.identity.ambiguities);
            let stamp = stamp_ids(&mut script, &rows);
            (script, stamp, format!("Restored the autosave: {} blocks kept their ids", stamp.kept))
        }
    };
    let source = s.source.take();
    s.reset_script(script);
    s.source = source;
    s.dirty = true;
    g.review.adopt_candidates(&s.script, &rec.identity.ambiguities);
    if let Err(why) = g.apply(&rec.side.patches) {
        note.push_str(&format!("; its edits of the project data were not restored ({why})"));
    }
    if offer.script.is_none() {
        apply_stored_settings(&mut s.script.settings, g.current(T_DOC_SETTINGS, &g.doc_id).ok().flatten());
        s.invalidate();
    }
    if !offer.native.is_empty() {
        note.push_str(&format!("; {}", native_note(&offer.native)));
    }
    s.status = note;
    Ok(json!({"restored": true, "stale": offer.stale, "idsKept": stamp.kept, "idsFresh": stamp.fresh, "exactScript": offer.script.is_some()}))
}

pub(crate) fn discard_autosave(s: &mut Session) -> CmdResult {
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let mut g = link.lock();
    g.offer = None;
    if s.autosave_dir.is_none() {
        return Ok(json!({"discarded": false}));
    }
    let doc = g.doc_id.clone();
    let removed = g.project.discard_autosave(&doc).map_err(failed)?;
    Ok(json!({"discarded": removed}))
}

/// `project.discardPristine`: the author confirmed the lossy save, the original copy can go.
pub(crate) fn discard_pristine(s: &mut Session) -> CmdResult {
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let mut g = link.lock();
    let doc = g.doc_id.clone();
    let removed = g.project.discard_pristine(&doc).map_err(failed)?;
    g.pristine = None;
    Ok(json!({"discarded": removed}))
}

/// `project.applyPatches`: one undo step that edits side-store rows. The stores' own actions
/// (SC-013) will plan their patches and call the same entry.
pub(crate) fn apply_patches(s: &mut Session, v: &Value) -> CmdResult {
    refuse_in_collab(s)?;
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let patches = author_patches(&link, v)?;
    let n = patches.len();
    apply_group(s, &link, "Edit project data", patches, &[])?;
    Ok(json!({"patches": n}))
}

/// The patches of a command, refused unless every one names a declared table the author edits.
fn author_patches(link: &ProjectLink, v: &Value) -> Result<Vec<SidePatch>, CmdError> {
    let patches: Vec<SidePatch> = serde_json::from_value(v.get("patches").cloned().unwrap_or(Value::Null))
        .map_err(|e| CmdError::Params(format!("`patches` ([{{table, id, expect, value}}]) is required: {e}")))?;
    if patches.is_empty() {
        return Err(CmdError::Params("`patches` is empty".into()));
    }
    for patch in &patches {
        storycraft_project::ids::validate_row_id(&patch.id).map_err(|e| CmdError::Params(e.to_string()))?;
        match link.with_project(|pr| pr.side_class(&patch.table)) {
            Ok(Some(SideClass::Author)) => {}
            Ok(Some(_)) => return Err(CmdError::Params(format!("`{}` is not a table the author edits", patch.table))),
            Ok(None) => return Err(CmdError::Params(format!("`{}` is not a declared table", patch.table))),
            Err(e) => return Err(failed(e)),
        }
    }
    Ok(patches)
}

/// Run `edits` on the script and `patches` on the side rows as one undo step. The text goes first:
/// the rows apply all or nothing, and a refused step puts the script back.
pub(crate) fn apply_group(
    s: &mut Session,
    link: &ProjectLink,
    label: &'static str,
    patches: Vec<SidePatch>,
    edits: &[storycraft_bible::TextEdit],
) -> Result<(), CmdError> {
    let effect: SideEffect = Arc::new(patches.clone());
    s.group(label, |s| {
        if !edits.is_empty() {
            storycraft_bible::apply_text_edits(&mut s.script, edits).map_err(|e| e.to_string())?;
        }
        link.apply(&patches).map(|()| ((), Some(effect)))
    })
    .map_err(|e| CmdError::Failed(group_error(e)))
}

/// What `bible.apply` takes of a script edit (see [`storycraft_bible::TextEdit`]).
/// The standing of a row moves only through the dedicated transitions: a new machine-made row is never
/// canon, the provenance of a row never changes, and a non-manual row reaches canon only as `promote`
/// writes it (status and a named confirmer, nothing else touched).
fn check_standings(patches: &[SidePatch]) -> Result<(), CmdError> {
    let refuse = |p: &SidePatch, why: &str| Err(CmdError::Failed(format!("{}/{}: {why}", p.table, p.id)));
    let field = |row: &Value, key: &str| row.get(key).and_then(Value::as_str).map(str::to_string);
    for p in patches.iter().filter(|p| p.table != storycraft_bible::T_ALIAS) {
        let Some(new) = &p.value else { continue };
        let canon = field(new, "status").as_deref() == Some("canonical");
        let Some(old) = &p.expect else {
            if canon && field(new, "provenance").as_deref() != Some("manual") {
                return refuse(p, "a new machine-made entry cannot start as canon");
            }
            continue;
        };
        if field(old, "provenance") != field(new, "provenance") {
            return refuse(p, "the provenance of an entry does not change");
        }
        let was_canon = field(old, "status").as_deref() == Some("canonical");
        if canon && !was_canon && field(old, "provenance").as_deref() != Some("manual") {
            let mut promoted = old.clone();
            if let (Some(o), Some(by)) = (promoted.as_object_mut(), new.get("confirmed_by")) {
                o.insert("status".into(), Value::String("canonical".into()));
                o.insert("confirmed_by".into(), by.clone());
            }
            if promoted != *new {
                return refuse(p, "a machine-made entry becomes canon only through a confirmation, changing nothing else");
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct BibleTextEdit {
    para: usize,
    start: usize,
    end: usize,
    expected: String,
    replacement: String,
}

/// `bible.apply`: the patches of a bible action, checked against the live bible, as one undo step.
/// `action: "rename"` also carries the script `edits` of a rename in the same step.
pub(crate) fn bible_apply(s: &mut Session, v: &Value) -> CmdResult {
    refuse_in_collab(s)?;
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let patches = author_patches(&link, v)?;
    if let Some(p) = patches.iter().find(|p| !storycraft_bible::TABLES.contains(&p.table.as_str())) {
        return Err(CmdError::Params(format!("`{}` is not a story bible table", p.table)));
    }
    let rename = match p::str(v, "action") {
        None | Some("edit") => false,
        Some("rename") => true,
        Some(other) => return Err(CmdError::Params(format!("unknown action `{other}` (edit, rename)"))),
    };
    let edits: Vec<BibleTextEdit> = match v.get("edits") {
        None | Some(Value::Null) => Vec::new(),
        Some(e) => serde_json::from_value(e.clone())
            .map_err(|e| CmdError::Params(format!("`edits` ([{{para, start, end, expected, replacement}}]) is malformed: {e}")))?,
    };
    if !edits.is_empty() && !rename {
        return Err(CmdError::Params("`edits` belong to the rename action".into()));
    }
    let edits: Vec<storycraft_bible::TextEdit> = edits
        .into_iter()
        .map(|e| storycraft_bible::TextEdit { para: e.para, start: e.start, end: e.end, expected: e.expected, replacement: e.replacement })
        .collect();
    let mut bible = link.load_bible().map_err(failed)?;
    bible.apply(&patches).map_err(|e| CmdError::Failed(e.to_string()))?;
    check_standings(&patches)?;
    let (n, m) = (patches.len(), edits.len());
    let mut patches = patches;
    let anchors = annotation::transport_patches(s, &link, &edits)?;
    let moved = anchors.len();
    patches.extend(anchors);
    apply_group(s, &link, if rename { "Rename character" } else { "Edit story bible" }, patches, &edits)?;
    Ok(json!({"patches": n, "edits": m, "anchors": moved}))
}

/// The blocks that need a look after the script was reconciled with the saved ones, as JSON.
fn review_value(s: &Session) -> Value {
    let Some(link) = &s.project else { return json!({"open": false}) };
    let g = link.lock();
    let mut v = g.review.to_json(&s.script, &|item| g.decision(item));
    v["open"] = json!(true);
    v
}

/// `project.identityReview`.
pub(crate) fn identity_review(s: &Session) -> CmdResult {
    Ok(review_value(s))
}

impl Session {
    /// The story bible of the open project (`None` without one), unsaved edits included.
    pub fn bible(&self) -> Option<Result<storycraft_bible::Bible, String>> {
        self.project.as_ref().map(ProjectLink::load_bible)
    }

    /// What a cached bible was read at: the project folder, its saved revision and the side-row epoch.
    pub fn bible_key(&self) -> Option<(PathBuf, i64, u64)> {
        self.project.as_ref().map(|l| (l.root(), l.revision(), l.side_epoch()))
    }

    /// The live rows of one side table of the open project.
    pub fn side_rows(&self, table: &str) -> Option<Result<Vec<(String, Value)>, String>> {
        self.project.as_ref().map(|l| l.live_rows(table))
    }

    /// What `project.identityReview` returns, without running a command (a window can ask every frame
    /// without ending the typing run).
    pub fn identity_review(&self) -> Value {
        review_value(self)
    }
}

/// `project.confirmBlock`: the author says a block of the saved version is (`same`) or is not one of the
/// paragraphs that could be it. One undo step; the answer is kept at the next save and read by the next open.
pub(crate) fn confirm_block(s: &mut Session, v: &Value) -> CmdResult {
    refuse_in_collab(s)?;
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let old: BlockId = p::req_str(v, "old")?.parse().map_err(|_| CmdError::Params("`old` is not a block id".into()))?;
    let same = p::bool(v, "same").ok_or_else(|| CmdError::Params("`same` (bool) is required".into()))?;
    let item = link.lock().review.items.iter().find(|i| i.old == old).cloned();
    let item = item.ok_or_else(|| CmdError::Params(format!("block {old} is not waiting for an answer")))?;
    let at = |id: BlockId| s.script.paras.iter().position(|p| p.id == Some(id));
    let (restamp, value) = if same {
        if at(old).is_some() {
            return Err(CmdError::Failed("that block is already in the script".into()));
        }
        let live: Vec<(BlockId, usize)> = item.candidates.iter().filter_map(|c| at(*c).map(|k| (*c, k))).collect();
        let named = p::str(v, "candidate");
        let pick = match (named, live.as_slice()) {
            (Some(c), _) => live.iter().find(|(id, _)| id.to_string() == c),
            (None, [one]) => Some(one),
            (None, _) => return Err(CmdError::Params("several paragraphs could be this block: name one with `candidate`".into())),
        };
        let Some(&(_, k)) = pick else { return Err(CmdError::Params("`candidate` is not a paragraph that could be this block".into())) };
        let fp = Fingerprint::of(&s.script.paras[k].text);
        // A save that retired `old` only lets it come back under its exact last text.
        let retired = link.with_project(|pr| pr.tombstone(&old.to_string())).map_err(failed)?;
        if retired.is_some_and(|t| t.revived_at_revision.is_none() && t.last_fingerprint != fp.as_str()) {
            return Err(CmdError::Failed("a save retired that id for its previous text: save once more, then answer".into()));
        }
        (Some((k, fp.clone())), Decision::row(true, &[fp.as_str().to_string()], now_ms()))
    } else {
        (None, Decision::row(false, &item.fingerprints, now_ms()))
    };
    let patch = SidePatch {
        table: T_CORRESPONDENCE.into(),
        id: old.to_string(),
        expect: link.side_row(T_CORRESPONDENCE, &old.to_string()).map_err(CmdError::Failed)?,
        value: Some(value),
    };
    if patch.expect == patch.value {
        return Ok(json!({"old": old.to_string(), "same": same, "changed": false}));
    }
    let patches = vec![patch];
    let effect: SideEffect = Arc::new(patches.clone());
    let label = if same { "Confirm block identity" } else { "Mark block as new" };
    s.group(label, |s| {
        link.apply(&patches)?;
        if let Some((k, fp)) = restamp.clone() {
            s.identity.expect_revival(old, fp);
            s.script.paras[k].id = Some(old);
        }
        Ok::<_, String>(((), Some(effect)))
    })
    .map_err(|e| CmdError::Failed(group_error(e)))?;
    if let Some((k, _)) = restamp
        && s.script.paras.get(k).and_then(|p| p.id) != Some(old)
    {
        s.undo();
        return Err(CmdError::Failed("the identity registry refused that id: nothing changed".into()));
    }
    s.status = if same { "Kept the identity of the block".into() } else { "Marked the block as new".into() };
    Ok(json!({"old": old.to_string(), "same": same, "changed": true}))
}

pub(crate) fn group_error(e: crate::GroupError<String>) -> String {
    match e {
        crate::GroupError::Failed(why) => why,
        crate::GroupError::Open => "an action is in progress".into(),
        crate::GroupError::Panicked => "internal error (nothing changed)".into(),
        crate::GroupError::Collaboration => "project data cannot change while collaboration is on".into(),
    }
}

/// `project.status`.
pub(crate) fn status(s: &Session) -> CmdResult {
    let Some(link) = &s.project else { return Ok(json!({"open": false})) };
    let g = link.lock();
    Ok(json!({
        "open": true, "root": g.root.display().to_string(), "doc": g.doc_id, "path": g.script_path.display().to_string(),
        "revision": g.revision, "pendingPatches": g.pending().len(), "dirty": s.dirty,
        "pristine": g.pristine.as_ref().map(|c| c.display().to_string()),
        "autosaveOffered": g.offer.as_ref().map(offer_json),
    }))
}

impl Session {
    /// Close the project cleanly: manifest hints, a copy of the text, rotation of the copies. With
    /// `discard_autosave` the unsaved changes are given up for good. The script stays as it is.
    pub fn close_project(&mut self, discard_autosave: bool) -> Result<(), String> {
        let Some(link) = self.project.take() else { return Ok(()) };
        self.side_effects = None;
        let Ok(mutex) = Arc::try_unwrap(link.shared) else { return Err("the project is still in use".into()) };
        let inner = mutex.into_inner().unwrap_or_else(|e| e.into_inner());
        let Inner { project, doc_id, offer, .. } = inner;
        // An autosave nobody answered about is the only copy of work lost to a crash.
        if discard_autosave && offer.is_none() {
            let _ = project.discard_autosave(&doc_id);
        }
        project.close(&BackupPolicy::default(), now_ms()).map_err(|e| format!("the project was not closed cleanly: {e}"))
    }
}

impl Session {
    /// Drop the open project and its connection without a clean close: nothing is written, so the
    /// database file can be replaced. The script stays as it is.
    pub(crate) fn release_project(&mut self) -> Result<(), CmdError> {
        let Some(link) = self.project.take() else { return Ok(()) };
        self.side_effects = None;
        match Arc::try_unwrap(link.shared) {
            Ok(_) => Ok(()),
            Err(shared) => {
                let link = ProjectLink { shared };
                self.side_effects = Some(Box::new(Hook(link.clone())));
                self.project = Some(link);
                Err(CmdError::Failed("the project is still in use".into()))
            }
        }
    }
}

/// `project.close`: close and start from a blank script (the project's file is not a standalone file).
pub(crate) fn close(s: &mut Session, v: &Value) -> CmdResult {
    if s.project.is_none() {
        return Err(CmdError::Disabled("no project is open".into()));
    }
    s.close_project(p::bool(v, "discardAutosave").unwrap_or(false)).map_err(CmdError::Failed)?;
    s.reset_script(Script::new());
    s.path = None;
    s.status = "Closed the project".into();
    Ok(json!({"closed": true}))
}
