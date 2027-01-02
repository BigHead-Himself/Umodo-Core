//! Things that an app keeps and that aren't files: events, foods, exercises. They live in Umodex; here is a copy of all of
//! some kinds, which is always there to be drawn.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use umodo_formats::time::{read_utc, utc_text};
use crate::Cx;

/// An item with what is said about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub id: String,
    pub kind: String,
    pub infos: Map<String, Value>,
    /// Its file, if it has one.
    pub file: Option<String>,
}

impl Thing {
    pub fn title(&self) -> &str {
        self.text("title")
    }
    pub fn text(&self, k: &str) -> &str {
        self.infos.get(k).and_then(Value::as_str).unwrap_or("")
    }
    pub fn number(&self, k: &str) -> Option<f64> {
        match self.infos.get(k)? {
            Value::String(s) => s.trim().parse().ok(),
            v => v.as_f64(),
        }
    }
    pub fn flag(&self, k: &str) -> bool {
        self.infos.get(k).is_some_and(|v| v.as_bool().unwrap_or(false))
    }
    /// One value or several.
    pub fn list(&self, k: &str) -> Vec<String> {
        match self.infos.get(k) {
            Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
            _ => vec![],
        }
    }
    pub fn time(&self, k: &str) -> Option<i64> {
        read_utc(self.text(k))
    }
    /// A value that is made of several.
    pub fn whole(&self, k: &str) -> &Value {
        self.infos.get(k).unwrap_or(&Value::Null)
    }

    fn read(v: &Value) -> Option<Thing> {
        Some(Thing { id: v["id"].as_str()?.into(), kind: v["kind"].as_str()?.into(), infos: v["infos"].as_object()?.clone(), file: v["file"].as_str().map(String::from) })
    }
}

/// A moment as an info has it.
pub fn moment(t: i64) -> Value {
    json!(utc_text(t))
}

/// What brings things back to how they were.
struct Step {
    text: String,
    acts: Vec<Value>,
}

/// All things of some kinds.
#[derive(Default)]
pub struct Items {
    kinds: Vec<String>,
    all: BTreeMap<String, Thing>,
    /// Counts up with every change.
    pub mark: u64,
    stale: bool,
    /// They aren't there yet, and why.
    pub waits: Option<String>,
    steps: Vec<Step>,
}

/// What a kind of thing has several values of has to be said as such; nothing takes a value away.
fn sorted(infos: Map<String, Value>) -> (Map<String, Value>, Map<String, Value>) {
    infos.into_iter().partition(|(_, v)| !(v.is_null() || v.as_str() == Some("") || v.as_array().is_some_and(|a| a.is_empty())))
}

impl Items {
    pub fn new(kinds: &[&str]) -> Items {
        Items { kinds: kinds.iter().map(|k| k.to_string()).collect(), stale: true, waits: Some("Reading…".into()), ..Default::default() }
    }

    /// For `Meanwhile`, whose contexts and times were worked out from them.
    pub fn kinds(&self) -> Vec<String> {
        self.kinds.clone()
    }

    /// To be told of every event of the app.
    pub fn event(&mut self, name: &str) {
        self.stale |= name == "items";
    }

    /// Asks for them again if somebody has said something. Once per frame.
    pub fn keep(&mut self, cx: &Cx) {
        if !std::mem::take(&mut self.stale) {
            return;
        }
        match cx.call("item.all", json!({"kinds": self.kinds})) {
            Ok(v) => {
                let all: BTreeMap<String, Thing> = v.as_array().into_iter().flatten().filter_map(Thing::read).map(|t| (t.id.clone(), t)).collect();
                if all != self.all || self.waits.is_some() {
                    self.all = all;
                    self.mark += 1;
                }
                self.waits = None;
            }
            // The event "items" comes as soon as they are there.
            Err(e) => self.waits = Some(e),
        }
    }

    pub fn all(&self) -> impl Iterator<Item = &Thing> {
        self.all.values()
    }
    pub fn of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Thing> {
        self.all.values().filter(move |t| t.kind == kind)
    }
    pub fn get(&self, id: &str) -> Option<&Thing> {
        self.all.get(id)
    }
    /// By its title, as people write it.
    pub fn named(&self, kind: &str, title: &str) -> Option<&Thing> {
        let t = title.trim().to_lowercase();
        self.all.values().find(|x| x.kind == kind && x.title().to_lowercase() == t)
    }

    fn say(&mut self, cx: &mut Cx, acts: Vec<Value>) -> Vec<Option<String>> {
        match cx.call("item.say", json!({"acts": acts})) {
            Ok(v) => v.as_array().into_iter().flatten().map(|v| v.as_str().map(String::from)).collect(),
            Err(e) => {
                cx.toast("circle-alert", e);
                self.stale = true;
                vec![]
            }
        }
    }

    fn back_of(t: &Thing, keys: impl Iterator<Item = String>) -> Value {
        let (mut set, mut drop) = (Map::new(), Map::new());
        for k in keys {
            match t.infos.get(&k) {
                Some(v) => { set.insert(k, v.clone()); }
                None => { drop.insert(k, json!(true)); }
            }
        }
        json!({"item": t.id, "set": set, "drop": drop})
    }

    /// Several things get other values at once: null takes one away. `text` says how it is after it was taken back; without
    /// it, it can't be.
    pub fn put_all(&mut self, cx: &mut Cx, l: Vec<(String, Map<String, Value>)>, text: &str) {
        let (mut acts, mut back) = (vec![], vec![]);
        for (id, infos) in l {
            let Some(t) = self.all.get_mut(&id) else { continue };
            let infos: Map<String, Value> = infos.into_iter().filter(|(k, v)| t.infos.get(k) != Some(v) && !(v.is_null() && !t.infos.contains_key(k))).collect();
            if infos.is_empty() {
                continue;
            }
            back.push(Items::back_of(t, infos.keys().cloned()));
            let (set, drop) = sorted(infos);
            for (k, v) in &set {
                t.infos.insert(k.clone(), v.clone());
            }
            for k in drop.keys() {
                t.infos.shift_remove(k);
            }
            let gone: Map<String, Value> = drop.into_iter().map(|(k, _)| (k, json!(true))).collect();
            acts.push(json!({"item": id, "set": set, "drop": gone}));
        }
        if acts.is_empty() {
            return;
        }
        self.mark += 1;
        self.say(cx, acts);
        if !text.is_empty() {
            self.steps.push(Step { text: text.into(), acts: back });
        }
    }

    pub fn put(&mut self, cx: &mut Cx, id: &str, infos: Map<String, Value>, text: &str) {
        self.put_all(cx, vec![(id.into(), infos)], text);
    }

    /// One info of one thing.
    pub fn set(&mut self, cx: &mut Cx, id: &str, key: &str, v: Value) {
        self.put(cx, id, [(key.to_string(), v)].into_iter().collect(), "It is as before");
    }

    /// A new thing.
    pub fn make(&mut self, cx: &mut Cx, kind: &str, infos: Map<String, Value>, text: &str) -> Option<String> {
        self.make_all(cx, vec![(kind.into(), infos)], text).pop()
    }

    pub fn make_all(&mut self, cx: &mut Cx, l: Vec<(String, Map<String, Value>)>, text: &str) -> Vec<String> {
        let l: Vec<_> = l.into_iter().map(|(k, m)| (k, sorted(m).0)).collect();
        let ids: Vec<String> = self.say(cx, l.iter().map(|(k, m)| json!({"is": k, "set": m})).collect()).into_iter().flatten().collect();
        for (id, (kind, infos)) in ids.iter().zip(l) {
            self.all.insert(id.clone(), Thing { id: id.clone(), kind, infos, file: None });
        }
        self.mark += 1;
        if !text.is_empty() && !ids.is_empty() {
            self.steps.push(Step { text: text.into(), acts: ids.iter().map(|i| json!({"item": i, "gone": true})).collect() });
        }
        ids
    }

    /// They go. A toast offers to bring them back: the app's command "undo".
    pub fn remove(&mut self, cx: &mut Cx, ids: &[String], what: &str) {
        let l: Vec<Thing> = ids.iter().filter_map(|i| self.all.remove(i)).collect();
        if l.is_empty() {
            return;
        }
        self.mark += 1;
        self.say(cx, l.iter().map(|t| json!({"item": t.id, "gone": true})).collect());
        self.steps.push(Step { text: format!("{what} is back"), acts: l.iter().map(|t| json!({"item": t.id, "is": t.kind, "set": t.infos})).collect() });
        cx.undo_toast("trash-2", format!("{what} is deleted"), "undo", Value::Null);
    }

    /// Takes back the last step. False: there is none.
    pub fn undo(&mut self, cx: &mut Cx) -> bool {
        let Some(s) = self.steps.pop() else { return false };
        self.say(cx, s.acts);
        self.stale = true;
        self.keep(cx);
        cx.toast("undo-2", s.text);
        true
    }
}
