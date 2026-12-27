//! Results for others: as JSON, as the lines of a `.got` file, as CSV for a spreadsheet.

use crate::ask::Ask;
use crate::items::id_text;
use crate::results::{Group, Page, Row};
use serde_json::{Map, Value as Json, json};
use umodo_formats::arrange::What;
use umodo_formats::time::{now, utc_text};
use umodo_formats::types::common::Head;
use umodo_formats::types::info::GotHead;
use umodo_formats::value::Value;

/// One line of a result, like in a `.got` file.
pub fn row(r: &Row) -> Json {
    let mut m = Map::new();
    if let Some(f) = &r.file {
        m.insert(if f.is_folder() { "folder" } else { "file" }.into(), f.path.trim_end_matches('/').into());
    } else if let Some(p) = &r.path {
        m.insert("file".into(), p.clone().into());
        if let Some(p) = &r.part {
            m.insert("part".into(), p.clone().into());
        }
        if r.missing || r.part.is_none() {
            m.insert(if r.missing { "missing" } else { "elsewhere" }.into(), true.into());
        }
    }
    if let Some(id) = r.id {
        m.insert("id".into(), id_text(id).into());
    }
    if !r.kind.is_empty() {
        m.insert("item".into(), r.kind.clone().into());
    }
    if r.file.as_ref().is_none_or(|f| f.name != r.title) {
        m.insert("title".into(), r.title.clone().into());
    }
    if let Some(f) = &r.file {
        m.insert("size".into(), f.size.into());
        if f.time != 0 {
            m.insert("modified".into(), utc_text(f.time as i64 * 1_000_000).into());
        }
    }
    let mut infos = r.infos.clone();
    let tags = infos.shift_remove("tag");
    if infos.get("title").is_some_and(|t| t.as_str() == Some(&r.title)) {
        infos.shift_remove("title");
    }
    if !infos.is_empty() {
        m.insert("infos".into(), infos.into());
    }
    if let Some(t) = tags {
        m.insert("tags".into(), if t.is_array() { t } else { json!([t]) });
    }
    Json::Object(m)
}

fn group(g: &Group) -> Json {
    let mut o = json!({"title": g.title, "value": g.value, "start": g.start, "count": g.count});
    if let Some(t) = &g.to {
        o["to"] = t.clone();
    }
    if !g.groups.is_empty() {
        o["groups"] = g.groups.iter().map(group).collect();
    }
    o
}

/// All of a page: `{"total": 2, "rows": […], "groups": […]}`.
pub fn page(p: &Page) -> Map<String, Json> {
    let mut m = Map::new();
    m.insert("total".into(), p.total.into());
    if let Some(s) = &p.step {
        m.insert("step".into(), s.to_string().into());
    }
    m.insert("rows".into(), p.rows.iter().map(row).collect());
    if !p.groups.is_empty() {
        m.insert("groups".into(), p.groups.iter().map(group).collect());
    }
    m
}

/// The text of a `.got` file.
pub fn got(ask: &Ask, seek: Option<&str>, p: &Page) -> String {
    let texts = |l: Vec<String>| l;
    let head = GotHead {
        head: Head::new("got", 1),
        seek: seek.map(str::to_string),
        find: Some(ask.find.clone()),
        time: Some(utc_text(now())),
        count: Some(p.total as u64),
        show: texts(ask.show.iter().map(What::to_string).collect()),
        sort: texts(ask.sort.iter().map(|b| b.to_string()).collect()),
        group: texts(ask.group.iter().map(|b| b.to_string()).collect()),
        ..Default::default()
    };
    let mut out = serde_json::to_string(&head).unwrap_or_default() + "\n";
    p.rows.iter().for_each(|r| out += &(row(r).to_string() + "\n"));
    out
}

/// The text of a CSV file: the title, the path, then the infos. Several values stand in one field, with `; ` between them.
pub fn csv(ask: &Ask, p: &Page) -> String {
    let mut keys: Vec<String> = ask.show.iter().map(What::to_string).collect();
    if keys.is_empty() {
        for k in p.rows.iter().flat_map(|r| r.infos.keys()).filter(|k| *k != "title") {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
    }
    let one = |v: &Json| Value::read(v, None).say();
    let cell = |v: &Json| v.as_array().map_or_else(|| one(v), |l| l.iter().map(one).collect::<Vec<_>>().join("; "));
    let quoted = |s: &str| {
        if s.contains([',', '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
    };
    let line = |l: Vec<String>| l.iter().map(|s| quoted(s)).collect::<Vec<_>>().join(",") + "\r\n";
    let mut out = line(["title", "path"].into_iter().map(str::to_string).chain(keys.iter().cloned()).collect());
    for r in &p.rows {
        let path = r.file.as_ref().map(|f| f.path.trim_end_matches('/').to_string()).or_else(|| r.path.clone()).unwrap_or_default();
        out += &line([r.title.clone(), path].into_iter().chain(keys.iter().map(|k| r.infos.get(k).map(cell).unwrap_or_default())).collect());
    }
    out
}
