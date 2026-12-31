#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use csv_export::{CsvOptions, CsvWriter, Field};
use std::{
    io::{self, BufWriter, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{Manager, State, WindowEvent};

mod connections;
mod prompts;
mod scripts;
use connections::Connections;
use workbench_core::{CellValue, Database, QueryResult, TableInfo, TableStructure};
use workbench_postgres::ConnectOptions;
use workbench_types::SchemaList;

type Session = Arc<Connections>;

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
async fn execute_sql(
    db: State<'_, Session>,
    sql: String,
    schema: Option<String>,
) -> Result<QueryResult, String> {
    let session = Arc::clone(db.inner());
    background(move || session.execute(&sql, schema.as_deref())).await
}

#[tauri::command]
async fn inspect_database(
    db: State<'_, Session>,
    schema: Option<String>,
) -> Result<Vec<TableInfo>, String> {
    let session = Arc::clone(db.inner());
    background(move || session.inspect(schema.as_deref())).await
}

#[tauri::command]
async fn table_structure(
    db: State<'_, Session>,
    name: String,
    schema: Option<String>,
) -> Result<TableStructure, String> {
    let session = Arc::clone(db.inner());
    background(move || session.structure(&name, schema.as_deref())).await
}

#[tauri::command]
async fn list_schemas(db: State<'_, Session>) -> Result<SchemaList, String> {
    let session = Arc::clone(db.inner());
    background(move || session.schemas()).await
}

#[tauri::command]
async fn reset_demo(db: State<'_, Session>) -> Result<(), String> {
    let session = Arc::clone(db.inner());
    background(move || session.reset_demo()).await
}

#[tauri::command]
async fn cancel_query(db: State<'_, Session>) -> Result<(), String> {
    let session = Arc::clone(db.inner());
    background(move || session.cancel_query()).await
}

#[tauri::command]
async fn connect_postgres(
    db: State<'_, Session>,
    host: String,
    port: u16,
    database: String,
    user: String,
    password: String,
    allow_plain_loopback: bool,
) -> Result<String, String> {
    let session = Arc::clone(db.inner());
    background(move || {
        let label = format!("{database} @ {host}:{port}");
        session.postgres(ConnectOptions {
            host,
            port,
            database,
            user,
            password,
            allow_plain_loopback,
        })?;
        Ok(label)
    })
    .await
}

#[derive(Default)]
struct EditorState {
    persian: AtomicBool,
    dirty: AtomicBool,
}

#[tauri::command]
fn set_language(editor: State<'_, EditorState>, language: String) {
    editor.persian.store(language == "fa", Ordering::Relaxed);
}

#[tauri::command]
fn set_dirty(editor: State<'_, EditorState>, dirty: bool) {
    editor.dirty.store(dirty, Ordering::Relaxed);
}

fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let session = window.state::<Session>();
    let editor = window.state::<EditorState>();
    let language = prompts::language(editor.persian.load(Ordering::Relaxed));
    let dirty = editor.dirty.load(Ordering::Relaxed);
    let Ok(transaction) = session.transaction_active() else {
        api.prevent_close();
        rfd::MessageDialog::new()
            .set_parent(window)
            .set_title(language.title)
            .set_description(language.busy)
            .show();
        return;
    };
    let description = match (dirty, transaction) {
        (false, false) => return,
        (true, false) => language.unsaved,
        (false, true) => language.transaction,
        (true, true) => language.both,
    };
    let discard = rfd::MessageDialog::new()
        .set_parent(window)
        .set_title(language.title)
        .set_level(rfd::MessageLevel::Warning)
        .set_description(description)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes;
    if !discard || (transaction && session.transaction(Database::rollback_transaction).is_err()) {
        api.prevent_close();
    }
}

#[tauri::command]
fn transaction_active(db: State<'_, Session>) -> Result<bool, String> {
    db.transaction_active()
}

#[tauri::command]
async fn begin_transaction(db: State<'_, Session>) -> Result<(), String> {
    let session = Arc::clone(db.inner());
    background(move || session.transaction(Database::begin_transaction)).await
}

#[tauri::command]
async fn commit_transaction(db: State<'_, Session>) -> Result<(), String> {
    let session = Arc::clone(db.inner());
    background(move || session.transaction(Database::commit_transaction)).await
}

#[tauri::command]
async fn rollback_transaction(db: State<'_, Session>) -> Result<(), String> {
    let session = Arc::clone(db.inner());
    background(move || session.transaction(Database::rollback_transaction)).await
}

enum FileAction {
    Read,
    Edit,
    Create,
}

async fn choose_sqlite(
    db: State<'_, Session>,
    editor: State<'_, EditorState>,
    action: FileAction,
) -> Result<Option<String>, String> {
    let session = Arc::clone(db.inner());
    let language = prompts::language(editor.persian.load(Ordering::Relaxed));
    background(move || {
        let dialog =
            rfd::FileDialog::new().add_filter("SQLite", &["sqlite", "sqlite3", "db", "db3"]);
        let selected = match action {
            FileAction::Create => dialog
                .set_title(language.create)
                .set_file_name("database.sqlite")
                .save_file(),
            FileAction::Read => dialog
                .set_title(language.read)
                .add_filter("*", &["*"])
                .pick_file(),
            FileAction::Edit => dialog
                .set_title(language.edit)
                .add_filter("*", &["*"])
                .pick_file(),
        };
        let Some(path) = selected else {
            return Ok(None);
        };
        let name = path
            .file_name()
            .ok_or("Invalid database filename")?
            .to_string_lossy()
            .into_owned();
        session.open_sqlite(&path, action)?;
        Ok(Some(name))
    })
    .await
}

#[tauri::command]
async fn open_database(
    db: State<'_, Session>,
    editor: State<'_, EditorState>,
) -> Result<Option<String>, String> {
    choose_sqlite(db, editor, FileAction::Read).await
}
#[tauri::command]
async fn open_writable_sqlite(
    db: State<'_, Session>,
    editor: State<'_, EditorState>,
) -> Result<Option<String>, String> {
    choose_sqlite(db, editor, FileAction::Edit).await
}
#[tauri::command]
async fn create_sqlite(
    db: State<'_, Session>,
    editor: State<'_, EditorState>,
) -> Result<Option<String>, String> {
    choose_sqlite(db, editor, FileAction::Create).await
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
        scripts::smoke_test(folder.path())?;
        let csv = folder.path().join("result.csv");
        save_result(&csv, &result)?;
        if !std::fs::read_to_string(csv)?.contains("علی رضایی") {
            return Err("CSV mismatch".into());
        }
        let path = folder.path().join("آزمون.sqlite");
        db.create_new(&path)?;
        db.execute("CREATE TABLE notes(text TEXT)")?;
        db.execute("INSERT INTO notes VALUES('یادداشت')")?;
        db.commit_transaction()?;
        db.execute("DELETE FROM notes")?;
        db.rollback_transaction()?;
        db.open_read_only(&path)?;
        if db.execute("SELECT text FROM notes")?.rows
            != vec![vec![CellValue::Text("یادداشت".into())]]
            || db.execute("DELETE FROM notes").is_ok()
        {
            return Err("SQLite file transaction mismatch".into());
        }
        db.reset_demo()?;
        return Ok(());
    }
    tauri::Builder::default()
        .manage(Arc::new(Connections::new(db)))
        .manage(EditorState::default())
        .on_window_event(on_window_event)
        .invoke_handler(tauri::generate_handler![
            execute_sql,
            connect_postgres,
            scripts::open_script,
            scripts::save_script,
            inspect_database,
            table_structure,
            list_schemas,
            reset_demo,
            cancel_query,
            open_database,
            open_writable_sqlite,
            create_sqlite,
            set_dirty,
            set_language,
            transaction_active,
            begin_transaction,
            commit_transaction,
            rollback_transaction,
            export_csv
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}
