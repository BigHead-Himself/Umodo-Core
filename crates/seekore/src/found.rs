//! What a search has found, in the order that somebody wants to see it.
//!
//! A search can find millions of files, but a list on a screen shows fifty of them. So nothing is sorted that isn't
//! looked at: by name everything lies in order already, and for other orders only the rows up to the asked ones are
//! picked out first.
//!
//! A result takes as much memory as what is in it, not as much as there are files: programs keep many searches open, and most of
//! them find little.

use crate::bits::{Bits, Ranks, Set};
use crate::disk::{Disk, NONE, attr};
use crate::find::Others;
use crate::hurry::together;
use crate::names::order;
use crate::plan::{Key, Plan};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use umodo_formats::query::Twins;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Name,
    /// By folder, and by name in each folder.
    Path,
    Ext,
    Size,
    Modified,
    Created,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub by: By,
    /// From the end: Z to A, the newest or the largest first.
    pub down: bool,
    pub folders_first: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Sort { by: By::Name, down: false, folders_first: false }
    }
}

/// An entry of one of several disks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hit {
    pub disk: usize,
    pub entry: u32,
}

pub struct Found {
    /// For each disk, the entries that fit.
    pub on: Vec<Set>,
    pub total: usize,
    pub sort: Sort,
    stamps: Vec<u64>,
    order: Mutex<Order>,
}

enum Order {
    Unknown,
    /// By name: for the folders and the files, or for both together, one row of hits per disk.
    Names(Vec<Vec<Row>>),
    /// By something else, in the same groups; with where the numbers of each disk begin, because disks can have more
    /// entries by the time that rows are asked for, and which places the new ones have by name.
    Codes(Vec<Codes>, Vec<u32>, Vec<Late>),
}

/// The first `ready` are in their order, what comes behind them isn't.
struct Codes {
    all: Vec<u64>,
    ready: usize,
}

impl Codes {
    fn rows(&mut self, r: Range<usize>) -> &[u64] {
        if r.end > self.ready {
            if self.ready == 0 && r.end < self.all.len() / 4 {
                // The first screens of many hits: put only those in front.
                self.all.select_nth_unstable(r.end - 1);
                together(|| self.all[..r.end].par_sort_unstable());
                self.ready = r.end;
            } else {
                together(|| self.all[self.ready..].par_sort_unstable());
                self.ready = self.all.len();
            }
        }
        &self.all[r]
    }
}

/// Looks through all disks.
pub fn search(disks: &[&Disk], plan: &Plan, sort: Sort, others: &dyn Others, stop: Option<&AtomicBool>) -> Found {
    let mut on: Vec<Set> = disks.iter().map(|d| d.look(plan, others, stop).set(&plan.node)).collect();
    if let Some((t, keys)) = &plan.twins {
        twins(disks, &mut on, *t, keys);
    }
    let all: usize = on.iter().map(Set::count).sum();
    Found { total: plan.count.map_or(all, |c| c.min(all)), on, sort, stamps: disks.iter().map(|d| d.stamp).collect(), order: Mutex::new(Order::Unknown) }
}

/// For results that stay up to date.
impl Found {
    /// Nothing, before anything was searched.
    pub(crate) fn nothing(sort: Sort) -> Found {
        Found { on: vec![], total: 0, sort, stamps: vec![], order: Mutex::new(Order::Unknown) }
    }

    /// Says whether this entry fits now. Is that new? None: the disk was sorted anew, so search again.
    pub fn put(&mut self, disk: usize, d: &Disk, e: u32, fits: bool) -> Option<bool> {
        self.has(disk, d).then(|| self.on[disk].put(e, fits, d.len()))
    }

    /// Are the numbers of the entries still those of this disk?
    pub(crate) fn has(&self, disk: usize, d: &Disk) -> bool {
        self.stamps.get(disk) == Some(&d.stamp)
    }

    /// Entries came or went, or are different: they have to be counted and put in order again.
    pub fn changed(&mut self, count: Option<usize>) {
        let all = self.on.iter().map(Set::count).sum();
        self.total = count.map_or(all, |c| c.min(all));
        *self.order.get_mut().unwrap_or_else(|e| e.into_inner()) = Order::Unknown;
    }

    /// In another order from now on.
    pub fn sort_by(&mut self, sort: Sort) {
        self.sort = sort;
        *self.order.get_mut().unwrap_or_else(|e| e.into_inner()) = Order::Unknown;
    }

    /// The same result, to be changed.
    pub fn copy(&self) -> Found {
        Found { on: self.on.clone(), total: self.total, sort: self.sort, stamps: self.stamps.clone(), order: Mutex::new(Order::Unknown) }
    }

    /// Were these disks searched, and none of them tidied since?
    pub fn is_of(&self, disks: &[&Disk]) -> bool {
        disks.len() == self.stamps.len() && disks.iter().zip(&self.stamps).all(|(d, s)| d.stamp == *s)
    }

    /// The same entries of the same disks?
    pub fn same(&self, o: &Found) -> bool {
        self.stamps == o.stamps && self.total == o.total && self.on == o.on
    }

    /// Bytes of all that was found. What is in a folder that was found too counts once. None if a disk was tidied since: search again.
    pub fn size(&self, disks: &[&Disk]) -> Option<u64> {
        let on = self.first(disks, self.total)?;
        Some(disks.iter().zip(on.iter()).map(|(d, l)| d.size_of(l)).sum())
    }

    /// The entries of each disk that are among the first so many of the list. Mostly these are all that fit.
    pub fn first(&self, disks: &[&Disk], n: usize) -> Option<Cow<'_, [Set]>> {
        if !self.is_of(disks) {
            return None;
        }
        if n.min(self.total) == self.on.iter().map(Set::count).sum::<usize>() {
            return Some(Cow::Borrowed(&self.on));
        }
        let mut l: Vec<Vec<u32>> = vec![vec![]; disks.len()];
        self.rows(disks, 0..n)?.into_iter().for_each(|h| l[h.disk].push(h.entry));
        l.iter_mut().for_each(|l| l.sort_unstable());
        Some(l.into_iter().zip(disks).map(|(l, d)| Set::of(l, d.len())).collect())
    }

    /// Bytes of memory that it takes.
    pub fn memory(&self) -> usize {
        let order = match &*self.order.lock().unwrap_or_else(|e| e.into_inner()) {
            Order::Unknown => 0,
            Order::Names(g) => g.iter().flatten().map(Row::bytes).sum(),
            Order::Codes(g, _, late) => g.iter().map(|c| c.all.capacity() * 8).sum::<usize>() + late.iter().map(|l| l.new.len() * 20).sum::<usize>(),
        };
        size_of::<Found>() + self.on.iter().map(|s| size_of::<Set>() + s.bytes() + 8).sum::<usize>() + order
    }
}

/// Entries of all disks have one number together: those of the first disk come first.
fn offsets(disks: &[&Disk]) -> Vec<u32> {
    let mut sum = 0u32;
    disks
        .iter()
        .map(|d| {
            let at = sum;
            sum = sum.checked_add(d.len() as u32).expect("fewer than four billion files");
            at
        })
        .collect()
}

fn hit(at: &[u32], n: u32) -> Hit {
    let disk = at.partition_point(|a| *a <= n) - 1;
    Hit { disk, entry: n - at[disk] }
}

impl Found {
    /// These rows of the list. None if a disk was tidied since: its entries have other numbers now, search again.
    pub fn rows(&self, disks: &[&Disk], rows: Range<usize>) -> Option<Vec<Hit>> {
        if !self.is_of(disks) {
            return None;
        }
        let rows = rows.start.min(self.total)..rows.end.min(self.total);
        if rows.is_empty() {
            return Some(vec![]);
        }
        let mut o = self.ordered(disks);
        let mut out = Vec::with_capacity(rows.len());
        match &mut *o {
            Order::Names(groups) => {
                each(groups, &rows, |g| g.iter().map(Row::len).sum(), |g, r| ByName { disks, rows: g, down: self.sort.down }.rows(r, &mut out))
            }
            Order::Codes(groups, at, late) => {
                let hit = |c: &u64| {
                    let h = hit(at, *c as u32);
                    Hit { entry: late[h.disk].entry(h.entry), ..h }
                };
                each(groups, &rows, |g| g.all.len(), |g, r| out.extend(g.rows(r).iter().map(hit)));
            }
            Order::Unknown => {}
        }
        Some(out)
    }

    /// Its order, which is made when somebody asks for the first time.
    fn ordered(&self, disks: &[&Disk]) -> MutexGuard<'_, Order> {
        let mut o = self.order.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*o, Order::Unknown) {
            *o = if self.sort.by == By::Name { self.names(disks) } else { self.codes(disks) };
        }
        o
    }

    /// Are these rows there at once? Otherwise they have to be put in order first, which takes a while if there are many.
    pub fn is_ready(&self, rows: Range<usize>) -> bool {
        let rows = rows.start.min(self.total)..rows.end.min(self.total);
        let mut is = true;
        match &mut *self.order.lock().unwrap_or_else(|e| e.into_inner()) {
            Order::Unknown => is = rows.is_empty(),
            Order::Names(_) => {}
            Order::Codes(groups, ..) => each(groups, &rows, |g| g.all.len(), |g, r| is &= r.end <= g.ready),
        }
        is
    }

    /// Puts all rows in order, so that any of them are there at once. Whoever asks for the first ones meanwhile needn't wait.
    pub fn order_all(&self, disks: &[&Disk]) {
        if !self.is_of(disks) {
            return;
        }
        let groups = match &*self.ordered(disks) {
            Order::Codes(groups, ..) => groups.len(),
            _ => 0,
        };
        for n in 0..groups {
            let (ready, mut all) = match &*self.ordered(disks) {
                Order::Codes(groups, ..) if groups[n].ready < groups[n].all.len() => (groups[n].ready, groups[n].all.clone()),
                _ => continue,
            };
            together(|| all[ready..].par_sort_unstable());
            if let Order::Codes(groups, ..) = &mut *self.ordered(disks) {
                groups[n] = Codes { ready: all.len(), all };
            }
        }
    }

    /// Which row an entry is in.
    pub fn row_of(&self, disks: &[&Disk], h: Hit) -> Option<usize> {
        if !self.is_of(disks) || !self.on.get(h.disk)?.get(h.entry) {
            return None;
        }
        let mut before = 0;
        let row = match &mut *self.ordered(disks) {
            Order::Names(groups) => {
                let n = usize::from(groups.len() > 1 && !disks[h.disk].is_folder(h.entry));
                before = groups[..n].iter().flatten().map(Row::len).sum();
                Some(ByName { disks, rows: &groups[n], down: self.sort.down }.row_of(h))
            }
            Order::Codes(groups, at, late) => {
                let n = at[h.disk] + late[h.disk].place(h.entry);
                let is = |c: &u64| *c as u32 == n;
                groups.iter_mut().find_map(|g| {
                    let len = g.all.len();
                    let row = g.all.iter().any(is).then(|| g.rows(0..len).iter().position(is)).flatten();
                    before += if row.is_none() { len } else { 0 };
                    row
                })
            }
            Order::Unknown => None,
        };
        row.map(|r| before + r).filter(|r| *r < self.total)
    }

    /// The hits, per disk; or first the folders and then the files.
    fn groups(&self, disks: &[&Disk]) -> Vec<Vec<Set>> {
        if !self.sort.folders_first {
            return vec![self.on.clone()];
        }
        let (folders, files) = disks
            .iter()
            .zip(&self.on)
            .map(|(d, s)| match s {
                Set::Few(l) => {
                    let (a, b) = l.iter().partition(|e| d.is_folder(**e));
                    (Set::Few(a), Set::Few(b))
                }
                Set::Many(b) => {
                    let mut f = Bits::none(b.len());
                    d.dirs.iter().filter(|e| b.get(**e)).for_each(|e| f.set(*e));
                    let mut files = b.clone();
                    files.without(&f);
                    (f.into(), files.into())
                }
            })
            .unzip();
        vec![folders, files]
    }

    fn names(&self, disks: &[&Disk]) -> Order {
        Order::Names(self.groups(disks).into_iter().map(|g| g.into_iter().zip(disks).map(|(s, d)| Row::new(d, s)).collect()).collect())
    }

    /// One number for each hit: what it is sorted by, and behind that its place by name, so that hits that are the same
    /// stand by their names.
    fn codes(&self, disks: &[&Disk]) -> Order {
        let at = offsets(disks);
        let names: Vec<Late> = disks.iter().zip(&self.on).map(|(d, b)| Late::new(d, b)).collect();
        let down = self.sort.down;
        let groups = self.groups(disks);
        let make = |code: &(dyn Fn(usize, u32) -> u32 + Sync)| -> Vec<Codes> {
            let one = |g: &Vec<Set>| {
                let mut all: Vec<u64> = vec![];
                for (k, s) in g.iter().enumerate() {
                    let of = |e| {
                        let c = code(k, e);
                        ((if down { !c } else { c }) as u64) << 32 | (at[k] + names[k].place(e)) as u64
                    };
                    together(|| all.par_extend(s.par().map(of)));
                }
                Codes { all, ready: 0 }
            };
            groups.iter().map(one).collect()
        };
        Order::Codes(
            match self.sort.by {
                By::Modified => make(&|k, e| disks[k].meta_but_id(e).time),
                By::Created => make(&|k, e| disks[k].meta_but_id(e).made),
                // Everything else gets the place that it has among all different values.
                _ => {
                    let ranks = self.ranks(disks);
                    make(&|k, e| ranks.of(disks[k], k, e))
                }
            },
            at,
            names,
        )
    }

    fn ranks(&self, disks: &[&Disk]) -> Places {
        match self.sort.by {
            By::Size => {
                let large = |(d, s): (&&Disk, &Set)| together(|| s.par().map(|e| d.size(e)).filter(|s| *s >= SMALL).collect::<Vec<_>>());
                let mut l: Vec<u64> = disks.iter().zip(&self.on).flat_map(large).collect();
                together(|| l.par_sort_unstable());
                l.dedup();
                Places::Sizes(l)
            }
            By::Path => Places::Folders(disks.iter().map(|d| folders_by_path(d)).collect(), {
                // The disks themselves by their roots.
                let mut o: Vec<usize> = (0..disks.len()).collect();
                o.sort_by(|a, b| disks[*a].about.root.cmp(&disks[*b].about.root));
                let mut before = vec![0; disks.len()];
                let mut sum = 0;
                for k in o {
                    before[k] = sum;
                    sum += disks[k].dirs.len() as u32 + 2;
                }
                before
            }),
            _ => {
                type Known = FxHashMap<Box<[u8]>, u32>;
                let both = |mut a: Known, b: Known| {
                    a.extend(b);
                    a
                };
                let of = |d: &Disk, s: &Set| {
                    let add = |mut l: Known, e: u32| {
                        let ext = ext_of(d, e);
                        if !l.contains_key(ext) {
                            l.insert(ext.into(), 0);
                        }
                        l
                    };
                    together(|| s.par().fold(Known::default, add).reduce(Known::default, both))
                };
                let set: Known = disks.iter().zip(&self.on).map(|(d, s)| of(d, s)).reduce(both).unwrap_or_default();
                let mut l: Vec<Box<[u8]>> = set.into_keys().collect();
                l.sort_by(|a, b| crate::names::natural(a, b));
                Places::Exts(l.into_iter().enumerate().map(|(i, e)| (e, i as u32)).collect())
            }
        }
    }
}

/// Sizes below this are their own place.
const SMALL: u64 = 0xF000_0000;

enum Places {
    Sizes(Vec<u64>),
    /// Per disk the place of each folder, and how many folders come on other disks before.
    Folders(Vec<Vec<u32>>, Vec<u32>),
    Exts(FxHashMap<Box<[u8]>, u32>),
}

impl Places {
    fn of(&self, d: &Disk, k: usize, e: u32) -> u32 {
        match self {
            Places::Sizes(l) => match d.size(e) {
                s if s < SMALL => s as u32,
                s => SMALL as u32 + (l.partition_point(|x| *x < s) as u32).min(0x0FFF_FFFF),
            },
            Places::Folders(l, before) => {
                let (p, i) = d.part(e);
                before[k]
                    + match p.parent[i as usize] {
                        NONE => 0,
                        f => l[k][f as usize] + 1,
                    }
            }
            Places::Exts(m) => m.get(ext_of(d, e)).copied().unwrap_or(0),
        }
    }
}

fn ext_of(d: &Disk, e: u32) -> &[u8] {
    if d.is_folder(e) {
        return b"";
    }
    let n = d.folded(e);
    memchr::memrchr(b'.', n).filter(|i| *i > 0).map_or(b"", |i| &n[i + 1..])
}

/// The place of each folder when all are sorted by their paths.
fn folders_by_path(d: &Disk) -> Vec<u32> {
    // Each with the folder that it is in. Those in the same one lie by their names, but for new ones. (Their lists have all the files
    // too, and going past millions of those takes seconds.)
    let up = |e: u32| {
        let (p, i) = d.part(e);
        p.parent[i as usize]
    };
    let mut l: Vec<(u32, u32, u32)> = d.dirs.iter().zip(0..).filter(|x| *x.0 != NONE && d.is_there(*x.0)).map(|(e, n)| (up(*e), *e, n)).collect();
    together(|| l.par_sort_unstable());
    l.chunk_by_mut(|a, b| a.0 == b.0).filter(|k| d.new_kids.contains_key(&k[0].0)).for_each(|k| k.sort_by(|a, b| by_name(d, a.1, d, b.1)));
    let mut at = vec![0u32; d.dirs.len() + 1];
    l.iter().filter(|x| x.0 != NONE).for_each(|x| at[x.0 as usize + 1] += 1);
    (1..at.len()).for_each(|i| at[i] += at[i - 1]);
    // From the topmost one. What is above it, and nobody sees, stays at 0.
    let mut out = vec![0; d.dirs.len()];
    let mut n = 1;
    let mut open = vec![d.root];
    while let Some(f) = open.pop() {
        out[f as usize] = n;
        n += 1;
        open.extend(l[at[f as usize] as usize..at[f as usize + 1] as usize].iter().rev().map(|x| x.2));
    }
    out
}

fn by_name(d: &Disk, a: u32, o: &Disk, b: u32) -> Ordering {
    order((d.folded(a), &d.name_bytes(a)), (o.folded(b), &o.name_bytes(b)))
}

/// The hits that came after the disk was sorted, by their names; each with how many of the sorted ones come before it.
fn late(d: &Disk, hits: &Set) -> Vec<(u32, u32)> {
    let (n, names) = (d.base.len(), &d.base.names);
    let mut new: Vec<u32> = match hits {
        Set::Few(l) => l[l.partition_point(|e| (*e as usize) < n)..].to_vec(),
        Set::Many(b) => (n as u32..d.len() as u32).filter(|e| b.get(*e)).collect(),
    };
    together(|| new.par_sort_by(|a, b| by_name(d, *a, d, *b)));
    let before = |e: u32| {
        let name = (d.folded(e), &*d.name_bytes(e));
        let (mut a, mut b) = (0, names.len());
        while a < b {
            let m = (a + b) / 2;
            if order((names.folded(m), &names.exact(m)), name).is_le() { a = m + 1 } else { b = m }
        }
        if n == 0 { 0 } else { d.base.first[a] }
    };
    new.into_iter().map(|e| (before(e), e)).collect()
}

/// Entries of the sorted part have their numbers in the order of their names. This puts the new hits in between.
struct Late {
    /// The number from which on these don't matter: the sorted ones end there.
    sorted: u32,
    /// For each new one, how many sorted ones come before it.
    before: Vec<u32>,
    /// The new ones: place, entry.
    new: Vec<(u32, u32)>,
    /// The same by entry.
    places: Vec<(u32, u32)>,
}

impl Late {
    fn new(d: &Disk, hits: &Set) -> Late {
        let l = late(d, hits);
        let new: Vec<(u32, u32)> = l.iter().zip(0..).map(|((b, e), i)| (b + i, *e)).collect();
        let mut places: Vec<(u32, u32)> = new.iter().map(|(p, e)| (*e, *p)).collect();
        places.sort_unstable();
        Late { sorted: d.base.len() as u32, before: l.into_iter().map(|x| x.0).collect(), new, places }
    }

    fn place(&self, e: u32) -> u32 {
        match self.new.is_empty() {
            true => e,
            false if e < self.sorted => e + self.before.partition_point(|b| *b <= e) as u32,
            false => self.places.binary_search_by_key(&e, |x| x.0).map_or(e, |i| self.places[i].1),
        }
    }

    fn entry(&self, place: u32) -> u32 {
        let k = self.new.partition_point(|x| x.0 < place);
        match self.new.get(k) {
            Some((p, e)) if *p == place => *e,
            _ => place - k as u32,
        }
    }
}

/// The hits of one disk by their names: those of the sorted part, with the new ones in between.
struct Row {
    old: Old,
    /// The new ones in their order, each with the place that it has among all.
    new: Vec<(usize, u32)>,
}

/// Hits of the sorted part: their numbers go by their names.
enum Old {
    Few(Vec<u32>),
    Many(Bits, Ranks),
}

impl Old {
    fn len(&self) -> usize {
        match self {
            Old::Few(l) => l.len(),
            Old::Many(_, r) => r.total(),
        }
    }

    /// How many of them come before this entry.
    fn before(&self, e: u32) -> usize {
        match self {
            Old::Few(l) => l.partition_point(|x| *x < e),
            Old::Many(b, r) if (e as usize) < b.len() => r.before(b, e),
            Old::Many(_, r) => r.total(),
        }
    }

    fn nth(&self, n: usize) -> Option<u32> {
        match self {
            Old::Few(l) => l.get(n).copied(),
            Old::Many(b, r) => r.nth(b, n),
        }
    }
}

impl Row {
    fn new(d: &Disk, hits: Set) -> Row {
        let n = d.base.len();
        let new = late(d, &hits);
        let old = match hits {
            Set::Few(mut l) => {
                l.truncate(l.len() - new.len());
                Old::Few(l)
            }
            Set::Many(mut b) => {
                b.resize(n);
                let ranks = Ranks::new(&b);
                Old::Many(b, ranks)
            }
        };
        let new = new.into_iter().enumerate().map(|(i, (b, e))| (old.before(b) + i, e)).collect();
        Row { old, new }
    }

    fn len(&self) -> usize {
        self.old.len() + self.new.len()
    }

    fn nth(&self, i: usize) -> u32 {
        let k = self.new.partition_point(|x| x.0 < i);
        match self.new.get(k) {
            Some((at, e)) if *at == i => *e,
            _ => self.old.nth(i - k).expect("a hit"),
        }
    }

    /// How many of them come before this one.
    fn place(&self, e: u32) -> usize {
        if let Some((at, _)) = self.new.iter().find(|x| x.1 == e) {
            return *at;
        }
        // Each new one knows its place among all: so many of those before it are old.
        let n = self.old.before(e);
        let (mut a, mut b) = (0, self.new.len());
        while a < b {
            let m = (a + b) / 2;
            if self.new[m].0 - m <= n { a = m + 1 } else { b = m }
        }
        n + a
    }

    fn bytes(&self) -> usize {
        size_of::<Row>()
            + self.new.capacity() * 16
            + match &self.old {
                Old::Few(l) => l.capacity() * 4,
                Old::Many(b, _) => b.words().len() * 9,
            }
    }
}

/// What comes out when the lists of all disks are put together by name.
struct ByName<'a> {
    disks: &'a [&'a Disk],
    rows: &'a [Row],
    down: bool,
}

impl ByName<'_> {
    fn nth(&self, disk: usize, i: usize) -> u32 {
        let r = &self.rows[disk];
        r.nth(if self.down { r.len() - 1 - i } else { i })
    }

    fn less(&self, a: (usize, u32), b: (usize, u32)) -> bool {
        let o = by_name(self.disks[a.0], a.1, self.disks[b.0], b.1);
        (if self.down { o.reverse() } else { o }).then(a.0.cmp(&b.0)).is_lt()
    }

    /// How many of this disk come before `x`, which is on another one, if it is known that they end in this stretch.
    fn before(&self, disk: usize, mut a: usize, mut b: usize, x: (usize, u32)) -> usize {
        while a < b {
            let m = (a + b) / 2;
            if self.less((disk, self.nth(disk, m)), x) { a = m + 1 } else { b = m }
        }
        a
    }

    fn rows(&self, r: Range<usize>, out: &mut Vec<Hit>) {
        let rows = self.rows;
        // How many of each disk come before the first row: with every look at one hit, about half of what is left of its
        // disk falls to one side.
        let mut lo = vec![0; rows.len()];
        let mut hi: Vec<usize> = rows.iter().map(Row::len).collect();
        while let Some(k) = (0..rows.len()).filter(|k| hi[*k] > lo[*k]).max_by_key(|k| hi[*k] - lo[*k]) {
            let mid = (lo[k] + hi[k]) / 2;
            let x = (k, self.nth(k, mid));
            let before: Vec<usize> = (0..rows.len()).map(|j| if j == k { mid } else { self.before(j, lo[j], hi[j], x) }).collect();
            if before.iter().sum::<usize>() < r.start {
                lo = before;
                lo[k] = mid + 1;
            } else {
                hi = before;
            }
        }
        for _ in r {
            let next = (0..rows.len()).filter(|k| lo[*k] < rows[*k].len()).map(|k| (k, self.nth(k, lo[k]))).reduce(|a, b| if self.less(b, a) { b } else { a });
            let Some((k, e)) = next else { break };
            lo[k] += 1;
            out.push(Hit { disk: k, entry: e });
        }
    }

    /// The row of one of them.
    fn row_of(&self, h: Hit) -> usize {
        let own = |r: &Row| if self.down { r.len() - 1 - r.place(h.entry) } else { r.place(h.entry) };
        let one = |(k, r): (usize, &Row)| if k == h.disk { own(r) } else { self.before(k, 0, r.len(), (h.disk, h.entry)) };
        self.rows.iter().enumerate().map(one).sum()
    }
}

/// Which stretch of each group these rows are.
fn each<G>(groups: &mut [G], rows: &Range<usize>, len: impl Fn(&G) -> usize, mut f: impl FnMut(&mut G, Range<usize>)) {
    let mut before = 0;
    for g in groups {
        let len = len(g);
        let r = rows.start.max(before)..rows.end.min(before + len);
        if r.start < r.end {
            f(g, r.start - before..r.end - before);
        }
        before += len;
    }
}

/// Makes a number of what two entries have in common. It has 64 bits on every machine: with 32, some of a few hundred
/// thousand different names would get the same one.
struct Same(u64);

impl Same {
    fn add(&mut self, x: u64) {
        let m = (x ^ 0x9E37_79B9_7F4A_7C15) as u128 * (self.0 ^ 0xE703_7ED1_A0B4_28DB) as u128;
        self.0 = m as u64 ^ (m >> 64) as u64;
    }
}

impl Hasher for Same {
    fn write(&mut self, b: &[u8]) {
        for c in b.chunks(8) {
            let mut x = [0; 8];
            x[..c.len()].copy_from_slice(c);
            self.add(u64::from_le_bytes(x));
        }
        self.add(b.len() as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Keeps only hits that share these things with another one, or only those that don't, or one of each.
fn twins(disks: &[&Disk], on: &mut [Set], t: Twins, keys: &[Key]) {
    let at = offsets(disks);
    let code = |d: &Disk, e: u32| {
        let mut h = Same(0);
        for k in keys {
            match k {
                Key::Size => d.size(e).hash(&mut h),
                Key::Modified => d.meta_but_id(e).time.hash(&mut h),
                Key::Created => d.meta_but_id(e).made.hash(&mut h),
                Key::Name => d.folded(e).hash(&mut h),
                Key::Ext => ext_of(d, e).hash(&mut h),
                k => d.value(*k, e).map(|v| v.say()).hash(&mut h),
            }
        }
        h.finish()
    };
    let mut all: Vec<(u64, u32)> = vec![];
    for (k, (d, s)) in disks.iter().zip(on.iter()).enumerate() {
        // Folders are no copies of each other.
        together(|| all.par_extend(s.par().filter(|e| t == Twins::Distinct || d.attr(*e) & attr::FOLDER == 0).map(|e| (code(d, e), at[k] + e))));
    }
    together(|| all.par_sort_unstable());
    let mut kept: Vec<Vec<u32>> = vec![vec![]; disks.len()];
    for run in all.chunk_by(|a, b| a.0 == b.0) {
        let keep = match t {
            Twins::Dupe if run.len() > 1 => run,
            Twins::Unique if run.len() == 1 => run,
            Twins::Distinct => &run[..1],
            _ => &[],
        };
        for (_, n) in keep {
            let h = hit(&at, *n);
            kept[h.disk].push(h.entry);
        }
    }
    for ((s, mut l), d) in on.iter_mut().zip(kept).zip(disks) {
        together(|| l.par_sort_unstable());
        *s = Set::of(l, d.len());
    }
}

/// How many bytes all hits have together. What is below a folder that was found counts once more if it was found too.
pub fn bytes(disks: &[&Disk], on: &[Set]) -> u64 {
    disks.iter().zip(on).map(|(d, s)| together(|| s.par().map(|e| d.size(e)).sum::<u64>())).sum()
}
