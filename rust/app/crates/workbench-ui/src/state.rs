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
const LANGUAGE_KEY: &str = "rs.language";
const THEME_KEY: &str = "rs.theme";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Query,
    Inspect,
    File,
    Export,
}

#[derive(Clone)]
pub struct Tab {
    pub id: usize,
    pub title: Option<String>,
    pub sql: String,
    pub edited: bool,
    pub result: Option<Arc<QueryResult>>,
    pub error: Option<String>,
}
impl Tab {
    fn new(id: usize, title: Option<String>, sql: String) -> Self {
        Self {
            id,
            title,
            sql,
            edited: false,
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
        s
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
                t.edited |= t.sql != sql;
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
        if self.tabs.with_untracked(|tabs| tabs[index].edited) && !self.ask(m::CLOSE_PROMPT) {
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
        self.busy.set(Some(Job::Query));
        let i = self.active.get_untracked();
        self.tabs.update(|tabs| {
            tabs[i].result = None;
            tabs[i].error = None;
        });
        spawn_local(async move {
            match bridge::execute(&sql).await {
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
            self.read_schema().await;
            self.busy.set(None);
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
    async fn read_schema(self) {
        match bridge::inspect().await {
            Ok(tables) => self.tables.set(tables),
            Err(e) => self.alert.set(Some(e)),
        }
    }
    pub fn refresh(self) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.alert.set(None);
        self.busy.set(Some(Job::Inspect));
        spawn_local(async move {
            self.read_schema().await;
            self.busy.set(None);
        });
    }
    pub fn change_database(self, open_file: bool) {
        if self.busy.get_untracked().is_some() {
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
            let opened = if open_file {
                bridge::open().await
            } else {
                bridge::reset().await.map(|()| None)
            };
            self.busy.set(None);
            match opened {
                Ok(None) if open_file => (),
                Ok(filename) => {
                    self.filename.set(filename);
                    self.changed.set(false);
                    self.objects.set(String::new());
                    self.tables.set(vec![]);
                    self.tabs.update(|tabs| {
                        for t in tabs {
                            t.result = None;
                            t.error = None;
                        }
                    });
                    self.add(None, if open_file { SCHEMA } else { CUSTOMERS }.into());
                    self.run(false);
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
