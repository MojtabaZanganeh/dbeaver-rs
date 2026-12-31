// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Explicit request-local schema context; never mutate a reusable SQL session.
use super::{DbError, MAX_SQL_BYTES, ROW_LIMIT, failure};
use postgres::Transaction;
use workbench_types::SchemaList;

pub(super) fn validate_name(schema: Option<&str>) -> Result<(), DbError> {
    if schema.is_some_and(|name| {
        name.is_empty() || name.as_bytes().contains(&0) || name.len() > MAX_SQL_BYTES
    }) {
        return Err(failure(
            "Provide a PostgreSQL schema name without NUL characters (at most 1 MiB).",
        ));
    }
    Ok(())
}

pub(super) fn list(tx: &mut Transaction<'_>) -> Result<SchemaList, DbError> {
    let active = tx
        .query_one("SELECT pg_catalog.current_schema()::text", &[])?
        .try_get(0)?;
    // System schemas stay outside this user-object navigator. Fetch one extra
    // entry so a large catalog is explicitly marked rather than silently hidden.
    let rows = tx.query(
        r#"SELECT nspname::text FROM pg_catalog.pg_namespace
         WHERE nspname <> 'information_schema' AND nspname !~ '^pg_'
           AND pg_catalog.has_schema_privilege(oid, 'USAGE')
         ORDER BY nspname COLLATE "C" LIMIT $1"#,
        &[&((ROW_LIMIT + 1) as i64)],
    )?;
    let truncated = rows.len() > ROW_LIMIT;
    let names = rows
        .into_iter()
        .take(ROW_LIMIT)
        .map(|row| row.try_get(0))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SchemaList {
        names,
        active,
        truncated,
    })
}

pub(super) fn apply(tx: &mut Transaction<'_>, schema: Option<&str>) -> Result<(), DbError> {
    let Some(name) = schema else {
        return Ok(());
    };
    // set_config alone accepts nonexistent/inaccessible search-path entries.
    // Validate against the catalog, then verify the effective namespace. All
    // external text is bound, and quote_ident preserves quotes, commas and Unicode.
    let selected = tx.query_opt(
        "SELECT pg_catalog.set_config('search_path', pg_catalog.concat_ws(', ', pg_catalog.quote_ident(nspname), NULLIF(pg_catalog.current_setting('search_path'), '')), true)
           FROM pg_catalog.pg_namespace WHERE nspname=$1
            AND pg_catalog.has_schema_privilege(oid, 'USAGE')",
        &[&name],
    )?;
    let current: Option<String> = tx
        .query_one("SELECT pg_catalog.current_schema()::text", &[])?
        .try_get(0)?;
    if selected.is_none() || current.as_deref() != Some(name) {
        return Err(failure(
            "The PostgreSQL schema no longer exists or USAGE permission is missing. Refresh the schema list and select an accessible schema.",
        ));
    }
    Ok(())
}
