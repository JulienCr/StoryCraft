//! Project notes in a session (SC-015a): the `annotation.*` commands, the live list with each note's
//! standing, and the transport of passage anchors through a known command.
//!
//! One row of the author table `annotation` per note, keyed by the note id. Every change is a
//! compare-and-set patch run through `apply_group`, so it is one undo step. The standing of a note
//! (resolved, ambiguous, orphaned, passage lost) is computed from the script and the identity state
//! each time and never stored.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use scriptcraft_doc::{BlockId, Element, Script};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use storycraft_annotation::{
    Anchor, AnchorKind, Annotation, Category, Change, NewAnnotation, Origin, Resolution, Status, T_ANNOTATION, TextChange, Transport, resolve,
    transport,
};
use storycraft_project::{SideClass, SidePatch};

use super::{ProjectLink, apply_group, new_id, now_ms, refuse_in_collab};
use crate::{CmdError, CmdResult, Session, p};

/// Where a note stands against the script and the identity state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorState {
    Resolved,
    /// The block is waiting for an answer in the "Links to check" review, or the passage fits several places.
    Ambiguous,
    /// The block or scene is gone: the note keeps its dead id and waits for a repair.
    Orphaned,
    /// The block is there, the quoted words are not.
    PassageLost,
}

impl AnchorState {
    fn id(self) -> &'static str {
        match self {
            AnchorState::Resolved => "resolved",
            AnchorState::Ambiguous => "ambiguous",
            AnchorState::Orphaned => "orphaned",
            AnchorState::PassageLost => "passage_lost",
        }
    }
}

/// A note with its live standing.
#[derive(Clone, Debug, PartialEq)]
pub struct AnnotationView {
    pub note: Annotation,
    pub state: AnchorState,
    /// The paragraph holding the target block (for a scene note, its heading), when it is in the script.
    pub para: Option<usize>,
    /// Where the quoted passage is now, for a resolved passage note.
    pub range: Option<Range<usize>>,
    /// The scene the target block is in, read from the script and never stored in the note.
    pub scene_id: Option<String>,
}

impl AnnotationView {
    fn to_json(&self) -> Value {
        let n = &self.note;
        json!({
            "id": n.id, "anchor": n.anchor, "text": n.text, "category": n.category, "private": n.private, "status": n.status,
            "author": n.author, "origin": n.origin, "createdMs": n.created_ms, "editedMs": n.edited_ms, "resolvedMs": n.resolved_ms,
            "revisions": n.revisions, "media": n.media, "state": self.state.id(), "para": self.para,
            "range": self.range.as_ref().map(|r| json!([r.start, r.end])), "sceneId": self.scene_id,
        })
    }
}

/// Notes by kind, for what an export leaves out. A row this version cannot read counts in all three
/// fields: an export must assume the worst of a note it cannot see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AnnotationCounts {
    pub total: usize,
    pub private: usize,
    /// Rows a newer version wrote that this one cannot read; they are never rewritten.
    pub unreadable: usize,
}

fn enum_param<T: DeserializeOwned>(v: &Value, key: &str) -> Result<Option<T>, CmdError> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(x) => {
            serde_json::from_value(x.clone()).map(Some).map_err(|_| CmdError::Params(format!("`{key}` has a value this version does not know")))
        }
    }
}

fn block_param(v: &Value, key: &str) -> Result<BlockId, CmdError> {
    p::req_str(v, key)?.parse().map_err(|_| CmdError::Params(format!("`{key}` is not a block id")))
}

/// The live notes of the open document, each with its standing: the table is project-wide, a note names its document.
pub(super) fn views(script: &Script, link: &ProjectLink) -> Result<Vec<AnnotationView>, String> {
    let rows = link.live_rows(T_ANNOTATION)?;
    let doc = link.doc_id();
    let ambiguous: HashSet<String> = {
        let g = link.lock();
        g.review.open_ids(script, &|item| g.decision(item))
    };
    let at: HashMap<String, usize> = script.paras.iter().enumerate().filter_map(|(i, p)| p.id.map(|id| (id.to_string(), i))).collect();
    let scene_of = |para: usize| storycraft_identity::scene_id_of(script, para).map(|s| s.0.to_string());
    let mut out: Vec<AnnotationView> = rows
        .iter()
        .filter_map(|(_, row)| Annotation::from_row(row))
        .filter(|note| note.anchor.doc_id == doc)
        .map(|note| {
            let target = match note.anchor.kind {
                AnchorKind::Document => None,
                AnchorKind::Scene => note.anchor.scene_id.clone(),
                AnchorKind::Block | AnchorKind::Selection => note.anchor.block_id.clone(),
            };
            let mut view = AnnotationView { state: AnchorState::Resolved, para: None, range: None, scene_id: None, note };
            let Some(target) = target else { return view };
            let para =
                at.get(&target).copied().filter(|i| view.note.anchor.kind != AnchorKind::Scene || script.paras[*i].element == Element::SceneHeading);
            view.state = match para {
                None if ambiguous.contains(&target) => AnchorState::Ambiguous,
                None => AnchorState::Orphaned,
                Some(_) => AnchorState::Resolved,
            };
            if let (Some(i), AnchorState::Resolved) = (para, view.state) {
                view.para = Some(i);
                view.scene_id = scene_of(i);
                match resolve(&view.note.anchor, &script.paras[i].text) {
                    Resolution::Whole => {}
                    Resolution::At(r) => view.range = Some(r),
                    Resolution::Ambiguous(_) => view.state = AnchorState::Ambiguous,
                    Resolution::PassageLost => view.state = AnchorState::PassageLost,
                }
            }
            view
        })
        .collect();
    // Document notes first, then script order, the notes without a block last.
    let rank = |v: &AnnotationView| match (v.note.anchor.kind, v.para) {
        (AnchorKind::Document, _) => 0,
        (_, Some(_)) => 1,
        _ => 2,
    };
    out.sort_by(|a, b| {
        (rank(a), a.para, a.range.as_ref().map(|r| r.start), a.note.created_ms, &a.note.id).cmp(&(
            rank(b),
            b.para,
            b.range.as_ref().map(|r| r.start),
            b.note.created_ms,
            &b.note.id,
        ))
    });
    Ok(out)
}

impl Session {
    /// The project notes of the open project with their standing, unsaved edits included (`None` without a project).
    pub fn annotations(&self) -> Option<Result<Vec<AnnotationView>, String>> {
        self.project.as_ref().map(|link| views(&self.script, link))
    }

    /// How many notes the project holds, for the inventory of what a `.fountain` export leaves out.
    pub fn annotation_counts(&self) -> Option<Result<AnnotationCounts, String>> {
        let link = self.project.as_ref()?;
        Some(link.live_rows(T_ANNOTATION).map(|rows| {
            let notes: Vec<Option<Annotation>> = rows.iter().map(|(_, r)| Annotation::from_row(r)).collect();
            let unreadable = notes.iter().filter(|n| n.is_none()).count();
            let private = notes.iter().flatten().filter(|n| n.private).count() + unreadable;
            AnnotationCounts { total: notes.len(), private, unreadable }
        }))
    }
}

pub(super) fn open(s: &Session) -> Result<ProjectLink, CmdError> {
    refuse_in_collab(s)?;
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    if !matches!(link.with_project(|pr| pr.side_class(T_ANNOTATION)), Ok(Some(SideClass::Author))) {
        return Err(CmdError::Disabled("this project cannot keep notes (it was opened read-only)".into()));
    }
    Ok(link)
}

/// Refuse a change that would push one save past the store's row limit: the save would be refused whole
/// and every later one with it, until the author undid work.
pub(super) fn check_room(link: &ProjectLink) -> Result<(), CmdError> {
    let max = link.with_project(|pr| pr.limits().max_side_rows);
    if link.pending_patches().len() >= max {
        return Err(CmdError::Failed(format!(
            "{max} project changes are waiting to be saved, which is the most one save takes: save the project first"
        )));
    }
    Ok(())
}

/// The anchor a command names: `{"kind": "document" | "scene" (scene) | "block" (block) | "selection"}`.
/// A selection is the session's own, or `block` with `start` and `end`.
fn anchor_param(s: &Session, link: &ProjectLink, v: &Value) -> Result<Anchor, CmdError> {
    let kind: AnchorKind = enum_param(v, "kind")?.ok_or_else(|| CmdError::Params("`anchor.kind` is required".into()))?;
    let doc = link.lock().doc_id.clone();
    let para_of =
        |id: BlockId| s.script.paras.iter().position(|q| q.id == Some(id)).ok_or_else(|| CmdError::Params(format!("no block has the id {id}")));
    match kind {
        AnchorKind::Document => Ok(Anchor::document(&doc)),
        AnchorKind::Scene => {
            let scene = block_param(v, "scene")?;
            if !storycraft_identity::scene_exists(&s.script, storycraft_identity::SceneId(scene)) {
                return Err(CmdError::Params(format!("no scene has the id {scene}")));
            }
            Ok(Anchor::scene(&doc, &scene.to_string()))
        }
        AnchorKind::Block => {
            let block = block_param(v, "block")?;
            para_of(block)?;
            Ok(Anchor::block(&doc, &block.to_string()))
        }
        AnchorKind::Selection => {
            let (para, start, end) = match v.get("block") {
                Some(_) => (para_of(block_param(v, "block")?)?, p::req_usize(v, "start")?, p::req_usize(v, "end")?),
                None => {
                    let (a, b) = s.sel.ordered();
                    if a.para != b.para {
                        return Err(CmdError::Params(
                            "a passage note covers one block: put the note on the scene, or select inside one block".into(),
                        ));
                    }
                    (a.para, a.off, b.off)
                }
            };
            let Some(para) = s.script.paras.get(para) else { return Err(CmdError::Params("the selection is outside the script".into())) };
            let id = para.id.ok_or_else(|| CmdError::Failed("this paragraph has no identity yet".into()))?;
            Anchor::selection(&doc, &id.to_string(), &para.text, start, end).map_err(|e| CmdError::Params(e.to_string()))
        }
    }
}

/// The stored row of note `id` and the note it holds.
pub(super) fn stored(link: &ProjectLink, v: &Value) -> Result<(Value, Annotation), CmdError> {
    let id = p::req_str(v, "id")?;
    let row = link.side_row(T_ANNOTATION, id).map_err(CmdError::Failed)?.ok_or_else(|| CmdError::Params(format!("no note has the id {id}")))?;
    let note = Annotation::from_row(&row).ok_or_else(|| CmdError::Failed("the stored note cannot be read".into()))?;
    Ok((row, note))
}

pub(super) fn invalid(e: storycraft_annotation::AnnotationError) -> CmdError {
    CmdError::Params(e.to_string())
}

/// Write `next` over `row` as one undo step, or say nothing changed.
pub(super) fn replace(s: &mut Session, link: &ProjectLink, label: &'static str, row: Value, next: Option<Annotation>, id: &str) -> CmdResult {
    let value = next.as_ref().map(Annotation::to_row);
    if value.as_ref() == Some(&row) {
        return Ok(json!({"id": id, "changed": false}));
    }
    check_room(link)?;
    apply_group(s, link, label, vec![SidePatch { table: T_ANNOTATION.into(), id: id.into(), expect: Some(row), value }], &[])?;
    Ok(json!({"id": id, "changed": true}))
}

/// `annotation.create`.
pub(crate) fn create(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    check_room(&link)?;
    let anchor = anchor_param(s, &link, v.get("anchor").ok_or_else(|| CmdError::Params("`anchor` is required".into()))?)?;
    let new = NewAnnotation {
        anchor,
        text: p::req_str(v, "text")?.to_string(),
        category: enum_param::<Category>(v, "category")?,
        private: p::bool(v, "private"),
        author: p::str(v, "author").unwrap_or("").to_string(),
        origin: enum_param::<Origin>(v, "origin")?.unwrap_or(Origin::Human),
    };
    let id = new_id();
    let note = Annotation::create(&id, new, now_ms()).map_err(invalid)?;
    apply_group(s, &link, "Add note", vec![SidePatch { table: T_ANNOTATION.into(), id: id.clone(), expect: None, value: Some(note.to_row()) }], &[])?;
    Ok(json!({"id": id, "changed": true}))
}

/// `annotation.edit`.
pub(crate) fn edit(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    let change = Change {
        text: p::str(v, "text").map(str::to_string),
        category: enum_param(v, "category")?,
        private: p::bool(v, "private"),
        author: p::str(v, "author").map(str::to_string),
    };
    let next = note.edited(&change, now_ms()).map_err(invalid)?;
    replace(s, &link, "Edit note", row, Some(next), &note.id)
}

/// `annotation.setStatus`.
pub(crate) fn set_status(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    let status: Status =
        enum_param(v, "status")?.filter(Status::is_known).ok_or_else(|| CmdError::Params("`status` (open | resolved) is required".into()))?;
    let label = if status == Status::Resolved { "Resolve note" } else { "Reopen note" };
    replace(s, &link, label, row, Some(note.with_status(status, now_ms())), &note.id)
}

/// `annotation.delete`.
pub(crate) fn delete(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    replace(s, &link, "Delete note", row, None, &note.id)
}

/// `annotation.reanchor`: point the note at another target; the text and history stay.
pub(crate) fn reanchor(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    let anchor = anchor_param(s, &link, v.get("anchor").ok_or_else(|| CmdError::Params("`anchor` is required".into()))?)?;
    let next = note.reanchored(anchor, now_ms()).map_err(invalid)?;
    replace(s, &link, "Move note", row, Some(next), &note.id)
}

/// `annotation.detach`: keep the note as a general note of the document.
pub(crate) fn detach(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    let next = note.reanchored(note.anchor.to_document(), now_ms()).map_err(invalid)?;
    replace(s, &link, "Keep note as general note", row, Some(next), &note.id)
}

/// `annotation.restoreRevision`.
pub(crate) fn restore_revision(s: &mut Session, v: &Value) -> CmdResult {
    let link = open(s)?;
    let (row, note) = stored(&link, v)?;
    let next = note.restored(p::req_usize(v, "index")?, now_ms()).map_err(invalid)?;
    replace(s, &link, "Restore note version", row, Some(next), &note.id)
}

/// `annotation.list`.
pub(crate) fn list(s: &mut Session, _: &Value) -> CmdResult {
    let link = s.project.clone().ok_or_else(|| CmdError::Disabled("no project is open".into()))?;
    let all = views(&s.script, &link).map_err(CmdError::Failed)?;
    Ok(Value::Array(all.iter().map(AnnotationView::to_json).collect()))
}

/// The patches that carry the passage notes of the touched blocks through `edits`, the text edits of a
/// known command (a rename), so the command and the anchors are one undo step. A passage that cannot be
/// carried is left alone: it resolves by its quote or shows as lost.
pub(crate) fn transport_patches(s: &Session, link: &ProjectLink, edits: &[storycraft_bible::TextEdit]) -> Result<Vec<SidePatch>, CmdError> {
    if edits.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for view in views(&s.script, link).map_err(CmdError::Failed)? {
        let (AnchorKind::Selection, AnchorState::Resolved, Some(para), Some(range)) =
            (view.note.anchor.kind, view.state, view.para, view.range.clone())
        else {
            continue;
        };
        let mine: Vec<&storycraft_bible::TextEdit> = edits.iter().filter(|e| e.para == para).collect();
        if mine.is_empty() {
            continue;
        }
        let changes: Vec<TextChange> = mine.iter().map(|e| TextChange { start: e.start, end: e.end, new_len: e.replacement.len() }).collect();
        let mut text = s.script.paras[para].text.clone();
        let mut ordered = mine.clone();
        ordered.sort_by_key(|e| std::cmp::Reverse(e.start));
        for e in ordered {
            if text.get(e.start..e.end).is_none() {
                return Err(CmdError::Failed("a rename edit does not fit the paragraph".into()));
            }
            text.replace_range(e.start..e.end, &e.replacement);
        }
        let Transport::Moved(anchor) = transport(&view.note.anchor, range, &changes, &text) else { continue };
        let expect = link.side_row(T_ANNOTATION, &view.note.id).map_err(CmdError::Failed)?;
        let value = Annotation { anchor: *anchor, ..view.note.clone() }.to_row();
        out.push(SidePatch { table: T_ANNOTATION.into(), id: view.note.id.clone(), expect, value: Some(value) });
    }
    Ok(out)
}
