// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
use crate::{Icon, messages as m, state::Workspace};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlSelectElement;

#[component]
pub fn SchemaPicker(s: Workspace) -> impl IntoView {
    view! {
        <div class="schema-picker" hidden=move ||!s.postgres.get()>
            <label for="schema-select">{s.tr(m::PG_SCHEMA)}</label>
            <div class="schema-control">
                <Icon name="database" />
                <select id="schema-select" dir="ltr" aria-describedby="schema-hint schema-truncated"
                    disabled=move ||s.locked() prop:value=move ||s.schema.get().unwrap_or_default()
                    on:change=move |ev: web_sys::Event| {
                        let Some(select)=ev.target().and_then(|node|node.dyn_into::<HtmlSelectElement>().ok()) else {return;};
                        let value=select.value();
                        // Native selects change immediately. Keep the committed context visible
                        // until the server has validated the candidate and returned its tables.
                        select.set_value(&s.schema.get_untracked().unwrap_or_default());
                        s.change_schema((!value.is_empty()).then_some(value));
                    }>
                    <option value="" prop:selected=move ||s.schema.get().is_none()>
                        {move ||{
                            let active=s.default_schema.get().unwrap_or_else(||s.label(m::NO_ACTIVE_SCHEMA).into());
                            format!("{} ({active})",s.label(m::DEFAULT_SEARCH_PATH))
                        }}
                    </option>
                    <For each=move ||{
                        let mut names=s.schemas.get();
                        if let Some(selected)=s.schema.get() {
                            if !names.contains(&selected) {
                                // A dropped or inaccessible selection stays visible after Refresh.
                                names.insert(0,selected);
                            }
                        }
                        names
                    } key=|name|name.clone() children=move |name: String|{
                        let selected_name=name.clone();
                        view!{
                            <option value=name.clone() dir="ltr"
                                prop:selected=move ||s.schema.with(|selected|selected.as_ref()==Some(&selected_name))>{name.clone()}</option>
                        }
                    } />
                </select>
                <Icon name="down" />
            </div>
            <p id="schema-hint">{s.tr(m::SCHEMA_NOTE)}</p>
            <p id="schema-truncated" class="schema-warning" role="status" hidden=move ||!s.schemas_truncated.get()>{s.tr(m::SCHEMAS_TRUNCATED)}</p>
        </div>
    }
}
