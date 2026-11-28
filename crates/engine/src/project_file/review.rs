//! What reading a project's script against its saved block map found (SC-005b): the blocks that
//! need a look, the project data that points at them, and the author's answers.
//!
//! An ambiguity with a link stays open, across saves and sessions, until the author answers:
//! its old block keeps its row in the block map and an unresolved `ambiguities` row names the
//! candidates, which carry provisional ids meanwhile.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use scriptcraft_doc::{BlockId, Element, Script};
use serde::Serialize;
use serde_json::{Value, json};
use storycraft_fountain_src::SourceDoc;
use storycraft_identity::{
    Correspondence, Fingerprint, Retirement, SavedBlock, SavedMapping, SceneId, Signature, Tombstone, Uuid7Gen, decode_saved_signature, reconcile,
};
use storycraft_project::{AmbiguityRow, BlockRow, Project, RetireReason, SideClass, StoredTombstone};

use super::{Stamp, T_ANNOTATION, T_SCENE_SHEET};

/// Author table of the answers: row id is the saved block id, value says `same` or `new`.
pub const T_CORRESPONDENCE: &str = "identity_correspondence";
/// Machine table recording what each open found; rows are only ever inserted.
pub const T_REVIEW: &str = "identity_review";

/// JSON keys whose value names a block: an id there that no block has is a link to nothing.
const BLOCK_KEYS: [&str; 4] = ["scene", "scene_id", "block", "block_id"];

/// How a project row reaches a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkVia {
    /// The row holds the id of the block itself.
    Block,
    /// The row holds the id of the scene the block is in.
    Scene,
}

/// A row of the project data that holds a block or scene id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LinkRef {
    pub table: String,
    pub row: String,
    pub label: String,
    pub via: LinkVia,
}

/// A saved block that several paragraphs of the new script could be.
#[derive(Clone, Debug)]
pub struct ReviewItem {
    pub old: BlockId,
    /// The block map row of the old block: kept while the author has not answered.
    pub row: BlockRow,
    pub old_text: Option<String>,
    /// The provisional ids the candidate paragraphs carry.
    pub candidates: Vec<BlockId>,
    /// Fingerprints of those paragraphs as they were at open.
    pub fingerprints: Vec<String>,
    pub links: Vec<LinkRef>,
    /// The answer the store already held when this item was made: it was about an earlier ambiguity.
    pub inherited: Option<Value>,
    /// Found by this open, not reopened from the store: an inherited answer is stale and goes with the next save.
    pub fresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    Deleted,
    Merged,
    /// An ambiguous block that stayed a new block.
    NewBlock,
    /// An id in a block field of the project data that no block ever had.
    Unknown,
}

/// A saved block with project data on it that no paragraph carries any more.
#[derive(Clone, Debug)]
pub struct GoneBlock {
    pub old: BlockId,
    pub why: Gone,
    pub into: Option<BlockId>,
    pub old_text: Option<String>,
    pub links: Vec<LinkRef>,
}

#[derive(Clone, Debug, Default)]
pub struct Review {
    pub items: Vec<ReviewItem>,
    pub gone: Vec<GoneBlock>,
}

/// Why a saved id leaves the block map at the next save, and what the journal says about it.
#[derive(Clone, Debug)]
pub struct Retire {
    pub reason: RetireReason,
    pub merged_into: Option<String>,
    pub event: &'static str,
    pub detail: Value,
}

/// An old block kept in the block map because its ambiguity is still open.
#[derive(Clone, Debug)]
pub struct Ghost {
    pub row: BlockRow,
    /// Ids of its candidates: the row goes just before the first of them.
    pub before: Vec<String>,
}

/// What the next save writes about the review.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub retire: HashMap<String, Retire>,
    pub ghosts: Vec<Ghost>,
    pub ambiguities: Vec<AmbiguityRow>,
    /// Old ids whose open ambiguity a stored answer settled at open: their rows are marked resolved.
    pub settled: Vec<String>,
}

/// The author's answer about one saved block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub same: bool,
    pub fingerprints: Vec<String>,
}

impl Decision {
    pub fn parse(v: &Value) -> Option<Decision> {
        let same = match v.get("decision")?.as_str()? {
            "same" => true,
            "new" => false,
            _ => return None,
        };
        let mut fingerprints: Vec<String> = v.get("fingerprint").and_then(Value::as_str).map(str::to_string).into_iter().collect();
        if let Some(list) = v.get("fingerprints").and_then(Value::as_array) {
            fingerprints.extend(list.iter().filter_map(Value::as_str).map(str::to_string));
        }
        Some(Decision { same, fingerprints })
    }

    /// The stored form; `at` (ms) tells two answers apart, so that a new answer is never mistaken for an older one.
    pub fn row(same: bool, fingerprints: &[String], at: i64) -> Value {
        if same {
            json!({"decision": "same", "fingerprint": fingerprints.first(), "at": at})
        } else {
            json!({"decision": "new", "fingerprints": fingerprints, "at": at})
        }
    }
}

pub(super) struct Opened {
    pub script: Script,
    pub stamp: Stamp,
    pub review: Review,
    /// What this open found by itself (not the ambiguities that were already open): what gets recorded.
    pub found: Review,
    pub retire: HashMap<String, Retire>,
    pub settled: Vec<String>,
    pub problems: Vec<String>,
}

fn exact(script: &Script, rows: &[BlockRow]) -> bool {
    script.paras.len() == rows.len() && script.paras.iter().zip(rows).all(|(p, r)| Fingerprint::of(&p.text).as_str() == r.fingerprint)
}

fn fingerprint_of(p: &scriptcraft_doc::Para) -> String {
    Fingerprint::of(&p.text).as_str().to_string()
}

fn ambiguous_retire(old: &str, candidates: &[BlockId], links: usize) -> Retire {
    Retire {
        reason: RetireReason::Ambiguous,
        merged_into: None,
        event: "external_ambiguous",
        detail: json!({"old": old, "candidates": candidates.iter().take(16).map(ToString::to_string).collect::<Vec<_>>(), "links": links}),
    }
}

/// An ambiguity the author has not answered, read back from the `ambiguities` table.
struct Open {
    old: BlockId,
    candidates: Vec<BlockId>,
    row: BlockRow,
}

fn open_ambiguities(project: &Project, doc_id: &str, rows: &[BlockRow], problems: &mut Vec<String>) -> Vec<Open> {
    let stored = project.ambiguities(doc_id).unwrap_or_else(|e| {
        problems.push(format!("The open ambiguities could not be read: {e}"));
        Vec::new()
    });
    let mut out: Vec<Open> = Vec::new();
    for a in stored.iter().filter(|a| !a.resolved) {
        let Some(old) = a.old_block_id.as_deref() else { continue };
        let (Some(row), Ok(id)) = (rows.iter().find(|r| r.block_id == old), old.parse::<BlockId>()) else { continue };
        if out.iter().all(|o| o.old != id) {
            out.push(Open { old: id, candidates: a.candidates.iter().filter_map(|c| c.parse().ok()).collect(), row: row.clone() });
        }
    }
    out
}

/// The script of `doc` with ids: the stored ones when the blocks are the saved ones, else the
/// result of reconciling them. `previous` is a copy of the last saved text, when one exists.
pub(super) fn open_script(project: &Project, doc_id: &str, doc: &SourceDoc, rows: &[BlockRow], previous: Option<&Path>) -> Opened {
    let mut script = doc.script().clone();
    let mut problems = Vec::new();
    let answers = stored_answers(project, &mut problems);
    let mut open = open_ambiguities(project, doc_id, rows, &mut problems);
    // A stored answer lives as long as the open ambiguity it answers: that old block takes part in the
    // reconciliation, bound by the answer. Once the row is resolved the answer is never read again.
    let explicit = explicit_answers(&answers, &open);
    let answered: HashSet<String> = explicit.iter().map(|c| c.block_id.to_string()).collect();
    open.retain(|o| !answered.contains(&o.old.to_string()));
    let kept_open: HashSet<&str> = open.iter().map(|o| o.row.block_id.as_str()).collect();
    let plain: Vec<BlockRow> = rows.iter().filter(|r| !kept_open.contains(r.block_id.as_str())).cloned().collect();
    let side = load_side(project, &mut problems);
    let texts = recorded_texts(project);
    let mut review = Review::default();
    let mut retire = HashMap::new();
    let stamp;
    let mut fresh_items: Vec<ReviewItem> = Vec::new();
    let mut fresh_gone: Vec<GoneBlock> = Vec::new();
    if plain.is_empty() || exact(&script, &plain) {
        stamp = super::stamp_ids(&mut script, &plain);
    } else {
        let saved = saved_mapping(project, doc_id, &plain, &script, &mut problems);
        let recon = reconcile(&saved, &explicit, &script);
        recon.stamp(&mut script, &saved, &mut Uuid7Gen::default());
        let kept = recon.blocks.iter().filter(|b| b.id.is_some()).count();
        stamp = Stamp { kept, fresh: script.paras.len() - kept, unmatched: plain.len().saturating_sub(kept) };

        let by_id: HashMap<BlockId, &BlockRow> = plain.iter().filter_map(|r| r.block_id.parse().ok().map(|id| (id, r))).collect();
        let mut wanted: HashSet<String> = HashSet::new();
        for r in &recon.review {
            wanted.insert(r.old.to_string());
            wanted.extend(by_id.get(&r.old).and_then(|r| r.scene_id.clone()));
        }
        let absorbed = recon.merges.iter().flat_map(|m| m.absorbed.iter().map(|a| (*a, Some(m.kept))));
        let gone_ids: Vec<(BlockId, Option<BlockId>)> = recon.orphaned.iter().map(|o| (*o, None)).chain(absorbed).collect();
        wanted.extend(gone_ids.iter().map(|(o, _)| o.to_string()));
        let found = links_to(&side, &wanted);
        let previous = previous.map(texts_by_fingerprint).unwrap_or_default();
        let text_of = |id: &BlockId| by_id.get(id).and_then(|r| previous.get(&r.fingerprint)).cloned();
        for r in &recon.review {
            let Some(row) = by_id.get(&r.old) else { continue };
            let paras: Vec<&scriptcraft_doc::Para> = r.candidates.iter().filter_map(|&j| script.paras.get(j)).collect();
            let ids: Vec<BlockId> = paras.iter().filter_map(|p| p.id).collect();
            let links = item_links(&found, &r.old.to_string(), row.scene_id.as_deref());
            if links.is_empty() {
                retire.insert(r.old.to_string(), ambiguous_retire(&r.old.to_string(), &ids, 0));
            }
            let fingerprints = paras.iter().map(|p| fingerprint_of(p)).collect();
            let inherited = answers.get(&r.old.to_string()).cloned();
            fresh_items.push(ReviewItem {
                old: r.old,
                row: (*row).clone(),
                old_text: text_of(&r.old),
                candidates: ids,
                fingerprints,
                links,
                inherited,
                fresh: true,
            });
        }
        for (old, into) in gone_ids {
            let (reason, event, detail) = match into {
                Some(kept) => (RetireReason::MergedInto, "external_merged", json!({"into": kept.to_string()})),
                None => (RetireReason::Deleted, "external_unmatched", Value::Null),
            };
            retire.insert(old.to_string(), Retire { reason, merged_into: into.map(|k| k.to_string()), event, detail });
            let links: Vec<LinkRef> = found.get(&old.to_string()).into_iter().flatten().cloned().collect();
            if !links.is_empty() {
                fresh_gone.push(GoneBlock {
                    old,
                    why: if into.is_some() { Gone::Merged } else { Gone::Deleted },
                    into,
                    old_text: text_of(&old),
                    links,
                });
            }
        }
    }
    review.items.extend(fresh_items.iter().cloned());
    review.items.extend(reopened_items(&open, &script, &side, &texts, &answers, &mut retire));
    review.gone.extend(fresh_gone.iter().cloned());
    review.gone.extend(persistent_gone(project, doc_id, rows, &side, &texts));
    let found = Review { items: fresh_items, gone: fresh_gone };
    let settled = answered.into_iter().filter(|o| script.paras.iter().any(|p| p.id.is_some_and(|id| id.to_string() == *o))).collect();
    Opened { script, stamp, review, found, retire, settled, problems }
}

/// The open ambiguities whose candidates are still in the script and that still carry a link. The others
/// are answered "new" by the next save.
fn reopened_items(
    open: &[Open],
    script: &Script,
    side: &[SideRow],
    texts: &HashMap<String, String>,
    answers: &HashMap<String, Value>,
    retire: &mut HashMap<String, Retire>,
) -> Vec<ReviewItem> {
    let wanted: HashSet<String> = open.iter().flat_map(|o| std::iter::once(o.old.to_string()).chain(o.row.scene_id.clone())).collect();
    let found = links_to(side, &wanted);
    let mut out = Vec::new();
    for o in open {
        let paras: Vec<&scriptcraft_doc::Para> = o.candidates.iter().filter_map(|c| script.paras.iter().find(|p| p.id == Some(*c))).collect();
        let candidates: Vec<BlockId> = paras.iter().filter_map(|p| p.id).collect();
        let links = item_links(&found, &o.old.to_string(), o.row.scene_id.as_deref());
        if candidates.is_empty() || links.is_empty() {
            retire.insert(o.old.to_string(), ambiguous_retire(&o.old.to_string(), &candidates, links.len()));
            continue;
        }
        let fingerprints = paras.iter().map(|p| fingerprint_of(p)).collect();
        let inherited = answers.get(&o.old.to_string()).cloned();
        out.push(ReviewItem {
            old: o.old,
            row: o.row.clone(),
            old_text: texts.get(&o.old.to_string()).cloned(),
            candidates,
            fingerprints,
            links,
            inherited,
            fresh: false,
        });
    }
    out
}

/// The links on a block: rows that hold its id, then rows that hold its scene's.
fn item_links(found: &HashMap<String, Vec<LinkRef>>, id: &str, scene: Option<&str>) -> Vec<LinkRef> {
    let of = |key: &str, via| -> Vec<LinkRef> { found.get(key).into_iter().flatten().map(|l| LinkRef { via, ..l.clone() }).collect() };
    let mut links = of(id, LinkVia::Block);
    if let Some(scene) = scene.filter(|s| *s != id) {
        links.extend(of(scene, LinkVia::Scene));
    }
    links
}

fn saved_mapping(project: &Project, doc_id: &str, rows: &[BlockRow], script: &Script, problems: &mut Vec<String>) -> SavedMapping {
    let mut twins: HashMap<String, usize> = HashMap::new();
    for (j, p) in script.paras.iter().enumerate() {
        twins.entry(Fingerprint::of(&p.text).as_str().to_string()).or_insert(j);
    }
    let mut blocks = Vec::with_capacity(rows.len());
    for row in rows {
        let Ok(id) = row.block_id.parse::<BlockId>() else { continue };
        // A paragraph with the saved fingerprint has the saved text: it gives back what an older row never stored.
        let twin = twins.get(&row.fingerprint).and_then(|&j| script.paras.get(j));
        let guess = || {
            if row.scene_id.as_deref() == Some(row.block_id.as_str()) { Element::SceneHeading } else { twin.map_or(Element::General, |p| p.element) }
        };
        let (kind, signature) = match row.signature.as_deref().and_then(decode_saved_signature) {
            Some((Some(kind), sig)) => (kind, sig),
            Some((None, sig)) => (guess(), sig),
            None => (guess(), Signature::of(twin.map_or("", |p| p.text.as_str()))),
        };
        blocks.push(SavedBlock {
            id,
            fingerprint: Fingerprint::parse(&row.fingerprint).unwrap_or_else(|| Fingerprint::of(&format!("\u{0}{}", row.block_id))),
            kind,
            scene_id: row.scene_id.as_deref().and_then(|s| s.parse::<BlockId>().ok()).map(SceneId),
            signature,
        });
    }
    let tombstones = project.tombstones(doc_id).unwrap_or_else(|e| {
        problems.push(format!("The retired block ids could not be read: {e}"));
        Vec::new()
    });
    SavedMapping { blocks, tombstones: tombstones.iter().filter_map(tombstone_of).collect() }
}

fn tombstone_of(t: &StoredTombstone) -> Option<Tombstone> {
    let into = t.merged_into.as_deref().and_then(|i| i.parse::<BlockId>().ok());
    let reason = match (t.reason, into) {
        (RetireReason::MergedInto, Some(into)) => Retirement::MergedInto { into, at_byte: 0 },
        (RetireReason::Ambiguous, _) => Retirement::Ambiguous,
        _ => Retirement::Deleted,
    };
    Some(Tombstone {
        id: t.block_id.parse().ok()?,
        fingerprint: Fingerprint::parse(&t.last_fingerprint)?,
        reason,
        prev: None,
        next: None,
        text_len: 0,
        seq: 0,
    })
}

/// Every answer the store holds, by old block id.
fn stored_answers(project: &Project, problems: &mut Vec<String>) -> HashMap<String, Value> {
    project
        .side_rows(T_CORRESPONDENCE)
        .unwrap_or_else(|e| {
            problems.push(format!("The answers about block identity could not be read: {e}"));
            Vec::new()
        })
        .into_iter()
        .collect()
}

/// The "same block" answers about ambiguities that are still open.
fn explicit_answers(answers: &HashMap<String, Value>, open: &[Open]) -> Vec<Correspondence> {
    open.iter()
        .filter_map(|o| {
            let d = Decision::parse(answers.get(&o.old.to_string())?).filter(|d| d.same)?;
            Some(Correspondence { block_id: o.old, fingerprint: Fingerprint::parse(d.fingerprints.first()?)? })
        })
        .collect()
}

/// The text of every paragraph of the copy at `path`, by fingerprint. An unreadable copy gives none.
fn texts_by_fingerprint(path: &Path) -> HashMap<String, String> {
    let Some(doc) = std::fs::read(path).ok().and_then(|b| SourceDoc::open(&b).ok()) else { return HashMap::new() };
    let mut out = HashMap::new();
    for p in &doc.script().paras {
        out.entry(Fingerprint::of(&p.text).as_str().to_string()).or_insert_with(|| p.text.clone());
    }
    out
}

/// The old text each earlier open recorded for a block, by block id.
fn recorded_texts(project: &Project) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for (_, v) in project.side_rows(T_REVIEW).unwrap_or_default() {
        if let (Some(old), Some(text)) = (v["old"].as_str(), v["oldText"].as_str()) {
            out.entry(old.to_string()).or_insert_with(|| text.to_string());
        }
    }
    out
}

/// A row of a side table: table, row id, value.
type SideRow = (String, String, Value);

/// Every row of the project data but the answers and the machine records.
fn load_side(project: &Project, problems: &mut Vec<String>) -> Vec<SideRow> {
    let tables = project.side_tables().unwrap_or_else(|e| {
        problems.push(format!("The project data could not be searched for links: {e}"));
        Vec::new()
    });
    let mut out = Vec::new();
    for (table, class) in tables {
        if table == T_CORRESPONDENCE || table == T_REVIEW || class == SideClass::Machine {
            continue;
        }
        match project.side_rows(&table) {
            Ok(rows) => out.extend(rows.into_iter().map(|(row, value)| (table.clone(), row, value))),
            Err(e) => problems.push(format!("The links in {table} could not be read: {e}")),
        }
    }
    out
}

/// Visit every string of `v` with the key it sits under.
fn walk(v: &Value, key: Option<&str>, depth: usize, f: &mut dyn FnMut(&str, Option<&str>)) {
    if depth > 64 {
        return;
    }
    match v {
        Value::String(s) => f(s, key),
        Value::Array(a) => a.iter().for_each(|x| walk(x, key, depth + 1, f)),
        Value::Object(o) => o.iter().for_each(|(k, x)| walk(x, Some(k), depth + 1, f)),
        _ => {}
    }
}

fn link(table: &str, row: &str, value: &Value) -> LinkRef {
    // `project.identityReview` is open to agents and `annotation.list` is not: a note is named by its id.
    let name = if table == T_ANNOTATION { row.to_string() } else { label(row, value) };
    LinkRef { table: table.to_string(), row: row.to_string(), label: name, via: LinkVia::Block }
}

/// Visit every string a row links through: its values, and its row id where the id is a scene id.
fn walk_row(table: &str, row: &str, value: &Value, f: &mut dyn FnMut(&str, Option<&str>)) {
    if table == T_SCENE_SHEET {
        f(row, Some("scene_id"));
    }
    walk(value, None, 0, f);
}

/// The rows of `side` that hold each of `wanted`.
fn links_to(side: &[SideRow], wanted: &HashSet<String>) -> HashMap<String, Vec<LinkRef>> {
    let mut out: HashMap<String, Vec<LinkRef>> = HashMap::new();
    if wanted.is_empty() {
        return out;
    }
    for (table, row, value) in side {
        let mut hits = HashSet::new();
        walk_row(table, row, value, &mut |s, _| {
            if wanted.contains(s) {
                hits.insert(s.to_string());
            }
        });
        for id in hits {
            out.entry(id).or_default().push(link(table, row, value));
        }
    }
    out
}

/// Links left without a block, from the stored state alone: rows that hold the id of a retired block, or a
/// block id that no block ever had where a field names a block.
pub(super) fn persistent_gone(
    project: &Project,
    doc_id: &str,
    rows: &[BlockRow],
    side: &[SideRow],
    texts: &HashMap<String, String>,
) -> Vec<GoneBlock> {
    // Side rows are project-wide: a block retired in another document leaves its links dangling too.
    let docs = project.documents().unwrap_or_default();
    let retired: HashMap<String, StoredTombstone> = std::iter::once(doc_id)
        .chain(docs.iter().map(|d| d.doc_id.as_str()).filter(|d| *d != doc_id))
        .flat_map(|d| project.tombstones(d).unwrap_or_default())
        .filter(|t| t.revived_at_revision.is_none())
        .map(|t| (t.block_id.clone(), t))
        .collect();
    let mut live: HashSet<String> = rows.iter().map(|r| r.block_id.clone()).collect();
    // Side rows are project-wide: a block of another document is known too.
    for d in project.documents().unwrap_or_default().iter().filter(|d| d.doc_id != doc_id) {
        live.extend(project.doc_state(&d.doc_id).map(|st| st.rows).unwrap_or_default().into_iter().map(|r| r.block_id));
    }
    let mut hits: HashMap<String, (bool, Vec<LinkRef>)> = HashMap::new();
    for (table, row, value) in side {
        let mut here: HashMap<String, bool> = HashMap::new();
        walk_row(table, row, value, &mut |s, key| {
            if retired.contains_key(s) {
                here.insert(s.to_string(), false);
            } else if key.is_some_and(|k| BLOCK_KEYS.contains(&k)) && !live.contains(s) && s.parse::<BlockId>().is_ok() {
                here.insert(s.to_string(), true);
            }
        });
        for (id, unknown) in here {
            hits.entry(id).or_insert_with(|| (unknown, Vec::new())).1.push(link(table, row, value));
        }
    }
    let mut out: Vec<GoneBlock> = hits
        .into_iter()
        .filter_map(|(id, (unknown, links))| {
            let old: BlockId = id.parse().ok()?;
            let t = retired.get(&id);
            let into = t.and_then(|t| t.merged_into.as_deref()).and_then(|i| i.parse().ok());
            let why = match (unknown, t.map(|t| t.reason)) {
                (true, _) => Gone::Unknown,
                (_, Some(RetireReason::MergedInto)) => Gone::Merged,
                (_, Some(RetireReason::Ambiguous)) => Gone::NewBlock,
                _ => Gone::Deleted,
            };
            Some(GoneBlock { old, why, into, old_text: texts.get(&id).cloned(), links })
        })
        .collect();
    out.sort_by_key(|g| g.old.to_string());
    out
}

/// A short name for a row: what an author would call it.
fn label(row: &str, v: &Value) -> String {
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let name = match (text("predicate"), text("value")) {
        (Some(p), Some(x)) => format!("{p}: {x}"),
        _ => ["name", "title", "text", "nature", "description"].iter().find_map(|k| text(k)).unwrap_or(row).to_string(),
    };
    name.chars().take(80).collect()
}

/// Record what an open found, once per revision (machine rows are only inserted, ADR-004).
pub(super) fn record(project: &mut Project, doc_id: &str, revision: i64, found: &Review, problems: &mut Vec<String>) {
    if project.is_read_only() || (found.items.is_empty() && found.gone.is_empty()) {
        return;
    }
    let mut rows: Vec<(String, Value)> = Vec::new();
    for i in found.items.iter().filter(|i| !i.links.is_empty()) {
        let value = json!({"doc": doc_id, "kind": "ambiguous", "old": i.old.to_string(), "oldText": i.old_text,
            "candidates": i.candidates.iter().map(ToString::to_string).collect::<Vec<_>>(), "links": i.links});
        rows.push((format!("{revision}:{}", i.old), value));
    }
    for g in &found.gone {
        let kind = if g.why == Gone::Merged { "merged" } else { "deleted" };
        rows.push((
            format!("{revision}:{}", g.old),
            json!({"doc": doc_id, "kind": kind, "old": g.old.to_string(), "oldText": g.old_text, "links": g.links}),
        ));
    }
    let others = found.items.iter().filter(|i| i.links.is_empty()).count();
    rows.push((format!("{revision}:summary"), json!({"doc": doc_id, "kind": "summary", "ambiguousWithoutLinks": others})));
    for (id, value) in rows {
        if let Err(e) = project.add_machine_row(T_REVIEW, &id, &value) {
            problems.push(format!("The review could not be recorded: {e}"));
            return;
        }
    }
}

/// The rows without those of old blocks whose ambiguity is open in `ambiguities`.
pub(super) fn without_open_ambiguities(rows: &[BlockRow], ambiguities: &[AmbiguityRow]) -> Vec<BlockRow> {
    let open: HashSet<&str> = ambiguities.iter().filter(|a| !a.resolved).filter_map(|a| a.old_block_id.as_deref()).collect();
    rows.iter().filter(|r| !open.contains(r.block_id.as_str())).cloned().collect()
}

/// Whether the author's answer settles `item`: it was confirmed, or refused for the text it has now.
fn answers(item: &ReviewItem, d: &Decision) -> bool {
    d.same || d.fingerprints.iter().any(|f| item.fingerprints.contains(f))
}

impl Review {
    /// The old ids still waiting for an answer: unanswered, with a paragraph that could be them. These are
    /// the questions `to_json` lists as pending.
    pub(super) fn open_ids(&self, script: &Script, decision: &dyn Fn(&ReviewItem) -> Option<Decision>) -> HashSet<String> {
        let has = |id: &BlockId| script.paras.iter().any(|p| p.id == Some(*id));
        let open = |item: &&ReviewItem| decision(item).is_none_or(|d| !answers(item, &d)) && item.candidates.iter().any(has);
        self.items.iter().filter(open).map(|i| i.old.to_string()).collect()
    }

    /// After an autosave came back with its own ids: the candidates are the paragraphs that carry the ids it named.
    pub(super) fn adopt_candidates(&mut self, script: &Script, ambiguities: &[AmbiguityRow]) {
        for a in ambiguities.iter().filter(|a| !a.resolved) {
            let Some(item) = self.items.iter_mut().find(|i| a.old_block_id.as_deref() == Some(i.old.to_string().as_str())) else { continue };
            let paras: Vec<&scriptcraft_doc::Para> =
                a.candidates.iter().filter_map(|c| script.paras.iter().find(|p| p.id.is_some_and(|id| id.to_string() == *c))).collect();
            if !paras.is_empty() {
                item.candidates = paras.iter().filter_map(|p| p.id).collect();
                item.fingerprints = paras.iter().map(|p| fingerprint_of(p)).collect();
            }
        }
    }

    /// After a save: what is dangling is what the store now says, so the open-time findings give way to it.
    pub(super) fn refresh_gone(&mut self, project: &Project, doc_id: &str, rows: &[BlockRow]) {
        let mut problems = Vec::new();
        let side = load_side(project, &mut problems);
        self.gone = persistent_gone(project, doc_id, rows, &side, &recorded_texts(project));
    }

    /// What the next save writes: open ambiguities stay open (old block kept, candidates named), answered
    /// ones are written as resolved and a "new" answer retires the old block.
    pub(super) fn plan(&self, script: &Script, decision: &dyn Fn(&ReviewItem) -> Option<Decision>) -> Plan {
        let mut plan = Plan::default();
        let has = |id: &BlockId| script.paras.iter().any(|p| p.id == Some(*id));
        for item in self.items.iter().filter(|i| !i.links.is_empty()) {
            let all = |ids: &[BlockId]| ids.iter().take(64).map(ToString::to_string).collect::<Vec<_>>();
            let row = |candidates: Vec<String>, resolved| AmbiguityRow { old_block_id: Some(item.old.to_string()), candidates, resolved };
            let present: Vec<BlockId> = item.candidates.iter().filter(|c| has(c)).copied().collect();
            match decision(item) {
                Some(d) if d.same && has(&item.old) => plan.ambiguities.push(row(all(&item.candidates), true)),
                // Answered, then deleted: the save retires the block as deleted and the question is not asked again.
                Some(d) if d.same => plan.ambiguities.push(row(all(&item.candidates), true)),
                Some(d) if !d.same && d.fingerprints.iter().any(|f| item.fingerprints.contains(f)) => {
                    plan.retire.insert(item.old.to_string(), ambiguous_retire(&item.old.to_string(), &item.candidates, item.links.len()));
                    plan.ambiguities.push(row(all(&item.candidates), true));
                }
                _ if present.is_empty() => {
                    plan.retire.insert(item.old.to_string(), ambiguous_retire(&item.old.to_string(), &item.candidates, item.links.len()));
                    plan.ambiguities.push(row(all(&item.candidates), true));
                }
                _ => {
                    plan.ghosts.push(Ghost { row: item.row.clone(), before: present.iter().map(ToString::to_string).collect() });
                    plan.ambiguities.push(row(all(&present), false));
                }
            }
        }
        plan
    }

    /// The review as the commands and the window show it. `decision` reads the author's current answer.
    pub(super) fn to_json(&self, script: &Script, decision: &dyn Fn(&ReviewItem) -> Option<Decision>) -> Value {
        let (mut pending, mut resolved, mut dangling, mut others) = (Vec::new(), Vec::new(), Vec::new(), 0usize);
        let mut linked: HashSet<(&str, &str)> = HashSet::new();
        let mut dangling_links: HashSet<(&str, &str)> = HashSet::new();
        let gone_ids: HashSet<BlockId> = self.gone.iter().map(|g| g.old).collect();
        let dangle = |old: &BlockId, why: &str, into: Option<BlockId>, old_text: &Option<String>, links: &[LinkRef]| json!({"old": old.to_string(), "why": why, "into": into.map(|i| i.to_string()), "oldText": old_text, "links": links});
        for item in &self.items {
            match decision(item) {
                Some(d) if d.same && script.paras.iter().any(|p| p.id == Some(item.old)) => {
                    resolved.push(json!({"old": item.old.to_string(), "decision": "same"}))
                }
                Some(d) if answers(item, &d) => {
                    // Only a row that holds the block's own id dangles; a scene id still points at its scene.
                    let own: Vec<LinkRef> = item.links.iter().filter(|l| l.via == LinkVia::Block).cloned().collect();
                    if own.is_empty() {
                        others += 1;
                    } else if !gone_ids.contains(&item.old) {
                        dangling_links.extend(item.links.iter().filter(|l| l.via == LinkVia::Block).map(|l| (l.table.as_str(), l.row.as_str())));
                        dangling.push(dangle(&item.old, "newBlock", None, &item.old_text, &own));
                    }
                }
                _ => {
                    let candidates: Vec<Value> = item
                        .candidates
                        .iter()
                        .filter_map(|c| script.paras.iter().position(|p| p.id == Some(*c)).map(|k| (c, k)))
                        .map(|(c, k)| json!({"id": c.to_string(), "para": k, "text": script.paras[k].text.chars().take(400).collect::<String>()}))
                        .collect();
                    if candidates.is_empty() {
                        continue;
                    }
                    if item.links.is_empty() {
                        others += 1;
                    } else {
                        linked.extend(item.links.iter().map(|l| (l.table.as_str(), l.row.as_str())));
                        pending.push(json!({"old": item.old.to_string(), "oldText": item.old_text, "candidates": candidates, "links": item.links}));
                    }
                }
            }
        }
        for g in &self.gone {
            let why = match g.why {
                Gone::Deleted => "deleted",
                Gone::Merged => "merged",
                Gone::NewBlock => "newBlock",
                Gone::Unknown => "unknown",
            };
            dangling_links.extend(g.links.iter().map(|l| (l.table.as_str(), l.row.as_str())));
            dangling.push(dangle(&g.old, why, g.into, &g.old_text, &g.links));
        }
        let counts = json!({"pending": pending.len(), "links": linked.len(), "others": others, "dangling": dangling.len(),
            "danglingLinks": dangling_links.len(), "resolved": resolved.len()});
        json!({"pending": pending, "others": others, "dangling": dangling, "resolved": resolved, "counts": counts})
    }
}

#[cfg(test)]
mod tests {
    use storycraft_project::OpenOptions;

    use super::*;

    fn found() -> Review {
        let links = vec![LinkRef { table: "bible_fact".into(), row: "f-1".into(), label: "x".into(), via: LinkVia::Block }];
        Review { items: Vec::new(), gone: vec![GoneBlock { old: BlockId(7), why: Gone::Deleted, into: None, old_text: None, links }] }
    }

    #[test]
    fn what_an_open_found_is_recorded_once_and_never_on_a_read_only_project() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("P.storycraft");
        let mut p = Project::create(&root, "p1", "P").unwrap();
        p.declare_side_table(T_REVIEW, SideClass::Machine).unwrap();
        let mut problems = Vec::new();
        record(&mut p, "doc", 2, &found(), &mut problems);
        record(&mut p, "doc", 2, &found(), &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(p.side_rows(T_REVIEW).unwrap().len(), 2, "one row for the block and one summary, however many opens");
        drop(p);

        let other = d.path().join("Q.storycraft");
        let mut q = Project::create(&other, "p2", "Q").unwrap();
        q.declare_side_table(T_REVIEW, SideClass::Machine).unwrap();
        drop(q);
        let mut ro = Project::open(&other, &OpenOptions { read_only: true, ..Default::default() }).unwrap();
        record(&mut ro, "doc", 2, &found(), &mut problems);
        assert!(problems.is_empty(), "a read-only project is skipped without a complaint: {problems:?}");
        assert!(ro.side_rows(T_REVIEW).unwrap().is_empty());
    }
}
