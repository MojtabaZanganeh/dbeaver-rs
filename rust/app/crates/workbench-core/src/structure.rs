// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! SQLite structure browser. The navigator lists main objects, so metadata must
//! not be redirected by equally named temporary tables or indexes.
use super::{Database, DbError, MAX_RESULT_BYTES, MAX_ROWS, QUERY_TIMEOUT};
use rusqlite::{Connection, Row, types::ValueRef};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Instant,
};
use workbench_types::{ColumnDetail, ForeignKeyDetail, IndexDetail, IndexTerm, TableStructure};

impl Database {
    pub fn structure(&self, name: &str) -> Result<TableStructure, DbError> {
        let session = self.try_connection()?;
        let connection = &session.connection;
        self.cancelled.store(false, Ordering::SeqCst);
        let cancelled = Arc::clone(&self.cancelled);
        let started = Instant::now();
        connection.progress_handler(
            1_000,
            Some(move || cancelled.load(Ordering::SeqCst) || started.elapsed() >= QUERY_TIMEOUT),
        );
        let result = describe(
            connection,
            name,
            Budget {
                rows: MAX_ROWS,
                bytes: MAX_RESULT_BYTES,
            },
        );
        connection.progress_handler(0, None::<fn() -> bool>);
        result
    }
}

// Count text before cloning it. Charge index terms against the same allowance
// as the rest of the object, rather than resetting it for each index.
struct Budget {
    rows: usize,
    bytes: usize,
}
impl Budget {
    fn charge_text(&mut self, row: &Row<'_>) -> Result<(), DbError> {
        for i in 0..row.as_ref().column_count() {
            if let ValueRef::Text(data) = row.get_ref(i)? {
                self.bytes = self
                    .bytes
                    .checked_sub(data.len())
                    .ok_or(DbError::ResultTooLarge)?;
            }
        }
        Ok(())
    }
    fn read<T>(
        &mut self,
        conn: &Connection,
        sql: &str,
        name: &str,
        decode: impl Fn(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, DbError> {
        let mut statement = conn.prepare(sql)?;
        let mut rows = statement.query([name])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            self.rows = self.rows.checked_sub(1).ok_or(DbError::ResultTooLarge)?;
            self.charge_text(row)?;
            items.push(decode(row)?);
        }
        Ok(items)
    }
}

fn describe(conn: &Connection, name: &str, mut budget: Budget) -> Result<TableStructure, DbError> {
    // Keep this cursor open until the end so all reads use one schema snapshot,
    // including when the user already has a transaction with uncommitted DDL.
    let mut object = conn.prepare(
        "SELECT name, type, sql FROM main.sqlite_schema
         WHERE type IN ('table', 'view') AND name = ?1 COLLATE NOCASE
         AND substr(name, 1, 7) COLLATE NOCASE <> 'sqlite_'",
    )?;
    let mut matches = object.query([name])?;
    let row = matches
        .next()?
        .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    budget.charge_text(row)?;
    let name: String = row.get(0)?;
    let mut indexes = budget.read(
        conn,
        r#"SELECT i.name, i."unique", i.origin, i.partial, s.sql
           FROM pragma_index_list(?1, 'main') AS i
           LEFT JOIN main.sqlite_schema AS s ON s.type = 'index' AND s.name = i.name
           ORDER BY i.seq"#,
        &name,
        |r| {
            Ok(IndexDetail {
                name: r.get(0)?,
                unique: r.get(1)?,
                origin: r.get(2)?,
                partial: r.get(3)?,
                sql: r.get(4)?,
                terms: Vec::new(),
            })
        },
    )?;
    for index in &mut indexes {
        // Exclude auxiliary row identifiers and included WITHOUT ROWID columns.
        index.terms = budget.read(
            conn,
            r#"SELECT name, "desc", coll FROM pragma_index_xinfo(?1, 'main')
               WHERE "key" = 1 ORDER BY seqno"#,
            &index.name,
            |r| {
                Ok(IndexTerm {
                    column: r.get(0)?,
                    descending: Some(r.get(1)?),
                    collation: r.get(2)?,
                })
            },
        )?;
    }
    // An INTEGER PRIMARY KEY that aliases rowid is implicitly non-null. A
    // separate PK index distinguishes composite and inline DESC exceptions.
    let has_pk_index = indexes.iter().any(|i| i.origin == "pk");
    let columns = budget.read(
        conn,
        r#"SELECT name, type, "notnull", pk, dflt_value, hidden
           FROM pragma_table_xinfo(?1, 'main') ORDER BY cid"#,
        &name,
        |r| {
            let data_type: String = r.get(1)?;
            let primary_key_position = r.get(3)?;
            let rowid = !has_pk_index
                && primary_key_position == 1
                && data_type.eq_ignore_ascii_case("INTEGER");
            Ok(ColumnDetail {
                name: r.get(0)?,
                data_type,
                nullable: !r.get::<_, bool>(2)? && !rowid,
                primary_key_position,
                default_sql: r.get(4)?,
                hidden: r.get(5)?,
            })
        },
    )?;
    let foreign_keys = budget.read(
        conn,
        r#"SELECT id, seq, "from", "table", "to", on_update, on_delete
           FROM pragma_foreign_key_list(?1, 'main') ORDER BY id, seq"#,
        &name,
        |r| {
            Ok(ForeignKeyDetail {
                id: r.get(0)?,
                position: r.get(1)?,
                column: r.get(2)?,
                target_table: r.get(3)?,
                target_column: r.get(4)?,
                on_update: r.get(5)?,
                on_delete: r.get(6)?,
                delete_applies: true,
                definition_sql: None,
            })
        },
    )?;
    Ok(TableStructure {
        name,
        kind: row.get(1)?,
        sql: row.get(2)?,
        columns,
        indexes,
        foreign_keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_identifiers_generated_columns_and_partial_indexes() -> Result<(), DbError> {
        let db = Database::demo()?;
        db.execute(
            r#"CREATE TABLE "داده'ها"(
            id INTEGER PRIMARY KEY, label TEXT NOT NULL DEFAULT 'تهران',
            optional DEFAULT NULL, shadow TEXT AS (lower(label)) VIRTUAL,
            size INTEGER AS (length(label)) STORED)"#,
        )?;
        db.execute(
            r#"CREATE UNIQUE INDEX "جستجو'ی" ON "داده'ها"(
            lower(label) DESC, label COLLATE NOCASE) WHERE optional IS NOT NULL"#,
        )?;
        db.execute(r#"CREATE TEMP TABLE "داده'ها"(wrong INTEGER)"#)?;
        let details = db.structure("داده'ها")?;
        assert_eq!(details.columns.len(), 5);
        assert_eq!(details.columns[0].primary_key_position, 1);
        assert!(!details.columns[0].nullable);
        assert_eq!(details.columns[0].default_sql, None);
        assert!(!details.columns[1].nullable);
        assert_eq!(details.columns[1].default_sql.as_deref(), Some("'تهران'"));
        assert_eq!(details.columns[2].default_sql.as_deref(), Some("NULL"));
        assert_eq!(details.columns[3].hidden, 2);
        assert_eq!(details.columns[4].hidden, 3);
        let ix = &details.indexes[0];
        assert!(ix.unique && ix.partial);
        assert_eq!(ix.terms.len(), 2);
        assert!(ix.terms[0].column.is_none() && ix.terms[0].descending == Some(true));
        assert_eq!(ix.terms[1].column.as_deref(), Some("label"));
        assert_eq!(ix.terms[1].collation.as_deref(), Some("NOCASE"));
        assert!(
            ix.sql
                .as_deref()
                .is_some_and(|s| s.contains("WHERE optional IS NOT NULL"))
        );
        assert!(db.structure("missing' OR 1=1 --").is_err());
        Ok(())
    }

    #[test]
    fn composite_and_implicit_references_in_read_only_database() -> Result<(), DbError> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("relations.db");
        Connection::open(&path)?.execute_batch(
            "CREATE TABLE parent(a INTEGER, b TEXT, PRIMARY KEY(a, b));
             CREATE TABLE child(x, y, FOREIGN KEY(x, y) REFERENCES parent(a, b)
                 ON DELETE CASCADE ON UPDATE RESTRICT);
             CREATE TABLE implicit_ref(x, y, FOREIGN KEY(x, y) REFERENCES parent);
             CREATE VIEW v AS SELECT x, y FROM child;",
        )?;
        let db = Database::demo()?;
        db.open_read_only(&path)?;
        let parent = db.structure("PARENT")?;
        assert_eq!(parent.name, "parent");
        assert_eq!(parent.columns[1].primary_key_position, 2);
        assert!(parent.columns.iter().all(|c| c.nullable));
        assert!(parent.indexes[0].unique && parent.indexes[0].sql.is_none());
        let fk = db.structure("child")?.foreign_keys;
        assert_eq!(fk.len(), 2);
        assert_eq!(fk[0].id, fk[1].id);
        assert_eq!(fk[1].position, 1);
        assert_eq!(fk[0].on_delete, "CASCADE");
        assert_eq!(fk[1].on_update, "RESTRICT");
        assert_eq!(fk[1].target_column.as_deref(), Some("b"));
        assert_eq!(
            db.structure("implicit_ref")?.foreign_keys[1].target_column,
            None
        );
        let view = db.structure("v")?;
        assert_eq!(view.kind, "view");
        assert_eq!(view.columns.len(), 2);
        assert!(view.indexes.is_empty() && view.foreign_keys.is_empty());
        assert!(!db.transaction_active()?);
        Ok(())
    }

    #[test]
    fn rollback_and_budget_errors_leave_the_session_usable() -> Result<(), DbError> {
        let db = Database::demo()?;
        db.begin_transaction()?;
        db.execute("CREATE TABLE pending(id INTEGER PRIMARY KEY DESC, name TEXT UNIQUE)")?;
        assert!(db.structure("pending")?.columns[0].nullable);
        {
            let session = db.try_connection()?;
            let conn = &session.connection;
            for budget in [
                Budget {
                    rows: 5,
                    bytes: MAX_RESULT_BYTES,
                },
                Budget {
                    rows: MAX_ROWS,
                    bytes: 10,
                },
            ] {
                assert!(matches!(
                    describe(conn, "pending", budget),
                    Err(DbError::ResultTooLarge)
                ));
            }
        }
        db.rollback_transaction()?;
        assert!(db.structure("pending").is_err());
        assert!(!db.structure("customers")?.columns.is_empty());
        Ok(())
    }
}
