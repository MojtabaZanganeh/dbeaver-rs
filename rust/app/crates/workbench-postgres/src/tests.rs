use super::*;
use std::{env, thread};
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn options(host: &str, allow_plain_loopback: bool) -> ConnectOptions {
    ConnectOptions {
        host: host.into(),
        port: 5432,
        database: "postgres".into(),
        user: "tester".into(),
        password: String::new(),
        allow_plain_loopback,
    }
}

#[test]
fn verified_tls_or_explicit_numeric_loopback() -> TestResult {
    assert!(configure(options("db.example.com", false))?.1.is_some());
    assert!(configure(options("127.0.0.1", false))?.1.is_some());
    for addr in ["127.0.0.1", "::1"] {
        assert!(configure(options(addr, true))?.1.is_none());
    }
    for addr in [
        "localhost",
        "db.example.com",
        "192.0.2.1",
        "::",
        "/tmp",
        "127.0.0.1:5432",
    ] {
        assert!(configure(options(addr, true)).is_err());
    }
    Ok(())
}

#[test]
fn typed_values_keep_scale_sign_precision_and_distinct_nulls() -> TestResult {
    assert_eq!(
        convert(&Type::INT8, Some("-9223372036854775808"))?,
        CellValue::Integer("-9223372036854775808".into())
    );
    assert_eq!(
        convert(&Type::NUMERIC, Some("12345678901234567890.012300"))?,
        CellValue::Real("12345678901234567890.012300".into())
    );
    assert_eq!(convert(&Type::TEXT, None)?, CellValue::Null);
    assert_eq!(
        convert(&Type::TEXT, Some(""))?,
        CellValue::Text(String::new())
    );
    assert_eq!(
        convert(&Type::BYTEA, Some("\\x00fa"))?,
        CellValue::Blob("00FA".into())
    );
    assert_eq!(
        convert(&Type::BYTEA, Some("\\x"))?,
        CellValue::Blob(String::new())
    );
    assert!(convert(&Type::BYTEA, Some("\\xf")).is_err());
    assert!(convert(&Type::BYTEA, Some("\\xZZ")).is_err());
    Ok(())
}

fn live_options() -> Result<ConnectOptions, Box<dyn std::error::Error>> {
    let mut config = options(&env::var("PGHOST")?, true);
    config.port = env::var("PGPORT")?.parse()?;
    config.user = env::var("PGUSER")?;
    config.password = env::var("PGPASSWORD")?;
    config.database = env::var("PGDATABASE")?;
    Ok(config)
}

#[test]
fn postgres_live_read_only_round_trip() -> TestResult {
    if env::var("WORKBENCH_PG_TEST").as_deref() != Ok("1") {
        return Ok(());
    }
    // Only an opt-in disposable loopback service is used by these integration tests.
    let (config, _) = configure(live_options()?)?;
    let mut setup = config.connect(NoTls)?;
    let session = PostgresSession::connect(live_options()?)?;
    let table = format!("مشتری \"نمونه\" {}", std::process::id());
    let quoted = format!("\"{}\"", table.replace('"', "\"\""));
    setup.batch_execute(&format!(
        "CREATE TABLE {quoted} (id bigint PRIMARY KEY, \"نام\" text)"
    ))?;
    let result = check_live_data(&session, &table, &quoted);
    let cleanup = setup.batch_execute(&format!("DROP TABLE {quoted}"));
    result?;
    cleanup?;
    Ok(())
}

fn check_live_data(session: &PostgresSession, table: &str, quoted: &str) -> TestResult {
    let schema = session.inspect()?;
    let info = schema
        .iter()
        .find(|t| t.name == table)
        .ok_or("Test table absent from current_schema()")?;
    assert_eq!(info.columns[1].name, "نام");
    assert!(info.columns[0].primary_key && !info.columns[0].nullable);
    assert!(info.columns[1].nullable);
    for sql in [
        "COMMIT",
        "END",
        "ROLLBACK",
        "SET TRANSACTION READ WRITE",
        "SELECT 1; SELECT 2",
        "SELECT 1; COMMIT; SELECT 2",
        "SELECT $1::integer",
        "SHOW search_path",
    ] {
        assert!(
            session.execute(sql).is_err(),
            "Unexpected successful SQL: {sql}"
        );
    }
    assert!(
        session
            .execute(&format!(
                "INSERT INTO {quoted} VALUES (1, 'x') RETURNING id"
            ))
            .is_err()
    );
    assert!(
        session
            .execute(&format!(
                "WITH changed AS (DELETE FROM {quoted} RETURNING *) SELECT * FROM changed"
            ))
            .is_err()
    );
    let empty = session.execute(&format!("SELECT * FROM {quoted} LIMIT 10"))?;
    assert_eq!(empty.columns, ["id", "نام"]);
    assert!(empty.rows.is_empty());
    let result = session.execute("SELECT 9223372036854775807::bigint, 12345678901234567890.012300::numeric, NULL::text, ''::text, 'سلام 👋'::text, decode('00ff','hex'), ';'::text;")?;
    assert_eq!(
        result.rows[0],
        vec![
            CellValue::Integer("9223372036854775807".into()),
            CellValue::Real("12345678901234567890.012300".into()),
            CellValue::Null,
            CellValue::Text(String::new()),
            CellValue::Text("سلام 👋".into()),
            CellValue::Blob("00FF".into()),
            CellValue::Text(";".into())
        ]
    );
    let result = session.execute("SELECT n FROM generate_series(1,1001) AS n")?;
    assert_eq!(result.rows.len(), ROW_LIMIT);
    assert!(result.truncated);
    assert!(
        !session
            .execute("SELECT n FROM generate_series(1,1000) AS n")?
            .truncated
    );
    // A cursor must stop after the single look-ahead row. Evaluating row 1002
    // would incorrectly fail an otherwise usable truncated result.
    let bounded = session.execute("SELECT 1 / (1002 - n) FROM generate_series(1, 1008) AS n")?;
    assert_eq!(bounded.rows.len(), ROW_LIMIT);
    assert!(bounded.truncated);
    assert!(session.execute("SELECT repeat('x', 8388609)").is_err());
    let timeout = session.run(|tx| {
        let start = Instant::now() - (SERVER_TIMEOUT - Duration::from_millis(250));
        session.read_query(tx, "SELECT pg_sleep(2)", start)
    });
    assert!(timeout.is_err(), "FETCH reset the query deadline");
    session.execute("SELECT set_config('application_name', 'one-request-only', false)")?;
    let fresh = session.execute(
        "SELECT current_setting('application_name'),current_setting('transaction_read_only')",
    )?;
    assert_eq!(
        fresh.rows[0],
        vec![
            CellValue::Text("DBeaver RS".into()),
            CellValue::Text("on".into())
        ]
    );
    let result = thread::scope(|scope| -> TestResult {
        let pending = scope.spawn(|| session.execute("SELECT pg_sleep(12)"));
        let start = Instant::now();
        while !pending.is_finished() && start.elapsed() < Duration::from_secs(6) {
            thread::sleep(Duration::from_millis(100));
            if !pending.is_finished() {
                session.cancel_query()?;
            }
        }
        let interrupted = pending.join().map_err(|_| "Query worker panicked")?;
        assert!(interrupted.is_err());
        assert!(start.elapsed() < Duration::from_secs(10));
        Ok(())
    });
    result?;
    assert_eq!(
        session.execute("SELECT 42")?.rows[0][0],
        CellValue::Integer("42".into())
    );
    Ok(())
}
