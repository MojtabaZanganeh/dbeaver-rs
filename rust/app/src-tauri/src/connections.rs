// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! One active connection. Queries and cancellation can share a session, but a
//! switch must acquire exclusive access and cannot discard a pending transaction.
use std::{
    path::Path,
    sync::{RwLock, RwLockReadGuard},
};
use workbench_core::{Database, DbError, QueryResult, TableInfo, TableStructure};
use workbench_postgres::{ConnectOptions, PostgresSession};
use workbench_types::SchemaList;

enum Engine {
    Sqlite(Database),
    Postgres(Box<PostgresSession>),
}

pub struct Connections(RwLock<Engine>);
const BUSY: &str = "The connection is busy. Finish the current operation before switching.";

impl Connections {
    pub fn new(db: Database) -> Self {
        Self(RwLock::new(Engine::Sqlite(db)))
    }
    fn current(&self) -> Result<RwLockReadGuard<'_, Engine>, String> {
        self.0.try_read().map_err(|_| BUSY.into())
    }
    pub fn execute(&self, sql: &str, schema: Option<&str>) -> Result<QueryResult, String> {
        match &*self.current()? {
            Engine::Sqlite(db) => db.execute(sql).map_err(|e| e.to_string()),
            Engine::Postgres(db) => db.execute_in(sql, schema).map_err(|e| e.to_string()),
        }
    }
    pub fn inspect(&self, schema: Option<&str>) -> Result<Vec<TableInfo>, String> {
        match &*self.current()? {
            Engine::Sqlite(db) => db.inspect().map_err(|e| e.to_string()),
            Engine::Postgres(db) => db.inspect_in(schema).map_err(|e| e.to_string()),
        }
    }
    pub fn schemas(&self) -> Result<SchemaList, String> {
        match &*self.current()? {
            Engine::Postgres(db) => db.schemas().map_err(|e| e.to_string()),
            Engine::Sqlite(_) => Err("Schema selection requires a PostgreSQL connection.".into()),
        }
    }
    pub fn cancel_query(&self) -> Result<(), String> {
        match &*self.current()? {
            Engine::Sqlite(db) => db.cancel_query().map_err(|e| e.to_string()),
            Engine::Postgres(db) => db.cancel_query().map_err(|e| e.to_string()),
        }
    }
    pub fn structure(&self, name: &str, schema: Option<&str>) -> Result<TableStructure, String> {
        match &*self.current()? {
            Engine::Sqlite(db) => db.structure(name).map_err(|e| e.to_string()),
            Engine::Postgres(db) => db.structure_in(name, schema).map_err(|e| e.to_string()),
        }
    }
    pub fn transaction_active(&self) -> Result<bool, String> {
        match &*self.current()? {
            Engine::Sqlite(db) => db.transaction_active().map_err(|e| e.to_string()),
            Engine::Postgres(_) => Ok(false),
        }
    }
    pub fn transaction(&self, op: fn(&Database) -> Result<(), DbError>) -> Result<(), String> {
        match &*self.current()? {
            Engine::Sqlite(db) => op(db).map_err(|e| e.to_string()),
            Engine::Postgres(_) => Err(DbError::ReadOnly.to_string()),
        }
    }
    fn replace(&self, open: impl FnOnce() -> Result<Engine, String>) -> Result<(), String> {
        let mut current = self.0.try_write().map_err(|_| BUSY.to_owned())?;
        if let Engine::Sqlite(db) = &*current
            && db.transaction_active().map_err(|e| e.to_string())?
        {
            return Err(DbError::TransactionActive.to_string());
        }
        *current = open()?;
        Ok(())
    }
    pub fn reset_demo(&self) -> Result<(), String> {
        self.replace(|| {
            Database::demo()
                .map(Engine::Sqlite)
                .map_err(|e| e.to_string())
        })
    }
    pub fn open_sqlite(&self, path: &Path, action: super::FileAction) -> Result<(), String> {
        self.replace(|| {
            let db = Database::demo().map_err(|e| e.to_string())?;
            match action {
                super::FileAction::Read => db.open_read_only(path),
                super::FileAction::Edit => db.open_writable(path),
                super::FileAction::Create => db.create_new(path),
            }
            .map_err(|e| e.to_string())?;
            Ok(Engine::Sqlite(db))
        })
    }
    pub fn postgres(&self, options: ConnectOptions) -> Result<(), String> {
        self.replace(|| {
            PostgresSession::connect(options)
                .map(Box::new)
                .map(Engine::Postgres)
                .map_err(|e| e.to_string())
        })
    }
}
