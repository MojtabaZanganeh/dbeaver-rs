// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Only serializable application data crosses the WebView boundary.
use serde::{Serialize, de::DeserializeOwned};
use wasm_bindgen::prelude::*;
use workbench_types::{QueryResult, TableInfo};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"], js_name = invoke)]
    async fn invoke(command: &str, args: JsValue) -> Result<JsValue, JsValue>;
}

#[derive(Serialize)]
struct Execute<'a> {
    sql: &'a str,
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
        return Err("Open the installed desktop app to use SQLite.".into());
    }
    let payload = args
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| e.to_string())?;
    let response = invoke(command, payload)
        .await
        .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
    serde_wasm_bindgen::from_value(response).map_err(|e| e.to_string())
}

pub async fn execute(sql: &str) -> Result<QueryResult, String> {
    call("execute_sql", Execute { sql }).await
}
pub async fn inspect() -> Result<Vec<TableInfo>, String> {
    call("inspect_database", Empty {}).await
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
