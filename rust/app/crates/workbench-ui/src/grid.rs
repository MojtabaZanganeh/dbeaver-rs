// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
use crate::{
    Icon, messages as m,
    state::{Job, Workspace},
};
use leptos::prelude::*;
use std::sync::Arc;
use workbench_types::{CellValue, QueryResult, compare_cells};

const PAGE_SIZE: usize = 100;
const CELL_PREVIEW: usize = 160;

fn raw(value: &CellValue) -> &str {
    match value {
        CellValue::Null => "NULL",
        CellValue::Integer(v) | CellValue::Real(v) | CellValue::Text(v) | CellValue::Blob(v) => v,
    }
}
fn kind(value: &CellValue) -> &'static str {
    match value {
        CellValue::Null => "null",
        CellValue::Integer(_) => "integer",
        CellValue::Real(_) => "real",
        CellValue::Text(_) => "text",
        CellValue::Blob(_) => "blob",
    }
}
fn display(s: Workspace, value: &CellValue, short: bool) -> String {
    match value {
        CellValue::Blob(v) if v.is_empty() => s.label(m::EMPTY_BLOB).into(),
        CellValue::Text(v) if v.is_empty() => s.label(m::EMPTY_STRING).into(),
        val => {
            let v = raw(val);
            if short && v.chars().nth(CELL_PREVIEW).is_some() {
                format!("{}…", v.chars().take(CELL_PREVIEW).collect::<String>())
            } else {
                v.to_owned()
            }
        }
    }
}

#[component]
pub fn Results(s: Workspace) -> impl IntoView {
    view! {
        <section class="results" aria-label=s.tr(m::RESULT) aria-busy=move ||(s.busy.get()==Some(Job::Query)).to_string()>
            <div class="result-tools">
                <h2><Icon name="table" />{s.tr(m::RESULT)}</h2>
                {move ||s.result().map(|r|view!{<span class="count">{r.rows.len()}</span><span class="timing" dir="ltr">{r.elapsed_ms}" ms"</span>})}
                <label class="search"><Icon name="search" /><input id="filter" type="search" aria-label=s.tr(m::FILTER) placeholder=s.tr(m::FILTER)
                    disabled=move ||s.result().is_none_or(|result|result.rows.is_empty()) prop:value=move ||s.filter.get()
                    on:input=move |ev|{s.filter.set(event_target_value(&ev));s.page.set(0);s.selected.set(None);} /></label>
                <button class="subtle" title=s.tr(m::EXPORT_HINT) disabled=move ||s.locked()||s.result().is_none_or(|r|r.truncated||r.columns.is_empty()) on:click=move |_|s.export()><Icon name="export" />{s.tr(m::EXPORT)}</button>
                <button class="icon-btn" aria-pressed=move ||s.inspector.get().to_string() aria-label=s.tr(m::DETAIL_TOGGLE) title=s.tr(m::DETAIL_TOGGLE) on:click=move |_|s.inspector.update(|v|*v=!*v)><Icon name="details" /></button>
            </div>
            {move || {
                if s.busy.get()==Some(Job::Query) {
                    view!{<div class="feedback" role="status"><i class="spinner"></i>{s.tr(m::RUNNING)}</div>}.into_any()
                } else if let Some(error)=s.error() {
                    view!{<div role="alert" class="feedback failure"><Icon name="info" /><strong>{s.tr(m::FAILED)}</strong><pre dir="ltr">{error}</pre></div>}.into_any()
                } else if let Some(result)=s.result(){
                    if result.columns.is_empty(){
                        view!{<div class="feedback"><strong>{s.tr(m::COMPLETE)}</strong><span>{result.rows_affected}" "{s.tr(m::CHANGED)}</span></div>}.into_any()
                    }else{
                        view!{<DataGrid s=s result=result />}.into_any()
                    }
                }else{
                    view!{<div class="feedback"><Icon name="table" />{s.tr(m::RUN_FIRST)}</div>}.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn DataGrid(s: Workspace, result: Arc<QueryResult>) -> impl IntoView {
    let data = Arc::clone(&result);
    let inspect = Arc::clone(&result);
    let sort = RwSignal::new(None::<(usize, bool)>);
    let indices = Memo::new(move |_| {
        let filter = s.filter.get().to_lowercase();
        let mut matches = data
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                filter.is_empty()
                    || row
                        .iter()
                        .any(|cell| raw(cell).to_lowercase().contains(&filter))
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if let Some((column, descending)) = sort.get() {
            matches.sort_by(|&a, &b| {
                let order = compare_cells(&data.rows[a][column], &data.rows[b][column]);
                if descending { order.reverse() } else { order }
            });
        }
        matches
    });
    let total = result.rows.len();
    let partial = result.truncated;
    let columns = result
        .columns
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let direction = move || sort.get().filter(|(key, _)| *key == index).map(|(_, desc)| desc);
            view! {
                <th scope="col" aria-sort=move ||match direction(){Some(false)=>"ascending",Some(true)=>"descending",None=>"none"}>
                    <button class="column-sort" title=s.tr(m::SORT_HINT) on:click=move |_|{
                        sort.set(match direction(){Some(false)=>Some((index,true)),Some(true)=>None,None=>Some((index,false))});
                        s.page.set(0);
                        s.selected.set(None);
                    }><bdi>{name.clone()}</bdi><span aria-hidden="true">{move ||match direction(){Some(false)=>"↑",Some(true)=>"↓",None=>"↕"}}</span></button>
                </th>
            }
        })
        .collect_view();
    view! {
        <div class="grid-body">
            <div class="grid-wrap">
                <div class="grid-scroll" dir="ltr">
                    <table id="result-grid" aria-label=s.tr(m::RESULT)>
                        <thead><tr><th scope="col" class="number">"#"</th>{columns}</tr></thead>
                        <tbody>
                            {move || indices.with(|list|list.iter().copied().skip(s.page.get()*PAGE_SIZE).take(PAGE_SIZE).map(|i|{
                                let row=&result.rows[i];
                                let cells=row.iter().map(|cell|{
                                    let class=kind(cell);
                                    let text=display(s,cell,true);
                                    view!{<td class=class><bdi>{text}</bdi></td>}
                                }).collect_view();
                                view! {
                                    <tr class:selected=move ||s.selected.get()==Some(i) aria-selected=move ||(s.selected.get()==Some(i)).to_string()
                                        on:click=move |_|s.selected.set(Some(i))>
                                        <th scope="row" class="number"><button on:click=move |_|s.selected.set(Some(i))>{i+1}</button></th>{cells}
                                    </tr>
                                }
                            }).collect_view())}
                        </tbody>
                    </table>
                    {move || indices.with(Vec::is_empty).then(||view!{<p class="no-rows" dir="auto">{s.tr(if total==0{m::EMPTY_RESULT}else{m::NONE})}</p>})}
                </div>
                <div class="grid-footer">
                    <span>{move ||indices.with(Vec::len)}" "{s.tr(m::ROWS)}</span>
                    {partial.then(||view!{<span class="warning">{s.tr(m::TRUNCATED)}</span>})}
                    <div class="pager" hidden=move ||{indices.with(Vec::len)<=PAGE_SIZE}>
                        <button class="icon-btn" aria-label=s.tr(m::PREVIOUS) disabled=move ||s.page.get()==0 on:click=move |_|{s.page.update(|p|*p=p.saturating_sub(1));s.selected.set(None);}>
                            <Icon name="previous" />
                        </button>
                        <span dir="ltr">{move ||s.page.get()+1}" / "{move ||indices.with(Vec::len).div_ceil(PAGE_SIZE)}</span>
                        <button class="icon-btn" aria-label=s.tr(m::NEXT) disabled=move ||{(s.page.get()+1)*PAGE_SIZE>=indices.with(Vec::len)} on:click=move |_|{s.page.update(|p|*p+=1);s.selected.set(None);}>
                            <Icon name="next" />
                        </button>
                    </div>
                </div>
            </div>
            <aside class="inspector" aria-label=s.tr(m::DETAILS)>
                <h3>{s.tr(m::DETAILS)}<span dir="ltr">{move ||s.selected.get().map(|i|format!("#{}",i+1))}</span></h3>
                {move || {
                    let Some(row)=s.selected.get().and_then(|i|inspect.rows.get(i)) else {
                        return view!{<p class="muted">{s.tr(m::SELECT_ROW)}</p>}.into_any();
                    };
                    view!{ <dl>{inspect.columns.iter().zip(row).map(|(name,cell)|{
                        let class=kind(cell);let text=display(s,cell,false);
                        view!{<div><dt><bdi>{name.clone()}</bdi><small dir="ltr">{class}</small></dt><dd class=class><bdi>{text}</bdi></dd></div>}
                    }).collect_view()}</dl> }.into_any()
                }}
            </aside>
        </div>
    }
}
