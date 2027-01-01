//! Drawdoos on disk, in Umodo's file formats (`umodo_formats`, and the pages in the folder `formats`):
//! - `<name>.draw`, the drawdoo as it is now (`draw/1`): JSON that says what is there in words an AI understands too.
//! - `<name>.draw.tcore`, its history (`track/1`): one line per step, with who did it and only what is different, so that
//!   every step can be taken back.
//! - `_space/id.json` in the folder of the piece of work that it belongs to (a space): which one that is.
//!
//! [`Open`] is a drawdoo that a program has open. Nothing on disk is kept open or locked: whoever saves takes in what others
//! have changed meanwhile. What this crate doesn't know (keys of a newer version, or of a plugin) stays in the file.
//!
//! Numbering (drawdoo-#####, space-#####), where the drawdoos folder is and when Drawdoo was active are
//! Drawdoo's business, not the format's.

use crate::form::{self, Looks, Names};
use crate::model::{Doc, Id, Ids, Object, Point, auto_name};
use crate::ops::{self, Change, Op};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, io};
use umodo_formats::doc::{Access, File, NotRead};
use umodo_formats::history::{self, History, Past, bare};
use umodo_formats::merge::patch;
use umodo_formats::schema::Problem;
use umodo_formats::types::draw::{self as f, Drawing};
// Not to be mixed up with the space that a drawing's coordinates are in, `model::Space`.
use umodo_formats::types::own::Space;
use umodo_formats::types::track::{Moment, Record};
use umodo_formats::{ids, time};

/// How the name of a drawdoo's file ends.
pub const ENDING: &str = ".draw";
/// What its steps are called in a track that holds other things too.
pub const STEP: &str = "draw.op";

/// `<folder>/<name>.draw`
pub fn path_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}{ENDING}"))
}

/// The name of a drawdoo's file without its ending. None: it isn't one.
pub fn name_of(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()?.strip_suffix(ENDING).filter(|n| !n.is_empty())
}

/// What came of saving.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    /// Another program had changed the drawdoo meanwhile, and what it did is in it now: take [`Open::doc`] and [`Open::ops`]
    /// anew.
    pub joined: bool,
    /// The file was of an older version. This is a copy of it.
    pub copy: Option<PathBuf>,
}

/// A drawdoo that a program has open: what its files say, and which of the objects there is which one in the program.
pub struct Open {
    file: File<Drawing>,
    history: History,
    names: Names,
    ids: Ids,
    /// The file as it is to be saved, with everything in it.
    now: Value,
    /// What the history says about the file itself (`history::bare`), without its objects.
    head: Value,
    /// The objects as `now` says them.
    shown: HashMap<Id, Object>,
    /// The number of the last step of the program that is written down.
    noted: u64,
}

fn typed(v: &Value) -> Option<f::Object> {
    f::Object::deserialize(v).ok().filter(|o| !o.points.is_empty())
}

fn json<T: Serialize>(t: &T) -> Value {
    serde_json::to_value(t).unwrap_or_default()
}

fn list(v: &Value) -> &[Value] {
    v["objects"].as_array().map_or(&[], |l| l)
}

/// The file without its objects, as the history has it.
fn head(now: &Value) -> Value {
    let keys = now.as_object().into_iter().flatten().filter(|(k, _)| *k != "objects");
    bare(&Value::Object(keys.map(|(k, v)| (k.clone(), v.clone())).collect()))
}

fn last(h: &History) -> u64 {
    h.steps.last().and_then(|s| s.seq).unwrap_or(0)
}

fn ms(s: &Record) -> i64 {
    s.t.micros().unwrap_or(0).div_euclid(1000)
}

impl Default for Open {
    fn default() -> Open {
        Open::new()
    }
}

impl Open {
    /// For a drawdoo that has no file yet.
    pub fn new() -> Open {
        let now = json!({"umodo": "draw/1", "made": null, "changed": null, "seq": 0, "space": {"on": "screen"}, "objects": []});
        let (file, history) = (File::new(Drawing::default()), History::new("", Some(STEP)));
        Open { file, history, names: Names::default(), ids: Ids::default(), head: head(&now), now, shown: HashMap::new(), noted: 0 }
    }

    /// Reads a drawdoo. Objects that can't be read are left out, and stay in the file as they are.
    pub fn load(path: &Path) -> Result<(Open, Doc), String> {
        let say = |e: NotRead| format!("{}: {e}", path.display());
        let mut file = File::<Drawing>::load(path).map_err(say)?;
        let history = History::load(path, Some(STEP)).unwrap_or_else(|e| {
            if file.access == Access::Full {
                file.access = Access::Look(format!("Its history can't be read, so nothing can be added to it. {e}"));
            }
            History::new(&path.to_string_lossy(), Some(STEP))
        });
        let mut now = file.json();
        // The history is written first. If a crash came before the drawing, its last steps are missing there.
        if let Some(have) = now["seq"].as_u64().filter(|n| *n < last(&history) && !later(path, &History::beside(path))) {
            let missing = history.steps.iter().filter(|s| s.seq.is_some_and(|n| n > have));
            missing.for_each(|s| drop(history::apply(&mut now, &s.changes)));
        }
        let mut open = Open { file, history, now, ..Open::new() };
        let doc = open.take_in(name_of(path).unwrap_or_default());
        // Somebody may have changed it by hand since.
        open.history.catch_up(path, &open.now);
        open.noted = last(&open.history);
        open.know_all();
        let (ids, last_seq) = (open.ids, open.noted);
        Ok((open, Doc { ids, last_seq, ..doc }))
    }

    /// Objects that are gone keep their numbers too.
    fn know_all(&mut self) {
        for c in self.history.steps.iter().flat_map(|s| &s.changes) {
            if let (Some(id), Some(v)) = (&c.id, c.added.as_ref().or(c.removed.as_ref())) {
                if v.get("object").is_some() {
                    self.names.enter(id, v["name"].as_str(), &mut self.ids);
                }
            }
        }
    }

    /// The objects of the file, after it was read or joined.
    fn take_in(&mut self, name: &str) -> Doc {
        let mut now = std::mem::take(&mut self.now);
        self.give_ids(&mut now);
        self.now = now;
        self.head = head(&self.now);
        let like = std::mem::take(&mut self.shown);
        let doc = read(&self.now, name, last(&self.history), &mut self.names, &mut self.ids, &like);
        self.shown = doc.objects.iter().map(|o| (o.id, o.clone())).collect();
        doc
    }

    /// The drawdoo as its files say it. An object keeps its number for as long as it is open.
    pub fn doc(&mut self, name: &str) -> Doc {
        let mut names = self.names.clone();
        Doc { on_disk: true, ..read(&self.now, name, last(&self.history), &mut names, &mut self.ids, &self.shown) }
    }

    /// Whether another program has written the file since it was read or saved here. To have that, it is loaded again, or saved.
    /// None: it can't be read now.
    pub fn is_other(&self, path: &Path) -> Option<bool> {
        self.file.is_other(path)
    }

    /// Why it can't be saved: a newer version of Umodo wrote it. None: it can.
    pub fn only_look(&self) -> Option<&str> {
        match &self.file.access {
            Access::Full => None,
            Access::Look(why) => Some(why),
        }
    }

    /// What is wrong or odd in the file.
    pub fn problems(&self) -> Vec<Problem> {
        self.file.problems()
    }

    /// What an object is called in the files.
    pub fn name(&self, id: Id) -> Option<&str> {
        self.names.name(id)
    }

    pub fn id(&self, name: &str) -> Option<Id> {
        self.names.id(name)
    }

    /// The same as `name`, also for a new object that isn't saved yet.
    pub fn give_name(&mut self, id: Id) -> &str {
        self.names.give(id)
    }

    /// The text of the file, as it was read or saved last.
    pub fn text(&self) -> String {
        umodo_formats::json::print(&self.now)
    }

    /// The steps of its history, as programs work with them. The points of earlier states get numbers too, so those that `doc`
    /// gives out next come after them.
    pub fn ops(&mut self, doc: &mut Doc) -> Vec<Op> {
        self.ids = most(self.ids, doc.ids);
        let mut past = Past::new(bare(&self.now));
        let mut is: HashMap<Id, Object> = self.shown.clone();
        let mut order: Option<Vec<Id>> = None;
        let made = self.now["made"].as_str().and_then(form::read_time).unwrap_or(0);
        let in_order = |past: &Past, names: &Names, is: &HashMap<Id, Object>| -> Vec<Id> { list(past.file()).iter().filter_map(|v| names.id(v["id"].as_str()?)).filter(|id| is.contains_key(id)).collect() };
        let mut out: Vec<Op> = Vec::with_capacity(self.history.steps.len());
        for s in self.history.steps.iter().rev() {
            past.back(s);
            // Which objects it was about. A change of something within one says only what that is called.
            let mut about: Vec<Id> = vec![];
            let mut all = false;
            // That another one is above it now is told by the order.
            let layer: HashSet<&str> = s.changes.iter().filter(|c| c.from.is_some() && c.now.is_empty()).filter_map(|c| c.id.as_deref()).collect();
            for id in s.changes.iter().filter_map(|c| c.id.as_deref()) {
                match self.names.id(id) {
                    Some(n) if !about.contains(&n) && !layer.contains(id) => about.push(n),
                    Some(_) => {}
                    None => all = true,
                }
            }
            if all {
                about = is.keys().copied().chain(list(past.file()).iter().filter_map(|v| self.names.id(v["id"].as_str()?))).collect::<HashSet<_>>().into_iter().collect();
                about.sort();
            }
            let mut changes = vec![];
            for id in about {
                let name = self.names.name(id).unwrap_or_default().to_string();
                let after = is.get(&id).cloned();
                let before = past.thing(&name).and_then(typed).map(|o| {
                    let mut b = form::read_object(&o, &name, &mut self.names, &mut self.ids, made);
                    b.parent = o.r#in.as_deref().and_then(|p| self.names.id(p)).filter(|p| *p != id);
                    if let Some(a) = &after {
                        same_points(&mut b, a, &mut self.ids);
                        // The history doesn't say when an object was changed, for that is when the step was.
                        b.modified = b.modified.max(b.created);
                    }
                    b
                });
                match &before {
                    Some(b) => is.insert(id, b.clone()),
                    None => is.remove(&id),
                };
                if (before.is_some() || after.is_some()) && !(all && before == after) {
                    changes.push(Change { id, before, after });
                }
            }
            let mut places = None;
            if all || s.changes.iter().any(|c| c.place.is_some() || c.from.is_some() || c.added.is_some() || c.removed.is_some()) {
                let after = order.take().unwrap_or_else(|| in_order_after(&self.now, &self.names, &self.shown));
                let before = in_order(&past, &self.names, &is);
                // Whoever only knows the changes puts what comes on top, one after the other.
                let at = |l: &[Id]| l.iter().enumerate().map(|(i, id)| (*id, i)).collect::<HashMap<Id, usize>>();
                let (was, now) = (at(&before), at(&after));
                changes.sort_by_key(|c| if c.before.is_some() { (0, was.get(&c.id).copied()) } else { (1, now.get(&c.id).copied()) });
                places = ops::order(before.clone(), after);
                order = Some(before);
            }
            out.push(op(s, changes, places));
        }
        out.reverse();
        // When an object was changed last, as far as the steps tell.
        let mut at: HashMap<Id, i64> = HashMap::new();
        for op in &mut out {
            for c in &mut op.changes {
                if let Some(b) = c.before.as_mut() {
                    b.modified = at.get(&c.id).copied().unwrap_or(b.created);
                }
                if let Some(a) = c.after.as_mut() {
                    a.modified = op.t;
                }
                at.insert(c.id, op.t);
            }
        }
        doc.ids = self.ids;
        out
    }

    /// The drawdoo as it was at this time (Unix ms), and how many steps were done since.
    pub fn at(&self, name: &str, until: i64) -> (Doc, usize) {
        let (v, n) = self.back_to(until);
        (self.read(&v, name), n)
    }

    /// The same as the text of a file, to be kept somewhere else: its pictures are named by their whole paths. `folder`: that of
    /// the drawdoo.
    pub fn text_at(&self, name: &str, until: i64, folder: &Path, looks: impl Fn(&Object, &Doc) -> Option<Looks>) -> String {
        let (mut v, _) = self.back_to(until);
        let doc = self.read(&v, name);
        let home = home(&folder.join("x"));
        for v in v["objects"].as_array_mut().into_iter().flatten() {
            for at in ["/media/file/file", "/media/file"] {
                if let Some(f) = v.pointer_mut(at).filter(|f| f.is_string()) {
                    *f = home.folder.join(f.as_str().unwrap_or_default()).to_string_lossy().replace('\\', "/").into();
                }
            }
            let Some(o) = v["id"].as_str().and_then(|n| self.names.id(n)).and_then(|id| doc.get(id)) else { continue };
            if let Some(l) = looks(o, &doc) {
                v["looks"] = json(&form::put_looks(&l, |id| self.names.name(id).map(Into::into)));
            }
        }
        umodo_formats::json::print(&v)
    }

    fn back_to(&self, until: i64) -> (Value, usize) {
        let mut past = Past::new(bare(&self.now));
        let mut n = 0;
        let later = self.history.steps.iter().rev().take_while(|s| ms(s) > until);
        for s in later.clone() {
            past.back(s);
            n += usize::from(!s.changes.is_empty());
        }
        let mut v = past.file().clone();
        let of = self.history.steps.iter().rev().nth(later.count());
        v["changed"] = of.map(ms).or_else(|| form::read_time(v["made"].as_str()?)).map(form::time_text).into();
        v["seq"] = of.and_then(|s| s.seq).unwrap_or(0).into();
        (v, n)
    }

    fn read(&self, v: &Value, name: &str) -> Doc {
        let (mut names, mut ids) = (self.names.clone(), self.ids);
        read(v, name, v["seq"].as_u64().unwrap_or(0), &mut names, &mut ids, &self.shown)
    }

    /// Writes the drawdoo and its new steps down. Steps that are written down already are skipped, and changes that no step
    /// speaks of get one of their own. `looks`: what an object looks like, for readers that can't draw; None: unknown.
    pub fn save(&mut self, path: &Path, doc: &Doc, steps: &[Op], looks: impl Fn(&Object) -> Option<Looks>) -> Result<Saved, String> {
        if let Some(why) = self.only_look() {
            return Err(why.into());
        }
        let saved = self.history.steps.len();
        self.history.renamed(&path.to_string_lossy());
        let (renumbered, changed) = self.put(doc, steps, &home(path));
        self.describe(&looks, &changed);
        let mut done = Saved { joined: renumbered, copy: None };
        // The steps that the drawdoo on disk had when it was read last, and all that are there now, if somebody else wrote some.
        let mut before: Option<History> = None;
        let mut there: Vec<Record> = vec![];
        loop {
            // Others write the history first and the drawdoo after it. This looks the other way round, so that no step is missing.
            let written = history::written(path).unwrap_or(i64::MAX);
            let was = self.file.reread(path)?;
            let more = self.history.reread(path)?;
            if was.is_some() || more.is_some() {
                there = more.unwrap_or(there);
                let before = before.get_or_insert_with(|| self.history.first(saved));
                let mut by_hand = None;
                if let Some(was) = was {
                    let mut now = self.file.on_disk().clone();
                    self.give_ids(&mut now);
                    // What their steps lead to. (The last ones may not be in the drawdoo yet, if somebody is just saving.)
                    let have = now["seq"].as_u64().unwrap_or(0);
                    let steps: Vec<Record> = there.iter().filter(|s| s.seq.is_some_and(|n| n <= have)).cloned().collect();
                    let mut told = bare(&was);
                    before.take_in(Some(&mut told), before.new_in(&steps));
                    // Whoever changed it by hand left no step.
                    let changes = history::diff(&told, &bare(&now));
                    if !changes.is_empty() {
                        by_hand = Some(history::by_hand(changes, written, before.last_time()));
                        before.add(by_hand.clone().unwrap());
                    }
                    self.take_looks(&now);
                }
                let mut new = self.history.new_in(&there);
                new.extend(by_hand);
                done.joined |= !new.is_empty();
                self.history.take_in(Some(&mut self.now), new);
                history::order_like(&mut self.now, self.file.on_disk());
                self.take_in(&doc.name);
                self.know_all();
                self.describe(&looks, &HashSet::new());
                // Another time of a change is something new too.
                done.joined |= doc.objects.iter().any(|o| self.shown.get(&o.id).is_some_and(|s| s.modified != o.modified));
            }
            if !self.history.save_alone(path)? {
                continue;
            }
            self.now["seq"] = last(&self.history).into();
            if !self.file.put(self.now.clone()) {
                return Err(format!("{}: this can't be written as a drawdoo", path.display()));
            }
            if let Some(saved) = self.file.save_alone(path)? {
                done.copy = saved.copy;
                break;
            }
        }
        self.noted = last(&self.history);
        Ok(done)
    }

    /// Of the objects that somebody else has changed, what follows from the rest: how they look, and when that was.
    fn take_looks(&mut self, theirs: &Value) {
        let there: HashMap<&str, &Value> = list(theirs).iter().filter_map(|v| Some((v["id"].as_str()?, v))).collect();
        let at = |v: &Value| v["changed"].as_str().and_then(form::read_time);
        if at(&self.now) < at(theirs) {
            self.now["changed"] = theirs["changed"].clone();
        }
        for v in self.now["objects"].as_array_mut().into_iter().flatten() {
            let Some(o) = v["id"].as_str().and_then(|id| there.get(id)).filter(|o| at(v) < at(o)) else { continue };
            let Some(m) = v.as_object_mut() else { continue };
            for k in ["changed", "looks"] {
                match o.get(k) {
                    Some(x) => drop(m.insert(k.into(), x.clone())),
                    None => drop(m.shift_remove(k)),
                }
            }
        }
    }

    /// Gives an id and a name to the objects that have none, or that of another. They were added by hand.
    fn give_ids(&mut self, v: &mut Value) {
        let mut have: HashSet<String> = list(v).iter().filter_map(|v| v["id"].as_str()).map(Into::into).collect();
        let (n, mut seen) = (have.len(), HashSet::new());
        // Those that have a name keep the number in it.
        for v in list(v) {
            if let (Some(id), Some(name)) = (v["id"].as_str(), v["name"].as_str()) {
                self.names.enter(id, Some(name), &mut self.ids);
            }
        }
        for v in v["objects"].as_array_mut().into_iter().flatten() {
            let Some(o) = typed(v) else { continue };
            let id = v["id"].as_str().unwrap_or("");
            if id.is_empty() || !seen.insert(id.to_string()) {
                let new = ids::of(&v.to_string(), n, |x| have.contains(x));
                have.insert(new.clone());
                seen.insert(new.clone());
                v["id"] = new.into();
            }
            if o.name.as_deref().is_none_or(str::is_empty) {
                let id = self.names.enter(v["id"].as_str().unwrap_or(""), None, &mut self.ids);
                v["name"] = auto_name(form::kind(o.object), id).into();
            }
        }
    }

    /// The drawdoo as text, for a program that passes it on without a file: to the clipboard, to another program.
    pub fn text_of(doc: &Doc, folder: &Path, looks: impl Fn(&Object) -> Option<Looks>) -> String {
        let mut open = Open::new();
        let (_, changed) = open.put(doc, &[], &home(&folder.join("x")));
        open.describe(&looks, &changed);
        open.now.as_object_mut().map(|m| m.shift_remove("seq"));
        open.text()
    }

    /// The drawdoo in such a text.
    pub fn read_text(text: &str, name: &str) -> Result<Doc, String> {
        let file = File::<Drawing>::read(text).map_err(|e| e.to_string())?;
        let mut open = Open { now: file.json(), file, ..Open::new() };
        Ok(Doc { on_disk: false, ..open.take_in(name) })
    }

    /// Takes the drawdoo of the program and its new steps into `now`, `shown` and the history. Returns whether a step has
    /// another number than in the program, and which objects have changed.
    fn put(&mut self, doc: &Doc, steps: &[Op], home: &Home) -> (bool, HashSet<Id>) {
        if self.now["made"].is_null() {
            self.now["made"] = form::time_text(doc.created).into();
        }
        let was = f::Space::deserialize(&self.now["space"]).unwrap_or_default();
        let space = form::put_space(&was, &doc.space);
        if space != was {
            self.now["space"] = patch(&self.now["space"], &json(&was), &json(&space));
        }
        if self.history.steps.is_empty() && list(&self.now).is_empty() {
            self.head = head(&self.now);
        }
        self.ids = most(self.ids, doc.ids);
        let mut changed: HashSet<Id> = HashSet::new();
        let mut renumbered = false;
        let noted = self.noted;
        for op in steps.iter().filter(|op| op.seq == 0 || op.seq > noted) {
            renumbered |= self.step(op, home) != op.seq;
            changed.extend(op.changes.iter().map(|c| c.id));
        }
        // What no step speaks of.
        let was = in_order_after(&self.now, &self.names, &self.shown);
        if was.len() != doc.objects.len() || was.iter().zip(&doc.objects).any(|(id, o)| *id != o.id || self.shown[id] != *o) {
            let before: Vec<Object> = was.iter().map(|id| self.shown[id].clone()).collect();
            let (changes, order) = ops::diff(&before, &doc.objects);
            changed.extend(changes.iter().map(|c| c.id));
            self.step(&Op { t: doc.modified, action: "changed".into(), changes, order, ..Op::default() }, home);
            // What differs by less than the file says is no change.
            if self.history.steps.last().is_some_and(|s| s.changes.is_empty()) {
                self.history.steps.pop();
            } else {
                renumbered |= !steps.is_empty();
            }
        }
        self.noted = self.noted.max(steps.iter().map(|s| s.seq).max().unwrap_or(0));
        self.now["changed"] = form::time_text(doc.modified).into();
        self.now["seq"] = last(&self.history).into();
        (renumbered, changed)
    }

    /// Writes down what the objects look like. Of those that have changed, an old description goes if there is no new one.
    fn describe(&mut self, looks: impl Fn(&Object) -> Option<Looks>, changed: &HashSet<Id>) {
        for v in self.now["objects"].as_array_mut().into_iter().flatten() {
            let Some(o) = v["id"].as_str().and_then(|n| self.names.id(n)).and_then(|id| self.shown.get(&id)) else { continue };
            match looks(o) {
                Some(l) => {
                    let was = f::LooksLike::deserialize(&v["looks"]).unwrap_or_default();
                    let new = json(&form::put_looks(&l, |id| self.names.name(id).map(Into::into)));
                    v["looks"] = if v.get("looks").is_some() { patch(&v["looks"], &json(&was), &new) } else { new };
                }
                None if changed.contains(&o.id) => drop(v.as_object_mut().map(|m| m.shift_remove("looks"))),
                None => {}
            }
        }
    }

    /// Notes one step. Returns its number.
    fn step(&mut self, op: &Op, home: &Home) -> u64 {
        let mut all: Vec<Value> = match self.now["objects"].take() {
            Value::Array(l) => l,
            _ => vec![],
        };
        let n = all.len();
        // The history only needs to see what is different, and what lies beside something that comes or goes.
        let mut seen: HashSet<usize> = if op.order.is_some() { (0..n).collect() } else { HashSet::new() };
        let mut before: Vec<(usize, Value)> = vec![];
        let mut at: HashMap<String, usize> = HashMap::new();
        if op.changes.len() > 20 {
            at = all.iter().enumerate().filter_map(|(i, v)| Some((v["id"].as_str()?.to_string(), i))).collect();
        }
        let mut gone = HashSet::new();
        for c in &op.changes {
            let i = self.names.name(c.id).and_then(|n| if op.changes.len() > 20 { at.get(n).copied() } else { all.iter().position(|v| v["id"] == n) });
            if let Some(i) = i.filter(|i| *i < n && !before.iter().any(|b| b.0 == *i)) {
                before.push((i, all[i].clone()));
            }
            let Some(o) = &c.after else {
                self.shown.remove(&c.id);
                if let Some(i) = i {
                    gone.insert(i);
                    seen.extend([i.saturating_sub(1), i + 1]);
                }
                continue;
            };
            let old = match i {
                Some(i) => Some(all[i].clone()),
                // It was there once: what this crate doesn't know about it comes back with it.
                None => self.names.name(c.id).and_then(|n| self.history.steps.iter().rev().flat_map(|s| &s.changes).find(|c| c.id.as_deref() == Some(n) && c.removed.is_some())).and_then(|c| c.removed.clone()),
            };
            let was = old.as_ref().and_then(typed);
            let new = json(&form::put_object(o, was.as_ref(), &mut self.names, |a, old| home.link(a, old)));
            let new = match (&old, &was) {
                (Some(old), Some(was)) => patch(old, &json(was), &new),
                _ => new,
            };
            match i {
                Some(i) => {
                    gone.remove(&i);
                    all[i] = new;
                }
                None => {
                    at.insert(new["id"].as_str().unwrap_or_default().into(), all.len());
                    seen.insert(n.saturating_sub(1));
                    all.push(new);
                }
            }
            self.shown.insert(c.id, o.clone());
        }
        let changed: HashSet<usize> = before.iter().map(|b| b.0).collect();
        // Of what stays as it is, the history only sees that it is there.
        let sign = |v: &Value| if v["id"].is_string() { json!({"id": v["id"]}) } else { v.clone() };
        before.extend(seen.iter().filter(|i| **i < n && !changed.contains(i)).map(|i| (*i, sign(&all[*i]))));
        before.sort_by_key(|b| b.0);
        // What lies beside something that is gone was only looked at, unless it is gone too.
        let mut i = 0;
        let mut kept = vec![];
        all.retain(|_| {
            i += 1;
            let stays = !gone.contains(&(i - 1));
            kept.extend(stays.then_some(i - 1));
            stays
        });
        let mut marked: Vec<(usize, Value)> = kept.into_iter().zip(all).collect();
        if let Some([_, after]) = &op.order {
            marked = in_this_order(marked, after, &self.names);
        }
        let after: Vec<Value> = marked.iter().filter_map(|(i, v)| if *i >= n || changed.contains(i) { Some(v.clone()) } else { seen.contains(i).then(|| sign(v)) }).collect();
        self.now["objects"] = marked.into_iter().map(|m| m.1).collect();
        let whole = |head: &Value, objects: Vec<Value>| {
            let mut v = head.clone();
            v["objects"] = objects.into();
            bare(&v)
        };
        let head = head(&self.now);
        let changes = history::diff(&whole(&self.head, before.into_iter().map(|b| b.1).collect()), &whole(&head, after));
        self.head = head;
        let (action, note) = match op.action.as_str() {
            "undo" => ("took back", op.note.strip_prefix("undid: ")),
            "redo" => ("did again", op.note.strip_prefix("redid: ")),
            a => (a, None),
        };
        let end = op.path.last().map_or(0.0, |p| p[2]);
        let step = Record {
            t: Moment::Micros(op.t * 1000),
            by: Some(op.by.clone().unwrap_or("user".into())),
            did: Some(action.into()),
            note: Some(note.unwrap_or(&op.note).to_string()).filter(|n| !n.is_empty()),
            changes,
            path: op.path.iter().map(|p| [(p[0] * 100.0).round() / 100.0, (p[1] * 100.0).round() / 100.0, (p[2] - end).round()]).collect(),
            undoes: op.of.filter(|_| op.action == "undo"),
            redoes: op.of.filter(|_| op.action == "redo"),
            v: op.data.clone(),
            ..Record::default()
        };
        self.history.add(step).seq.unwrap_or(0)
    }
}

fn most(a: Ids, b: Ids) -> Ids {
    Ids { next_object: a.next_object.max(b.next_object), next_point: a.next_point.max(b.next_point) }
}

/// The shown objects of the file, from the back to the front.
fn in_order_after(now: &Value, names: &Names, shown: &HashMap<Id, Object>) -> Vec<Id> {
    list(now).iter().filter_map(|v| names.id(v["id"].as_str()?)).filter(|id| shown.contains_key(id)).collect()
}

/// Puts the objects in this order. What isn't shown, because it couldn't be read, stays behind what it was behind.
fn in_this_order(all: Vec<(usize, Value)>, order: &[Id], names: &Names) -> Vec<(usize, Value)> {
    let at: HashMap<Id, usize> = order.iter().enumerate().map(|(i, id)| (*id, i + 1)).collect();
    sorted_by(all, |v| v.1["id"].as_str().and_then(|n| names.id(n)).and_then(|id| at.get(&id)).copied())
}

/// Sorted by their places. What has none stays behind what it was behind.
fn sorted_by<T>(all: Vec<T>, place: impl Fn(&T) -> Option<usize>) -> Vec<T> {
    let mut last = 0;
    let mut keyed: Vec<(usize, T)> = all
        .into_iter()
        .map(|v| {
            last = place(&v).unwrap_or(last);
            (last, v)
        })
        .collect();
    keyed.sort_by_key(|x| x.0);
    keyed.into_iter().map(|x| x.1).collect()
}

/// A step as programs work with it.
fn op(s: &Record, changes: Vec<Change>, order: Option<[Vec<Id>; 2]>) -> Op {
    let note = s.note.clone().unwrap_or_default();
    let (action, note, of) = match (s.undoes, s.redoes) {
        (Some(n), _) => ("undo", format!("undid: {note}"), Some(n)),
        (_, Some(n)) => ("redo", format!("redid: {note}"), Some(n)),
        _ => (s.did.as_deref().unwrap_or("changed"), note, None),
    };
    let start = s.path.first().map_or(0.0, |p| p[2]);
    Op {
        seq: s.seq.unwrap_or(0),
        t: ms(s),
        by: s.by.clone().filter(|b| b != "user"),
        action: action.into(),
        note,
        changes,
        order,
        path: s.path.iter().map(|p| [p[0], p[1], p[2] - start]).collect(),
        of,
        data: s.v.clone(),
    }
}

/// Points have no names in the file. Those that are at the same place in the line as in a later state of the object are the
/// same.
fn same_points(o: &mut Object, like: &Object, ids: &mut Ids) {
    fn give(ps: &mut [Point], like: &[Point], ids: &mut Ids) {
        let (n, m) = (ps.len(), like.len());
        let same = |a: &Point, b: &Point| (a.x - b.x).abs() < 0.006 && (a.y - b.y).abs() < 0.006;
        let front = if n == m { n } else { ps.iter().zip(like).take_while(|(a, b)| same(a, b)).count() };
        let back = if n == m { 0 } else { ps[front..].iter().rev().zip(like[front..].iter().rev()).take_while(|(a, b)| same(a, b)).count() };
        for (i, p) in ps.iter_mut().enumerate() {
            let twin = if i < front { like.get(i) } else if i >= n - back { like.get(i + m - n) } else { None };
            match twin {
                Some(t) => (p.id, p.created, p.modified) = (t.id, t.created, t.modified),
                None => p.id = ids.point(),
            }
        }
    }
    give(&mut o.points, &like.points, ids);
    if let (Some(b), Some(l)) = (&mut o.born, &like.born) {
        give(&mut b.points, &l.points, ids);
    }
}

/// What the JSON of a drawdoo says. `like`: objects as the program knows them already.
fn read(v: &Value, name: &str, last_seq: u64, names: &mut Names, ids: &mut Ids, like: &HashMap<Id, Object>) -> Doc {
    let time = |k: &str| v[k].as_str().and_then(form::read_time);
    let created = time("made").unwrap_or(0);
    let space = f::Space::deserialize(&v["space"]).unwrap_or_default();
    let mut objects: Vec<Object> = vec![];
    let mut parents = vec![];
    for v in list(v) {
        let Some(o) = typed(v) else { continue };
        let Some(called) = o.id.as_deref().filter(|n| !n.is_empty()) else { continue };
        let mut n = form::read_object(&o, called, names, ids, created);
        if let Some(l) = like.get(&n.id) {
            same_points(&mut n, l, ids);
        }
        names.saw_points(&n);
        parents.push(o.r#in);
        objects.push(n);
    }
    let there: HashMap<Id, usize> = objects.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
    for (i, p) in parents.into_iter().enumerate() {
        let Some(p) = p.and_then(|p| names.id(&p)).filter(|p| there.contains_key(p)) else { continue };
        // Something can't be inside of itself, however long the way.
        let mut up = Some(p);
        while let Some(x) = up.filter(|x| *x != objects[i].id) {
            up = objects[there[&x]].parent;
        }
        if up.is_none() {
            objects[i].parent = Some(p);
        }
    }
    let modified = time("changed").unwrap_or_else(|| objects.iter().map(|o| o.modified).max().unwrap_or(created));
    Doc { name: name.into(), on_disk: true, created, modified, space: form::read_space(&space), ids: *ids, last_seq, objects }
}

/// Was the first file changed after the second one?
fn later(a: &Path, b: &Path) -> bool {
    let at = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    at(a) > at(b)
}

/// Gives a drawdoo another name, together with everything that lies beside it and is called like it, such as its history.
pub fn rename(from: &Path, to: &Path) -> Result<(), String> {
    let (Some(old), Some(new), Some(folder)) = (from.file_name().and_then(|n| n.to_str()), to.file_name().and_then(|n| n.to_str()), from.parent()) else {
        return Err(format!("{} can't be renamed to {}", from.display(), to.display()));
    };
    let mut all = vec![(from.to_path_buf(), to.to_path_buf())];
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        if let Some(rest) = e.file_name().to_str().and_then(|n| n.strip_prefix(old)).filter(|r| r.starts_with('.')) {
            all.push((e.path(), to.with_file_name(format!("{new}{rest}"))));
        }
    }
    if let Some(there) = all.iter().find(|(a, b)| b.exists() && !same_file(a, b)) {
        return Err(format!("{} is there already", there.1.display()));
    }
    for i in 0..all.len() {
        if let Err(e) = fs::rename(&all[i].0, &all[i].1) {
            // All of them, or none.
            all[..i].iter().for_each(|(a, b)| drop(fs::rename(b, a)));
            return Err(format!("{}: {e}", all[i].0.display()));
        }
    }
    Ok(())
}

/// The same file called otherwise, as when only capital letters are changed.
fn same_file(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| -> io::Result<PathBuf> { fs::canonicalize(p) };
    matches!((real(a), real(b)), (Ok(a), Ok(b)) if a == b)
}

// --------------------------------------------------------------------------------------------------------- spaces

/// The folder that the paths of pictures start from, and the space that it is.
struct Home {
    folder: PathBuf,
    space: Option<String>,
}

/// Of the space that the drawdoo is in, or its own folder if it is in none.
fn home(drawdoo: &Path) -> Home {
    match space_of(drawdoo) {
        Some((folder, space)) => Home { folder, space: Some(space.id) },
        None => Home { folder: drawdoo.parent().unwrap_or(Path::new(".")).into(), space: None },
    }
}

impl Home {
    fn link(&self, address: &str, old: Option<&umodo_formats::types::common::Link>) -> umodo_formats::types::common::Link {
        form::link_to(address, old, self.space.as_deref(), |a| {
            let mut h = blake3::Hasher::new();
            io::copy(&mut fs::File::open(self.folder.join(a)).ok()?, &mut h).ok()?;
            Some(format!("blake3:{}", h.finalize().to_hex()))
        })
    }
}

/// The file that says that a folder is a space, and which one. In folders from before 0.4.0 it is `_idek/id.json`, and stays
/// that.
pub fn space_file(folder: &Path) -> PathBuf {
    let [now, before] = ["_space", "_idek"].map(|f| folder.join(f).join("id.json"));
    if !now.exists() && before.exists() { before } else { now }
}

/// The space that this file is in: its folder, and what its `_space/id.json` says.
pub fn space_of(path: &Path) -> Option<(PathBuf, Space)> {
    path.ancestors().skip(1).find_map(|f| Some((f.to_path_buf(), read_space(f)?)))
}

pub fn read_space(folder: &Path) -> Option<Space> {
    File::<Space>::load(&space_file(folder)).ok().map(|f| f.data).filter(|i| !i.id.is_empty())
}

/// Says that a folder is a space, if it isn't one yet, and which drawdoo opens with it. `copy_of`: the space that it was
/// copied from.
pub fn write_space(folder: &Path, drawdoo: Option<&str>, copy_of: Option<&str>) -> Result<Space, String> {
    let at = space_file(folder);
    let mut file = match File::<Space>::load(&at) {
        Ok(f) => f,
        Err(_) if !at.exists() => File::new(Space::default()),
        Err(e) => return Err(format!("{}: {e}", at.display())),
    };
    if file.data.id.is_empty() || copy_of.is_some() {
        file.data.id = ids::long();
        file.data.made = Some(time::utc_text(time::now()));
        file.data.copy_of = copy_of.map(Into::into);
    }
    if let Some(d) = drawdoo {
        file.data.draw = Some(format!("{d}{ENDING}"));
    }
    file.save(&at)?;
    Ok(file.data)
}

/// A drawdoo found in a folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub path: PathBuf,
    /// Unix ms.
    pub made: i64,
}

/// The drawdoos in a folder, in the order they were made.
pub fn drawdoos(folder: &Path) -> Vec<Found> {
    let mut out: Vec<Found> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = name_of(&path)?.to_string();
            let file = File::<Drawing>::load(&path).ok()?;
            let made = file.data.made.as_deref().and_then(form::read_time);
            let on_disk = || e.metadata().and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_millis() as i64);
            Some(Found { made: made.or_else(on_disk).unwrap_or(0), name, path })
        })
        .collect();
    out.sort_by(|a, b| (a.made, &a.name).cmp(&(b.made, &b.name)));
    out
}

/// The drawdoo that opens with a space: the one it names, else the one changed last.
pub fn current(folder: &Path) -> Option<PathBuf> {
    if let Some(p) = read_space(folder).and_then(|i| i.draw).map(|d| folder.join(d)).filter(|p| p.exists()) {
        return Some(p);
    }
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| name_of(p).is_some()).max_by_key(|p| changed(p))
}
