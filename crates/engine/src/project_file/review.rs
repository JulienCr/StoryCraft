//! What reading a project's script against its saved block map found (SC-005b): the blocks that
//! need a look, the project data that points at them, and the author's answers.
//!
//! Reconciliation only runs when the script no longer matches the saved block map, so a file
//! nobody touched opens exactly as before.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use scriptcraft_doc::{BlockId, Element, Script};
use serde::Serialize;
use serde_json::{Value, json};
use storycraft_fountain_src::SourceDoc;
use storycraft_identity::{
    Correspondence, Fingerprint, Retirement, SavedBlock, SavedMapping, SceneId, Signature, Tombstone, Uuid7Gen, decode_saved_signature, reconcile,
};
use storycraft_project::{BlockRow, Project, RetireReason, SideClass, StoredTombstone};

use super::Stamp;

/// Author table of the answers: row id is the saved block id, value says `same` or `new`.
pub const T_CORRESPONDENCE: &str = "identity_correspondence";
/// Machine table recording what each open found; rows are only ever inserted.
pub const T_REVIEW: &str = "identity_review";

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
    pub old_text: Option<String>,
    /// The ids the candidate paragraphs were given when the project opened.
    pub candidates: Vec<BlockId>,
    /// Fingerprints of those paragraphs as they were at open.
    pub fingerprints: Vec<String>,
    pub links: Vec<LinkRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    Deleted,
    Merged,
    /// An ambiguous block that stayed a new block.
    NewBlock,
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

    pub fn row(same: bool, fingerprints: &[String]) -> Value {
        if same { json!({"decision": "same", "fingerprint": fingerprints.first()}) } else { json!({"decision": "new", "fingerprints": fingerprints}) }
    }
}

pub(super) struct Opened {
    pub script: Script,
    pub stamp: Stamp,
    pub review: Review,
    pub retire: HashMap<String, Retire>,
    pub problems: Vec<String>,
}

fn exact(script: &Script, rows: &[BlockRow]) -> bool {
    script.paras.len() == rows.len() && script.paras.iter().zip(rows).all(|(p, r)| Fingerprint::of(&p.text).as_str() == r.fingerprint)
}

/// The script of `doc` with ids: the stored ones when the blocks are the saved ones, else the
/// result of reconciling them. `previous` is a copy of the last saved text, when one exists.
pub(super) fn open_script(project: &Project, doc_id: &str, doc: &SourceDoc, rows: &[BlockRow], previous: Option<&Path>) -> Opened {
    let mut script = doc.script().clone();
    if rows.is_empty() || exact(&script, rows) {
        let stamp = super::stamp_ids(&mut script, rows);
        return Opened { script, stamp, review: Review::default(), retire: HashMap::new(), problems: Vec::new() };
    }
    let mut problems = Vec::new();
    let saved = saved_mapping(project, doc_id, rows, &script, &mut problems);
    let explicit = correspondences(project, &mut problems);
    let recon = reconcile(&saved, &explicit, &script);
    recon.stamp(&mut script, &saved, &mut Uuid7Gen::default());
    let kept = recon.blocks.iter().filter(|b| b.id.is_some()).count();
    let stamp = Stamp { kept, fresh: script.paras.len() - kept, unmatched: rows.len().saturating_sub(kept) };

    let by_id: HashMap<BlockId, &BlockRow> = rows.iter().filter_map(|r| r.block_id.parse().ok().map(|id| (id, r))).collect();
    let scene_of = |id: &BlockId| by_id.get(id).and_then(|r| r.scene_id.clone());
    let mut wanted: HashSet<String> = HashSet::new();
    for r in &recon.review {
        wanted.insert(r.old.to_string());
        wanted.extend(scene_of(&r.old));
    }
    let absorbed = recon.merges.iter().flat_map(|m| m.absorbed.iter().map(|a| (*a, Some(m.kept))));
    let gone_ids: Vec<(BlockId, Option<BlockId>)> = recon.orphaned.iter().map(|o| (*o, None)).chain(absorbed).collect();
    wanted.extend(gone_ids.iter().map(|(o, _)| o.to_string()));
    let found = link_scan(project, &wanted, &mut problems);
    let links_of = |id: &str, via| -> Vec<LinkRef> { found.get(id).into_iter().flatten().map(|l| LinkRef { via, ..l.clone() }).collect() };
    let previous = previous.map(texts_by_fingerprint).unwrap_or_default();
    let text_of = |id: &BlockId| by_id.get(id).and_then(|r| previous.get(&r.fingerprint)).cloned();

    let mut review = Review::default();
    let mut retire = HashMap::new();
    for r in &recon.review {
        let ids: Vec<BlockId> = r.candidates.iter().filter_map(|&j| script.paras.get(j).and_then(|p| p.id)).collect();
        let fingerprints = r.candidates.iter().filter_map(|&j| script.paras.get(j)).map(|p| Fingerprint::of(&p.text).as_str().to_string()).collect();
        let mut links = links_of(&r.old.to_string(), LinkVia::Block);
        if let Some(scene) = scene_of(&r.old).filter(|s| *s != r.old.to_string()) {
            links.extend(links_of(&scene, LinkVia::Scene));
        }
        retire.insert(
            r.old.to_string(),
            Retire {
                reason: RetireReason::Ambiguous,
                merged_into: None,
                event: "external_ambiguous",
                detail: json!({"candidates": ids.iter().take(16).map(ToString::to_string).collect::<Vec<_>>(), "links": links.len()}),
            },
        );
        review.items.push(ReviewItem { old: r.old, old_text: text_of(&r.old), candidates: ids, fingerprints, links });
    }
    for (old, into) in gone_ids {
        let (reason, event, detail) = match into {
            Some(kept) => (RetireReason::MergedInto, "external_merged", json!({"into": kept.to_string()})),
            None => (RetireReason::Deleted, "external_unmatched", Value::Null),
        };
        retire.insert(old.to_string(), Retire { reason, merged_into: into.map(|k| k.to_string()), event, detail });
        let links = links_of(&old.to_string(), LinkVia::Block);
        if !links.is_empty() {
            review.gone.push(GoneBlock { old, why: if into.is_some() { Gone::Merged } else { Gone::Deleted }, into, old_text: text_of(&old), links });
        }
    }
    Opened { script, stamp, review, retire, problems }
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

/// The answers "this is the same block" the author gave earlier.
fn correspondences(project: &Project, problems: &mut Vec<String>) -> Vec<Correspondence> {
    let rows = project.side_rows(T_CORRESPONDENCE).unwrap_or_else(|e| {
        problems.push(format!("The answers about block identity could not be read: {e}"));
        Vec::new()
    });
    rows.iter()
        .filter_map(|(id, v)| {
            let d = Decision::parse(v).filter(|d| d.same)?;
            Some(Correspondence { block_id: id.parse().ok()?, fingerprint: Fingerprint::parse(d.fingerprints.first()?)? })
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

/// Every row of the project data (but the answers and the review itself) that holds one of `wanted`.
fn link_scan(project: &Project, wanted: &HashSet<String>, problems: &mut Vec<String>) -> HashMap<String, Vec<LinkRef>> {
    let mut out: HashMap<String, Vec<LinkRef>> = HashMap::new();
    if wanted.is_empty() {
        return out;
    }
    let tables = project.side_tables().unwrap_or_else(|e| {
        problems.push(format!("The project data could not be searched for links: {e}"));
        Vec::new()
    });
    for (table, class) in tables {
        if table == T_CORRESPONDENCE || table == T_REVIEW || class == SideClass::Machine {
            continue;
        }
        let rows = project.side_rows(&table).unwrap_or_else(|e| {
            problems.push(format!("The links in {table} could not be read: {e}"));
            Vec::new()
        });
        for (row, value) in rows {
            let mut hits = HashSet::new();
            collect_ids(&value, wanted, &mut hits, 0);
            for id in hits {
                out.entry(id).or_default().push(LinkRef { table: table.clone(), row: row.clone(), label: label(&row, &value), via: LinkVia::Block });
            }
        }
    }
    out
}

fn collect_ids(v: &Value, wanted: &HashSet<String>, hits: &mut HashSet<String>, depth: usize) {
    if depth > 64 {
        return;
    }
    match v {
        Value::String(s) if wanted.contains(s) => {
            hits.insert(s.clone());
        }
        Value::Array(a) => a.iter().for_each(|x| collect_ids(x, wanted, hits, depth + 1)),
        Value::Object(o) => o.values().for_each(|x| collect_ids(x, wanted, hits, depth + 1)),
        _ => {}
    }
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
pub(super) fn record(project: &mut Project, doc_id: &str, revision: i64, review: &Review, problems: &mut Vec<String>) {
    if review.items.is_empty() && review.gone.is_empty() {
        return;
    }
    let mut rows: Vec<(String, Value)> = Vec::new();
    for i in review.items.iter().filter(|i| !i.links.is_empty()) {
        let value = json!({"doc": doc_id, "kind": "ambiguous", "old": i.old.to_string(), "candidates": i.candidates.iter().map(ToString::to_string).collect::<Vec<_>>(), "links": i.links});
        rows.push((format!("{revision}:{}", i.old), value));
    }
    for g in &review.gone {
        let kind = if g.why == Gone::Merged { "merged" } else { "deleted" };
        rows.push((format!("{revision}:{}", g.old), json!({"doc": doc_id, "kind": kind, "old": g.old.to_string(), "links": g.links})));
    }
    let others = review.items.iter().filter(|i| i.links.is_empty()).count();
    rows.push((format!("{revision}:summary"), json!({"doc": doc_id, "kind": "summary", "ambiguousWithoutLinks": others})));
    for (id, value) in rows {
        if let Err(e) = project.add_machine_row(T_REVIEW, &id, &value) {
            problems.push(format!("The review could not be recorded: {e}"));
            return;
        }
    }
}

impl Review {
    /// After a save the old ids of the blocks nobody confirmed are retired for good: what hung on them is dangling.
    pub(super) fn settle(&mut self, decision: &dyn Fn(&BlockId) -> Option<Decision>) {
        for item in std::mem::take(&mut self.items) {
            if decision(&item.old).is_some_and(|d| d.same) {
                continue;
            }
            let links: Vec<LinkRef> = item.links.into_iter().filter(|l| l.via == LinkVia::Block).collect();
            if !links.is_empty() {
                self.gone.push(GoneBlock { old: item.old, why: Gone::NewBlock, into: None, old_text: item.old_text, links });
            }
        }
    }

    /// The review as the commands and the window show it. `decision` reads the author's current answer.
    pub(super) fn to_json(&self, script: &Script, decision: &dyn Fn(&BlockId) -> Option<Decision>) -> Value {
        let (mut pending, mut resolved, mut dangling, mut others) = (Vec::new(), Vec::new(), Vec::new(), 0usize);
        let mut linked: HashSet<(&str, &str)> = HashSet::new();
        let dangle = |old: &BlockId, why: &str, into: Option<BlockId>, old_text: &Option<String>, links: &[LinkRef]| json!({"old": old.to_string(), "why": why, "into": into.map(|i| i.to_string()), "oldText": old_text, "links": links});
        for item in &self.items {
            let answer = decision(&item.old);
            match answer {
                Some(d) if d.same && script.paras.iter().any(|p| p.id == Some(item.old)) => {
                    resolved.push(json!({"old": item.old.to_string(), "decision": "same"}))
                }
                Some(d) if d.fingerprints.iter().any(|f| item.fingerprints.contains(f)) => {
                    // Only a row that holds the block's own id dangles; a scene id still points at its scene.
                    let own: Vec<LinkRef> = item.links.iter().filter(|l| l.via == LinkVia::Block).cloned().collect();
                    if own.is_empty() {
                        others += 1;
                    } else {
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
            };
            dangling.push(dangle(&g.old, why, g.into, &g.old_text, &g.links));
        }
        let counts =
            json!({"pending": pending.len(), "links": linked.len(), "others": others, "dangling": dangling.len(), "resolved": resolved.len()});
        json!({"pending": pending, "others": others, "dangling": dangling, "resolved": resolved, "counts": counts})
    }
}
