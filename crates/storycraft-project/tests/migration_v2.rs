//! Schema v2: the block signature column and the bible side tables, migrated from a real v1 package.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use rusqlite::Connection;
use storycraft_project::schema::{self, MIGRATIONS};
use storycraft_project::{
    DB_FILE, Error, FaultMode, IdentityRows, IndexedField, MigrationFault, OpenOptions, Project, SaveOptions, SaveRequest, SideClass,
};

const BIBLE_TABLES: [&str; 5] = ["bible_character", "bible_alias", "bible_location", "bible_relation", "bible_fact"];

/// A package created at schema v1 with the fixture document registered and its blocks mapped.
/// Rows are written by hand: a v2 `save` writes the `signature` column that v1 does not have.
fn v1_package(dir: &Path) {
    let mut p = Project::create_with_schema(dir, "proj-1", "Test", &MIGRATIONS[..1]).unwrap();
    p.declare_side_table(NOTES, SideClass::Author).unwrap();
    p.register_document(DOC, REL).unwrap();
    drop(p);
    let conn = Connection::open(dir.join(DB_FILE)).unwrap();
    conn.execute("UPDATE documents SET revision = 1", []).unwrap();
    for (ord, b) in old_rows().blocks.iter().enumerate() {
        conn.execute(
            "INSERT INTO block_map(doc_id, ord, block_id, fingerprint, scene_id) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![DOC, ord as i64, b.block_id, b.fingerprint, b.scene_id],
        )
        .unwrap();
    }
    conn.execute("INSERT INTO side_rows(tbl, row_id, value_json) VALUES (?1, 'n1', ?2)", [NOTES, "{\"v\":1}"]).unwrap();
}

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join(DB_FILE)).unwrap()
}

fn block_map_columns(conn: &Connection) -> Vec<String> {
    let mut stmt = conn.prepare("PRAGMA table_info(block_map)").unwrap();
    stmt.query_map([], |r| r.get::<_, String>(1)).unwrap().map(Result::unwrap).collect()
}

fn index_names(conn: &Connection) -> Vec<String> {
    let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'index'").unwrap();
    stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap).collect()
}

fn db_backups(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir.join("backups/db")).unwrap().flatten().map(|e| e.path()).collect()
}

#[test]
fn v1_to_v2_adds_the_signature_column_and_the_bible_tables_and_keeps_the_data() {
    let dir = tempfile::tempdir().unwrap();
    v1_package(dir.path());
    assert_eq!(schema::user_version(&db(dir.path())).unwrap(), 1);
    assert!(!block_map_columns(&db(dir.path())).contains(&"signature".to_string()));

    let mut p = Project::open(dir.path(), &OpenOptions::default()).unwrap();
    assert_eq!(p.db_user_version().unwrap(), 2);
    p.recover().unwrap();
    assert!(block_map_columns(&db(dir.path())).contains(&"signature".to_string()));
    let state = p.doc_state(DOC).unwrap();
    assert_eq!(state.rows, old_rows().blocks);
    assert!(state.rows.iter().all(|r| r.signature.is_none()), "rows saved before v2 read back without a signature");
    assert_eq!(p.side_row(NOTES, "n1").unwrap(), side_after_old().0);
    for table in BIBLE_TABLES {
        assert_eq!(p.side_class(table).unwrap(), Some(SideClass::Author), "{table}");
    }
    let indexes = index_names(&db(dir.path()));
    for expected in ["side_rows_subject", "side_rows_from", "side_rows_to", "side_rows_character"] {
        assert!(indexes.iter().any(|n| n == expected), "{expected} missing from {indexes:?}");
    }

    // The backup taken before the migration is a v1 database without the new column.
    let backups = db_backups(dir.path());
    assert_eq!(backups.len(), 1);
    let old = Connection::open(&backups[0]).unwrap();
    assert_eq!(schema::user_version(&old).unwrap(), 1);
    assert!(!block_map_columns(&old).contains(&"signature".to_string()));

    // The next save may carry signatures, and they come back as written.
    let mut rows = state.rows.clone();
    rows[0].signature = Some("s1:1:2:3:4:5".into());
    let req = SaveRequest::new(old_text(), IdentityRows { blocks: rows, ..Default::default() });
    p.save(DOC, 1, &req, &SaveOptions::default()).unwrap();
    let after = p.doc_state(DOC).unwrap().rows;
    assert_eq!(after[0].signature.as_deref(), Some("s1:1:2:3:4:5"));
    assert_eq!(after[1].signature, None);
}

#[test]
fn an_oversized_or_control_character_signature_is_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    for bad in ["x".repeat(5000), "s1:\n".to_string()] {
        let mut rows = old_rows();
        rows.blocks[0].signature = Some(bad);
        let err = p.save(DOC, 1, &SaveRequest::new(old_text(), rows), &SaveOptions::default()).expect_err("refused");
        assert!(matches!(err, Error::Invalid(_)), "{err:?}");
    }
    assert_eq!(p.doc_state(DOC).unwrap().revision, 1);
}

#[test]
fn a_build_that_only_knows_schema_1_keeps_a_v2_package_read_only() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let before = fs::read(dir.path().join(DB_FILE)).unwrap();
    let v1_build = OpenOptions { migrations: &MIGRATIONS[..1], ..OpenOptions::default() };

    let err = Project::open(dir.path(), &v1_build).err().expect("must refuse");
    assert!(matches!(err, Error::NewerSchema { found: 2, supported: 1 }), "{err:?}");
    assert_eq!(fs::read(dir.path().join(DB_FILE)).unwrap(), before, "not a byte written");

    let ro = Project::open(dir.path(), &OpenOptions { read_only: true, ..v1_build }).unwrap();
    assert_eq!(ro.db_user_version().unwrap(), 2);
    assert_eq!(ro.doc_state(DOC).unwrap().rows, old_rows().blocks);
    assert!(ro.side_rows("bible_character").unwrap().is_empty());
}

#[test]
fn indexed_field_lookups_use_the_v2_indexes() {
    let dir = tempfile::tempdir().unwrap();
    drop(seeded(dir.path()));
    let conn = db(dir.path());
    for (field, index) in [
        (IndexedField::SubjectId, "side_rows_subject"),
        (IndexedField::FromId, "side_rows_from"),
        (IndexedField::ToId, "side_rows_to"),
        (IndexedField::CharacterId, "side_rows_character"),
    ] {
        let sql = format!("EXPLAIN QUERY PLAN {}", field.query_sql());
        let plan: String = conn.query_row(&sql, ["bible_fact", "c1"], |r| r.get(3)).unwrap();
        assert!(plan.contains(index), "{field:?}: {plan}");
    }
}

#[test]
fn side_rows_by_returns_the_rows_of_one_table_with_the_field_value() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = seeded(dir.path());
    let fact = |subject: &str| serde_json::json!({"subject": {"kind": "character", "id": subject}});
    let patches = vec![
        storycraft_project::SidePatch { table: "bible_fact".into(), id: "f1".into(), expect: None, value: Some(fact("c1")) },
        storycraft_project::SidePatch { table: "bible_fact".into(), id: "f2".into(), expect: None, value: Some(fact("c2")) },
        storycraft_project::SidePatch { table: "bible_fact".into(), id: "f3".into(), expect: None, value: Some(fact("c1")) },
    ];
    p.save(DOC, 1, &SaveRequest::new(old_text(), old_rows()).with_patches(patches), &SaveOptions::default()).unwrap();
    let ids: Vec<String> = p.side_rows_by("bible_fact", IndexedField::SubjectId, "c1").unwrap().into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, ["f1", "f3"]);
    assert!(p.side_rows_by("bible_fact", IndexedField::SubjectId, "zz").unwrap().is_empty());
    assert_eq!(p.side_rows("bible_fact").unwrap().len(), 3);
}

#[test]
fn a_failed_production_v1_to_v2_migration_leaves_the_v1_package_and_one_backup() {
    for after_statements in 1..=3 {
        let dir = tempfile::tempdir().unwrap();
        v1_package(dir.path());
        let before = block_map_columns(&db(dir.path()));
        let fault = MigrationFault { after_statements, mode: FaultMode::Error };
        let err = Project::open(dir.path(), &OpenOptions { migration_fault: Some(fault), ..OpenOptions::default() }).err().expect("must fail");
        assert!(matches!(err, Error::MigrationFailed { to: 2, step, .. } if step == after_statements), "{err:?}");

        let conn = db(dir.path());
        assert_eq!(schema::user_version(&conn).unwrap(), 1, "after {after_statements} statements");
        assert_eq!(block_map_columns(&conn), before, "the new column rolled back");
        let declared: i64 = conn.query_row("SELECT count(*) FROM side_tables WHERE name LIKE 'bible_%'", [], |r| r.get(0)).unwrap();
        assert_eq!(declared, 0, "no bible table was declared");
        assert!(!index_names(&conn).iter().any(|n| n.starts_with("side_rows_")));
        assert_eq!(db_backups(dir.path()).len(), 1, "the backup was taken before the attempt");

        // The next launch migrates cleanly.
        assert_eq!(Project::open(dir.path(), &OpenOptions::default()).unwrap().db_user_version().unwrap(), 2);
    }
}
