//! Umodex for other programs: one JSON object per line in, and out.
//!
//! A question has an `id` of its own, which stands in the answer too. The word that says what is wanted has the main thing
//! as its value:
//!
//! ```json
//! {"id": 1, "find": "@song rating:>4", "sort": "rating desc", "rows": [0, 50]}
//! {"id": 2, "watch": "#work", "rows": [0, 50]}
//! {"id": 3, "say": [{"file": "C:/Music/a.flac", "set": {"rating": 5}, "add": {"tag": "live"}}]}
//! {"id": 4, "about": "C:/Music/a.flac"}
//! {"id": 5, "follow": {"file": "../a.flac", "size": 1234}, "from": "C:/Links"}
//! {"id": 6, "explain": "size:>1gb !ext:iso"}
//! {"id": 7, "end": 2}
//! ```
//!
//! `"ready": false` in an answer means that a disk is still being read, so that there may be more.
//!
//! An open search (`watch`) answers again under its `id` whenever its rows change, until `end` names it.

use crate::Umodex;
use crate::items::{id_text, read_id};
use crate::link::To;
use crate::results::{Live, Row, Sort};
use rustc_hash::FxHashMap;
use serde_json::{Map, Value as Json, json};
use std::ops::Range;
use std::sync::Arc;
use umodo_formats::time::{Now, utc_text};
use umodo_formats::types::common::Target;
use umodo_formats::types::info::Act;

/// One line of a result as others read it: like in a `.got` file.
pub fn row_json(r: &Row) -> Json {
    let mut m = Map::new();
    if let Some(f) = &r.file {
        m.insert(if f.is_folder() { "folder" } else { "file" }.into(), f.path.trim_end_matches('/').into());
    } else if let Some(p) = &r.path {
        m.insert("file".into(), p.clone().into());
        m.insert(if r.missing { "missing" } else { "elsewhere" }.into(), true.into());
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
    infos.shift_remove("title");
    if !infos.is_empty() {
        m.insert("infos".into(), infos.into());
    }
    if let Some(t) = tags {
        m.insert("tags".into(), if t.is_array() { t } else { json!([t]) });
    }
    Json::Object(m)
}

/// What is said, with `file` or `folder` instead of an item for things that may not be items yet.
pub fn read_act(u: &Umodex, v: &Json) -> Result<Act, String> {
    let mut o = v.as_object().cloned().ok_or("an act is an object")?;
    let path = o.shift_remove("file").or_else(|| o.shift_remove("folder"));
    o.entry("time").or_insert("".into());
    let mut a: Act = serde_json::from_value(Json::Object(o)).map_err(|e| e.to_string())?;
    if let Some(p) = path.as_ref().and_then(Json::as_str) {
        let b = u.about(p)?;
        (a.item, a.of) = (b.item, a.of.or(b.of));
    }
    if a.item.is_none() && a.moved.is_none() {
        // Something new that isn't a file.
        a.item = Some(id_text(crate::items::new_id(umodo_formats::time::now())));
    }
    Ok(a)
}

fn range(v: Option<&Json>) -> Range<usize> {
    let n = |i: usize| v.and_then(|v| v.get(i)).and_then(Json::as_u64).map(|n| n as usize);
    n(0).unwrap_or(0)..n(1).unwrap_or(100)
}

type Out = Arc<dyn Fn(Json) + Send + Sync>;

/// Answers questions as long as it is held.
pub struct Server {
    u: Arc<Umodex>,
    open: FxHashMap<String, Arc<Live>>,
    out: Out,
}

impl Server {
    pub fn new(u: Arc<Umodex>, out: impl Fn(Json) + Send + Sync + 'static) -> Server {
        Server { u, open: Default::default(), out: Arc::new(out) }
    }

    /// Takes one line, and answers it.
    pub fn line(&mut self, line: &str) {
        let q: Json = match serde_json::from_str(line) {
            Ok(q) => q,
            Err(e) => return (self.out)(json!({"error": format!("not JSON: {e}")})),
        };
        let id = q.get("id").cloned().unwrap_or(Json::Null);
        let answer = self.answer(&q, &id);
        let mut m = Map::new();
        m.insert("id".into(), id);
        match answer {
            Ok(Some(Json::Object(o))) => m.extend(o),
            Ok(Some(v)) => drop(m.insert("answer".into(), v)),
            Ok(None) => return,
            Err(e) => drop(m.insert("error".into(), e.into())),
        }
        (self.out)(Json::Object(m));
    }

    fn answer(&mut self, q: &Json, id: &Json) -> Result<Option<Json>, String> {
        let u = &self.u;
        let text = |k: &str| q.get(k).and_then(Json::as_str);
        let sort = Sort::read(text("sort").unwrap_or("name"));
        if let Some(t) = text("find") {
            // Right after the start, the disks may still be read.
            let ready = u.wait(std::time::Duration::from_millis(500));
            let start = std::time::Instant::now();
            let r = u.search(t, &sort);
            let rows = u.files().with(|d| r.rows(&u.state(), d, range(q.get("rows")))).unwrap_or_default();
            let hints = umodo_formats::query::parse(t).hints;
            let mut o = json!({"total": r.total(), "ms": start.elapsed().as_micros() as f64 / 1000.0, "rows": rows.iter().map(row_json).collect::<Vec<_>>()});
            if !ready {
                o["ready"] = false.into();
            }
            if !hints.is_empty() {
                o["hints"] = json!(hints.iter().map(|h| format!("{h:?}")).collect::<Vec<_>>());
            }
            return Ok(Some(o));
        }
        if let Some(t) = text("watch") {
            let (out, i, r) = (self.out.clone(), id.clone(), range(q.get("rows")));
            let say = move |l: &Live| out(json!({"id": i, "total": l.total(), "rows": l.rows(r.clone()).iter().map(row_json).collect::<Vec<_>>()}));
            let l = u.live(t, &sort, say.clone());
            say(&l);
            self.open.insert(id.to_string(), l);
            return Ok(None);
        }
        if let Some(e) = q.get("end") {
            return match self.open.remove(&e.to_string()) {
                Some(_) => Ok(Some(json!({"ended": e}))),
                None => Err(format!("nothing is open under {e}")),
            };
        }
        if let Some(l) = q.get("say") {
            let one = std::slice::from_ref(l);
            let acts = l.as_array().map_or(one, Vec::as_slice).iter().map(|a| read_act(u, a)).collect::<Result<Vec<_>, _>>()?;
            let ids: Vec<Option<String>> = acts.iter().map(|a| a.item.clone()).collect();
            u.say(acts)?;
            return Ok(Some(json!({"said": ids})));
        }
        if let Some(p) = text("about") {
            return u.row_of(p).map(|r| Some(row_json(&r))).ok_or_else(|| format!("nothing is known about {p}"));
        }
        if let Some(t) = q.get("follow") {
            let t: Target = serde_json::from_value(t.clone()).map_err(|e| e.to_string())?;
            return Ok(Some(match u.follow(&t, text("from").unwrap_or(""), &|_: &str| None) {
                Some(To::File { path, folder, sure, way }) => json!({if folder { "folder" } else { "file" }: path, "sure": format!("{sure:?}").to_lowercase(), "way": format!("{way:?}").to_lowercase()}),
                Some(To::Web(w)) => json!({"web": w}),
                Some(To::Item(i)) => json!({"item": id_text(i)}),
                None => return Err("it isn't found any more".into()),
            }));
        }
        if let Some(t) = text("explain") {
            return Ok(Some(json!({"means": umodo_formats::query::explain(&umodo_formats::query::parse(t), &Now::here())})));
        }
        Err("one of these is needed: find, watch, end, say, about, follow, explain".into())
    }
}

impl Umodex {
    /// What is known about a file, or about an item by its ID.
    pub fn row_of(&self, what: &str) -> Option<Row> {
        self.files().with(|disks| {
            let path = what.replace('\\', "/");
            let place = crate::bind::disk_of(disks, &path).and_then(|d| Some((disks.iter().position(|x| x.stamp == d.stamp)?, d.find_path(&path)?)));
            let s = self.state();
            if let Some((disk, entry)) = place {
                return Some(s.file_row(disks, seekore::found::Hit { disk, entry }));
            }
            let n = s.items.by_id.get(&read_id(what)?).map(|n| s.items.real(*n))?;
            Some(s.item_row(disks, n))
        })
    }
}
