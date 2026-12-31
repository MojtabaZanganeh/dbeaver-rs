// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Headless SQLite workspace with a disposable demo and explicit file transactions.
mod structure;
use rusqlite::{Batch, Connection, InterruptHandle, types::ValueRef};
use rusqlite::{
    OpenFlags,
    fallible_iterator::FallibleIterator,
    hooks::{AuthAction, AuthContext, Authorization},
    limits::Limit,
};
use std::{
    fmt,
    sync::{
        Arc, Mutex, MutexGuard, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};
pub use workbench_types::{CellValue, ColumnInfo, QueryResult, TableInfo, TableStructure};

const MAX_ROWS: usize = 1_000;
const MAX_SQL_BYTES: usize = 1_048_576;
const MAX_RESULT_BYTES: usize = 8_388_608;
const QUERY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum DbError {
    Sqlite(rusqlite::Error),
    Busy,
    Poisoned,
    EmptySql,
    MultipleStatements,
    SqlTooLarge,
    ResultTooLarge,
    InvalidUtf8,
    File(io::Error),
    TransactionActive,
    NoTransaction,
    ReadOnly,
    InvalidDatabase,
}
impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::TransactionActive => f.write_str("Commit or roll back the active transaction first."),
            Self::NoTransaction => f.write_str("There is no active transaction."),
            Self::ReadOnly => f.write_str("The selected database is read-only."),
            Self::InvalidDatabase => f.write_str("Select an existing SQLite database file."),
            Self::Busy => f.write_str("A database operation is already running."),
            Self::Poisoned => f.write_str("Database state is unavailable after an internal failure."),
            Self::EmptySql => f.write_str("Enter a SQL statement."),
            Self::MultipleStatements => f.write_str("Execute one SQL statement at a time in this preview."),
            Self::SqlTooLarge => f.write_str("SQL exceeds the 1 MiB preview limit."),
            Self::ResultTooLarge => f.write_str("Result exceeds the preview limit (8 MiB or 1,000 metadata entries)."),
            Self::InvalidUtf8 => f.write_str("SQLite returned text that is not valid UTF-8; use a BLOB cast to inspect its bytes."),
        }
    }
}
impl std::error::Error for DbError {}
impl From<rusqlite::Error> for DbError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

impl From<io::Error> for DbError {
    fn from(e: io::Error) -> Self {
        Self::File(e)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Access {
    Demo,
    ReadOnly,
    Manual,
}

struct Session {
    connection: Connection,
    access: Access,
    transaction_control: Arc<AtomicBool>,
}

impl Session {
    fn new(connection: Connection, access: Access) -> Result<Self, DbError> {
        let transaction_control = Arc::new(AtomicBool::new(false));
        restrict_session(&connection, access, Arc::clone(&transaction_control))?;
        Ok(Self {
            connection,
            access,
            transaction_control,
        })
    }

    /// Only these fixed statements may cross the transaction authorizer boundary.
    /// The session mutex is held throughout, so a user statement cannot overlap.
    fn control(&self, sql: &'static str) -> Result<(), DbError> {
        self.transaction_control.store(true, Ordering::SeqCst);
        let result = self.connection.execute_batch(sql);
        self.transaction_control.store(false, Ordering::SeqCst);
        result.map_err(DbError::from)
    }
}

pub struct Database {
    connection: Mutex<Session>,
    interrupt: Mutex<InterruptHandle>,
    cancelled: Arc<AtomicBool>,
}
impl Database {
    /// Disposable preview; never touches an existing user database.
    pub fn demo() -> Result<Self, DbError> {
        let connection = demo_connection()?;
        let interrupt = connection.connection.get_interrupt_handle();
        Ok(Self {
            connection: Mutex::new(connection),
            interrupt: Mutex::new(interrupt),
            cancelled: Arc::new(AtomicBool::new(false)),
        })
    }
    pub fn execute(&self, sql: &str) -> Result<QueryResult, DbError> {
        self.execute_with_timeout(sql, QUERY_TIMEOUT)
    }
    fn execute_with_timeout(&self, sql: &str, timeout: Duration) -> Result<QueryResult, DbError> {
        if sql.len() > MAX_SQL_BYTES {
            return Err(DbError::SqlTooLarge);
        }
        let session = self.try_connection()?;
        let connection = &session.connection;
        let started = Instant::now();
        self.cancelled.store(false, Ordering::SeqCst);
        let cancelled = Arc::clone(&self.cancelled);
        connection.progress_handler(
            1_000,
            Some(move || cancelled.load(Ordering::SeqCst) || started.elapsed() >= timeout),
        );
        // Remove the deadline callback on success, error and interruption.
        let result = execute_one(&session, sql, started);
        connection.progress_handler(0, None::<fn() -> bool>);
        result
    }
    pub fn cancel_query(&self) -> Result<(), DbError> {
        self.cancelled.store(true, Ordering::SeqCst);
        self.interrupt
            .lock()
            .map_err(|_| DbError::Poisoned)?
            .interrupt();
        Ok(())
    }
    pub fn inspect(&self) -> Result<Vec<TableInfo>, DbError> {
        let session = self.try_connection()?;
        let connection = &session.connection;
        let mut statement = connection.prepare("SELECT name, type FROM sqlite_schema WHERE type IN ('table', 'view') AND substr(name, 1, 7) COLLATE NOCASE <> 'sqlite_' ORDER BY name")?;
        let objects = statement
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut tables = Vec::new();
        for (name, kind) in objects {
            // Bind the pragma identifier as a value; do not concatenate SQL.
            let mut columns = connection.prepare(
                "SELECT name, type, \"notnull\", pk, pk = 1 AND upper(type) = 'INTEGER' AND NOT EXISTS (SELECT 1 FROM pragma_index_list(?1) WHERE origin = 'pk') FROM pragma_table_info(?1) ORDER BY cid",
            )?;
            let columns = columns
                .query_map([&name], |r| {
                    let primary_key = r.get::<_, i64>(3)? != 0;
                    Ok(ColumnInfo {
                        name: r.get(0)?,
                        data_type: r.get(1)?,
                        nullable: r.get::<_, i64>(2)? == 0 && !r.get::<_, bool>(4)?,
                        primary_key,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            tables.push(TableInfo {
                name,
                kind,
                columns,
            });
        }
        Ok(tables)
    }
    pub fn transaction_active(&self) -> Result<bool, DbError> {
        Ok(!self.try_connection()?.connection.is_autocommit())
    }
    pub fn begin_transaction(&self) -> Result<(), DbError> {
        let session = self.try_connection()?;
        if session.access == Access::ReadOnly {
            return Err(DbError::ReadOnly);
        }
        if !session.connection.is_autocommit() {
            return Err(DbError::TransactionActive);
        }
        session.control("BEGIN DEFERRED")
    }
    pub fn commit_transaction(&self) -> Result<(), DbError> {
        let session = self.try_connection()?;
        if session.connection.is_autocommit() {
            return Err(DbError::NoTransaction);
        }
        session.control("COMMIT")
    }
    pub fn rollback_transaction(&self) -> Result<(), DbError> {
        let session = self.try_connection()?;
        if session.connection.is_autocommit() {
            return Err(DbError::NoTransaction);
        }
        session.control("ROLLBACK")
    }
    pub fn reset_demo(&self) -> Result<(), DbError> {
        self.replace(demo_connection)
    }
    pub fn open_read_only(&self, path: &Path) -> Result<(), DbError> {
        self.replace(|| file_session(path, Access::ReadOnly))
    }
    /// Open an existing SQLite database. Empty and non-SQLite files are never initialized here.
    pub fn open_writable(&self, path: &Path) -> Result<(), DbError> {
        self.replace(|| {
            if !path.is_file() {
                return Err(DbError::InvalidDatabase);
            }
            let mut file = File::open(path)?;
            let mut header = [0; 16];
            if !file.metadata()?.is_file()
                || file.read_exact(&mut header).is_err()
                || &header != b"SQLite format 3\0"
            {
                return Err(DbError::InvalidDatabase);
            }
            file_session(path, Access::Manual)
        })
    }
    /// Exclusive creation fails even if a pre-existing destination has zero bytes.
    pub fn create_new(&self, path: &Path) -> Result<(), DbError> {
        self.replace(|| {
            if path == Path::new(":memory:") {
                return Err(DbError::InvalidDatabase);
            }
            let _new_file = File::create_new(path)?;
            let next = open_file(path, Access::Manual)?;
            // Materialize the SQLite header before exposing an empty database to the user.
            next.execute_batch("PRAGMA user_version = 0")?;
            Session::new(next, Access::Manual)
        })
    }
    // Hold the existing session across validation and replacement. In particular, never
    // reserve a new filename if a pending transaction would prevent switching to it.
    fn replace(&self, open: impl FnOnce() -> Result<Session, DbError>) -> Result<(), DbError> {
        let mut session = self.try_connection()?;
        if !session.connection.is_autocommit() {
            return Err(DbError::TransactionActive);
        }
        let replacement = open()?;
        let mut interrupt = self.interrupt.lock().map_err(|_| DbError::Poisoned)?;
        *interrupt = replacement.connection.get_interrupt_handle();
        *session = replacement;
        Ok(())
    }
    fn try_connection(&self) -> Result<MutexGuard<'_, Session>, DbError> {
        match self.connection.try_lock() {
            Ok(c) => Ok(c),
            Err(TryLockError::WouldBlock) => Err(DbError::Busy),
            Err(TryLockError::Poisoned(_)) => Err(DbError::Poisoned),
        }
    }
}
fn execute_one(session: &Session, sql: &str, started: Instant) -> Result<QueryResult, DbError> {
    let connection = &session.connection;
    let mut batch = Batch::new(connection, sql);
    let mut statement = batch.next()?.ok_or(DbError::EmptySql)?;
    // Validate the tail before executing: a second statement must never be silently discarded.
    if batch.next()?.is_some() {
        return Err(DbError::MultipleStatements);
    }
    let columns = statement
        .column_names()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut result = QueryResult {
        columns,
        rows: Vec::new(),
        rows_affected: 0,
        elapsed_ms: 0,
        truncated: false,
    };
    let changes_before = connection.total_changes();
    // sqlite3_stmt_readonly classifies DDL and writes even through comments or WITH.
    // Explicit transaction SQL on manual sessions is rejected by the authorizer.
    let write = !statement.readonly();
    let manual_write = session.access == Access::Manual && write;
    let started_here = manual_write && connection.is_autocommit();
    if started_here {
        session.control("BEGIN DEFERRED")?;
    }
    // SQLite applies RETURNING writes before emitting the first row. The savepoint
    // also protects earlier manual edits when a subsequent statement fails partway.
    let savepoint = write && (manual_write || !result.columns.is_empty());
    if savepoint && let Err(error) = session.control("SAVEPOINT workbench_result") {
        if started_here && !connection.is_autocommit() {
            session.control("ROLLBACK")?;
        }
        return Err(error);
    }
    let operation = if result.columns.is_empty() {
        statement.execute([]).map(|_| ()).map_err(DbError::from)
    } else {
        collect_rows(&mut statement, &mut result)
    };
    drop(statement);
    if savepoint {
        connection.progress_handler(0, None::<fn() -> bool>);
        let finish = operation.and_then(|()| session.control("RELEASE workbench_result"));
        if finish.is_err() && !connection.is_autocommit() {
            if started_here {
                session.control("ROLLBACK")?;
            } else {
                session.control("ROLLBACK TO workbench_result; RELEASE workbench_result")?;
            }
        }
        finish?;
    } else {
        operation?;
    }
    result.rows_affected = connection.total_changes().saturating_sub(changes_before);
    result.elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(result)
}
fn collect_rows(
    statement: &mut rusqlite::Statement<'_>,
    result: &mut QueryResult,
) -> Result<(), DbError> {
    let readonly = statement.readonly();
    let mut rows = statement.query([])?;
    let mut bytes = 0_usize;
    while let Some(row) = rows.next()? {
        if result.rows.len() >= MAX_ROWS {
            result.truncated = true;
            if readonly {
                break;
            }
            // Finish RETURNING writes even after the visible grid reaches its cap.
            continue;
        }
        let mut cells = Vec::with_capacity(result.columns.len());
        for index in 0..result.columns.len() {
            let (cell, size) = cell_value(row.get_ref(index)?)?;
            bytes = bytes.saturating_add(size);
            if bytes > MAX_RESULT_BYTES {
                return Err(DbError::ResultTooLarge);
            }
            cells.push(cell);
        }
        result.rows.push(cells);
    }
    Ok(())
}
fn cell_value(value: ValueRef<'_>) -> Result<(CellValue, usize), DbError> {
    let cell = match value {
        ValueRef::Null => return Ok((CellValue::Null, 0)),
        ValueRef::Integer(n) => CellValue::Integer(n.to_string()),
        ValueRef::Real(n) => CellValue::Real(n.to_string()),
        ValueRef::Text(bytes) => CellValue::Text(
            std::str::from_utf8(bytes)
                .map_err(|_| DbError::InvalidUtf8)?
                .to_owned(),
        ),
        ValueRef::Blob(bytes) => {
            if bytes.len() > MAX_RESULT_BYTES / 2 {
                return Err(DbError::ResultTooLarge);
            }
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            let mut text = String::with_capacity(bytes.len() * 2);
            for byte in bytes {
                text.push(HEX[(byte >> 4) as usize] as char);
                text.push(HEX[(byte & 15) as usize] as char);
            }
            CellValue::Blob(text)
        }
    };
    let size = match &cell {
        CellValue::Null => 0,
        CellValue::Integer(s) | CellValue::Real(s) | CellValue::Text(s) | CellValue::Blob(s) => {
            s.len()
        }
    };
    Ok((cell, size))
}
fn restrict_session(
    connection: &Connection,
    access: Access,
    control: Arc<AtomicBool>,
) -> Result<(), DbError> {
    connection.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    connection.set_limit(Limit::SQLITE_LIMIT_LENGTH, 16 * 1024 * 1024)?;
    connection.authorizer(Some(move |ctx: AuthContext<'_>| match ctx.action {
        AuthAction::Attach { .. } | AuthAction::Detach { .. } => Authorization::Deny,
        AuthAction::Transaction { .. } | AuthAction::Savepoint { .. }
            if access != Access::Demo && !control.load(Ordering::SeqCst) =>
        {
            Authorization::Deny
        }
        // Some pragmas take effect during statement preparation, before a write
        // transaction can be started. Only permit metadata reads on real files.
        AuthAction::Pragma {
            pragma_name,
            pragma_value,
        } if access != Access::Demo => {
            let metadata = [
                "table_info",
                "table_xinfo",
                "table_list",
                "index_info",
                "index_xinfo",
                "index_list",
                "foreign_key_list",
                "foreign_key_check",
                "integrity_check",
                "quick_check",
            ];
            let settings = [
                "database_list",
                "query_only",
                "trusted_schema",
                "user_version",
                "application_id",
                "schema_version",
                "foreign_keys",
                "journal_mode",
                "page_count",
                "page_size",
                "encoding",
                "data_version",
                "compile_options",
            ];
            if metadata.iter().any(|n| pragma_name.eq_ignore_ascii_case(n))
                || (pragma_value.is_none()
                    && settings.iter().any(|n| pragma_name.eq_ignore_ascii_case(n)))
            {
                Authorization::Allow
            } else {
                Authorization::Deny
            }
        }
        AuthAction::Pragma {
            pragma_name,
            pragma_value: Some(_),
        } if [
            "query_only",
            "trusted_schema",
            "writable_schema",
            "temp_store_directory",
            "data_store_directory",
        ]
        .iter()
        .any(|s| pragma_name.eq_ignore_ascii_case(s)) =>
        {
            Authorization::Deny
        }
        _ => Authorization::Allow,
    }));
    Ok(())
}
fn open_file(path: &Path, access: Access) -> Result<Connection, DbError> {
    // A literal :memory: or an empty path has special SQLite semantics. The chosen
    // target must name an actual file and opening it must never imply CREATE.
    if !path.is_file() || path == Path::new(":memory:") {
        return Err(DbError::InvalidDatabase);
    }
    let flags = if access == Access::ReadOnly {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    };
    let next = Connection::open_with_flags(
        path,
        flags | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    if access == Access::Manual && next.is_readonly(rusqlite::MAIN_DB)? {
        return Err(DbError::ReadOnly);
    }
    next.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    next.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")?;
    if access == Access::ReadOnly {
        next.execute_batch("PRAGMA query_only=ON")?;
    }
    Ok(next)
}
fn file_session(path: &Path, access: Access) -> Result<Session, DbError> {
    let session = Session::new(open_file(path, access)?, access)?;
    session
        .connection
        .query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
    Ok(session)
}
fn demo_connection() -> Result<Session, DbError> {
    let connection = Connection::open_in_memory()?;
    connection.execute_batch(include_str!("demo.sql"))?;
    Session::new(connection, Access::Demo)
}
#[cfg(test)]
mod transaction_tests;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_wide_integer_null_empty_unicode_and_blob() -> Result<(), Box<dyn std::error::Error>>
    {
        let db = Database::demo()?;
        let result = db.execute("SELECT 9223372036854775807, NULL, '', 'سلام 👋', X'00FF'")?;
        assert_eq!(
            result.rows[0],
            vec![
                CellValue::Integer("9223372036854775807".into()),
                CellValue::Null,
                CellValue::Text(String::new()),
                CellValue::Text("سلام 👋".into()),
                CellValue::Blob("00FF".into())
            ]
        );
        assert!(serde_json::to_string(&result)?.contains("\"9223372036854775807\""));
        Ok(())
    }
    #[test]
    fn transactions_rollback_and_errors_leave_connection_usable() -> Result<(), DbError> {
        let db = Database::demo()?;
        db.execute("CREATE TABLE transient (id INTEGER)")?;
        db.execute("BEGIN")?;
        assert_eq!(
            db.execute("INSERT INTO transient VALUES (7)")?
                .rows_affected,
            1
        );
        db.execute("ROLLBACK")?;
        assert_eq!(
            db.execute("SELECT count(*) FROM transient")?.rows[0][0],
            CellValue::Integer("0".into())
        );
        assert!(db.execute("SELECT absent FROM transient").is_err());
        assert_eq!(db.execute("SELECT 1")?.rows.len(), 1);
        Ok(())
    }
    #[test]
    fn multiple_statements_rejected_before_any_mutation() -> Result<(), DbError> {
        let db = Database::demo()?;
        assert!(
            db.execute("CREATE TABLE should_not_exist (id); SELECT 1")
                .is_err()
        );
        assert!(!db.inspect()?.iter().any(|t| t.name == "should_not_exist"));
        assert!(matches!(
            db.execute(" -- nothing\n"),
            Err(DbError::EmptySql)
        ));
        assert!(db.execute("SELECT ';' AS semicolon; -- comment").is_ok());
        Ok(())
    }
    #[test]
    fn bounded_results_timeout_and_reset() -> Result<(), DbError> {
        let db = Database::demo()?;
        let result = db.execute("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1001) SELECT x FROM n")?;
        assert_eq!(result.rows.len(), MAX_ROWS);
        assert!(result.truncated);
        assert!(db.execute_with_timeout("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT sum(x) FROM n", Duration::from_millis(1)).is_err());
        assert!(db.execute("SELECT 1").is_ok());
        db.execute("CREATE TABLE disposable (id)")?;
        db.reset_demo()?;
        assert!(!db.inspect()?.iter().any(|t| t.name == "disposable"));
        Ok(())
    }
    #[test]
    fn real_file_is_read_only_and_failed_open_preserves_session()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("نمونه.db");
        Connection::open(&path)?
            .execute_batch("CREATE TABLE saved(id INT); INSERT INTO saved VALUES (42)")?;
        let db = Database::demo()?;
        db.open_read_only(&path)?;
        assert!(db.execute("DELETE FROM saved").is_err());
        assert!(db.execute("PRAGMA query_only=OFF").is_err());
        assert!(
            db.execute("ATTACH DATABASE ':memory:' AS external")
                .is_err()
        );
        assert!(db.open_read_only(&dir.path().join("missing.db")).is_err());
        assert_eq!(
            db.execute("SELECT id FROM saved")?.rows[0][0],
            CellValue::Integer("42".into())
        );
        assert_eq!(db.inspect()?[0].name, "saved");
        Ok(())
    }
    #[test]
    fn failed_returning_conversion_rolls_back_only_that_write() -> Result<(), DbError> {
        let db = Database::demo()?;
        db.execute("CREATE TABLE scratch(id INTEGER PRIMARY KEY)")?;
        db.execute("BEGIN")?;
        db.execute("INSERT INTO scratch VALUES(1)")?;
        assert!(matches!(
            db.execute("INSERT INTO scratch VALUES(2) RETURNING CAST(X'FF' AS TEXT)"),
            Err(DbError::InvalidUtf8)
        ));
        let result = db.execute("INSERT INTO scratch VALUES(3) RETURNING id")?;
        assert_eq!(result.rows_affected, 1);
        db.execute("COMMIT")?;
        assert_eq!(
            db.execute("SELECT group_concat(id, ',') FROM (SELECT id FROM scratch ORDER BY id)")?
                .rows[0][0],
            CellValue::Text("1,3".into())
        );
        Ok(())
    }
    #[test]
    fn navigator_respects_user_prefixes_and_nullable_keys() -> Result<(), DbError> {
        let db = Database::demo()?;
        db.execute("CREATE TABLE sqlitefoo(a TEXT, b TEXT, PRIMARY KEY (a,b))")?;
        db.execute("INSERT INTO sqlitefoo VALUES(NULL,'x')")?;
        let tables = db.inspect()?;
        let composite = tables
            .iter()
            .find(|t| t.name == "sqlitefoo")
            .ok_or(DbError::EmptySql)?;
        assert!(
            composite
                .columns
                .iter()
                .all(|c| c.primary_key && c.nullable)
        );
        let customers = tables
            .iter()
            .find(|t| t.name == "customers")
            .ok_or(DbError::EmptySql)?;
        assert!(!customers.columns[0].nullable);
        Ok(())
    }
    #[test]
    fn metadata_handles_quoted_and_persian_identifiers() -> Result<(), DbError> {
        let db = Database::demo()?;
        db.execute("CREATE TABLE \"نام'داده\" (id INTEGER PRIMARY KEY, title TEXT NOT NULL)")?;
        let tables = db.inspect()?;
        let table = tables
            .iter()
            .find(|t| t.name == "نام'داده")
            .ok_or(DbError::EmptySql)?;
        assert!(table.columns[0].primary_key);
        assert!(!table.columns[1].nullable);
        Ok(())
    }
}
