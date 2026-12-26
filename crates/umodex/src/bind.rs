//! Which files on this device are items, and finding them again after they were moved.
//!
//! An item knows the path of its file on each device, and more ([`crate::anchor`]) for when nothing is there any more. A
//! file that is replaced by another one at the same path stays the same item: that is how most programs save.

use crate::items::{Items, Last, Stamp, below};
use rustc_hash::{FxHashMap, FxHashSet};
use seekore::disk::{Disk, attr};
use seekore::live::Changed;
use seekore::sys::{Number, short};
use umodo_formats::fold::fold;
use umodo_formats::time::read_utc;
use seekore::bits::Bits;

/// The entries of one disk that are items.
#[derive(Debug, Default)]
pub struct On {
    /// The state of the disk's index in which these numbers are right.
    pub stamp: u64,
    pub items: FxHashMap<u32, Vec<u32>>,
}

/// Where the file of an item is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Which disk; 0: none.
    pub stamp: u64,
    pub entry: u32,
    /// What it was like when it was last looked at: its number on the disk, size and time.
    pub number: u32,
    pub size: u64,
    pub time: u32,
    pub folder: bool,
}

/// An item whose file is gone from its place, and what could tell that a new file is it.
#[derive(Clone, Copy, Debug)]
struct Lost {
    item: u32,
    was: Place,
}

/// The items, and where they are on this device.
#[derive(Debug, Default)]
pub struct State {
    pub items: Items,
    /// This device, by its number in `items.devices`.
    pub device: u32,
    pub on: Vec<On>,
    /// For each item.
    pub place: Vec<Place>,
    /// Who has a tie to this one.
    pub back: FxHashMap<u32, Vec<u32>>,
    /// Items that have a path on this device, but nothing is there: by that path, compared as names are.
    lost: FxHashMap<String, Vec<Lost>>,
    pub companions: crate::companion::Companions,
    /// Another number whenever something is different: what was said, or where a file is.
    pub version: u64,
}

/// A file or folder that was found at another place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    Item(u32, String),
    /// From where to where a folder was moved, with items in it.
    Folder(String, String),
}

pub use seekore::seeker::disk_of;

impl State {
    pub fn new(device: &str) -> State {
        let mut s = State::default();
        s.device = s.items.devices.add(device);
        s
    }

    /// Where its file is. Something can be said about an item a moment before anybody has looked for that.
    pub fn placed(&self, n: u32) -> Place {
        self.place.get(n as usize).copied().unwrap_or_default()
    }

    fn look(d: &Disk, e: u32, number: u32) -> Place {
        let m = d.meta_but_id(e);
        Place { stamp: d.stamp, entry: e, number, size: m.size, time: m.time, folder: m.attr & attr::FOLDER != 0 }
    }

    fn on(&mut self, stamp: u64) -> &mut On {
        let i = self.on.iter().position(|o| o.stamp == stamp).unwrap_or_else(|| {
            self.on.push(On { stamp, ..Default::default() });
            self.on.len() - 1
        });
        &mut self.on[i]
    }

    fn put(&mut self, n: u32, p: Place) {
        self.take(n);
        self.version += 1;
        self.on(p.stamp).items.entry(p.entry).or_default().push(n);
        self.place[n as usize] = p;
    }

    fn take(&mut self, n: u32) -> Place {
        let p = std::mem::take(&mut self.place[n as usize]);
        self.version += u64::from(p.stamp != 0);
        if let Some(l) = self.on.iter_mut().find(|o| o.stamp == p.stamp) {
            if let Some(v) = l.items.get_mut(&p.entry) {
                v.retain(|x| *x != n);
                if v.is_empty() {
                    l.items.remove(&p.entry);
                }
            }
        }
        p
    }

    /// Looks where the files of all items are that aren't placed yet, after a disk came or its entries got other numbers.
    pub fn bind(&mut self, disks: &[&Disk]) {
        self.place.resize(self.items.list.len(), Place::default());
        let known: FxHashSet<u64> = disks.iter().map(|d| d.stamp).collect();
        if self.on.iter().any(|o| !known.contains(&o.stamp)) {
            self.version += 1;
            self.on.retain(|o| known.contains(&o.stamp));
            self.place.iter_mut().filter(|p| p.stamp != 0 && !known.contains(&p.stamp)).for_each(|p| p.stamp = 0);
        }
        for d in disks {
            self.on(d.stamp);
        }
        self.lost.clear();
        let open: Vec<u32> = (0..self.items.list.len() as u32).filter(|n| self.place[*n as usize].stamp == 0).collect();
        self.find(&open, disks);
    }

    /// Something new was said about these items: their files may be elsewhere now.
    pub fn told(&mut self, items: &[u32], disks: &[&Disk]) {
        self.version += u64::from(!items.is_empty());
        self.place.resize(self.items.list.len(), Place::default());
        for n in items {
            let to: Vec<u32> = self.items.list[*n as usize].tied().filter_map(|t| self.items.by_id.get(&t.1).copied()).collect();
            for o in to {
                let l = self.back.entry(o).or_default();
                if !l.contains(n) {
                    l.push(*n);
                }
            }
        }
        self.lost.retain(|_, l| {
            l.retain(|x| !items.contains(&x.item));
            !l.is_empty()
        });
        self.find(items, disks);
        self.adopt(items);
    }

    fn find(&mut self, items: &[u32], disks: &[&Disk]) {
        use rayon::prelude::*;
        let at: Vec<(u32, Option<String>, Option<(u64, u32)>)> = items
            .par_iter()
            .with_min_len(64)
            .map(|n| {
                let i = &self.items.list[*n as usize];
                let p = i.of.as_ref().filter(|_| i.is_there()).and_then(|o| o.path(self.device)).map(|p| p.trim_end_matches('/').to_string());
                let e = p.as_ref().and_then(|p| disk_of(disks, p).and_then(|d| Some((d.stamp, d.at_path(p)?))));
                (*n, p, e)
            })
            .collect();
        // Asking for the numbers of many files at once is quicker.
        for d in disks {
            let here: Vec<(u32, u32)> = at.iter().filter_map(|x| x.2.filter(|e| e.0 == d.stamp).map(|e| (x.0, e.1))).collect();
            let ids = d.ids_of(&here.iter().map(|x| x.1).collect::<Vec<_>>());
            for ((n, e), id) in here.into_iter().zip(ids) {
                self.put(n, State::look(d, e, id));
            }
        }
        for (n, p, _) in at.into_iter().filter(|x| x.2.is_none()) {
            let was = self.take(n);
            if let Some(p) = p {
                self.lost.entry(fold(&p)).or_default().push(Lost { item: n, was });
            }
        }
    }

    /// Something has changed on this disk. Returns what was moved, so that it can be written down.
    pub fn changed(&mut self, d: &Disk, c: &Changed) -> Vec<Moved> {
        let mut out = vec![];
        if !self.on.iter().any(|o| o.stamp == d.stamp) {
            return out;
        }
        let mut gone: Vec<u32> = vec![];
        for e in &c.went {
            // A name can go and come back within one report.
            if !d.is_there(*e) {
                gone.extend(self.on(d.stamp).items.get(e).into_iter().flatten().copied());
            }
        }
        let mut just: Vec<Lost> = gone.iter().map(|n| Lost { item: *n, was: self.take(*n) }).collect();
        // Another file in the same place: programs save like that.
        just.retain(|l| match self.path_here(l.item).and_then(|p| d.at_path(&p)) {
            Some(e) => {
                let id = d.id(e);
                self.put(l.item, State::look(d, e, id));
                false
            }
            None => true,
        });
        // The same file in another place.
        just.retain(|l| match moved_to(d, &l.was) {
            Some(e) => {
                self.put(l.item, Place { entry: e, ..l.was });
                out.push(Moved::Item(l.item, plain(d, e)));
                false
            }
            None => true,
        });
        for l in just {
            if let Some(p) = self.path_here(l.item) {
                self.lost.entry(fold(&p)).or_default().push(l);
            }
        }
        for e in c.came.iter().filter(|e| d.is_there(**e)) {
            self.came(d, *e, &mut out);
        }
        for e in &c.other {
            for n in self.on(d.stamp).items.get(e).cloned().unwrap_or_default() {
                let was = self.place[n as usize];
                self.place[n as usize] = State::look(d, *e, was.number);
                self.version += 1;
            }
        }
        out
    }

    fn path_here(&self, n: u32) -> Option<String> {
        self.items.list[n as usize].of.as_ref()?.path(self.device).map(|p| p.trim_end_matches('/').to_string())
    }

    fn came(&mut self, d: &Disk, e: u32, out: &mut Vec<Moved>) {
        let i = self.on.iter().position(|o| o.stamp == d.stamp).unwrap();
        if self.on[i].items.is_empty() && self.lost.is_empty() {
            return;
        }
        let path = plain(d, e);
        self.back_again(d, e, &path, out);
        if !d.is_folder(e) {
            return;
        }
        // A folder that was moved comes with all that is in it, and only itself is reported.
        let mut open = vec![(e, path)];
        let mut from: Option<(String, String)> = None;
        while let Some((f, path)) = open.pop() {
            for k in d.kids(f) {
                let p = format!("{path}/{}", d.name(k));
                if let Some(n) = self.on[i].items.get(&k).and_then(|l| l.first().copied()) {
                    if let Some(was) = self.path_here(n).filter(|w| *w != p) {
                        let to = plain(d, e);
                        if let Some(rest) = below(&p, &to).and_then(|r| was.strip_suffix(r)) {
                            if from.is_none() {
                                from = Some((rest.to_string(), to));
                            }
                        }
                    }
                } else {
                    self.back_again(d, k, &p, out);
                }
                if d.is_folder(k) {
                    open.push((k, p));
                }
            }
        }
        out.extend(from.map(|(a, b)| Moved::Folder(a, b)));
    }

    /// Is this a file that was missing?
    fn back_again(&mut self, d: &Disk, e: u32, path: &str, out: &mut Vec<Moved>) {
        if self.lost.is_empty() {
            return;
        }
        if let Some(l) = self.lost.remove(&fold(path)) {
            // `a.txt` isn't `A.txt` everywhere.
            let (here, other): (Vec<Lost>, Vec<Lost>) = l.into_iter().partition(|l| !d.minds_capitals() || self.path_here(l.item).is_none_or(|p| p == path));
            if !other.is_empty() {
                self.lost.insert(fold(path), other);
            }
            if !here.is_empty() {
                let id = d.id(e);
                here.into_iter().for_each(|l| self.put(l.item, State::look(d, e, id)));
                return;
            }
        }
        // Moved, and only now reported at its new place.
        let m = d.meta_but_id(e);
        let folder = m.attr & attr::FOLDER != 0;
        let like = |l: &Lost| l.was.number != 0 && l.was.stamp == d.stamp && l.was.folder == folder && l.was.time == m.time && (folder || l.was.size == m.size);
        if !self.lost.values().flatten().any(like) {
            return;
        }
        let id = d.id(e);
        let mut found = vec![];
        self.lost.retain(|_, v| {
            v.retain(|l| {
                let yes = like(l) && l.was.number == id;
                if yes {
                    found.push(l.item);
                }
                !yes
            });
            !v.is_empty()
        });
        for n in found {
            self.put(n, State::look(d, e, id));
            out.push(Moved::Item(n, path.to_string()));
        }
    }

    /// Its file was on this device, and isn't where it was.
    pub fn is_missing(&self, n: u32) -> bool {
        self.placed(n).stamp == 0 && self.items.list[n as usize].of.as_ref().is_some_and(|o| o.path(self.device).is_some())
    }

    /// Items that nothing on this device was found for, and that have something by which it could be found: those that
    /// only have a path on another device too.
    pub fn searched(&self) -> Vec<u32> {
        (0..self.items.list.len() as u32)
            .filter(|n| {
                let i = &self.items.list[*n as usize];
                self.placed(*n).stamp == 0 && i.is_there() && i.of.as_ref().is_some_and(|o| o.file.1.is_some() && (!o.ids.is_empty() || o.size.1.is_some()))
            })
            .collect()
    }

    /// Files that could be these items, the surest first: by their number on the disk, and by name and size. Nothing is
    /// read here; [`Guess::sure`] says whether that is needed.
    pub fn guesses(&self, items: &[u32], disks: &[&Disk]) -> Vec<Guess> {
        let mut out = vec![];
        let mut names: FxHashMap<String, Vec<u32>> = Default::default();
        for n in items {
            let o = self.items.list[*n as usize].of.as_ref().unwrap();
            for id in o.ids.iter().filter_map(|i| i.1.parse::<Number>().ok()) {
                let Some(d) = disks.iter().find(|d| d.about.number.eq_ignore_ascii_case(&id.disk)) else { continue };
                for e in short(&id).map(|s| d.by_id(s)).unwrap_or_default() {
                    out.push(self.guess(*n, d, e, true));
                }
            }
            let last = |p: &str| fold(p.trim_end_matches('/').rsplit('/').next().unwrap_or(""));
            for name in o.paths.iter().map(|p| last(&p.1.1)).chain(o.file.1.iter().map(|f| last(&f.0))).chain(o.names.iter().map(|n| fold(n))) {
                let l = names.entry(name).or_default();
                if !l.contains(n) {
                    l.push(*n);
                }
            }
        }
        if !names.is_empty() {
            for d in disks {
                d.with_names(&|n| names.contains_key(n), &mut |name, e| {
                    for n in &names[name] {
                        out.push(self.guess(*n, d, e, false));
                    }
                });
            }
        }
        out.retain(|g| g.how > 0);
        out.sort_by(|a, b| (a.item, std::cmp::Reverse(a.how)).cmp(&(b.item, std::cmp::Reverse(b.how))));
        out
    }

    fn guess(&self, n: u32, d: &Disk, e: u32, numbered: bool) -> Guess {
        let o = self.items.list[n as usize].of.as_ref().unwrap();
        let m = d.meta_but_id(e);
        let folder = m.attr & attr::FOLDER != 0;
        let size = o.size.1 == Some(m.size);
        let time = o.changed.1.as_deref().and_then(read_utc).is_some_and(|t| t.div_euclid(1_000_000) == m.time as i64);
        // What was a folder is no file.
        let kind = o.file.1.as_ref().is_some_and(|f| f.1 == folder);
        let how = match (kind, numbered, folder) {
            (false, ..) => 0,
            (_, true, true) => 3,
            (_, true, _) if size && time => 4,
            (_, true, _) if size => 3,
            (_, false, false) if size && time => 3,
            (_, false, false) if size => 2,
            // Changed since, but with its old number.
            (_, true, false) => 1,
            _ => 0,
        };
        Guess { item: n, stamp: d.stamp, entry: e, path: plain(d, e), how }
    }

    /// The entries of a disk that these items are.
    pub fn entries(&self, d: &Disk, items: &Bits) -> Bits {
        let mut out = Bits::none(d.len());
        for n in items.iter() {
            if let Some(p) = self.place.get(n as usize).filter(|p| p.stamp == d.stamp && (p.entry as usize) < d.len()) {
                out.set(p.entry);
            }
        }
        out
    }

    /// Items of an entry.
    pub fn at(&self, d: &Disk, e: u32) -> &[u32] {
        self.on.iter().find(|o| o.stamp == d.stamp).and_then(|o| o.items.get(&e)).map_or(&[], Vec::as_slice)
    }
}

/// A file that could be an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guess {
    pub item: u32,
    pub stamp: u64,
    pub entry: u32,
    pub path: String,
    /// 4: sure. 3: only if the content is the same, but it can be taken for sure where that can't be read. 2: only if the
    /// content is the same. 1: the same number, but it was changed.
    pub how: u8,
}

/// Where a file is that was at another place a moment ago.
fn moved_to(d: &Disk, was: &Place) -> Option<u32> {
    if was.number == 0 {
        return None;
    }
    d.by_id(was.number).into_iter().find(|e| {
        let m = d.meta_but_id(*e);
        (m.attr & attr::FOLDER != 0) == was.folder && m.time == was.time && (was.folder || m.size == was.size)
    })
}

fn plain(d: &Disk, e: u32) -> String {
    let mut p = d.path(e);
    if p.ends_with('/') && p.len() > 1 {
        p.pop();
    }
    p
}

/// A path said by this device, for tests.
#[doc(hidden)]
pub fn last(p: &str) -> Last<String> {
    Last(Stamp::default(), p.into())
}
