//! Integration checks use independent connections to verify visibility and persistence.
use super::*;
use std::fs;
type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn create_is_exclusive_and_writable_open_cannot_create() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("نمونه.db");
    let db = Database::demo()?;
    assert!(db.open_writable(&path).is_err());
    assert!(!path.exists());
    let existing = dir.path().join("existing.db");
    fs::write(&existing, b"preserve these bytes")?;
    assert!(db.create_new(&existing).is_err());
    assert!(db.open_writable(&existing).is_err());
    assert_eq!(fs::read(&existing)?, b"preserve these bytes");
    let blank = dir.path().join("blank.db");
    File::create_new(&blank)?;
    assert!(db.create_new(&blank).is_err());
    assert!(db.open_writable(&blank).is_err());
    assert_eq!(fs::metadata(&blank)?.len(), 0);
    assert_eq!(db.inspect()?.len(), 3);
    db.create_new(&path)?;
    assert!(db.inspect()?.is_empty());
    assert!(!db.transaction_active()?);
    assert!(db.create_new(&path).is_err());
    db.reset_demo()?;
    db.open_writable(&path)?;
    assert!(db.inspect()?.is_empty());
    Ok(())
}

#[test]
fn ddl_and_dml_require_explicit_commit_and_rollback_is_durable() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("manual.db");
    let db = Database::demo()?;
    db.create_new(&path)?;
    let outside = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute("CREATE TABLE first(id INTEGER PRIMARY KEY)")?;
    assert!(db.transaction_active()?);
    assert_eq!(
        outside.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name='first'",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        0
    );
    db.rollback_transaction()?;
    assert!(db.inspect()?.is_empty());
    db.execute("CREATE TABLE saved(id INTEGER PRIMARY KEY)")?;
    db.commit_transaction()?;
    assert!(!db.transaction_active()?);
    db.execute("SELECT * FROM saved")?;
    assert!(!db.transaction_active()?);
    let count = || outside.query_row("SELECT count(*) FROM saved", [], |r| r.get::<_, i64>(0));
    db.execute(
        "/* comment */ WITH n(x) AS (VALUES (1)) INSERT INTO saved SELECT x FROM n RETURNING id",
    )?;
    assert!(db.transaction_active()?);
    assert_eq!(count()?, 0);
    db.commit_transaction()?;
    assert_eq!(count()?, 1);
    db.begin_transaction()?;
    db.execute("DELETE FROM saved")?;
    db.rollback_transaction()?;
    assert_eq!(count()?, 1);
    db.execute("INSERT INTO saved VALUES(2)")?;
    drop(db);
    assert_eq!(count()?, 1);
    Ok(())
}

#[test]
fn pending_changes_block_session_replacement_and_raw_sql_control() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("manual.db");
    let second = dir.path().join("other.db");
    let db = Database::demo()?;
    db.create_new(&path)?;
    db.execute("CREATE TABLE pending(id INTEGER)")?;
    for sql in [
        "COMMIT",
        "/*x*/ EnD TRANSACTION",
        "ROLLBACK",
        "SAVEPOINT x",
        "RELEASE workbench_result",
        "PRAGMA user_version = 7",
        "PRAGMA main.journal_mode=OFF",
        "PRAGMA trusted_schema=ON",
        "PRAGMA foreign_keys=OFF",
        "ATTACH ':memory:' AS other",
    ] {
        assert!(db.execute(sql).is_err(), "unexpected success {sql}");
        assert!(db.transaction_active()?);
    }
    assert!(matches!(db.reset_demo(), Err(DbError::TransactionActive)));
    assert!(matches!(
        db.create_new(&second),
        Err(DbError::TransactionActive)
    ));
    assert!(!second.exists());
    assert!(matches!(
        db.open_read_only(&path),
        Err(DbError::TransactionActive)
    ));
    assert!(matches!(
        db.open_writable(&path),
        Err(DbError::TransactionActive)
    ));
    db.rollback_transaction()?;
    assert!(db.inspect()?.is_empty());
    assert!(db.execute("PRAGMA user_version=42").is_err());
    assert!(!db.transaction_active()?);
    db.open_read_only(&path)?;
    assert!(matches!(db.begin_transaction(), Err(DbError::ReadOnly)));
    assert!(db.execute("CREATE TABLE forbidden(id)").is_err());
    Ok(())
}

#[test]
fn failed_write_restores_previous_edits_and_rejected_commit_stays_pending() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("manual.db");
    let db = Database::demo()?;
    db.create_new(&path)?;
    db.execute("CREATE TABLE parent(id INTEGER PRIMARY KEY)")?;
    db.execute(
        "CREATE TABLE child(parent_id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED)",
    )?;
    db.commit_transaction()?;
    assert!(
        db.execute("INSERT INTO parent VALUES(1) RETURNING CAST(X'FF' AS TEXT)")
            .is_err()
    );
    assert!(!db.transaction_active()?);
    db.execute("INSERT INTO parent VALUES(2)")?;
    assert!(
        db.execute("INSERT OR FAIL INTO parent VALUES(3),(2)")
            .is_err()
    );
    assert!(db.transaction_active()?);
    assert_eq!(
        db.execute("SELECT id FROM parent")?.rows,
        vec![vec![CellValue::Integer("2".into())]]
    );
    db.execute("INSERT INTO child VALUES(1)")?;
    assert!(db.commit_transaction().is_err());
    assert!(db.transaction_active()?);
    db.rollback_transaction()?;
    assert!(db.execute("SELECT id FROM parent")?.rows.is_empty());
    Ok(())
}

#[test]
fn demo_supports_explicit_controls_and_existing_sql_workflows() -> TestResult {
    let db = Database::demo()?;
    assert!(matches!(
        db.commit_transaction(),
        Err(DbError::NoTransaction)
    ));
    db.begin_transaction()?;
    assert!(matches!(
        db.begin_transaction(),
        Err(DbError::TransactionActive)
    ));
    db.execute("CREATE TABLE pending(id)")?;
    assert!(db.reset_demo().is_err());
    db.rollback_transaction()?;
    assert!(!db.transaction_active()?);
    assert!(db.execute("SELECT * FROM pending").is_err());
    db.execute("BEGIN")?;
    db.execute("CREATE TABLE committed(id)")?;
    db.commit_transaction()?;
    assert!(db.execute("SELECT * FROM committed").is_ok());
    assert!(!db.transaction_active()?);
    Ok(())
}
