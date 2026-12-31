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

#[test]
fn postgres_live_quoted_composite_structure() -> TestResult {
    if env::var("WORKBENCH_PG_TEST").as_deref() != Ok("1") {
        return Ok(());
    }
    let (config, _) = configure(live_options()?)?;
    let mut setup = config.connect(NoTls)?;
    let session = PostgresSession::connect(live_options()?)?;
    let suffix = std::process::id();
    let name = format!("جزئیات' \"داده\" {suffix}");
    let quoted = format!("\"{}\"", name.replace('"', "\"\""));
    let schema = format!("\"مرجع-schema-{suffix}\"");
    let domain = format!("\"دومین-null-{suffix}\"");
    let view = format!("\"نمای جزئیات {suffix}\"");
    let partition = format!("\"بخش‌بندی {suffix}\"");
    let wide = format!("\"ستون زیاد {suffix}\"");
    setup.batch_execute(&format!(r#"
        CREATE SCHEMA {schema};
        CREATE DOMAIN {domain} AS text NOT NULL;
        CREATE TABLE {schema}."والد.test" ("کلید a" integer, "کلید b" text, PRIMARY KEY("کلید a","کلید b"));
        CREATE TABLE {quoted} (
            id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
            "ناحیه x" integer NOT NULL DEFAULT 7, "نام y" text DEFAULT NULL,
            "برچسب" text DEFAULT 'تهران', "کد null" {domain},
            "محاسبه" integer GENERATED ALWAYS AS ("ناحیه x"+1) STORED,
            removed integer, UNIQUE("نام y","ناحیه x"),
            FOREIGN KEY("ناحیه x","نام y") REFERENCES {schema}."والد.test"("کلید a","کلید b")
                ON UPDATE CASCADE ON DELETE SET NULL ("نام y") DEFERRABLE INITIALLY DEFERRED);
        ALTER TABLE {quoted} DROP COLUMN removed;
        CREATE UNIQUE INDEX "جستجو {suffix}" ON {quoted} (lower("نام y") DESC,"برچسب" COLLATE "C")
            INCLUDE("ناحیه x") WHERE id>0;
        CREATE INDEX "هش {suffix}" ON {quoted} USING hash("نام y");
        CREATE VIEW {view} AS SELECT id,"برچسب" FROM {quoted};
        CREATE TABLE {partition}(id integer PRIMARY KEY) PARTITION BY RANGE(id);
    "#))?;
    let check = (|| -> TestResult {
        let details = session.structure(&name)?;
        assert_eq!(details.name, name);
        assert_eq!(details.kind, "table");
        assert_eq!(
            details.sql, None,
            "Do not invent incomplete CREATE TABLE SQL"
        );
        assert_eq!(details.columns.len(), 6);
        assert_eq!(details.columns[0].primary_key_position, 1);
        assert!(!details.columns[0].nullable);
        assert_eq!(details.columns[1].name, "ناحیه x");
        assert_eq!(details.columns[1].default_sql.as_deref(), Some("7"));
        assert!(!details.columns[1].nullable);
        assert!(details.columns[2].nullable);
        // PostgreSQL normalizes DEFAULT NULL away for this nullable column.
        // Compare with its catalog rather than inventing an original SQL clause.
        let stored_default: Option<String> = setup.query_one(
            "SELECT pg_catalog.pg_get_expr(d.adbin,d.adrelid) FROM pg_catalog.pg_attribute a LEFT JOIN pg_catalog.pg_attrdef d ON d.adrelid=a.attrelid AND d.adnum=a.attnum WHERE a.attrelid=pg_catalog.to_regclass($1) AND a.attname=$2",
            &[&quoted, &"نام y"],
        )?.try_get(0)?;
        assert_eq!(stored_default, None);
        assert_eq!(details.columns[2].default_sql, stored_default);
        assert_eq!(
            details.columns[3].default_sql.as_deref(),
            Some("'تهران'::text")
        );
        assert!(!details.columns[4].nullable, "Domain NOT NULL was lost");
        assert_eq!(details.columns[5].hidden, 3);
        assert!(
            details.columns[5]
                .default_sql
                .as_deref()
                .is_some_and(|s| s.contains("+ 1"))
        );
        let key = details
            .indexes
            .iter()
            .find(|i| i.origin == "pk")
            .ok_or("Missing PK index")?;
        assert_eq!(key.terms[0].column.as_deref(), Some("id"));
        assert!(key.unique);
        let unique = details
            .indexes
            .iter()
            .find(|i| i.origin == "u")
            .ok_or("Missing unique constraint")?;
        assert_eq!(unique.terms.len(), 2);
        assert_eq!(unique.terms[1].column.as_deref(), Some("ناحیه x"));
        let expression = details
            .indexes
            .iter()
            .find(|i| i.partial)
            .ok_or("Missing partial expression index")?;
        assert!(expression.unique);
        assert_eq!(expression.terms.len(), 2, "INCLUDE is not a key term");
        assert!(expression.terms[0].column.is_none());
        assert_eq!(expression.terms[0].descending, Some(true));
        assert_eq!(expression.terms[1].descending, Some(false));
        let hash = details
            .indexes
            .iter()
            .find(|i| i.name == format!("هش {suffix}"))
            .ok_or("Missing hash index")?;
        assert_eq!(
            hash.terms[0].descending, None,
            "Hash indexes have no ASC/DESC order"
        );
        assert_eq!(expression.terms[1].column.as_deref(), Some("برچسب"));
        assert_eq!(
            expression.terms[1].collation.as_deref(),
            Some("pg_catalog.\"C\"")
        );
        let index_sql = expression
            .sql
            .as_deref()
            .ok_or("Missing server index definition")?;
        assert!(index_sql.contains("INCLUDE") && index_sql.contains("WHERE"));
        assert_eq!(details.foreign_keys.len(), 2);
        let fk = &details.foreign_keys;
        assert_eq!(fk[0].id, fk[1].id);
        assert_eq!(fk[0].position, 0);
        assert_eq!(fk[1].position, 1);
        assert_eq!(fk[0].column, "ناحیه x");
        assert_eq!(fk[1].target_column.as_deref(), Some("کلید b"));
        assert_eq!(fk[0].target_table, format!("{schema}.\"والد.test\""));
        assert_eq!(fk[0].on_update, "CASCADE");
        assert_eq!(fk[1].on_delete, "SET NULL");
        assert!(!fk[0].delete_applies);
        assert!(fk[1].delete_applies);
        let definition = fk[0]
            .definition_sql
            .as_deref()
            .ok_or("Missing constraint definition")?;
        assert!(definition.contains("SET NULL (\"نام y\")"));
        assert!(definition.contains("DEFERRABLE INITIALLY DEFERRED"));
        let view_details = session.structure(&format!("نمای جزئیات {suffix}"))?;
        assert_eq!(view_details.kind, "view");
        assert_eq!(view_details.columns.len(), 2);
        assert!(view_details.indexes.is_empty() && view_details.foreign_keys.is_empty());
        assert_eq!(
            session.structure(&format!("بخش‌بندی {suffix}"))?.columns[0].primary_key_position,
            1
        );
        assert!(session.structure("missing' OR 1=1 --").is_err());
        assert!(session.structure("bad\0name").is_err());
        let fields = (0..ROW_LIMIT - 1)
            .map(|i| format!("c{i} integer"))
            .collect::<Vec<_>>()
            .join(",");
        setup.batch_execute(&format!("CREATE TABLE {wide}({fields})"))?;
        assert_eq!(
            session
                .structure(&format!("ستون زیاد {suffix}"))?
                .columns
                .len(),
            ROW_LIMIT - 1
        );
        setup.batch_execute(&format!("ALTER TABLE {wide} ADD COLUMN extra integer"))?;
        let error = session
            .structure(&format!("ستون زیاد {suffix}"))
            .err()
            .ok_or("Expected metadata row limit")?;
        assert!(error.to_string().contains("1,000 metadata row limit"));
        setup.batch_execute(&format!(
            "DROP TABLE {wide}; CREATE TABLE {wide}(payload text DEFAULT '{}')",
            "x".repeat(MAX_BYTES + 1)
        ))?;
        let error = session
            .structure(&format!("ستون زیاد {suffix}"))
            .err()
            .ok_or("Expected metadata byte limit")?;
        assert!(error.to_string().contains("8 MiB"));
        assert_eq!(
            session.execute("SELECT 42")?.rows[0][0],
            CellValue::Integer("42".into())
        );
        Ok(())
    })();
    let cleanup=setup.batch_execute(&format!("DROP TABLE IF EXISTS {wide}; DROP TABLE {partition}; DROP TABLE {quoted} CASCADE; DROP DOMAIN {domain}; DROP SCHEMA {schema} CASCADE"));
    check?;
    cleanup?;
    Ok(())
}

#[test]
fn postgres_live_explicit_schema_context() -> TestResult {
    if env::var("WORKBENCH_PG_TEST").as_deref() != Ok("1") {
        return Ok(());
    }
    let quote = |name: &str| format!("\"{}\"", name.replace('"', "\"\""));
    let suffix = std::process::id();
    let first = format!("پروژه \"a,b\" ' {suffix}");
    let second = format!("ci_schema_other_{suffix}");
    let hidden = format!("ci_schema_hidden_{suffix}");
    let role = format!("ci_schema_reader_{suffix}");
    let fallback = format!("ci_public_only_{suffix}");
    let a = quote(&first);
    let b = quote(&second);
    let c = quote(&hidden);
    let r = quote(&role);
    let public_only = quote(&fallback);
    let (config, _) = configure(live_options()?)?;
    let mut setup = config.connect(NoTls)?;
    setup.batch_execute(&format!(
        "CREATE ROLE {r} LOGIN PASSWORD 'synthetic_schema_ci_only';
         CREATE SCHEMA {a}; CREATE SCHEMA {b}; CREATE SCHEMA {c};
         CREATE TABLE {a}.shared_object(first_value text); INSERT INTO {a}.shared_object VALUES ('first');
         CREATE TABLE {b}.shared_object(second_value bigint); INSERT INTO {b}.shared_object VALUES (42);
         CREATE TABLE public.{public_only}(id integer);
         GRANT USAGE ON SCHEMA {a}, {b}, public TO {r};
         GRANT SELECT ON {a}.shared_object, {b}.shared_object, public.{public_only} TO {r}"
    ))?;
    let check = (|| -> TestResult {
        let mut opts = live_options()?;
        opts.user = role;
        opts.password = "synthetic_schema_ci_only".into();
        let session = PostgresSession::connect(opts)?;
        let list = session.schemas()?;
        assert_eq!(list.active.as_deref(), Some("public"));
        assert!(!list.truncated);
        assert!(list.names.contains(&first) && list.names.contains(&second));
        assert!(!list.names.contains(&hidden));
        assert!(
            !list
                .names
                .iter()
                .any(|name| name.starts_with("pg_") || name == "information_schema")
        );
        assert!(
            list.names
                .windows(2)
                .all(|pair| pair[0].as_bytes() < pair[1].as_bytes())
        );
        let inspect = session.inspect_in(Some(&first))?;
        assert_eq!(inspect.len(), 1);
        assert_eq!(inspect[0].name, "shared_object");
        assert_eq!(inspect[0].columns[0].name, "first_value");
        let inspect = session.inspect_in(Some(&second))?;
        assert_eq!(inspect[0].columns[0].name, "second_value");
        assert_eq!(
            session.structure_in("shared_object", Some(&first))?.columns[0].name,
            "first_value"
        );
        assert_eq!(
            session
                .structure_in("shared_object", Some(&second))?
                .columns[0]
                .name,
            "second_value"
        );
        let query = session.execute_in(
            "SELECT current_schema()::text, first_value FROM shared_object",
            Some(&first),
        )?;
        assert_eq!(
            query.rows[0],
            [
                CellValue::Text(first.clone()),
                CellValue::Text("first".into())
            ]
        );
        let query = session.execute_in(
            "SELECT current_schema()::text, second_value FROM shared_object",
            Some(&second),
        )?;
        assert_eq!(
            query.rows[0],
            [
                CellValue::Text(second.clone()),
                CellValue::Integer("42".into())
            ]
        );
        // Selection precedes the configured path, as in the original app.
        // Each request still starts with its own independent context.
        assert!(
            session
                .execute_in(&format!("SELECT * FROM {public_only}"), Some(&first))?
                .rows
                .is_empty()
        );
        assert!(
            session
                .execute(&format!("SELECT * FROM {public_only}"))?
                .rows
                .is_empty()
        );
        session.execute_in(
            "SELECT set_config('search_path', 'public', false)",
            Some(&first),
        )?;
        assert_eq!(
            session
                .execute_in("SELECT current_schema()::text", Some(&first))?
                .rows[0][0],
            CellValue::Text(first.clone())
        );
        assert_eq!(
            session.execute("SELECT current_schema()::text")?.rows[0][0],
            CellValue::Text("public".into())
        );
        for invalid in ["", "missing' OR 1=1 --", &hidden, "bad\0name"] {
            assert!(
                session.inspect_in(Some(invalid)).is_err(),
                "Unexpected schema: {invalid}"
            );
            assert!(session.execute_in("SELECT 1", Some(invalid)).is_err());
            assert!(
                session
                    .structure_in("shared_object", Some(invalid))
                    .is_err()
            );
        }
        assert!(
            session
                .inspect_in(Some(&"x".repeat(MAX_SQL_BYTES + 1)))
                .is_err()
        );
        setup.batch_execute(&format!("REVOKE USAGE ON SCHEMA {a} FROM {r}"))?;
        assert!(!session.schemas()?.names.contains(&first));
        assert!(session.inspect_in(Some(&first)).is_err());
        assert!(session.execute_in("SELECT 1", Some(&first)).is_err());
        assert_eq!(
            session
                .execute_in("SELECT second_value FROM shared_object", Some(&second))?
                .rows[0][0],
            CellValue::Integer("42".into())
        );
        setup.batch_execute(&format!("DROP SCHEMA {a} CASCADE"))?;
        assert!(session.inspect_in(Some(&first)).is_err());
        assert_eq!(
            session.execute("SELECT 42")?.rows[0][0],
            CellValue::Integer("42".into())
        );
        // Empty configured paths have no current schema. Prepending a selection
        // must avoid an invalid trailing comma and must not fabricate public.
        setup.batch_execute(&format!("ALTER ROLE {r} SET search_path = ''"))?;
        assert_eq!(session.schemas()?.active, None);
        assert_eq!(
            session.execute("SELECT current_schema()::text")?.rows[0][0],
            CellValue::Null
        );
        assert_eq!(
            session
                .execute_in(
                    "SELECT current_schema()::text, second_value FROM shared_object",
                    Some(&second)
                )?
                .rows[0],
            [
                CellValue::Text(second.clone()),
                CellValue::Integer("42".into())
            ]
        );
        Ok(())
    })();
    let cleanup = setup.batch_execute(&format!(
        "DROP SCHEMA IF EXISTS {a} CASCADE; DROP SCHEMA {b} CASCADE; DROP SCHEMA {c} CASCADE;
         DROP TABLE public.{public_only}; DROP OWNED BY {r}; DROP ROLE {r}"
    ));
    check?;
    cleanup?;
    Ok(())
}

#[test]
fn postgres_live_schema_list_limit() -> TestResult {
    if env::var("WORKBENCH_PG_TEST").as_deref() != Ok("1") {
        return Ok(());
    }
    let prefix = format!("ci_bounded_schema_{}_", std::process::id());
    let (config, _) = configure(live_options()?)?;
    let mut setup = config.connect(NoTls)?;
    let session = PostgresSession::connect(live_options()?)?;
    let create = (0..=ROW_LIMIT)
        .map(|index| format!("CREATE SCHEMA {prefix}{index};"))
        .collect::<String>();
    setup.batch_execute(&create)?;
    let check = (|| -> TestResult {
        let list = session.schemas()?;
        assert_eq!(list.names.len(), ROW_LIMIT);
        assert!(
            list.truncated,
            "A bounded list must disclose missing entries"
        );
        assert!(
            list.names
                .windows(2)
                .all(|pair| pair[0].as_bytes() < pair[1].as_bytes())
        );
        assert_eq!(
            session.execute("SELECT 42")?.rows[0][0],
            CellValue::Integer("42".into())
        );
        Ok(())
    })();
    let drop = (0..=ROW_LIMIT)
        .map(|index| format!("DROP SCHEMA {prefix}{index};"))
        .collect::<String>();
    let cleanup = setup.batch_execute(&drop);
    check?;
    cleanup?;
    Ok(())
}
