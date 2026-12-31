// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Only serializable application data crosses the WebView boundary.
use serde::{Serialize, de::DeserializeOwned};
use wasm_bindgen::prelude::*;
use workbench_types::{QueryResult, SchemaList, TableInfo};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"], js_name = invoke)]
    async fn invoke(command: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

#[derive(Serialize)]
struct Sql<'a> {
    sql: &'a str,
}
#[derive(Serialize)]
struct Execute<'a> {
    sql: &'a str,
    schema: Option<&'a str>,
}
#[derive(Serialize)]
struct Schema<'a> {
    schema: Option<&'a str>,
}
#[derive(Serialize)]
struct Export<'a> {
    result: &'a QueryResult,
}
#[derive(Serialize)]
struct Empty {}

async fn call<T: DeserializeOwned>(command: &str, args: impl Serialize) -> Result<T, String> {
    let window = web_sys::window().ok_or("Window unavailable")?;
    if !js_sys::Reflect::has(&window, &"__TAURI__".into()).unwrap_or(false) {
        return Err("Open the installed desktop app to use database commands.".into());
    }
    let payload = args
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| e.to_string())?;
    drop(args);
    let response = invoke(command, payload)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    serde_wasm_bindgen::from_value(response).map_err(|e| e.to_string())
}

pub async fn execute(sql: &str, schema: Option<&str>) -> Result<QueryResult, String> {
    call("execute_sql", Execute { sql, schema }).await
}
pub async fn inspect(schema: Option<&str>) -> Result<Vec<TableInfo>, String> {
    call("inspect_database", Schema { schema }).await
}
pub async fn schemas() -> Result<SchemaList, String> {
    call("list_schemas", Empty {}).await
}
#[derive(Serialize)]
struct Structure<'a> {
    name: String,
    schema: Option<&'a str>,
}
pub async fn structure(
    name: String,
    schema: Option<&str>,
) -> Result<workbench_types::TableStructure, String> {
    call("table_structure", Structure { name, schema }).await
}
pub async fn cancel() -> Result<(), String> {
    call("cancel_query", Empty {}).await
}
pub async fn reset() -> Result<(), String> {
    call("reset_demo", Empty {}).await
}
pub async fn open() -> Result<Option<String>, String> {
    call("open_database", Empty {}).await
}
pub async fn export(result: &QueryResult) -> Result<bool, String> {
    call("export_csv", Export { result }).await
}

#[derive(Serialize)]
struct Language<'a> {
    language: &'a str,
}

pub async fn set_language(language: &str) -> Result<(), String> {
    call("set_language", Language { language }).await
}
pub async fn create_sqlite() -> Result<Option<String>, String> {
    call("create_sqlite", Empty {}).await
}
pub async fn open_writable() -> Result<Option<String>, String> {
    call("open_writable_sqlite", Empty {}).await
}
pub async fn transaction_active() -> Result<bool, String> {
    call("transaction_active", Empty {}).await
}
pub async fn begin() -> Result<(), String> {
    call("begin_transaction", Empty {}).await
}
pub async fn commit() -> Result<(), String> {
    call("commit_transaction", Empty {}).await
}
pub async fn rollback() -> Result<(), String> {
    call("rollback_transaction", Empty {}).await
}

#[derive(Serialize)]
struct Dirty {
    dirty: bool,
}

pub async fn set_dirty(dirty: bool) -> Result<(), String> {
    call("set_dirty", Dirty { dirty }).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostgresConnection {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password: String,
    pub allow_plain_loopback: bool,
}

// Avoid retaining a raw driver diagnostic in UI state. It could include connection details.
pub async fn connect_postgres(connection: PostgresConnection) -> Result<String, ()> {
    call("connect_postgres", connection).await.map_err(|_| ())
}

#[derive(serde::Deserialize)]
pub struct Script {
    pub name: String,
    pub sql: String,
}

pub async fn open_script() -> Result<Option<Script>, String> {
    call("open_script", Empty {}).await
}
pub async fn save_script(sql: &str) -> Result<Option<String>, String> {
    call("save_script", Sql { sql }).await
}
