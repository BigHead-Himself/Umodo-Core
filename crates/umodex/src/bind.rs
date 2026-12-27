//! Which files on this device are items, and finding them again after they were moved.
//!
//! An item knows the path of its file on each device, and more ([`crate::anchor`]) for when nothing is there any more. A
//! file that is replaced by another one at the same path stays the same item: that is how most programs save. But if that
//! other one is an item too, it stays itself, and the one that was there before is missing.

use crate::items::{Id, Items, Told, below, id_text};
use crate::log::Clock;
use rustc_hash::{FxHashMap, FxHashSet};
use seekore::bits::Bits;
use seekore::disk::{Disk, attr};
use seekore::live::Changed;
use seekore::sys::{Number, short};
use umodo_formats::fold::fold;
use umodo_formats::time::{Micros, read_utc, utc_text};
use umodo_formats::types::common::Target;
use umodo_formats::types::info::Act;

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
    /// The same as that of the logs.
    pub clock: Clock,
    pub on: Vec<On>,
    /// For each item.
    pub place: Vec<Place>,
    /// Who has a tie to this one.
    pub back: FxHashMap<u32, Vec<u32>>,
    /// Items that have a path on this device, but nothing is there: by that path, compared as names are.
    lost: FxHashMap<String, Vec<Lost>>,
    /// When the files of those were changed that were seen on a disk. There can be more here: it only saves going through
    /// all of them for every file that is new.
    lost_times: FxHashSet<u32>,
    pub companions: crate::companion::Companions,
    /// Another number whenever something is different: what was said, or where a file is.
    pub version: u64,
    /// Items whose files were changed since it was noted by what they are found again, or were never read for that.
    pub stale: FxHashSet<u32>,
    /// Those that were read and gave nothing to note, by the size and time that the file had: the content is what it was, or
    /// it can't be read.
    read: FxHashMap<u32, (u64, u32)>,
}

/// A file or folder that was found at another place.
enum Moved {
    Item(u32, String),
    /// From where to where a folder was moved, with items in it.
    Folder(String, String),
}

/// What the disks have told about items.
#[derive(Debug, Default)]
pub struct Noted {
    /// What was moved. The items know it already, but it has to be written down.
    pub acts: Vec<Act>,
    /// Items in folders that were moved.
    pub items: Vec<Id>,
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
        self.is_as_noted(n);
    }

    /// Notes that its file isn't any more what the logs say, or that they don't say enough.
    fn is_as_noted(&mut self, n: u32) {
        let p = self.place[n as usize];
        let Some(o) = self.items.list[n as usize].of.as_ref().filter(|_| !self.is_made(n)) else { return };
        let noted = o.quick.1.is_some() && o.size.1 == Some(p.size) && seconds(o.changed.1) == Some(p.time as i64);
        if !p.folder && !noted && self.read.get(&n) != Some(&(p.size, p.time)) {
            self.stale.insert(n);
        }
    }

    /// Its file was read again. Returns what has to be noted: nothing if the content is what it was. Then only the time may
    /// be another one, or other disks and devices have it less exactly.
    pub fn was_read(&mut self, n: u32, mut now: Target) -> Option<Target> {
        self.stale.remove(&n);
        let o = self.items.list[n as usize].of.as_ref()?;
        now.ids.retain(|id| !o.ids.iter().any(|x| x.1 == *id));
        if now.quick.is_none() || now.quick == o.quick.1 && now.ids.is_empty() {
            let time = seconds(now.changed.as_deref().and_then(read_utc)).unwrap_or(0);
            self.read.insert(n, (now.size.unwrap_or(0), time as u32));
            return None;
        }
        // What the logs say already.
        now.file = now.file.filter(|p| o.path(self.device) != Some(p));
        now.created = now.created.filter(|c| read_utc(c) != o.created.1);
        Some(now)
    }

    /// Which part of a file it is, like `page=3`. Empty for the file itself.
    pub fn part_of(&self, n: u32) -> &str {
        self.items.list[n as usize].of.as_ref().and_then(|o| o.part.1.as_deref()).unwrap_or("")
    }

    pub fn is_part(&self, n: u32) -> bool {
        !self.part_of(n).is_empty()
    }

    /// Puts it where its file is, unless that file is another item by now: one that came to this place later. `was`: where
    /// it was before.
    fn settle(&mut self, d: &Disk, n: u32, p: Place, was: Place) -> bool {
        let rival = |s: &State, n: u32| !s.is_made(n) && !s.is_part(n);
        let l = if rival(self, n) { self.on(p.stamp).items.get(&p.entry).cloned().unwrap_or_default() } else { vec![] };
        if let Some(o) = l.into_iter().find(|o| *o != n && rival(self, *o)) {
            let path = plain(d, p.entry);
            // One that came just now isn't said to be here yet.
            let since = |n: u32| {
                let at = self.items.list[n as usize].of.as_ref().and_then(|o| o.at(self.device));
                (at.is_none_or(|a| a.path.1.trim_end_matches('/') != path), at.map(|a| a.since))
            };
            if since(n) <= since(o) {
                self.take(n);
                self.lose(Lost { item: n, was });
                return false;
            }
            let was = self.take(o);
            self.lose(Lost { item: o, was });
        }
        self.put(n, p);
        true
    }

    fn lose(&mut self, l: Lost) {
        if let Some(p) = self.path_here(l.item) {
            if l.was.number != 0 {
                self.lost_times.insert(l.was.time);
            }
            self.lost.entry(fold(&p)).or_default().push(l);
        }
    }

    fn take(&mut self, n: u32) -> Place {
        let p = std::mem::take(&mut self.place[n as usize]);
        self.version += u64::from(p.stamp != 0);
        if let Some(l) = self.on.iter_mut().find(|o| o.stamp == p.stamp)
            && let Some(v) = l.items.get_mut(&p.entry)
        {
            v.retain(|x| *x != n);
            if v.is_empty() {
                l.items.remove(&p.entry);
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
        self.lost_times.clear();
        let open: Vec<u32> = (0..self.items.list.len() as u32).filter(|n| self.place[*n as usize].stamp == 0).collect();
        self.find(&open, disks);
    }

    /// Something new was said about these items: their files may be elsewhere now.
    pub fn told(&mut self, items: &[u32], disks: &[&Disk]) {
        self.version += u64::from(!items.is_empty());
        self.place.resize(self.items.list.len(), Place::default());
        for n in items {
            let mut to: Vec<(u32, u32)> = self.items.list[*n as usize].tied().filter_map(|t| self.items.by_id.get(&t.1).map(|o| (*o, *n))).collect();
            // What has a tie to this one has it to the one that it is the same as.
            to.extend(self.back.get(n).into_iter().flatten().map(|x| (*n, *x)));
            for (o, n) in to {
                for o in [o, self.items.real(o)] {
                    let l = self.back.entry(o).or_default();
                    if !l.contains(&n) {
                        l.push(n);
                    }
                }
            }
        }
        if !self.lost.is_empty() {
            let told: FxHashSet<u32> = items.iter().copied().collect();
            self.lost.retain(|_, l| {
                l.retain(|x| !told.contains(&x.item));
                !l.is_empty()
            });
        }
        self.find(items, disks);
        self.adopt(items);
    }

    fn find(&mut self, items: &[u32], disks: &[&Disk]) {
        use rayon::prelude::*;
        #[allow(clippy::type_complexity)]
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
                self.settle(d, n, State::look(d, e, id), self.place[n as usize]);
            }
        }
        for (n, p, _) in at.into_iter().filter(|x| x.2.is_none()) {
            let was = self.take(n);
            if p.is_some() {
                self.lose(Lost { item: n, was });
            }
        }
    }

    /// Something was moved: the items know it from now on. Whoever waited until it is written down would take the next move for
    /// one from the place before.
    fn moved(&mut self, d: &Disk, m: Moved, out: &mut Noted) {
        let by = Some("umodex".to_string());
        let mut act = match m {
            Moved::Folder(from, to) => Act { by, moved: Some(umodo_formats::types::info::Moved { from, to }), ..Default::default() },
            Moved::Item(n, path) => {
                let name = |p: &str| p.rsplit('/').next().unwrap_or("").to_string();
                let old = self.path_here(n).map_or(String::new(), |p| name(&p));
                let mut of = Target::default();
                if !old.is_empty() && name(&path) != old {
                    of.names.push(old);
                }
                *(if self.placed(n).folder { &mut of.folder } else { &mut of.file }) = Some(path);
                Act { by, item: Some(id_text(self.items.list[n as usize].id)), of: Some(of), ..Default::default() }
            }
        };
        act.time = utc_text(self.clock.next());
        let (device, mut told) = (self.items.devices.name(self.device).to_string(), Told::default());
        self.items.act(&act, &device, &mut told).expect("it has a time and an item");
        self.version += 1;
        if act.moved.is_some() {
            // What was missing is there now, or it is missing at another place.
            if !self.lost.is_empty() {
                let told: FxHashSet<u32> = told.items.iter().copied().collect();
                let mut there = vec![];
                self.lost.retain(|_, l| {
                    there.extend(l.extract_if(.., |x| told.contains(&x.item)));
                    !l.is_empty()
                });
                for l in there {
                    match self.path_here(l.item).and_then(|p| d.at_path(&p)) {
                        Some(e) => _ = self.settle(d, l.item, State::look(d, e, d.id(e)), l.was),
                        None => self.lose(l),
                    }
                }
            }
            out.items.extend(told.items.iter().map(|n| self.items.list[*n as usize].id));
        }
        out.acts.push(act);
    }

    /// Something has changed on this disk.
    pub fn changed(&mut self, d: &Disk, c: &Changed) -> Noted {
        let mut out = Noted::default();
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
        let just: Vec<Lost> = gone.iter().map(|n| Lost { item: *n, was: self.take(*n) }).collect();
        let mut just: Vec<(Lost, Option<u32>)> = just.into_iter().map(|l| (l, self.path_here(l.item).and_then(|p| d.at_path(&p)))).collect();
        // The same file in another place, if nothing is where it was.
        just.retain(|(l, there)| match moved_to(d, &l.was).filter(|_| there.is_none()) {
            Some(e) => {
                if self.settle(d, l.item, Place { entry: e, ..l.was }, l.was) {
                    self.moved(d, Moved::Item(l.item, plain(d, e)), &mut out);
                }
                false
            }
            None => true,
        });
        // Another file in the same place: programs save like that.
        for (l, there) in just {
            match there {
                Some(e) => {
                    let id = d.id(e);
                    self.settle(d, l.item, State::look(d, e, id), l.was);
                }
                None => self.lose(l),
            }
        }
        for e in c.came.iter().filter(|e| d.is_there(**e)) {
            self.came(d, *e, &mut out);
        }
        let other: Vec<(u32, Vec<u32>)> = c.other.iter().filter_map(|e| Some((*e, self.on(d.stamp).items.get(e)?.clone()))).collect();
        let ids = d.ids_of(&other.iter().map(|x| x.0).collect::<Vec<_>>());
        for ((e, l), id) in other.into_iter().zip(ids) {
            for n in l {
                self.place[n as usize] = State::look(d, e, id);
                self.version += 1;
                self.is_as_noted(n);
            }
        }
        out
    }

    fn path_here(&self, n: u32) -> Option<String> {
        self.items.list[n as usize].of.as_ref()?.path(self.device).map(|p| p.trim_end_matches('/').to_string())
    }

    fn came(&mut self, d: &Disk, e: u32, out: &mut Noted) {
        let i = self.on.iter().position(|o| o.stamp == d.stamp).unwrap();
        if self.on[i].items.is_empty() && self.lost.is_empty() {
            return;
        }
        let path = plain(d, e);
        self.back_again(d, e, &path, out);
        if !d.is_folder(e) {
            return;
        }
        // A folder that was moved comes with all that is in it, and only itself is reported. Any item in it knows from where.
        let mut from = None;
        each_in(d, e, &path, &mut |k, p| {
            let was = self.on[i].items.get(&k).and_then(|l| self.path_here(*l.first()?)).filter(|w| w != p);
            // Not a whole disk.
            from = was.and_then(|w| Some(w.strip_suffix(below(p, &path)?)?.to_string())).filter(|f| f.rfind('/').is_some_and(|i| i + 1 < f.len()));
            from.is_none()
        });
        if let Some(from) = from {
            self.moved(d, Moved::Folder(from, path.clone()), out);
        }
        each_in(d, e, &path, &mut |k, p| {
            let here = self.on[i].items.get(&k).cloned().unwrap_or_default();
            if here.is_empty() {
                self.back_again(d, k, p, out);
            }
            for n in here {
                if self.path_here(n).is_some_and(|w| w != p) {
                    self.moved(d, Moved::Item(n, p.into()), out);
                }
            }
            true
        });
    }

    /// Is this a file that was missing?
    fn back_again(&mut self, d: &Disk, e: u32, path: &str, out: &mut Noted) {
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
                let mut one = false;
                here.into_iter().for_each(|l| one |= self.settle(d, l.item, State::look(d, e, id), l.was));
                if one {
                    return;
                }
            }
        }
        // Moved, and only now reported at its new place.
        let m = d.meta_but_id(e);
        let folder = m.attr & attr::FOLDER != 0;
        let like = |l: &Lost| l.was.number != 0 && l.was.stamp == d.stamp && l.was.folder == folder && l.was.time == m.time && (folder || l.was.size == m.size);
        if !self.lost_times.contains(&m.time) || !self.lost.values().flatten().any(like) {
            return;
        }
        let id = d.id(e);
        let mut found = vec![];
        self.lost.retain(|_, v| {
            v.retain(|l| {
                let yes = like(l) && l.was.number == id;
                if yes {
                    found.push(*l);
                }
                !yes
            });
            !v.is_empty()
        });
        for l in found {
            if self.settle(d, l.item, State::look(d, e, id), l.was) {
                self.moved(d, Moved::Item(l.item, path.to_string()), out);
            }
        }
    }

    /// The item, or the part of it, that was at this path, where the index knows nothing now: it is missing, or its disk isn't
    /// there.
    pub fn missing_at(&self, path: &str, part: &str, disk: Option<&Disk>) -> Option<u32> {
        let path = path.trim_end_matches('/');
        let exact = disk.map_or(cfg!(any(target_os = "linux", target_os = "android")), |d| d.minds_capitals());
        let is_it = |n: &u32| self.items.list[*n as usize].is_there() && self.part_of(*n) == part && (!exact || self.path_here(*n).is_some_and(|p| p == path));
        self.lost.get(&fold(path))?.iter().map(|l| l.item).filter(is_it).min_by_key(|n| self.items.list[*n as usize].id)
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
            for name in o.paths.iter().map(|p| last(&p.path.1)).chain(o.file.1.iter().map(|f| last(&f.0))).chain(o.names.iter().map(|n| fold(n))) {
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
        out.sort_by(|a, b| (a.item, b.how, b.tail, &a.path).cmp(&(b.item, a.how, a.tail, &b.path)));
        out.dedup_by(|a, b| a.item == b.item && a.path == b.path);
        out
    }

    fn guess(&self, n: u32, d: &Disk, e: u32, numbered: bool) -> Guess {
        let o = self.items.list[n as usize].of.as_ref().unwrap();
        let m = d.meta_but_id(e);
        let folder = m.attr & attr::FOLDER != 0;
        let (size, time) = (o.size.1 == Some(m.size), seconds(o.changed.1) == Some(m.time as i64));
        let made = seconds(o.created.1).filter(|_| m.made != 0).map(|t| t == m.made as i64);
        // What was a folder is no file.
        let kind = o.file.1.as_ref().is_some_and(|f| f.1 == folder);
        let how = match (kind, numbered) {
            (false, _) => 0,
            // Disks give the numbers of what is gone to something else, but that was made later.
            (_, true) if made == Some(true) || size && time && !folder => 4,
            (_, true) if made.is_none() && (size || folder) => 3,
            _ if folder => 0,
            _ if size && time => 3,
            _ if size => 2,
            (_, true) => 1,
            _ => 0,
        };
        let path = plain(d, e);
        let tail = |p: &str| p.trim_end_matches('/').rsplit('/').zip(path.rsplit('/')).take_while(|(a, b)| a == b).count() as u32;
        let tail = o.paths.iter().map(|p| tail(&p.path.1)).chain(o.file.1.iter().map(|f| tail(&f.0))).max().unwrap_or(0);
        Guess { item: n, stamp: d.stamp, entry: e, path, how, tail }
    }

    /// The entries of a disk that these items are.
    pub fn entries(&self, d: &Disk, items: &Bits) -> Bits {
        let mut out = Bits::none(d.len());
        for n in items.iter().filter(|n| !self.is_part(*n)) {
            if let Some(p) = self.place.get(n as usize).filter(|p| p.stamp == d.stamp && (p.entry as usize) < d.len()) {
                out.set(p.entry);
            }
        }
        out
    }

    /// What this entry is as an item, by the logs and by companions.
    pub fn at(&self, d: &Disk, e: u32) -> impl Iterator<Item = u32> {
        self.all_at(d, e).filter(|n| !self.is_part(*n))
    }

    /// All items of the file that this one is of: the file itself and parts of it. That works for missing files too.
    pub fn of_its_file(&self, n: u32) -> Vec<u32> {
        let p = self.placed(n);
        if p.stamp != 0 {
            return self.on.iter().find(|o| o.stamp == p.stamp).and_then(|o| o.items.get(&p.entry)).cloned().unwrap_or_default();
        }
        let Some(path) = self.path_here(n) else { return vec![] };
        self.lost.get(&fold(path.trim_end_matches('/'))).into_iter().flatten().map(|l| l.item).collect()
    }

    /// Items that are parts of this entry.
    pub fn parts_at(&self, d: &Disk, e: u32) -> impl Iterator<Item = u32> {
        self.all_at(d, e).filter(|n| self.is_part(*n))
    }

    pub fn all_at(&self, d: &Disk, e: u32) -> impl Iterator<Item = u32> {
        self.on.iter().find(|o| o.stamp == d.stamp).and_then(|o| o.items.get(&e)).into_iter().flatten().copied()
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
    /// How much of the end of its path is as it was: 2 for the same name in a folder of the same name.
    pub tail: u32,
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

/// Everything in a folder that is at this path, as long as `f` wants more.
fn each_in(d: &Disk, folder: u32, path: &str, f: &mut dyn FnMut(u32, &str) -> bool) {
    let mut open = vec![(folder, path.to_string())];
    while let Some((e, path)) = open.pop() {
        for k in d.kids(e) {
            let p = format!("{path}/{}", d.name(k));
            if !f(k, &p) {
                return;
            }
            if d.is_folder(k) {
                open.push((k, p));
            }
        }
    }
}

fn seconds(t: Option<Micros>) -> Option<i64> {
    t.map(|t| t.div_euclid(1_000_000))
}

fn plain(d: &Disk, e: u32) -> String {
    let mut p = d.path(e);
    if p.ends_with('/') && p.len() > 1 {
        p.pop();
    }
    p
}
