//! Wire types shared by the native model and WebAssembly UI.
mod compare;
mod structure;

pub use compare::compare_cells;
use serde::{Deserialize, Serialize};
pub use structure::*;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum CellValue {
    Null,
    Integer(String),
    Real(String),
    Text(String),
    Blob(String),
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<CellValue>>,
    pub rows_affected: u64,
    pub elapsed_ms: u64,
    pub truncated: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub primary_key: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// Bounded user-schema navigator. None preserves the server's configured search path.
pub struct SchemaList {
    pub names: Vec<String>,
    pub active: Option<String>,
    pub truncated: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableInfo {
    pub name: String,
    pub kind: String,
    pub columns: Vec<ColumnInfo>,
}
