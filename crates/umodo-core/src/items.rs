//! Things that aren't files, for apps that keep some: events of a calendar, foods, exercises, projects. They are items of
//! Umodex; an app asks for all of its kinds once, and hears from then on when somebody has said something about one.

use crate::core::Core;
use serde_json::{Map, Value, json};
use std::sync::Arc;
use umodo_formats::types::info::Act;

/// All that is said about an item, as apps get it: its id, its kind, its infos and where its file is, if it has one.
pub(crate) fn thing(r: &umodex::results::Row) -> Value {
    let mut infos = r.infos.clone();
    infos.entry("title").or_insert_with(|| json!(r.title));
    let mut m = json!({"id": r.id.map(umodex::items::id_text), "kind": r.kind, "infos": infos});
    if let Some(p) = r.file.as_ref().map(|f| &f.path).or(r.path.as_ref()) {
        m["file"] = json!(p);
    }
    m
}

/// `item.*`
pub fn serve(core: &Arc<Core>, who: &str, what: &str, with: Value) -> Result<Value, String> {
    let u = core.index().ok_or_else(|| Some(core.index.trouble()).filter(|s| !s.is_empty()).unwrap_or("Items are still being read".into()))?;
    Ok(match what {
        // All of these kinds.
        "item.all" => {
            let mut l = vec![];
            for k in with["kinds"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                let p = u.search(&*format!("@{k}"), 0..usize::MAX);
                l.extend(p.rows.iter().filter(|r| r.id.is_some()).map(thing));
            }
            Value::Array(l)
        }
        "item.find" => {
            let p = u.search(with["find"].as_str().unwrap_or(""), 0..with["most"].as_u64().unwrap_or(50) as usize);
            json!({"total": p.total, "rows": p.rows.iter().map(thing).collect::<Vec<_>>()})
        }
        // Says something: `{"acts": [{"is": "event", "set": {…}}]}`. An act without an item makes one. The answer is their ids.
        "item.say" => {
            let mut acts: Vec<Act> = serde_json::from_value(fill(with["acts"].clone())).map_err(|e| e.to_string())?;
            let now = umodo_formats::time::now();
            for (n, a) in acts.iter_mut().enumerate() {
                if a.item.is_none() {
                    a.item = Some(umodex::items::id_text(umodex::items::new_id(now + n as i64)));
                }
                a.by.get_or_insert_with(|| "user".into());
                a.r#in.get_or_insert_with(|| who.into());
            }
            json!(u.say(acts)?)
        }
        o => return Err(format!("There is no service \"{o}\"")),
    })
}

/// Acts of apps have no time: they are said now.
fn fill(v: Value) -> Value {
    Value::Array(v.as_array().into_iter().flatten().map(|a| {
        let mut m: Map<String, Value> = a.as_object().cloned().unwrap_or_default();
        m.entry("time").or_insert_with(|| json!(""));
        Value::Object(m)
    }).collect())
}
