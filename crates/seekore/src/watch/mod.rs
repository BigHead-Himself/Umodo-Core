//! Keeping the index right while files change.
//!
//! Every system has its own way to tell of changes, and all of them can come late, twice, in another order, or say less
//! than one would like. So what they say is never taken as it is: a report only means "look at this name in this folder
//! again", and what is there then goes into the index. Only that something was moved is believed, because a folder with
//! all its contents would have to be read again otherwise.

use crate::build::Batch;
use crate::disk::{Disk, Meta, NONE, attr};
use crate::live::Changed;
use crate::scan::{Options, Progress, Walked, by_folders, scan, walk};
use crate::sys::{Dir, Look, look};
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(any(target_os = "linux", target_os = "android"), path = "linux.rs")]
#[cfg_attr(any(target_os = "macos", target_os = "ios"), path = "apple.rs")]
#[cfg_attr(not(any(windows, target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios")), path = "other.rs")]
mod here;

/// What has happened to an index.
#[derive(Clone, Debug)]
pub enum News {
    /// These entries came, went or are different.
    Changed(Arc<Changed>),
    /// Entries have other numbers now, though nothing else may have changed: search again.
    Again,
    /// It is being read, is up to date, or can't be read.
    State(State),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Being read; what was known before can be searched meanwhile.
    Reading,
    /// Up to date, and kept so.
    Ready,
    /// The disk isn't there, or can't be read. What was known of it can still be searched.
    Away(String),
}

type Tell = dyn Fn(&Kept, &News) + Send + Sync;

/// An index that is kept up to date by a thread of its own.
pub struct Kept {
    pub root: String,
    pub options: Options,
    /// Where the index is kept while the program doesn't run.
    pub file: Option<PathBuf>,
    pub progress: Progress,
    disk: RwLock<Disk>,
    state: Mutex<State>,
    news: Condvar,
    /// How many times a look at all changes was finished.
    round: AtomicU64,
    /// Read everything again.
    again: AtomicBool,
    stop: here::Stop,
    tell: Box<Tell>,
}

/// Stops keeping it when it goes.
pub struct Keeper {
    pub kept: Arc<Kept>,
    thread: Option<JoinHandle<()>>,
}

impl Keeper {
    /// Begins to index `root`, and to keep the index up to date.
    pub fn start(root: &str, options: Options, file: Option<PathBuf>, tell: impl Fn(&Kept, &News) + Send + Sync + 'static) -> Result<Keeper, String> {
        let kept = Arc::new(Kept {
            root: root.into(),
            options,
            file,
            progress: Default::default(),
            disk: RwLock::new(nothing(root)),
            state: Mutex::new(State::Reading),
            news: Condvar::new(),
            round: AtomicU64::new(0),
            again: AtomicBool::new(false),
            stop: here::Stop::new().map_err(|e| format!("{root} can't be watched: {e}"))?,
            tell: Box::new(tell),
        });
        let k = kept.clone();
        let thread = std::thread::Builder::new().name("seekore-watch".into()).spawn(move || k.run()).map_err(|e| e.to_string())?;
        Ok(Keeper { kept, thread: Some(thread) })
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.kept.progress.stop.store(true, Relaxed);
        self.kept.stop.now();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// An index with nothing but its root.
fn nothing(root: &str) -> Disk {
    crate::build::build(crate::disk::About { root: root.into(), ..Default::default() }, 1, Meta { attr: attr::FOLDER, ..Default::default() }, crate::build::Numbers::Any, vec![])
}

impl Kept {
    pub fn disk(&self) -> RwLockReadGuard<'_, Disk> {
        self.disk.read().unwrap_or_else(|e| e.into_inner())
    }

    fn change(&self) -> RwLockWriteGuard<'_, Disk> {
        self.disk.write().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_state(&self, s: State) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = s.clone();
        self.news.notify_all();
        (self.tell)(self, &News::State(s));
    }

    /// Waits until it is up to date for the first time, or can't be.
    pub fn wait(&self, most: Duration) -> State {
        let l = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.news.wait_timeout_while(l, most, |s| *s == State::Reading).unwrap_or_else(|e| e.into_inner()).0.clone()
    }

    /// Reads the whole disk again.
    pub fn read_again(&self) {
        self.again.store(true, Relaxed);
        self.stop.wake();
    }

    fn stopping(&self) -> bool {
        self.progress.stop.load(Relaxed)
    }

    /// Another index in the place of this one.
    fn put(&self, d: Disk) {
        *self.change() = d;
        self.save();
        (self.tell)(self, &News::Again);
    }

    fn save(&self) {
        if let Some(f) = &self.file {
            // It can always be read again, so nobody has to know that it couldn't be kept.
            let _ = self.disk().save(f);
        }
    }

    fn say(&self, c: Changed) {
        self.round.fetch_add(1, Relaxed);
        if !c.is_empty() {
            (self.tell)(self, &News::Changed(Arc::new(c)));
        }
    }

    fn run(&self) {
        // What was known the last time can be searched at once.
        if let Some(d) = self.file.as_ref().and_then(|f| Disk::load(f).ok()).filter(|d| d.about.root == self.root) {
            *self.change() = d;
            (self.tell)(self, &News::Again);
        }
        while !self.stopping() {
            self.set_state(State::Reading);
            self.again.store(false, Relaxed);
            // Comes back when it has to stop, when too much has happened at once, or when the disk is gone.
            if let Err(e) = here::keep(self) {
                if self.stopping() {
                    break;
                }
                self.set_state(State::Away(e));
                self.stop.wait(Duration::from_secs(5));
            }
        }
        if self.state() == State::Ready || self.disk().untidy() > 0 {
            self.save();
        }
    }

    /// Reads all of it, with `each` called for every folder before it is read.
    #[allow(dead_code)]
    fn read_all(&self, each: &(dyn Fn(&Dir, u32) + Sync)) -> Result<Walked, String> {
        self.progress.entries.store(0, Relaxed);
        self.progress.closed.store(0, Relaxed);
        by_folders(&self.root, &self.options, &self.progress, each)
    }

    #[allow(dead_code)]
    fn read_best(&self) -> Result<Disk, String> {
        self.progress.entries.store(0, Relaxed);
        self.progress.closed.store(0, Relaxed);
        scan(&self.root, &self.options, &self.progress)
    }

    /// Sorts the changes in, if there are many. `numbers` holds folder numbers, which change with it.
    fn tidy(&self, quiet: bool, numbers: impl FnOnce(&[u32])) {
        let (n, all) = {
            let d = self.disk();
            (d.untidy(), d.len())
        };
        // Searching new ones is slower, and gone ones take room; but sorting takes a second for some million files.
        if n < 1000 || n < if quiet { all / 50 } else { all / 5 } {
            return;
        }
        let (d, to) = self.disk().tidy();
        *self.change() = d;
        numbers(&to);
        (self.tell)(self, &News::Again);
    }
}

/// Reports on their way into the index.
///
/// By the time that a report is read, the disk may be further on: the folder that it is about can have another name
/// already, which will only be reported next. So for each folder it is checked that it is still where the index has it.
/// If it isn't, the report waits until the index has caught up.
struct Round<'a> {
    kept: &'a Kept,
    looks: Vec<(u32, Vec<u8>)>,
    known: FxHashSet<(u32, Vec<u8>)>,
    /// What has to wait: a name in a folder, or a whole folder that has to be read.
    later: Vec<(u32, Option<Vec<u8>>, Instant)>,
    out: Changed,
    /// Called for each folder that comes new, before it is read, with the number that it has in the walk.
    each: &'a (dyn Fn(&Dir, u32) + Sync),
    /// What `each` was told, with the numbers of the index.
    folders: Vec<(u32, u32)>,
    /// Names can come with other capitals than on the disk.
    any_case: bool,
    /// What a folder says about its files can be old: ask them.
    exact: bool,
    /// Files are known by their numbers on this disk.
    numbers: bool,
}

/// So long something may wait before everything is read again.
const PATIENCE: Duration = Duration::from_secs(10);

impl<'a> Round<'a> {
    fn new(kept: &'a Kept, each: &'a (dyn Fn(&Dir, u32) + Sync)) -> Round<'a> {
        Round { kept, looks: vec![], known: Default::default(), later: vec![], out: Default::default(), each, folders: vec![], any_case: false, exact: false, numbers: cfg!(unix) }
    }

    /// Something about this name may be different. `folder` is the folder's number.
    fn look(&mut self, folder: u32, name: &[u8]) {
        if self.known.insert((folder, name.to_vec())) {
            self.looks.push((folder, name.to_vec()));
        }
    }

    /// It was moved from one place to another.
    fn moved(&mut self, from: (u32, &[u8]), to: (u32, &[u8])) {
        let mut d = self.kept.change();
        let there = |d: &Disk, n: u32| d.dirs.get(n as usize).copied().filter(|e| *e != NONE);
        if let (Some(_), Some(t)) = (there(&d, from.0), there(&d, to.0)) {
            if let Some(e) = d.kid(from.0, from.1) {
                d.rename(e, t, to.1, &mut self.out);
            }
        }
        drop(d);
        self.look(from.0, from.1);
        self.look(to.0, to.1);
    }

    /// Looks at everything that was reported, also at what had to wait, and tells what is different.
    fn finish(&mut self) {
        let old: FxHashMap<(u32, Option<Vec<u8>>), Instant> = std::mem::take(&mut self.later).into_iter().map(|(n, name, since)| ((n, name), since)).collect();
        if old.values().any(|t| t.elapsed() > PATIENCE) {
            // Nobody has reported what became of a folder.
            self.kept.again.store(true, Relaxed);
        }
        for (n, name) in old.keys() {
            match name {
                Some(name) => self.look(*n, name),
                None => self.read(*n),
            }
        }
        self.flush();
        for l in &mut self.later {
            if let Some(t) = old.get(&(l.0, l.1.clone())) {
                l.2 = *t;
            }
        }
        if !self.out.is_empty() {
            self.kept.say(std::mem::take(&mut self.out));
        }
    }

    /// Looks at what was reported so far.
    fn flush(&mut self) {
        for _ in 0..50 {
            if self.looks.is_empty() || self.kept.stopping() {
                break;
            }
            self.known.clear();
            let looks = std::mem::take(&mut self.looks);
            // Where the folders are, as far as is known, and their numbers on the disk.
            let mut at: FxHashMap<u32, (Vec<u8>, u32, bool)> = FxHashMap::default();
            {
                let d = self.kept.disk();
                for (n, _) in &looks {
                    if let Some(e) = d.dirs.get(*n as usize).filter(|e| **e != NONE && !at.contains_key(n)) {
                        at.insert(*n, (d.path_bytes(*e), if self.numbers { d.id(*e) } else { 0 }, false));
                    }
                }
            }
            let seen: Vec<Option<Look>> = looks.iter().map(|(n, name)| at.get(n).map(|f| look(&crate::join(&f.0, name)))).collect();
            // Was that really there?
            for f in at.values_mut() {
                f.2 = match look(&f.0) {
                    Look::There(m, _) => m.attr & attr::FOLDER != 0 && (f.1 == 0 || m.id == f.1),
                    Look::Closed => true,
                    Look::Gone => false,
                };
            }
            let (mut fresh, mut twins) = (vec![], FxHashSet::default());
            let mut d = self.kept.change();
            for ((n, name), l) in looks.into_iter().zip(seen) {
                let (Some(l), Some(f)) = (l, at.get(&n)) else { continue };
                let e = d.dirs[n as usize];
                if e == NONE {
                    continue;
                }
                if !f.2 {
                    self.later.push((n, Some(name), Instant::now()));
                    continue;
                }
                let old = d.kid(n, &name).or_else(|| if self.any_case { d.other_case(n, &name) } else { None });
                match l {
                    Look::There(m, more) if m.attr & attr::FOLDER == 0 || !self.kept.options.skips(&crate::join(&f.0, &name)) => {
                        let same = old.filter(|o| d.is_folder(*o) == (m.attr & attr::FOLDER != 0) && !(self.numbers && d.is_folder(*o) && d.id(*o) != m.id));
                        if let Some(o) = same {
                            d.change(o, m, &mut self.out);
                            if self.numbers {
                                d.set_id(o, m.id);
                            }
                        } else {
                            // Also if another folder has taken its place.
                            if let Some(o) = old {
                                d.remove(o, &mut self.out);
                            }
                            if let Some(e) = d.put(e, &name, m, &mut self.out) {
                                if m.attr & (attr::FOLDER | attr::LINK) == attr::FOLDER {
                                    fresh.push(d.folder(e).unwrap_or(NONE));
                                }
                            }
                        }
                        if more && m.attr & attr::FOLDER == 0 {
                            twins.insert(m.id);
                        }
                    }
                    Look::There(..) | Look::Gone => {
                        if let Some(o) = old {
                            d.remove(o, &mut self.out);
                        }
                    }
                    Look::Closed => {}
                }
            }
            // The other names of a file have changed with it, and nobody says so.
            let others = if twins.is_empty() || !self.numbers { vec![] } else { d.named(&twins) };
            drop(d);
            let now: Vec<(u32, Look)> = others.into_iter().map(|(e, p)| (e, look(&p))).collect();
            if !now.is_empty() {
                let mut d = self.kept.change();
                now.into_iter().for_each(|(e, l)| if let Look::There(m, _) = l { d.change(e, m, &mut self.out) });
            }
            // What was put into a new folder before anybody watched it.
            fresh.into_iter().for_each(|n| self.read(n));
        }
    }

    /// Reads a folder with everything below it, and puts what is different into the index.
    fn read(&mut self, folder: u32) {
        let at = |k: &Kept| {
            let d = k.disk();
            d.dirs.get(folder as usize).copied().filter(|e| *e != NONE).map(|e| (d.path_bytes(e), if self.numbers { d.id(e) } else { 0 }))
        };
        // It is gone, with everything that was in it.
        let Some((path, id)) = at(self.kept) else { return };
        let dir = match Dir::open(&path) {
            Ok(d) if id == 0 || d.meta().id == id => d,
            Err(crate::sys::Fail::Closed) => return,
            _ => {
                self.later.push((folder, None, Instant::now()));
                return;
            }
        };
        let (batches, missed) = walk(dir, 1, &self.kept.options, &Progress::default(), self.each);
        let mut d = self.kept.change();
        let Some(e) = d.dirs.get(folder as usize).copied().filter(|e| *e != NONE) else { return };
        let from = (self.out.came.len(), self.out.other.len(), self.folders.len());
        d.merge(e, 1, &batches, &mut self.out, &mut self.folders);
        self.miss(&missed, from.2);
        if self.exact {
            drop(d);
            let d = self.kept.disk();
            let new: Vec<(u32, Vec<u8>)> = self.out.came[from.0..].iter().chain(&self.out.other[from.1..]).filter(|e| d.is_there(**e) && !d.is_folder(**e)).map(|e| (*e, d.path_bytes(*e))).collect();
            drop(d);
            for l in new.chunks(1000) {
                let now: Vec<Look> = l.iter().map(|x| look(&x.1)).collect();
                let mut d = self.kept.change();
                for (x, n) in l.iter().zip(now) {
                    if let Look::There(m, _) = n {
                        d.change(x.0, m, &mut self.out);
                    }
                }
            }
        }
    }

    /// Folders that weren't where they should be when their turn came: they are gone, or something above them was
    /// moved. `from`: their numbers stand in `folders` from there on.
    fn miss(&mut self, missed: &[u32], from: usize) {
        if missed.is_empty() {
            return;
        }
        let of: FxHashMap<u32, u32> = self.folders[from..].iter().copied().collect();
        self.later.extend(missed.iter().filter_map(|m| of.get(m)).map(|n| (*n, None, Instant::now())));
    }

    /// Something waits.
    fn waits(&self) -> bool {
        !self.later.is_empty()
    }

    /// All folders have new numbers.
    fn renumber(&mut self, to: &[u32]) {
        self.later.iter_mut().for_each(|l| l.0 = to.get(l.0 as usize).copied().unwrap_or(NONE));
        self.later.retain(|l| l.0 != NONE);
    }
}

impl Disk {
    /// A name that only differs in capitals.
    pub(crate) fn other_case(&self, folder: u32, name: &[u8]) -> Option<u32> {
        let mut one = crate::names::Names::new();
        one.push(name);
        self.kids_of(folder).find(|e| self.folded(*e) == one.folded(0))
    }

    /// All entries that are one of these files, with their paths.
    fn named(&self, ids: &FxHashSet<u32>) -> Vec<(u32, Vec<u8>)> {
        match &self.ids {
            crate::disk::Ids::ByEntry(v) => v.iter().enumerate().filter(|(e, i)| ids.contains(i) && self.is_there(*e as u32) && !self.is_folder(*e as u32)).map(|(e, _)| (e as u32, self.path_bytes(e as u32))).collect(),
            _ => ids.iter().flat_map(|i| self.by_id(*i)).map(|e| (e, self.path_bytes(e))).collect(),
        }
    }

    fn set_id(&mut self, e: u32, id: u32) {
        if let crate::disk::Ids::ByEntry(v) = &mut self.ids {
            v[e as usize] = id;
        }
    }

    /// Makes what is below a folder the same as what a walk has found. `first` is the number that the folder had in the
    /// walk. `numbers` gets the numbers of all folders, in the walk and in the index.
    pub(crate) fn merge(&mut self, folder: u32, first: u32, found: &[Batch], out: &mut Changed, numbers: &mut Vec<(u32, u32)>) {
        let mut by: FxHashMap<u32, Vec<(usize, usize)>> = FxHashMap::default();
        for (b, l) in found.iter().enumerate() {
            for i in 0..l.len() {
                by.entry(l.get(i).0).or_default().push((b, i));
            }
        }
        let mut open = vec![(folder, first)];
        while let Some((e, key)) = open.pop() {
            let Some(n) = self.folder(e) else { continue };
            numbers.push((key, n));
            let mut old: FxHashSet<u32> = self.kids_of(n).collect();
            for (b, i) in by.remove(&key).unwrap_or_default() {
                let (_, own, name, m) = found[b].get(i);
                if let Some(x) = self.put(e, name, m, out) {
                    old.remove(&x);
                    if own != NONE && m.attr & attr::LINK == 0 {
                        open.push((x, own));
                    }
                }
            }
            old.into_iter().for_each(|x| self.remove(x, out));
        }
    }
}
