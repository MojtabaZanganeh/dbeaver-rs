// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
use crate::{bridge, messages as m};
use leptos::prelude::*;
use std::sync::Arc;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use workbench_types::{QueryResult, TableInfo};

const CUSTOMERS: &str = "SELECT id, name, city, plan, status, revenue_cents\nFROM customers\nORDER BY revenue_cents DESC;";
const SUMMARY: &str =
    "SELECT name, city, orders, total_cents\nFROM customer_summary\nORDER BY orders DESC;";
const SCHEMA: &str =
    "SELECT name, type\nFROM sqlite_schema\nWHERE type IN ('table', 'view')\nORDER BY name;";
const POSTGRES_START: &str = "SELECT current_database() AS database_name,\n       current_schema() AS schema_name,\n       current_user AS user_name;";
const LANGUAGE_KEY: &str = "rs.language";
const THEME_KEY: &str = "rs.theme";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Query,
    Inspect,
    File,
    Export,
    Transaction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConnectionAction {
    Sample,
    Open,
    Create,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Transaction {
    Begin,
    Commit,
    Rollback,
}

#[derive(Clone)]
pub struct Tab {
    pub id: usize,
    pub title: Option<String>,
    pub sql: String,
    initial_sql: String,
    use_crlf: bool,
    pub result: Option<Arc<QueryResult>>,
    pub error: Option<String>,
}
impl Tab {
    fn new(id: usize, title: Option<String>, sql: String) -> Self {
        // A native textarea normalizes line endings to LF. Keep uniform Windows files
        // stable on save while selection offsets remain those of the editable buffer.
        let use_crlf = sql.contains("\r\n") && !sql.replace("\r\n", "").contains(['\r', '\n']);
        let sql = if sql.contains('\r') {
            sql.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            sql
        };
        Self {
            use_crlf,
            id,
            title,
            initial_sql: sql.clone(),
            sql,
            result: None,
            error: None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Workspace {
    pub fa: RwSignal<bool>,
    pub dark: RwSignal<bool>,
    pub filename: RwSignal<Option<String>>,
    pub writable: RwSignal<bool>,
    pub postgres: RwSignal<bool>,
    pub schema: RwSignal<Option<String>>,
    pub schemas: RwSignal<Vec<String>>,
    pub default_schema: RwSignal<Option<String>>,
    pub schemas_truncated: RwSignal<bool>,
    pub generation: RwSignal<u64>,
    schema_list_loaded: RwSignal<bool>,
    pub structure: RwSignal<Option<String>>,
    pub transaction: RwSignal<Option<bool>>,
    pub notice: RwSignal<Option<m::Label>>,
    before_transaction: RwSignal<bool>,
    pub tabs: RwSignal<Vec<Tab>>,
    pub active: RwSignal<usize>,
    pub draft: RwSignal<String>,
    pub tables: RwSignal<Vec<TableInfo>>,
    pub objects: RwSignal<String>,
    pub filter: RwSignal<String>,
    pub page: RwSignal<usize>,
    pub selected: RwSignal<Option<usize>>,
    pub busy: RwSignal<Option<Job>>,
    pub alert: RwSignal<Option<String>>,
    pub exported: RwSignal<bool>,
    pub navigator: RwSignal<bool>,
    pub inspector: RwSignal<bool>,
    next_id: RwSignal<usize>,
    changed: RwSignal<bool>,
}

fn preferences() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
fn saved(key: &str) -> Option<String> {
    preferences()?.get_item(key).ok().flatten()
}
fn confirm(msg: &str) -> bool {
    web_sys::window()
        .and_then(|w| w.confirm_with_message(msg).ok())
        .unwrap_or(false)
}

impl Workspace {
    pub fn new() -> Self {
        let s = Self {
            fa: RwSignal::new(saved(LANGUAGE_KEY).as_deref() == Some("fa")),
            dark: RwSignal::new(saved(THEME_KEY).as_deref() != Some("light")),
            filename: RwSignal::new(None),
            writable: RwSignal::new(false),
            postgres: RwSignal::new(false),
            schema: RwSignal::new(None),
            schemas: RwSignal::new(vec![]),
            default_schema: RwSignal::new(None),
            schemas_truncated: RwSignal::new(false),
            generation: RwSignal::new(0),
            schema_list_loaded: RwSignal::new(false),
            structure: RwSignal::new(None),
            transaction: RwSignal::new(None),
            notice: RwSignal::new(None),
            before_transaction: RwSignal::new(false),
            tabs: RwSignal::new(vec![
                Tab::new(1, None, CUSTOMERS.into()),
                Tab::new(2, None, SUMMARY.into()),
            ]),
            active: RwSignal::new(0),
            draft: RwSignal::new(CUSTOMERS.into()),
            tables: RwSignal::new(vec![]),
            objects: RwSignal::new(String::new()),
            filter: RwSignal::new(String::new()),
            page: RwSignal::new(0),
            selected: RwSignal::new(None),
            busy: RwSignal::new(None),
            alert: RwSignal::new(None),
            exported: RwSignal::new(false),
            navigator: RwSignal::new(true),
            inspector: RwSignal::new(true),
            next_id: RwSignal::new(3),
            changed: RwSignal::new(false),
        };
        s.apply_preferences();
        s.sync_language();
        s.watch_drafts();
        s
    }
    // Keep the native close warning in sync without sending any SQL or per-keystroke traffic.
    fn watch_drafts(self) {
        let dirty = Memo::new(move |_| {
            let active = self.active.get();
            self.tabs.with(|tabs| {
                tabs.iter().enumerate().any(|(i, tab)| {
                    if i == active {
                        self.draft.with(|draft| draft != &tab.initial_sql)
                    } else {
                        tab.sql != tab.initial_sql
                    }
                })
            })
        });
        Effect::new(move |_| {
            let changed = dirty.get();
            spawn_local(async move {
                if let Err(error) = bridge::set_dirty(changed).await {
                    self.alert.set(Some(error));
                }
            });
        });
    }
    pub fn sync_language(self) {
        let lang = if self.fa.get_untracked() { "fa" } else { "en" };
        spawn_local(async move {
            if let Err(error) = bridge::set_language(lang).await {
                self.alert.set(Some(error));
            }
        });
    }
    pub fn apply_preferences(self) {
        let fa = self.fa.get_untracked();
        let theme = if self.dark.get_untracked() {
            "dark"
        } else {
            "light"
        };
        let lang = if fa { "fa" } else { "en" };
        if let Some(doc) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = doc.set_attribute("lang", lang);
            let _ = doc.set_attribute("dir", if fa { "rtl" } else { "ltr" });
            let _ = doc.set_attribute("data-theme", theme);
        }
        if let Some(store) = preferences() {
            let _ = store.set_item(THEME_KEY, theme);
            let _ = store.set_item(LANGUAGE_KEY, lang);
        }
    }
    pub fn label(self, key: m::Label) -> &'static str {
        if self.fa.get() { key.1 } else { key.0 }
    }
    pub fn tr(self, key: m::Label) -> impl Fn() -> &'static str + Copy {
        move || self.label(key)
    }
    fn ask(self, key: m::Label) -> bool {
        confirm(if self.fa.get_untracked() {
            key.1
        } else {
            key.0
        })
    }
    pub fn file(self) -> bool {
        self.filename.with(Option::is_some)
    }
    pub fn engine(self) -> &'static str {
        if self.postgres.get() {
            "PostgreSQL"
        } else {
            "SQLite"
        }
    }
    pub fn mode(self) -> m::Label {
        if self.writable.get() {
            m::WRITABLE
        } else if self.file() {
            m::READ_ONLY
        } else {
            m::IN_MEMORY
        }
    }
    pub fn switch_locked(self) -> bool {
        self.locked() || self.transaction.get() != Some(false)
    }
    pub fn name(self) -> String {
        self.filename
            .get()
            .unwrap_or_else(|| self.label(m::DEMO).into())
    }
    pub fn locked(self) -> bool {
        self.busy.with(Option::is_some)
    }
    pub fn result(self) -> Option<Arc<QueryResult>> {
        self.tabs.with(|tabs| {
            tabs.get(self.active.get())
                .and_then(|tab| tab.result.clone())
        })
    }
    pub fn error(self) -> Option<String> {
        self.tabs.with(|tabs| {
            tabs.get(self.active.get())
                .and_then(|tab| tab.error.clone())
        })
    }
    fn clear_grid(self) {
        self.filter.set(String::new());
        self.page.set(0);
        self.selected.set(None);
        self.exported.set(false);
    }
    fn save_draft(self) {
        let i = self.active.get_untracked();
        let sql = self.draft.get_untracked();
        self.tabs.update(|tabs| {
            if let Some(t) = tabs.get_mut(i) {
                t.sql = sql;
            }
        });
    }
    fn activate(self, index: usize) {
        if let Some(sql) = self
            .tabs
            .with_untracked(|tabs| tabs.get(index).map(|t| t.sql.clone()))
        {
            self.active.set(index);
            self.draft.set(sql);
            self.clear_grid();
        }
    }
    pub fn switch(self, index: usize) {
        if self.busy.get_untracked().is_some() || self.active.get_untracked() == index {
            return;
        }
        self.save_draft();
        self.activate(index);
    }
    pub fn close(self, index: usize) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.save_draft();
        let n = self.tabs.with_untracked(Vec::len);
        if n <= 1 || index >= n {
            return;
        }
        if self
            .tabs
            .with_untracked(|tabs| tabs[index].sql != tabs[index].initial_sql)
            && !self.ask(m::CLOSE_PROMPT)
        {
            return;
        }
        let active = self.active.get_untracked();
        self.tabs.update(|tabs| {
            tabs.remove(index);
        });
        self.activate(if index < active {
            active - 1
        } else {
            active.min(n - 2)
        });
    }
    pub fn add(self, title: Option<String>, sql: String) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.save_draft();
        let id = self.next_id.get_untracked();
        self.next_id.set(id + 1);
        self.tabs.update(|tabs| tabs.push(Tab::new(id, title, sql)));
        self.activate(self.tabs.with_untracked(Vec::len) - 1);
    }
    pub fn modified(self, index: usize) -> bool {
        self.tabs.with(|tabs| {
            tabs.get(index).is_some_and(|tab| {
                if self.active.get() == index {
                    self.draft.with(|draft| draft != &tab.initial_sql)
                } else {
                    tab.sql != tab.initial_sql
                }
            })
        })
    }
    pub fn open_script(self) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.alert.set(None);
        self.notice.set(None);
        self.busy.set(Some(Job::File));
        spawn_local(async move {
            let opened = bridge::open_script().await;
            self.busy.set(None);
            match opened {
                Ok(Some(script)) => self.add(Some(script.name), script.sql),
                Ok(None) => (),
                Err(error) => self.alert.set(Some(error)),
            }
        });
    }
    pub fn save_script(self) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.alert.set(None);
        self.exported.set(false);
        self.notice.set(None);
        self.busy.set(Some(Job::File));
        let index = self.active.get_untracked();
        let sql = self.draft.get_untracked();
        let crlf = self.tabs.with_untracked(|tabs| tabs[index].use_crlf);
        spawn_local(async move {
            let output = if crlf {
                std::borrow::Cow::Owned(sql.replace('\n', "\r\n"))
            } else {
                std::borrow::Cow::Borrowed(sql.as_str())
            };
            match bridge::save_script(&output).await {
                Ok(Some(name)) => {
                    // The user can keep editing while the native picker is open.
                    // Only the exact snapshot written to disk becomes the clean baseline.
                    self.tabs.update(|tabs| {
                        if let Some(tab) = tabs.get_mut(index) {
                            tab.title = Some(name);
                            tab.initial_sql = sql;
                            tab.sql = self.draft.get_untracked();
                        }
                    });
                    self.notice.set(Some(m::SCRIPT_SAVED));
                }
                Ok(None) => (),
                Err(error) => self.alert.set(Some(error)),
            }
            self.busy.set(None);
        });
    }
    pub fn preview(self, name: String) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        let sql = format!(
            "SELECT *\nFROM \"{}\"\nLIMIT 100;",
            name.replace('"', "\"\"")
        );
        self.add(Some(name), sql);
        self.run(false);
    }
    pub fn run(self, use_selection: bool) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        let sql = if use_selection { selection() } else { None }
            .unwrap_or_else(|| self.draft.get_untracked());
        if sql.trim().is_empty() {
            return;
        }
        self.save_draft();
        self.clear_grid();
        self.alert.set(None);
        self.notice.set(None);
        let changed_before = self.changed.get_untracked();
        let schema = self.schema.get_untracked();
        let ticket = self.generation.get_untracked();
        let refresh_schemas =
            self.postgres.get_untracked() && !self.schema_list_loaded.get_untracked();
        self.busy.set(Some(Job::Query));
        let i = self.active.get_untracked();
        self.tabs.update(|tabs| {
            tabs[i].result = None;
            tabs[i].error = None;
        });
        spawn_local(async move {
            // The query and its metadata refresh share the exact context captured above.
            let response = bridge::execute(&sql, schema.as_deref()).await;
            if !self.current_generation(ticket) {
                return;
            }
            match response {
                Ok(result) => {
                    if result.rows_affected > 0 || result.columns.is_empty() {
                        self.changed.set(true);
                    }
                    if !result.rows.is_empty() {
                        self.selected.set(Some(0));
                    }
                    self.tabs
                        .update(|tabs| tabs[i].result = Some(Arc::new(result)));
                }
                Err(message) => self.tabs.update(|tabs| tabs[i].error = Some(message)),
            }
            self.busy.set(Some(Job::Inspect));
            if self.transaction.get_untracked() == Some(false) {
                self.before_transaction.set(changed_before);
            }
            self.read_schema(schema, ticket, refresh_schemas).await;
            if self.current_generation(ticket) {
                self.busy.set(None);
            }
        });
    }
    pub fn cancel(self) {
        if self.busy.get_untracked() != Some(Job::Query) {
            return;
        }
        spawn_local(async move {
            if let Err(e) = bridge::cancel().await {
                self.alert.set(Some(e));
            }
        });
    }
    fn current_generation(self, ticket: u64) -> bool {
        self.generation.try_get_untracked() == Some(ticket)
    }
    async fn read_schema(self, schema: Option<String>, ticket: u64, refresh_schemas: bool) {
        // Failed SQL may leave the transaction open or cause SQLite to roll it back.
        // Never infer this from the text of the statement or the last successful action.
        let state = if self.postgres.get_untracked() {
            // PostgreSQL executes each SELECT in an isolated read-only transaction.
            Ok(false)
        } else {
            bridge::transaction_active().await
        };
        if !self.current_generation(ticket) {
            return;
        }
        match state {
            Ok(active) => self.transaction.set(Some(active)),
            Err(error) => {
                self.transaction.set(None);
                self.alert.set(Some(error));
            }
        }
        let metadata = bridge::inspect(schema.as_deref()).await;
        if !self.current_generation(ticket) {
            return;
        }
        match metadata {
            Ok(tables) => self.tables.set(tables),
            Err(error) => {
                // Keep the committed PostgreSQL selection and its last metadata on failure.
                // An inaccessible schema must never fall back to public.
                if !self.postgres.get_untracked() {
                    self.tables.set(vec![]);
                }
                if self.alert.with_untracked(Option::is_none) {
                    self.alert.set(Some(error));
                }
            }
        }
        if refresh_schemas && self.postgres.get_untracked() {
            let response = bridge::schemas().await;
            if !self.current_generation(ticket) {
                return;
            }
            // Retry failed discovery through Refresh, rather than after every query.
            self.schema_list_loaded.set(true);
            match response {
                Ok(list) => {
                    self.schemas.set(list.names);
                    self.default_schema.set(list.active);
                    self.schemas_truncated.set(list.truncated);
                }
                Err(error) => {
                    if self.alert.with_untracked(Option::is_none) {
                        self.alert.set(Some(error));
                    }
                }
            }
        }
    }
    pub fn change_schema(self, candidate: Option<String>) {
        if self.busy.get_untracked().is_some()
            || !self.postgres.get_untracked()
            || self.schema.get_untracked() == candidate
        {
            return;
        }
        self.alert.set(None);
        self.notice.set(None);
        self.busy.set(Some(Job::Inspect));
        let ticket = self.generation.get_untracked();
        spawn_local(async move {
            let response = bridge::inspect(candidate.as_deref()).await;
            if !self.current_generation(ticket) {
                return;
            }
            match response {
                Ok(tables) => {
                    self.generation
                        .update(|value| *value = value.wrapping_add(1));
                    self.schema.set(candidate);
                    self.tables.set(tables);
                    self.structure.set(None);
                    self.clear_results();
                }
                Err(error) => self.alert.set(Some(error)),
            }
            self.busy.set(None);
        });
    }
    pub fn transact(self, action: Transaction) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        let active = self.transaction.get_untracked();
        if active != Some(action != Transaction::Begin) {
            return;
        }
        if action == Transaction::Begin
            && self.filename.with_untracked(Option::is_some)
            && !self.writable.get_untracked()
        {
            return;
        }
        self.busy.set(Some(Job::Transaction));
        self.alert.set(None);
        self.exported.set(false);
        self.notice.set(None);
        let schema = self.schema.get_untracked();
        let ticket = self.generation.get_untracked();
        spawn_local(async move {
            let result = match action {
                Transaction::Begin => bridge::begin().await,
                Transaction::Commit => bridge::commit().await,
                Transaction::Rollback => bridge::rollback().await,
            };
            match result {
                Ok(()) => match action {
                    Transaction::Begin => self.before_transaction.set(self.changed.get_untracked()),
                    Transaction::Commit => self.notice.set(Some(m::COMMITTED)),
                    Transaction::Rollback => {
                        self.changed.set(self.before_transaction.get_untracked());
                        self.clear_results();
                        self.notice.set(Some(m::ROLLED_BACK));
                    }
                },
                Err(error) => self.alert.set(Some(error)),
            }
            self.read_schema(schema, ticket, false).await;
            if self.current_generation(ticket) {
                self.busy.set(None);
            }
        });
    }
    fn clear_results(self) {
        self.clear_grid();
        self.tabs.update(|tabs| {
            for tab in tabs {
                tab.result = None;
                tab.error = None;
            }
        });
    }
    pub fn refresh(self) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.alert.set(None);
        self.busy.set(Some(Job::Inspect));
        let schema = self.schema.get_untracked();
        let ticket = self.generation.get_untracked();
        let refresh_schemas = self.postgres.get_untracked();
        spawn_local(async move {
            self.read_schema(schema, ticket, refresh_schemas).await;
            if self.current_generation(ticket) {
                self.busy.set(None);
            }
        });
    }
    pub fn can_connect_postgres(self) -> bool {
        if self.busy.get_untracked().is_some() || self.transaction.get_untracked() != Some(false) {
            return false;
        }
        self.filename.with_untracked(Option::is_some)
            || !self.changed.get_untracked()
            || self.ask(m::PG_PROMPT)
    }
    pub fn select_postgres(self, label: String) {
        self.select_connection(Some(label), false, true, POSTGRES_START);
    }
    fn select_connection(self, label: Option<String>, writable: bool, postgres: bool, query: &str) {
        self.generation
            .update(|value| *value = value.wrapping_add(1));
        self.schema.set(None);
        self.schemas.set(vec![]);
        self.default_schema.set(None);
        self.schemas_truncated.set(false);
        self.schema_list_loaded.set(false);
        self.structure.set(None);
        self.alert.set(None);
        self.filename.set(label);
        self.postgres.set(postgres);
        self.writable.set(writable);
        self.transaction
            .set(if postgres { Some(false) } else { None });
        self.before_transaction.set(false);
        self.changed.set(false);
        self.objects.set(String::new());
        self.tables.set(vec![]);
        self.clear_results();
        self.add(None, query.into());
        self.run(false);
    }
    pub fn change_database(self, action: ConnectionAction) {
        let open_file = action != ConnectionAction::Sample;
        if self.busy.get_untracked().is_some() || self.transaction.get_untracked() != Some(false) {
            return;
        }
        if self.filename.with_untracked(Option::is_none)
            && self.changed.get_untracked()
            && !self.ask(if open_file {
                m::OPEN_PROMPT
            } else {
                m::RESET_PROMPT
            })
        {
            return;
        }
        self.alert.set(None);
        self.busy.set(Some(Job::File));
        spawn_local(async move {
            let opened = match action {
                ConnectionAction::Sample => bridge::reset().await.map(|()| None),
                ConnectionAction::Open => bridge::open().await,
                ConnectionAction::Edit => bridge::open_writable().await,
                ConnectionAction::Create => bridge::create_sqlite().await,
            };
            self.busy.set(None);
            match opened {
                Ok(None) if open_file => (),
                Ok(filename) => {
                    self.select_connection(
                        filename,
                        matches!(action, ConnectionAction::Create | ConnectionAction::Edit),
                        false,
                        if open_file { SCHEMA } else { CUSTOMERS },
                    );
                }
                Err(e) => self.alert.set(Some(e)),
            }
        });
    }
    pub fn export(self) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        let Some(result) = self
            .tabs
            .with_untracked(|tabs| tabs[self.active.get_untracked()].result.clone())
        else {
            return;
        };
        if result.truncated || result.columns.is_empty() {
            return;
        }
        self.alert.set(None);
        self.exported.set(false);
        self.notice.set(None);
        self.busy.set(Some(Job::Export));
        spawn_local(async move {
            match bridge::export(&result).await {
                Ok(saved) => self.exported.set(saved),
                Err(e) => self.alert.set(Some(e)),
            }
            self.busy.set(None);
        });
    }
}

// WebView selection offsets count UTF-16 code units, including both halves of emoji.
fn selection() -> Option<String> {
    let editor = web_sys::window()?
        .document()?
        .get_element_by_id("sql-editor")?
        .dyn_into::<web_sys::HtmlTextAreaElement>()
        .ok()?;
    let start = editor.selection_start().ok()?? as usize;
    let end = editor.selection_end().ok()?? as usize;
    if end <= start {
        return None;
    }
    let chars = editor
        .value()
        .encode_utf16()
        .skip(start)
        .take(end - start)
        .collect::<Vec<_>>();
    Some(String::from_utf16_lossy(&chars))
}
