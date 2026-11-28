//! What a request is made of: the paragraphs the author selected, the rest of their scene, the canonical bible
//! facts of the scene's cast and the notes of the scene, the script notes and the project notes (ADR-005 decision 7, ★11).
//!
//! Nothing is truncated: a context over the limits is a visible refusal, never a silent cut.

use scriptcraft_doc::Element;
use scriptcraft_engine::Session;
use storycraft_ai::doc::{Block, Doc};
use storycraft_ai::pack::{ContextPack, PackBuilder, PackError, PackLimits, SourceRef};
use storycraft_bible::{Bible, CanonStatus, EntityRef};

use crate::i18n::Language;

/// Most paragraphs a single request may target.
pub const MAX_TARGETS: usize = 8;
/// Paragraphs kept on each side of the targets when the whole scene does not fit the limits.
const WINDOW: usize = 6;

/// The paragraphs a request is about, all in one scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub targets: Vec<usize>,
    pub scene_index: usize,
    pub scene_id: String,
    /// Scene heading, for the status line.
    pub heading: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    NoProject,
    NoTarget,
    NoScene,
    SeveralScenes,
    TooManyTargets(usize),
    Pack(PackError),
    /// The project notes could not be read, so what would go with the request is unknown.
    Notes(String),
}

impl Refusal {
    pub fn message(&self, lang: Language) -> String {
        match self {
            Refusal::NoProject => lang.text("The assistant needs a project: create or open one first.").into(),
            Refusal::NoTarget => lang.text("Select a passage, or put the caret in a line of dialogue or action.").into(),
            Refusal::NoScene => lang.text("The selection is before the first scene heading.").into(),
            Refusal::SeveralScenes => lang.text("The selection spans several scenes: select inside one scene.").into(),
            Refusal::TooManyTargets(n) => lang.format(
                "{n} paragraphs selected, the limit is {max}: narrow the selection.",
                &[("n", n.to_string()), ("max", MAX_TARGETS.to_string())],
            ),
            Refusal::Pack(PackError::TooLarge { bytes, max }) => lang.format(
                "The context is too large ({bytes} bytes, limit {max}): narrow the selection.",
                &[("bytes", bytes.to_string()), ("max", max.to_string())],
            ),
            Refusal::Pack(PackError::TooManySpans { count, max }) => lang.format(
                "The context has too many passages ({count}, limit {max}): narrow the selection.",
                &[("count", count.to_string()), ("max", max.to_string())],
            ),
            Refusal::Pack(PackError::UnknownBlock(_)) => {
                lang.text("A selected paragraph has no identity yet: save the project and try again.").into()
            }
            Refusal::Notes(e) => lang.format("The project notes could not be read: {e}", &[("e", e.clone())]),
        }
    }
}

/// The paragraphs of the selection that a rewrite can target: text that is not a heading, with an identity.
pub fn selection(session: &Session) -> Result<Selection, Refusal> {
    if !session.has_project() {
        return Err(Refusal::NoProject);
    }
    let (a, b) = session.sel.ordered();
    let targets: Vec<usize> = (a.para..=b.para)
        .filter(|&i| session.script.paras.get(i).is_some_and(|p| p.element != Element::SceneHeading && !p.text.trim().is_empty() && p.id.is_some()))
        .collect();
    if targets.is_empty() {
        return Err(Refusal::NoTarget);
    }
    if targets.len() > MAX_TARGETS {
        return Err(Refusal::TooManyTargets(targets.len()));
    }
    let scenes: Vec<Option<usize>> = targets.iter().map(|&i| session.script.scene_of(i)).collect();
    let Some(Some(scene_index)) = scenes.first().copied() else { return Err(Refusal::NoScene) };
    if scenes.iter().any(|s| *s != Some(scene_index)) {
        return Err(Refusal::SeveralScenes);
    }
    let scene = session.script.scenes().into_iter().nth(scene_index).ok_or(Refusal::NoScene)?;
    let scene_id = session.script.block_id(scene.para).map(|id| id.to_string()).ok_or(Refusal::NoScene)?;
    Ok(Selection { targets, scene_index, scene_id, heading: scene.heading })
}

fn block_of(session: &Session, para: usize, scene_id: &str) -> Option<Block> {
    let p = session.script.paras.get(para)?;
    Some(Block { block_id: p.id?.to_string(), scene_id: scene_id.to_string(), text: p.text.clone() })
}

/// The pack of a request: targets first, then the scene around them, the bible, the notes.
pub fn build(session: &Session, sel: &Selection, document_id: &str, bible: Option<&Bible>) -> Result<ContextPack, Refusal> {
    let scene = session.script.scenes().into_iter().nth(sel.scene_index).ok_or(Refusal::NoScene)?;
    let blocks = |range: std::ops::Range<usize>| -> Vec<Block> {
        range
            .filter(|i| !sel.targets.contains(i))
            .filter(|&i| session.script.paras.get(i).is_some_and(|p| !p.text.trim().is_empty()))
            .filter_map(|i| block_of(session, i, &sel.scene_id))
            .collect()
    };
    let doc_of = |neighbours: Vec<Block>| {
        let mut all: Vec<Block> = sel.targets.iter().filter_map(|&i| block_of(session, i, &sel.scene_id)).collect();
        all.extend(neighbours);
        Doc { document_id: document_id.to_string(), revision: session.revision(), blocks: all }
    };
    let first = *sel.targets.first().unwrap_or(&scene.para);
    let last = *sel.targets.last().unwrap_or(&scene.para);
    let around = blocks(first.saturating_sub(WINDOW).max(scene.para)..(last + WINDOW + 1).min(scene.end));
    let whole = blocks(scene.para..scene.end);
    match assemble(session, sel, &doc_of(whole), bible, &sel.targets, scene.para..scene.end) {
        Err(Refusal::Pack(PackError::TooLarge { .. } | PackError::TooManySpans { .. })) => {
            assemble(session, sel, &doc_of(around), bible, &sel.targets, scene.para..scene.end)
        }
        other => other,
    }
}

fn assemble(
    session: &Session,
    sel: &Selection,
    doc: &Doc,
    bible: Option<&Bible>,
    targets: &[usize],
    scene_paras: std::ops::Range<usize>,
) -> Result<ContextPack, Refusal> {
    let mut builder = PackBuilder::new(doc, PackLimits::default());
    for &i in targets {
        let id = session.script.block_id(i).map(|b| b.to_string()).unwrap_or_default();
        builder = builder.target(&id).map_err(Refusal::Pack)?;
    }
    for block in
        doc.blocks.iter().filter(|b| !targets.iter().any(|&i| session.script.block_id(i).map(|id| id.to_string()).as_deref() == Some(&b.block_id)))
    {
        builder = builder.neighbour(&block.block_id).map_err(Refusal::Pack)?;
    }
    if let Some(bible) = bible {
        for (id, text) in canon_texts(bible, session, sel.scene_index, &doc.document_id) {
            let source = SourceRef { document_id: doc.document_id.clone(), scene_id: String::new(), block_id: id };
            builder = builder.bible_fact(source, &text);
        }
    }
    for note in notes_of(session, scene_paras).map_err(Refusal::Notes)? {
        let source = SourceRef { document_id: doc.document_id.clone(), scene_id: sel.scene_id.clone(), block_id: note.block_id };
        builder = if note.private { builder.private_note(source, &note.text) } else { builder.note(source, &note.text) };
    }
    builder.build().map_err(Refusal::Pack)
}

/// The canonical sheets and facts of the characters with a cue in the scene: `(entity id, text)`.
fn canon_texts(bible: &Bible, session: &Session, scene_index: usize, document_id: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(cast) = bible.scene_cast(&session.script, scene_index) else { return out };
    for member in &cast.characters {
        let Some(c) = bible.effective_character(&member.character_id, Some(document_id)) else { continue };
        if c.standing.status == CanonStatus::Canonical {
            let parts = [("description", &c.description), ("goals", &c.goals), ("voice", &c.voice)];
            let sheet: Vec<String> = parts.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| format!("{k}: {v}")).collect();
            if !sheet.is_empty() {
                out.push((c.id.clone(), format!("{}. {}", c.name, sheet.join(". "))));
            }
        }
        for f in bible.facts_by_subject(&EntityRef::character(c.id.clone()), Some(document_id)) {
            if f.standing.status == CanonStatus::Canonical {
                out.push((f.id.clone(), format!("{}: {} {}", c.name, f.predicate, f.value)));
            }
        }
    }
    out
}

/// A note of the scene, with the section of the pack it goes in.
struct SceneNote {
    block_id: String,
    text: String,
    private: bool,
}

/// Every note of the scene: the author's own notes, all of them (★11). A script note is private; a
/// project note goes where its `private` flag says, and a value this version does not know counts as private.
/// Media never go: a note is its text.
fn notes_of(session: &Session, paras: std::ops::Range<usize>) -> Result<Vec<SceneNote>, String> {
    let mut out: Vec<SceneNote> = paras
        .clone()
        .filter_map(|i| session.script.paras.get(i))
        .filter_map(|p| p.id.map(|id| (id.to_string(), p)))
        .flat_map(|(id, p)| {
            p.notes.iter().filter(|n| !n.text.trim().is_empty()).map(move |n| SceneNote { block_id: id.clone(), text: n.text.clone(), private: true })
        })
        .collect();
    for v in session.annotations().transpose()?.unwrap_or_default() {
        let n = &v.note;
        let block = v.para.filter(|p| paras.contains(p)).and_then(|p| session.script.block_id(p));
        if let (Some(block), false) = (block, n.text.trim().is_empty()) {
            let unknown = !n.category.is_known() || !n.status.is_known();
            out.push(SceneNote { block_id: block.to_string(), text: n.text.clone(), private: n.private || unknown });
        }
    }
    Ok(out)
}
