//! What happened, as trakore has noted it down. What was asked for once stays until something new comes.

use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use umodo_formats::types::record::{Hour, Rec};
use umodo_formats::types::track::Shape;
use crate::Cx;

/// A track that there is.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// "pc-main/core/app.focus"
    pub name: String,
    pub kind: String,
    pub title: String,
    pub icon: String,
    pub shape: Shape,
    pub unit: String,
}

impl Track {
    pub fn device(&self) -> &str {
        self.name.split('/').next().unwrap_or("")
    }
    pub fn source(&self) -> &str {
        self.name.split('/').nth(1).unwrap_or("")
    }
}

pub type Records = Rc<BTreeMap<String, Vec<Rec>>>;

#[derive(Default)]
struct Kept {
    all: Option<Rc<Vec<Track>>>,
    read: HashMap<(String, i64, i64), Records>,
    hours: HashMap<(String, i64, i64), Rc<Vec<Hour>>>,
}

#[derive(Default)]
pub struct Past {
    kept: RefCell<Kept>,
    device: RefCell<Option<String>>,
    /// Counts up with every change.
    pub mark: u64,
}

impl Past {
    /// To be told of every event of the app.
    pub fn event(&mut self, name: &str, with: &Value) {
        if name != "tracks" {
            return;
        }
        match with["from"].as_i64() {
            // What came before that moment is as it was.
            Some(from) => {
                let mut k = self.kept.borrow_mut();
                k.read.retain(|(_, _, to), _| *to <= from);
                k.hours.retain(|(_, _, to), _| *to <= from);
            }
            None => *self.kept.borrow_mut() = Kept::default(),
        }
        self.mark += 1;
    }

    pub fn again(&mut self) {
        *self.kept.borrow_mut() = Kept::default();
        self.mark += 1;
    }

    pub fn device(&self, cx: &Cx) -> String {
        self.device.borrow_mut().get_or_insert_with(|| cx.call("track.device", Value::Null).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()).clone()
    }

    pub fn all(&self, cx: &Cx) -> Rc<Vec<Track>> {
        if let Some(l) = &self.kept.borrow().all {
            return l.clone();
        }
        let v = cx.call("track.all", Value::Null).unwrap_or_default();
        let t = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        let l = Rc::new(v.as_array().into_iter().flatten().map(|v| Track { name: t(v, "track"), kind: t(v, "kind"), title: t(v, "title"), icon: t(v, "icon"), unit: t(v, "unit"), shape: serde_json::from_value(v["shape"].clone()).unwrap_or(Shape::Event) }).collect::<Vec<_>>());
        self.kept.borrow_mut().all = Some(l.clone());
        l
    }

    /// The records of tracks, or of all tracks of a kind, that touch a stretch of time.
    pub fn read(&self, cx: &Cx, what: &str, from: i64, to: i64) -> Records {
        let key = (what.to_string(), from, to);
        if let Some(l) = self.kept.borrow().read.get(&key) {
            return l.clone();
        }
        let v = cx.call("track.read", json!({"tracks": what.split(';').collect::<Vec<_>>(), "from": from, "to": to})).unwrap_or_default();
        let l: Records = Rc::new(v.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_array().into_iter().flatten().filter_map(Rec::of_json).collect())).collect());
        let mut k = self.kept.borrow_mut();
        if k.read.len() > 200 {
            k.read.clear();
        }
        k.read.insert(key, l.clone());
        l
    }

    /// The same as one list, in the order of time.
    pub fn list(&self, cx: &Cx, kind: &str, from: i64, to: i64) -> Vec<Rec> {
        let mut l: Vec<Rec> = self.read(cx, kind, from, to).values().flatten().cloned().collect();
        l.sort_by_key(|r| r.t);
        l
    }

    /// How much there was in each hour, of all tracks of a kind together.
    pub fn hours(&self, cx: &Cx, what: &str, from: i64, to: i64) -> Rc<Vec<Hour>> {
        let key = (what.to_string(), from, to);
        if let Some(l) = self.kept.borrow().hours.get(&key) {
            return l.clone();
        }
        let v = cx.call("track.hours", json!({"tracks": [what], "from": from, "to": to})).unwrap_or_default();
        let mut l: Vec<Hour> = v.as_object().into_iter().flatten().flat_map(|(_, v)| v.as_array().cloned().unwrap_or_default()).filter_map(|h| Some(Hour { t: h[0].as_i64()?, v: serde_json::from_value(h[1].clone()).ok()? })).collect();
        l.sort_by_key(|h| h.t);
        let l = Rc::new(l);
        self.kept.borrow_mut().hours.insert(key, l.clone());
        l
    }

    fn call(&mut self, cx: &mut Cx, what: &str, with: Value) -> Option<Value> {
        let r = cx.call(what, with);
        // The event that comes of it is this app's own doing, but others hear of it too.
        self.again();
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                cx.toast("circle-alert", e);
                None
            }
        }
    }

    /// Notes something down in the track of this app and that kind. The answer is its moment, which names it.
    pub fn add(&mut self, cx: &mut Cx, kind: &str, r: &Rec) -> Option<i64> {
        self.call(cx, "track.add", json!({"kind": kind, "t": r.t, "d": r.d, "v": r.v, "by": r.by}))?.as_i64()
    }

    /// The first record of a track that says itself what it is: its title, its icon and its shape.
    pub fn add_as(&mut self, cx: &mut Cx, kind: &str, r: &Rec, title: &str, icon: &str, shape: Shape) -> Option<i64> {
        self.call(cx, "track.add", json!({"kind": kind, "t": r.t, "d": r.d, "v": r.v, "by": r.by, "title": title, "icon": icon, "shape": shape}))?.as_i64()
    }

    /// Another record in the place of the one at that moment.
    pub fn put(&mut self, cx: &mut Cx, track: &str, at: i64, r: &Rec) -> Option<i64> {
        self.call(cx, "track.put", json!({"track": track, "at": at, "t": r.t, "d": r.d, "v": r.v, "by": r.by}))?.as_i64()
    }

    pub fn drop(&mut self, cx: &mut Cx, track: &str, at: i64) {
        self.call(cx, "track.drop", json!({"track": track, "at": at}));
    }

    /// For good.
    pub fn forget(&mut self, cx: &mut Cx, tracks: &[String], from: i64, to: i64) -> Option<i64> {
        self.call(cx, "track.forget", json!({"tracks": tracks, "from": from, "to": to}))?.as_i64()
    }
}
