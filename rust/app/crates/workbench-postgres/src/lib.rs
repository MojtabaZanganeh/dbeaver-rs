// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! PostgreSQL read-only explorer using the native PostgreSQL protocol.
#![forbid(unsafe_code)]
mod schemas;
mod structure;

use native_tls::TlsConnector;
use postgres::{
    CancelToken, Client, Config, IsolationLevel, NoTls, SimpleQueryMessage, Transaction,
    config::SslMode, types::Type,
};
use postgres_native_tls::MakeTlsConnector;
use std::{
    fmt,
    net::IpAddr,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};
use workbench_types::{CellValue, ColumnInfo, QueryResult, SchemaList, TableInfo, TableStructure};

const ROW_LIMIT: usize = 1_000;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_SQL_BYTES: usize = 1024 * 1024;
const MAX_COLUMNS: usize = 16_384;
const SERVER_TIMEOUT: Duration = Duration::from_secs(30);
const FETCH_SIZE: usize = 16;

/// Only retain connection settings in process memory. Never derive Debug or Serialize here.
pub struct ConnectOptions {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password: String,
    pub allow_plain_loopback: bool,
}

#[derive(Debug)]
pub struct DbError(String);
impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for DbError {}
impl From<postgres::Error> for DbError {
    fn from(error: postgres::Error) -> Self {
        if let Some(db) = error.as_db_error() {
            if db.code().code() == "57014" {
                return failure("The query was cancelled or timed out.");
            }
            return Self(format!("PostgreSQL {}: {}", db.code().code(), db.message()));
        }
        failure("PostgreSQL communication failed. Check the connection and retry.")
    }
}
fn failure(message: &str) -> DbError {
    DbError(message.into())
}

struct Running {
    cancelled: bool,
    token: Option<CancelToken>,
}

/// Operations are serialized, each on a fresh connection. No SQL session state,
/// advisory locks or changes to server settings survive between requests.
pub struct PostgresSession {
    config: Config,
    tls: Option<MakeTlsConnector>,
    running: Mutex<Option<Running>>,
}

impl PostgresSession {
    pub fn connect(options: ConnectOptions) -> Result<Self, DbError> {
        let (config, tls) = configure(options)?;
        let session = Self {
            config,
            tls,
            running: Mutex::new(None),
        };
        session.run(|tx| {
            tx.query_one("SELECT 1", &[])?;
            Ok(())
        })?;
        Ok(session)
    }
    pub fn schemas(&self) -> Result<SchemaList, DbError> {
        self.run(schemas::list)
    }
    pub fn inspect(&self) -> Result<Vec<TableInfo>, DbError> {
        self.inspect_in(None)
    }
    pub fn inspect_in(&self, schema: Option<&str>) -> Result<Vec<TableInfo>, DbError> {
        self.run_in(schema, false, inspect_schema)
    }
    pub fn structure(&self, name: &str) -> Result<TableStructure, DbError> {
        self.structure_in(name, None)
    }
    pub fn structure_in(
        &self,
        name: &str,
        schema: Option<&str>,
    ) -> Result<TableStructure, DbError> {
        if name.is_empty() || name.contains('\0') || name.len() > MAX_SQL_BYTES {
            return Err(failure(
                "Provide a PostgreSQL object name without NUL characters.",
            ));
        }
        self.run_in(schema, true, |tx| structure::read(self, tx, name))
    }
    pub fn execute(&self, sql: &str) -> Result<QueryResult, DbError> {
        self.execute_in(sql, None)
    }
    pub fn execute_in(&self, sql: &str, schema: Option<&str>) -> Result<QueryResult, DbError> {
        if sql.trim().is_empty() || sql.contains('\0') {
            return Err(failure(
                "Enter one PostgreSQL query without NUL characters.",
            ));
        }
        if sql.len() > MAX_SQL_BYTES {
            return Err(failure("SQL exceeds the 1 MiB limit."));
        }
        let started = Instant::now();
        self.run_in(schema, false, |tx| self.read_query(tx, sql, started))
    }
    pub fn cancel_query(&self) -> Result<(), DbError> {
        let token = {
            let mut active = self.lock()?;
            let Some(running) = active.as_mut() else {
                return Ok(());
            };
            running.cancelled = true;
            running.token.clone()
        };
        if let Some(token) = token {
            match &self.tls {
                Some(tls) => token.cancel_query(tls.clone())?,
                None => token.cancel_query(NoTls)?,
            }
        }
        Ok(())
    }
    fn lock(&self) -> Result<MutexGuard<'_, Option<Running>>, DbError> {
        self.running
            .lock()
            .map_err(|_| failure("PostgreSQL session state is unavailable."))
    }
    fn check_cancelled(&self) -> Result<(), DbError> {
        if self.lock()?.as_ref().is_some_and(|run| run.cancelled) {
            return Err(failure("The query was cancelled."));
        }
        Ok(())
    }
    fn run<T>(
        &self,
        job: impl FnOnce(&mut Transaction<'_>) -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        self.run_in(None, false, job)
    }
    fn run_in<T>(
        &self,
        schema: Option<&str>,
        snapshot: bool,
        job: impl FnOnce(&mut Transaction<'_>) -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        schemas::validate_name(schema)?;
        {
            let mut active = self.lock()?;
            if active.is_some() {
                return Err(failure("A PostgreSQL operation is already running."));
            }
            *active = Some(Running {
                cancelled: false,
                token: None,
            });
        }
        let result = self.with_connection(schema, snapshot, job);
        // End the operation and observe the final cancellation flag under one lock.
        if self.lock()?.take().is_some_and(|run| run.cancelled) {
            return Err(failure("The query was cancelled."));
        }
        result
    }
    fn with_connection<T>(
        &self,
        schema: Option<&str>,
        snapshot: bool,
        job: impl FnOnce(&mut Transaction<'_>) -> Result<T, DbError>,
    ) -> Result<T, DbError> {
        let mut client = self.open()?;
        if let Some(run) = self.lock()?.as_mut() {
            run.token = Some(client.cancel_token());
        }
        self.check_cancelled()?;
        let isolation = if snapshot {
            IsolationLevel::RepeatableRead
        } else {
            IsolationLevel::ReadCommitted
        };
        let mut tx = client
            .build_transaction()
            .read_only(true)
            .isolation_level(isolation)
            .start()?;
        tx.batch_execute(
            "SET LOCAL statement_timeout = '30s'; SET LOCAL lock_timeout = '5s';
            SET LOCAL idle_in_transaction_session_timeout = '45s'; SET LOCAL bytea_output = 'hex';
            SET LOCAL extra_float_digits = 3; SET LOCAL DateStyle = 'ISO, YMD';",
        )?;
        self.check_cancelled()?;
        schemas::apply(&mut tx, schema)?;
        self.check_cancelled()?;
        let result = job(&mut tx);
        // Never reuse this connection even if the statement aborts the transaction.
        let rollback = tx.rollback();
        let output = result?;
        rollback?;
        Ok(output)
    }
    fn open(&self) -> Result<Client, DbError> {
        let connection = match &self.tls {
            Some(tls) => self.config.connect(tls.clone()),
            None => self.config.connect(NoTls),
        };
        connection.map_err(|e| {
            let reason = match e.code().map(|c| c.code()) {
                Some("28P01" | "28000") => "PostgreSQL authentication failed. Check the username and password.",
                Some("3D000") => "The selected PostgreSQL database does not exist.",
                _ if self.tls.is_some() => "Cannot connect to PostgreSQL. Verify the host, port and trusted TLS certificate.",
                _ => "Cannot connect to the local PostgreSQL server. Verify the host and port.",
            };
            failure(reason)
        })
    }
    fn read_query(
        &self,
        tx: &mut Transaction<'_>,
        sql: &str,
        started: Instant,
    ) -> Result<QueryResult, DbError> {
        // Both SQL strings go through PostgreSQL's extended protocol Parse. The server
        // rejects statement lists. DECLARE restricts execution to cursor-compatible
        // queries, so transaction-control and utility statements cannot run here.
        let query = tx.prepare(sql)?;
        if !query.params().is_empty() || query.columns().is_empty() {
            return Err(failure(
                "Run one read-only PostgreSQL query without unbound parameters.",
            ));
        }
        self.check_cancelled()?;
        let cursor = tx.prepare(&format!(
            "DECLARE workbench_rows NO SCROLL CURSOR FOR {sql}"
        ))?;
        self.check_cancelled()?;
        tx.execute(&cursor, &[])?;
        let columns = query.columns();
        let mut budget = MAX_BYTES;
        for col in columns {
            spend(&mut budget, col.name().len())?;
        }
        let mut output = QueryResult {
            columns: columns.iter().map(|c| c.name().to_owned()).collect(),
            rows: Vec::new(),
            rows_affected: 0,
            elapsed_ms: 0,
            truncated: false,
        };
        'fetch: loop {
            self.check_cancelled()?;
            let remaining_ms = SERVER_TIMEOUT.saturating_sub(started.elapsed()).as_millis();
            if remaining_ms == 0 {
                return Err(failure(
                    "PostgreSQL query exceeded the 30 second time limit.",
                ));
            }
            // PostgreSQL restarts statement_timeout for each FETCH. Carry the
            // remaining deadline forward, and read at most one extra row to detect
            // truncation: further rows can be expensive or even raise errors.
            let count = FETCH_SIZE.min(ROW_LIMIT + 1 - output.rows.len());
            let fetch = format!(
                "SET LOCAL statement_timeout = {remaining_ms}; FETCH FORWARD {count} FROM workbench_rows"
            );
            let mut fetched = 0;
            // Only internal integers reach the simple protocol. Text mode keeps
            // arbitrarily large NUMERIC values exact without binary float conversion.
            for message in tx.simple_query(&fetch)? {
                if let SimpleQueryMessage::Row(row) = message {
                    if output.rows.len() == ROW_LIMIT {
                        output.truncated = true;
                        break 'fetch;
                    }
                    if row.len() != columns.len() {
                        return Err(failure(
                            "PostgreSQL result metadata changed during execution.",
                        ));
                    }
                    let mut cells = Vec::with_capacity(columns.len());
                    for (index, col) in columns.iter().enumerate() {
                        let value = row.try_get(index)?;
                        spend(&mut budget, value.map_or(1, str::len).saturating_add(16))?;
                        cells.push(convert(col.type_(), value)?);
                    }
                    fetched += 1;
                    output.rows.push(cells);
                }
            }
            if fetched < count {
                break;
            }
        }
        output.elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        Ok(output)
    }
}

fn configure(options: ConnectOptions) -> Result<(Config, Option<MakeTlsConnector>), DbError> {
    let host = options.host.trim();
    if host.is_empty()
        || host.contains(['/', '\\', '\0'])
        || options.port == 0
        || options.database.trim().is_empty()
        || options.user.trim().is_empty()
        || options.database.contains('\0')
        || options.user.contains('\0')
        || options.password.contains('\0')
    {
        return Err(failure(
            "Provide a PostgreSQL host, port, database and user.",
        ));
    }
    let mut config = Config::new();
    config
        .host(host)
        .port(options.port)
        .dbname(&options.database)
        .user(&options.user)
        .password(options.password)
        .application_name("DBeaver RS")
        .connect_timeout(Duration::from_secs(8))
        .notice_callback(|_| {});
    let tls = if options.allow_plain_loopback {
        let addr = host.parse::<IpAddr>().ok().filter(IpAddr::is_loopback)
            .ok_or_else(|| failure("Plain connections require a numeric loopback address such as 127.0.0.1 or ::1."))?;
        config.hostaddr(addr).ssl_mode(SslMode::Disable);
        None
    } else {
        config.ssl_mode(SslMode::Require);
        let tls = TlsConnector::new()
            .map_err(|_| failure("Cannot initialize the operating system TLS trust store."))?;
        Some(MakeTlsConnector::new(tls))
    };
    Ok((config, tls))
}

fn spend(budget: &mut usize, size: usize) -> Result<(), DbError> {
    *budget = budget.checked_sub(size).ok_or_else(|| {
        failure("The PostgreSQL result exceeds 8 MiB. Select fewer or smaller values.")
    })?;
    Ok(())
}

fn convert(ty: &Type, value: Option<&str>) -> Result<CellValue, DbError> {
    let Some(text) = value else {
        return Ok(CellValue::Null);
    };
    Ok(match *ty {
        Type::INT2 | Type::INT4 | Type::INT8 | Type::OID => CellValue::Integer(text.into()),
        Type::FLOAT4 | Type::FLOAT8 | Type::NUMERIC => CellValue::Real(text.into()),
        Type::BYTEA => {
            let bytes = text
                .strip_prefix("\\x")
                .ok_or_else(|| failure("PostgreSQL did not return a hexadecimal bytea value."))?;
            if !bytes.len().is_multiple_of(2) || !bytes.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(failure(
                    "PostgreSQL returned an invalid hexadecimal bytea value.",
                ));
            }
            CellValue::Blob(bytes.to_ascii_uppercase())
        }
        _ => CellValue::Text(text.into()),
    })
}

fn inspect_schema(tx: &mut Transaction<'_>) -> Result<Vec<TableInfo>, DbError> {
    const SQL: &str = r#"
        SELECT c.relname::text, c.relkind::text, a.attname::text,
               pg_catalog.format_type(a.atttypid, a.atttypmod), NOT a.attnotnull,
               EXISTS (SELECT 1 FROM pg_catalog.pg_constraint k WHERE k.conrelid=c.oid
                       AND k.contype='p' AND a.attnum=ANY(k.conkey))
          FROM pg_catalog.pg_class c
          JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace
          LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid=c.oid AND a.attnum>0 AND NOT a.attisdropped
         WHERE n.nspname=pg_catalog.current_schema() AND c.relkind IN ('r','p','v','m','f')
           AND (pg_catalog.has_table_privilege(c.oid,'SELECT') OR pg_catalog.has_any_column_privilege(c.oid,'SELECT'))
         ORDER BY c.relname, a.attnum LIMIT $1
    "#;
    let rows = tx.query(SQL, &[&((MAX_COLUMNS + 1) as i64)])?;
    if rows.len() > MAX_COLUMNS {
        return Err(failure(
            "This schema exceeds the navigator's 16,384 column limit.",
        ));
    }
    let mut tables: Vec<TableInfo> = Vec::new();
    for row in rows {
        let name: String = row.try_get(0)?;
        if tables.last().is_none_or(|t| t.name != name) {
            let kind = match row.try_get::<_, &str>(1)? {
                "v" | "m" => "view",
                _ => "table",
            };
            tables.push(TableInfo {
                name,
                kind: kind.into(),
                columns: Vec::new(),
            });
        }
        if let Some(column) = row.try_get::<_, Option<String>>(2)? {
            let table = tables
                .last_mut()
                .ok_or_else(|| failure("Missing PostgreSQL table metadata."))?;
            table.columns.push(ColumnInfo {
                name: column,
                data_type: row.try_get(3)?,
                nullable: row.try_get(4)?,
                primary_key: row.try_get(5)?,
            });
        }
    }
    Ok(tables)
}

#[cfg(test)]
mod tests;
