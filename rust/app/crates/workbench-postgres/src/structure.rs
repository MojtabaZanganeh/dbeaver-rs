// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Current-schema PostgreSQL structure. Every external identifier is a parameter;
//! catalog OIDs keep subsequent reads tied to that exact object.
use super::{
    DbError, FETCH_SIZE, MAX_BYTES, PostgresSession, ROW_LIMIT, SERVER_TIMEOUT, failure, spend,
};
use postgres::{Row, Transaction, types::ToSql};
use std::time::Instant;
use workbench_types::{ColumnDetail, ForeignKeyDetail, IndexDetail, IndexTerm, TableStructure};

struct Budget {
    rows: usize,
    bytes: usize,
    started: Instant,
}
impl Budget {
    fn query(
        &mut self,
        session: &PostgresSession,
        tx: &mut Transaction<'_>,
        sql: &str,
        params: &[&(dyn ToSql + Sync)],
    ) -> Result<Vec<Row>, DbError> {
        session.check_cancelled()?;
        self.set_timeout(tx)?;
        // Only internal integers are interpolated. A portal avoids buffering the
        // complete catalog result before checking its content budget. The driver
        // can still allocate a single large protocol row or one fetch batch.
        let bounded_sql = format!("{sql} LIMIT {}", self.rows + 1);
        let portal = tx.bind(bounded_sql.as_str(), params)?;
        let mut rows = Vec::new();
        loop {
            session.check_cancelled()?;
            self.set_timeout(tx)?;
            let count = FETCH_SIZE.min(self.rows + 1);
            let batch = tx.query_portal(&portal, count as i32)?;
            let finished = batch.len() < count;
            for row in batch {
                self.rows = self.rows.checked_sub(1).ok_or_else(|| {
                    failure("The PostgreSQL structure exceeds the 1,000 metadata row limit.")
                })?;
                spend(&mut self.bytes, 16)?;
                for (index, column) in row.columns().iter().enumerate() {
                    // Every textual catalog field selected below is explicitly text.
                    if *column.type_() == postgres::types::Type::TEXT {
                        let text: Option<&str> = row.try_get(index)?;
                        spend(&mut self.bytes, text.map_or(0, str::len))?;
                    }
                }
                rows.push(row);
            }
            session.check_cancelled()?;
            if finished {
                return Ok(rows);
            }
        }
    }
    fn set_timeout(&self, tx: &mut Transaction<'_>) -> Result<(), DbError> {
        let remaining = SERVER_TIMEOUT
            .saturating_sub(self.started.elapsed())
            .as_millis();
        if remaining == 0 {
            return Err(failure(
                "PostgreSQL metadata exceeded the 30 second time limit.",
            ));
        }
        // PostgreSQL restarts statement_timeout for each fetch; retain one deadline.
        tx.batch_execute(&format!("SET LOCAL statement_timeout = {remaining}"))?;
        Ok(())
    }
}

pub(super) fn read(
    session: &PostgresSession,
    tx: &mut Transaction<'_>,
    name: &str,
) -> Result<TableStructure, DbError> {
    // A fresh read-only transaction has performed only SET commands so far. All
    // metadata queries must see the same catalog snapshot, including during DDL.
    tx.batch_execute("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
    let mut budget = Budget {
        rows: ROW_LIMIT,
        bytes: MAX_BYTES,
        started: Instant::now(),
    };
    let object = budget.query(
        session,
        tx,
        r#"
        SELECT c.oid, c.relname::text, c.relkind::text,
               pg_catalog.current_setting('server_version_num')::int4
          FROM pg_catalog.pg_class c
          JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace
         WHERE n.nspname=pg_catalog.current_schema() AND c.relname=$1
           AND c.relkind IN ('r','p','v','m','f')
           AND (pg_catalog.has_table_privilege(c.oid,'SELECT')
                OR pg_catalog.has_any_column_privilege(c.oid,'SELECT'))
    "#,
        &[&name],
    )?;
    let object = object.first().ok_or_else(|| {
        failure("The PostgreSQL object does not exist in the current schema or is not readable.")
    })?;
    if object.try_get::<_, i32>(3)? < 150_000 {
        return Err(failure(
            "Detailed PostgreSQL structure browsing requires PostgreSQL 15 or later.",
        ));
    }
    let oid: u32 = object.try_get(0)?;
    let kind = match object.try_get::<_, &str>(2)? {
        "v" | "m" => "view",
        _ => "table",
    };
    let columns = columns(session, tx, oid, &mut budget)?;
    let indexes = indexes(session, tx, oid, &mut budget)?;
    let foreign_keys = foreign_keys(session, tx, oid, &mut budget)?;
    Ok(TableStructure {
        name: object.try_get(1)?,
        kind: kind.into(),
        // PostgreSQL does not expose an original CREATE TABLE statement. A partial
        // reconstruction would silently omit constraints, privileges or options.
        sql: None,
        columns,
        indexes,
        foreign_keys,
    })
}

fn columns(
    session: &PostgresSession,
    tx: &mut Transaction<'_>,
    oid: u32,
    budget: &mut Budget,
) -> Result<Vec<ColumnDetail>, DbError> {
    let rows = budget.query(session, tx, r#"
        SELECT a.attname::text, pg_catalog.format_type(a.atttypid,a.atttypmod),
               NOT a.attnotnull AND NOT EXISTS (
                   WITH RECURSIVE domain_chain AS (
                       SELECT t.oid,t.typbasetype,t.typnotnull FROM pg_catalog.pg_type t WHERE t.oid=a.atttypid
                       UNION ALL
                       SELECT t.oid,t.typbasetype,t.typnotnull FROM pg_catalog.pg_type t
                         JOIN domain_chain d ON t.oid=d.typbasetype
                   ) SELECT 1 FROM domain_chain WHERE typnotnull
               ),
               COALESCE((SELECT key.position::int4 FROM pg_catalog.pg_constraint k
                    CROSS JOIN LATERAL pg_catalog.unnest(k.conkey) WITH ORDINALITY AS key(number,position)
                    WHERE k.conrelid=a.attrelid AND k.contype='p' AND key.number=a.attnum),0)::int4,
               pg_catalog.pg_get_expr(d.adbin,d.adrelid), a.attgenerated::text
          FROM pg_catalog.pg_attribute a
          LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum
         WHERE a.attrelid=$1 AND a.attnum>0 AND NOT a.attisdropped ORDER BY a.attnum
    "#, &[&oid])?;
    rows.into_iter()
        .map(|row| {
            let hidden = match row.try_get::<_, &str>(5)? {
                "" => 0,
                "v" => 2,
                "s" => 3,
                _ => return Err(failure("Unsupported PostgreSQL generated column metadata.")),
            };
            Ok(ColumnDetail {
                name: row.try_get(0)?,
                data_type: row.try_get(1)?,
                nullable: row.try_get(2)?,
                primary_key_position: u32::try_from(row.try_get::<_, i32>(3)?)
                    .map_err(|_| failure("Invalid PostgreSQL primary key position."))?,
                default_sql: row.try_get(4)?,
                hidden,
            })
        })
        .collect()
}

fn indexes(
    session: &PostgresSession,
    tx: &mut Transaction<'_>,
    oid: u32,
    budget: &mut Budget,
) -> Result<Vec<IndexDetail>, DbError> {
    let rows = budget.query(
        session,
        tx,
        r#"
        SELECT i.indexrelid, c.relname::text, i.indisunique,
               (CASE WHEN i.indisprimary THEN 'pk' WHEN EXISTS (
                    SELECT 1 FROM pg_catalog.pg_constraint k WHERE k.conrelid=i.indrelid
                    AND k.conindid=i.indexrelid AND k.contype='u') THEN 'u' ELSE 'c' END)::text,
               i.indpred IS NOT NULL, pg_catalog.pg_get_indexdef(i.indexrelid)
          FROM pg_catalog.pg_index i JOIN pg_catalog.pg_class c ON c.oid=i.indexrelid
         WHERE i.indrelid=$1 ORDER BY c.relname,i.indexrelid
    "#,
        &[&oid],
    )?;
    let mut indexes = Vec::with_capacity(rows.len());
    for row in rows {
        let index_oid: u32 = row.try_get(0)?;
        let terms = budget.query(session, tx, r#"
            SELECT a.attname::text,
                   CASE WHEN pg_catalog.pg_index_column_has_property(i.indexrelid,k.position+1,'orderable')
                       THEN pg_catalog.pg_index_column_has_property(i.indexrelid,k.position+1,'desc') ELSE NULL END,
                   CASE WHEN co.oid IS NULL THEN NULL ELSE
                       pg_catalog.quote_ident(ns.nspname)||'.'||pg_catalog.quote_ident(co.collname) END::text
              FROM pg_catalog.pg_index i
              CROSS JOIN LATERAL pg_catalog.generate_series(0,i.indnkeyatts-1) AS k(position)
              LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=i.indkey[k.position]
              LEFT JOIN pg_catalog.pg_collation co ON co.oid=i.indcollation[k.position]
              LEFT JOIN pg_catalog.pg_namespace ns ON ns.oid=co.collnamespace
             WHERE i.indexrelid=$1 ORDER BY k.position
        "#, &[&index_oid])?.into_iter().map(|term| {
            Ok(IndexTerm { column: term.try_get(0)?, descending: term.try_get(1)?, collation: term.try_get(2)? })
        }).collect::<Result<Vec<_>,DbError>>()?;
        indexes.push(IndexDetail {
            name: row.try_get(1)?,
            unique: row.try_get(2)?,
            origin: row.try_get(3)?,
            partial: row.try_get(4)?,
            sql: row.try_get(5)?,
            terms,
        });
    }
    Ok(indexes)
}

fn foreign_keys(
    session: &PostgresSession,
    tx: &mut Transaction<'_>,
    oid: u32,
    budget: &mut Budget,
) -> Result<Vec<ForeignKeyDetail>, DbError> {
    let rows = budget.query(session, tx, r#"
        SELECT k.oid,(p.position-1)::int4,a.attname::text,
               (pg_catalog.quote_ident(n.nspname)||'.'||pg_catalog.quote_ident(c.relname))::text,
               b.attname::text,k.confupdtype::text,k.confdeltype::text,
               k.confdelsetcols IS NULL OR a.attnum=ANY(k.confdelsetcols),
               pg_catalog.pg_get_constraintdef(k.oid,true)
          FROM pg_catalog.pg_constraint k
          CROSS JOIN LATERAL pg_catalog.generate_subscripts(k.conkey,1) AS p(position)
          JOIN pg_catalog.pg_attribute a ON a.attrelid=k.conrelid AND a.attnum=k.conkey[p.position]
          JOIN pg_catalog.pg_class c ON c.oid=k.confrelid
          JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace
          JOIN pg_catalog.pg_attribute b ON b.attrelid=k.confrelid AND b.attnum=k.confkey[p.position]
         WHERE k.conrelid=$1 AND k.contype='f' ORDER BY k.oid,p.position
    "#, &[&oid])?;
    rows.into_iter()
        .map(|row| {
            Ok(ForeignKeyDetail {
                id: row.try_get(0)?,
                position: u32::try_from(row.try_get::<_, i32>(1)?)
                    .map_err(|_| failure("Invalid PostgreSQL foreign key position."))?,
                column: row.try_get(2)?,
                target_table: row.try_get(3)?,
                target_column: row.try_get(4)?,
                on_update: action(row.try_get(5)?)?.into(),
                on_delete: action(row.try_get(6)?)?.into(),
                delete_applies: row.try_get(7)?,
                definition_sql: row.try_get(8)?,
            })
        })
        .collect()
}

fn action(code: &str) -> Result<&'static str, DbError> {
    match code {
        "a" => Ok("NO ACTION"),
        "r" => Ok("RESTRICT"),
        "c" => Ok("CASCADE"),
        "n" => Ok("SET NULL"),
        "d" => Ok("SET DEFAULT"),
        _ => Err(failure("Unsupported PostgreSQL foreign key action.")),
    }
}
