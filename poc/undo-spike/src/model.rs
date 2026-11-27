//! The StoryCraft stores that are not the script, and the patches that change them.
//!
//! A patch is a compare-and-set on one row: it carries the row it expects and the row it leaves,
//! so its inverse is exact and replaying it after it already ran is a no-op.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type Addr = (String, String);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub table: String,
    pub id: String,
    /// The row required before the patch (`None`: the row must not exist).
    pub expect: Option<Value>,
    /// The row after the patch (`None`: deleted).
    pub value: Option<Value>,
}

impl Patch {
    pub fn inverse(&self) -> Patch {
        Patch { table: self.table.clone(), id: self.id.clone(), expect: self.value.clone(), value: self.expect.clone() }
    }
}

/// The inverse of a patch list: every patch inverted, in reverse order.
pub fn inverse_all(patches: &[Patch]) -> Vec<Patch> {
    patches.iter().rev().map(Patch::inverse).collect()
}

/// A row was not what the patch expected.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub table: String,
    pub id: String,
    pub found: Option<Value>,
    pub expected: Option<Value>,
}

/// The working set between two checkpoints: rows in memory, plus the value every touched row had
/// at the last checkpoint.
#[derive(Clone, Debug, Default)]
pub struct StoryState {
    rows: BTreeMap<String, BTreeMap<String, Value>>,
    touched: BTreeMap<Addr, Option<Value>>,
}

/// Same rows and the same net change since the checkpoint; how a row got there does not matter.
impl PartialEq for StoryState {
    fn eq(&self, other: &Self) -> bool {
        self.rows == other.rows && self.pending() == other.pending()
    }
}

enum Undone {
    Row(Addr, Option<Value>),
    Touched(Addr),
}

/// Reverts a half-applied patch list on error or panic unless disarmed.
struct Revert<'a> {
    state: &'a mut StoryState,
    log: Vec<Undone>,
    armed: bool,
}

impl Drop for Revert<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        while let Some(u) = self.log.pop() {
            match u {
                Undone::Row(a, v) => self.state.set_row(&a, v),
                Undone::Touched(a) => {
                    self.state.touched.remove(&a);
                }
            }
        }
    }
}

impl StoryState {
    pub fn get(&self, table: &str, id: &str) -> Option<&Value> {
        self.rows.get(table)?.get(id)
    }

    pub fn ids(&self, table: &str) -> Vec<String> {
        self.rows.get(table).map(|t| t.keys().cloned().collect()).unwrap_or_default()
    }

    /// A patch that makes the row `value`, from the row as it is now.
    pub fn patch(&self, table: &str, id: &str, value: Option<Value>) -> Patch {
        Patch { table: table.into(), id: id.into(), expect: self.get(table, id).cloned(), value }
    }

    fn set_row(&mut self, a: &Addr, v: Option<Value>) {
        let t = self.rows.entry(a.0.clone()).or_default();
        match v {
            Some(v) => t.insert(a.1.clone(), v),
            None => t.remove(&a.1),
        };
        if t.is_empty() {
            self.rows.remove(&a.0);
        }
    }

    /// Apply in order, all or nothing. With `replay`, a patch whose result is already there is
    /// skipped instead of conflicting.
    pub fn apply(&mut self, patches: &[Patch], replay: bool) -> Result<(), Conflict> {
        let mut g = Revert { state: self, log: Vec::new(), armed: true };
        for p in patches {
            let addr = (p.table.clone(), p.id.clone());
            let found = g.state.get(&p.table, &p.id).cloned();
            if replay && found == p.value {
                continue;
            }
            if found != p.expect {
                return Err(Conflict { table: p.table.clone(), id: p.id.clone(), found, expected: p.expect.clone() });
            }
            if !g.state.touched.contains_key(&addr) {
                g.state.touched.insert(addr.clone(), found.clone());
                g.log.push(Undone::Touched(addr.clone()));
            }
            g.log.push(Undone::Row(addr.clone(), found));
            g.state.set_row(&addr, p.value.clone());
        }
        g.armed = false;
        Ok(())
    }

    /// The net change since the last checkpoint: one patch per row that differs.
    pub fn pending(&self) -> Vec<Patch> {
        let mut out = Vec::new();
        for ((table, id), before) in &self.touched {
            let now = self.get(table, id).cloned();
            if &now != before {
                out.push(Patch { table: table.clone(), id: id.clone(), expect: before.clone(), value: now });
            }
        }
        out
    }

    pub fn mark_checkpoint(&mut self) {
        self.touched.clear();
    }

    /// Rows as the database holds them, nothing pending.
    pub fn from_rows(rows: BTreeMap<String, BTreeMap<String, Value>>) -> Self {
        StoryState { rows, touched: BTreeMap::new() }
    }

    pub fn all_rows(&self) -> &BTreeMap<String, BTreeMap<String, Value>> {
        &self.rows
    }
}
