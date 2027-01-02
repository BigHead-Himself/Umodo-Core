//! Searching items: by their infos, tags and kinds, and by what they are connected with.
//!
//! The same search is asked in two places. Files are found by [`seekore`], which asks here only for what it can't know
//! ([`Others`]). Items that aren't files on this device are looked through here for the whole search.

use crate::bind::State;
use crate::brought::WORDING;
use crate::items::{Items, Val};
use crate::see::{See, Way};
use parking_lot::{RwLock, RwLockReadGuard};
use rayon::prelude::*;
use rustc_hash::FxHashSet;
use seekore::bits::Bits;
use seekore::disk::Disk;
use seekore::find::{OnlyFiles, Others};
use seekore::hurry::{hurries, together};
use seekore::plan::{PathTest, Plan};
use std::sync::Arc;
use umodo_formats::fold::fold;
use umodo_formats::formula::{self, Formula};
use umodo_formats::infos::InfoPath;
use umodo_formats::query::words::{file_key, file_kind, is_disk, key_stem, kind_of_ext, kind_stem};
use umodo_formats::query::{Fit, Matcher, Query, Relation, Search, Test, TextMatcher};
use umodo_formats::time::{Micros, Now, Time, utc_text};
use umodo_formats::value::Value;

/// An info that is asked for, looked up once for many items.
#[derive(Clone, Debug)]
pub struct Key {
    pub stem: String,
    /// Its number, and those of other keys that mean the same.
    pub keys: Vec<u32>,
    /// If files have it too: by which name.
    pub file: Option<&'static str>,
}

/// A search over items, made ready.
#[derive(Clone, Debug)]
pub enum Want {
    Any,
    All(Vec<Want>),
    One(Vec<Want>),
    Not(Box<Want>),
    /// The name of the kind for comparing, and the extensions if it is a kind of files.
    Kind(Vec<(String, Vec<&'static str>, Option<&'static str>)>),
    Tag(Vec<String>),
    /// In the title or the name.
    Text(TextMatcher),
    InPath(Box<PathTest>),
    /// In a folder, however deep.
    Below(Box<PathTest>),
    Key {
        key: Key,
        tests: Vec<Matcher>,
        or_none: bool,
    },
    /// An info of something that it is connected with.
    Path {
        way: Box<Way>,
        tests: Vec<Matcher>,
        or_none: bool,
    },
    /// Something that it is connected with fits. The plan is the same for files that aren't items.
    Near(Relation, Box<Want>, Box<Plan>),
    Formula(Box<Formula>),
    Nothing,
}

impl State {
    /// Looks up the name of an info.
    pub fn key(&self, name: &str) -> Key {
        let stem = key_stem(name);
        let mut keys: Vec<u32> = self.items.keys.find(&stem).into_iter().collect();
        keys.extend(self.companions.same.get(&stem).into_iter().flatten().filter_map(|s| self.items.keys.find(s)));
        Key { stem, keys, file: file_key(name).map(|f| f.name) }
    }

    /// Makes a search ready for the items as they are now.
    pub fn want(&self, q: &Query, now: &Now) -> Want {
        match q {
            Query::Any => Want::Any,
            Query::All(l) => Want::All(l.iter().map(|q| self.want(q, now)).collect()),
            Query::One(l) => Want::One(l.iter().map(|q| self.want(q, now)).collect()),
            Query::Not(q) => Want::Not(Box::new(self.want(q, now))),
            Query::Kind(l) => Want::Kind(l.iter().map(|k| (kind_stem(k), file_kind(k).map(|f| f.ext.to_vec()).unwrap_or_default(), is_disk(k))).collect()),
            Query::Tag(l) => Want::Tag(l.iter().map(|t| fold(t.trim_start_matches('#'))).collect()),
            Query::Text(p) if p.is_path() => Want::InPath(Box::new(PathTest::new(p, false))),
            Query::Text(p) => Want::Text(TextMatcher::new(p)),
            Query::Key { key, tests } => {
                let about = file_key(key).map_or("", |f| f.name);
                if matches!(about, "path" | "in") && tests.iter().all(|t| matches!(t, Test::Like(p) if about == "in" || matches!(p.fit, Fit::In | Fit::Whole)))
                {
                    let of = |p| if about == "in" { Want::Below(Box::new(PathTest::new(p, true))) } else { Want::InPath(Box::new(PathTest::new(p, false))) };
                    return Want::One(tests.iter().filter_map(|t| if let Test::Like(p) = t { Some(of(p)) } else { None }).collect());
                }
                let or_none = tests.contains(&Test::Empty);
                let tests = tests.iter().filter(|t| **t != Test::Empty).map(|t| Matcher::new(t, now)).collect();
                match InfoPath::read_key(key) {
                    Some(p) => Want::Path { way: Box::new(See { state: self, disks: &[], now, bundles: &[] }.way(&p)), tests, or_none },
                    None => Want::Key { key: self.key(key), tests, or_none },
                }
            }
            Query::Near { relation, of } => {
                Want::Near(*relation, Box::new(self.want(of, now)), Box::new(Plan::new(&Search { query: (**of).clone(), ..Default::default() }, now)))
            }
            Query::Formula(f) => formula::parse(f).map_or(Want::Nothing, |f| Want::Formula(Box::new(f))),
        }
    }
}

impl Want {
    /// Is it about something that was said, and not only about files?
    pub fn asks_items(&self) -> bool {
        match self {
            Want::All(l) | Want::One(l) => l.iter().any(Want::asks_items),
            Want::Not(_) | Want::Any | Want::Nothing | Want::Text(_) | Want::InPath(_) | Want::Below(_) => false,
            Want::Kind(l) => l.iter().any(|k| k.1.is_empty() && k.2.is_none()),
            Want::Tag(_) | Want::Near(..) | Want::Formula(_) | Want::Path { .. } => true,
            Want::Key { key, .. } => key.file.is_none(),
        }
    }

    /// Is something worked out from what time it is? Words like `today` are looked at elsewhere.
    pub fn asks_time(&self) -> bool {
        match self {
            Want::All(l) | Want::One(l) => l.iter().any(Want::asks_time),
            Want::Not(w) | Want::Near(_, w, _) => w.asks_time(),
            Want::Formula(f) => f.is_timely(),
            _ => false,
        }
    }
}

/// All values of a key of an item, also those that every file has.
pub fn values(s: &State, n: u32, k: &Key) -> Vec<Value> {
    let own = s.said(n, k);
    if own.is_empty() { known(s, n, k) } else { own }
}

/// What a file is by its extension: "audio". The kind of the item that it is can say more: "song".
pub fn kind_of_file(name: &str) -> &'static str {
    name.rfind('.').filter(|i| *i > 0).and_then(|i| kind_of_ext(&fold(&name[i + 1..]))).unwrap_or("file")
}

/// Infos that things have without anybody having said them.
pub fn is_known(stem: &str) -> bool {
    matches!(stem, "id" | "title" | "kind" | "file-kind" | "said" | "by" | "missing" | "when" | WORDING)
}

/// What is known about an item without anybody having said it.
pub fn known(s: &State, n: u32, k: &Key) -> Vec<Value> {
    let i = &s.items.list[n as usize];
    let text = |s: String| vec![Value::Text(s)];
    let name = || s.name_of(n);
    let time = |t: Option<Micros>| t.map(utc_text).and_then(|t| Some(Value::Time(Time::read(&t)?, t))).into_iter().collect();
    match k.file.unwrap_or(&k.stem) {
        "title" => text(s.title_of(n)),
        "name" => text(name()),
        "stem" => text(name().rsplit_once('.').map_or(name(), |x| x.0.to_string())),
        "ext" => name().rsplit_once('.').filter(|x| !x.0.is_empty()).map(|x| Value::Text(x.1.to_string())).into_iter().collect(),
        "path" | "in" => s.path_of(n).map(Value::Text).into_iter().collect(),
        "size" => i.of.as_ref().and_then(|o| o.size.1).map(|b| Value::Number(b as f64)).into_iter().collect(),
        "modified" => time(i.of.as_ref().and_then(|o| o.changed.1)),
        "created" => time(i.of.as_ref().and_then(|o| o.created.1)),
        "name-length" => vec![Value::Number(name().chars().count() as f64)],
        "id" => text(crate::items::id_text(i.id)),
        "file-kind" => {
            if i.of.is_some() {
                text(kind_of_file(&name()).into())
            } else {
                vec![]
            }
        }
        "kind" => Some(s.items.kind_of(n)).filter(|k| !k.is_empty()).map(|k| Value::Text(k.into())).into_iter().collect(),
        // When something was last said about it.
        "said" => time(Some(i.last.time)),
        // Who has said something about it.
        "by" => {
            let l: FxHashSet<u32> = i.infos.iter().flat_map(|x| x.1.values()).map(|v| v.by).collect();
            l.into_iter().map(|b| Value::Text(s.items.people.name(b).to_string())).collect()
        }
        // The time of something that an app has brought, and the words in which it speaks of it.
        "when" => s.when_of(n).into_iter().collect(),
        WORDING => s.wording(n),
        // Its file isn't where it was.
        "missing" => vec![Value::Flag(s.is_missing(n))],
        _ => vec![],
    }
}

fn is_tag(have: &str, want: &str) -> bool {
    let h = fold(have.trim_start_matches('#'));
    h.strip_prefix(want).is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

/// What the name of a tie means for searches.
pub fn relation(name: &str) -> Relation {
    match name {
        "parent" | "part-of" | "instance-of" | "in" => Relation::Parent,
        "child" | "part" | "instance" => Relation::Child,
        "sibling" => Relation::Sibling,
        _ => Relation::Relative,
    }
}

impl State {
    /// The values of this info that somebody has said.
    pub fn said(&self, n: u32, k: &Key) -> Vec<Value> {
        for key in &k.keys {
            let l: Vec<Value> = self.items.values(n, *key).map(|v| self.read(n, *key, v)).collect();
            if !l.is_empty() {
                return l;
            }
        }
        vec![]
    }

    /// A value as what its key is declared to be.
    pub fn read(&self, n: u32, key: u32, v: &Val) -> Value {
        let kind = if self.companions.types.is_empty() { None } else { self.companions.type_of(self.items.keys.name(key), self.items.kind_of(n)) };
        Value::read(&v.core().json(), kind)
    }

    /// Is it an item of this kind? It has one that it mainly is, and can have others as an info: `"add": {"kind": "task"}`.
    pub fn is_a(&self, n: u32, stem: &str) -> bool {
        let k = self.items.kind_of(n);
        !k.is_empty() && kind_stem(k) == stem
            || self.items.keys.find("kind").is_some_and(|k| self.items.values(n, k).any(|v| matches!(v, Val::Text(t) if kind_stem(t) == stem)))
    }

    /// Does this item fit? Conditions on connected items are answered by `near`, one set for each of them.
    fn fits(&self, n: u32, w: &Want, now: &Now, near: &[(*const Want, Bits)], disks: &[&Disk]) -> bool {
        let i = &self.items.list[n as usize];
        match w {
            Want::Any => true,
            Want::Nothing => false,
            Want::All(l) => l.iter().all(|w| self.fits(n, w, now, near, disks)),
            Want::One(l) => l.iter().any(|w| self.fits(n, w, now, near, disks)),
            Want::Not(w) => !self.fits(n, w, now, near, disks),
            Want::Kind(l) => l.iter().any(|(stem, ext, disk)| {
                // A page of a file isn't a file.
                self.is_a(n, stem)
                    || !self.is_part(n)
                        && match disk {
                            Some("disk") => i.of.as_ref().is_some_and(|o| o.file.1.is_some()),
                            Some("file") => i.of.as_ref().and_then(|o| o.file.1.as_ref()).is_some_and(|f| !f.1),
                            Some("folder") => i.of.as_ref().and_then(|o| o.file.1.as_ref()).is_some_and(|f| f.1),
                            _ => !ext.is_empty() && self.name_of(n).rsplit_once('.').is_some_and(|x| ext.contains(&fold(x.1).as_str())),
                        }
            }),
            Want::Tag(l) => self.items.keys.find("tag").is_some_and(|k| {
                self.items.values(n, k).any(|v| match v {
                    Val::Text(t) => l.iter().any(|w| is_tag(t, w)),
                    v => l.iter().any(|w| is_tag(&Value::read(&v.json(), None).say(), w)),
                })
            }),
            Want::Text(m) => m.matches(&self.title_of(n)) || self.path_of(n).is_some_and(|p| m.matches(p.rsplit('/').next().unwrap_or(&p))),
            Want::InPath(t) => self.path_of(n).is_some_and(|p| t.fits(&p)),
            Want::Below(t) => self.path_of(n).is_some_and(|p| p.match_indices('/').any(|(i, _)| t.fits(&p[..i]))),
            Want::Key { key, tests, or_none } => {
                let v = values(self, n, key);
                if v.is_empty() { *or_none } else { v.iter().any(|v| tests.iter().any(|t| t.matches(v))) }
            }
            Want::Path { way, tests, or_none } => {
                let see = See { state: self, disks, now, bundles: &[] };
                let v = see.along(see.of(n), way);
                if v.is_empty() { *or_none } else { v.iter().any(|v| tests.iter().any(|t| t.matches(v))) }
            }
            Want::Near(..) => near.iter().find(|x| std::ptr::eq(x.0, w)).is_some_and(|x| x.1.get(n)),
            Want::Formula(f) => {
                let see = See { state: self, disks, now, bundles: &[] };
                f.run(&|p: &InfoPath| see.along(see.of(n), &see.way(p)), now).is_true()
            }
        }
    }

    /// Items that this one is connected with in this way, as somebody said of either of the two, or because one is a part of
    /// the other.
    pub fn tied(&self, n: u32, r: Relation) -> Vec<u32> {
        let i = &self.items.list[n as usize];
        let fits = |x: Relation| r == Relation::Relative || x == r;
        let to = |t: &(u32, crate::items::Id)| self.items.by_id.get(&t.1).map(|o| self.items.real(*o));
        let mut l: Vec<u32> = i.tied().filter(|t| fits(relation(self.items.keys.name(t.0)))).filter_map(|t| to(&t)).collect();
        l.extend(
            self.back
                .get(&n)
                .into_iter()
                .flatten()
                .copied()
                .filter(|o| self.items.list[*o as usize].tied().any(|t| to(&t) == Some(n) && fits(relation(self.items.keys.name(t.0)).back()))),
        );
        let part = self.is_part(n);
        l.extend(self.of_its_file(n).into_iter().filter(|o| {
            r == match (part, self.is_part(*o)) {
                (true, false) => Relation::Parent,
                (false, true) => Relation::Child,
                (true, true) => Relation::Sibling,
                // The file once more: an item that only a companion speaks of.
                (false, false) => return false,
            } || r == Relation::Relative
        }));
        l.retain(|o| *o != n && self.items.list[*o as usize].is_there());
        l.sort_unstable();
        l.dedup();
        l
    }

    /// Items next to those that fit.
    fn beside(&self, r: Relation, of: &Bits) -> Bits {
        let mut out = Bits::none(self.items.list.len());
        match r {
            Relation::Sibling => {
                // Others with the same parent, besides what was called a sibling itself.
                for n in of.iter() {
                    self.tied(n, r).into_iter().for_each(|o| out.set(o));
                    for p in self.tied(n, Relation::Parent) {
                        self.tied(p, Relation::Child).into_iter().filter(|o| *o != n).for_each(|o| out.set(o));
                    }
                }
            }
            Relation::Ancestor | Relation::Descendant => {
                let step = if r == Relation::Ancestor { Relation::Child } else { Relation::Parent };
                let mut open: Vec<u32> = of.iter().collect();
                while let Some(n) = open.pop() {
                    for o in self.tied(n, step) {
                        if !out.get(o) {
                            out.set(o);
                            open.push(o);
                        }
                    }
                }
            }
            // Its parent fits: it is a child of one that fits.
            r => of.iter().flat_map(|n| self.tied(n, r.back())).for_each(|o| out.set(o)),
        }
        out
    }

    /// The items that fit, whether they are files or not. Formulas can ask more about files on these disks.
    pub fn all_items(&self, w: &Want, now: &Now, disks: &[&Disk]) -> Bits {
        self.some_items(w, now, disks, |_| true)
    }

    /// The same, of only those items.
    pub fn some_items(&self, w: &Want, now: &Now, disks: &[&Disk], only: impl Fn(u32) -> bool + Sync) -> Bits {
        // Conditions on connected items first, from the inside out.
        fn inner<'a>(w: &'a Want, out: &mut Vec<&'a Want>) {
            match w {
                Want::All(l) | Want::One(l) => l.iter().for_each(|w| inner(w, out)),
                Want::Not(w) => inner(w, out),
                Want::Near(..) => out.push(w),
                _ => {}
            }
        }
        let mut l = vec![];
        inner(w, &mut l);
        let near: Vec<(*const Want, Bits)> = l
            .into_iter()
            .map(|w| {
                let Want::Near(r, of, plan) = w else { unreachable!() };
                let mut near = self.beside(*r, &self.all_items(of, now, disks));
                if matches!(r, Relation::Parent | Relation::Relative | Relation::Ancestor) && !of.asks_items() {
                    self.parts_of_files(*r, plan, disks).for_each(|n| near.set(n));
                }
                (w as *const Want, near)
            })
            .collect();
        let near = Near(near);
        let mut out = Bits::none(self.items.list.len());
        let fits = |n: &u32| self.items.list[*n as usize].is_there() && only(*n) && self.fits(*n, w, now, near.get(), disks);
        let found: Vec<u32> = match self.few(w) {
            Some(l) => together(|| l.into_par_iter().with_min_len(64).filter(fits).collect()),
            None => together(|| (0..self.items.list.len() as u32).into_par_iter().with_min_len(256).filter(fits).collect()),
        };
        found.into_iter().for_each(|n| out.set(n));
        out
    }

    /// Items that are parts of files, with the disk and the file.
    fn parts<'a>(&'a self, disks: &'a [&'a Disk]) -> impl Iterator<Item = (u32, &'a Disk, u32)> {
        (0..self.items.list.len() as u32).filter(|n| self.is_part(*n) && self.items.list[*n as usize].is_there()).filter_map(|n| {
            let p = self.placed(n);
            let d = disks.iter().find(|d| p.stamp != 0 && d.stamp == p.stamp)?;
            Some((n, *d, p.entry))
        })
    }

    /// Items that are parts of files that fit, whether these are items or not. For `Ancestor`, a folder above can fit too.
    fn parts_of_files<'a>(&'a self, r: Relation, plan: &'a Plan, disks: &'a [&'a Disk]) -> impl Iterator<Item = u32> {
        self.parts(disks)
            .filter(move |(_, d, e)| {
                let look = d.look(plan, &OnlyFiles, None);
                let above = std::iter::successors(Some(*e), |e| d.parent(*e).filter(|_| r == Relation::Ancestor));
                above.into_iter().any(|e| look.fits(plan, e))
            })
            .map(|x| x.0)
    }

    /// The items that ever had one of these keys.
    pub fn having(&self, k: &Key) -> Vec<u32> {
        let i: &Items = &self.items;
        let mut l: Vec<u32> = k.keys.iter().filter_map(|k| i.having.get(*k as usize)).flatten().copied().collect();
        // One that lost a key and got it again is in the list twice.
        l.sort_unstable();
        l.dedup();
        l
    }

    /// If only few items can fit at all: these.
    fn few(&self, w: &Want) -> Option<Vec<u32>> {
        let i: &Items = &self.items;
        match w {
            Want::Tag(_) => Some(self.having(&self.key("tag"))),
            Want::Key { key, or_none: false, .. } if key.file.is_none() && !is_known(&key.stem) => Some(self.having(key)),
            Want::Kind(l) if l.iter().all(|k| k.1.is_empty() && k.2.is_none()) => {
                let mut few: Vec<u32> = l.iter().filter_map(|k| i.kinds.find(&k.0)).flat_map(|k| i.being[k as usize].iter().copied()).collect();
                few.extend(self.having(&self.key("kind")));
                few.sort_unstable();
                few.dedup();
                Some(few)
            }
            Want::All(l) => l.iter().filter_map(|w| self.few(w)).min_by_key(Vec::len),
            _ => None,
        }
    }

    /// What people see as its name.
    pub fn title_of(&self, n: u32) -> String {
        match self.items.keys.find("title").and_then(|k| self.items.values(n, k).next()) {
            Some(v) => Value::read(&v.core().json(), None).say(),
            // `report.pdf, page 3`
            None if self.is_part(n) => format!("{}, {}", self.name_of(n), self.part_of(n).replace('=', " ")),
            None => self.name_of(n),
        }
    }

    pub fn name_of(&self, n: u32) -> String {
        self.path_of(n).map(|p| p.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default()
    }

    /// Where it is on this device, or was last seen anywhere.
    pub fn path_of(&self, n: u32) -> Option<String> {
        let Some(o) = self.items.list[n as usize].of.as_ref() else {
            // An app says where it is, and no disk that is indexed has it.
            return self.thing_of(n).map(|t| t.1.path.clone()).filter(|p| !p.is_empty());
        };
        o.path(self.device).map(str::to_string).or_else(|| o.file.1.as_ref().map(|f| f.0.clone())).or_else(|| o.web.first().cloned())
    }
}

/// The addresses in it are only compared, never followed.
struct Near(Vec<(*const Want, Bits)>);
unsafe impl Sync for Near {}
impl Near {
    fn get(&self) -> &[(*const Want, Bits)] {
        &self.0
    }
}

/// Who is in a hurry doesn't stand in line behind somebody who wants to change something and waits for the others.
pub(crate) fn read(l: &RwLock<State>) -> RwLockReadGuard<'_, State> {
    if hurries() { l.read_recursive() } else { l.read() }
}

/// What the file search asks Umodex.
#[derive(Clone)]
pub struct Say(pub Arc<RwLock<State>>);

impl Say {
    pub(crate) fn new(s: State) -> Say {
        Say(Arc::new(RwLock::new(s)))
    }

    pub fn state(&self) -> RwLockReadGuard<'_, State> {
        read(&self.0)
    }
}

/// `rating:""` fits all files about which nobody has said a rating, also those that aren't items.
fn or_none(q: &Query) -> Option<Query> {
    match q {
        Query::Key { key, tests } if tests.contains(&Test::Empty) => Some(Query::Key { key: key.clone(), tests: vec![Test::Has] }),
        _ => None,
    }
}

impl Others for Say {
    fn all(&self, disk: &Disk, q: &Query) -> Bits {
        let (s, now) = (self.state(), Now::here());
        let mut out = s.entries(disk, &s.all_items(&s.want(q, &now), &now, &[disk]));
        if let Some(has) = or_none(q) {
            let mut none = Bits::all(disk.len());
            none.without(&s.entries(disk, &s.all_items(&s.want(&has, &now), &now, &[disk])));
            out.or(&none);
        }
        out
    }

    fn one(&self, disk: &Disk, e: u32, q: &Query) -> bool {
        let (s, now) = (self.state(), Now::here());
        let mut l = s.at(disk, e).peekable();
        if l.peek().is_none() {
            return or_none(q).is_some();
        }
        let w = s.want(q, &now);
        l.any(|n| s.items.list[n as usize].is_there() && s.fits(n, &w, &now, &[], &[disk]))
    }

    fn near(&self, disk: &Disk, r: Relation, of: &Query) -> Option<Bits> {
        let (s, now) = (self.state(), Now::here());
        let on = [disk];
        let parts: Vec<(u32, &Disk, u32)> = s.parts(&on).collect();
        if s.back.is_empty() && parts.is_empty() {
            return None;
        }
        // Files that fit without being items can't have been connected with anything.
        let fit = s.all_items(&s.want(of, &now), &now, &on);
        let mut out = s.entries(disk, &s.beside(r, &fit));
        // But a part of a file that isn't an item can fit.
        if matches!(r, Relation::Child | Relation::Relative | Relation::Descendant) {
            for (_, _, e) in parts.into_iter().filter(|p| fit.get(p.0)) {
                std::iter::successors(Some(e), |e| disk.parent(*e).filter(|_| r == Relation::Descendant)).for_each(|e| out.set(e));
            }
        }
        Some(out)
    }
}
