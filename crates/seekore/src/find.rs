//! Looking through the index: all entries at once, or a single one.
//!
//! Both ways say the same. All at once is for a search; one by one is for the few that a quicker term has left over, and
//! for searches that stay open while files change.
//!
//! What lies in a folder that was named is read from the folder's own list: nobody should have to go past millions of files for it.
//! Disks that a search isn't about aren't looked at.

use crate::bits::{Bits, Ones, Set, set_run};
use crate::disk::{Disk, NONE, Part, attr};
use crate::hurry::together;
use crate::names::Names;
use crate::plan::{Key, NameTest, Node, PathTest, Plan, Step, connects, cost, stretch};
use rayon::prelude::*;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use umodo_formats::formula::Infos;
use umodo_formats::infos::InfoPath;
use umodo_formats::query::{Matcher, Query, Relation};
use umodo_formats::time::{SECOND, Time, utc_text};
use umodo_formats::value::Value;

/// Answers for terms that aren't about files, such as `rating:>4`: Umodex knows them.
pub trait Others: Sync {
    /// The entries of the disk that fit.
    fn all(&self, disk: &Disk, q: &Query) -> Bits;
    fn one(&self, disk: &Disk, e: u32, q: &Query) -> bool;
    /// Entries of the disk that somebody has connected in this way with an item that fits `of`. What lies in what is known
    /// here already.
    fn near(&self, _disk: &Disk, _r: Relation, _of: &Query) -> Option<Bits> {
        None
    }
}

/// Where nothing but files is known.
pub struct OnlyFiles;

impl Others for OnlyFiles {
    fn all(&self, disk: &Disk, _: &Query) -> Bits {
        Bits::none(disk.len())
    }
    fn one(&self, _: &Disk, _: u32, _: &Query) -> bool {
        false
    }
}

/// So many entries go to one thread at a time.
const CHUNK: usize = 1 << 15;

pub struct Look<'a> {
    pub(crate) disk: &'a Disk,
    others: &'a dyn Others,
    now: &'a umodo_formats::time::Now,
    /// Somebody typed another letter: what comes out doesn't matter any more.
    stop: &'a AtomicBool,
}

static NEVER: AtomicBool = AtomicBool::new(false);

impl Disk {
    /// The entries that fit.
    pub fn find(&self, plan: &Plan) -> Bits {
        self.look(plan, &OnlyFiles, None).all(&plan.node)
    }

    pub fn look<'a>(&'a self, plan: &'a Plan, others: &'a dyn Others, stop: Option<&'a AtomicBool>) -> Look<'a> {
        Look { disk: self, others, now: &plan.now, stop: stop.unwrap_or(&NEVER) }
    }

    /// Does this one fit?
    pub fn fits(&self, plan: &Plan, e: u32) -> bool {
        self.is_there(e) && self.look(plan, &OnlyFiles, None).one(&plan.node, e)
    }

    /// Goes through all names once, and tells which entries have one that is wanted. Names are asked for and told as
    /// [`fold`](umodo_formats::fold::fold) writes them.
    pub fn with_names(&self, want: &(dyn Fn(&str) -> bool + Sync), tell: &mut dyn FnMut(&str, u32)) {
        let (base, new) = (&self.base, &self.new);
        let hits: Vec<usize> = together(|| (0..base.names.len()).into_par_iter().with_min_len(4096).filter(|i| want(base.names.folded_str(*i))).collect());
        for i in hits {
            (base.first[i]..base.first[i + 1]).filter(|e| self.is_there(*e)).for_each(|e| tell(base.names.folded_str(i), e));
        }
        for i in (0..new.names.len()).filter(|i| want(new.names.folded_str(*i))) {
            Some((base.len() + i) as u32).filter(|e| self.is_there(*e)).into_iter().for_each(|e| tell(new.names.folded_str(i), e));
        }
    }

    /// The path as searches see it: without a `/` at the end.
    fn plain_path(&self, e: u32) -> String {
        let mut p = self.path(e);
        if p.ends_with('/') {
            p.pop();
        }
        p
    }

    fn extension<'a>(&self, folded: &'a [u8]) -> Option<&'a [u8]> {
        let i = memchr::memrchr(b'.', folded).filter(|i| *i > 0)?;
        Some(&folded[i + 1..])
    }

    /// What a search compares, for one entry. None: it has no such thing.
    pub fn value(&self, key: Key, e: u32) -> Option<Value> {
        let time = |t: u32| {
            let s = utc_text(t as i64 * SECOND);
            Time::read(&s).filter(|_| t != 0).map(|t| Value::Time(t, s))
        };
        let m = || self.meta_but_id(e);
        Some(match key {
            Key::Name => Value::Text(self.name(e).into_owned()),
            Key::Stem => {
                let n = self.name(e);
                Value::Text(match n.rfind('.').filter(|i| *i > 0 && !self.is_folder(e)) {
                    Some(i) => n[..i].into(),
                    None => n.into_owned(),
                })
            }
            Key::Ext => {
                let n = self.name(e);
                let i = n.rfind('.').filter(|i| *i > 0 && !self.is_folder(e))?;
                Value::Text(n[i + 1..].into())
            }
            Key::Path => Value::Text(self.path(e)),
            Key::ParentName => Value::Text(self.name(self.parent(e)?).into_owned()),
            Key::Size => Value::Number(self.size(e) as f64),
            Key::Modified => return time(m().time),
            Key::Created => return time(m().made),
            Key::Depth => Value::Number(self.depth(e) as f64),
            Key::Length => Value::Number(self.name(e).chars().count() as f64),
            Key::Children => Value::Number(self.below[self.folder(e)? as usize].kids as f64),
        })
    }

    /// When that was, in microseconds: the same as [`Disk::value`], for whoever asks it of a million files. None if it isn't a
    /// time, or not known.
    pub fn moment(&self, key: Key, e: u32) -> Option<i64> {
        let t = match key {
            Key::Modified => self.meta_but_id(e).time,
            Key::Created => self.meta_but_id(e).made,
            _ => 0,
        };
        (t != 0).then_some(t as i64 * SECOND)
    }

    /// How many folders it is in.
    pub fn depth(&self, e: u32) -> u64 {
        let mut n = 0;
        let mut at = e;
        while let Some(p) = self.parent(at) {
            n += 1;
            at = p;
            if n > 4000 {
                break;
            }
        }
        n
    }
}

/// The infos of one file, for formulas.
struct Own<'a>(&'a Disk, u32);

impl Infos for Own<'_> {
    fn get(&self, p: &InfoPath) -> Vec<Value> {
        Key::read(&p.branch()).and_then(|k| self.0.value(k, self.1)).into_iter().collect()
    }
}

impl Look<'_> {
    /// All that fit.
    pub fn found(&self, plan: &Plan) -> Bits {
        self.all(&plan.node)
    }

    /// Does this one fit?
    pub fn fits(&self, plan: &Plan, e: u32) -> bool {
        self.one(&plan.node, e)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }

    /// The same as [`Look::all`], and no larger than what was found.
    pub(crate) fn set(&self, n: &Node) -> Set {
        match self.quick(n, u64::MAX) {
            Some(l) => Set::of(l, self.disk.len()),
            None => self.all(n).into(),
        }
    }

    // ---- From the lists of a few folders.

    /// So many entries are looked at one by one before it is quicker to go past all of them, which all processors do together.
    fn most(&self) -> usize {
        (self.disk.len() / 60).max(1000)
    }

    /// The entries that fit, in their order, if the lists of a few folders can tell. None: all entries have to be looked at.
    /// `deepest`: nothing that lies deeper matters.
    fn quick(&self, n: &Node, deepest: u64) -> Option<Vec<u32>> {
        if self.elsewhere(n) {
            return Some(vec![]);
        }
        let mut out = match n {
            Node::In(t) => self.walk(&self.ends(t)?, t.steps.len() as u64, deepest)?,
            Node::Path(t) => {
                let ends = self.ends(t)?;
                let mut out = if t.below { self.walk(&ends, t.steps.len() as u64, deepest)? } else { vec![] };
                out.extend(ends.into_iter().filter(|e| self.disk.is_there(*e)));
                out
            }
            Node::Or(l) => {
                let mut out = vec![];
                for n in l {
                    out.extend(self.quick(n, deepest)?);
                }
                out
            }
            // What something is connected with is worked out for all entries at once.
            Node::And(l) if !l.iter().any(connects) => {
                let depth = |n: &Node| if let Node::Key(Key::Depth, m) = n { stretch(Key::Depth, m) } else { None };
                let deepest = l.iter().filter_map(depth).map(|r| r.end.saturating_sub(1)).fold(deepest, u64::min);
                let (k, mut out) = l.iter().enumerate().find_map(|(k, n)| Some((k, self.quick(n, deepest)?)))?;
                // What lies in a folder isn't higher than that, and nobody went deeper.
                let sure = |n: &Node| matches!((&l[k], depth(n)), (Node::In(t), Some(r)) if r.start <= t.steps.len() as u64);
                let mut rest: Vec<&Node> = l.iter().enumerate().filter(|(i, n)| *i != k && !sure(n)).map(|x| x.1).collect();
                rest.sort_by_key(|n| cost(n, self.disk));
                let fits = |e: &u32| !self.stopped() && rest.iter().all(|n| self.one(n, *e));
                if rest.last().is_some_and(|n| cost(n, self.disk) >= 100) {
                    out = together(|| out.into_par_iter().with_min_len(4).filter(fits).collect());
                } else {
                    out.retain(fits);
                }
                out
            }
            _ => return None,
        };
        out.sort_unstable();
        out.dedup();
        Some(out)
    }

    /// Is it about other disks than this one? Then nothing here fits, whatever comes.
    pub(crate) fn elsewhere(&self, n: &Node) -> bool {
        match n {
            Node::Nothing => true,
            Node::In(t) | Node::Path(t) if self.is_rooted(t) => {
                let names = t.steps.iter().map_while(|s| if let Step::Name(n) = s { Some(n) } else { None });
                names.zip(self.way()).any(|(n, e)| !self.named(n, e))
            }
            Node::And(l) => l.iter().any(|n| self.elsewhere(n)),
            Node::Or(l) => l.iter().all(|n| self.elsewhere(n)),
            _ => false,
        }
    }

    /// Can this path only begin at the top of the disk?
    fn is_rooted(&self, t: &PathTest) -> bool {
        // Where disks are called `C:`, nothing else has such a name.
        !t.slow && (t.rooted || t.drive && self.disk.about.root.as_bytes().get(1) == Some(&b':'))
    }

    /// The topmost folder of the index, behind those that it is in itself.
    fn way(&self) -> Vec<u32> {
        let mut l = vec![self.disk.root()];
        while let Some(p) = l.last().and_then(|e| self.disk.parent(*e)) {
            l.push(p);
        }
        l.reverse();
        l
    }

    /// The entries at which a path ends: each of its steps leads from a folder to something in it. None: it can begin anywhere, or
    /// these folders are too full.
    fn ends(&self, t: &PathTest) -> Option<Vec<u32>> {
        if !self.is_rooted(t) {
            return None;
        }
        let (d, way) = (self.disk, self.way());
        let (mut at, mut looked) = (vec![], 0);
        for (i, s) in t.steps.iter().enumerate() {
            let Step::Name(name) = s else { return None };
            let fits = |e: &u32| self.named(name, *e);
            if let Some(e) = way.get(i) {
                at = Some(*e).filter(|e| (i == 0 || !at.is_empty()) && fits(e)).into_iter().collect();
                continue;
            }
            let mut next = vec![];
            for f in at.iter().filter_map(|e| d.folder(*e)) {
                if let Some(n) = name.whole() {
                    next.extend(d.called(f, n).into_iter().filter(fits));
                    continue;
                }
                looked += d.below[f as usize].kids as usize;
                if looked > self.most() {
                    return None;
                }
                next.extend(d.kids_of(f).filter(fits));
            }
            at = next;
        }
        Some(at)
    }

    /// All that lies below these folders; `depth` is how deep what is right in them lies. None: it is too much.
    fn walk(&self, folders: &[u32], depth: u64, deepest: u64) -> Option<Vec<u32>> {
        let d = self.disk;
        // Above the topmost folder, there are no lists.
        if folders.iter().any(|e| !d.is_there(*e)) {
            return None;
        }
        let mut out = vec![];
        let mut open: Vec<(u32, u64)> = folders.iter().filter_map(|e| Some((d.folder(*e)?, depth))).filter(|x| x.1 <= deepest).collect();
        while let Some((f, depth)) = open.pop() {
            if out.len() + d.below[f as usize].kids as usize > self.most() {
                return None;
            }
            for e in d.kids_of(f) {
                out.push(e);
                if depth < deepest {
                    open.extend(d.folder(e).map(|f| (f, depth + 1)));
                }
            }
        }
        Some(out)
    }

    // ---- All at once.

    /// All entries that fit, without those that are gone.
    pub(crate) fn all(&self, n: &Node) -> Bits {
        let mut b = self.bulk(n, None);
        self.drop_gone(&mut b);
        b
    }

    fn drop_gone(&self, b: &mut Bits) {
        let n = self.disk.base.len();
        b.words_mut().iter_mut().zip(self.disk.base.gone.words()).for_each(|(a, g)| *a &= !g);
        self.disk.new.gone.iter().for_each(|i| b.clear(n as u32 + i));
    }

    /// Sets the bits of all entries whose names `f` tells. It gets some names to look through at a time.
    fn by_names(&self, f: impl Fn(&Names, Range<usize>, &mut dyn FnMut(usize)) + Sync) -> Bits {
        let (base, new) = (&self.disk.base, &self.disk.new);
        let mut out = Bits::none(self.disk.len());
        let n = base.len();
        let words = n.div_ceil(64);
        let some = |(c, w): (usize, &mut [u64])| {
            if self.stopped() {
                return;
            }
            let (a, b) = (c * CHUNK, (c * CHUNK + CHUNK).min(n));
            let names = base.name(a as u32)..base.name(b as u32 - 1) + 1;
            f(&base.names, names, &mut |k| set_run(w, a, (base.first[k] as usize).max(a), (base.first[k + 1] as usize).min(b)));
        };
        together(|| out.words_mut()[..words].par_chunks_mut(CHUNK / 64).enumerate().for_each(some));
        if new.len() > 0 {
            f(&new.names, 0..new.names.len(), &mut |k| out.set((n + k) as u32));
        }
        out
    }

    /// Sets the bits of the entries that `f` says yes to.
    fn by_entries(&self, f: impl Fn(&Part, usize) -> bool + Sync) -> Bits {
        let (base, new) = (&self.disk.base, &self.disk.new);
        let mut out = Bits::none(self.disk.len());
        let n = base.len();
        let some = |(c, w): (usize, &mut [u64])| {
            if self.stopped() {
                return;
            }
            for (k, w) in w.iter_mut().enumerate() {
                let a = c * CHUNK + k * 64;
                for i in a..(a + 64).min(n) {
                    *w |= u64::from(f(base, i)) << (i - a);
                }
            }
        };
        together(|| out.words_mut()[..n.div_ceil(64)].par_chunks_mut(CHUNK / 64).enumerate().for_each(some));
        (0..new.len()).filter(|i| f(new, *i)).for_each(|i| out.set((n + i) as u32));
        out
    }

    /// Tries only those in `among`, one by one.
    fn by_one(&self, n: &Node, among: &Bits) -> Bits {
        let some = |(i, w): (usize, &u64)| {
            if *w == 0 || self.stopped() { 0 } else { Ones(*w).fold(0u64, |out, b| out | u64::from(self.one(n, i as u32 * 64 + b)) << b) }
        };
        Bits::from_words(together(|| among.words().par_iter().with_min_len(4).enumerate().map(some).collect()), among.len())
    }

    /// `among`: only these matter. What is said about others can be wrong, as can what is said about those that are gone.
    fn bulk(&self, n: &Node, among: Option<&Bits>) -> Bits {
        let d = self.disk;
        let len = d.len();
        if let Some(a) = among {
            let c = cost(n, d);
            // A look at one entry takes as long as going past a few hundred of them.
            if c > 0 && c < 100_000 && !matches!(n, Node::Near(..)) && a.count() < len / 2000 * (c as usize).min(100) + 16 {
                return self.by_one(n, a);
            }
        }
        match n {
            Node::All => Bits::all(len),
            Node::Nothing => Bits::none(len),
            Node::Known(b) => b.clone(),
            Node::And(l) => {
                let mut l: Vec<&Node> = l.iter().collect();
                l.sort_by_key(|n| cost(n, d));
                let mut out: Option<Bits> = None;
                for n in l {
                    let b = self.bulk(n, out.as_ref().or(among));
                    match &mut out {
                        None => out = Some(b),
                        Some(o) => o.and(&b),
                    }
                    if self.stopped() || out.as_ref().is_some_and(Bits::is_empty) {
                        break;
                    }
                }
                out.unwrap_or_else(|| Bits::all(len))
            }
            Node::Or(l) => {
                let mut out = Bits::none(len);
                l.iter().for_each(|n| out.or(&self.bulk(n, among)));
                out
            }
            Node::Not(n) => {
                let mut b = self.bulk(n, among);
                b.flip();
                b
            }
            Node::Name(t) => match &t.find {
                Some(_) => self.by_names(|names, r, hit| scan(names, r, t, hit)),
                None => self.by_names(|names, r, hit| r.filter(|i| t.fits(names, *i)).for_each(hit)),
            },
            Node::Ext(set) => {
                let mut b = self.by_names(|names, r, hit| r.filter(|i| d.extension(names.folded(*i)).is_some_and(|e| set.contains(e))).for_each(hit));
                self.drop_folders(&mut b);
                b
            }
            Node::Is(a) => self.by_entries(|p, i| p.attr[i] & a != 0),
            Node::File => self.by_entries(|p, i| p.attr[i] & attr::FOLDER == 0),
            Node::Empty => {
                let mut b = self.by_entries(|p, i| p.size[i] == 0);
                self.folders(&mut b, |f| d.below[f].kids == 0);
                b
            }
            Node::Key(k, m) => self.key(*k, m, among, n),
            Node::Path(t) => self.path(t, among, n),
            Node::In(t) => {
                let dirs = self.folders_that(t);
                let below = self.below(&dirs);
                self.by_entries(|p, i| p.parent[i] != NONE && below.get(p.parent[i]))
            }
            Node::Near(r, of, q) => {
                let mut b = self.near(*r, of);
                if let Some(o) = self.others.near(d, *r, q) {
                    b.or(&o);
                }
                b
            }
            Node::Formula(_) | Node::Content(_) => {
                let mut a = among.cloned().unwrap_or_else(|| Bits::all(len));
                self.drop_gone(&mut a);
                if matches!(n, Node::Content(_)) {
                    self.drop_folders(&mut a);
                }
                self.by_one(n, &a)
            }
            Node::Other(q) => self.others.all(d, q),
        }
    }

    /// Asks `f` for each folder, by its number, and sets its bit to the answer.
    fn folders(&self, b: &mut Bits, f: impl Fn(usize) -> bool) {
        for (n, e) in self.disk.dirs.iter().enumerate().filter(|x| *x.1 != NONE) {
            b.put(*e, f(n));
        }
    }

    fn drop_folders(&self, b: &mut Bits) {
        self.disk.dirs.iter().filter(|e| **e != NONE).for_each(|e| b.clear(*e));
    }

    fn key(&self, k: Key, m: &Matcher, among: Option<&Bits>, n: &Node) -> Bits {
        let d = self.disk;
        let nothing = m.matches_nothing();
        let r = stretch(k, m);
        match (k, r) {
            (Key::Size, Some(r)) => {
                let small = |x: u64| x.min(NONE as u64) as u32;
                let (a, b) = (small(r.start), small(r.end));
                let mut out = self.by_entries(|p, i| a <= p.size[i] && p.size[i] < b);
                // Sizes that don't fit into the list, and folders, whose size is what is below them.
                let base = d.base.len() as u32;
                for (p, from) in [(&d.base, 0), (&d.new, base)] {
                    p.big.iter().for_each(|(i, s)| out.put(from + i, r.contains(s)));
                }
                self.folders(&mut out, |f| r.contains(&d.below[f].size));
                out
            }
            (Key::Modified | Key::Created, _) if nothing => self.by_entries(|p, i| (if k == Key::Modified { p.time[i] } else { p.made[i] }) == 0),
            (Key::Modified, Some(r)) => self.by_entries(|p, i| r.contains(&(p.time[i] as u64))),
            (Key::Created, Some(r)) => self.by_entries(|p, i| r.contains(&(p.made[i] as u64))),
            (Key::Children, r) => {
                let mut out = if nothing { Bits::all(d.len()) } else { Bits::none(d.len()) };
                self.folders(&mut out, |f| match &r {
                    Some(r) => r.contains(&(d.below[f].kids as u64)),
                    None => m.matches(&Value::Number(d.below[f].kids as f64)),
                });
                out
            }
            (Key::Depth, Some(r)) => {
                let depth = self.depths();
                self.by_entries(|p, i| r.contains(&if p.parent[i] == NONE { 0 } else { depth[p.parent[i] as usize] as u64 + 1 }))
            }
            (Key::Length, Some(r)) => self.by_names(|names, l, hit| {
                l.filter(|i| {
                    // As many characters as there are bytes that begin one.
                    let count = |b: &[u8]| b.iter().filter(|b| **b & 0xC0 != 0x80).count();
                    let n = if names.odd.is_empty() || names.odd.binary_search(&(*i as u32)).is_err() {
                        count(names.folded(*i))
                    } else {
                        names.say(*i).chars().count()
                    };
                    r.contains(&(n as u64))
                })
                .for_each(hit)
            }),
            (Key::Ext, None) if !nothing => {
                let mut b = self.by_names(|names, r, hit| {
                    // The names stand in their order, so the same extension comes again and again: remember the answers.
                    let mut known: rustc_hash::FxHashMap<Box<[u8]>, bool> = Default::default();
                    r.filter(|i| {
                        let n = names.exact(*i);
                        d.extension(&n).is_some_and(|e| {
                            if let Some(k) = known.get(e) {
                                return *k;
                            }
                            let yes = m.matches(&Value::Text(String::from_utf8_lossy(e).into_owned()));
                            known.insert(e.into(), yes);
                            yes
                        })
                    })
                    .for_each(hit)
                });
                self.drop_folders(&mut b);
                b
            }
            (Key::ParentName, _) if !nothing => {
                let mut dirs = Bits::none(d.dirs.len());
                let yes: Vec<bool> = together(|| d.dirs.par_iter().map(|e| *e != NONE && m.matches(&Value::Text(d.name(*e).into_owned()))).collect());
                yes.iter().enumerate().filter(|x| *x.1).for_each(|x| dirs.set(x.0 as u32));
                self.by_entries(|p, i| p.parent[i] != NONE && dirs.get(p.parent[i]))
            }
            _ => {
                let mut a = among.cloned().unwrap_or_else(|| Bits::all(d.len()));
                self.drop_gone(&mut a);
                self.by_one(n, &a)
            }
        }
    }

    /// How many folders each folder is in, by its number.
    fn depths(&self) -> Vec<u32> {
        let d = self.disk;
        let mut out = vec![NONE; d.dirs.len()];
        let mut way = vec![];
        for n in 0..d.dirs.len() as u32 {
            let mut at = n;
            let mut depth = loop {
                if at == NONE || out[at as usize] != NONE {
                    break if at == NONE { 0 } else { out[at as usize] + 1 };
                }
                if d.dirs[at as usize] == NONE {
                    break 0;
                }
                way.push(at);
                at = self.up(at);
            };
            for x in way.drain(..).rev() {
                out[x as usize] = depth;
                depth += 1;
            }
        }
        out
    }

    /// The number of the folder that a folder is in.
    #[inline]
    fn up(&self, folder: u32) -> u32 {
        let e = self.disk.dirs[folder as usize];
        if e == NONE {
            return NONE;
        }
        let (p, i) = self.disk.part(e);
        p.parent[i as usize]
    }

    /// These folders, and all folders below them.
    fn below(&self, dirs: &Bits) -> Bits {
        if dirs.is_empty() {
            return dirs.clone();
        }
        // Each folder is walked up from until one is known: 1 no, 2 yes.
        let mut known = vec![0u8; self.disk.dirs.len()];
        dirs.iter().for_each(|d| known[d as usize] = 2);
        let mut out = Bits::none(dirs.len());
        for n in 0..known.len() as u32 {
            let mut at = n;
            while at != NONE && known[at as usize] == 0 {
                at = self.up(at);
            }
            let yes = if at == NONE { 1 } else { known[at as usize] };
            let mut at = n;
            while at != NONE && known[at as usize] == 0 {
                known[at as usize] = yes;
                at = self.up(at);
            }
            if known[n as usize] == 2 {
                out.set(n);
            }
        }
        out
    }

    /// The numbers of the folders among these entries.
    fn numbers(&self, b: &Bits) -> Bits {
        let mut out = Bits::none(self.disk.dirs.len());
        for (n, e) in self.disk.dirs.iter().enumerate() {
            if *e != NONE && b.get(*e) {
                out.set(n as u32);
            }
        }
        out
    }

    /// The folders whose whole path fits, by their numbers.
    fn folders_that(&self, t: &PathTest) -> Bits {
        if !t.slow {
            let b = self.steps(t);
            return self.numbers(&b);
        }
        let d = self.disk;
        let mut out = Bits::none(d.dirs.len());
        let yes: Vec<bool> = together(|| d.dirs.par_iter().map(|e| *e != NONE && !self.stopped() && t.fits(&d.plain_path(*e))).collect());
        yes.iter().enumerate().filter(|x| *x.1).for_each(|x| out.set(x.0 as u32));
        out
    }

    fn path(&self, t: &PathTest, among: Option<&Bits>, n: &Node) -> Bits {
        if t.slow {
            let mut a = among.cloned().unwrap_or_else(|| Bits::all(self.disk.len()));
            self.drop_gone(&mut a);
            return self.by_one(n, &a);
        }
        let mut out = self.steps(t);
        if t.below {
            let below = self.below(&self.numbers(&out));
            out.or(&self.by_entries(|p, i| p.parent[i] != NONE && below.get(p.parent[i])));
        }
        out
    }

    /// Goes through the parts of the path from the first to the last. After each step, `at` holds the entries at which
    /// the parts so far can end.
    fn steps(&self, t: &PathTest) -> Bits {
        let d = self.disk;
        let mut at: Option<Bits> = None;
        // Before the first part: a path that starts at the root can only start there.
        let mut open = false;
        for s in &t.steps {
            match s {
                Step::Deep => match &mut at {
                    None => open = true,
                    Some(b) => {
                        let below = self.below(&self.numbers(b));
                        b.or(&self.by_entries(|p, i| p.parent[i] != NONE && below.get(p.parent[i])));
                    }
                },
                Step::Name(name) => {
                    let mut b = if name.test_is_all() { Bits::all(d.len()) } else { self.bulk_name(name) };
                    match &at {
                        None if t.rooted && !open => {
                            let top = self.by_entries(|p, i| p.parent[i] == NONE);
                            b.and(&top);
                        }
                        None => {}
                        Some(before) => {
                            let dirs = self.numbers(before);
                            b.and(&self.by_entries(|p, i| p.parent[i] != NONE && dirs.get(p.parent[i])));
                        }
                    }
                    at = Some(b);
                }
            }
        }
        at.unwrap_or_else(|| Bits::all(d.len()))
    }

    fn bulk_name(&self, t: &NameTest) -> Bits {
        match &t.find {
            Some(_) => self.by_names(|names, r, hit| scan(names, r, t, hit)),
            None => self.by_names(|names, r, hit| r.filter(|i| t.fits(names, *i)).for_each(hit)),
        }
    }

    fn near(&self, r: Relation, of: &Node) -> Bits {
        let d = self.disk;
        let of = self.all(of);
        let mut parents = Bits::none(d.dirs.len());
        let mark_parents = |out: &mut Bits| {
            for e in of.iter() {
                let (p, i) = d.part(e);
                if p.parent[i as usize] != NONE {
                    out.set(p.parent[i as usize]);
                }
            }
        };
        let entries = |dirs: &Bits| {
            let mut out = Bits::none(d.len());
            dirs.iter().map(|n| d.dirs[n as usize]).filter(|e| *e != NONE).for_each(|e| out.set(e));
            out
        };
        match r {
            Relation::Parent => {
                let dirs = self.numbers(&of);
                self.by_entries(|p, i| p.parent[i] != NONE && dirs.get(p.parent[i]))
            }
            Relation::Child => {
                mark_parents(&mut parents);
                entries(&parents)
            }
            Relation::Sibling => {
                // In the same folder as another one that fits.
                let mut n = vec![0u8; d.dirs.len()];
                for e in of.iter() {
                    let (p, i) = d.part(e);
                    if p.parent[i as usize] != NONE {
                        let k = &mut n[p.parent[i as usize] as usize];
                        *k = (*k + 1).min(2);
                    }
                }
                let base = d.base.len() as u32;
                let one = |p: &Part, i: usize| {
                    let e = i as u32 + if std::ptr::eq(p, &d.base) { 0 } else { base };
                    p.parent[i] != NONE && n[p.parent[i] as usize] > u8::from(of.get(e))
                };
                self.by_entries(one)
            }
            Relation::Relative => {
                let mut out = self.near_of(Relation::Parent, &of);
                out.or(&self.near_of(Relation::Child, &of));
                out.or(&self.near_of(Relation::Sibling, &of));
                out
            }
            Relation::Ancestor => {
                let below = self.below(&self.numbers(&of));
                self.by_entries(|p, i| p.parent[i] != NONE && below.get(p.parent[i]))
            }
            Relation::Descendant => {
                mark_parents(&mut parents);
                let mut all = parents.clone();
                for n in parents.iter() {
                    let mut at = self.up(n);
                    while at != NONE && !all.get(at) {
                        all.set(at);
                        at = self.up(at);
                    }
                }
                entries(&all)
            }
        }
    }

    fn near_of(&self, r: Relation, of: &Bits) -> Bits {
        self.near(r, &Node::Known(of.clone()))
    }

    /// Does this entry fit?
    pub(crate) fn one(&self, n: &Node, e: u32) -> bool {
        let d = self.disk;
        match n {
            Node::All => true,
            Node::Nothing => false,
            Node::Known(b) => b.get(e),
            Node::And(l) => l.iter().all(|n| self.one(n, e)),
            Node::Or(l) => l.iter().any(|n| self.one(n, e)),
            Node::Not(n) => !self.one(n, e),
            Node::Name(t) => self.named(t, e),
            Node::Path(t) => t.fits(&d.plain_path(e)),
            Node::In(t) => {
                let mut at = d.parent(e);
                while let Some(p) = at {
                    if t.fits(&d.plain_path(p)) {
                        return true;
                    }
                    at = d.parent(p);
                }
                false
            }
            Node::Ext(set) => !d.is_folder(e) && d.extension(d.folded(e)).is_some_and(|x| set.contains(x)),
            Node::Is(a) => d.attr(e) & a != 0,
            Node::File => !d.is_folder(e),
            Node::Empty => match d.folder(e) {
                Some(n) => d.below[n as usize].kids == 0,
                None => d.size(e) == 0,
            },
            Node::Key(k, m) => match d.value(*k, e) {
                Some(v) => m.matches(&v),
                None => m.matches_nothing(),
            },
            Node::Near(r, of, q) => self.one_near(*r, of, e) || self.others.near(d, *r, q).is_some_and(|b| b.get(e)),
            Node::Formula(f) => f.run(&Own(d, e), self.now).is_true(),
            Node::Content(t) => !d.is_folder(e) && self.content(e, t),
            Node::Other(q) => self.others.one(d, e, q),
        }
    }

    fn named(&self, t: &NameTest, e: u32) -> bool {
        let (p, i) = self.disk.part(e);
        let (names, k) = (&p.names, p.name(i));
        match &t.find {
            // With the 0 bytes around the name, as in the whole text.
            Some((f, _)) => f.find(&names.text[names.at[k] as usize - 1..names.at[k + 1] as usize]).is_some() && t.fits(names, k),
            None => t.fits(names, k),
        }
    }

    fn one_near(&self, r: Relation, of: &Node, e: u32) -> bool {
        let d = self.disk;
        let fits = |x: u32| d.is_there(x) && self.one(of, x);
        match r {
            Relation::Parent => d.parent(e).is_some_and(fits),
            Relation::Child => d.folder(e).is_some_and(|n| d.kids_of(n).any(fits)),
            Relation::Sibling => d.parent(e).and_then(|p| d.folder(p)).is_some_and(|n| d.kids_of(n).any(|x| x != e && fits(x))),
            Relation::Relative => [Relation::Parent, Relation::Child, Relation::Sibling].iter().any(|r| self.one_near(*r, of, e)),
            Relation::Ancestor => {
                let mut at = d.parent(e);
                while let Some(p) = at {
                    if fits(p) {
                        return true;
                    }
                    at = d.parent(p);
                }
                false
            }
            Relation::Descendant => {
                let mut open: Vec<u32> = d.folder(e).into_iter().collect();
                while let Some(n) = open.pop() {
                    for k in d.kids_of(n) {
                        if fits(k) {
                            return true;
                        }
                        open.extend(d.folder(k));
                    }
                }
                false
            }
        }
    }

    /// Is the text in the file? Files that would have to be downloaded, or that are very large, are left out.
    fn content(&self, e: u32, t: &umodo_formats::query::TextMatcher) -> bool {
        const MOST: u64 = 256 << 20;
        let d = self.disk;
        if d.attr(e) & attr::OFFLINE != 0 || d.size(e) > MOST {
            return false;
        }
        let Ok(b) = std::fs::read(d.os_path(e)) else { return false };
        // A 0 byte in the beginning: no text, unless it is UTF-16.
        let wide = b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]);
        if !wide && memchr::memchr(0, &b[..b.len().min(8000)]).is_some() {
            return false;
        }
        match umodo_formats::disk::decode(&b) {
            Ok(s) => t.matches(&s),
            Err(_) => t.matches(&String::from_utf8_lossy(&b)),
        }
    }
}

/// Looks through the packed text of some names.
fn scan(names: &Names, r: Range<usize>, t: &NameTest, hit: &mut dyn FnMut(usize)) {
    let Some((find, zeros)) = &t.find else { return };
    if r.is_empty() {
        return;
    }
    // From the 0 before the first name to the 0 behind the last one.
    let from = names.at[r.start] as usize - 1;
    let text = &names.text[from..names.at[r.end] as usize];
    let (mut p, mut k) = (0, r.start);
    while let Some(i) = find.find(&text[p..]) {
        k = names.of((from + p + i + zeros) as u32, k);
        if t.fits(names, k) {
            hit(k);
        }
        k += 1;
        if k >= r.end {
            break;
        }
        // On from the 0 before the next name.
        p = names.at[k] as usize - 1 - from;
    }
}
