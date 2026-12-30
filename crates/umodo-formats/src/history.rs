//! What was changed in a file, by whom, and how to take it back: the same for drawings, pages, menus and everything else.
//!
//! The history of `plan.stak` is `plan.stak.tcore`, a track with one line per step. A step doesn't hold the whole file, but
//! what is different: which keys of which thing, what was added, removed or moved, which lines of a box. Things are found
//! by their `id`, wherever they are by then. So a step can be taken back although somebody else has changed the file
//! since, and what doesn't fit any more is left as it is and is said.
//!
//! Everything here works on the JSON of a file, so it needs to know nothing about its type. A page (`.stak`) is seen as a
//! tree: its boxes are the list `page`, and the lines of each box are its list `lines`. See [`page_tree`].

use crate::doc::{Lines, NotRead};
use crate::merge::same;
use crate::types::track::{Change, Moment, Record, Spot, TrackHead};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn same_list(a: &[Value], b: &[Value]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
}

/// What the first step did in the history of a file that was there before it. That can't be taken back.
pub const FOUND: &str = "found";

/// Keys that follow from the others or change with every step. A history leaves them out.
fn follows(kind: &str) -> &'static [&'static str] {
    match kind {
        "draw" => &["changed", "seq", "objects/*/changed", "objects/*/looks"],
        _ => &["changed", "seq"],
    }
}

/// The file without the keys that follow from its others, such as what an object looks like in words. This is what the
/// steps of a history are about.
pub fn bare(file: &Value) -> Value {
    fn take(v: &mut Value, path: &str) {
        match (path.split_once('/'), v) {
            (None, Value::Object(m)) => drop(m.shift_remove(path)),
            (Some(("*", rest)), Value::Array(l)) => l.iter_mut().for_each(|x| take(x, rest)),
            (Some((k, rest)), Value::Object(m)) => m.get_mut(k).into_iter().for_each(|x| take(x, rest)),
            _ => {}
        }
    }
    let mut v = file.clone();
    let kind = v["umodo"].as_str().and_then(crate::doc::read_type).map_or("", |t| t.0).to_string();
    follows(&kind).iter().for_each(|p| take(&mut v, p));
    v
}

/// Something that couldn't be done, because the file was changed since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    /// The thing, by its id. None: the file itself.
    pub id: Option<String>,
    pub say: String,
}

fn id_of(v: &Value) -> Option<&str> {
    v.get("id").and_then(Value::as_str)
}

/// A list of things that have ids.
fn things(v: &Value) -> Option<&Vec<Value>> {
    v.as_array().filter(|l| !l.is_empty() && l.iter().all(|x| id_of(x).is_some()))
}

/// Are there things in it?
fn holds(v: &Value) -> bool {
    things(v).is_some() || v.as_object().is_some_and(|m| m.values().any(holds))
}

/// `view/columns` is the key `columns` in `view`. A `/` in a key is written `~1`, and a `~` is `~0`.
fn join(path: &str, key: &str) -> String {
    let key = if key.contains(['~', '/']) { key.replace('~', "~0").replace('/', "~1") } else { key.into() };
    if path.is_empty() { key } else { format!("{path}/{key}") }
}

fn plain(key: &str) -> Cow<'_, str> {
    if key.contains('~') { key.replace("~1", "/").replace("~0", "~").into() } else { key.into() }
}

fn walk<'a>(v: &'a mut Value, path: &str) -> Option<&'a mut Value> {
    path.split('/').try_fold(v, |v, k| v.get_mut(&*plain(k)))
}

/// Where the last key of a path is.
fn holder<'a>(v: &'a mut Value, path: &str) -> Option<&'a mut Map<String, Value>> {
    match path.rsplit_once('/') {
        Some((p, _)) => walk(v, p)?,
        None => v,
    }
    .as_object_mut()
}

fn last(path: &str) -> Cow<'_, str> {
    plain(path.rsplit('/').next().unwrap_or(path))
}

/// A list of things, whose it is, and by which keys it is found there.
struct Listed<'a> {
    owner: Option<&'a str>,
    path: String,
    items: &'a Vec<Value>,
}

/// All lists of things in one, the outer ones first.
fn lists<'a>(v: &'a Value, owner: Option<&'a str>, path: &str, out: &mut Vec<Listed<'a>>) {
    for (k, x) in v.as_object().into_iter().flatten() {
        if let Some(l) = things(x) {
            out.push(Listed { owner, path: join(path, k), items: l });
            l.iter().for_each(|x| lists(x, id_of(x), "", out));
        } else if x.is_object() {
            lists(x, owner, &join(path, k), out);
        }
    }
}

/// Takes all things out of a file.
fn empty(v: &mut Value) {
    for x in v.as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
        if things(x).is_some() {
            *x = Value::Array(vec![]);
        } else if x.is_object() {
            empty(x);
        }
    }
}

/// Where a thing is.
#[derive(Clone, Debug)]
struct Home {
    owner: Option<String>,
    list: String,
    /// Which one it was there when that was looked up. Others may have come or gone since.
    near: usize,
}

fn which(l: &[Value], id: &str, near: usize) -> Option<usize> {
    let is = |i: &usize| l.get(*i).and_then(id_of) == Some(id);
    Some(near).filter(is).or_else(|| (0..l.len()).find(is))
}

/// A file while it is being changed.
struct Tree {
    v: Value,
    /// None: it has to be looked through again.
    at: Option<HashMap<String, Home>>,
    /// Changes are made also if the same was changed since.
    force: bool,
}

impl Tree {
    fn new(v: Value) -> Tree {
        Tree { v, at: None, force: false }
    }

    fn enter(v: &Value, owner: Option<&str>, out: &mut HashMap<String, Home>) {
        let mut all = vec![];
        lists(v, owner, "", &mut all);
        for l in all {
            for (near, x) in l.items.iter().enumerate() {
                out.entry(id_of(x).unwrap().into()).or_insert_with(|| Home { owner: l.owner.map(Into::into), list: l.path.clone(), near });
            }
        }
    }

    fn index(&mut self) -> &mut HashMap<String, Home> {
        self.at.get_or_insert_with(|| {
            let mut out = HashMap::new();
            Tree::enter(&self.v, None, &mut out);
            out
        })
    }

    fn has(&mut self, id: &str) -> bool {
        self.index().contains_key(id)
    }

    /// The thing with this id, or the file.
    fn thing(&mut self, id: Option<&str>) -> Option<&mut Value> {
        let mut way = vec![];
        let mut next = id.map(str::to_string);
        while let Some(id) = next {
            let h = self.index().get(&id)?.clone();
            next = h.owner.clone();
            way.push((id, h));
        }
        let at = &mut self.at;
        way.into_iter().rev().try_fold(&mut self.v, |v, (id, h)| {
            let l = walk(v, &h.list)?.as_array_mut()?;
            let i = which(l, &id, h.near)?;
            if i != h.near {
                at.as_mut()?.get_mut(&id)?.near = i;
            }
            l.get_mut(i)
        })
    }

    fn list(&mut self, owner: Option<&str>, path: &str) -> Option<&mut Vec<Value>> {
        walk(self.thing(owner)?, path)?.as_array_mut()
    }

    /// Where a thing is, and which one it is there.
    fn spot(&mut self, id: &str) -> Option<(Spot, usize)> {
        let h = self.index().get(id)?.clone();
        let l = self.list(h.owner.as_deref(), &h.list)?;
        let i = which(l, id, h.near)?;
        let near = |n: Option<usize>| n.and_then(|n| l.get(n)).and_then(id_of).map(str::to_string);
        Some((Spot { after: near(i.checked_sub(1)), before: near(Some(i + 1)), r#in: h.owner, list: h.list }, i))
    }

    fn take(&mut self, id: &str) -> Option<(Value, Spot)> {
        let (s, i) = self.spot(id)?;
        let v = self.list(s.r#in.as_deref(), &s.list)?.remove(i);
        let mut inner = vec![];
        lists(&v, None, "", &mut inner);
        let index = self.index();
        index.remove(id);
        inner.iter().flat_map(|l| l.items).filter_map(id_of).for_each(|id| drop(index.remove(id)));
        Some((v, s))
    }

    /// Puts a thing beside those that it was beside, as far as they are still there.
    fn insert(&mut self, v: Value, s: &Spot) -> bool {
        let near = |t: &mut Tree, id: &Option<String>| id.as_ref().and_then(|id| t.index().get(id)).map_or(0, |h| h.near);
        let (a, b) = (near(self, &s.after), near(self, &s.before));
        let Some(l) = self.list(s.r#in.as_deref(), &s.list) else { return false };
        let i = match (s.after.as_ref().and_then(|x| which(l, x, a)), s.before.as_ref().and_then(|x| which(l, x, b))) {
            (Some(i), _) => i + 1,
            (None, Some(i)) => i,
            (None, None) if s.after.is_none() => 0,
            _ => l.len(),
        };
        let mut new = HashMap::new();
        let id = id_of(&v).map(str::to_string);
        Tree::enter(&v, id.as_deref(), &mut new);
        l.insert(i, v);
        match id {
            Some(id) => {
                new.insert(id, Home { owner: s.r#in.clone(), list: s.list.clone(), near: i });
                let index = self.index();
                for (id, h) in new {
                    index.entry(id).or_insert(h);
                }
            }
            None => self.at = None,
        }
        true
    }

    /// Makes one change, or says why it can't be made.
    fn change(&mut self, c: &Change, out: &mut Vec<Left>) {
        let mut left = |say: String| out.push(Left { id: c.id.clone(), say });
        let name = c.id.as_deref().unwrap_or("the file");
        if let Some(v) = &c.added {
            let id = id_of(v).unwrap_or_default().to_string();
            if self.has(&id) {
                left(format!("{id} is there already"));
            } else if !c.place.as_ref().is_some_and(|p| self.insert(v.clone(), p)) {
                left(format!("{id} has no place any more, because what it was in is gone"));
            }
            return;
        }
        if c.removed.is_some() {
            if c.id.as_deref().and_then(|id| self.take(id)).is_none() {
                left(format!("{name} isn't there any more"));
            }
            return;
        }
        if c.id.as_deref().is_some_and(|id| !self.has(id)) {
            left(format!("{name} isn't there any more"));
            return;
        }
        if let (Some(from), Some(to), Some(id)) = (&c.from, &c.place, c.id.as_deref()) {
            match self.spot(id) {
                Some((s, _)) if self.force || (&s.r#in, &s.list) == (&from.r#in, &from.list) => {
                    let v = self.take(id).unwrap().0;
                    // It never ends up inside of itself: then what it should go into isn't found.
                    if !self.insert(v.clone(), to) {
                        self.insert(v, &s);
                        left(format!("{id} stays where it is, because what it was in is gone"));
                    }
                }
                _ => left(format!("{id} was moved somewhere else since")),
            }
        }
        let force = self.force;
        let Some(thing) = self.thing(c.id.as_deref()) else { return };
        let mut moved = false;
        // What isn't there any more goes first. What a thing is stands in its first key; so what comes in the place of that
        // one is the first again.
        let mut headless: Option<&str> = None;
        for gone in [true, false] {
            for (path, now) in c.now.iter().filter(|x| x.1.is_null() == gone) {
                let (up, key) = (path.rsplit_once('/').map_or("", |x| x.0), last(path));
                let is = holder(thing, path).map(|m| m.get(&*key).cloned().unwrap_or(Value::Null));
                if is.as_ref().is_some_and(|is| same(is, now)) || is.is_none() && gone {
                    continue;
                }
                if !is.as_ref().is_some_and(|is| force || same(is, c.was.get(path).unwrap_or(&Value::Null))) {
                    left(format!("{path} of {name} was changed since"));
                    continue;
                }
                let m = holder(thing, path).unwrap();
                moved |= holds(&is.unwrap()) || holds(now);
                if gone {
                    if m.keys().next().is_some_and(|k| *k == key) {
                        headless = Some(up);
                    }
                    m.shift_remove(&*key);
                } else if headless == Some(up) && !m.contains_key(&*key) {
                    m.shift_insert(0, key.into(), now.clone());
                    headless = None;
                } else {
                    m.insert(key.into(), now.clone());
                }
            }
        }
        if let Some(path) = &c.list {
            let l = walk(thing, path);
            moved |= l.as_ref().is_some_and(|l| holds(l));
            match l.and_then(Value::as_array_mut).and_then(|l| Some((nearest(l, c)?, l))) {
                Some((i, l)) => {
                    l.splice(i..i + c.were.len(), c.are.iter().cloned());
                    moved |= l.iter().all(|x| id_of(x).is_some());
                }
                None => left(format!("what stood in {path} of {name} was changed since")),
            }
        }
        if moved {
            self.at = None;
        }
    }
}

/// Where these entries of a list are now: as near as can be to where they were.
fn nearest(l: &[Value], c: &Change) -> Option<usize> {
    let at = c.at.unwrap_or(0) as usize;
    if c.were.is_empty() {
        let is = |i: &usize| match (i.checked_sub(1), &c.after) {
            (Some(i), Some(x)) => same(&l[i], x),
            (i, x) => i.is_none() && x.is_none(),
        };
        let next = (0..=l.len()).filter(is).min_by_key(|i| i.abs_diff(at));
        return Some(next.unwrap_or(at.min(l.len())));
    }
    let last = l.len().checked_sub(c.were.len())?;
    (0..=last).filter(|i| same_list(&l[*i..*i + c.were.len()], &c.were)).min_by_key(|i| i.abs_diff(at))
}

/// Makes these changes. Returns what couldn't be done, because somebody has changed the same since.
pub fn apply(file: &mut Value, changes: &[Change]) -> Vec<Left> {
    apply_all(file, std::iter::once(Cow::Borrowed(changes)))
}

fn apply_all<'a>(file: &mut Value, steps: impl Iterator<Item = Cow<'a, [Change]>>) -> Vec<Left> {
    let mut t = Tree::new(std::mem::take(file));
    let mut out = vec![];
    for s in steps {
        s.iter().for_each(|c| t.change(c, &mut out));
    }
    *file = t.v;
    out
}

/// The changes that take these back.
pub fn back(changes: &[Change]) -> Vec<Change> {
    changes
        .iter()
        .rev()
        .cloned()
        .map(|c| Change {
            was: c.now,
            now: c.was,
            place: if c.from.is_some() { c.from } else { c.place.clone() },
            from: if c.added.is_none() && c.removed.is_none() { c.place } else { None },
            added: c.removed,
            removed: c.added,
            were: c.are,
            are: c.were,
            ..c
        })
        .collect()
}

/// What is different between two versions of a file, step by step: `apply` with this makes the second of the first.
pub fn diff(before: &Value, after: &Value) -> Vec<Change> {
    if same(before, after) {
        return vec![];
    }
    let (out, got) = by_things(before, after);
    if same(&got, after) {
        return out;
    }
    // Things that can't be told apart, such as two with the same id: whole keys of the file then.
    let mut out = vec![];
    keys(None, before, after, false, &mut out);
    out
}

fn by_things(before: &Value, after: &Value) -> (Vec<Change>, Value) {
    let mut t = Tree::new(before.clone());
    let mut out = vec![];
    let mut make = |t: &mut Tree, c: Change| {
        t.change(&c, &mut vec![]);
        out.push(c);
    };
    let mut all = vec![];
    lists(after, None, "", &mut all);
    let stays: HashSet<&str> = all.iter().flat_map(|l| l.items).filter_map(id_of).collect();
    // From outside to inside: what is new, and what is somewhere else now.
    for l in &all {
        if t.list(l.owner, &l.path).is_none() {
            // A list that wasn't there at all, or not even what it is in.
            let Some(o) = t.thing(l.owner) else { continue };
            let path: Vec<&str> = l.path.split('/').collect();
            let there = (1..path.len()).take_while(|n| walk(o, &path[..*n].join("/")).is_some_and(|v| v.is_object())).count();
            let key = path[..=there].join("/");
            let was = walk(o, &key).cloned().unwrap_or(Value::Null);
            let now = path[there + 1..].iter().rev().fold(Value::Array(vec![]), |v, k| Value::Object(one(&plain(k), v)));
            make(&mut t, Change { id: l.owner.map(Into::into), was: one(&key, was), now: one(&key, now), ..Default::default() });
        }
        let want: Vec<&str> = l.items.iter().filter_map(id_of).collect();
        let have: HashMap<String, usize> =
            t.list(l.owner, &l.path).into_iter().flatten().enumerate().filter_map(|(i, x)| Some((id_of(x)?.to_string(), i))).collect();
        let still = longest(&want.iter().map(|id| have.get(*id).copied()).collect::<Vec<_>>());
        for (i, id) in want.iter().enumerate().filter(|x| !still[x.0]) {
            // Everything to the left of it is in its place already.
            let after = i.checked_sub(1).map(|i| want[i].to_string());
            let next = after.as_ref().and_then(|a| t.spot(a)).map_or(0, |s| s.1 + 1);
            let before = t.list(l.owner, &l.path).and_then(|l| l.get(next..)?.iter().filter_map(id_of).find(|x| x != id).map(Into::into));
            let place = Some(Spot { r#in: l.owner.map(Into::into), list: l.path.clone(), after, before });
            let from = t.spot(id).map(|s| s.0);
            let added = if from.is_none() { Some(without(&l.items[i], &mut |id| t.has(id))) } else { None };
            make(&mut t, Change { id: Some(id.to_string()), added, from, place, ..Default::default() });
        }
    }
    // What is gone, with everything in it.
    loop {
        let mut now = vec![];
        lists(&t.v, None, "", &mut now);
        let gone: Vec<String> = now.iter().flat_map(|l| l.items).filter_map(id_of).filter(|id| !stays.contains(id)).map(Into::into).collect();
        if gone.is_empty() {
            break;
        }
        // The last one first, so that all others stay where they are.
        for id in gone.into_iter().rev() {
            if let Some((place, i)) = t.spot(&id) {
                let was = t.list(place.r#in.as_deref(), &place.list).unwrap()[i].clone();
                make(&mut t, Change { id: Some(id), removed: Some(was), place: Some(place), ..Default::default() });
            }
        }
    }
    // Now both have the same things in the same places, and only their own keys are different.
    let mut more = vec![];
    keys(None, &t.v.clone(), after, true, &mut more);
    more.drain(..).for_each(|c| make(&mut t, c));
    for x in all.iter().flat_map(|l| l.items) {
        let Some(have) = t.thing(id_of(x)) else { continue };
        if !same(have, x) {
            let have = have.clone();
            keys(id_of(x), &have, x, true, &mut more);
            more.drain(..).for_each(|c| make(&mut t, c));
        }
    }
    (out, t.v)
}

/// A history of up to this many bytes is compared with its file whenever it is opened.
const QUICK: u64 = 1 << 20;

/// How long a file is, and when it was written last.
fn size(p: &Path) -> Option<(u64, i64)> {
    std::fs::metadata(p).ok().map(|m| (m.len(), written(p).unwrap_or(0)))
}

/// When a file was written last.
pub fn written(p: &Path) -> Option<i64> {
    let t = std::fs::metadata(p).and_then(|m| m.modified()).ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_micros() as i64)
}

fn one(key: &str, v: Value) -> Map<String, Value> {
    Map::from_iter([(key.to_string(), v)])
}

/// What is different in the keys of one thing. `inner`: the things in it are compared by themselves.
fn keys(id: Option<&str>, a: &Value, b: &Value, inner: bool, out: &mut Vec<Change>) {
    let none = Map::new();
    let mut c = Change { id: id.map(Into::into), ..Default::default() };
    let mut parts = vec![];
    maps("", a.as_object().unwrap_or(&none), b.as_object().unwrap_or(&none), inner, &mut c, &mut parts);
    if !c.now.is_empty() {
        out.push(c);
    }
    out.append(&mut parts);
}

fn maps(path: &str, a: &Map<String, Value>, b: &Map<String, Value>, inner: bool, c: &mut Change, parts: &mut Vec<Change>) {
    for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
        let (x, y) = (a.get(k).unwrap_or(&Value::Null), b.get(k).unwrap_or(&Value::Null));
        if same(x, y) {
            continue;
        }
        let path = join(path, k);
        if let (Value::Object(p), Value::Object(q)) = (x, y) {
            maps(&path, p, q, inner, c, parts);
            continue;
        }
        if let (Value::Array(p), Value::Array(q)) = (x, y) {
            if inner && things(x).zip(things(y)).is_some_and(|(x, y)| x.iter().map(id_of).eq(y.iter().map(id_of))) {
                continue;
            }
            let start = p.iter().zip(q).take_while(|(x, y)| same(x, y)).count();
            let end = p[start..].iter().rev().zip(q[start..].iter().rev()).take_while(|(x, y)| same(x, y)).count();
            // Of a long list, only what is different.
            if (start + end) * 2 >= p.len().max(q.len()) && start + end > 1 {
                let (were, are) = (p[start..p.len() - end].to_vec(), q[start..q.len() - end].to_vec());
                // If nothing stood there, or nothing does now, the one before it helps to find the place again.
                let after = start.checked_sub(1).filter(|_| were.is_empty() || are.is_empty()).map(|i| p[i].clone());
                parts.push(Change { id: c.id.clone(), list: Some(path), at: Some(start as u32), after, were, are, ..Default::default() });
                continue;
            }
        }
        c.was.insert(path.clone(), x.clone());
        c.now.insert(path, y.clone());
    }
}

/// The same without the things in it that are somewhere already.
fn without(v: &Value, is: &mut dyn FnMut(&str) -> bool) -> Value {
    match v {
        Value::Array(l) => match things(v) {
            Some(l) => l.iter().filter(|x| !is(id_of(x).unwrap())).cloned().collect::<Vec<_>>().iter().map(|x| without(x, is)).collect(),
            None => Value::Array(l.clone()),
        },
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), without(x, is))).collect()),
        v => v.clone(),
    }
}

/// Which of these numbers can stay so that the fewest others have to move: the longest row of them that goes up.
fn longest(l: &[Option<usize>]) -> Vec<bool> {
    // For each length, the place where the row with the smallest end is; and for each place, the one before it.
    let (mut ends, mut before): (Vec<usize>, Vec<Option<usize>>) = (vec![], vec![None; l.len()]);
    for (i, n) in l.iter().enumerate() {
        let Some(n) = n else { continue };
        let k = ends.partition_point(|e| l[*e].unwrap() < *n);
        before[i] = k.checked_sub(1).map(|k| ends[k]);
        if k == ends.len() { ends.push(i) } else { ends[k] = i }
    }
    let mut out = vec![false; l.len()];
    let mut at = ends.last().copied();
    while let Some(i) = at {
        out[i] = true;
        at = before[i];
    }
    out
}

/// A page as a tree: the keys of its first line, `lines` for those before the first box, and its boxes as `page`, each with
/// its own `lines`. The other way: [`page_lines`].
pub fn page_tree(lines: &[Value]) -> Value {
    let mut head = lines.first().and_then(Value::as_object).cloned().unwrap_or_default();
    let (mut own, mut boxes): (Vec<Value>, Vec<Value>) = (vec![], vec![]);
    for l in lines.iter().skip(1) {
        if l.get("box").is_some() {
            boxes.push(l.clone());
            continue;
        }
        match boxes.last_mut().and_then(Value::as_object_mut) {
            Some(b) => b.entry("lines").or_insert_with(|| Value::Array(vec![])).as_array_mut().into_iter().for_each(|x| x.push(l.clone())),
            None => own.push(l.clone()),
        }
    }
    for (k, l) in [("lines", own), ("page", boxes)] {
        if !l.is_empty() {
            head.insert(k.into(), Value::Array(l));
        }
    }
    Value::Object(head)
}

pub fn page_lines(tree: &Value) -> Vec<Value> {
    let mut head = tree.as_object().cloned().unwrap_or_default();
    let list = |v: Option<Value>| if let Some(Value::Array(l)) = v { l } else { vec![] };
    let (own, boxes) = (list(head.shift_remove("lines")), list(head.shift_remove("page")));
    let mut out = vec![Value::Object(head)];
    out.extend(own);
    for mut b in boxes {
        let own = list(b.as_object_mut().and_then(|b| b.shift_remove("lines")));
        out.push(b);
        out.extend(own);
    }
    out
}

/// Puts the keys in the order that they have in the other one, so that two programs that have the same also write the same.
pub fn order_like(v: &mut Value, other: &Value) {
    match (v, other) {
        (Value::Object(m), Value::Object(o)) => {
            if !m.keys().eq(o.keys()) {
                let mut was = std::mem::take(m);
                for k in o.keys() {
                    if let Some(x) = was.shift_remove(k) {
                        m.insert(k.clone(), x);
                    }
                }
                m.extend(was);
            }
            m.iter_mut().for_each(|(k, x)| o.get(k).into_iter().for_each(|y| order_like(x, y)));
        }
        (Value::Array(l), Value::Array(o)) => {
            let at: HashMap<&str, &Value> = o.iter().filter_map(|x| Some((id_of(x)?, x))).collect();
            for (i, x) in l.iter_mut().enumerate() {
                if let Some(y) = if at.is_empty() { o.get(i) } else { id_of(x).and_then(|id| at.get(id)).copied() } {
                    order_like(x, y);
                }
            }
        }
        _ => {}
    }
}

/// What makes two steps the same one, and which one of several comes first.
fn key(r: &Record) -> (i64, &str, &str, &str) {
    let [by, did, note] = [&r.by, &r.did, &r.note].map(|s| s.as_deref().unwrap_or(""));
    (r.t.micros().unwrap_or(0), by, did, note)
}

/// The numbers of steps that aren't in this history yet begin here.
const STRANGE: u64 = 1 << 40;

/// What was changed by somebody who left no step, such as an AI that changed the file by hand. `t`: when the file was
/// written. `since`: when the last step was done that was in it already.
pub fn by_hand(changes: Vec<Change>, t: i64, since: i64) -> Record {
    let text = |s: &str| Some(s.to_string());
    Record {
        t: Moment::Micros(t.min(crate::time::now()).max(since + 1)),
        by: text("unknown"),
        did: text("changed"),
        note: text("changed by another program"),
        changes,
        seq: Some(STRANGE),
        ..Default::default()
    }
}

/// What came of taking a step back or doing it again.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    /// The step that says so. It has the note of the one that it is about.
    pub step: Record,
    pub left: Vec<Left>,
}

/// Goes back through the steps of a file, one at a time, from how it is now.
pub struct Past(Tree);

impl Past {
    pub fn new(file: Value) -> Past {
        Past(Tree::new(file))
    }
    pub fn file(&self) -> &Value {
        &self.0.v
    }
    /// A thing in it, as it was then.
    pub fn thing(&mut self, id: &str) -> Option<&Value> {
        self.0.thing(Some(id)).map(|v| &*v)
    }
    /// The file becomes what it was before this step. Returns what didn't fit, because the file was changed by somebody who
    /// left no steps.
    pub fn back(&mut self, step: &Record) -> Vec<Left> {
        let mut out = vec![];
        back(&step.changes).iter().for_each(|c| self.0.change(c, &mut out));
        out
    }
    pub fn into_file(self) -> Value {
        self.0.v
    }
}

/// All that was done to a file.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub steps: Vec<Record>,
    /// How many of them the file has already. None: it has to be written anew.
    saved: Option<usize>,
    /// How long the file was when it was read or written last, and when it had been written.
    seen: (u64, i64),
    item: String,
    kind: Option<String>,
}

impl History {
    /// `kind`: what the steps are called in the track, if the file holds other things too: "draw.op".
    pub fn new(file: &str, kind: Option<&str>) -> History {
        History { item: file.rsplit(['/', '\\']).next().unwrap_or(file).into(), kind: kind.map(Into::into), saved: Some(0), ..Default::default() }
    }

    /// The file has another name now.
    pub fn renamed(&mut self, file: &str) {
        self.item = file.rsplit(['/', '\\']).next().unwrap_or(file).into();
    }

    /// `plan.stak` has its history in `plan.stak.tcore`.
    pub fn beside(file: &Path) -> PathBuf {
        let mut n = file.file_name().unwrap_or_default().to_os_string();
        n.push(".tcore");
        file.with_file_name(n)
    }

    /// The history of this file, empty if there is none yet.
    pub fn load(file: &Path, kind: Option<&str>) -> Result<History, NotRead> {
        let mut h = History::new(&file.to_string_lossy(), kind);
        let at = Self::beside(file);
        if let Some(size) = size(&at) {
            h.steps = Self::read(&crate::disk::read(&at).map_err(NotRead::Disk)?)?;
            (h.saved, h.seen) = (Some(h.steps.len()), size);
        }
        Ok(h)
    }

    /// The steps in the text of a history.
    pub fn read(text: &str) -> Result<Vec<Record>, NotRead> {
        Ok(Lines::<TrackHead>::read(text)?.rows.into_iter().filter_map(|r| r.data).filter(|r| r.seq.is_some()).collect())
    }

    /// All steps in the file, if somebody else has written there since.
    pub fn reread(&mut self, file: &Path) -> Result<Option<Vec<Record>>, String> {
        let at = Self::beside(file);
        let Some(now) = size(&at).filter(|n| *n != self.seen) else { return Ok(None) };
        let all = Self::read(&crate::disk::read(&at)?).map_err(|e| e.to_string())?;
        self.seen = now;
        // If they were written anew with other numbers, or there are others between them, all of it has to be written again.
        let same = self.steps.len() >= all.len() && self.steps.iter().zip(&all).all(|(a, b)| key(a) == key(b) && a.seq == b.seq);
        self.saved = same.then_some(all.len());
        Ok(Some(all))
    }

    /// Writes the new steps down. Returns those that somebody else had saved meanwhile. They are among the others now, and
    /// the numbers of those that came after them have changed.
    pub fn save(&mut self, file: &Path) -> Result<Vec<Record>, String> {
        let new = self.reread(file)?.map(|all| self.join(&all)).unwrap_or_default();
        self.write(file)?;
        Ok(new)
    }

    /// Writes the new steps down, but not if somebody else has written there since. Then it returns false.
    pub fn save_alone(&mut self, file: &Path) -> Result<bool, String> {
        if size(&Self::beside(file)).is_some_and(|n| n != self.seen) {
            return Ok(false);
        }
        self.write(file).map(|()| true)
    }

    fn write(&mut self, file: &Path) -> Result<(), String> {
        let at = Self::beside(file);
        let now = size(&at);
        let have = self.saved.filter(|_| now.is_some());
        let mut text = String::new();
        if have.is_none() {
            text = crate::json::line(&self.head()) + "\n";
        }
        for s in &self.steps[have.unwrap_or(0)..] {
            text += &(crate::json::line(&serde_json::to_value(s).map_err(|e| e.to_string())?) + "\n");
        }
        let long = match have {
            Some(n) if n == self.steps.len() => None,
            Some(_) => {
                crate::disk::append(&at, &text)?;
                Some(now.map_or(0, |n| n.0) + text.len() as u64)
            }
            None if self.steps.is_empty() && now.is_none() => None,
            None => {
                crate::disk::write(&at, &text)?;
                Some(text.len() as u64)
            }
        };
        // (Not how long it is now: somebody may have added something at the same moment.)
        if let Some(long) = long {
            self.seen = (long, written(&at).unwrap_or(0));
        }
        self.saved = Some(self.steps.len());
        Ok(())
    }

    fn head(&self) -> Value {
        let mut v = serde_json::json!({"umodo": "track/1", "item": self.item});
        if let Some(k) = &self.kind {
            v["kinds"] = Value::Object(one(k, 1.into()));
        }
        v
    }

    /// Forgets all but the newest steps.
    pub fn trim(&mut self, keep: usize) {
        if self.steps.len() > keep {
            self.steps.drain(..self.steps.len() - keep);
            self.saved = None;
        }
    }

    /// Takes in the steps of another history: that of the same file on another device, or of a drawing that was put into
    /// this one. What both have stays once, and all get new numbers in the order of their times. Returns what is new.
    pub fn join(&mut self, other: &[Record]) -> Vec<Record> {
        let new = self.new_in(other);
        self.take_in(None, new.clone());
        new
    }

    /// Those of these steps that aren't in this history yet. Their numbers are none that it has.
    pub fn new_in(&self, all: &[Record]) -> Vec<Record> {
        let mine: HashMap<_, u64> = self.steps.iter().map(|s| (key(s), s.seq.unwrap_or(0))).collect();
        let numbers: HashMap<u64, u64> = all.iter().filter_map(|r| Some((r.seq?, *mine.get(&key(r)).unwrap_or(&(STRANGE + r.seq?))))).collect();
        let to = |n: Option<u64>| n.and_then(|n| numbers.get(&n)).copied();
        all.iter().filter(|r| !mine.contains_key(&key(r))).map(|r| Record { seq: to(r.seq), undoes: to(r.undoes), redoes: to(r.redoes), ..r.clone() }).collect()
    }

    /// Takes in steps from `new_in` and `by_hand`. `file` becomes what it is if all was done one after the other, in the order
    /// of the times; so everybody who has the same steps has the same file. `file` is as it was after all steps so far.
    pub fn take_in(&mut self, file: Option<&mut Value>, new: Vec<Record>) {
        let Some(first) = new.iter().map(key).min() else { return };
        let from = self.steps.partition_point(|s| key(s) < first);
        let before = self.steps.first().and_then(|s| s.seq).unwrap_or(1) + from as u64;
        let mut all = self.steps.split_off(from);
        let old = file.as_ref().map(|f| bare(f));
        let mut now = old.clone().map(|f| {
            let mut t = Tree::new(f);
            all.iter().rev().flat_map(|s| back(&s.changes)).for_each(|c| t.change(&c, &mut vec![]));
            t.v
        });
        all.extend(new);
        all.sort_by(|a, b| key(a).cmp(&key(b)));
        let numbers: HashMap<u64, u64> = all.iter().zip(before..).filter_map(|(r, n)| Some((r.seq?, n))).collect();
        let to = |n: Option<u64>| n.map(|n| numbers.get(&n).copied().unwrap_or(n)).filter(|n| *n < STRANGE);
        for (mut r, n) in all.into_iter().zip(before..) {
            (r.seq, r.undoes, r.redoes, r.k) = (Some(n), to(r.undoes), to(r.redoes), self.kind.clone().or(r.k));
            if let Some(v) = &mut now {
                let was = v.clone();
                let meant = std::mem::take(if r.meant.is_empty() { &mut r.changes } else { &mut r.meant });
                if !apply(v, &meant).is_empty() {
                    // Of two who have changed the same, the later one counts.
                    let mut t = Tree { force: true, ..Tree::new(was.clone()) };
                    meant.iter().for_each(|c| t.change(c, &mut vec![]));
                    *v = t.v;
                }
                // What is noted is what really came of it; and what was meant, for the case that a step that was done before
                // it arrives even later.
                r.changes = diff(&was, v);
                let json = |c: &Vec<Change>| serde_json::to_value(c).unwrap_or_default();
                r.meant = if same(&json(&r.changes), &json(&meant)) { vec![] } else { meant };
            }
            self.steps.push(r);
        }
        // What follows from the rest stays with what wasn't changed.
        if let (Some(f), Some(old), Some(now)) = (file, old, now) {
            apply(f, &diff(&old, &now));
        }
        self.saved = None;
    }

    /// Without the last ones.
    pub fn first(&self, n: usize) -> History {
        History { steps: self.steps[..n].to_vec(), ..self.clone_empty() }
    }

    fn clone_empty(&self) -> History {
        History { steps: vec![], saved: None, seen: (0, 0), item: self.item.clone(), kind: self.kind.clone() }
    }

    /// Adds a step. Its number and its kind are filled in, and if it has no time yet, now.
    pub fn add(&mut self, r: Record) -> &mut Record {
        let last = self.steps.last();
        let seq = last.and_then(|s| s.seq).unwrap_or(0) + 1;
        let t = r.t.micros().filter(|t| *t > 0).unwrap_or_else(crate::time::now);
        // Two are never at the same moment, and none is before the last one, even if the clock was put back.
        let t = t.max(self.last_time() + 1);
        self.steps.push(Record { t: Moment::Micros(t), k: self.kind.clone(), seq: Some(seq), ..r });
        self.steps.last_mut().unwrap()
    }

    /// Notes what somebody did: "user", "drew", "drew circle-4". None: nothing is different.
    pub fn note(&mut self, before: &Value, after: &Value, by: &str, did: &str, note: &str) -> Option<&mut Record> {
        let changes = diff(before, after);
        if changes.is_empty() {
            return None;
        }
        Some(self.add(Record {
            by: Some(by.into()),
            did: Some(did.into()),
            note: Some(note.into()).filter(|n: &String| !n.is_empty()),
            changes,
            ..Default::default()
        }))
    }

    /// Looks whether somebody changed the file without a step while nobody had it open, and notes that. `now`: the file as it
    /// is. A file that has no history yet gets a first step that says what is there, so that the steps always tell everything.
    /// True: there was something.
    pub fn catch_up(&mut self, file: &Path, now: &Value) -> bool {
        let Some(t) = written(file) else { return false };
        if self.steps.is_empty() {
            let mut none = bare(now);
            empty(&mut none);
            let changes = diff(&none, &bare(now));
            let said = ["changed", "made"].iter().find_map(|k| crate::time::read_utc(now[*k].as_str()?));
            let text = |s: &str| Some(s.to_string());
            if !changes.is_empty() {
                let t = Moment::Micros(said.unwrap_or(t).min(crate::time::now()));
                self.add(Record { t, by: text("unknown"), did: text(FOUND), note: text("what was there at the beginning"), changes, ..Default::default() });
            }
            return !self.steps.is_empty();
        }
        if self.steps[0].seq != Some(1) {
            return false;
        }
        // Whoever saves writes the history first, and the file right after it. To do all steps again takes about as long as
        // it took to read them; with a long history, only if the times say that somebody else was there.
        if self.seen.0 > QUICK && written(&Self::beside(file)).is_none_or(|h| t < h + 2_000_000) {
            return false;
        }
        // What the steps lead to. (What was changed beside the things of the file can't be known.)
        let now = bare(now);
        let mut told = self.at(&now, 0).0;
        empty(&mut told);
        apply_all(&mut told, self.steps.iter().map(|s| Cow::Borrowed(&s.changes[..])));
        let changes = diff(&told, &now);
        if changes.is_empty() {
            return false;
        }
        self.add(by_hand(changes, t, self.last_time()));
        true
    }

    /// When the last step was done.
    pub fn last_time(&self) -> i64 {
        self.steps.last().and_then(|s| s.t.micros()).unwrap_or(0)
    }

    fn step(&self, seq: u64) -> Option<&Record> {
        // Nearly always one after the other.
        let first = self.steps.first()?.seq?;
        let i = usize::try_from(seq.checked_sub(first)?).ok()?;
        self.steps.get(i).filter(|s| s.seq == Some(seq)).or_else(|| self.steps.iter().find(|s| s.seq == Some(seq)))
    }

    /// The steps that hold, and those that were taken back and can be done again, each with the next one last. `by`: only
    /// what this one did.
    pub fn stacks(&self, by: Option<&str>) -> (Vec<u64>, Vec<u64>) {
        let (mut done, mut undone) = (vec![], vec![]);
        let of = |s: &Record| (by.is_none() || s.by.as_deref() == by) && s.did.as_deref() != Some(FOUND);
        for s in &self.steps {
            let seq = s.seq.unwrap_or(0);
            let (from, to, n) = match (s.undoes, s.redoes) {
                (Some(n), _) => (&mut done, &mut undone, n),
                (_, Some(n)) => (&mut undone, &mut done, n),
                _ => {
                    if of(s) {
                        done.push(seq);
                        undone.clear();
                    }
                    continue;
                }
            };
            // Whoever took it back: it counts for the one who had done it.
            if self.step(n).is_some_and(of) {
                from.retain(|x| *x != n);
                to.push(n);
            }
        }
        (done, undone)
    }

    /// Takes back the last step, or the last of this one's own.
    pub fn undo(&mut self, file: &mut Value, by: &str, own: bool) -> Option<Done> {
        let n = *self.stacks(own.then_some(by)).0.last()?;
        self.undo_step(file, by, n)
    }

    /// Does again what was taken back last.
    pub fn redo(&mut self, file: &mut Value, by: &str, own: bool) -> Option<Done> {
        let n = *self.stacks(own.then_some(by)).1.last()?;
        self.again(file, by, n, true)
    }

    /// Takes back any step, also if others came after it.
    pub fn undo_step(&mut self, file: &mut Value, by: &str, seq: u64) -> Option<Done> {
        self.again(file, by, seq, false)
    }

    fn again(&mut self, file: &mut Value, by: &str, seq: u64, redo: bool) -> Option<Done> {
        let s = self.step(seq)?.clone();
        let before = file.clone();
        // What is noted is what really came of it, which can be less than what was meant, if something was in the way.
        let left = apply(file, &if redo { s.changes } else { back(&s.changes) });
        let (undoes, redoes) = if redo { (None, Some(seq)) } else { (Some(seq), None) };
        let step = Record {
            by: Some(by.into()),
            did: Some(if redo { "did again" } else { "took back" }.into()),
            note: s.note.or(s.did),
            changes: diff(&before, file),
            undoes,
            redoes,
            ..Default::default()
        };
        Some(Done { step: self.add(step).clone(), left })
    }

    /// The file as it was after this step (0: before the first one), made from how it is now.
    pub fn at(&self, file: &Value, seq: u64) -> (Value, Vec<Left>) {
        let mut v = file.clone();
        let left = apply_all(&mut v, self.steps.iter().rev().take_while(|s| s.seq.is_none_or(|n| n > seq)).map(|s| back(&s.changes).into()));
        (v, left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn thing(rng: &mut fastrand::Rng, next: &mut u32, deep: u32) -> Value {
        *next += 1;
        let mut v = json!({"object": "line", "id": format!("i{next}"), "width": rng.u8(..4)});
        if rng.bool() {
            v["points"] = (0..rng.usize(..9)).map(|_| json!([rng.u8(..3), rng.u8(..3)])).collect();
        }
        if rng.u8(..4) == 0 {
            v["style"] = json!({"color": rng.u8(..3), "more": {"x": 1}});
        }
        if rng.u8(..4) == 0 {
            // Entries with ids among others without: they can't be told apart by their ids.
            v["lines"] = (0..rng.usize(..5))
                .map(|_| {
                    if rng.bool() {
                        json!({"text": rng.u8(..9)})
                    } else {
                        *next += 1;
                        json!({"embed": 1, "id": format!("i{next}")})
                    }
                })
                .collect();
        }
        if deep > 0 && rng.u8(..3) == 0 {
            v["objects"] = (0..rng.usize(..4)).map(|_| thing(rng, next, deep - 1)).collect();
        }
        if deep > 0 && rng.u8(..6) == 0 {
            v["view"] = json!({"name": 1, "columns": (0..rng.usize(1..3)).map(|_| thing(rng, next, 0)).collect::<Vec<_>>()});
        }
        v
    }

    fn file(rng: &mut fastrand::Rng, next: &mut u32) -> Value {
        json!({"umodo": "draw/1", "title": "T", "objects": (0..rng.usize(..7)).map(|_| thing(rng, next, 2)).collect::<Vec<_>>()})
    }

    /// Another version of a file: some things are gone, others are new, changed, or somewhere else.
    fn changed(v: &Value, rng: &mut fastrand::Rng, next: &mut u32) -> Value {
        fn all(v: &Value) -> Vec<String> {
            let mut l = vec![];
            lists(v, None, "", &mut l);
            l.iter().flat_map(|l| l.items).filter_map(id_of).map(Into::into).collect()
        }
        let mut t = Tree::new(v.clone());
        for _ in 0..rng.usize(1..6) {
            let ids = all(&t.v);
            let some = rng.choice(&ids).cloned();
            match (rng.u8(..12), some) {
                (9, Some(id)) => {
                    // What it is changes, and with it its first key.
                    let x = t.thing(Some(&id)).unwrap().as_object_mut().unwrap();
                    let (k, to) = if x.contains_key("object") { ("object", "button") } else { ("button", "object") };
                    if x.shift_remove(k).is_some() {
                        x.shift_insert(0, to.into(), json!("new"));
                    }
                }
                (10, Some(id)) => {
                    if let Some(l) = t.thing(Some(&id)).unwrap().get_mut("lines").and_then(Value::as_array_mut) {
                        if l.len() > 1 && rng.bool() {
                            l.remove(rng.usize(..l.len()));
                        } else {
                            l.insert(rng.usize(..=l.len()), json!({"text": rng.u8(..9)}));
                        }
                    }
                    t.at = None;
                }
                (11, Some(id)) => {
                    if let Some(s) = t.thing(Some(&id)).unwrap().get_mut("style") {
                        s["more"]["x"] = json!(rng.u8(..5));
                        s["a/b~c"] = json!(rng.u8(..5));
                    }
                }
                (0, Some(id)) => drop(t.take(&id)),
                (1 | 2, Some(id)) => {
                    let x = t.take(&id).unwrap();
                    let owner = rng.choice(all(&t.v)).filter(|_| rng.bool());
                    let o = t.thing(owner.as_deref()).unwrap();
                    if o.get("objects").is_none_or(|l| !l.is_array()) {
                        o["objects"] = json!([]);
                    }
                    let l = t.list(owner.as_deref(), "objects").unwrap();
                    l.insert(rng.usize(..=l.len()), x.0);
                    t.at = None;
                }
                (3, Some(id)) => t.thing(Some(&id)).unwrap()["width"] = json!(rng.u8(..9)),
                (4, Some(id)) => {
                    let x = t.thing(Some(&id)).unwrap();
                    if let Some(l) = x.get_mut("points").and_then(Value::as_array_mut) {
                        l.insert(rng.usize(..=l.len()), json!([7, rng.u8(..4)]));
                    } else {
                        x.as_object_mut().unwrap().shift_remove("style");
                    }
                    t.at = None;
                }
                (5, _) => t.v["title"] = json!(rng.u8(..3)),
                (6, _) => {
                    if let Some(l) = t.list(None, "objects") {
                        rng.shuffle(l);
                    }
                    t.at = None;
                }
                _ => {
                    let x = thing(rng, next, 2);
                    match t.list(None, "objects") {
                        Some(l) => l.insert(rng.usize(..=l.len()), x),
                        None => t.v["objects"] = json!([x]),
                    }
                    t.at = None;
                }
            }
        }
        t.v
    }

    /// The first keys of all things.
    fn heads(v: &Value) -> Vec<String> {
        let mut l = vec![];
        lists(v, None, "", &mut l);
        l.iter().flat_map(|l| l.items).map(|x| x.as_object().unwrap().keys().next().unwrap().clone()).collect()
    }

    #[test]
    fn there_and_back() {
        let mut rng = fastrand::Rng::with_seed(11);
        let mut whole = 0;
        for round in 0..6000 {
            let mut next = 0;
            let a = file(&mut rng, &mut next);
            let b = changed(&a, &mut rng, &mut next);
            let c = diff(&a, &b);
            whole +=
                usize::from(c.iter().any(|c| c.id.is_none() && c.now.contains_key("objects") && c.was["objects"].as_array().is_some_and(|l| !l.is_empty())));
            let mut x = a.clone();
            assert_eq!(apply(&mut x, &c), [], "round {round}");
            assert_eq!(x, b, "round {round}: {}", json!(c));
            assert_eq!(heads(&x), heads(&b), "round {round}: {}", json!(c));
            assert_eq!(apply(&mut x, &back(&c)), [], "round {round} back: {}", json!(c));
            assert_eq!(x, a, "round {round} back: {}", json!(c));
            assert_eq!(heads(&x), heads(&a), "round {round} back: {}", json!(c));
        }
        // Only if something goes into a list whose entries didn't all have ids before.
        assert!(whole < 5, "the whole list {whole} times");
    }

    #[test]
    fn as_little_as_possible() {
        let list = |l: &[&str]| json!({"objects": l.iter().map(|i| json!({"object": "line", "id": i, "points": [[1, 1], [2, 2], [3, 3], [4, 4], [5, 5]]})).collect::<Vec<_>>()});
        let c = |a: &Value, b: &Value| serde_json::to_value(diff(a, b)).unwrap();
        // The first one goes to the back: one move, and not three.
        assert_eq!(
            c(&list(&["a", "b", "c", "d"]), &list(&["b", "c", "d", "a"])),
            json!([{"id": "a", "from": {"list": "objects", "before": "b"}, "place": {"list": "objects", "after": "d"}}])
        );
        let mut b = list(&["a", "b"]);
        b["objects"][1]["points"][2] = json!([3, 9]);
        b["objects"][1]["width"] = json!(4);
        assert_eq!(
            c(&list(&["a", "b"]), &b),
            json!([{"id": "b", "was": {"width": null}, "now": {"width": 4}}, {"id": "b", "list": "points", "at": 2, "were": [[3, 3]], "are": [[3, 9]]}])
        );
        // Into a new group.
        let a = list(&["a", "b", "c"]);
        let g = json!({"objects": [{"object": "group", "id": "g", "objects": [a["objects"][0], a["objects"][2]]}, a["objects"][1]]});
        let made = diff(&a, &g);
        assert_eq!(made.len(), 3, "{made:?}");
        assert_eq!(made[0].added, Some(json!({"object": "group", "id": "g", "objects": []})));
    }

    #[test]
    fn two_with_the_same_id() {
        let (a, b) = (json!({"l": [{"id": "x", "n": 1}, {"id": "x", "n": 2}], "m": 1}), json!({"l": [{"id": "x", "n": 1}, {"id": "x", "n": 3}], "m": 1}));
        let c = diff(&a, &b);
        let mut x = a.clone();
        assert_eq!((apply(&mut x, &c), &x), (vec![], &b));
        assert_eq!((apply(&mut x, &back(&c)), &x), (vec![], &a));
    }

    #[test]
    fn pages() {
        let lines = |s: &str| -> Vec<Value> { s.lines().map(|l| serde_json::from_str(l.trim()).unwrap()).collect() };
        let a = lines(
            r#"{"umodo":"stak/1","boxes":{"beside":["b1","b2"]}}
            {"text":"before the first box"}
            {"box":"Costs","id":"b1"}
            {"text":"one"}
            {"text":"two"}
            {"text":"three"}
            {"box":"Plan","id":"b2","level":2}
            {"bullet":"go"}"#,
        );
        assert_eq!(page_lines(&page_tree(&a)), a);
        let mut b = a.clone();
        b[4] = json!({"text": "two, changed"});
        b.swap(6, 2);
        b[6]["tint"] = json!(3);
        let c = diff(&page_tree(&a), &page_tree(&b));
        let mut x = page_tree(&a);
        assert_eq!(apply(&mut x, &c), []);
        assert_eq!(page_lines(&x), b, "{}", json!(c));
        assert_eq!(apply(&mut x, &back(&c)), []);
        assert_eq!(page_lines(&x), a);
        // One line of three.
        let mut b = a.clone();
        b[4] = json!({"text": "two, changed"});
        assert_eq!(
            json!(diff(&page_tree(&a), &page_tree(&b))),
            json!([{"id": "b1", "list": "lines", "at": 1, "were": [{"text": "two"}], "are": [{"text": "two, changed"}]}])
        );
    }

    #[test]
    fn undo_beside_somebody_else() {
        let mut h = History::new("C:/a/Plan.draw", None);
        let mut f = json!({"objects": []});
        let act = |h: &mut History, f: &mut Value, by: &str, did: &str, how: &dyn Fn(&mut Value)| {
            let before = f.clone();
            how(f);
            h.note(&before, f, by, did, "").map(|r| r.seq.unwrap())
        };
        act(&mut h, &mut f, "user", "drew a", &|f| f["objects"] = json!([{"id": "a", "width": 1, "color": "red"}]));
        act(&mut h, &mut f, "agent:claude", "drew b", &|f| f["objects"].as_array_mut().unwrap().push(json!({"id": "b", "width": 1})));
        act(&mut h, &mut f, "user", "made a thicker", &|f| f["objects"][0]["width"] = json!(5));
        act(&mut h, &mut f, "agent:claude", "made a blue", &|f| f["objects"][0]["color"] = json!("blue"));
        assert_eq!(act(&mut h, &mut f, "user", "nothing", &|_| {}), None);
        // The user's own last step goes back, and what the agent did stays.
        let d = h.undo(&mut f, "user", true).unwrap();
        assert_eq!((d.step.undoes, d.step.note.as_deref(), d.left.len()), (Some(3), Some("made a thicker"), 0));
        assert_eq!(f["objects"][0], json!({"id": "a", "width": 1, "color": "blue"}));
        // Then the one before: the object is gone, with the color that the agent gave it, and comes back with it.
        h.undo(&mut f, "user", true).unwrap();
        assert_eq!(f["objects"], json!([{"id": "b", "width": 1}]));
        assert_eq!(h.undo(&mut f, "user", true), None);
        h.redo(&mut f, "user", true).unwrap();
        assert_eq!(f["objects"][0]["id"], "a");
        h.redo(&mut f, "user", true).unwrap();
        assert_eq!(f["objects"][0]["width"], 5);
        assert_eq!(h.redo(&mut f, "user", true), None);
        // Everybody's last step.
        act(&mut h, &mut f, "agent:claude", "made a thin", &|f| f["objects"][0]["width"] = json!(2));
        let d = h.undo_step(&mut f, "user", 3).unwrap();
        assert_eq!(d.left, [Left { id: Some("a".into()), say: "width of a was changed since".into() }]);
        assert_eq!(f["objects"][0]["width"], 2);
        assert_eq!(h.undo(&mut f, "user", false).unwrap().step.note.as_deref(), Some("made a thin"));
        assert_eq!(f["objects"][0]["width"], 5);
        // As it was at any time.
        assert_eq!(h.at(&f, 2).0, json!({"objects": [{"id": "a", "width": 1, "color": "red"}, {"id": "b", "width": 1}]}));
        assert_eq!(h.at(&f, 0), (json!({"objects": []}), vec![]));
    }

    #[test]
    fn many_steps_and_the_file() {
        many(5, false);
        many(6, true);
    }

    /// `own`: some only take back what they did themselves, however much others did since.
    fn many(seed: u64, own: bool) {
        let d = std::env::temp_dir().join(format!("umodo-history-{}-{seed}", std::process::id()));
        let path = d.join("A drawing.draw");
        let mut rng = fastrand::Rng::with_seed(seed);
        let mut next = 0;
        let mut h = History::load(&path, Some("draw.op")).unwrap();
        let first = file(&mut rng, &mut next);
        let (mut f, mut versions) = (first.clone(), vec![first]);
        for i in 0..400 {
            match rng.u8(..6) {
                0 => drop(h.undo(&mut f, "user", own && rng.bool())),
                1 => drop(h.redo(&mut f, "user", own && rng.bool())),
                _ => {
                    let new = changed(&f, &mut rng, &mut next);
                    h.note(&f, &new, rng.choice(&["user", "agent:x"]).unwrap(), "changed", "");
                    f = new;
                }
            }
            while versions.len() <= h.steps.len() {
                versions.push(f.clone());
            }
            if i % 50 == 0 {
                h.save(&path).unwrap();
                h = History::load(&path, Some("draw.op")).unwrap();
            }
        }
        assert!(h.steps.len() > 200);
        for seq in (0..=h.steps.len()).step_by(7) {
            assert_eq!(h.at(&f, seq as u64), (versions[seq].clone(), vec![]), "after {seq}");
        }
        // All steps go back one after the other, and come again.
        let (all, last) = (h.stacks(None).0.len(), f.clone());
        let left: usize = (0..all).map(|_| h.undo(&mut f, "user", false).unwrap().left.len()).sum();
        assert_eq!(h.undo(&mut f, "user", false), None);
        if !own {
            assert_eq!((left, &f), (0, &versions[0]));
            assert!((0..all).all(|_| h.redo(&mut f, "user", false).unwrap().left.is_empty()));
            assert_eq!(f, last);
        }
        h.save(&path).unwrap();
        h.trim(20);
        h.save(&path).unwrap();
        let again = History::load(&path, None).unwrap();
        assert_eq!((again.steps.len(), again.steps.last()), (20, h.steps.last()));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn two_histories_of_one_file() {
        let line = |id: &str, w: u8| json!({"object": "line", "id": id, "width": w});
        let (mut pc, mut f) = (History::new("a.draw", None), json!({"objects": []}));
        let first = f.clone();
        f["objects"] = json!([line("a", 1)]);
        pc.note(&first, &f, "user", "drew a", "").unwrap().device = Some("pc".into());
        let (mut phone, mut g) = (pc.clone(), f.clone());
        let draw = |h: &mut History, f: &mut Value, id: &str| {
            let before = f.clone();
            f["objects"].as_array_mut().unwrap().push(line(id, 1));
            h.note(&before, f, "user", &format!("drew {id}"), "");
        };
        draw(&mut pc, &mut f, "b");
        draw(&mut phone, &mut g, "c");
        phone.undo(&mut g, "user", true).unwrap();
        phone.redo(&mut g, "user", true).unwrap();
        draw(&mut pc, &mut f, "d");
        // The file itself was joined by `merge`.
        let mut both = crate::merge::merge(&json!({"objects": [line("a", 1)]}), &f, &g, crate::merge::Prefer::Ours).0;
        let mut other = phone.clone();
        pc.join(&phone.steps);
        other.join(&[pc.steps.clone(), vec![]].concat());
        assert_eq!(pc.steps.iter().map(|s| s.did.as_deref().unwrap()).collect::<Vec<_>>(), ["drew a", "drew b", "drew c", "took back", "did again", "drew d"]);
        assert_eq!(pc.steps.iter().map(|s| s.seq.unwrap()).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
        assert_eq!((pc.steps[3].undoes, pc.steps[4].redoes), (Some(3), Some(3)));
        assert_eq!(other.steps, pc.steps, "the same on both devices");
        let once = pc.steps.clone();
        pc.join(&phone.steps);
        assert_eq!(pc.steps, once, "nothing twice");
        for id in ["d", "c", "b", "a"] {
            assert!(both["objects"].as_array().unwrap().iter().any(|x| x["id"] == id));
            assert_eq!(pc.undo(&mut both, "user", true).unwrap().left, []);
            assert!(!both["objects"].as_array().unwrap().iter().any(|x| x["id"] == id));
        }
    }

    #[test]
    fn numbers_are_the_same_however_they_are_written() {
        let v = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        let (a, b) = (
            v(r#"{"objects": [{"id": "a", "points": [[1, 2.0], [3, 4]], "width": 3}]}"#),
            v(r#"{"objects": [{"id": "a", "points": [[1.0, 2], [3.0, 4]], "width": 3.0}]}"#),
        );
        assert_eq!(diff(&a, &b), []);
        let mut c = b.clone();
        c["objects"][0]["width"] = json!(4.0);
        c["objects"][0]["points"][1][0] = json!(5.0);
        let steps = diff(&a, &c);
        let mut x = c.clone();
        assert_eq!(apply(&mut x, &back(&steps)), []);
        assert!(same(&x, &a), "{x}");
    }

    #[test]
    fn what_follows_from_the_rest_is_left_out() {
        let f = json!({"umodo": "draw/1", "seq": 4, "changed": "2026", "infos": {"changed": 1}, "objects": [{"id": "a", "looks": {"like": "a line"}, "changed": "2026", "text": ["looks"]}, 5]});
        assert_eq!(bare(&f), json!({"umodo": "draw/1", "infos": {"changed": 1}, "objects": [{"id": "a", "text": ["looks"]}, 5]}));
        assert_eq!(bare(&json!({"umodo": "stak/1", "seq": 1, "page": [{"looks": 1}]})), json!({"umodo": "stak/1", "page": [{"looks": 1}]}));
    }

    /// Of two who have changed the same, the later one counts, in whatever order their steps arrive.
    #[test]
    fn steps_arrive_late() {
        let start = json!({"objects": [{"id": "a", "width": 1, "points": [[0, 0], [1, 1], [2, 2]]}, {"id": "b"}]});
        let step = |t: i64, by: &str, f: &dyn Fn(&mut Value)| {
            let mut v = start.clone();
            f(&mut v);
            Record {
                t: Moment::Micros(t),
                by: Some(by.into()),
                did: Some("changed".into()),
                changes: diff(&start, &v),
                seq: Some(STRANGE + t as u64),
                ..Default::default()
            }
        };
        let all = [
            step(10, "x", &|v| v["objects"][0]["width"] = json!(2)),
            step(20, "y", &|v| v["objects"][0]["width"] = json!(3)),
            step(20, "z", &|v| drop(v["objects"].as_array_mut().unwrap().remove(1))),
            step(30, "x", &|v| v["objects"][1]["width"] = json!(9)),
            step(40, "y", &|v| v["objects"].as_array_mut().unwrap().push(json!({"id": "c"}))),
            step(50, "z", &|v| v["objects"].as_array_mut().unwrap().push(json!({"id": "d"}))),
            step(60, "x", &|v| v["objects"][0]["points"][1] = json!([5, 5])),
        ];
        let mut rng = fastrand::Rng::with_seed(1);
        let mut first: Option<(Value, Vec<Value>)> = None;
        for _ in 0..200 {
            let mut order = all.to_vec();
            rng.shuffle(&mut order);
            let (mut h, mut v) = (History::new("a", None), start.clone());
            while !order.is_empty() {
                let some = order.split_off(rng.usize(..order.len()));
                h.take_in(Some(&mut v), some);
            }
            let steps: Vec<Value> = h.steps.iter().map(|s| serde_json::to_value(s).unwrap()).collect();
            // And all the way back.
            assert_eq!(h.at(&v, 0), (start.clone(), vec![]));
            let (v0, s0) = first.get_or_insert_with(|| (v.clone(), steps.clone()));
            assert_eq!((&v, &steps), (&*v0, &*s0));
        }
        let (v, steps) = first.unwrap();
        assert_eq!(v, json!({"objects": [{"id": "a", "width": 3, "points": [[0, 0], [5, 5], [2, 2]]}, {"id": "c"}, {"id": "d"}]}));
        let numbers: Vec<_> =
            steps.iter().map(|s| (s["seq"].as_u64().unwrap(), s["changes"].as_array().map_or(0, Vec::len), s.get("meant").is_some())).collect();
        // What was meant for the thing that is gone had no effect.
        assert_eq!(numbers, [(1, 1, false), (2, 1, true), (3, 1, false), (4, 0, true), (5, 1, true), (6, 1, true), (7, 1, false)]);
    }

    /// Two programs have the same drawing open, and both write to its history.
    #[test]
    fn somebody_else_wrote_steps_meanwhile() {
        let d = std::env::temp_dir().join(format!("umodo-history-{}-two", std::process::id()));
        let path = d.join("a.draw");
        let step = |h: &mut History, n: u8, by: &str| _ = h.note(&json!({"objects": [], "n": n}), &json!({"objects": [], "n": n + 1}), by, "counted", "");
        let mut a = History::load(&path, None).unwrap();
        step(&mut a, 0, "user");
        assert_eq!(a.save(&path), Ok(vec![]));
        let mut b = History::load(&path, None).unwrap();
        step(&mut a, 1, "user");
        step(&mut b, 1, "agent:x");
        step(&mut a, 2, "user");
        let n = [b.save(&path), a.save(&path), b.save(&path)].map(|r| r.unwrap().len());
        assert_eq!(n, [0, 1, 2]);
        for h in [&a, &b, &History::load(&path, None).unwrap()] {
            let all: Vec<_> = h.steps.iter().map(|s| (s.seq.unwrap(), s.by.as_deref().unwrap(), s.changes[0].was["n"].as_u64().unwrap())).collect();
            assert_eq!(all, [(1, "user", 0), (2, "user", 1), (3, "agent:x", 1), (4, "user", 2)]);
        }
        // Back one by one, and each time as it was then.
        let mut past = Past::new(json!({"objects": [{"id": "x"}], "n": 3}));
        assert!(past.thing("x").is_some() && past.thing("y").is_none());
        let left: Vec<usize> = a.steps.iter().rev().map(|s| past.back(s).len()).collect();
        // Both had counted from 1 to 2. It is taken back once, and then it is so already.
        assert_eq!((left, &past.into_file()["n"]), (vec![0; 4], &json!(0)));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A thousand objects of a large drawing are changed at once, and then all are deleted.
    #[test]
    fn large() {
        let mut f = json!({"objects": (0..5000).map(|i| json!({"object": "line", "id": format!("i{i}"), "points": [[i, 1], [i, 2], [i, 3]], "color": "#ffffff", "width": 3})).collect::<Vec<_>>()});
        let a = f.clone();
        for o in f["objects"].as_array_mut().unwrap().iter_mut().take(1000) {
            o["points"] = json!([[1, 1], [2, 2]]);
        }
        for (b, n) in [(f, 1000), (json!({"objects": []}), 5000)] {
            let s = std::time::Instant::now();
            let c = diff(&a, &b);
            let t = s.elapsed();
            assert_eq!(c.len(), n);
            let mut x = a.clone();
            assert!(apply(&mut x, &c).is_empty() && x == b);
            let u = s.elapsed();
            assert!(apply(&mut x, &back(&c)).is_empty() && x == a);
            println!("what is different: {t:?}, doing it: {:?}, taking it back: {:?}", u - t, s.elapsed() - u);
            // Less than a second, but not on a computer that does many other things.
            assert!(s.elapsed().as_secs() < 60);
        }
    }
}
