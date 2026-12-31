// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
use crate::{
    Icon,
    bridge::{self, PostgresConnection},
    messages as m,
    state::{Job, Workspace},
};
use leptos::prelude::*;
use std::net::IpAddr;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlDialogElement, HtmlElement, HtmlInputElement};

fn element<T: JsCast>(id: &str) -> Option<T> {
    web_sys::window()?
        .document()?
        .get_element_by_id(id)?
        .dyn_into()
        .ok()
}
fn dialog() -> Option<HtmlDialogElement> {
    element("postgres-dialog")
}
pub fn is_open() -> bool {
    dialog().is_some_and(|dialog| dialog.open())
}
fn focus(id: &str) {
    if let Some(node) = element::<HtmlElement>(id) {
        let _ = node.focus();
    }
}
fn is_loopback(host: &str) -> bool {
    host.trim()
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}
fn clear_secret() {
    if let Some(input) = element::<HtmlInputElement>("pg-password") {
        input.set_value("");
    }
}
fn clear_plain() {
    if let Some(input) = element::<HtmlInputElement>("pg-loopback") {
        input.set_checked(false);
    }
}
fn close() {
    clear_secret();
    clear_plain();
    if let Some(d) = dialog() {
        d.close();
    }
    focus("database-actions");
}

fn input(id: &str) -> Option<String> {
    Some(element::<HtmlInputElement>(id)?.value())
}
fn connection() -> Result<PostgresConnection, m::Label> {
    let host = input("pg-host").ok_or(m::PG_INVALID)?.trim().to_owned();
    let database = input("pg-database").ok_or(m::PG_INVALID)?;
    let user = input("pg-user").ok_or(m::PG_INVALID)?;
    let port = input("pg-port")
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|p| *p > 0)
        .ok_or(m::PG_INVALID)?;
    if host.is_empty() || user.trim().is_empty() || database.trim().is_empty() {
        return Err(m::PG_INVALID);
    }
    let allow_plain_loopback =
        element::<HtmlInputElement>("pg-loopback").is_some_and(|input| input.checked());
    if allow_plain_loopback && !is_loopback(&host) {
        return Err(m::PG_PLAIN_NOTE);
    }
    // The password exists only in the native input and in the one-shot IPC payload.
    let password = input("pg-password").ok_or(m::PG_INVALID)?;
    clear_secret();
    Ok(PostgresConnection {
        host,
        port,
        database,
        user,
        password,
        allow_plain_loopback,
    })
}

pub fn open() {
    clear_secret();
    clear_plain();
    if dialog().is_some_and(|d| d.show_modal().is_ok()) {
        focus("pg-host");
    }
}

#[component]
pub fn PostgresPicker(s: Workspace) -> impl IntoView {
    let error = RwSignal::new(None::<m::Label>);
    let local = RwSignal::new(false);
    let plain = RwSignal::new(false);
    let submit = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if !s.can_connect_postgres() {
            return;
        }
        let request = match connection() {
            Ok(values) => values,
            Err(message) => {
                error.set(Some(message));
                return;
            }
        };
        s.busy.set(Some(Job::File));
        error.set(None);
        spawn_local(async move {
            let response = bridge::connect_postgres(request).await;
            s.busy.set(None);
            match response {
                Ok(label) => {
                    close();
                    s.select_postgres(label);
                }
                Err(()) => {
                    error.set(Some(m::PG_FAILED));
                    request_animation_frame(|| focus("pg-password"));
                }
            }
        });
    };
    view! {
        <dialog id="postgres-dialog" aria-labelledby="postgres-title" aria-describedby="postgres-description"
            on:close:undelegated=move |_|{clear_secret();clear_plain();error.set(None);plain.set(false);}
            on:keydown=move |ev: web_sys::KeyboardEvent|{if ev.key()=="Escape"{ev.prevent_default();if s.busy.get_untracked().is_none(){close();}}}>
            <form autocomplete="off" on:submit=submit>
                <div class="pg-head">
                    <span class="db-icon"><Icon name="database" /></span>
                    <div><h2 id="postgres-title">{s.tr(m::POSTGRES)}</h2><p id="postgres-description">{s.tr(m::PG_DESC)}</p></div>
                    <button class="icon-btn" type="button" aria-label=s.tr(m::DISMISS) disabled=move ||s.locked() on:click=move |_|close()><Icon name="close" /></button>
                </div>
                <fieldset disabled=move ||s.locked()>
                    <div class="pg-endpoint">
                        <label>{s.tr(m::PG_HOST)}<input id="pg-host" type="text" placeholder="db.example.com" dir="ltr" spellcheck="false" autocapitalize="off" required
                            on:input=move |ev|{local.set(is_loopback(&event_target_value(&ev)));clear_plain();plain.set(false);}/></label>
                        <label>{s.tr(m::PG_PORT)}<input id="pg-port" type="number" dir="ltr" min="1" max="65535" value="5432" required /></label>
                    </div>
                    <label>{s.tr(m::PG_DATABASE)}<input id="pg-database" dir="ltr" type="text" spellcheck="false" placeholder="postgres" required /></label>
                    <label>{s.tr(m::PG_USER)}<input id="pg-user" dir="ltr" type="text" spellcheck="false" autocapitalize="off" required /></label>
                    <label>{s.tr(m::PG_PASSWORD)}<input id="pg-password" dir="ltr" type="password" autocomplete="off" /></label>
                    <div class="pg-transport">
                        <div class:warning=move ||plain.get()><Icon name="key" />{move ||s.label(if plain.get(){m::PG_UNENCRYPTED}else{m::PG_TLS})}</div>
                        <label><input id="pg-loopback" type="checkbox" disabled=move ||!local.get() on:change=move |ev|plain.set(event_target_checked(&ev)) aria-describedby="pg-local-info" />{s.tr(m::PG_PLAIN)}</label>
                        <small id="pg-local-info">{s.tr(m::PG_PLAIN_NOTE)}</small>
                    </div>
                </fieldset>
                {move ||error.get().map(|message|view!{<p role="alert" id="pg-error">{s.tr(message)}</p>})}
                <div class="pg-actions">
                    <button type="button" class="subtle" id="pg-cancel" disabled=move ||s.locked() on:click=move |_|close()>{s.tr(m::DIALOG_CANCEL)}</button>
                    <button type="submit" class="run" id="pg-connect" disabled=move ||s.locked()>{move ||s.label(if s.locked(){m::PG_CONNECTING}else{m::PG_CONNECT})}</button>
                </div>
            </form>
        </dialog>
    }
}
