//! Things that apps bring: what they work out from their own files, records and rules, as long as somebody looks for it.
//!
//! An app says once which types of things it has ([`Type`]). Whoever searches for one of them by its name, `@meal` or
//! `@activity when:today`, wants it from the app ([`Umodex::wanted`]). The app brings it ([`Umodex::bring`]), and then what changes,
//! until nobody looks any more. None of it is written down. What was said about the same thing is there with it, so a meal is found
//! by a tag that somebody gave it.
//!
//! Most types are there as a whole: they are laid over the items, and a thing that is a file or an item stays what it is. Of others
//! there is no end, like the times at which something repeats, or there are millions. They come for a stretch of time, and a search
//! for them has a [`Table`] of its own.

use crate::bind::State;
use crate::companion::{Layer, Whom, made_id};
use crate::find::Say;
use crate::items::{Id, Stamp, infos_json, read_id};
use crate::live::Live;
use crate::results::{Page, Row};
use crate::see::{Ref, See};
use crate::{A_LONG_WHILE, Core, News, Umodex, lasts, lock};
use rustc_hash::{FxHashMap, FxHashSet};
use seekore::disk::Disk;
use seekore::seeker::Seeker;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use umodo_formats::query::words::{file_kind, is_disk, key_stem, kind_stem};
use umodo_formats::query::{Matcher, Query, Test, parse};
use umodo_formats::time::{Micros, Now, Time, now, utc_text};
use umodo_formats::types::common::Infos;
use umodo_formats::types::info::Act;
use umodo_formats::value::{Kind, Value};

/// A type of things that an app brings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Type {
    pub app: String,
    /// "meal"
    pub name: String,
    /// The info that says when it was or will be: that is what `when:` asks for.
    pub when: String,
    /// The info that says until when, or how long.
    pub until: String,
    /// It is brought for a stretch of time, never as a whole.
    pub timed: bool,
    /// They are items that the index has anyway: the app is never asked for them.
    pub items: bool,
    /// The stretch for searches that name none: "today". Without it, the app brings each of them once for such a search: an event that
    /// comes each week is one event.
    pub usual: String,
    /// What the values of its infos are.
    pub infos: Vec<(String, Kind)>,
    /// Infos whose values have an order of their own: "waits" comes before "done".
    pub orders: Vec<(String, Vec<String>)>,
}

/// One thing of an app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    /// By which the app knows it. If it is the ID of an item, the thing is that item.
    pub key: String,
    pub kind: String,
    pub title: String,
    pub infos: Map<String, Json>,
    /// The file or folder that it is.
    pub path: String,
    /// The ID of an item that it is a time of: what was said about that one holds for it too.
    pub of: String,
    /// How it looks, for whoever shows it. Nobody searches this.
    pub look: Json,
}

/// What somebody looks for and an app can bring: all things of a type, or those of a stretch of time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Wanted {
    pub app: String,
    pub kind: String,
    /// The stretch, in whole days. Without one of them, it is open there.
    pub from: Option<Micros>,
    pub to: Option<Micros>,
}

impl Wanted {
    pub fn is_timed(&self) -> bool {
        self.from.is_some() || self.to.is_some()
    }

    /// The name under which it is laid over items, as the path of a companion is.
    fn giver(&self) -> String {
        format!("app:{}/{}/{}/{}", self.app, self.kind, self.from.unwrap_or(0), self.to.unwrap_or(0))
    }
}

/// The texts that an app says of a thing, as the key that words are looked for in.
pub(crate) const WORDING: &str = "wording";

/// A search for things of apps: their words are looked for in all that the apps say of them, not only in their titles.
pub(crate) fn in_wording(q: &Query) -> Query {
    match q {
        Query::All(l) => Query::All(l.iter().map(in_wording).collect()),
        Query::One(l) => Query::One(l.iter().map(in_wording).collect()),
        Query::Not(q) => Query::Not(Box::new(in_wording(q))),
        Query::Text(p) if !p.is_path() => Query::One(vec![q.clone(), Query::Key { key: WORDING.into(), tests: vec![Test::Like(p.clone())] }]),
        q => q.clone(),
    }
}

/// Is it the name of something that an app has brought, and no path of a file?
pub(crate) fn is_giver(s: &str) -> bool {
    s.starts_with("app:")
}

/// Why a search may show less than there is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lacks {
    /// These apps haven't brought their things yet.
    Waits(Vec<String>),
    /// Something doesn't come, and why.
    Trouble(String),
    /// Nobody knows things of these kinds.
    Unknown(Vec<String>),
}

/// The things of one list, by their keys: the number of the item that each one is, and what was brought.
type Things = BTreeMap<String, (u32, Arc<Thing>)>;

/// What apps have brought into a state.
#[derive(Debug, Default)]
pub struct Brought {
    /// By their names, as names of kinds are compared. Two apps can have things of the same kind.
    pub types: FxHashMap<String, Vec<Type>>,
    lists: FxHashMap<Wanted, Things>,
    /// Those of which everything is there.
    whole: FxHashSet<Wanted>,
    /// Why something doesn't come.
    trouble: FxHashMap<Wanted, String>,
    /// The thing that an item is: whose it is, and what.
    of: FxHashMap<u32, (Arc<str>, Arc<Thing>)>,
}

/// Searches for things that come for a stretch of time have an index of their own: these things, and whatever else is looked for with
/// them. It is there as long as one of these searches is open.
pub struct Table {
    pub needs: Vec<Wanted>,
    pub(crate) say: Say,
}

/// What is looked for, and since when something isn't any more.
#[derive(Default)]
pub(crate) struct Wants {
    now: Vec<Wanted>,
    old: Vec<(Wanted, Instant)>,
}

/// What nobody looks for any more stays for so long: many go back to what they saw a moment ago.
pub(crate) const A_BREAK: Duration = Duration::from_secs(60);

/// What was said about a thing before an app brought it counts less than what the app says of it: it has worked that out from all
/// that there is. What is said later counts more again.
const SAID: Stamp = Stamp { time: 2, device: 0 };

/// What a thing that is neither a file nor an item is called in the logs, should somebody say something about it.
pub(crate) fn id_of(app: &str, t: &Thing) -> Id {
    read_id(&t.key).unwrap_or_else(|| made_id(&format!("{app}|{}|{}", t.kind, t.key)))
}

/// The moments that tests let through, from the first one to the last one.
fn moments(tests: &[Test], now: &Now) -> Option<Range<Micros>> {
    let real = |r: &Range<Micros>| r.start < r.end && *r != (i64::MIN..i64::MAX);
    let l: Vec<Range<Micros>> = tests.iter().filter_map(|t| Matcher::new(t, now).moments()).filter(real).collect();
    Some(l.iter().map(|r| r.start).min()?..l.iter().map(|r| r.end).max()?)
}

/// The day of a moment, from midnight to midnight.
fn day(at: Micros, now: &Now) -> Option<Range<Micros>> {
    let d = Now { at, ..now.clone() }.local().date().to_string();
    let s = Time::read(&d)?.span(&now.zone);
    Some(s.from..s.to)
}

impl State {
    /// What an app has, instead of what it said before. False: that is the same.
    fn set_types(&mut self, app: &str, l: Vec<Type>) -> bool {
        let mut old: Vec<&Type> = self.brought.types.values().flatten().filter(|t| t.app == app).collect();
        let mut new: Vec<&Type> = l.iter().collect();
        old.sort_by(|a, b| a.name.cmp(&b.name));
        new.sort_by(|a, b| a.name.cmp(&b.name));
        if old == new {
            return false;
        }
        self.brought.types.values_mut().for_each(|l| l.retain(|t| t.app != app));
        for t in l {
            let to = self.brought.types.entry(kind_stem(&t.name)).or_default();
            to.push(t);
            to.sort_by(|a, b| a.app.cmp(&b.app));
        }
        self.brought.types.retain(|_, l| !l.is_empty());
        self.know_types();
        true
    }

    fn know_types(&mut self) {
        let all = self.brought.types.iter().flat_map(|(k, l)| l.iter().flat_map(|t| &t.infos).map(move |(name, kind)| (key_stem(name), k.clone(), *kind)));
        self.companions.apps = all.collect();
        self.companions.declare();
        self.version += 1;
    }

    /// The type of a thing: that of the app that has brought it, or of any that knows the kind.
    fn type_at(&self, n: u32) -> Option<&Type> {
        let l = self.brought.types.get(&kind_stem(self.items.kind_of(n)))?;
        let app = self.brought.of.get(&n).map(|t| &t.0);
        l.iter().find(|t| app.is_some_and(|a| **a == *t.app)).or(l.first())
    }

    /// The texts that an app says of a thing, without times and numbers.
    pub(crate) fn wording(&self, n: u32) -> Vec<Value> {
        let Some((_, t)) = self.brought.of.get(&n) else { return vec![] };
        let of = self.type_at(n);
        let is_text =
            |k: &str| of.and_then(|t| t.infos.iter().find(|i| i.0 == k)).is_none_or(|i| matches!(i.1, Kind::Text | Kind::Choice | Kind::File | Kind::Item));
        let mut out = vec![];
        for (_, v) in t.infos.iter().filter(|i| is_text(i.0)) {
            match v {
                Json::String(s) => out.push(Value::Text(s.clone())),
                Json::Array(l) => out.extend(l.iter().filter_map(Json::as_str).map(|s| Value::Text(s.into()))),
                _ => (),
            }
        }
        out
    }

    /// Where a value of this info stands among the others, if the app says so of its things.
    pub(crate) fn place_in_order(&self, n: u32, stem: &str, v: &Value) -> Option<usize> {
        let l = &self.type_at(n)?.orders.iter().find(|o| key_stem(&o.0) == stem)?.1;
        let s = v.say();
        Some(l.iter().position(|x| *x == s).unwrap_or(l.len()))
    }

    /// When something of a type that an app knows was or will be.
    pub(crate) fn when_of(&self, n: u32) -> Option<Value> {
        let t = self.type_at(n)?;
        let one = |name: &str| if name.is_empty() { None } else { self.said(n, &self.key(name)).into_iter().next() };
        let a = one(&t.when)?;
        let zone = Now::here().zone;
        let from = a.span(&zone)?.from;
        let to = match one(&t.until) {
            Some(Value::Duration(d)) => from + d,
            Some(Value::Number(s)) => from + (s * 1e6) as Micros,
            Some(v) => v.span(&zone)?.from,
            None => return Some(a),
        };
        // What ends at midnight isn't on the next day.
        let (a, b) = (utc_text(from), utc_text((to - 1).max(from)));
        Some(Value::Between(Time::read(&a), Time::read(&b), json!({ "from": a, "to": b })))
    }

    /// What a search looks for that apps can bring.
    pub(crate) fn needs(&self, q: &Query, now: &Now) -> Vec<Wanted> {
        let mut out = vec![];
        if !self.brought.types.is_empty() {
            self.look_for(q, Some(&[]), now, &mut out);
        }
        out.sort();
        out.dedup();
        out
    }

    /// `spans`: the stretches of time that are said so far, with the infos of which they are said. None: only what comes as a whole,
    /// or each of them once, is looked for.
    fn look_for(&self, q: &Query, spans: Option<&[(String, Range<Micros>)]>, now: &Now, out: &mut Vec<Wanted>) {
        match q {
            Query::All(l) => {
                let here = |q: &Query| if let Query::Key { key, tests } = q { Some((key_stem(key), moments(tests, now)?)) } else { None };
                let all: Option<Vec<_>> = spans.map(|s| s.iter().cloned().chain(l.iter().filter_map(here)).collect());
                l.iter().for_each(|q| self.look_for(q, all.as_deref(), now, out));
            }
            Query::One(l) => l.iter().for_each(|q| self.look_for(q, spans, now, out)),
            Query::Near { of, .. } => self.look_for(of, None, now, out),
            Query::Kind(l) => {
                let types = l.iter().filter_map(|k| self.brought.types.get(&kind_stem(k))).flatten();
                out.extend(types.filter_map(|t| want_of(t, spans, now)));
            }
            _ => {}
        }
    }

    fn is_table(&self, needs: &[Wanted]) -> bool {
        needs.iter().any(Wanted::is_timed)
    }

    /// Takes in what has changed in a list: what is gone, and what is new or different. `said`: what is to be laid under a thing.
    /// Returns the items that this is about.
    fn bring(&mut self, w: &Wanted, cut: &[String], put: &[Arc<Thing>], said: impl Fn(&Thing) -> Option<Act>, disks: &[&Disk]) -> Vec<u32> {
        let (by, app): (String, Arc<str>) = (w.giver(), w.app.as_str().into());
        let mut l = self.brought.lists.remove(w).unwrap_or_default();
        let mut touched = vec![];
        for key in cut.iter().chain(put.iter().map(|t| &t.key)) {
            let Some((n, t)) = l.remove(key) else { continue };
            if let Some(x) = self.companions.layers.get_mut(&n) {
                x.said.retain(|s| s.0 != by);
            }
            self.companions.waits_no_more(&t.path, &by);
            // Another list can have it too.
            let other = self.brought.lists.iter().find_map(|(w, l)| l.get(key).filter(|x| x.0 == n).map(|x| (w.app.as_str().into(), x.1.clone())));
            match other {
                Some(o) => drop(self.brought.of.insert(n, o)),
                None => drop(self.brought.of.remove(&n)),
            }
            touched.push(n);
        }
        let strong = Stamp { time: now(), device: 0 };
        for t in put {
            let id = id_of(&w.app, t);
            let file = if t.path.is_empty() || lasts(&id) { None } else { self.whom(&Whom::Path(t.path.trim_end_matches('/').into()), &by, disks) };
            let n = file.unwrap_or_else(|| self.items.item(id));
            let mut a = Act { by: Some(w.app.clone()), r#is: Some(t.kind.clone()), ..Default::default() };
            for (k, v) in &t.infos {
                // People give tags too, and both count.
                let to: &mut Infos = if key_stem(k) == "tag" { &mut a.add } else { &mut a.set };
                to.0.insert(k.clone(), v.clone());
            }
            if !t.title.is_empty() {
                a.set.put("title", t.title.clone());
            }
            let bare = &self.items.list[n as usize];
            let to = self.companions.layers.entry(n).or_insert_with(|| Layer { bare: bare.clone(), said: vec![] });
            to.said.extend(said(t).map(|a| (by.clone(), a, SAID)));
            to.said.push((by.clone(), a, strong));
            self.brought.of.insert(n, (app.clone(), t.clone()));
            l.insert(t.key.clone(), (n, t.clone()));
            touched.push(n);
        }
        if !l.is_empty() {
            self.brought.lists.insert(w.clone(), l);
        }
        touched.sort_unstable();
        touched.dedup();
        touched.iter().for_each(|n| self.layer(*n));
        touched
    }

    /// Files of things may be there now that weren't when these were brought, and others gone.
    fn bring_again(&mut self, giver: &str, disks: &[&Disk]) -> Vec<u32> {
        let Some(w) = self.brought.lists.keys().find(|w| w.giver() == giver).cloned() else { return vec![] };
        let all: Vec<(u32, Arc<Thing>)> = self.brought.lists[&w].values().filter(|t| !t.1.path.is_empty()).cloned().collect();
        let mut put = vec![];
        for (n, t) in all {
            let file = self.whom(&Whom::Path(t.path.trim_end_matches('/').into()), giver, disks);
            if file.unwrap_or_else(|| self.items.item(id_of(&w.app, &t))) != n {
                put.push(t);
            }
        }
        if put.is_empty() { vec![] } else { self.bring(&w, &[], &put, |_| None, disks) }
    }

    /// The lists in which something is a file, by the names under which they are laid over items.
    fn givers_of_files(&self) -> impl Iterator<Item = String> {
        self.brought.lists.iter().filter(|l| l.1.values().any(|t| !t.1.path.is_empty())).map(|l| l.0.giver())
    }

    /// What was brought for an item that only existed here belongs to another one from now on.
    pub(crate) fn brought_to(&mut self, from: u32, to: u32) {
        let Some(t) = self.brought.of.remove(&from) else { return };
        self.brought.of.insert(to, t);
        for x in self.brought.lists.values_mut().flat_map(|l| l.values_mut()).filter(|x| x.0 == from) {
            x.0 = to;
        }
    }

    /// The thing of an app that an item is: whose it is, and what.
    pub fn thing_of(&self, n: u32) -> Option<&(Arc<str>, Arc<Thing>)> {
        self.brought.of.get(&n)
    }

    /// The item that a thing of an app is here.
    pub(crate) fn find_thing(&self, app: &str, kind: &str, key: &str) -> Option<u32> {
        let mut l = self.brought.lists.iter().filter(|l| l.0.app == app && l.0.kind == kind);
        l.find_map(|(_, l)| l.get(key).map(|x| x.0))
    }

    /// The infos of an item as if no app had brought anything.
    fn without_apps(&mut self, n: u32) -> Map<String, Json> {
        let Some(l) = self.companions.layers.get(&n) else { return infos_json(&self.items, n) };
        let (bare, said) = (l.bare.clone(), l.said.iter().filter(|s| !is_giver(&s.0)).cloned().collect::<Vec<_>>());
        let was = std::mem::replace(&mut self.items.list[n as usize], bare);
        for (_, a, at) in &said {
            self.items.lay(n, a, *at);
        }
        let infos = infos_json(&self.items, n);
        self.items.list[n as usize] = was;
        infos
    }

    /// Why a search for this may show less than there is.
    pub(crate) fn lacks(&self, needs: &[Wanted]) -> Option<Lacks> {
        if let Some(t) = needs.iter().find_map(|w| self.brought.trouble.get(w)) {
            return Some(Lacks::Trouble(t.clone()));
        }
        let mut l: Vec<String> = needs.iter().filter(|w| !self.brought.whole.contains(w)).map(|w| w.app.clone()).collect();
        l.dedup();
        (!l.is_empty()).then_some(Lacks::Waits(l))
    }

    /// The kinds in a search that nobody knows: no app has such things, there are none, and no info has that name.
    pub fn unknown_kinds(&self, q: &Query) -> Vec<String> {
        fn names<'a>(q: &'a Query, out: &mut Vec<&'a String>) {
            match q {
                Query::All(l) | Query::One(l) => l.iter().for_each(|q| names(q, out)),
                Query::Not(q) => names(q, out),
                Query::Near { of, .. } => names(of, out),
                Query::Kind(l) => out.extend(l),
                _ => {}
            }
        }
        let mut l = vec![];
        names(q, &mut l);
        let there = |k: &str| self.items.kinds.find(k).is_some_and(|k| self.items.being[k as usize].iter().any(|n| self.items.list[*n as usize].is_there()));
        l.retain(|k| {
            let stem = kind_stem(k);
            let known = is_disk(k).is_some() || file_kind(k).is_some() || self.brought.types.contains_key(&stem) || there(&stem);
            !known && self.infos_asked(&Query::Kind(vec![k.to_string()])).is_none()
        });
        l.into_iter().cloned().collect()
    }

    /// What was said about a thing, and about the item that it is a time of.
    fn said_of(&self, app: &str, t: &Thing) -> Option<Act> {
        let mut infos = Map::new();
        for id in [Some(id_of(app, t)), read_id(&t.of)].into_iter().flatten() {
            let Some(n) = self.items.by_id.get(&id).map(|n| self.items.real(*n)).filter(|n| self.items.list[*n as usize].is_there()) else { continue };
            for (k, v) in infos_json(&self.items, n) {
                infos.entry(k).or_insert(v);
            }
        }
        infos.shift_remove("thing");
        (!infos.is_empty()).then(|| Act { set: Infos(infos), ..Default::default() })
    }

    fn note(&mut self, w: &Wanted, whole: bool, trouble: &Option<String>) -> bool {
        let new = whole && self.brought.whole.insert(w.clone());
        let other = self.brought.trouble.get(w) != trouble.as_ref();
        match trouble {
            Some(t) => drop(self.brought.trouble.insert(w.clone(), t.clone())),
            None => drop(self.brought.trouble.remove(w)),
        }
        new || other
    }

    /// Whether the logs say what it is.
    fn is_named(&self, n: u32) -> bool {
        let bare = self.companions.layers.get(&n).map_or(&self.items.list[n as usize], |l| &l.bare);
        !bare.kind.1.is_empty()
    }
}

/// What a search wants of this type: everything, or a stretch.
fn want_of(t: &Type, spans: Option<&[(String, Range<Micros>)]>, now: &Now) -> Option<Wanted> {
    let all = Wanted { app: t.app.clone(), kind: t.name.clone(), from: None, to: None };
    if t.items {
        return None;
    }
    if !t.timed {
        return Some(all);
    }
    // What belongs to one of them belongs to the thing itself, and not to one of its times.
    let Some(spans) = spans else { return t.usual.is_empty().then_some(all) };
    let when = key_stem(&t.when);
    let said = spans.iter().filter(|s| s.0 == "when" || s.0 == when).map(|s| s.1.clone()).reduce(|a, b| a.start.max(b.start)..a.end.min(b.end));
    let usual = || match parse(&format!("when:\"{}\"", t.usual)).query {
        Query::Key { tests, .. } if !t.usual.is_empty() => moments(&tests, now),
        _ => None,
    };
    let Some(r) = said.or_else(usual) else { return Some(all) };
    if r.start >= r.end {
        return None;
    }
    // In whole days: whoever looks at another hour of the same day gets the same.
    let from = (r.start > i64::MIN).then(|| day(r.start, now).map(|d| d.start)).flatten();
    let to = (r.end < i64::MAX).then(|| day(r.end - 1, now).map(|d| d.end)).flatten();
    Some(Wanted { from, to, ..all })
}

/// What is gone from a list, and what is new or different in it.
fn changes(had: Option<&Things>, mut cut: Vec<String>, mut put: Vec<Arc<Thing>>, whole: bool) -> (Vec<String>, Vec<Arc<Thing>>) {
    if let Some(had) = had {
        if whole {
            let now: FxHashSet<&str> = put.iter().map(|t| t.key.as_str()).collect();
            cut = had.keys().filter(|k| !now.contains(k.as_str())).cloned().collect();
        }
        put.retain(|t| had.get(&t.key).is_none_or(|h| h.1 != *t));
    }
    (cut, put)
}

impl Core {
    /// What a search looks for that apps can bring, and the table for it if it needs one.
    pub(crate) fn sought(&self, q: &Query, now: &Now) -> (Vec<Wanted>, Option<Arc<Table>>) {
        let (needs, own) = {
            let s = self.read();
            let n = s.needs(q, now);
            let own = s.is_table(&n);
            (n, own)
        };
        let t = own.then(|| self.table(&needs));
        (needs, t)
    }

    fn table(&self, needs: &[Wanted]) -> Arc<Table> {
        // Nothing is brought meanwhile: it would be missing here.
        let mut l = lock(&self.tables);
        l.retain(|t| t.strong_count() > 0);
        let others: Vec<Arc<Table>> = l.iter().filter_map(Weak::upgrade).collect();
        if let Some(t) = others.iter().find(|t| t.needs == needs) {
            return t.clone();
        }
        let main = self.read();
        let mut s = State::new(main.items.devices.name(main.device));
        s.brought.types = main.brought.types.clone();
        s.know_types();
        // What is there already, whoever has it.
        for w in needs {
            let here = |b: &Brought| {
                Some((b.lists.get(w).cloned().unwrap_or_default(), b.whole.contains(w), b.trouble.get(w).cloned())).filter(|x| x.1 || !x.0.is_empty())
            };
            let Some((l, whole, trouble)) = here(&main.brought).or_else(|| others.iter().find_map(|t| here(&t.say.state().brought))) else { continue };
            let put: Vec<Arc<Thing>> = l.into_values().map(|t| t.1).collect();
            let l = s.bring(w, &[], &put, |t| main.said_of(&w.app, t), &[]);
            s.told(&l, &[]);
            s.note(w, whole, &trouble);
        }
        drop(main);
        let t = Arc::new(Table { needs: needs.to_vec(), say: Say::new(s) });
        l.push(Arc::downgrade(&t));
        t
    }

    fn all_tables(&self) -> Vec<Arc<Table>> {
        lock(&self.tables).iter().filter_map(Weak::upgrade).collect()
    }

    fn wanted(&self) -> Vec<Wanted> {
        let mut l: Vec<Wanted> = self.lives().iter().flat_map(|l| l.wants()).collect();
        l.sort();
        l.dedup();
        l
    }

    /// Tells it if something else is looked for than the last time, and lets go what nobody has looked for in so long.
    pub(crate) fn see_wanted(&self, seeker: &Seeker, stays: Duration) {
        let l = self.wanted();
        let (news, old) = {
            let mut w = lock(&self.wants);
            let news = w.now != l;
            if news {
                let was = std::mem::replace(&mut w.now, l.clone());
                w.old.retain(|x| !l.contains(&x.0));
                w.old.extend(was.into_iter().filter(|x| !l.contains(x)).map(|x| (x, Instant::now())));
            }
            let old: Vec<Wanted> = w.old.extract_if(.., |x| x.1.elapsed() >= stays).map(|x| x.0).collect();
            (news, old)
        };
        for w in old {
            self.bring(&w, true, vec![], vec![], None, seeker);
            self.write().brought.whole.remove(&w);
        }
        if news {
            (self.tell)(&News::Wanted);
        }
    }

    /// Something was said about items: where tables have things of them, it stands there too.
    pub(crate) fn said_in_tables(&self, ids: &[Id]) {
        let all = lock(&self.tables);
        for t in all.iter().filter_map(Weak::upgrade) {
            let main = self.read();
            let mut s = t.say.0.write();
            let about = |w: &Wanted, t: &Thing| ids.contains(&id_of(&w.app, t)) || read_id(&t.of).is_some_and(|o| ids.contains(&o));
            let l: Vec<(Wanted, Vec<Arc<Thing>>)> = s
                .brought
                .lists
                .iter()
                .map(|(w, l)| (w.clone(), l.values().filter(|x| about(w, &x.1)).map(|x| x.1.clone()).collect::<Vec<_>>()))
                .filter(|x| !x.1.is_empty())
                .collect();
            for (w, l) in l {
                let n = s.bring(&w, &[], &l, |t| main.said_of(&w.app, t), &[]);
                s.told(&n, &[]);
            }
        }
    }

    /// Lays over the items what has changed in a list, or puts it into the tables that need it. `whole`: `put` is all there is.
    fn bring(&self, w: &Wanted, whole: bool, cut: Vec<String>, put: Vec<Thing>, trouble: Option<String>, seeker: &Seeker) {
        let put: Vec<Arc<Thing>> = put.into_iter().map(Arc::new).collect();
        let (mut main_changed, mut news) = (false, false);
        {
            // Nobody makes a table meanwhile that would miss this.
            let tables = lock(&self.tables);
            if !w.is_timed() {
                seeker.with(|disks| {
                    let mut s = self.write();
                    let (cut, put) = changes(s.brought.lists.get(w), cut.clone(), put.clone(), whole);
                    let l = s.bring(w, &cut, &put, |_| None, disks);
                    s.told(&l, disks);
                    main_changed = !l.is_empty();
                    news = s.note(w, whole, &trouble);
                });
            }
            for t in tables.iter().filter_map(Weak::upgrade).filter(|t| t.needs.contains(w)) {
                let (main, mut s) = (self.read(), t.say.0.write());
                let (cut, put) = changes(s.brought.lists.get(w), cut.clone(), put.clone(), whole);
                let l = s.bring(w, &cut, &put, |t| main.said_of(&w.app, t), &[]);
                s.told(&l, &[]);
                news |= s.note(w, whole, &trouble) || !l.is_empty();
            }
        }
        if main_changed {
            seeker.others_changed();
            self.lives().iter().for_each(|l| l.items_changed());
        } else if news {
            self.lives().iter().filter(|l| l.wants().contains(w)).for_each(|l| l.changed());
        }
    }

    /// The files of things that were brought are looked for again: of these lists, or of all.
    pub(crate) fn bring_files(&self, givers: Option<Vec<String>>, seeker: &Seeker) {
        let l = givers.unwrap_or_else(|| self.read().givers_of_files().collect());
        if l.is_empty() {
            return;
        }
        let ids = seeker.with(|disks| {
            let mut s = self.write();
            let mut l: Vec<u32> = l.iter().flat_map(|g| s.bring_again(g, disks)).collect();
            l.sort_unstable();
            l.dedup();
            s.told(&l, disks);
            l.into_iter().map(|n| s.items.list[n as usize].id).collect::<Vec<_>>()
        });
        self.items_changed(ids, seeker);
    }
}

impl Umodex {
    /// The types of things that an app brings, instead of those that it had.
    pub fn types(&self, app: &str, l: Vec<Type>) {
        let gone: Vec<Wanted> = {
            let mut s = self.core.write();
            let names: Vec<String> = l.iter().map(|t| t.name.clone()).collect();
            if !s.set_types(app, l) {
                return;
            }
            let all: FxHashSet<&Wanted> = s.brought.lists.keys().chain(&s.brought.whole).collect();
            all.into_iter().filter(|w| w.app == app && !names.contains(&w.kind)).cloned().collect()
        };
        gone.iter().for_each(|w| self.bring(w, true, vec![], vec![]));
        for t in self.core.all_tables() {
            let main = self.core.read();
            let mut s = t.say.0.write();
            s.brought.types = main.brought.types.clone();
            s.know_types();
        }
        // An open search can mean something else now.
        self.core.lives().iter().for_each(|l| l.items_changed());
        self.core.see_wanted(&self.seeker, A_BREAK);
    }

    /// What all open searches look for that apps can bring. Somebody hears of it ([`News::Wanted`]) when it is something else.
    pub fn wanted(&self) -> Vec<Wanted> {
        self.core.wanted()
    }

    /// Takes in what an app has of something that is wanted. `whole`: this is all of it. Otherwise, these are gone, and these are new
    /// or different.
    pub fn bring(&self, w: &Wanted, whole: bool, cut: Vec<String>, put: Vec<Thing>) {
        if !w.is_timed() && put.iter().any(|t| !t.path.is_empty()) {
            // Only the lists of files can tell which ones they are.
            self.wake(A_LONG_WHILE);
        }
        self.core.bring(w, whole, cut, put, None, &self.seeker);
    }

    /// It doesn't come, and why.
    pub fn cannot_bring(&self, w: &Wanted, why: &str) {
        self.core.bring(w, false, vec![], vec![], Some(why.into()), &self.seeker);
    }

    /// All items of these kinds as they were said, without anything that apps have brought: for the apps themselves, which would
    /// take what they have worked out for something that somebody said.
    pub fn said(&self, kinds: &[&str]) -> Vec<Row> {
        let all = kinds.iter().flat_map(|k| self.search(&*format!("@{k}"), 0..usize::MAX).rows).filter(|r| r.id.is_some());
        let (own, mut out): (Vec<Row>, Vec<Row>) = all.partition(|r| r.thing.is_some());
        if !own.is_empty() {
            let mut s = self.core.write();
            out.extend(own.into_iter().filter(|r| r.id.is_some_and(|id| lasts(&id))).filter_map(|mut r| {
                let n = s.items.by_id.get(&r.id?).map(|n| s.items.real(*n))?;
                (r.infos, r.thing) = (s.without_apps(n), None);
                r.title = r.infos.get("title").and_then(Json::as_str).map_or(r.title, String::from);
                Some(r)
            }));
        }
        out
    }

    /// One thing that an app has brought, by its kind and the key by which the app knows it.
    pub fn thing(&self, app: &str, kind: &str, key: &str) -> Option<Row> {
        let at = |s: &State| s.find_thing(app, kind, key);
        let here = at(&self.state());
        if let Some(n) = here {
            return self.seeker.with(|disks| {
                let state = self.state();
                let see = See { state: &state, disks, now: &Now::here(), bundles: &[] };
                Some(see.whole_row(see.of(n), &[]))
            });
        }
        self.core.all_tables().iter().find_map(|t| {
            let state = t.say.state();
            let n = at(&state)?;
            Some(See { state: &state, disks: &[], now: &Now::here(), bundles: &[] }.whole_row(Ref::item(n), &[]))
        })
    }

    /// Searches once, and gives apps so long at most for bringing what is looked for.
    pub fn search_waiting(&self, ask: impl Into<crate::ask::Ask>, rows: Range<usize>, most: Duration) -> Page {
        let ask = ask.into();
        if self.core.sought(&parse(&ask.find).query, &Now::here()).0.is_empty() {
            return self.search(ask, rows);
        }
        let (l, end) = (self.live(ask, |_| {}), Instant::now() + most);
        while matches!(l.lacks(), Some(Lacks::Waits(_))) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        l.page(rows)
    }

    /// Before something is said about a thing that only an app has brought so far: what it is has to be known without the app too.
    pub(crate) fn name_things(&self, acts: &mut [Act]) {
        for a in acts.iter_mut().filter(|a| a.r#is.is_none() && a.of.is_none() && !a.gone) {
            let Some(id) = a.item.as_deref().and_then(read_id).filter(|id| !lasts(id)) else { continue };
            let thing = |s: &State| s.items.by_id.get(&id).and_then(|n| s.thing_of(*n)).cloned();
            {
                let s = self.state();
                if s.items.by_id.get(&id).is_some_and(|n| s.is_named(*n)) {
                    continue;
                }
            }
            let here = thing(&self.state());
            let Some((app, t)) = here.or_else(|| self.core.all_tables().iter().find_map(|t| thing(&t.say.state()))) else { continue };
            a.r#is = Some(t.kind.clone());
            if !a.set.0.contains_key("title") {
                a.set.put("title", t.title.clone());
            }
            a.set.put("thing", format!("{app}/{}/{}", t.kind, t.key));
        }
    }

    /// Asks the table that has an item with this ID.
    pub(crate) fn in_tables<T>(&self, id: Id, f: impl Fn(&State, u32) -> T) -> Option<T> {
        self.core.all_tables().iter().find_map(|t| {
            let s = t.say.state();
            s.items.by_id.get(&id).copied().filter(|n| s.items.list[*n as usize].is_there()).map(|n| f(&s, n))
        })
    }
}

impl Live {
    /// What it looks for that apps can bring.
    pub fn wants(&self) -> Vec<Wanted> {
        self.over().map_or(vec![], |o| o.needs)
    }

    /// In which row a thing of an app is, by its kind and its key.
    pub fn place_of(&self, app: &str, kind: &str, key: &str) -> Option<usize> {
        self.place_at(|state, disks| ref_of(app, kind, key, state, disks))
    }
}

pub(crate) fn ref_of(app: &str, kind: &str, key: &str, state: &State, disks: &[&Disk]) -> Option<Ref> {
    Some(See { state, disks, now: &Now::here(), bundles: &[] }.of(state.find_thing(app, kind, key)?))
}
