// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
use crate::{Icon, bridge, messages as m, state::Workspace};
use leptos::prelude::*;
use std::sync::Arc;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlDialogElement, HtmlElement, KeyboardEvent};
use workbench_types::TableStructure;

const STRUCTURE: m::Label = ("Structure", "ساختار");
const COLUMNS: m::Label = ("Columns", "ستون‌ها");
const INDEXES: m::Label = ("Indexes", "ایندکس‌ها");
const KEYS: m::Label = ("Foreign keys", "کلیدهای خارجی");
const DDL: m::Label = ("DDL", "دستور ساخت");
const LOADING: m::Label = ("Loading structure…", "در حال خواندن ساختار…");
const FAILED: m::Label = ("Could not load the structure", "خواندن ساختار ناموفق بود");
const COLUMN: m::Label = ("Column", "ستون");
const TYPE: m::Label = ("Declared type", "نوع تعریف‌شده");
const PRIMARY: m::Label = ("Primary key", "کلید اصلی");
const NULLABLE: m::Label = ("Nullable", "پذیرش NULL");
const YES: m::Label = ("Yes", "بله");
const NO: m::Label = ("No", "خیر");
const DEFAULT: m::Label = ("Default", "پیش‌فرض");
const HIDDEN: m::Label = ("Hidden", "پنهان");
const VIRTUAL: m::Label = ("Generated · virtual", "محاسباتی · مجازی");
const STORED: m::Label = ("Generated · stored", "محاسباتی · ذخیره‌شده");
const INDEX: m::Label = ("Index", "ایندکس");
const UNIQUE: m::Label = ("Unique", "یکتا");
const PARTIAL: m::Label = ("Partial", "جزئی");
const EXPRESSION: m::Label = ("Expression", "عبارت");
const UNIQUE_CONSTRAINT: m::Label = ("Unique constraint", "قید یکتایی");
const KEY: m::Label = ("Key / position", "کلید / جایگاه");
const REFERENCES: m::Label = ("References", "ارجاع به");
const UPDATE: m::Label = ("On update", "هنگام تغییر");
const DELETE: m::Label = ("On delete", "هنگام حذف");
const NO_COLUMNS: m::Label = ("No columns found", "ستونی پیدا نشد");
const NO_INDEXES: m::Label = ("No indexes defined", "ایندکسی تعریف نشده است");
const NO_KEYS: m::Label = ("No foreign keys defined", "کلید خارجی تعریف نشده است");
const NO_DDL: m::Label = ("No SQL definition available", "دستور ساخت در دسترس نیست");

fn element<T: JsCast>(id: &str) -> Option<T> {
    web_sys::window()?
        .document()?
        .get_element_by_id(id)?
        .dyn_into()
        .ok()
}
fn dialog() -> Option<HtmlDialogElement> {
    element("structure-dialog")
}
pub fn is_open() -> bool {
    dialog().is_some_and(|d| d.open())
}
pub fn open(s: Workspace, name: String) {
    if s.busy.get_untracked().is_some() || is_open() {
        return;
    }
    if dialog().is_some_and(|d| d.show_modal().is_ok()) {
        s.structure.set(Some(name));
    }
}

const SECTIONS: [(&str, m::Label); 4] = [
    ("structure-columns", COLUMNS),
    ("structure-indexes", INDEXES),
    ("structure-keys", KEYS),
    ("structure-ddl", DDL),
];

fn navigate(ev: KeyboardEvent, current: RwSignal<usize>, rtl: bool) {
    let last = SECTIONS.len() - 1;
    let next = match ev.key().as_str() {
        "Home" => 0,
        "End" => last,
        "ArrowRight" | "ArrowLeft" => {
            let forward = (ev.key() == "ArrowRight") != rtl;
            (current.get_untracked() + if forward { 1 } else { last }) % SECTIONS.len()
        }
        _ => return,
    };
    ev.prevent_default();
    current.set(next);
    if let Some(button) = element::<HtmlElement>(SECTIONS[next].0) {
        let _ = button.focus();
    }
}

#[component]
pub fn StructureDialog(s: Workspace) -> impl IntoView {
    let section = RwSignal::new(0usize);
    let response = RwSignal::new(None::<Result<Arc<TableStructure>, String>>);
    // A slow lookup must not replace the next object's metadata after a quick close/reopen.
    let generation = RwSignal::new(0u64);
    Effect::new(move |_| {
        let ticket = generation.get_untracked().wrapping_add(1);
        generation.set(ticket);
        response.set(None);
        section.set(0);
        let Some(name) = s.structure.get() else {
            return;
        };
        let schema = s.schema.get_untracked();
        let context = s.generation.get_untracked();
        spawn_local(async move {
            let result = bridge::structure(name, schema.as_deref()).await;
            if generation.try_get_untracked() == Some(ticket)
                && s.generation.try_get_untracked() == Some(context)
                && is_open()
            {
                response.set(Some(result.map(Arc::new)));
            }
        });
    });
    view! {
        <dialog id="structure-dialog" aria-labelledby="structure-title"
            on:close=move |_|{if !is_open(){s.structure.set(None);}}>
            <div class="structure-head">
                <span class="db-icon"><Icon name="table" /></span>
                <h2 id="structure-title"><small>{s.tr(STRUCTURE)}</small><bdi dir="ltr">{move ||s.structure.get()}</bdi></h2>
                <button class="icon-btn" id="structure-close" aria-label=s.tr(m::DISMISS) title=s.tr(m::DISMISS)
                    on:click=move |_|{if let Some(d)=dialog(){d.close();}}><Icon name="close" /></button>
            </div>
            <div class="structure-tabs" role="tablist" aria-label=s.tr(STRUCTURE)
                on:keydown=move |ev|navigate(ev,section,s.fa.get_untracked())>
                {SECTIONS.into_iter().enumerate().map(|(i,(id,label))|view!{
                    <button role="tab" id=id aria-controls="structure-content"
                        tabindex=move ||if section.get()==i {"0"}else{"-1"}
                        aria-selected=move ||(section.get()==i).to_string() on:click=move |_|section.set(i)>
                        {s.tr(label)}
                    </button>
                }).collect_view()}
            </div>
            <div id="structure-content" role="tabpanel" tabindex="0" aria-labelledby=move ||SECTIONS[section.get()].0>
                {move ||match response.get() {
                    None => view!{<div class="feedback" role="status"><i class="spinner"></i>{s.tr(LOADING)}</div>}.into_any(),
                    Some(Err(error))=>view!{<div class="feedback failure" role="alert"><strong>{s.tr(FAILED)}</strong><pre dir="ltr">{error}</pre></div>}.into_any(),
                    Some(Ok(data))=> match section.get(){
                        0 => columns(s, &data).into_any(),
                        1 => indexes(s, &data).into_any(),
                        2 => keys(s, &data).into_any(),
                        _ => ddl(s, &data).into_any(),
                    }
                }}
            </div>
        </dialog>
    }
}

fn columns(s: Workspace, data: &TableStructure) -> impl IntoView + use<> {
    if data.columns.is_empty() {
        return view! {<div class="feedback">{s.tr(NO_COLUMNS)}</div>}.into_any();
    }
    let rows = data.columns.iter().map(|column| {
        let extra = match column.hidden {
            1 => Some(HIDDEN),
            2 => Some(VIRTUAL),
            3 => Some(STORED),
            _ => None,
        };
        let pk = column.primary_key_position;
        let ty = if column.data_type.is_empty() {"—".to_owned()} else {column.data_type.clone()};
        view! {
            <tr>
                <th scope="row"><bdi dir="ltr">{column.name.clone()}</bdi>{extra.map(|label|view!{<small>{s.tr(label)}</small>})}</th>
                <td class="structure-type"><bdi dir="ltr">{ty}</bdi></td>
                <td>{(pk>0).then(||view!{<span class="structure-pk"><Icon name="key" />{pk}</span>})}</td>
                <td>{s.tr(if column.nullable {YES}else{NO})}</td>
                <td><bdi dir="ltr">{column.default_sql.clone().unwrap_or_else(||"—".into())}</bdi></td>
            </tr>
        }
    }).collect_view();
    view! {
        <table aria-label=s.tr(COLUMNS)>
            <thead><tr>{[COLUMN,TYPE,PRIMARY,NULLABLE,DEFAULT].into_iter().map(|label|view!{<th scope="col">{s.tr(label)}</th>}).collect_view()}</tr></thead>
            <tbody>{rows}</tbody>
        </table>
    }.into_any()
}

fn indexes(s: Workspace, data: &TableStructure) -> impl IntoView + use<> {
    if data.indexes.is_empty() {
        return view! {<div class="feedback">{s.tr(NO_INDEXES)}</div>}.into_any();
    }
    let items = data.indexes.iter().map(|idx| {
        let kind = match idx.origin.as_str() {
            "pk" => PRIMARY,
            "u" => UNIQUE_CONSTRAINT,
            _ if idx.unique => UNIQUE,
            _ => INDEX,
        };
        let terms=idx.terms.iter().map(|term| {
            let name=term.column.clone().unwrap_or_else(||s.label(EXPRESSION).to_string());
            let name_direction=if term.column.is_some() {"ltr"}else{"auto"};
            let order=term.descending.map(|descending|if descending {"DESC"}else{"ASC"});
            view!{
                <li><bdi dir=name_direction>{name}</bdi>{order.map(|value|view!{<span dir="ltr">{value}</span>})}
                    {term.collation.clone().map(|collation|view!{<bdi class="structure-type" dir="ltr">{collation}</bdi>})}
                </li>
            }
        }).collect_view();
        view!{
            <article>
                <div class="structure-index-title"><bdi dir="ltr">{idx.name.clone()}</bdi><span>{s.tr(kind)}</span>
                    {idx.partial.then(||view!{<span>{s.tr(PARTIAL)}</span>})}
                </div>
                <ol>{terms}</ol>
                {idx.sql.clone().map(|sql|view!{<details><summary>{s.tr(DDL)}</summary><pre dir="ltr">{sql}</pre></details>})}
            </article>
        }
    }).collect_view();
    view! {<div class="structure-indexes">{items}</div>}.into_any()
}

fn keys(s: Workspace, data: &TableStructure) -> impl IntoView + use<> {
    if data.foreign_keys.is_empty() {
        return view! {<div class="feedback">{s.tr(NO_KEYS)}</div>}.into_any();
    }
    let rows = data.foreign_keys.iter().map(|key| {
        let target = key.target_column.clone().unwrap_or_else(||s.label(PRIMARY).to_string());
        let target_direction=if key.target_column.is_some() {"ltr"}else{"auto"};
        let delete_action=if key.delete_applies {key.on_delete.clone()}else{"—".into()};
        view! {
            <tr>
                <th scope="row"><bdi dir="ltr">{key.id}" / "{key.position+1}</bdi></th>
                <td><bdi dir="ltr">{key.column.clone()}</bdi></td>
                <td class="structure-type"><bdi dir="ltr"><bdi dir="ltr">{key.target_table.clone()}</bdi>" ("<bdi dir=target_direction>{target}</bdi>")"</bdi></td>
                <td><bdi dir="ltr">{key.on_update.clone()}</bdi></td>
                <td><bdi dir="ltr">{delete_action}</bdi></td>
            </tr>
        }
    }).collect_view();
    let mut seen = std::collections::BTreeSet::new();
    let definitions=data.foreign_keys.iter().filter(|key|seen.insert(key.id)).filter_map(|key|{
        key.definition_sql.clone().map(|sql|{
            let id=key.id;
            view!{<details><summary><bdi dir="ltr">{id}</bdi>" · "{s.tr(DDL)}</summary><pre dir="ltr">{sql}</pre></details>}
        })
    }).collect_view();
    view! {
        <div class="structure-keys">
        <table aria-label=s.tr(KEYS)>
            <thead><tr>{[KEY,COLUMN,REFERENCES,UPDATE,DELETE].into_iter().map(|label|view!{<th scope="col">{s.tr(label)}</th>}).collect_view()}</tr></thead>
            <tbody>{rows}</tbody>
        </table>
        <div class="structure-constraints">{definitions}</div>
        </div>
    }.into_any()
}

fn ddl(s: Workspace, data: &TableStructure) -> impl IntoView + use<> {
    let Some(sql) = data.sql.clone() else {
        return view! {<div class="feedback">{s.tr(NO_DDL)}</div>}.into_any();
    };
    view!{
        <textarea readonly dir="ltr" wrap="off" spellcheck="false" aria-label=s.tr(DDL) prop:value=sql></textarea>
    }.into_any()
}
