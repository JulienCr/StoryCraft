//! Side store: rows of the bible, notes and anchors that must stay consistent with a version of the
//! text (ADR-004). Author edits travel as compare-and-set patches, derived data as final values.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Result, invalid};
use crate::ids::{validate_name, validate_row_id};
use crate::schema::IndexedField;

/// Who writes a side table (ADR-004 decision 3); it decides which save path may touch it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SideClass {
    /// Written by the author through actions: the target of [`SidePatch`].
    Author,
    /// Added by machine writers (proposals, imports): never patched, never undone.
    Machine,
    /// Recomputed from the script at save time: written as [`DerivedRow`] final values.
    Derived,
}

impl SideClass {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            SideClass::Author => "author",
            SideClass::Machine => "machine",
            SideClass::Derived => "derived",
        }
    }
    fn parse(s: &str) -> SideClass {
        match s {
            "machine" => SideClass::Machine,
            "derived" => SideClass::Derived,
            _ => SideClass::Author,
        }
    }
}

/// A compare-and-set change of one row; `None` stands for an absent row. The inverse swaps the two
/// fields. Applying a patch whose result is already there is a no-op; any other current value is a conflict.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SidePatch {
    pub table: String,
    pub id: String,
    pub expect: Option<Value>,
    pub value: Option<Value>,
}

impl SidePatch {
    /// The patch that undoes this one.
    pub fn inverse(&self) -> SidePatch {
        SidePatch { table: self.table.clone(), id: self.id.clone(), expect: self.value.clone(), value: self.expect.clone() }
    }
}

/// A recomputed row written as its final value, without a guard; `None` deletes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DerivedRow {
    pub table: String,
    pub id: String,
    pub value: Option<Value>,
}

/// The `side_json` column of the save journal and of a revision (ADR-004 decision 5).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SideEffects {
    pub patches: Vec<SidePatch>,
    pub derived: Vec<DerivedRow>,
}

pub(crate) fn declare_table(conn: &Connection, name: &str, class: SideClass) -> Result<()> {
    validate_name("side table", name)?;
    match table_class(conn, name)? {
        Some(existing) if existing == class => Ok(()),
        Some(existing) => invalid(format!("side table {name} is already declared {existing:?}, not {class:?}")),
        None => {
            conn.execute("INSERT INTO side_tables(name, class) VALUES (?1, ?2)", params![name, class.as_str()])?;
            Ok(())
        }
    }
}

pub(crate) fn table_class(conn: &Connection, name: &str) -> Result<Option<SideClass>> {
    Ok(conn.query_row("SELECT class FROM side_tables WHERE name = ?1", [name], |r| r.get::<_, String>(0)).optional()?.map(|s| SideClass::parse(&s)))
}

pub(crate) fn read_row(conn: &Connection, table: &str, id: &str) -> Result<Option<Value>> {
    let text: Option<String> =
        conn.query_row("SELECT value_json FROM side_rows WHERE tbl = ?1 AND row_id = ?2", [table, id], |r| r.get(0)).optional()?;
    Ok(text.map(|t| serde_json::from_str(&t)).transpose()?)
}

pub(crate) fn read_table(conn: &Connection, table: &str) -> Result<Vec<(String, Value)>> {
    let mut stmt = conn.prepare("SELECT row_id, value_json FROM side_rows WHERE tbl = ?1 ORDER BY row_id")?;
    collect_rows(&mut stmt, [table])
}

pub(crate) fn read_by_field(conn: &Connection, table: &str, field: IndexedField, value: &str) -> Result<Vec<(String, Value)>> {
    collect_rows(&mut conn.prepare(&field.query_sql())?, [table, value])
}

fn collect_rows<P: rusqlite::Params>(stmt: &mut rusqlite::Statement<'_>, params: P) -> Result<Vec<(String, Value)>> {
    let raw = stmt.query_map(params, |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
    raw.into_iter().map(|(id, json)| Ok((id, serde_json::from_str(&json)?))).collect()
}

fn write_row(conn: &Connection, table: &str, id: &str, value: &Option<Value>) -> Result<()> {
    match value {
        Some(v) => conn.execute(
            "INSERT INTO side_rows(tbl, row_id, value_json) VALUES (?1, ?2, ?3) \
             ON CONFLICT(tbl, row_id) DO UPDATE SET value_json = excluded.value_json",
            params![table, id, v.to_string()],
        )?,
        None => conn.execute("DELETE FROM side_rows WHERE tbl = ?1 AND row_id = ?2", [table, id])?,
    };
    Ok(())
}

/// Reject unknown tables, tables of the wrong class and malformed ids, before anything is journaled.
pub(crate) fn validate(conn: &Connection, side: &SideEffects) -> Result<()> {
    let mut classes: HashMap<String, Option<SideClass>> = HashMap::new();
    let mut class_of = |table: &str| -> Result<Option<SideClass>> {
        if let Some(c) = classes.get(table) {
            return Ok(*c);
        }
        validate_name("side table", table)?;
        let c = table_class(conn, table)?;
        classes.insert(table.to_string(), c);
        Ok(c)
    };
    for p in &side.patches {
        validate_row_id(&p.id)?;
        match class_of(&p.table)? {
            Some(SideClass::Author) => {}
            Some(other) => return invalid(format!("side table {} is {other:?}: actions can only patch author tables", p.table)),
            None => return invalid(format!("side table {} is not declared", p.table)),
        }
    }
    for d in &side.derived {
        validate_row_id(&d.id)?;
        match class_of(&d.table)? {
            Some(SideClass::Derived) => {}
            Some(other) => return invalid(format!("side table {} is {other:?}: only derived tables take recomputed rows", d.table)),
            None => return invalid(format!("side table {} is not declared", d.table)),
        }
    }
    Ok(())
}

/// Compare-and-set the patches in order. With `write` false nothing is changed: rows touched by an
/// earlier patch of the list are read from an overlay, so a chain on one row checks out.
pub(crate) fn run_patches(conn: &Connection, patches: &[SidePatch], write: bool) -> Result<()> {
    let mut overlay: HashMap<(&str, &str), Option<Value>> = HashMap::new();
    for p in patches {
        let current = match overlay.get(&(p.table.as_str(), p.id.as_str())) {
            Some(v) => v.clone(),
            None => read_row(conn, &p.table, &p.id)?,
        };
        if current != p.value {
            if current != p.expect {
                return Err(Error::SideConflict { table: p.table.clone(), id: p.id.clone() });
            }
            if write {
                write_row(conn, &p.table, &p.id, &p.value)?;
            }
        }
        overlay.insert((p.table.as_str(), p.id.as_str()), p.value.clone());
    }
    Ok(())
}

pub(crate) fn apply_derived(conn: &Connection, derived: &[DerivedRow]) -> Result<()> {
    for d in derived {
        write_row(conn, &d.table, &d.id, &d.value)?;
    }
    Ok(())
}
