//! Identity rows a save carries (ADR-001, ADR-003 section 16), and the guards that refuse the incoherent.
//!
//! These are plain data: ids are opaque text, fingerprints carry an algorithm prefix. Producing
//! them from a script is the identity registry's job; the store only checks and applies them.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, invalid};
use crate::ids::{validate_fingerprint, validate_id, validate_name};

/// Events one save may append; a bound, not a measurement.
pub const MAX_EVENTS_PER_SAVE: usize = 100_000;
const MAX_EVENT_DETAIL_BYTES: usize = 4096;
const MAX_CANDIDATES: usize = 64;
/// Cap of an opaque block signature (an encoded sketch is a few hundred bytes).
const MAX_SIGNATURE_BYTES: usize = 4096;

/// One entry of the ordered block list of a document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRow {
    pub block_id: String,
    pub fingerprint: String,
    pub scene_id: Option<String>,
    /// Opaque reconciliation signature (`Signature::encode()` text, SC-005b); `None` until computed.
    #[serde(default)]
    pub signature: Option<String>,
}

/// Why a block id was retired.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetireReason {
    Deleted,
    MergedInto,
    SplitFrom,
    Ambiguous,
}

impl RetireReason {
    fn as_str(self) -> &'static str {
        match self {
            RetireReason::Deleted => "deleted",
            RetireReason::MergedInto => "merged_into",
            RetireReason::SplitFrom => "split_from",
            RetireReason::Ambiguous => "ambiguous",
        }
    }
    fn parse(s: &str) -> RetireReason {
        match s {
            "merged_into" => RetireReason::MergedInto,
            "split_from" => RetireReason::SplitFrom,
            "ambiguous" => RetireReason::Ambiguous,
            _ => RetireReason::Deleted,
        }
    }
}

/// A block id retired by this save. It is never given to other content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TombstoneRow {
    pub block_id: String,
    /// The fingerprint the block had when it was retired: what a later `revived` event must match.
    pub last_fingerprint: String,
    pub reason: RetireReason,
    pub merged_into: Option<String>,
    pub split_from: Option<String>,
}

/// Copies that could not be told apart (DATA-023/024): data, applied as a whole by the save.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmbiguityRow {
    pub old_block_id: Option<String>,
    pub candidates: Vec<String>,
    pub resolved: bool,
}

/// An entry of the append-only identity journal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum IdentityEvent {
    /// A retired id is live again (undo after save). Accepted only when `fingerprint` equals the
    /// tombstone's `last_fingerprint` and the block comes back in the same save with it.
    Revived { block_id: String, fingerprint: String },
    /// Any other event; `kind` is lowercase text, `detail` a small JSON value.
    Other { kind: String, block_id: Option<String>, detail: serde_json::Value },
}

/// The identity side of a save: the full ordered mapping plus what changed around it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IdentityRows {
    /// The complete ordered block list of the document after the save.
    pub blocks: Vec<BlockRow>,
    /// Only the ids retired by this revision.
    pub tombstones: Vec<TombstoneRow>,
    /// The complete ambiguity state of the document after the save.
    pub ambiguities: Vec<AmbiguityRow>,
    /// Events to append, in order.
    pub events: Vec<IdentityEvent>,
}

/// A tombstone as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredTombstone {
    pub block_id: String,
    pub doc_id: String,
    pub last_fingerprint: String,
    pub reason: RetireReason,
    pub merged_into: Option<String>,
    pub split_from: Option<String>,
    pub retired_at_revision: i64,
    /// `Some` once a `revived` event lifted it.
    pub revived_at_revision: Option<i64>,
}

/// An identity event as stored.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredEvent {
    pub revision: i64,
    pub kind: String,
    pub block_id: Option<String>,
    pub fingerprint: Option<String>,
    pub detail: serde_json::Value,
}

/// Check `rows` against the state of `doc_id` in `conn` (X6). Reads only; nothing is written.
pub(crate) fn validate(conn: &Connection, doc_id: &str, rows: &IdentityRows, max_blocks: usize) -> Result<()> {
    if rows.blocks.len() > max_blocks {
        return Err(Error::TooLarge { what: "block list", size: rows.blocks.len() as u64, max: max_blocks as u64 });
    }
    if rows.events.len() > MAX_EVENTS_PER_SAVE {
        return Err(Error::TooLarge { what: "identity events", size: rows.events.len() as u64, max: MAX_EVENTS_PER_SAVE as u64 });
    }
    check_syntax(rows)?;
    let mut live_ids = HashSet::new();
    for b in &rows.blocks {
        if !live_ids.insert(b.block_id.as_str()) {
            return invalid(format!("duplicate block id {}", b.block_id));
        }
    }
    let new_tombs = check_tombstones(conn, doc_id, rows, &live_ids)?;
    let revived = check_revivals(conn, doc_id, rows, &live_ids, &new_tombs)?;

    // Ids a pending save of another document will insert: claiming one would make that journal impossible to complete.
    let mut reserved = HashMap::new();
    let mut pending = conn.prepare("SELECT doc_id, rows_json FROM save_journal WHERE doc_id <> ?1")?;
    for entry in pending.query_map([doc_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (other, rows_json) = entry?;
        for b in serde_json::from_str::<IdentityRows>(&rows_json)?.blocks {
            reserved.insert(b.block_id, other.clone());
        }
    }
    let mut tomb_of = conn.prepare("SELECT doc_id, revived_at_revision FROM tombstones WHERE block_id = ?1")?;
    let mut owner = conn.prepare("SELECT doc_id FROM block_map WHERE block_id = ?1")?;
    for b in &rows.blocks {
        let tomb: Option<(String, Option<i64>)> = tomb_of.query_row([&b.block_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if let Some((tomb_doc, revived_at)) = tomb {
            if tomb_doc != doc_id {
                return invalid(format!("block id {} was retired in document {tomb_doc} and cannot move to {doc_id}", b.block_id));
            }
            if revived_at.is_none() && !revived.contains(b.block_id.as_str()) {
                return invalid(format!("block id {} was retired and cannot be reused", b.block_id));
            }
        }
        if let Some(other) = reserved.get(&b.block_id) {
            return invalid(format!("block id {} is reserved by a pending save of document {other}", b.block_id));
        }
        if let Some(other) = owner.query_row([&b.block_id], |r| r.get::<_, String>(0)).optional()?
            && other != doc_id
        {
            return invalid(format!("block id {} belongs to document {other}", b.block_id));
        }
    }
    let mut current = conn.prepare("SELECT block_id FROM block_map WHERE doc_id = ?1")?;
    let stored: Vec<String> = current.query_map([doc_id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    for id in stored {
        if !live_ids.contains(id.as_str()) && !new_tombs.contains(id.as_str()) {
            return invalid(format!("block id {id} disappeared without a tombstone"));
        }
    }
    Ok(())
}

fn check_syntax(rows: &IdentityRows) -> Result<()> {
    for b in &rows.blocks {
        validate_id("block id", &b.block_id)?;
        validate_fingerprint(&b.fingerprint)?;
        if let Some(s) = &b.scene_id {
            validate_id("scene id", s)?;
        }
        if let Some(sig) = &b.signature
            && (sig.len() > MAX_SIGNATURE_BYTES || sig.chars().any(char::is_control))
        {
            return invalid(format!("signature of block {} is over {MAX_SIGNATURE_BYTES} bytes or has control characters", b.block_id));
        }
    }
    for t in &rows.tombstones {
        validate_id("tombstone block id", &t.block_id)?;
        validate_fingerprint(&t.last_fingerprint)?;
        for (field, v) in [("merged_into", &t.merged_into), ("split_from", &t.split_from)] {
            if let Some(v) = v {
                validate_id(field, v)?;
            }
        }
        let coherent = match t.reason {
            RetireReason::MergedInto => t.merged_into.is_some() && t.split_from.is_none(),
            RetireReason::SplitFrom => t.split_from.is_some() && t.merged_into.is_none(),
            RetireReason::Deleted | RetireReason::Ambiguous => t.merged_into.is_none() && t.split_from.is_none(),
        };
        if !coherent {
            return invalid(format!("tombstone {} has a reason that does not match its merged_into/split_from", t.block_id));
        }
    }
    for a in &rows.ambiguities {
        if let Some(o) = &a.old_block_id {
            validate_id("ambiguity old block id", o)?;
        }
        if a.candidates.is_empty() || a.candidates.len() > MAX_CANDIDATES {
            return invalid(format!("an ambiguity needs 1 to {MAX_CANDIDATES} candidates"));
        }
        for c in &a.candidates {
            validate_id("ambiguity candidate", c)?;
        }
    }
    for e in &rows.events {
        match e {
            IdentityEvent::Revived { block_id, fingerprint } => {
                validate_id("revived block id", block_id)?;
                validate_fingerprint(fingerprint)?;
            }
            IdentityEvent::Other { kind, block_id, detail } => {
                validate_name("event kind", kind)?;
                if kind == "revived" {
                    return invalid("a revived event is the Revived variant, with a fingerprint");
                }
                if let Some(b) = block_id {
                    validate_id("event block id", b)?;
                }
                if detail.to_string().len() > MAX_EVENT_DETAIL_BYTES {
                    return Err(Error::TooLarge { what: "event detail", size: detail.to_string().len() as u64, max: MAX_EVENT_DETAIL_BYTES as u64 });
                }
            }
        }
    }
    Ok(())
}

/// The tombstones must retire live ids of this document, once each. Returns their ids.
fn check_tombstones<'a>(conn: &Connection, doc_id: &str, rows: &'a IdentityRows, live_ids: &HashSet<&str>) -> Result<HashSet<&'a str>> {
    let mut live_here = conn.prepare("SELECT 1 FROM block_map WHERE doc_id = ?1 AND block_id = ?2")?;
    let mut seen = HashSet::new();
    for t in &rows.tombstones {
        if !seen.insert(t.block_id.as_str()) {
            return invalid(format!("duplicate tombstone for block id {}", t.block_id));
        }
        if !live_here.exists([doc_id, t.block_id.as_str()])? {
            return invalid(format!("block id {} is not live in this document and cannot be retired", t.block_id));
        }
        if live_ids.contains(t.block_id.as_str()) {
            return invalid(format!("block id {} is both live and retired", t.block_id));
        }
    }
    Ok(seen)
}

/// Each `Revived` event must lift an active tombstone of this document, with its exact last fingerprint,
/// for a block that comes back in the same save with that fingerprint. Returns the revived ids.
fn check_revivals<'a>(
    conn: &Connection,
    doc_id: &str,
    rows: &'a IdentityRows,
    live_ids: &HashSet<&str>,
    new_tombs: &HashSet<&str>,
) -> Result<HashSet<&'a str>> {
    let mut tomb = conn.prepare("SELECT doc_id, last_fingerprint, revived_at_revision FROM tombstones WHERE block_id = ?1")?;
    let by_id: HashMap<&str, &BlockRow> = rows.blocks.iter().map(|b| (b.block_id.as_str(), b)).collect();
    let mut seen = HashSet::new();
    for e in &rows.events {
        let IdentityEvent::Revived { block_id, fingerprint } = e else { continue };
        if !seen.insert(block_id.as_str()) {
            return invalid(format!("block id {block_id} is revived twice in one save"));
        }
        let Some((tomb_doc, last, revived_at)) =
            tomb.query_row([block_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?))).optional()?
        else {
            return invalid(format!("block id {block_id} has no tombstone to revive"));
        };
        if tomb_doc != doc_id {
            return invalid(format!("block id {block_id} was retired in document {tomb_doc}: a block never moves between documents"));
        }
        if revived_at.is_some() {
            return invalid(format!("block id {block_id} is already live again"));
        }
        if &last != fingerprint {
            return invalid(format!("revive of {block_id} refused: fingerprint {fingerprint} is not the retired {last}"));
        }
        if !live_ids.contains(block_id.as_str()) || new_tombs.contains(block_id.as_str()) {
            return invalid(format!("revived block id {block_id} must come back live in the same save"));
        }
        if by_id[block_id.as_str()].fingerprint != *fingerprint {
            return invalid(format!("revived block id {block_id} comes back with another fingerprint than the revived one"));
        }
    }
    Ok(seen)
}

/// Apply `rows` to the database inside transaction B. Order matters: revivals lift tombstones
/// before their blocks are inserted, new tombstones go in once their blocks are gone.
pub(crate) fn apply(tx: &Transaction, doc_id: &str, new_revision: i64, rows: &IdentityRows) -> Result<()> {
    tx.execute("DELETE FROM block_map WHERE doc_id = ?1", [doc_id])?;
    for e in &rows.events {
        match e {
            IdentityEvent::Revived { block_id, fingerprint } => {
                tx.execute(
                    "INSERT INTO identity_events(doc_id, revision, kind, block_id, fingerprint, detail_json) VALUES (?1, ?2, 'revived', ?3, ?4, 'null')",
                    params![doc_id, new_revision, block_id, fingerprint],
                )?;
                let n = tx.execute(
                    "UPDATE tombstones SET revived_at_revision = ?1 WHERE block_id = ?2 AND doc_id = ?3 AND revived_at_revision IS NULL",
                    params![new_revision, block_id, doc_id],
                )?;
                if n != 1 {
                    return invalid(format!("revive of {block_id} found no active tombstone"));
                }
            }
            IdentityEvent::Other { kind, block_id, detail } => {
                tx.execute(
                    "INSERT INTO identity_events(doc_id, revision, kind, block_id, detail_json) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![doc_id, new_revision, kind, block_id, detail.to_string()],
                )?;
            }
        }
    }
    for t in &rows.tombstones {
        tx.execute(
            "INSERT INTO tombstones(block_id, doc_id, last_fingerprint, reason, merged_into, split_from, retired_at_revision) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
             ON CONFLICT(block_id) DO UPDATE SET last_fingerprint = excluded.last_fingerprint, reason = excluded.reason, \
             merged_into = excluded.merged_into, split_from = excluded.split_from, retired_at_revision = excluded.retired_at_revision, \
             revived_at_revision = NULL WHERE tombstones.revived_at_revision IS NOT NULL AND tombstones.doc_id = excluded.doc_id",
            params![t.block_id, doc_id, t.last_fingerprint, t.reason.as_str(), t.merged_into, t.split_from, new_revision],
        )?;
        if tx.changes() != 1 {
            return invalid(format!("tombstone for {} was refused by the store", t.block_id));
        }
    }
    for (ord, b) in rows.blocks.iter().enumerate() {
        tx.execute(
            "INSERT INTO block_map(doc_id, ord, block_id, fingerprint, scene_id, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![doc_id, ord as i64, b.block_id, b.fingerprint, b.scene_id, b.signature],
        )?;
    }
    tx.execute("DELETE FROM ambiguities WHERE doc_id = ?1", [doc_id])?;
    for (seq, a) in rows.ambiguities.iter().enumerate() {
        tx.execute(
            "INSERT INTO ambiguities(doc_id, seq, old_block_id, candidates_json, status) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![doc_id, seq as i64, a.old_block_id, serde_json::to_string(&a.candidates)?, if a.resolved { "resolved" } else { "open" }],
        )?;
    }
    Ok(())
}

pub(crate) fn read_blocks(conn: &Connection, doc_id: &str) -> Result<Vec<BlockRow>> {
    let mut stmt = conn.prepare("SELECT block_id, fingerprint, scene_id, signature FROM block_map WHERE doc_id = ?1 ORDER BY ord")?;
    let rows = stmt
        .query_map([doc_id], |r| Ok(BlockRow { block_id: r.get(0)?, fingerprint: r.get(1)?, scene_id: r.get(2)?, signature: r.get(3)? }))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub(crate) fn read_tombstone(conn: &Connection, block_id: &str) -> Result<Option<StoredTombstone>> {
    Ok(conn
        .query_row(
            "SELECT block_id, doc_id, last_fingerprint, reason, merged_into, split_from, retired_at_revision, revived_at_revision \
             FROM tombstones WHERE block_id = ?1",
            [block_id],
            |r| {
                Ok(StoredTombstone {
                    block_id: r.get(0)?,
                    doc_id: r.get(1)?,
                    last_fingerprint: r.get(2)?,
                    reason: RetireReason::parse(&r.get::<_, String>(3)?),
                    merged_into: r.get(4)?,
                    split_from: r.get(5)?,
                    retired_at_revision: r.get(6)?,
                    revived_at_revision: r.get(7)?,
                })
            },
        )
        .optional()?)
}

pub(crate) fn read_events(conn: &Connection, doc_id: &str) -> Result<Vec<StoredEvent>> {
    let mut stmt =
        conn.prepare("SELECT revision, kind, block_id, fingerprint, detail_json FROM identity_events WHERE doc_id = ?1 ORDER BY event_id")?;
    let rows = stmt
        .query_map([doc_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?, r.get::<_, String>(4)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|(revision, kind, block_id, fingerprint, detail)| {
            Ok(StoredEvent { revision, kind, block_id, fingerprint, detail: serde_json::from_str(&detail)? })
        })
        .collect()
}

pub(crate) fn read_ambiguities(conn: &Connection, doc_id: &str) -> Result<Vec<AmbiguityRow>> {
    let mut stmt = conn.prepare("SELECT old_block_id, candidates_json, status FROM ambiguities WHERE doc_id = ?1 ORDER BY seq")?;
    let rows = stmt
        .query_map([doc_id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|(old_block_id, cands, status)| {
            Ok(AmbiguityRow { old_block_id, candidates: serde_json::from_str(&cands)?, resolved: status == "resolved" })
        })
        .collect()
}

/// Cap of the JSON of one machine row: a record, not a payload.
const MAX_MACHINE_ROW_BYTES: usize = 64 * 1024;
/// Cap of one row of a log table.
const MAX_LOG_ROW_BYTES: usize = 512 * 1024;

/// The machine tables whose rows their owner may replace or delete: the AI audit journal and the project's AI
/// ceiling (ADR-005 star 7). Every other machine table stays insert-only (ADR-004 decision 3).
pub const LOG_TABLES: [&str; 2] = ["ai_audit", "ai_policy"];

impl crate::project::Project {
    /// Every tombstone of `doc_id`, retired or revived.
    pub fn tombstones(&self, doc_id: &str) -> Result<Vec<StoredTombstone>> {
        let mut stmt = self.conn.prepare("SELECT block_id FROM tombstones WHERE doc_id = ?1 ORDER BY retired_at_revision, block_id")?;
        let ids = stmt.query_map([doc_id], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.extend(read_tombstone(&self.conn, &id)?);
        }
        Ok(out)
    }

    /// The declared side tables and who writes each, ordered by name.
    pub fn side_tables(&self) -> Result<Vec<(String, crate::side::SideClass)>> {
        let mut stmt = self.conn.prepare("SELECT name FROM side_tables ORDER BY name")?;
        let names = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(names.len());
        for name in names {
            if let Some(class) = crate::side::table_class(&self.conn, &name)? {
                out.push((name, class));
            }
        }
        Ok(out)
    }

    /// Add a row to a machine table (ADR-004 decision 3): it is only ever inserted. Returns `false`,
    /// changing nothing, when the row already exists.
    pub fn add_machine_row(&mut self, table: &str, row_id: &str, value: &serde_json::Value) -> Result<bool> {
        self.ensure_writable()?;
        crate::ids::validate_row_id(row_id)?;
        match crate::side::table_class(&self.conn, table)? {
            Some(crate::side::SideClass::Machine) => {}
            Some(other) => return invalid(format!("side table {table} is {other:?}, not a machine table")),
            None => return invalid(format!("side table {table} is not declared")),
        }
        let json = value.to_string();
        if json.len() > MAX_MACHINE_ROW_BYTES {
            return Err(Error::TooLarge { what: "machine row", size: json.len() as u64, max: MAX_MACHINE_ROW_BYTES as u64 });
        }
        let n = self.conn.execute(
            "INSERT INTO side_rows(tbl, row_id, value_json) VALUES (?1, ?2, ?3) ON CONFLICT(tbl, row_id) DO NOTHING",
            params![table, row_id, json],
        )?;
        Ok(n == 1)
    }

    /// Write a row of a log table: inserted, or replaced by its owner. Only the tables of [`LOG_TABLES`] qualify,
    /// so no record table (proposals, imports) can be overwritten. The cap is larger than a record's.
    pub fn put_log_row(&mut self, table: &str, row_id: &str, value: &serde_json::Value) -> Result<()> {
        self.ensure_writable()?;
        crate::ids::validate_row_id(row_id)?;
        self.require_log_table(table)?;
        let json = value.to_string();
        if json.len() > MAX_LOG_ROW_BYTES {
            return Err(Error::TooLarge { what: "log row", size: json.len() as u64, max: MAX_LOG_ROW_BYTES as u64 });
        }
        self.conn.execute(
            "INSERT INTO side_rows(tbl, row_id, value_json) VALUES (?1, ?2, ?3) ON CONFLICT(tbl, row_id) DO UPDATE SET value_json = excluded.value_json",
            params![table, row_id, json],
        )?;
        Ok(())
    }

    /// Delete a row of a log table; `false` when it was not there.
    pub fn remove_log_row(&mut self, table: &str, row_id: &str) -> Result<bool> {
        self.ensure_writable()?;
        self.require_log_table(table)?;
        Ok(self.conn.execute("DELETE FROM side_rows WHERE tbl = ?1 AND row_id = ?2", params![table, row_id])? == 1)
    }

    fn require_log_table(&self, table: &str) -> Result<()> {
        if !LOG_TABLES.contains(&table) {
            return invalid(format!("side table {table} is not a log table"));
        }
        match crate::side::table_class(&self.conn, table)? {
            Some(crate::side::SideClass::Machine) => Ok(()),
            Some(other) => invalid(format!("side table {table} is {other:?}, not a machine table")),
            None => invalid(format!("side table {table} is not declared")),
        }
    }
}
