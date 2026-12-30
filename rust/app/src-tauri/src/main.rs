#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use csv_export::{CsvOptions, CsvWriter, Field};
use std::{
    io::{self, BufWriter, Write},
    path::Path,
    sync::Arc,
};
use tauri::State;
use workbench_core::{CellValue, Database, QueryResult, TableInfo};

type Session = Arc<Database>;

async fn background<T, F>(job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn execute_sql(db: State<'_, Session>, sql: String) -> Result<QueryResult, String> {
    let session = Arc::clone(db.inner());
    background(move || session.execute(&sql).map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn inspect_database(db: State<'_, Session>) -> Result<Vec<TableInfo>, String> {
    let session = Arc::clone(db.inner());
    background(move || session.inspect().map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn reset_demo(db: State<'_, Session>) -> Result<(), String> {
    let session = Arc::clone(db.inner());
    background(move || session.reset_demo().map_err(|e| e.to_string())).await
}

#[tauri::command]
fn cancel_query(db: State<'_, Session>) -> Result<(), String> {
    db.cancel_query().map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_database(db: State<'_, Session>) -> Result<Option<String>, String> {
    let session = Arc::clone(db.inner());
    background(move || {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("SQLite", &["sqlite", "sqlite3", "db", "db3"])
            .add_filter("*", &["*"])
            .pick_file()
        else {
            return Ok(None);
        };
        let name = path
            .file_name()
            .ok_or("Invalid database filename")?
            .to_string_lossy()
            .into_owned();
        session.open_read_only(&path).map_err(|e| e.to_string())?;
        Ok(Some(name))
    })
    .await
}

fn save_result(path: &Path, result: &QueryResult) -> io::Result<()> {
    if result.truncated
        || result.columns.is_empty()
        || result.rows.iter().any(|r| r.len() != result.columns.len())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Export requires a complete rectangular result set.",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid destination"))?;
    let mut target = tempfile::NamedTempFile::new_in(parent)?;
    // Write and flush beside the destination so errors cannot destroy an earlier export.
    let mut writer = CsvWriter::new(BufWriter::new(target.as_file_mut()), CsvOptions::default())?;
    writer.header(&result.columns)?;
    for row in &result.rows {
        let fields: Vec<_> = row
            .iter()
            .map(|v| match v {
                CellValue::Null => Field::Null,
                CellValue::Integer(s) if s.parse::<i64>().is_ok() => Field::Number(s),
                CellValue::Real(s) if s.parse::<f64>().is_ok() => Field::Number(s),
                CellValue::Integer(s) | CellValue::Real(s) => Field::Text(s),
                CellValue::Text(s) => Field::Text(s),
                CellValue::Blob(s) => Field::Binary(s),
            })
            .collect();
        writer.row(&fields)?;
    }
    writer.finish()?.flush()?;
    target.as_file().sync_all()?;
    target.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[tauri::command]
async fn export_csv(result: QueryResult) -> Result<bool, String> {
    background(move || {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("CSV", &["csv"])
            .set_file_name("results.csv")
            .save_file()
        else {
            return Ok(false);
        };
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("csv"))
        {
            return Err("Choose a filename ending in .csv".into());
        }
        save_result(&path, &result).map_err(|e| e.to_string())?;
        Ok(true)
    })
    .await
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::demo()?;
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--smoke-test")
    {
        let result = db.execute("SELECT name FROM customers WHERE id=5")?;
        if result.rows != vec![vec![CellValue::Text("علی رضایی".into())]]
            || db.inspect()?.len() != 3
        {
            return Err("Demo data or metadata mismatch".into());
        }
        let folder = tempfile::tempdir()?;
        let csv = folder.path().join("result.csv");
        save_result(&csv, &result)?;
        if !std::fs::read_to_string(csv)?.contains("علی رضایی") {
            return Err("CSV mismatch".into());
        }
        return Ok(());
    }
    tauri::Builder::default()
        .manage(Arc::new(db))
        .invoke_handler(tauri::generate_handler![
            execute_sql,
            inspect_database,
            reset_demo,
            cancel_query,
            open_database,
            export_csv
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
