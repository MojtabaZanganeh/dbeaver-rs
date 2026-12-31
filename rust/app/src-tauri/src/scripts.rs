// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Native SQL script dialogs. The WebView never receives a filesystem path.
use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
    sync::atomic::Ordering,
};

use super::{EditorState, background};

const MAX_SCRIPT_BYTES: usize = 1_048_576;
const SIZE_ERROR: &str = "SQL scripts must be at most 1 MiB.";

#[derive(serde::Serialize)]
pub(crate) struct Script {
    name: String,
    sql: String,
}

struct Labels {
    open: &'static str,
    save: &'static str,
    filter: &'static str,
}

fn labels(editor: &EditorState) -> Labels {
    if editor.persian.load(Ordering::Relaxed) {
        Labels {
            open: "باز کردن اسکریپت SQL",
            save: "ذخیرهٔ اسکریپت SQL",
            filter: "اسکریپت SQL",
        }
    } else {
        Labels {
            open: "Open SQL script",
            save: "Save SQL script",
            filter: "SQL script",
        }
    }
}

#[tauri::command]
pub(crate) async fn open_script(
    editor: tauri::State<'_, EditorState>,
) -> Result<Option<Script>, String> {
    let text = labels(&editor);
    background(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_title(text.open)
            .add_filter(text.filter, &["sql"])
            .pick_file()
        else {
            return Ok(None);
        };
        read_script(&path).map(Some).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub(crate) async fn save_script(
    editor: tauri::State<'_, EditorState>,
    sql: String,
) -> Result<Option<String>, String> {
    let text = labels(&editor);
    background(move || {
        validate_sql(&sql).map_err(|e| e.to_string())?;
        let Some(path) = rfd::FileDialog::new()
            .set_title(text.save)
            .add_filter(text.filter, &["sql"])
            .set_file_name("query.sql")
            .save_file()
        else {
            return Ok(None);
        };
        write_script(&path, &sql)
            .map(Some)
            .map_err(|e| e.to_string())
    })
    .await
}

fn script_name(path: &Path) -> io::Result<String> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("sql"))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a filename ending in .sql.",
        ));
    }
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid SQL script name."))
}

fn validate_sql(sql: &str) -> io::Result<()> {
    if sql.len() > MAX_SCRIPT_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, SIZE_ERROR));
    }
    if sql.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "SQL scripts cannot contain NUL characters.",
        ));
    }
    Ok(())
}

fn read_script(path: &Path) -> io::Result<Script> {
    let name = script_name(path)?;
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a regular SQL script file.",
        ));
    }
    // Bound the read itself even if the file grows after the picker returns.
    let mut bytes = Vec::new();
    file.take((MAX_SCRIPT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_SCRIPT_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, SIZE_ERROR));
    }
    let mut sql = String::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "SQL scripts must use UTF-8 encoding.",
        )
    })?;
    if sql.starts_with('\u{feff}') {
        sql.remove(0);
    }
    validate_sql(&sql)?;
    Ok(Script { name, sql })
}

fn write_script(path: &Path, sql: &str) -> io::Result<String> {
    let name = script_name(path)?;
    validate_sql(sql)?;
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid SQL script destination.",
        )
    })?;
    // Staging in the destination directory permits an atomic replacement on one volume.
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    staged.write_all(sql.as_bytes())?;
    staged.flush()?;
    staged.as_file().sync_all()?;
    staged.persist(path).map_err(|e| e.error)?;
    Ok(name)
}

pub(crate) fn smoke_test(folder: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let scratch = tempfile::tempdir_in(folder)?;
    let path = scratch.path().join("پرس‌وجو.SQL");
    let sql = "-- آزمایش 👋\r\nSELECT 'تهران';\n\r\n";
    let name = write_script(&path, sql)?;
    let opened = read_script(&path)?;
    if opened.name != name || name != "پرس‌وجو.SQL" || opened.sql != sql {
        return Err("SQL script name, text or line endings changed".into());
    }
    std::fs::write(&path, format!("\u{feff}{sql}"))?;
    if read_script(&path)?.sql != sql {
        return Err("UTF-8 BOM was not removed".into());
    }
    std::fs::write(&path, [0xff, 0xfe, 0x41, 0x00])?;
    if read_script(&path).is_ok() {
        return Err("Invalid UTF-8 script accepted".into());
    }
    let oversized = "x".repeat(MAX_SCRIPT_BYTES + 1);
    std::fs::write(&path, &oversized)?;
    if read_script(&path).is_ok() {
        return Err("Oversized SQL script loaded".into());
    }
    write_script(&path, sql)?;
    if write_script(&path, &oversized).is_ok()
        || write_script(&path, "SELECT 1;\0").is_ok()
        || write_script(&path.with_extension("sqlite"), sql).is_ok()
        || std::fs::read(&path)? != sql.as_bytes()
    {
        return Err("Invalid SQL save accepted or prior file changed".into());
    }
    Ok(())
}
