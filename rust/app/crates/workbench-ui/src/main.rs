// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
#![recursion_limit = "512"]
mod bridge;
mod grid;
mod messages;
mod postgres;
mod schema;
mod state;
mod structure;
mod syntax;

use crate::{
    grid::Results,
    messages as m,
    state::{ConnectionAction, Job, Transaction, Workspace},
};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use workbench_types::TableInfo;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

#[component]
fn Icon(name: &'static str) -> impl IntoView {
    let d = match name {
        "database" => {
            "M4 6a8 3 0 1 0 16 0 8 3 0 1 0-16 0M4 6v12a8 3 0 0 0 16 0V6M4 12a8 3 0 0 0 16 0"
        }
        "confirm" => "m4 12 5 5L20 6",
        "undo" => "M9 5 3 11l6 6m-6-6h10a7 7 0 0 1 7 7",
        "save" => "M4 3h12l5 5v13H3V3h1M7 3v6h9V3M7 21v-8h10v8",
        "write" => "M14 5l5 5M4 20l5-1L21 7l-5-5L4 14z",
        "down" => "m5 9 7 7 7-7",
        "file" => "M3 19V5a1 1 0 0 1 1-1h6l2 3h7a1 1 0 0 1 1 1v3M3 19l3-8h16l-3 8H3Z",
        "sun" => {
            "M8 12a4 4 0 1 0 8 0 4 4 0 1 0-8 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"
        }
        "moon" => "M20.5 14.7A9 9 0 0 1 9.3 3.5a9 9 0 1 0 11.2 11.2Z",
        "language" => "M2 5h12m-6-3v3M4 8q3 6 8 8M12 5Q10 14 3 17m10 4 4.5-12L22 21m-7.5-4h6",
        "panel" => "M3 4h18v16H3zM9 4v16",
        "refresh" => "M20 10a8 8 0 0 0-14-3L4 10m0-6v6h6m-6 4a8 8 0 0 0 14 3l2-3m0 6v-6h-6",
        "search" => "M3 10a7 7 0 1 0 14 0 7 7 0 1 0-14 0m12 5 6 6",
        "table" => "M3 4h18v16H3zM3 9h18M3 14h18M10 9v11",
        "view" => "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12Zm7 0a3 3 0 1 0 6 0 3 3 0 1 0-6 0",
        "code" => "m8 6-6 6 6 6m8-12 6 6-6 6m-3-15-2 18",
        "add" => "M5 12h14M12 5v14",
        "close" => "m6 6 12 12M6 18 18 6",
        "run" => "M6 4v16l14-8Z",
        "stop" => "M5 5h14v14H5z",
        "export" => "M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
        "details" => "M3 4h18v16H3zM15 4v16M6 8h5M6 12h5",
        "key" => "M3 8a5 5 0 1 0 10 0A5 5 0 1 0 3 8Zm9 4 9 9m-5-5 3-3m0 6 3-3",
        "next" => "m9 5 7 7-7 7",
        "previous" => "m15 5-7 7 7 7",
        _ => "M12 8v5m0 3v.1M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0",
    };
    view! { <svg aria-hidden="true" class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d=d /></svg> }
}

#[component]
fn App() -> impl IntoView {
    let s = Workspace::new();
    let shortcuts =
        window_event_listener(leptos::ev::keydown, move |ev: web_sys::KeyboardEvent| {
            if ev.is_composing()
                || ev.alt_key()
                || ev.shift_key()
                || !(ev.ctrl_key() || ev.meta_key())
            {
                return;
            }
            let code = ev.code();
            if matches!(code.as_str(), "KeyO" | "KeyS") {
                ev.prevent_default();
                if ev.repeat() || postgres::is_open() || structure::is_open() {
                    return;
                }
                if code == "KeyO" {
                    s.open_script();
                } else {
                    s.save_script();
                }
            }
        });
    on_cleanup(move || shortcuts.remove());
    s.run(false);
    view! {
        <div class="app" class:hide-nav=move || !s.navigator.get() class:hide-details=move || !s.inspector.get()>
            <header>
                <div class="brand" dir="ltr"><span class="mark"><Icon name="database" /></span><strong>"DBeaver"</strong><span class="rs">"RS"</span></div>
                <span class="workspace">{s.tr(m::WORKSPACE)}</span>
                <div class="header-tools">
                    <DatabasePicker s=s />
                    <button id="language" class="subtle lang" on:click=move |_| {s.fa.update(|v|*v=!*v);s.apply_preferences();s.sync_language();}><Icon name="language" />{move ||if s.fa.get(){"English"}else{"فارسی"}}</button>
                    <button id="theme" class="icon-btn" aria-label=move ||s.label(if s.dark.get(){m::LIGHT}else{m::DARK}) title=move ||s.label(if s.dark.get(){m::LIGHT}else{m::DARK}) on:click=move |_| {s.dark.update(|v|*v=!*v);s.apply_preferences();}>
                        {move ||if s.dark.get(){view!{<Icon name="sun" />}}else{view!{<Icon name="moon" />}}}
                    </button>
                </div>
            </header>
            {move ||s.alert.get().map(|message|view!{<div role="alert" class="alert"><Icon name="warning" /><bdi>{message}</bdi><button class="icon-btn" aria-label=s.tr(m::DISMISS) on:click=move |_|s.alert.set(None)><Icon name="close" /></button></div>})}
            <div class="body">
                <Navigator s=s />
                <main>
                    <Tabs s=s />
                    <Editor s=s />
                    <Results s=s />
                </main>
            </div>
            <footer role="status">
                <span class="status" class:busy=move ||s.locked() class:error=move ||s.error().is_some() || s.alert.with(Option::is_some)><i></i>{move ||s.label(if s.locked(){m::BUSY}else if s.error().is_some() || s.alert.with(Option::is_some){m::ERROR}else if s.exported.get(){m::EXPORTED}else{s.notice.get().unwrap_or(m::READY)})}</span>
                <span class="footer-source"><bdi>{move ||s.name()}</bdi></span>
                <span id="connection-mode" class="foot-mode" data-mode=move ||if s.writable.get(){"writable"}else if s.file(){"readonly"}else{"demo"}>{move ||s.label(s.mode())}</span>
                <span class="end" dir="ltr"><span id="connection-engine">{move ||s.engine()}</span>"  ·  UTF-8"</span>
            </footer>
            <structure::StructureDialog s=s />
        </div>
    }
}

#[component]
fn Navigator(s: Workspace) -> impl IntoView {
    view! {
        <aside class="navigator" aria-label=s.tr(m::SOURCE)>
            <div class="section-title"><h2>{s.tr(m::SOURCE)}</h2><button class="icon-btn" disabled=move ||s.locked() aria-label=s.tr(m::REFRESH) title=s.tr(m::REFRESH) on:click=move |_|s.refresh()><Icon name="refresh" /></button></div>
            <label class="search"><Icon name="search" /><input type="search" placeholder=s.tr(m::SEARCH) aria-label=s.tr(m::SEARCH) prop:value=move ||s.objects.get() on:input=move |ev|s.objects.set(event_target_value(&ev)) /></label>
            <div class="connection"><span class="db-icon"><Icon name="database" /></span><div><strong><bdi>{move ||s.name()}</bdi></strong><small dir="ltr">{move ||if s.postgres.get(){"PostgreSQL"}else{"SQLite · main"}}</small></div></div>
            <schema::SchemaPicker s=s />
            <div class="tree">
                {move || {
                    let filter=s.objects.get().to_lowercase();
                    let objects=s.tables.with(|tables|tables.iter().filter(|table|table.name.to_lowercase().contains(&filter)).cloned().collect::<Vec<_>>());
                    let groups=[("table",m::TABLES),("view",m::VIEWS)].into_iter().filter_map(|(kind,label)|{
                        let items=objects.iter().filter(|object|object.kind==kind).cloned().collect::<Vec<_>>();
                        let count=items.len();
                        (count>0).then(||view!{
                            <section class="group"><h3>{s.tr(label)}<span>{count}</span></h3>
                                {items.into_iter().map(|table|view!{<ObjectNode s=s table=table />}).collect_view()}
                            </section>
                        })
                    }).collect_view();
                    let empty=objects.is_empty().then(||view!{<p class="muted">{s.tr(if filter.is_empty(){m::EMPTY}else{m::NONE})}</p>});
                    (groups,empty)
                }}
            </div>
            <div class="db-note"><div><Icon name="info" /><span>{move ||s.label(if s.transaction.get()==Some(true){m::SWITCH_LOCK}else if s.postgres.get(){m::PG_NOTE}else if s.writable.get(){m::WRITABLE_NOTE}else if s.file(){m::FILE_NOTE}else{m::DEMO_NOTE})}</span></div>
                <button id="reset-demo" disabled=move ||s.switch_locked() on:click=move |_|s.change_database(ConnectionAction::Sample)><Icon name="refresh" />{move ||s.label(if s.file(){m::TO_DEMO}else{m::RESET})}</button>
            </div>
        </aside>
    }
}

#[component]
fn ObjectNode(s: Workspace, table: TableInfo) -> impl IntoView {
    let expanded = RwSignal::new(false);
    let icon = if table.kind == "view" {
        "view"
    } else {
        "table"
    };
    let name = table.name.clone();
    let structure_name = table.name.clone();
    let full_name = table.name.clone();
    view! {
        <div class="object">
            <div class="object-line">
                <button class="icon-btn expand" aria-expanded=move ||expanded.get().to_string() aria-label=s.tr(m::SHOW_COLUMNS) title=s.tr(m::SHOW_COLUMNS) on:click=move |_|expanded.update(|v|*v=!*v)><Icon name="next" /></button>
                <button class="table-name" title=s.tr(m::PREVIEW) disabled=move ||s.locked() on:click=move |_|s.preview(name.clone())><Icon name=icon /><bdi dir="ltr" title=full_name>{table.name}</bdi></button>
                <button class="icon-btn show-structure" aria-label=s.tr(m::STRUCTURE) title=s.tr(m::STRUCTURE) disabled=move ||s.locked() on:click=move |_|structure::open(s,structure_name.clone())><Icon name="details" /></button>
            </div>
            <div class="columns" hidden=move ||!expanded.get()>
                {table.columns.into_iter().map(|c|view!{<div class="field">{c.primary_key.then(||view!{<Icon name="key" />})}<bdi dir="ltr">{c.name}</bdi><small dir="ltr">{c.data_type}</small></div>}).collect_view()}
            </div>
        </div>
    }
}

#[component]
fn Tabs(s: Workspace) -> impl IntoView {
    view! {
        <div class="tabbar">
            <button class="icon-btn" aria-label=s.tr(m::HIDE_NAV) title=s.tr(m::HIDE_NAV) aria-pressed=move ||s.navigator.get().to_string() on:click=move |_|s.navigator.update(|v|*v=!*v)><Icon name="panel" /></button>
            <div class="tabs" role="tablist" aria-label=s.tr(m::EDITOR)>
                {move ||s.tabs.with(|tabs|{
                    let can_close=tabs.len()>1;
                    tabs.iter().enumerate().map(|(i,t)|{
                        let id=t.id;
                        let name=t.title.clone();
                        view! {
                            <div class="tab" class:active=move ||s.active.get()==i>
                                <span class="unsaved" title=s.tr(m::SCRIPT_CHANGED) aria-label=s.tr(m::SCRIPT_CHANGED) hidden=move ||!s.modified(i)></span>
                                <button role="tab" class="tab-link" aria-selected=move ||(s.active.get()==i).to_string() disabled=move ||s.locked() on:click=move |_|s.switch(i)><Icon name="code" /><bdi>{move ||name.clone().unwrap_or_else(||format!("{} {id}",s.label(m::QUERY)))}</bdi></button>
                                {can_close.then(||view!{<button class="icon-btn" aria-label=s.tr(m::CLOSE) disabled=move ||s.locked() on:click=move |_|s.close(i)><Icon name="close" /></button>})}
                            </div>
                        }
                    }).collect_view()
                })}
            </div>
            <button class="icon-btn" aria-label=s.tr(m::NEW) title=s.tr(m::NEW) disabled=move ||s.locked() on:click=move |_|s.add(None,String::new())><Icon name="add" /></button>
            <div class="script-tools">
                <button id="open-script" class="icon-btn" aria-keyshortcuts="Control+O" aria-label=s.tr(m::OPEN_SCRIPT) title=s.tr(m::OPEN_SCRIPT) disabled=move ||s.locked() on:click=move |_|s.open_script()><Icon name="file" /></button>
                <button id="save-script" class="icon-btn" aria-keyshortcuts="Control+S" aria-label=s.tr(m::SAVE_SCRIPT) title=s.tr(m::SAVE_SCRIPT) disabled=move ||s.locked() on:click=move |_|s.save_script()><Icon name="save" /></button>
            </div>
        </div>
    }
}

#[component]
fn Editor(s: Workspace) -> impl IntoView {
    view! {
        <section class="editor" aria-label=s.tr(m::EDITOR)>
            <div class="tools" class:in-transaction=move ||s.transaction.get()==Some(true)>
                <div class="pill"><Icon name="database" /><bdi>{move ||s.name()}</bdi></div>
                <span class="mode" class:writable=move ||s.writable.get()>{move ||s.label(s.mode())}</span>
                <TransactionTools s=s />
                <button id="run" class="run" class:cancel=move ||s.busy.get()==Some(Job::Query) title=move ||s.label(if s.busy.get()==Some(Job::Query){m::CANCEL}else{m::RUN_HINT})
                    disabled=move ||s.busy.get()!=Some(Job::Query) && (s.locked()||s.draft.with(|draft|draft.trim().is_empty()))
                    on:click=move |_|if s.busy.get_untracked()==Some(Job::Query){s.cancel();}else{s.run(true);}>
                    {move ||if s.busy.get()==Some(Job::Query){view!{<Icon name="stop" />}}else{view!{<Icon name="run" />}}}
                    {move ||s.label(if s.busy.get()==Some(Job::Query){m::CANCEL}else{m::RUN})}
                    <kbd dir="ltr" hidden=move ||s.busy.get()==Some(Job::Query)>"Ctrl ↵"</kbd>
                </button>
            </div>
            <div class="code" dir="ltr" class:highlighted=move ||s.draft.with(|sql|syntax::enabled(sql))>
                <div class="gutter" aria-hidden="true"><pre id="line-numbers">{move ||s.draft.with(|sql| (1..=sql.bytes().filter(|b|*b==b'\n').count()+1).map(|n|n.to_string()).collect::<Vec<_>>().join("\n"))}</pre></div>
                <div aria-hidden="true" class="syntax"><pre id="sql-highlights">{move ||s.draft.with(|sql|syntax::render(sql))}</pre></div>
                <textarea id="sql-editor" spellcheck="false" dir="ltr" wrap="off" autocomplete="off" autocapitalize="off" aria-label=s.tr(m::EDITOR)
                    prop:value=move ||s.draft.get() on:input=move |ev|s.draft.set(event_target_value(&ev))
                    on:scroll=move |ev: web_sys::Event| {
                        let Some(target)=ev.target().and_then(|node|node.dyn_into::<web_sys::HtmlTextAreaElement>().ok()) else { return; };
                        if let Some(highlights)=web_sys::window().and_then(|win|win.document()).and_then(|doc|doc.get_element_by_id("sql-highlights")) {
                            let _=highlights.set_attribute("style", &format!("transform:translate({}px, {}px)", -target.scroll_left(), -target.scroll_top()));
                        }
                        if let Some(lines)=web_sys::window().and_then(|win|win.document()).and_then(|doc|doc.get_element_by_id("line-numbers")) {
                            let _=lines.set_attribute("style",&format!("transform:translateY(-{}px)",target.scroll_top()));
                        }
                    }
                    on:keydown=move |ev: web_sys::KeyboardEvent|if !ev.is_composing() && ev.key()=="Enter" && (ev.ctrl_key()||ev.meta_key()) { ev.prevent_default();s.run(true); }
                ></textarea>
            </div>
            <div class="editor-hint"><span>{s.tr(m::TIP)}</span><span>{move ||s.draft.with(|text|text.bytes().filter(|b|*b==b'\n').count()+1)}" "{s.tr(m::LINES)}</span></div>
        </section>
    }
}

#[component]
fn DatabasePicker(s: Workspace) -> impl IntoView {
    let expanded = RwSignal::new(false);
    let choose = move |action| {
        expanded.set(false);
        s.change_database(action);
    };
    view! {
        <div class="db-picker" on:keydown=move |ev: web_sys::KeyboardEvent| {
            if ev.key()=="Escape" {expanded.set(false);}
        }>
            <button class="open" id="open-database" title=move ||s.label(if s.transaction.get()==Some(true){m::SWITCH_LOCK}else{m::OPEN_HINT})
                disabled=move ||s.switch_locked() on:click=move |_|choose(ConnectionAction::Open)><Icon name="file" />{s.tr(m::OPEN)}</button>
            <button id="database-actions" class="more-files" aria-label=s.tr(m::MORE_DATABASES) title=s.tr(m::MORE_DATABASES)
                aria-expanded=move ||expanded.get().to_string() aria-controls="database-options"
                disabled=move ||s.switch_locked() on:click=move |_|expanded.update(|show|*show=!*show)><Icon name="down" /></button>
            <div class="db-dismiss" hidden=move ||!expanded.get() on:click=move |_|expanded.set(false)></div>
            <div id="database-options" class="db-options" role="group" aria-label=s.tr(m::MORE_DATABASES) hidden=move ||!expanded.get()>
                <button id="create-sqlite" disabled=move ||s.switch_locked() on:click=move |_|choose(ConnectionAction::Create)>
                    <Icon name="add" /><span><strong>{s.tr(m::CREATE_FILE)}</strong><small>{s.tr(m::CREATE_NOTE)}</small></span>
                </button>
                <button id="open-writable" disabled=move ||s.switch_locked() on:click=move |_|choose(ConnectionAction::Edit)>
                    <Icon name="write" /><span><strong>{s.tr(m::EDIT_FILE)}</strong><small>{s.tr(m::EDIT_NOTE)}</small></span>
                </button>
                <button class="pg-choice" id="open-postgres" disabled=move ||s.switch_locked() on:click=move |_|{expanded.set(false);postgres::open();}>
                    <Icon name="database" /><span><strong>{s.tr(m::POSTGRES)}</strong><small>{s.tr(m::PG_DESC)}</small></span>
                </button>
            </div>
            <postgres::PostgresPicker s=s />
        </div>
    }
}

#[component]
fn TransactionTools(s: Workspace) -> impl IntoView {
    view! {
        <div id="transaction-state" hidden=move ||s.postgres.get() data-active=move ||match s.transaction.get(){Some(true)=>"true",Some(false)=>"false",None=>"unknown"}>
            <button id="begin-transaction" class="subtle" hidden=move ||s.transaction.get()!=Some(false) || (s.file() && !s.writable.get())
                disabled=move ||s.locked() title=s.tr(m::BEGIN_HINT) on:click=move |_|s.transact(Transaction::Begin)>{s.tr(m::BEGIN)}</button>
            <button class="subtle" hidden=move ||s.transaction.get().is_some() disabled=move ||s.locked() on:click=move |_|s.refresh()>
                <Icon name="refresh" />{s.tr(m::UNKNOWN_TRANSACTION)}
            </button>
            <div class="active-transaction" hidden=move ||s.transaction.get()!=Some(true)>
                <span role="status" class="tx-status" title=s.tr(m::SWITCH_LOCK)><i></i>{s.tr(m::OPEN_TRANSACTION)}</span>
                <button id="commit-transaction" class="subtle" title=s.tr(m::COMMIT_HINT) disabled=move ||s.locked() on:click=move |_|s.transact(Transaction::Commit)>
                    <Icon name="confirm" />{s.tr(m::COMMIT)}
                </button>
                <button id="rollback-transaction" class="subtle" title=s.tr(m::ROLLBACK_HINT) disabled=move ||s.locked() on:click=move |_|s.transact(Transaction::Rollback)>
                    <Icon name="undo" />{s.tr(m::ROLLBACK)}
                </button>
            </div>
        </div>
    }
}
