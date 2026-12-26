//! Searching items: by their infos, tags and kinds, and by what they are connected with.
//!
//! The same search is asked in two places. Files are found by [`seekore`], which asks here only for what it can't know
//! ([`Others`]). Items that aren't files on this device are looked through here for the whole search.

use crate::bind::State;
use crate::items::{Item, Items};
use rayon::prelude::*;
use rustc_hash::FxHashSet;
use seekore::bits::Bits;
use seekore::disk::Disk;
use seekore::find::Others;
use std::sync::{Arc, RwLock};
use umodo_formats::fold::fold;
use umodo_formats::formula::{self, Formula};
use umodo_formats::infos::InfoPath;
use umodo_formats::query::words::{file_key, file_kind, is_disk, key_stem, kind_stem};
use umodo_formats::query::{Matcher, Query, Relation, Test, TextMatcher};
use umodo_formats::time::{Now, Time, utc_text};
use umodo_formats::value::Value;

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
    /// In the title and the name, or in the path.
    Text(TextMatcher, bool),
    /// An info; if files have it too, by which name.
    Key { stem: String, file: Option<&'static str>, tests: Vec<Matcher>, or_none: bool },
    Near(Relation, Box<Want>),
    Formula(Box<Formula>),
    Nothing,
}

impl Want {
    pub fn new(q: &Query, now: &Now) -> Want {
        match q {
            Query::Any => Want::Any,
            Query::All(l) => Want::All(l.iter().map(|q| Want::new(q, now)).collect()),
            Query::One(l) => Want::One(l.iter().map(|q| Want::new(q, now)).collect()),
            Query::Not(q) => Want::Not(Box::new(Want::new(q, now))),
            Query::Kind(l) => Want::Kind(l.iter().map(|k| (kind_stem(k), file_kind(k).map(|f| f.ext.to_vec()).unwrap_or_default(), is_disk(k))).collect()),
            Query::Tag(l) => Want::Tag(l.iter().map(|t| fold(t.trim_start_matches('#'))).collect()),
            Query::Text(p) => Want::Text(TextMatcher::new(p), p.is_path()),
            Query::Key { key, tests } => Want::Key {
                stem: key_stem(key),
                file: file_key(key).map(|f| f.name),
                or_none: tests.contains(&Test::Empty),
                tests: tests.iter().filter(|t| **t != Test::Empty).map(|t| Matcher::new(t, now)).collect(),
            },
            Query::Near { relation, of } => Want::Near(*relation, Box::new(Want::new(of, now))),
            Query::Formula(f) => formula::parse(f).map_or(Want::Nothing, |f| Want::Formula(Box::new(f))),
        }
    }
}

impl Want {
    /// Is it about something that was said, and not only about files?
    pub fn asks_items(&self) -> bool {
        match self {
            Want::All(l) | Want::One(l) => l.iter().any(Want::asks_items),
            Want::Not(_) | Want::Any | Want::Nothing | Want::Text(..) => false,
            Want::Kind(l) => l.iter().any(|k| k.1.is_empty() && k.2.is_none()),
            Want::Tag(_) | Want::Near(..) | Want::Formula(_) => true,
            Want::Key { file, .. } => file.is_none(),
        }
    }
}

/// All values of a key of an item, also those that every file has.
fn values(s: &State, n: u32, stem: &str, file: Option<&str>) -> Vec<Value> {
    let i = &s.items.list[n as usize];
    let own: Vec<Value> = s.items.keys.find(stem).and_then(|k| i.info(k)).into_iter().flat_map(|x| x.values()).map(|v| Value::read(&v.value.json(), None)).collect();
    if !own.is_empty() {
        return own;
    }
    let text = |s: String| vec![Value::Text(s)];
    let name = || s.name_of(n);
    match file.unwrap_or(stem) {
        "name" => text(name()),
        "stem" => text(name().rsplit_once('.').map_or(name(), |x| x.0.to_string())),
        "ext" => name().rsplit_once('.').filter(|x| !x.0.is_empty()).map(|x| Value::Text(x.1.to_string())).into_iter().collect(),
        "path" | "in" => s.path_of(n).map(Value::Text).into_iter().collect(),
        "size" => i.of.as_ref().and_then(|o| o.size.1).map(|b| Value::Number(b as f64)).into_iter().collect(),
        "modified" => i.of.as_ref().and_then(|o| o.changed.1.clone()).and_then(|t| Some(Value::Time(Time::read(&t)?, t))).into_iter().collect(),
        "length" => vec![Value::Number(name().chars().count() as f64)],
        "id" => text(crate::items::id_text(i.id)),
        "kind" | "is" => text(i.kind.1.clone()).into_iter().filter(|_| !i.kind.1.is_empty()).collect(),
        // When something was last said about it.
        "said" => {
            let t = utc_text(i.last.time);
            Time::read(&t).map(|x| Value::Time(x, t)).into_iter().collect()
        }
        // Who has said something about it.
        "by" => {
            let l: FxHashSet<u32> = i.infos.iter().flat_map(|x| x.1.values()).map(|v| v.by).collect();
            l.into_iter().map(|b| Value::Text(s.items.people.name(b).to_string())).collect()
        }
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
    /// Does this item fit? Conditions on connected items are answered by `near`, one set for each of them.
    fn fits(&self, n: u32, w: &Want, now: &Now, near: &[(*const Want, Bits)]) -> bool {
        let i = &self.items.list[n as usize];
        match w {
            Want::Any => true,
            Want::Nothing => false,
            Want::All(l) => l.iter().all(|w| self.fits(n, w, now, near)),
            Want::One(l) => l.iter().any(|w| self.fits(n, w, now, near)),
            Want::Not(w) => !self.fits(n, w, now, near),
            Want::Kind(l) => l.iter().any(|(stem, ext, disk)| {
                let own = !i.kind.1.is_empty() && kind_stem(&i.kind.1) == *stem;
                own || match disk {
                    Some("disk") => i.of.as_ref().is_some_and(|o| o.file.1.is_some()),
                    Some("file") => i.of.as_ref().and_then(|o| o.file.1.as_ref()).is_some_and(|f| !f.1),
                    Some("folder") => i.of.as_ref().and_then(|o| o.file.1.as_ref()).is_some_and(|f| f.1),
                    _ => !ext.is_empty() && self.name_of(n).rsplit_once('.').is_some_and(|x| ext.contains(&fold(x.1).as_str())),
                }
            }),
            Want::Tag(l) => self.items.keys.find("tag").and_then(|k| i.info(k)).is_some_and(|x| x.values().any(|v| match &v.value {
                crate::items::Val::Text(t) => l.iter().any(|w| is_tag(t, w)),
                v => l.iter().any(|w| is_tag(&Value::read(&v.json(), None).say(), w)),
            })),
            Want::Text(m, false) => m.matches(&self.title_of(n)) || self.path_of(n).is_some_and(|p| m.matches(p.rsplit('/').next().unwrap_or(&p))),
            Want::Text(m, true) => self.path_of(n).is_some_and(|p| m.matches(&p)),
            Want::Key { stem, file, tests, or_none } => {
                // Without its own words for it, this is the quick way: most values are asked by nobody else.
                let v = values(self, n, stem, *file);
                if v.is_empty() { *or_none } else { v.iter().any(|v| tests.iter().any(|t| t.matches(v))) }
            }
            Want::Near(..) => near.iter().find(|x| std::ptr::eq(x.0, w)).is_some_and(|x| x.1.get(n)),
            Want::Formula(f) => f.run(&|p: &InfoPath| self.along(n, p), now).is_true(),
        }
    }

    /// The values of an info of this item or of items that it is connected with.
    fn along(&self, n: u32, p: &InfoPath) -> Vec<Value> {
        let steps = p.stem();
        let mut at = vec![n];
        for (r, name) in &steps[..steps.len() - 1] {
            let mut next: Vec<u32> = vec![];
            for n in at {
                // `album` is a connected item of that kind, or an info that is an item.
                next.extend(self.tied(n, *r).into_iter().filter(|o| kind_stem(&self.items.list[*o as usize].kind.1) == kind_stem(name)));
                for v in values(self, n, name, None) {
                    if let Value::Item(id, _) = v {
                        next.extend(crate::items::read_id(&id).and_then(|id| self.items.by_id.get(&id)));
                    }
                }
            }
            next.sort_unstable();
            next.dedup();
            at = next;
        }
        let last = &steps[steps.len() - 1].1;
        at.into_iter().flat_map(|n| values(self, n, last, file_key(last).map(|f| f.name))).collect()
    }

    /// Items that this one is connected with in this way, as somebody said of either of the two.
    pub fn tied(&self, n: u32, r: Relation) -> Vec<u32> {
        let i = &self.items.list[n as usize];
        let fits = |x: Relation| r == Relation::Relative || x == r;
        let mut l: Vec<u32> = i.tied().filter(|t| fits(relation(self.items.keys.name(t.0)))).filter_map(|t| self.items.by_id.get(&t.1).copied()).collect();
        l.extend(self.back.get(&n).into_iter().flatten().copied().filter(|o| self.items.list[*o as usize].tied().any(|t| t.1 == i.id && fits(relation(self.items.keys.name(t.0)).back()))));
        l.iter_mut().for_each(|o| *o = self.items.real(*o));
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

    /// The items that fit, whether they are files or not.
    pub fn all_items(&self, w: &Want, now: &Now) -> Bits {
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
                let Want::Near(r, of) = w else { unreachable!() };
                (w as *const Want, self.beside(*r, &self.all_items(of, now)))
            })
            .collect();
        let near = Near(near);
        let mut out = Bits::none(self.items.list.len());
        let found: Vec<u32> = match self.few(w) {
            Some(l) => l.par_iter().with_min_len(64).copied().filter(|n| self.items.list[*n as usize].is_there() && self.fits(*n, w, now, near.get())).collect(),
            None => (0..self.items.list.len() as u32).into_par_iter().with_min_len(256).filter(|n| self.items.list[*n as usize].is_there() && self.fits(*n, w, now, near.get())).collect(),
        };
        found.into_iter().for_each(|n| out.set(n));
        out
    }

    /// If only few items can fit at all: these.
    fn few(&self, w: &Want) -> Option<Vec<u32>> {
        let i: &Items = &self.items;
        match w {
            Want::Tag(_) => Some(i.keys.find("tag").and_then(|k| i.having.get(k as usize)).cloned().unwrap_or_default()),
            Want::Key { stem, file: None, or_none: false, .. } if !matches!(stem.as_str(), "id" | "kind" | "is" | "said" | "by" | "missing") => Some(i.keys.find(stem).and_then(|k| i.having.get(k as usize)).cloned().unwrap_or_default()),
            Want::Kind(l) if l.iter().all(|k| k.1.is_empty() && k.2.is_none()) => Some(l.iter().filter_map(|k| i.kinds.find(&k.0)).flat_map(|k| i.being[k as usize].iter().copied()).collect()),
            Want::All(l) => l.iter().filter_map(|w| self.few(w)).min_by_key(Vec::len),
            _ => None,
        }
    }

    /// What people see as its name.
    pub fn title_of(&self, n: u32) -> String {
        let i: &Item = &self.items.list[n as usize];
        match self.items.keys.find("title").and_then(|k| i.info(k)).and_then(|x| x.values().next()) {
            Some(v) => Value::read(&v.value.json(), None).say(),
            None => self.name_of(n),
        }
    }

    pub fn name_of(&self, n: u32) -> String {
        self.path_of(n).map(|p| p.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default()
    }

    /// Where it is on this device, or was last seen anywhere.
    pub fn path_of(&self, n: u32) -> Option<String> {
        let o = self.items.list[n as usize].of.as_ref()?;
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

/// What the file search asks Umodex.
pub struct Say(pub Arc<RwLock<State>>);

impl Say {
    fn state(&self) -> std::sync::RwLockReadGuard<'_, State> {
        self.0.read().unwrap_or_else(|e| e.into_inner())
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
        let mut out = s.entries(disk, &s.all_items(&Want::new(q, &now), &now));
        if let Some(has) = or_none(q) {
            let mut none = Bits::all(disk.len());
            none.without(&s.entries(disk, &s.all_items(&Want::new(&has, &now), &now)));
            out.or(&none);
        }
        out
    }

    fn one(&self, disk: &Disk, e: u32, q: &Query) -> bool {
        let (s, now) = (self.state(), Now::here());
        let l = s.at(disk, e);
        if l.is_empty() {
            return or_none(q).is_some();
        }
        let w = Want::new(q, &now);
        l.iter().any(|n| s.items.list[*n as usize].is_there() && s.fits(*n, &w, &now, &[]))
    }

    fn near(&self, disk: &Disk, r: Relation, of: &Query) -> Option<Bits> {
        let (s, now) = (self.state(), Now::here());
        if s.back.is_empty() {
            return None;
        }
        // Files that fit without being items can't have been connected with anything.
        let fit = s.all_items(&Want::new(of, &now), &now);
        Some(s.entries(disk, &s.beside(r, &fit)))
    }
}
