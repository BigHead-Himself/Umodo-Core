//! What can be told about a result: its own infos, those of what it is connected with, and what is worked out from them.
//!
//! A path like `p.album.p.artist.genre` leads from a song to its album, from there to the artist, and to an info of
//! that. Files and folders are connected without anybody saying so: a folder is the parent of what lies in it.

use crate::bind::State;
use crate::bundle::Bundle;
use crate::find::{Key, kind_of_file, known};
use crate::items::{id_text, read_id};
use seekore::disk::Disk;
use seekore::found::Hit;
use seekore::plan;
use serde_json::{Value as Json, json};
use std::cmp::Ordering;
use umodo_formats::arrange::What;
use umodo_formats::fold::fold;
use umodo_formats::formula::{Formula, V};
use umodo_formats::infos::InfoPath;
use umodo_formats::query::words::{file_kind, is_disk, key_stem, kind_stem};
use umodo_formats::query::{Relation, natural};
use umodo_formats::time::{Micros, Now};
use umodo_formats::value::Value;

/// One result: a file or folder on a disk, an item that is none here, or a bundle of infos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ref {
    /// The place of the disk in the list, or one of the two below.
    on: u32,
    n: u32,
}

const ITEM: u32 = u32::MAX;
const BUNDLE: u32 = u32::MAX - 1;

impl Ref {
    pub fn file(h: Hit) -> Ref {
        Ref { on: h.disk as u32, n: h.entry }
    }
    pub fn item(n: u32) -> Ref {
        Ref { on: ITEM, n }
    }
    pub fn bundle(n: usize) -> Ref {
        Ref { on: BUNDLE, n: n as u32 }
    }
    pub fn hit(self) -> Option<Hit> {
        (self.on < BUNDLE).then_some(Hit { disk: self.on as usize, entry: self.n })
    }
    pub fn is_bundle(self) -> Option<usize> {
        (self.on == BUNDLE).then_some(self.n as usize)
    }
}

/// A path to an info, looked up once for many results.
#[derive(Clone, Debug)]
pub struct Way {
    /// Where it goes first: how what lies there is connected, and what it is.
    steps: Vec<(Relation, Key, String)>,
    relation: Relation,
    last: Key,
    /// The last name as a kind, if there is anything of that kind.
    kind: Option<String>,
    disk: Option<plan::Key>,
}

impl Way {
    /// Can the last name mean a kind of things, and not only an info?
    pub fn is_kind(&self) -> bool {
        self.kind.is_some()
    }
}

/// What is shown, or sorted or grouped by, looked up once for many results.
#[derive(Clone, Debug)]
pub enum Get {
    Info(Way),
    Formula(Box<Formula>, Vec<(InfoPath, Way)>),
}

/// The place of a value in an order: numbers first, then times, then texts.
#[derive(Clone, Debug, PartialEq)]
pub enum Rank {
    Number(f64),
    Time(i64),
    Text(String),
}

impl Rank {
    pub fn of(v: &Value, now: &Now) -> Rank {
        let time = |v: &Value| v.span(&now.zone).map(|s| Rank::Time(if s.from == i64::MIN { s.to } else { s.from }));
        match v {
            Value::Number(n) | Value::Amount(n, _) => Rank::Number(*n),
            Value::Flag(b) => Rank::Number(f64::from(u8::from(*b))),
            Value::Duration(d) => Rank::Number(*d as f64),
            Value::Time(..) | Value::Between(..) => time(v).unwrap_or(Rank::Text(fold(&v.say()))),
            // `2026-07` stands among days that are known better.
            Value::Text(s) if s.len() == 7 && s.as_bytes()[4] == b'-' && s.as_bytes()[0].is_ascii_digit() => time(v).unwrap_or(Rank::Text(fold(s))),
            // Capitals and accents don't matter for the order.
            v => Rank::Text(fold(&v.say())),
        }
    }

    pub fn order(&self, o: &Rank) -> Ordering {
        let nr = |r: &Rank| match r {
            Rank::Number(_) => 0,
            Rank::Time(_) => 1,
            Rank::Text(_) => 2,
        };
        match (self, o) {
            (Rank::Number(a), Rank::Number(b)) => a.total_cmp(b),
            (Rank::Time(a), Rank::Time(b)) => a.cmp(b),
            (Rank::Text(a), Rank::Text(b)) => natural(a, b),
            _ => nr(self).cmp(&nr(o)),
        }
    }
}

/// By which two values are the same.
pub fn sign(v: &Value) -> String {
    match v {
        Value::Item(id, _) => format!("item:{id}"),
        Value::File(p, _) => format!("file:{p}"),
        v => fold(&v.say()),
    }
}

/// Everything that is asked while results are put in order or shown.
#[derive(Clone, Copy)]
pub struct See<'a> {
    pub state: &'a State,
    pub disks: &'a [&'a Disk],
    pub now: &'a Now,
    pub bundles: &'a [Bundle],
}

impl<'a> See<'a> {
    pub fn way(&self, p: &InfoPath) -> Way {
        let mut l: Vec<(Relation, Key, String)> = p.steps.iter().map(|s| (s.relation, self.state.key(&s.name), kind_stem(&s.name))).collect();
        let (relation, last, kind) = l.pop().expect("a path has a name in it");
        let is = is_disk(&kind).is_some() || file_kind(&kind).is_some() || self.state.items.kinds.find(&kind).is_some();
        Way { steps: l, relation, disk: last.file.and_then(plan::Key::read), last, kind: is.then_some(kind) }
    }

    pub fn get(&self, w: &What) -> Get {
        match w {
            What::Info(p) => Get::Info(self.way(p)),
            What::Formula(f) => Get::Formula(f.clone(), f.infos().into_iter().map(|p| (p.clone(), self.way(p))).collect()),
        }
    }

    /// All values of this for a result.
    pub fn values(&self, r: Ref, g: &Get) -> Vec<Value> {
        match g {
            Get::Info(w) => self.along(r, w),
            Get::Formula(f, ways) => {
                let v = f.run(&|p: &InfoPath| ways.iter().find(|w| w.0 == *p).map(|w| self.along(r, &w.1)).unwrap_or_default(), self.now);
                match v {
                    V::List(l) => l.iter().filter_map(V::value).collect(),
                    v => v.value().into_iter().collect(),
                }
            }
        }
    }

    /// Where a value of a result stands among those of others: as the app says that has brought it, or as usual.
    pub(crate) fn rank(&self, r: Ref, w: &What, v: &Value) -> Rank {
        let own = || {
            let What::Info(p) = w else { return None };
            self.state.place_in_order(self.item(r)?, &key_stem(&p.steps.first().filter(|_| p.is_own())?.name), v)
        };
        let n = if self.state.brought.types.is_empty() { None } else { own() };
        n.map_or_else(|| Rank::of(v, self.now), |n| Rank::Number(n as f64))
    }

    /// The one value that it has, if that is a time that its disk knows. Much quicker than [`See::values`].
    pub(crate) fn moment(&self, r: Ref, g: &Get) -> Option<Micros> {
        let Get::Info(Way { steps, relation: Relation::Relative, disk: Some(key), .. }) = g else { return None };
        let h = r.hit().filter(|_| steps.is_empty())?;
        self.disks[h.disk].moment(*key, h.entry)
    }

    /// The item that it is, if it is one.
    pub fn item(&self, r: Ref) -> Option<u32> {
        match r.on {
            ITEM => Some(r.n),
            BUNDLE => None,
            d => self.state.at(self.disks.get(d as usize)?, r.n).find(|n| self.state.items.list[*n as usize].is_there()),
        }
    }

    /// An item as a result: as its file, if that is on one of the disks.
    pub fn of(&self, n: u32) -> Ref {
        let p = self.state.placed(n);
        match self.disks.iter().position(|d| p.stamp != 0 && d.stamp == p.stamp && !self.state.is_part(n)) {
            Some(disk) => Ref::file(Hit { disk, entry: p.entry }),
            None => Ref::item(n),
        }
    }

    pub fn title(&self, r: Ref) -> String {
        if let Some(b) = r.is_bundle() {
            return self.bundles[b].title();
        }
        match (self.item(r), r.hit()) {
            (Some(n), _) => self.state.title_of(n),
            (None, Some(h)) => self.disks[h.disk].name(h.entry).into_owned(),
            _ => String::new(),
        }
    }

    /// What a file is by its extension; a folder is a folder.
    fn file_kind(&self, h: Hit) -> &'static str {
        let d = self.disks[h.disk];
        if d.is_folder(h.entry) {
            return "folder";
        }
        kind_of_file(&d.name(h.entry))
    }

    /// The infos of the thing itself.
    fn own(&self, r: Ref, k: &Key, disk: Option<plan::Key>) -> Vec<Value> {
        if let Some(b) = r.is_bundle() {
            let b = &self.bundles[b];
            return b.own(&k.stem).unwrap_or_else(|| self.each_once(b.of.iter().flat_map(|o| self.own(*o, k, disk))));
        }
        // What the disk says about a file is newer than what was once noted.
        if let (Some(h), Some(key)) = (r.hit(), disk) {
            return self.disks[h.disk].value(key, h.entry).into_iter().collect();
        }
        if let (Some(h), "file-kind") = (r.hit(), k.stem.as_str()) {
            return vec![Value::Text(self.file_kind(h).into())];
        }
        if let Some(n) = self.item(r) {
            let l = self.state.said(n, k);
            if !l.is_empty() {
                return l;
            }
            let l = known(self.state, n, k);
            if !l.is_empty() {
                return l;
            }
        }
        match (r.hit(), k.stem.as_str()) {
            (Some(h), "kind") => vec![Value::Text(self.file_kind(h).into())],
            (Some(_), "title") => vec![Value::Text(self.title(r))],
            _ => vec![],
        }
    }

    /// Many owners can have the same value.
    fn each_once(&self, l: impl Iterator<Item = Value>) -> Vec<Value> {
        let mut seen = rustc_hash::FxHashSet::default();
        l.filter(|v| seen.insert(sign(v))).collect()
    }

    /// The values at the end of a path.
    pub fn along(&self, r: Ref, w: &Way) -> Vec<Value> {
        // Most paths are only a name.
        if w.steps.is_empty() && w.relation == Relation::Relative {
            let l = self.own(r, &w.last, w.disk);
            if !l.is_empty() || w.kind.is_none() {
                return l;
            }
        }
        let mut at = vec![r];
        for (relation, key, kind) in &w.steps {
            let mut next = vec![];
            for x in at {
                next.extend(self.next(x, *relation, Some(kind)));
                // `album` can also be an info that is an item.
                if *relation == Relation::Relative && r.is_bundle().is_none() {
                    next.extend(self.own(x, key, None).into_iter().filter_map(|v| match v {
                        Value::Item(id, _) => read_id(&id).and_then(|id| self.state.items.by_id.get(&id)).map(|n| self.of(self.state.items.real(*n))),
                        _ => None,
                    }));
                }
            }
            next.sort_unstable();
            next.dedup();
            at = next;
        }
        if w.relation == Relation::Relative && !w.steps.is_empty() {
            let l = self.each_once(at.iter().flat_map(|x| self.own(*x, &w.last, w.disk)));
            if !l.is_empty() {
                return l;
            }
        }
        // The last name can be what it is connected with, instead of an info: `p.album`.
        if let Some(kind) = &w.kind {
            let mut l: Vec<Ref> = at.iter().flat_map(|x| self.next(*x, w.relation, Some(kind))).collect();
            l.sort_unstable();
            l.dedup();
            if !l.is_empty() {
                return l.into_iter().map(|x| self.thing(x)).collect();
            }
        }
        if w.relation == Relation::Relative {
            return vec![];
        }
        // `p.year`: of a parent of whatever kind.
        let mut l: Vec<Ref> = at.iter().flat_map(|x| self.next(*x, w.relation, None)).collect();
        l.sort_unstable();
        l.dedup();
        self.each_once(l.into_iter().flat_map(|x| self.own(x, &w.last, w.disk)))
    }

    /// A result as the value of an info.
    pub fn thing(&self, r: Ref) -> Value {
        if let Some(n) = self.item(r) {
            let id = id_text(self.state.items.list[n as usize].id);
            return Value::Item(id.clone(), json!({"item": id, "title": self.state.title_of(n)}));
        }
        match r.hit() {
            Some(h) => {
                let p = self.disks[h.disk].path(h.entry).trim_end_matches('/').to_string();
                Value::File(p.clone(), json!({ "file": p }))
            }
            None => Value::Json(Json::Null),
        }
    }

    /// Is it of this kind? The kind as [`kind_stem`] writes it.
    pub fn is_a(&self, r: Ref, kind: &str) -> bool {
        if self.item(r).is_some_and(|n| self.state.is_a(n, kind)) {
            return true;
        }
        let Some(h) = r.hit() else { return false };
        let d = self.disks[h.disk];
        match is_disk(kind) {
            Some("disk") => true,
            Some("folder") => d.is_folder(h.entry),
            Some(_) => !d.is_folder(h.entry),
            None => file_kind(kind).is_some_and(|k| {
                let n = d.name(h.entry);
                !d.is_folder(h.entry) && n.rfind('.').is_some_and(|i| i > 0 && k.ext.contains(&fold(&n[i + 1..]).as_str()))
            }),
        }
    }

    /// What it is connected with in this way, of this kind or of any.
    pub(crate) fn next(&self, r: Ref, relation: Relation, kind: Option<&str>) -> Vec<Ref> {
        let mut out = vec![];
        let fits = |x: &Ref| kind.is_none_or(|k| self.is_a(*x, k));
        if let Some(b) = r.is_bundle() {
            // The parents of infos are the things that have them.
            if matches!(relation, Relation::Parent | Relation::Relative) {
                out.extend(self.bundles[b].of.iter().copied().filter(fits));
            }
            return out;
        }
        if let Some(n) = self.item(r) {
            out.extend(self.state.tied(n, relation).into_iter().map(|o| self.of(o)).filter(fits));
            // The file that it is a part of, if that isn't an item.
            let p = self.state.placed(n);
            if matches!(relation, Relation::Parent | Relation::Relative) && self.state.is_part(n) {
                let whole = self.disks.iter().position(|d| d.stamp == p.stamp).map(|disk| Ref::file(Hit { disk, entry: p.entry }));
                out.extend(whole.filter(|w| self.item(*w).is_none()).filter(fits));
            }
        }
        if let Some(h) = r.hit() {
            let d = self.disks[h.disk];
            let file = |entry| Ref::file(Hit { disk: h.disk, entry });
            if matches!(relation, Relation::Parent | Relation::Relative) {
                out.extend(d.parent(h.entry).map(file).filter(fits));
            }
            if matches!(relation, Relation::Child | Relation::Relative) {
                if d.is_folder(h.entry) {
                    out.extend(d.kids(h.entry).into_iter().map(file).filter(fits));
                }
                if self.item(r).is_none() {
                    out.extend(self.state.parts_at(d, h.entry).filter(|n| self.state.items.list[*n as usize].is_there()).map(Ref::item).filter(fits));
                }
            }
            if relation == Relation::Sibling {
                out.extend(d.parent(h.entry).into_iter().flat_map(|p| d.kids(p)).filter(|e| *e != h.entry).map(file).filter(fits));
            }
        }
        out
    }

    /// Several values as they stand in a file: one, or a list.
    pub fn json(l: &[Value]) -> Option<Json> {
        match l {
            [] => None,
            [v] => Some(v.write()),
            l => Some(l.iter().map(Value::write).collect()),
        }
    }
}
