// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! On-demand structure details shared by the SQLite and PostgreSQL adapters.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableStructure {
    pub name: String,
    pub kind: String,
    pub sql: Option<String>,
    pub columns: Vec<ColumnDetail>,
    pub indexes: Vec<IndexDetail>,
    pub foreign_keys: Vec<ForeignKeyDetail>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnDetail {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    /// One based, zero for a column outside the primary key.
    pub primary_key_position: u32,
    /// None indicates no DEFAULT clause; DEFAULT NULL is represented as SQL text.
    pub default_sql: Option<String>,
    /// 0 = ordinary, 1 = hidden virtual-table field, 2/3 = virtual/stored generated.
    pub hidden: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexDetail {
    pub name: String,
    pub unique: bool,
    /// c (explicit index), pk (primary key), or u (unique constraint).
    pub origin: String,
    pub partial: bool,
    /// Includes expressions and predicates; implicit indexes have no standalone DDL.
    pub sql: Option<String>,
    pub terms: Vec<IndexTerm>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexTerm {
    /// Expression terms have no column name. Their SQL is in IndexDetail::sql.
    pub column: Option<String>,
    /// None for access methods that do not order their keys (for example hash).
    pub descending: Option<bool>,
    pub collation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForeignKeyDetail {
    pub id: u32,
    /// Zero-based position within a possibly composite foreign key.
    pub position: u32,
    pub column: String,
    pub target_table: String,
    /// None references the corresponding primary key column implicitly.
    pub target_column: Option<String>,
    pub on_update: String,
    pub on_delete: String,
    /// False for a column outside PostgreSQL's SET NULL/DEFAULT target subset.
    pub delete_applies: bool,
    /// Exact server constraint definition when available.
    pub definition_sql: Option<String>,
}
