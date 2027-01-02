//! Which files on this device are items, and finding them again after they were moved.
//!
//! An item knows the path of its file on each device, and more ([`crate::anchor`]) for when nothing is there any more. A
//! file that is replaced by another one at the same path stays the same item: that is how most programs save. But if that
//! other one is an item too, it stays itself, and the one that was there before is missing.

use crate::items::{Id, Items, Of, Stamp, Told, below, id_text};
use crate::log::Clock;
use rustc_hash::{FxHashMap, FxHashSet};
use seekore::bits::Bits;
use seekore::disk::{Disk, Meta, attr};
use seekore::live::Changed;
use seekore::sys::{Look, Number, look, number_of, short};
use std::time::{Duration, Instant};
use umodo_formats::fold::fold;
use umodo_formats::time::{Micros, now, read_utc, utc_text};
use umodo_formats::types::common::Target;
use umodo_formats::types::info::Act;

/// The entries of one disk that are items.
#[derive(Debug, Default)]
pub struct On {
    /// The state of the disk's index in which these numbers are right.
    pub stamp: u64,
    /// How often something had come or gone there when it was last heard of.
    seen: u64,
    pub items: FxHashMap<u32, Vec<u32>>,
    /// Something was said about these while the index was ahead: where they are is known when that was heard of too.
    later: Vec<u32>,
}

impl On {
    /// Something has come or gone on this disk that hasn't been heard of here.
    fn is_behind(&self, d: &Disk) -> bool {
        self.stamp == d.stamp && self.seen != d.changes
    }
}

/// Where the file of an item is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Which disk; 0: none.
    pub stamp: u64,
    pub entry: u32,
    /// What it was like when it was last looked at: its number on the disk, its size, and when it was changed and made.
    pub number: u32,
    pub size: u64,
    pub time: u32,
    pub made: u32,
    /// When that was.
    pub seen: u32,
    /// Which of the files that have had this number, one after the other. 0: as the item says ([`crate::anchor`]), if it knows
    /// the number.
    pub count: u16,
    pub folder: bool,
}

/// The count isn't known.
const NO_COUNT: u16 = u16::MAX;

/// Many disks can tell files apart that have had the same number: NTFS counts them. The index only has the number.
fn count(n: &Number, number: u32) -> Option<u16> {
    let turn = n.turn().filter(|_| short(n) == Some(number))?;
    Some(((turn ^ turn >> 16) as u16).clamp(1, NO_COUNT - 1))
}

/// The number that the file of an item had on this disk, and when that was said.
fn number_on(o: &Of, d: &Disk) -> Option<(Stamp, Number)> {
    let one = |i: &(Stamp, String)| Some((i.0, i.1.parse::<Number>().ok().filter(|n| n.disk.eq_ignore_ascii_case(&d.about.number))?));
    o.ids.iter().find_map(one)
}

/// What is known of the counts that the file of an item can have.
#[derive(Clone, Debug, Default)]
struct Counts {
    known: Vec<u16>,
    /// There is no other one.
    sure: bool,
}

impl Counts {
    /// Is it the same file, if it has this one now? None: nobody can say.
    fn has(&self, now: Option<u16>) -> Option<bool> {
        let has = self.known.contains(&now?);
        (has || self.sure).then_some(has)
    }
}

impl Place {
    /// Asks the disk for the count. It costs as much as opening the file.
    fn counted(self, d: &Disk) -> Place {
        let count = number_of(&d.path(self.entry)).and_then(|n| count(&n, self.number));
        Place { count: count.unwrap_or(NO_COUNT), ..self }
    }

    /// The same for a file that is at another place now, where nobody has to ask again.
    fn as_was(self, was: &Place, d: &Disk) -> Place {
        if self.number == was.number { Place { count: was.count, ..self } } else { self.counted(d) }
    }

    /// Is that the same file, if it has the same number? Disks give the numbers of what is gone to something else, at once
    /// even; but that is made later than the time when this one was still there.
    fn is_still(&self, m: &Meta) -> bool {
        let sure = self.made != 0 && m.made == self.made && self.seen > self.made;
        (m.attr & attr::FOLDER != 0) == self.folder && (sure || m.time == self.time && (self.folder || m.size == self.size))
    }
}

/// An item whose file is gone from its place, and what could tell that a new file is it.
#[derive(Clone, Copy, Debug)]
struct Lost {
    item: u32,
    was: Place,
    /// If somebody saw that it went.
    since: Option<Instant>,
}

impl Lost {
    fn now(item: u32, was: Place) -> Lost {
        Lost { item, was, since: (was.stamp != 0).then(Instant::now) }
    }
}

/// What the index has at the place where an item should be.
struct At {
    item: u32,
    path: Option<String>,
    /// The disk, by its place in the list, and the entry.
    disk: Option<usize>,
    entry: Option<u32>,
    /// The number of that file on the disk.
    number: u32,
}

#[derive(Clone, Debug)]
struct Renamed {
    item: u32,
    from: String,
    at: Instant,
}

/// What comes to a place that was left so shortly ago is what was there: many programs give the old file another name when they
/// save (`scene.blend1`, `notes.txt~`), and put the new one in its place then.
pub(crate) const A_MOMENT: Duration = Duration::from_secs(2);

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
    /// When the files of those were changed and made that were seen on a disk. There can be more here: it only saves going through
    /// all of them for every file that is new.
    lost_times: FxHashSet<u32>,
    pub companions: crate::companion::Companions,
    pub brought: crate::brought::Brought,
    /// Another number whenever something is different: what was said, or where a file is.
    pub version: u64,
    /// Items whose files were changed since it was noted by what they are found again, or were never read for that.
    pub stale: FxHashSet<u32>,
    /// Items whose files were given another name just now, by the path that they had before.
    renamed: FxHashMap<String, Vec<Renamed>>,
    /// The searches that say which files are looked into, and those of them that have to be: new ones, and changed ones.
    pub(crate) looks: Vec<seekore::plan::Plan>,
    pub(crate) to_look: Vec<String>,
    /// Items whose files were moved, with what stands in these.
    pub(crate) along: Vec<u32>,
    /// The lists of files aren't in memory: the items at their paths, which are compared as names are.
    at_rest: Option<FxHashMap<String, Vec<u32>>>,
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
    /// Items that are where they were before they were moved, which needn't be written down either then.
    pub back: Vec<Act>,
    /// Items in folders that were moved.
    pub items: Vec<Id>,
}

pub use seekore::seeker::disk_of;

/// The numbers that the disks have for these entries, each with the place of its disk in the list. (Looking for one of them
/// takes as long as looking for all.)
pub(crate) fn numbers_of(disks: &[&Disk], at: &[Option<(usize, u32)>]) -> Vec<u32> {
    let mut out = vec![0; at.len()];
    for (k, d) in disks.iter().enumerate() {
        let here: Vec<(usize, u32)> = at.iter().enumerate().filter_map(|(i, x)| x.filter(|x| x.0 == k).map(|x| (i, x.1))).collect();
        let numbers = d.ids_of(&here.iter().map(|x| x.1).collect::<Vec<_>>());
        here.into_iter().zip(numbers).for_each(|((i, _), n)| out[i] = n);
    }
    out
}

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
        Place {
            stamp: d.stamp,
            entry: e,
            number,
            size: m.size,
            time: m.time,
            made: m.made,
            seen: (now() / 1_000_000) as u32,
            count: 0,
            folder: m.attr & attr::FOLDER != 0,
        }
    }

    fn on(&mut self, stamp: u64) -> &mut On {
        let i = self.on.iter().position(|o| o.stamp == stamp).unwrap_or_else(|| {
            self.on.push(On { stamp, ..Default::default() });
            self.on.len() - 1
        });
        &mut self.on[i]
    }

    pub(crate) fn place_at(&mut self, d: &Disk, e: u32, number: u32, n: u32) {
        self.place.resize(self.items.list.len(), Place::default());
        self.put(d, n, State::look(d, e, number));
    }

    fn put(&mut self, d: &Disk, n: u32, p: Place) {
        self.take(n);
        self.version += 1;
        self.on(p.stamp).items.entry(p.entry).or_default().push(n);
        self.place[n as usize] = p;
        self.is_as_noted(d, n);
    }

    /// Notes that its file isn't any more what the logs say, or that they don't say enough.
    fn is_as_noted(&mut self, d: &Disk, n: u32) {
        let p = self.place[n as usize];
        let Some(o) = self.items.list[n as usize].of.as_ref().filter(|_| !p.folder && !self.is_made(n)) else { return };
        let noted = o.quick.1.is_some() && o.size.1 == Some(p.size) && seconds(o.changed.1) == Some(p.time as i64);
        // Size and time can be what they were, and it is another file all the same.
        let is = |i: Number| short(&i) == Some(p.number) && ([0, NO_COUNT].contains(&p.count) || count(&i, p.number).is_none_or(|c| c == p.count));
        let other = p.number != 0 && number_on(o, d).is_some_and(|i| !is(i.1));
        if other || !noted && self.read.get(&n) != Some(&(p.size, p.time)) {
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
                self.lose(Lost::now(n, was));
                return false;
            }
            let was = self.take(o);
            self.lose(Lost::now(o, was));
        }
        self.put(d, n, p);
        if rival(self, n) && self.on(p.stamp).items.get(&p.entry).is_some_and(|l| l.len() > 1) {
            self.adopt(&[n]);
        }
        true
    }

    fn lose(&mut self, l: Lost) {
        self.drop_facts(l.item);
        // Nobody has written down that there is such an item.
        if self.is_made(l.item) {
            return;
        }
        if let Some(p) = self.path_here(l.item) {
            if l.was.number != 0 {
                self.lost_times.extend([l.was.time, l.was.made]);
            }
            self.lost.entry(fold(&p)).or_default().push(l);
        }
    }

    pub(crate) fn take(&mut self, n: u32) -> Place {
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
            // What was known before is heard of as before.
            if !self.on.iter().any(|o| o.stamp == d.stamp) {
                self.on(d.stamp).seen = d.changes;
            }
        }
        let lost = std::mem::take(&mut self.lost).into_values().flatten().map(|l| (l.item, l)).collect();
        self.lost_times.clear();
        let open: Vec<u32> = (0..self.items.list.len() as u32).filter(|n| self.place[*n as usize].stamp == 0).collect();
        self.find(&open, disks, &lost, true);
    }

    /// Looks for the files of all items anew: nobody has followed them for a while.
    pub(crate) fn bind_anew(&mut self, disks: &[&Disk]) {
        self.version += 1;
        self.on.clear();
        self.place.iter_mut().for_each(|p| p.stamp = 0);
        self.bind(disks);
    }

    /// The lists of files leave memory now, or are there again.
    pub(crate) fn rests(&mut self, rests: bool) {
        self.at_rest = None;
        if rests {
            let all: Vec<u32> = (0..self.items.list.len() as u32).collect();
            self.at_rest = Some(Default::default());
            self.note_paths(&all);
        }
    }

    /// Where these items are, for the time without lists.
    fn note_paths(&mut self, items: &[u32]) {
        let Some(mut at) = self.at_rest.take() else { return };
        for n in items {
            if let Some(p) = self.path_here(*n) {
                let l = at.entry(fold(&p)).or_default();
                if !l.contains(n) {
                    l.push(*n);
                }
            }
        }
        self.at_rest = Some(at);
    }

    /// The item that the file at this path is, as long as there are no lists of files.
    pub(crate) fn resting_at(&self, path: &str) -> Option<u32> {
        let path = path.trim_end_matches('/');
        let here = |n: &&u32| self.items.list[**n as usize].is_there() && !self.is_part(**n) && self.path_here(**n).is_some_and(|p| fold(&p) == fold(path));
        self.at_rest.as_ref()?.get(&fold(path))?.iter().filter(here).min_by_key(|n| self.items.list[**n as usize].id).copied()
    }

    /// Takes these out of the list of those that are missing.
    fn no_longer_lost(&mut self, which: impl Fn(&Lost) -> bool) -> Vec<Lost> {
        let mut out = vec![];
        self.lost.retain(|_, l| {
            out.extend(l.extract_if(.., |x| which(x)));
            !l.is_empty()
        });
        out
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
        if self.at_rest.is_some() {
            // Their files are looked for when there are lists again.
            return self.note_paths(items);
        }
        self.find_again(items, disks);
        self.adopt(items);
    }

    fn find_again(&mut self, items: &[u32], disks: &[&Disk]) {
        let those: FxHashSet<u32> = if self.lost.is_empty() { Default::default() } else { items.iter().copied().collect() };
        let lost = self.no_longer_lost(|l| those.contains(&l.item)).into_iter().map(|l| (l.item, l)).collect();
        self.find(items, disks, &lost, false);
    }

    /// Looks for these items at their places. `lost`: those of them that were missing until now, and what is known of their
    /// files. `anew`: the index is another one, and nobody has followed their files until now.
    fn find(&mut self, items: &[u32], disks: &[&Disk], lost: &FxHashMap<u32, Lost>, anew: bool) {
        use rayon::prelude::*;
        // One that was moved just now isn't where its path says, and perhaps another one is there.
        let mut items = std::borrow::Cow::Borrowed(items);
        for d in disks {
            let Some(o) = self.on.iter().position(|o| o.is_behind(d)) else { continue };
            let (later, now) = items.iter().copied().partition(|n| {
                self.placed(*n).stamp == d.stamp
                    && self.items.list[*n as usize].is_there()
                    && self.path_here(*n).is_some_and(|p| disk_of(disks, &p).is_some_and(|x| x.stamp == d.stamp))
            });
            self.on[o].later.extend::<Vec<u32>>(later);
            items = std::borrow::Cow::Owned(now);
        }
        let mut at: Vec<At> = items
            .par_iter()
            .with_min_len(64)
            .map(|n| {
                let i = &self.items.list[*n as usize];
                let path = i.of.as_ref().filter(|_| i.is_there()).and_then(|o| o.path(self.device)).map(|p| p.trim_end_matches('/').to_string());
                let disk = path.as_ref().and_then(|p| disk_of(disks, p)).and_then(|d| disks.iter().position(|x| x.stamp == d.stamp));
                let entry = disk.and_then(|d| disks[d].at_path(path.as_ref()?));
                At { item: *n, path, disk, entry, number: 0 }
            })
            .collect();
        let numbers = numbers_of(disks, &at.iter().map(|x| Some((x.disk?, x.entry?))).collect::<Vec<_>>());
        at.iter_mut().zip(numbers).for_each(|(x, n)| x.number = n);
        let away = if anew { self.elsewhere(&at, disks, lost) } else { Default::default() };
        for x in &at {
            let (n, before) = (x.item, lost.get(&x.item).copied());
            let known = |s: &State, was: Place| {
                let was = x.disk.filter(|_| anew).map_or(was, |d| s.known(n, disks[d], was));
                before.map_or_else(|| Lost { was, ..Lost::now(n, Place::default()) }, |l| Lost { was, ..l })
            };
            if let (Some(d), Some(e)) = (x.disk.map(|d| disks[d]), x.entry) {
                let was = before.map_or(self.place[n as usize], |l| l.was);
                if away.contains(&n) || before.is_some() && lost.len() < 100 && self.is_of_another(d, e, x.number, Some(n)) {
                    let l = known(self, was);
                    self.take(n);
                    self.lose(l);
                } else {
                    self.settle(d, n, Place { count: if was.number == x.number { was.count } else { 0 }, ..State::look(d, e, x.number) }, was);
                }
                continue;
            }
            let was = self.take(n);
            if x.path.is_some() {
                self.lose(match before {
                    _ if anew => known(self, before.map_or(was, |l| l.was)),
                    Some(l) => l,
                    None => Lost::now(n, was),
                });
            } else if self.drop_facts(n).is_some() {
                // The file is still there, but it is no item any more, or another one.
                self.to_look.extend(self.path_here(n));
            }
        }
    }

    /// What is known of the file of an item whose place is on this disk: `was`, or what the logs say if nobody has seen it yet.
    fn known(&self, n: u32, d: &Disk, was: Place) -> Place {
        if was.number != 0 {
            return Place { stamp: d.stamp, ..was };
        }
        let of = self.items.list[n as usize].of.as_ref();
        let Some((o, (at, id))) = of.and_then(|o| Some((o, number_on(o, d)?))) else { return was };
        let Some(number) = short(&id) else { return was };
        let time = |t: Option<Micros>| seconds(t).and_then(|t| t.try_into().ok()).unwrap_or(0);
        Place {
            stamp: d.stamp,
            number,
            size: o.size.1.unwrap_or(0),
            time: time(o.changed.1),
            made: time(o.created.1),
            seen: time(Some(at.time)),
            folder: o.file.1.as_ref().is_some_and(|f| f.1),
            ..was
        }
    }

    /// Items whose files are elsewhere although something is at their places: the file of another item, that was moved there
    /// while nobody looked. Two can have changed places like that.
    ///
    /// But a program can have saved in the meantime. Then nobody knows the file that is at the place of its item, and the number
    /// that is known is that of the old one, wherever that is by now. So one is looked at after the other: whose file is here,
    /// and what is at the place of that one? If at the end there is a file that nobody knows, all of them are where they were.
    fn elsewhere(&self, at: &[At], disks: &[&Disk], lost: &FxHashMap<u32, Lost>) -> FxHashSet<u32> {
        use rayon::prelude::*;
        let was = |n: u32| lost.get(&n).map_or(self.place[n as usize], |l| l.was);
        let own: Vec<Place> = at.par_iter().with_min_len(64).map(|x| x.disk.map_or(Place::default(), |d| self.known(x.item, disks[d], was(x.item)))).collect();
        let mut by: Vec<(u64, u32, usize)> = own.iter().enumerate().filter(|x| x.1.number != 0).map(|(i, p)| (p.stamp, p.number, i)).collect();
        by.sort_unstable();
        let whose = |(x, own_one): (&At, &Place)| -> Option<usize> {
            let (d, e) = (disks[x.disk?], x.entry?);
            // A file can have several names.
            if [0, own_one.number].contains(&x.number) || d.attr(e) & attr::NAMES != 0 {
                return None;
            }
            let l = by[by.partition_point(|b| (b.0, b.1) < (d.stamp, x.number))..].iter().take_while(|b| (b.0, b.1) == (d.stamp, x.number));
            let (m, path) = (d.meta_but_id(e), plain(d, e));
            let is = |i: &usize| {
                let o = &at[*i];
                !self.is_made(o.item) && o.path != x.path && self.is_it(&Lost { was: own[*i], ..Lost::now(o.item, Place::default()) }, &m, &path)
            };
            l.map(|b| b.2).find(is)
        };
        let next: Vec<Option<usize>> = at.par_iter().zip(&own).with_min_len(64).map(whose).collect();
        // Is it away? All that lead to one another have the same fate, also if they go round in a circle.
        let mut away: Vec<Option<bool>> = at.iter().map(|x| x.entry.is_none().then_some(true)).collect();
        for i in 0..at.len() {
            let (mut way, mut last) = (vec![], i);
            let is = loop {
                if let Some(is) = away[last] {
                    break is;
                }
                // Whoever comes here again has gone round.
                away[last] = Some(true);
                way.push(last);
                match next[last] {
                    Some(o) => last = o,
                    None => break false,
                }
            };
            way.into_iter().for_each(|i| away[i] = Some(is));
        }
        at.iter().zip(away).filter(|(x, away)| x.entry.is_some() && *away == Some(true)).map(|x| x.0.item).collect()
    }

    /// Where the file of this item is, which was at another place a moment ago.
    fn moved_to(&self, d: &Disk, l: &Lost) -> Option<u32> {
        let is = |e: &u32| self.is_it(l, &d.meta_but_id(*e), &d.path(*e));
        d.by_id(l.was.number).into_iter().filter(|_| l.was.number != 0).find(is)
    }

    /// Is this the file of that item, if it has the same number? NTFS gives a new file the time of an old one that had its
    /// name, and the number of any that is gone, but the disk can tell.
    fn is_it(&self, l: &Lost, m: &Meta, path: &str) -> bool {
        if (m.attr & attr::FOLDER != 0) != l.was.folder {
            return false;
        }
        let counts = self.counts(l.item, &l.was);
        // The disk may be ahead of the index, and there is something else at this path by now.
        let now = if counts.known.is_empty() { None } else { number_of(path).and_then(|n| count(&n, l.was.number)) };
        counts.has(now).unwrap_or_else(|| l.was.is_still(m))
    }

    fn counts(&self, n: u32, was: &Place) -> Counts {
        match was.count {
            NO_COUNT => Counts::default(),
            0 => {
                // What was noted last can be about a file that was there before this one.
                let ids = self.items.list[n as usize].of.as_ref().map_or(&[][..], |o| &o.ids);
                Counts { known: ids.iter().filter_map(|i| count(&i.1.parse().ok()?, was.number)).collect(), sure: !self.stale.contains(&n) }
            }
            c => Counts { known: vec![c], sure: true },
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
                let from = self.path_here(n).unwrap_or_default();
                let old = name(&from);
                if !from.is_empty() && !self.placed(n).folder {
                    self.renamed.retain(|_, l| l.iter().any(|r| r.at.elapsed() < A_MOMENT));
                    self.renamed.entry(fold(&from)).or_default().push(Renamed { item: n, from, at: Instant::now() });
                }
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
        if let Some(m) = &act.moved {
            for mut r in std::mem::take(&mut self.renamed).into_values().flatten() {
                if let Some(rest) = below(&r.from, &m.from) {
                    r.from = format!("{}{rest}", m.to);
                }
                self.renamed.entry(fold(&r.from)).or_default().push(r);
            }
            // What was missing is there now, or it is missing at another place. If there is another file, `back_again` will say
            // whose it is, once all others are where they belong.
            if !self.lost.is_empty() {
                let told: FxHashSet<u32> = told.items.iter().copied().collect();
                for l in self.no_longer_lost(|l| told.contains(&l.item)) {
                    let its = |p: &str, e: &u32| l.was.number == 0 || d.is_number(*e, l.was.number) && self.is_it(&l, &d.meta_but_id(*e), p);
                    match self.path_here(l.item).and_then(|p| d.at_path(&p).filter(|e| its(&p, e))) {
                        Some(e) => _ = self.settle(d, l.item, State::look(d, e, d.id(e)).counted(d), l.was),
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
        self.on(d.stamp).seen = d.changes;
        let mut gone: Vec<u32> = vec![];
        for e in &c.went {
            // A name can go and come back within one report.
            if !d.is_there(*e) {
                gone.extend(self.on(d.stamp).items.get(e).into_iter().flatten().copied());
            }
        }
        // If the file of another item is at its place now, it isn't there any more itself. Perhaps nobody has told yet that they
        // were moved, or nobody ever does.
        let mut turned: Vec<(u32, u32, u32)> = vec![];
        for e in c.other.iter().chain(&c.written).filter(|e| d.is_there(**e)) {
            if let Some(id) = d.own_id(*e) {
                turned.extend(self.all_at(d, *e).filter(|n| ![0, id].contains(&self.placed(*n).number)).map(|n| (n, *e, id)));
            }
        }
        turned.sort_unstable();
        turned.dedup();
        let were: FxHashSet<u32> = gone.iter().chain(turned.iter().map(|x| &x.0)).map(|n| self.placed(*n).number).collect();
        turned.retain(|(n, e, id)| were.contains(id) || !self.is_made(*n) && self.is_of_another(d, *e, *id, Some(*n)));
        gone.extend(turned.iter().map(|x| x.0));
        let just: Vec<Lost> = gone.iter().map(|n| Lost::now(*n, self.take(*n))).collect();
        let came: FxHashSet<u32> = c.came.iter().copied().filter(|e| d.is_there(*e) && d.is_folder(*e)).collect();
        for l in just.iter().filter(|_| !came.is_empty()) {
            if self.is_made(l.item) {
                continue;
            }
            // Its folder was moved too, and perhaps there is nobody else in it who could tell.
            if let Some((from, to)) = self.path_here(l.item).and_then(|p| folder_moved(d, l.was.entry, &p, &came)) {
                self.moved(d, Moved::Folder(from, to), &mut out);
            }
        }
        // Where it was last, by what the system has said itself: it can be gone from there too.
        let next: FxHashMap<u32, u32> = c.moved.iter().copied().collect();
        let end = |l: &Lost| std::iter::successors(next.get(&l.was.entry).copied(), |e| next.get(e).copied()).last();
        // But another file can be there by now.
        let same = |l: &Lost, e: &u32| l.was.number == 0 || d.own_id(*e).is_none_or(|id| id == l.was.number);
        let mut to: Vec<Option<u32>> = just.iter().map(|l| end(l).filter(|e| d.is_there(*e) && same(l, e)).or_else(|| self.moved_to(d, l))).collect();
        let sure: FxHashSet<u32> = to.iter().flatten().copied().collect();
        for (l, to) in just.iter().zip(&mut to).filter(|x| x.1.is_none()) {
            let nobodys = |e: &u32| d.is_there(*e) && !sure.contains(e) && !self.is_of_another(d, *e, d.id(*e), Some(l.item));
            *to = end(l).filter(nobodys);
        }
        // What is at its place now. But if that is the file of another item, it was moved over this one.
        let theirs = || just.iter().zip(&to).filter_map(|(l, e)| Some(((*e)?, l))).filter(|l| !self.is_made(l.1.item));
        let others: FxHashMap<u32, u32> = theirs().map(|(_, l)| (l.was.number, l.item)).collect();
        let taken: FxHashMap<u32, u32> = theirs().map(|(e, l)| (e, l.item)).collect();
        let its = |s: &State, l: &Lost, e: &u32| {
            let id = d.id(*e);
            let free = |o: Option<&u32>| o.is_none_or(|n| *n == l.item);
            free(taken.get(e)) && free(others.get(&id)) && !s.is_of_another(d, *e, id, Some(l.item))
        };
        let there = |l: &Lost| d.at_path(&self.path_here(l.item)?).filter(|e| its(self, l, e));
        let there: Vec<Option<u32>> = just.iter().map(there).collect();
        // Files that are what they were when somebody looked into them.
        let mut known: FxHashSet<u32> = Default::default();
        let mut left = vec![];
        for ((l, to), there) in just.into_iter().zip(to).zip(there) {
            // The same file in another place, if nothing is where it was.
            if let Some(e) = to.filter(|_| there.is_none()) {
                if self.is_made(l.item) {
                    self.take_along(d, l.item, e, &mut known);
                } else if self.settle(d, l.item, State::look(d, e, d.id(e)).as_was(&l.was, d), l.was) {
                    self.moved(d, Moved::Item(l.item, plain(d, e)), &mut out);
                    self.take_along(d, l.item, e, &mut known);
                }
            } else {
                left.push((l, there));
            }
        }
        // Another file in the same place: programs save like that.
        let mut last: Option<FxHashMap<u32, u32>> = None;
        for (l, mut there) in left {
            // It may have been moved before that.
            if there.is_none() && !l.was.folder && l.was.number != 0 && !self.is_made(l.item) {
                let gone = || c.went.iter().filter(|e| !d.is_there(**e)).map(|e| (d.id(*e), *e)).collect();
                let last = last.get_or_insert_with(gone).get(&l.was.number).copied().filter(|e| l.was.is_still(&d.meta_but_id(*e)));
                if let Some(e) = end(&l).or(last).filter(|e| *e != l.was.entry && folders_of(d, *e).is_some()) {
                    let path = plain(d, e);
                    there = d.at_path(&path).filter(|e| its(self, &l, e));
                    self.moved(d, Moved::Item(l.item, path), &mut out);
                }
            }
            match there {
                Some(e) => {
                    self.settle(d, l.item, State::look(d, e, d.id(e)).counted(d), l.was);
                }
                None => self.lose(l),
            }
        }
        for e in c.came.iter().filter(|e| d.is_there(**e)) {
            self.came(d, *e, &mut out, &mut known);
        }
        // Size and time can be what they were, and it is another file all the same.
        let other: Vec<(u32, Vec<u32>)> = c.other.iter().chain(&c.written).filter_map(|e| Some((*e, self.on(d.stamp).items.get(e)?.clone()))).collect();
        let ids = d.ids_of(&other.iter().map(|x| x.0).collect::<Vec<_>>());
        let few = other.len() < 100;
        for ((e, l), id) in other.into_iter().zip(ids) {
            // It may be another file with the same number.
            let p = State::look(d, e, id);
            let p = if few { p.counted(d) } else { Place { count: NO_COUNT, ..p } };
            for n in l {
                self.place[n as usize] = p;
                self.version += 1;
                self.is_as_noted(d, n);
            }
        }
        // Nor is the content what was noted, perhaps.
        for n in c.written.iter().flat_map(|e| self.all_at(d, *e)).filter(|n| !self.is_made(*n)).collect::<Vec<_>>() {
            self.read.remove(&n);
            self.stale.insert(n);
        }
        self.look_again(d, c, &known);
        let mut later = std::mem::take(&mut self.on(d.stamp).later);
        if !later.is_empty() {
            later.retain(|n| self.path_here(*n).is_some_and(|p| disk_of(&[d], &p).is_some()));
            self.find_again(&later, &[d]);
        }
        out
    }

    /// Which of the files that came or were changed have to be looked into?
    fn look_again(&mut self, d: &Disk, c: &Changed, known: &FxHashSet<u32>) {
        if self.looks.is_empty() {
            return;
        }
        let mut l = vec![];
        for e in c.came.iter().chain(&c.other).chain(&c.written).filter(|e| !known.contains(e) && d.is_there(**e) && self.looks_into(d, **e)) {
            l.push(plain(d, *e));
        }
        for e in new_folders(d, c) {
            each_in(d, e, &plain(d, e), &mut |k, p| {
                if !known.contains(&k) && self.looks_into(d, k) {
                    l.push(p.into());
                }
                true
            });
        }
        self.to_look.extend(l);
    }

    fn path_here(&self, n: u32) -> Option<String> {
        self.items.list[n as usize].of.as_ref()?.path(self.device).map(|p| p.trim_end_matches('/').to_string())
    }

    fn came(&mut self, d: &Disk, e: u32, out: &mut Noted, known: &mut FxHashSet<u32>) {
        let i = self.on.iter().position(|o| o.stamp == d.stamp).unwrap();
        if self.on[i].items.is_empty() && self.lost.is_empty() {
            return;
        }
        let path = plain(d, e);
        // Whoever is missing here has more right to it than one that was here in between.
        let missing = |s: &State| s.lost.get(&fold(&path)).is_some_and(|l| l.iter().any(|l| s.path_here(l.item).is_some_and(|p| p == path)));
        if !d.is_folder(e) && !missing(self) && self.saved_anew(d, e, &path, out) {
            return;
        }
        self.back_again(d, e, &path, out);
        if !d.is_folder(e) {
            return;
        }
        // A folder that was moved comes with all that is in it, and only itself is reported. Any item in it knows from where.
        let mut from = None;
        each_in(d, e, &path, &mut |k, p| {
            let was = self.on[i].items.get(&k).and_then(|l| self.path_here(*l.iter().find(|n| !self.is_made(**n))?)).filter(|w| w != p);
            // Not a whole disk.
            from = was.and_then(|w| Some(w.strip_suffix(below(p, &path)?)?.to_string())).filter(|f| f.rfind('/').is_some_and(|i| i + 1 < f.len()));
            from.is_none()
        });
        if let Some(from) = from {
            self.moved(d, Moved::Folder(from, path.clone()), out);
        }
        let mut along = vec![];
        each_in(d, e, &path, &mut |k, p| {
            let here = self.on[i].items.get(&k).cloned().unwrap_or_default();
            if here.is_empty() {
                self.back_again(d, k, p, out);
            }
            for n in here {
                if self.items.facts(n).is_some() {
                    along.push((n, k));
                }
                if self.path_here(n).is_some_and(|w| w != p) {
                    if self.is_made(n) {
                        self.take(n);
                    } else {
                        self.moved(d, Moved::Item(n, p.into()), out);
                    }
                }
            }
            true
        });
        for (n, k) in along {
            self.take_along(d, n, k, known);
        }
    }

    /// Has this file come to a place that was left a moment ago?
    fn saved_anew(&mut self, d: &Disk, e: u32, path: &str, out: &mut Noted) -> bool {
        if self.renamed.is_empty() {
            return false;
        }
        let Some(l) = self.renamed.remove(&fold(path)) else { return false };
        // Another item that was moved here, or the same one, although it may not have been heard yet that it left its place.
        if self.at(d, e).any(|n| !self.is_made(n)) || self.is_of_another(d, e, d.id(e), None) {
            return false;
        }
        let good = |r: &Renamed| r.at.elapsed() < A_MOMENT && (r.from == path || !d.minds_capitals()) && self.items.list[r.item as usize].is_there();
        let l: Vec<&Renamed> = l.iter().filter(|r| good(r)).collect();
        // The one that was here last, and its parts: another one can have left before that one came.
        let at = |r: &Renamed| (self.placed(r.item).stamp, self.placed(r.item).entry, self.path_here(r.item));
        let last = l.iter().max_by_key(|r| r.at).map(|r| at(r));
        let l: Vec<u32> = l.into_iter().filter(|r| Some(at(r)) == last).map(|r| r.item).collect();
        let now = State::look(d, e, d.id(e)).counted(d);
        for n in &l {
            // The old file is one for itself now, or what was there before it.
            let old = self.path_here(*n);
            if self.drop_facts(*n).is_some() {
                self.to_look.extend(old.clone());
            }
            self.take(*n);
            if let Some((o, p)) = old.and_then(|p| Some((d.at_path(&p)?, p))) {
                self.back_again(d, o, &p, out);
            }
            if self.settle(d, *n, now, Place::default()) {
                let mut m = Noted::default();
                self.moved(d, Moved::Item(*n, path.to_string()), &mut m);
                out.back.append(&mut m.acts);
            }
        }
        // That it was at the other place is no news for anybody, nor that it is gone there.
        self.renamed.retain(|_, r| {
            r.retain(|r| !l.contains(&r.item));
            !r.is_empty()
        });
        self.lost.retain(|_, r| {
            r.retain(|r| !l.contains(&r.item) || self.place[r.item as usize].stamp == 0);
            !r.is_empty()
        });
        !l.is_empty()
    }

    /// Is it the file of another item than `n`, by its number, `id`? Of one that the index still has at another place, because it
    /// hears only in a moment that it isn't there any more, or of one that was missing.
    fn is_of_another(&self, d: &Disk, e: u32, id: u32, n: Option<u32>) -> bool {
        let other = |x: u32| Some(x) != n && !self.is_made(x);
        // A file can have several names.
        if id == 0 || d.attr(e) & attr::NAMES != 0 {
            return false;
        }
        let mut l: Vec<Lost> = self.lost.values().flatten().filter(|l| l.was.number == id && l.was.stamp == d.stamp && other(l.item)).copied().collect();
        for x in d.by_id(id).into_iter().filter(|x| *x != e) {
            l.extend(self.at(d, x).filter(|n| other(*n)).map(|n| Lost::now(n, self.placed(n))));
        }
        if l.is_empty() {
            return false;
        }
        let (m, path) = (d.meta_but_id(e), plain(d, e));
        l.iter().any(|l| self.is_it(l, &m, &path))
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
            let id = if here.is_empty() { 0 } else { d.id(e) };
            if here.iter().any(|l| self.is_of_another(d, e, id, Some(l.item))) {
                self.lost.entry(fold(path)).or_default().extend(here);
                return;
            }
            if !here.is_empty() {
                let mut one = false;
                let now = State::look(d, e, id).counted(d);
                here.into_iter().for_each(|l| one |= self.settle(d, l.item, now, l.was));
                if one {
                    return;
                }
            }
        }
        // Moved, and only now reported at its new place.
        let m = d.meta_but_id(e);
        let like = |l: &Lost| l.was.number != 0 && l.was.stamp == d.stamp && l.was.is_still(&m);
        if !self.lost_times.contains(&m.time) && !self.lost_times.contains(&m.made) || !self.lost.values().flatten().any(like) {
            return;
        }
        let id = d.id(e);
        let found: Vec<Lost> = self.lost.values().flatten().filter(|l| like(l) && l.was.number == id && self.is_it(l, &m, path)).copied().collect();
        let items: FxHashSet<u32> = found.iter().map(|l| l.item).collect();
        self.lost.retain(|_, v| {
            v.retain(|l| !items.contains(&l.item));
            !v.is_empty()
        });
        for l in found {
            if self.settle(d, l.item, Place { count: l.was.count, ..State::look(d, e, id) }, l.was) {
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

    /// Items whose files were there until just now, as far as anybody knows here, with this size and changed at this moment: the
    /// path and the fingerprint of each. On a disk that has no numbers for its files, only that tells what was moved. The time
    /// has to be exactly the same: a copy has the same in it, but it is another file.
    pub fn alike(&self, d: &Disk, size: u64, changed: Micros) -> Vec<(Id, String, String)> {
        let lost = self.lost.values().flatten().filter(|l| l.since.is_some_and(|s| s.elapsed() < A_MOMENT)).map(|l| (&l.was, l.item));
        let is = |p: &Place| (p.stamp, p.size, p.folder) == (d.stamp, size, false);
        let one = |(_, n): (&Place, u32)| {
            let i = &self.items.list[n as usize];
            let o = i.of.as_ref().filter(|o| o.changed.1 == Some(changed) && i.is_there() && !self.is_part(n) && !self.is_made(n))?;
            Some((i.id, self.path_here(n)?, o.quick.1.clone()?))
        };
        self.place.iter().zip(0..).chain(lost).filter(|(p, _)| is(p)).filter_map(one).collect()
    }

    /// Which items have files with which numbers on which disks: also those that were gone when the index last heard of them.
    pub fn numbers(&self) -> Numbers {
        let mut l: Numbers = self.numbered().filter(|(p, n)| p.number != 0 && !self.is_made(*n)).map(|(p, n)| (p.stamp, p.number, n)).collect();
        l.sort_unstable();
        l
    }

    fn numbered(&self) -> impl Iterator<Item = (&Place, u32)> {
        self.place.iter().zip(0..).chain(self.lost.values().flatten().map(|l| (&l.was, l.item)))
    }

    /// Has something happened at this path that hasn't been heard of here? `number`: what the file there has now, if it has one.
    pub fn is_behind(&self, d: &Disk, path: &str, number: Option<u32>) -> bool {
        let same = |e: u32| number.is_none_or(|n| d.is_number(e, n));
        !d.at_path(path).is_some_and(same) || !self.on.iter().any(|o| o.stamp == d.stamp && !o.is_behind(d))
    }

    /// Has something come or gone on one of these disks that hasn't been heard of here?
    pub fn is_late(&self, disks: &[&Disk]) -> bool {
        disks.iter().any(|d| self.on.iter().any(|o| o.is_behind(d)))
    }

    /// Items that had a file with this number on this disk. `known`: what [`State::numbers`] has said, if many are asked for.
    pub fn by_number(&self, d: &Disk, number: u32, known: Option<&Numbers>) -> Vec<Numbered> {
        let found: Vec<(Place, u32)> = match known {
            Some(l) => {
                let l = l[l.partition_point(|x| (x.0, x.1) < (d.stamp, number))..].iter().take_while(|x| (x.0, x.1) == (d.stamp, number));
                let lost = |n: u32| self.lost.values().flatten().find(|l| l.item == n).map(|l| l.was);
                l.filter_map(|x| Some((Some(self.placed(x.2)).filter(|p| p.stamp != 0).or_else(|| lost(x.2))?, x.2))).collect()
            }
            None => self.numbered().filter(|(p, n)| (p.stamp, p.number) == (d.stamp, number) && !self.is_made(*n)).map(|(p, n)| (*p, n)).collect(),
        };
        let one = |(p, n): (Place, u32)| {
            let i = &self.items.list[n as usize];
            let path = (self.placed(n).stamp == d.stamp && d.is_there(p.entry)).then(|| plain(d, p.entry));
            (i.is_there() && p.stamp == d.stamp).then(|| Numbered { id: i.id, part: self.part_of(n).to_string(), was: p, counts: self.counts(n, &p), path })
        };
        found.into_iter().filter_map(one).collect()
    }

    /// Its file was on this device, and isn't where it was.
    pub fn is_missing(&self, n: u32) -> bool {
        self.placed(n).stamp == 0 && self.items.list[n as usize].of.as_ref().is_some_and(|o| o.path(self.device).is_some())
    }

    /// Items that nothing on this device was found for, and that have something by which it could be found: those that
    /// only have a path on another device too. Not those that were still there a moment ago (`most`): programs delete the old
    /// file and put the new one in its place, and there may be a copy of it somewhere. Whether there are such ones comes second.
    pub fn searched(&self, most: Duration) -> (Vec<u32>, bool) {
        let just: FxHashSet<u32> = self.lost.values().flatten().filter(|l| l.since.is_some_and(|s| s.elapsed() < most)).map(|l| l.item).collect();
        let open = |n: &u32| {
            let i = &self.items.list[*n as usize];
            self.placed(*n).stamp == 0 && i.is_there() && i.of.as_ref().is_some_and(|o| o.file.1.is_some() && (!o.ids.is_empty() || o.size.1.is_some()))
        };
        let (l, soon) = (0..self.items.list.len() as u32).filter(open).partition::<Vec<u32>, _>(|n| !just.contains(n));
        (l, !soon.is_empty())
    }

    /// Files that could be these items, the surest first: by their number on the disk, and by name and size. Nothing is
    /// read here; [`Guess::sure`] says whether that is needed.
    pub fn guesses(&self, items: &[u32], disks: &[&Disk]) -> Vec<Guess> {
        let mut out = vec![];
        for d in disks {
            let number = |n: &u32| Some((short(&number_on(self.items.list[*n as usize].of.as_ref()?, d)?.1)?, *n));
            let mut l: Vec<(u32, u32)> = items.iter().filter_map(number).collect();
            l.sort_unstable();
            for (id, e) in d.by_ids(&l.iter().map(|x| x.0).collect()) {
                for (_, n) in l[l.partition_point(|x| x.0 < id)..].iter().take_while(|x| x.0 == id) {
                    out.push(Guess { numbered: true, ..self.guess(*n, d, e, true) });
                }
            }
        }
        let mut names: FxHashMap<String, Vec<u32>> = Default::default();
        for n in items {
            let o = self.items.list[*n as usize].of.as_ref().unwrap();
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
        Guess { item: n, stamp: d.stamp, entry: e, path, how, tail, numbered: false }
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
    /// The index has it under the number that the file had.
    pub numbered: bool,
}

/// Disk, number, item; sorted.
pub type Numbers = Vec<(u64, u32, u32)>;

/// An item, and what its file was like when the index last heard of it.
#[derive(Clone, Debug)]
pub struct Numbered {
    pub id: Id,
    pub part: String,
    was: Place,
    counts: Counts,
    /// Where the index has it.
    pub path: Option<String>,
}

impl Numbered {
    /// Is it the file with this number, that is at this path now? This asks the disk.
    pub fn is_at(&self, path: &str, number: &Number) -> bool {
        let Look::There(m) = look(path.as_bytes()) else { return false };
        let same = self.counts.has(count(number, self.was.number)).unwrap_or_else(|| self.was.is_still(&m));
        // The same file can have several names, and then this is another one.
        same && self.path.as_deref().is_none_or(|p| p == path || number_of(p).as_ref() != Some(number))
    }
}

/// Folders that came with all that is in them: not those in others that came too.
pub(crate) fn new_folders(d: &Disk, c: &Changed) -> Vec<u32> {
    let l: FxHashSet<u32> = c.came.iter().copied().filter(|e| d.is_there(*e) && d.is_folder(*e)).collect();
    l.iter().copied().filter(|e| d.parent(*e).is_none_or(|p| !l.contains(&p))).collect()
}

/// The folders that it is in, the next one first. An entry that is gone has none any more if its folder is gone too.
fn folders_of(d: &Disk, e: u32) -> Option<Vec<u32>> {
    let up: Vec<u32> = std::iter::successors(d.parent(e), |e| d.parent(*e)).collect();
    up.contains(&d.root()).then_some(up)
}

/// From where to where a folder was moved with this entry in it, which was at the path `was`. It can be gone from there since.
fn folder_moved(d: &Disk, e: u32, was: &str, came: &FxHashSet<u32>) -> Option<(String, String)> {
    let up = folders_of(d, e)?;
    let path = d.path(e);
    // Folders can have been moved into each other.
    up.into_iter().rev().filter(|e| came.contains(e)).find_map(|f| {
        let to = plain(d, f);
        let from = was.strip_suffix(below(&path, &to)?)?;
        // Not a whole disk.
        (from != to && from.rfind('/').is_some_and(|i| i + 1 < from.len())).then(|| (from.to_string(), to))
    })
}

/// Everything in a folder that is at this path, as long as `f` wants more.
pub(crate) fn each_in(d: &Disk, folder: u32, path: &str, f: &mut dyn FnMut(u32, &str) -> bool) {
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

pub(crate) fn plain(d: &Disk, e: u32) -> String {
    let mut p = d.path(e);
    if p.ends_with('/') && p.len() > 1 {
        p.pop();
    }
    p
}
