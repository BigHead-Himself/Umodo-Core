//! What a search has found: files, and items that aren't files on this device.

use crate::bind::State;
use crate::find::{Say, Want};
use crate::items::{Id, infos_json};
use seekore::disk::Disk;
use seekore::found::{self, Found, Hit, search};
use seekore::plan::Plan;
use seekore::seeker::{self, Seeker};
use serde_json::{Map, Value as Json};
use std::ops::Range;
use std::sync::{Arc, Mutex, RwLock};
use umodo_formats::query::{Search, parse, words::key_stem};
use umodo_formats::time::Now;
use umodo_formats::value::Value;

/// In which order.
#[derive(Clone, Debug, PartialEq)]
pub enum Sort {
    /// By something that every file has.
    File(found::Sort),
    /// By an info: those that have it first.
    Info { key: String, down: bool },
}

impl Default for Sort {
    fn default() -> Self {
        Sort::File(Default::default())
    }
}

impl Sort {
    /// As it is written in a saved search: "rating desc", "name", "modified desc".
    pub fn read(text: &str) -> Sort {
        let (key, down) = match text.trim().rsplit_once(' ') {
            Some((k, "desc")) => (k.trim(), true),
            Some((k, "asc")) => (k.trim(), false),
            _ => (text.trim(), false),
        };
        use found::By;
        use seekore::plan::Key;
        let by = match Key::read(key) {
            Some(Key::Name | Key::Stem) => By::Name,
            Some(Key::Path) => By::Path,
            Some(Key::Ext) => By::Ext,
            Some(Key::Size) => By::Size,
            Some(Key::Modified) => By::Modified,
            Some(Key::Created) => By::Created,
            _ => return Sort::Info { key: key.into(), down },
        };
        Sort::File(found::Sort { by, down, folders_first: false })
    }

    fn files(&self) -> found::Sort {
        match self {
            Sort::File(s) => *s,
            Sort::Info { .. } => Default::default(),
        }
    }
}

/// One line of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// If it is an item.
    pub id: Option<Id>,
    /// What kind of item: "song".
    pub kind: String,
    pub title: String,
    pub infos: Map<String, Json>,
    /// If it is a file or folder on this device.
    pub file: Option<seeker::Row>,
    /// Where it was, or is on another device, if it isn't here.
    pub path: Option<String>,
    /// Its file was on this device, and is gone.
    pub missing: bool,
}

pub struct Results {
    /// Items that aren't files here, in their order. They come first.
    pub own: Vec<u32>,
    /// Files that have the info by which it is sorted, in their order.
    first: Vec<Hit>,
    /// All other files.
    pub files: Found,
}

/// The order of two values, the smallest first.
fn order(a: &Value, b: &Value) -> std::cmp::Ordering {
    let zone = jiff::tz::TimeZone::system();
    let time = |v: &Value| v.span(&zone).map(|s| s.from);
    match (a.number(), b.number()) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => match (time(a), time(b)) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => umodo_formats::query::natural(&a.say(), &b.say()),
        },
    }
}

impl State {
    fn value_of(&self, n: u32, stem: &str) -> Option<Value> {
        let k = self.items.keys.find(stem)?;
        let v = self.items.list[n as usize].info(k)?.values().next()?;
        Some(Value::read(&v.value.json(), None))
    }

    /// Items that aren't files on this device and fit.
    fn own(&self, s: &Search, now: &Now, sort: &Sort) -> Vec<u32> {
        let w = Want::new(&s.query, now);
        let store = w.asks_items();
        let mut l: Vec<u32> = self
            .all_items(&w, now)
            .iter()
            .filter(|n| self.place.get(*n as usize).is_none_or(|p| p.stamp == 0))
            // Files that aren't here only come up when it is about what is said, not in every search for a name.
            .filter(|n| store || self.items.list[*n as usize].of.as_ref().is_none_or(|o| o.file.1.is_none()))
            .collect();
        match sort {
            Sort::Info { key, down } => {
                let stem = key_stem(key);
                let mut v: Vec<(Option<Value>, String, u32)> = l.into_iter().map(|n| (self.value_of(n, &stem), self.title_of(n), n)).collect();
                v.sort_by(|a, b| {
                    let v = match (&a.0, &b.0) {
                        (Some(x), Some(y)) => if *down { order(y, x) } else { order(x, y) },
                        (x, y) => y.is_some().cmp(&x.is_some()),
                    };
                    v.then_with(|| umodo_formats::query::natural(&a.1, &b.1)).then(a.2.cmp(&b.2))
                });
                l = v.into_iter().map(|x| x.2).collect();
            }
            Sort::File(f) => {
                l.sort_by_cached_key(|n| umodo_formats::fold::fold(&self.title_of(*n)));
                if f.down {
                    l.reverse();
                }
            }
        }
        l
    }

    /// Those of these files first that have the info, in its order.
    fn first(&self, on: &[seekore::bits::Bits], disks: &[&Disk], sort: &Sort) -> Vec<Hit> {
        let Sort::Info { key, down } = sort else { return vec![] };
        let stem = key_stem(key);
        let Some(having) = self.items.keys.find(&stem).and_then(|k| self.items.having.get(k as usize)) else { return vec![] };
        let mut l: Vec<(Value, String, Hit)> = vec![];
        for n in having {
            let p = self.place[*n as usize];
            let Some(disk) = disks.iter().position(|d| d.stamp == p.stamp) else { continue };
            if !on[disk].get(p.entry) || !self.items.list[*n as usize].is_there() {
                continue;
            }
            if let Some(v) = self.value_of(*n, &stem) {
                l.push((v, disks[disk].name(p.entry).into_owned(), Hit { disk, entry: p.entry }));
            }
        }
        l.sort_by(|a, b| {
            let v = if *down { order(&b.0, &a.0) } else { order(&a.0, &b.0) };
            v.then_with(|| umodo_formats::query::natural(&a.1, &b.1)).then((a.2.disk, a.2.entry).cmp(&(b.2.disk, b.2.entry)))
        });
        let mut seen = rustc_hash::FxHashSet::default();
        l.into_iter().map(|x| x.2).filter(|h| seen.insert(*h)).collect()
    }

    fn row(&self, n: u32) -> Row {
        let i = &self.items.list[n as usize];
        Row { id: Some(i.id), kind: i.kind.1.clone(), title: self.title_of(n), infos: infos_json(&self.items, i), file: None, path: self.path_of(n), missing: self.is_missing(n) }
    }

    /// An item, as a file if it is one here.
    pub fn item_row(&self, disks: &[&Disk], n: u32) -> Row {
        let p = self.place.get(n as usize).copied().unwrap_or_default();
        match disks.iter().position(|d| d.stamp == p.stamp) {
            Some(disk) => self.file_row(disks, Hit { disk, entry: p.entry }),
            None => self.row(n),
        }
    }

    /// A file, with what is known about it.
    pub fn file_row(&self, disks: &[&Disk], h: Hit) -> Row {
        let d = disks[h.disk];
        let f = seeker::Row::of(d, h);
        let mut row = match self.at(d, h.entry).iter().copied().find(|n| self.items.list[*n as usize].is_there()) {
            Some(n) => self.row(n),
            None => Row { id: None, kind: String::new(), title: f.name.clone(), infos: Map::new(), file: None, path: None, missing: false },
        };
        (row.path, row.missing, row.file) = (None, false, Some(f));
        row
    }
}

impl Results {
    pub fn new(state: &Arc<RwLock<State>>, text: &str, sort: &Sort, disks: &[&Disk]) -> Results {
        let now = Now::here();
        let s = parse(text);
        let mut files = search(disks, &Plan::new(&s, &now), sort.files(), &Say(state.clone()), None);
        let st = state.read().unwrap_or_else(|e| e.into_inner());
        let mut own = st.own(&s, &now, sort);
        if let Some(c) = s.count {
            own.truncate(c);
        }
        let first = st.first(&files.on, disks, sort);
        if !first.is_empty() {
            for h in &first {
                files.on[h.disk].clear(h.entry);
            }
            files.changed(s.count.map(|c| c.saturating_sub(first.len())));
        }
        Results { own, first, files }
    }

    pub fn total(&self) -> usize {
        self.own.len() + self.first.len() + self.files.total
    }

    /// These rows of the list. None if a disk was tidied since: search again.
    pub fn rows(&self, state: &State, disks: &[&Disk], rows: Range<usize>) -> Option<Vec<Row>> {
        let rows = rows.start.min(self.total())..rows.end.min(self.total());
        let mut out = Vec::with_capacity(rows.len());
        let (a, b) = (self.own.len(), self.own.len() + self.first.len());
        out.extend(rows.clone().filter(|i| *i < a).map(|i| state.row(self.own[i])));
        out.extend(rows.clone().filter(|i| (a..b).contains(i)).map(|i| state.file_row(disks, self.first[i - a])));
        if rows.end > b {
            let hits = self.files.rows(disks, rows.start.max(b) - b..rows.end - b)?;
            out.extend(hits.into_iter().map(|h| state.file_row(disks, h)));
        }
        Some(out)
    }
}

type Tell = Box<dyn Fn(&Live) + Send + Sync>;

/// A search that stays open, over files and other items.
pub struct Live {
    pub files: Arc<seeker::Live>,
    state: Arc<RwLock<State>>,
    text: String,
    sort: Sort,
    own: Mutex<Vec<u32>>,
    tell: Arc<Mutex<Option<Tell>>>,
}

impl Live {
    pub(crate) fn start(seeker: &Seeker, state: Arc<RwLock<State>>, text: &str, sort: &Sort, tell: Tell) -> Arc<Live> {
        let tell = Arc::new(Mutex::new(Some(tell)));
        let t = text.to_string();
        let me: Arc<Mutex<std::sync::Weak<Live>>> = Default::default();
        let up = me.clone();
        let files = seeker.live(move |now| Plan::read(&t, now), sort.files(), Arc::new(Say(state.clone())), move |_| {
            let l = up.lock().unwrap_or_else(|e| e.into_inner()).upgrade();
            if let Some(l) = l {
                l.say();
            }
        });
        let l = Arc::new(Live { files, state, text: text.into(), sort: sort.clone(), own: Default::default(), tell });
        *me.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&l);
        l.items_changed();
        l
    }

    fn say(&self) {
        if let Some(t) = &*self.tell.lock().unwrap_or_else(|e| e.into_inner()) {
            t(self);
        }
    }

    /// Something was said about items.
    pub(crate) fn items_changed(&self) {
        let now = Now::here();
        let own = self.state.read().unwrap_or_else(|e| e.into_inner()).own(&parse(&self.text), &now, &self.sort);
        let mut o = self.own.lock().unwrap_or_else(|e| e.into_inner());
        if *o != own {
            *o = own;
            drop(o);
            self.say();
        }
    }

    pub fn total(&self) -> usize {
        self.own.lock().unwrap_or_else(|e| e.into_inner()).len() + self.files.total()
    }

    pub fn rows(&self, rows: Range<usize>) -> Vec<Row> {
        let own = self.own.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut out: Vec<Row> = {
            let s = self.state.read().unwrap_or_else(|e| e.into_inner());
            rows.clone().filter_map(|i| own.get(i)).map(|n| s.row(*n)).collect()
        };
        let a = own.len();
        if rows.end > a {
            let files = self.files.rows(rows.start.max(a) - a..rows.end - a);
            out.extend(files.into_iter().map(|f| Row { id: None, kind: String::new(), title: f.name.clone(), infos: Map::new(), path: None, missing: false, file: Some(f) }));
        }
        out
    }
}
