//! All disks of a machine, searched as if they were one.
//!
//! Each disk has its own index, which a thread keeps up to date. A search looks at all of them at the same time. A search
//! that stays open, like a window full of files or a saved search, isn't done again for every file that changes: mostly
//! only the changed files are asked whether they fit.

use crate::disk::{Disk, attr};
use crate::find::Others;
use crate::found::{Found, Hit, Sort, search};
use crate::hurry::quietly;
use crate::live::Changed;
use crate::plan::{Needs, Plan};
use crate::scan::Options;
use crate::sys::{Look, Place, disks, look};
use crate::watch::{Keeper, Kept, News, State};
use rustc_hash::FxHashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, RwLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use umodo_formats::fold::fold;
use umodo_formats::time::Now;

/// What is indexed, and how.
#[derive(Clone, Debug, Default)]
pub struct Setup {
    /// Where the indexes are kept while the program doesn't run.
    pub dir: Option<PathBuf>,
    /// These folders or disks. None: all disks of this machine.
    pub roots: Vec<String>,
    /// Also disks that can be taken out.
    pub loose: bool,
    /// Also disks of other computers.
    pub far: bool,
    pub options: Options,
}

/// What a program that searches wants to know.
#[derive(Clone, Debug)]
pub enum Event {
    /// A disk came, or is in another state.
    Disks,
    /// Something has changed on this disk (its place in the list).
    Changed(usize, Arc<Changed>),
    /// The entries of this disk have other numbers.
    Again(usize),
}

/// A file or folder, as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Which disk, and which entry of its index. Good until the index is sorted anew.
    pub hit: Hit,
    pub path: String,
    pub name: String,
    /// In bytes; of a folder: all that is in it.
    pub size: u64,
    /// When the contents last changed, in seconds since 1970; 0: unknown.
    pub time: u32,
    pub made: u32,
    /// See [`attr`].
    pub attr: u16,
}

impl Row {
    pub fn of(d: &Disk, hit: Hit) -> Row {
        let m = d.meta_but_id(hit.entry);
        Row { hit, path: d.path(hit.entry), name: d.name(hit.entry).into_owned(), size: d.size(hit.entry), time: m.time, made: m.made, attr: m.attr }
    }

    pub fn is_folder(&self) -> bool {
        self.attr & attr::FOLDER != 0
    }
}

type Tell = dyn Fn(&Event, View) + Send + Sync;

/// The disks, for whoever is told of a change. No disk is held when it is told.
#[derive(Clone, Copy)]
pub struct View<'a>(&'a Shared);

impl View<'_> {
    pub fn disks(&self) -> Vec<Arc<Kept>> {
        self.0.disks()
    }

    /// See [`Seeker::with`].
    pub fn with<R>(&self, f: impl FnOnce(&[&Disk]) -> R) -> R {
        self.0.with(f)
    }
}

struct Shared {
    setup: Setup,
    disks: RwLock<Vec<Arc<Kept>>>,
    lives: Mutex<Vec<Weak<Live>>>,
    watches: Mutex<Vec<Weak<Watch>>>,
    /// Something has to be done by the worker: look for disks, or search again.
    work: Mutex<bool>,
    wake: Condvar,
    stop: AtomicBool,
    tell: Box<Tell>,
}

/// The disk that has this path: of several, the one that begins the latest.
pub fn disk_of<'a>(disks: &[&'a Disk], path: &str) -> Option<&'a Disk> {
    let root = |d: &&Disk| d.about.root.trim_end_matches('/').len();
    disks.iter().copied().filter(|d| below(path, &d.about.root).is_some()).max_by_key(root)
}

/// What is left of a path below this folder, however either is written: `/a/b.txt`, or nothing for the folder itself.
fn below<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let f = folder.trim_end_matches('/');
    if path.len() < f.len() || !path.is_char_boundary(f.len()) {
        return None;
    }
    let (a, b) = path.split_at(f.len());
    (b.is_empty() || b.starts_with('/')).then_some(b).filter(|_| a == f || fold(a) == fold(f))
}

/// The folder that this one is, if it is a link or behind one.
pub fn real_folder(path: &str) -> String {
    crate::watch::behind(path)
}

/// Keeps the indexes of all disks, and searches them.
pub struct Seeker {
    shared: Arc<Shared>,
    /// The threads that keep the indexes; they end when this goes.
    keepers: Arc<Mutex<Vec<Keeper>>>,
    worker: Option<JoinHandle<()>>,
}

impl Seeker {
    pub fn start(setup: Setup, tell: impl Fn(&Event, View) + Send + Sync + 'static) -> Result<Seeker, String> {
        if let Some(d) = &setup.dir {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let shared = Arc::new(Shared {
            setup,
            disks: Default::default(),
            lives: Default::default(),
            watches: Default::default(),
            work: Default::default(),
            wake: Default::default(),
            stop: Default::default(),
            tell: Box::new(tell),
        });
        let keepers: Arc<Mutex<Vec<Keeper>>> = Default::default();
        begin(&shared, &keepers)?;
        let (s, k) = (shared.clone(), keepers.clone());
        // (Whoever shows a list has the last one until there is another.)
        let worker = std::thread::Builder::new().name("seekore".into()).spawn(move || quietly(|| s.work(&k))).map_err(|e| e.to_string())?;
        Ok(Seeker { shared, keepers, worker: Some(worker) })
    }

    /// The disks, always in the same order; new ones come last.
    pub fn disks(&self) -> Vec<Arc<Kept>> {
        self.shared.disks()
    }

    /// Bytes of memory that the lists of all disks take. It waits for nobody.
    pub fn memory(&self) -> u64 {
        self.disks().iter().map(|k| k.memory()).sum()
    }

    /// Waits until all disks are up to date, or can't be.
    pub fn wait(&self, most: Duration) -> bool {
        let end = Instant::now() + most;
        self.disks().iter().all(|k| k.wait(end.saturating_duration_since(Instant::now())) != State::Reading)
    }

    /// This path as the index writes it: folders that are links are followed, and capitals are those of the disk. What
    /// isn't there stays as it is.
    pub fn real_path(&self, path: &str) -> String {
        let mut path = if cfg!(windows) { path.replace('\\', "/") } else { path.to_string() };
        if path.len() > 1 {
            path.truncate(path.trim_end_matches('/').len());
        }
        let known = |p: &str| self.with(|d| disk_of(d, p).and_then(|d| Some(d.path(d.at_path(p)?))));
        // The folder that was given may be a link itself, like /sdcard on phones.
        let asked = || self.disks().iter().find_map(|k| below(&path, &k.asked).map(|r| format!("{}{r}", k.disk().about.root.trim_end_matches('/'))));
        let real = known(&path).or_else(|| asked().and_then(|p| known(&p))).or_else(|| {
            // What it is called itself can be a link too, and is meant then.
            let (folder, name) = path.rsplit_once('/')?;
            let folder = real_folder(if folder.is_empty() { "/" } else { folder });
            let p = format!("{}/{name}", folder.trim_end_matches('/'));
            Some(known(&p).unwrap_or(p))
        });
        let mut real = real.unwrap_or(path);
        if real.len() > 1 && !real.ends_with(":/") {
            real.truncate(real.trim_end_matches('/').len());
        }
        real
    }

    /// Does the index hear by itself, a moment later, of what happens at this path? Not of what is left out, and not on disks
    /// that aren't there or don't tell.
    pub fn follows(&self, path: &str) -> bool {
        let l = self.disks();
        let Some(k) = l.iter().filter(|k| below(path, &k.root).is_some()).max_by_key(|k| k.root.trim_end_matches('/').len()) else { return false };
        let from = k.root.trim_end_matches('/').len() + 1;
        let folders = path.match_indices('/').map(|x| x.0).chain([path.len()]).filter(|i| *i > from);
        k.state() == State::Ready && k.options.poll.is_none() && !folders.into_iter().any(|i| k.options.skips(&path.as_bytes()[..i]))
    }

    /// Files and folders in all disks.
    pub fn count(&self) -> usize {
        self.disks().iter().map(|k| k.disk().count()).sum()
    }

    /// Does something with all disks as they are now. They can't change meanwhile, so it shouldn't take long.
    pub fn with<R>(&self, f: impl FnOnce(&[&Disk]) -> R) -> R {
        self.shared.with(f)
    }

    /// Searches once.
    pub fn search(&self, plan: &Plan, sort: Sort, others: &dyn Others, stop: Option<&AtomicBool>) -> Found {
        self.with(|d| search(d, plan, sort, others, stop))
    }

    /// Searches, and keeps the result up to date as long as it is held. `plan` makes the search; it is asked again as time
    /// goes on, because "today" is another day tomorrow. `tell` is called when the result has changed.
    pub fn live(
        &self,
        plan: impl Fn(&Now) -> Plan + Send + Sync + 'static,
        sort: Sort,
        others: Arc<dyn Others + Send>,
        tell: impl Fn(&Live) + Send + Sync + 'static,
    ) -> Arc<Live> {
        let l = self.live_soon(plan, sort, others, tell);
        l.begin();
        l
    }

    /// The same, but nothing is searched until somebody [begins](Live::begin) with it, in another thread for example.
    pub fn live_soon(
        &self,
        plan: impl Fn(&Now) -> Plan + Send + Sync + 'static,
        sort: Sort,
        others: Arc<dyn Others + Send>,
        tell: impl Fn(&Live) + Send + Sync + 'static,
    ) -> Arc<Live> {
        let (start, now) = (Instant::now(), Now::here());
        let first = plan(&now);
        let timely = plan(&Now { at: now.at + 400 * 86_400_000_000, ..now }).node_text() != first.node_text();
        let l = Arc::new(Live {
            needs: first.needs(),
            plan: RwLock::new(Arc::new(first)),
            make: Box::new(plan),
            timely,
            made: Mutex::new(start),
            others,
            first: Once::new(),
            state: Mutex::new(Shown { found: Arc::new(Found::nothing(sort)), version: 0 }),
            dirty: AtomicBool::new(false),
            over: AtomicBool::new(false),
            took: AtomicU64::new(0),
            last: Mutex::new(start),
            shared: Arc::downgrade(&self.shared),
            tell: Box::new(tell),
        });
        // Before the search: whatever changes meanwhile is told.
        self.shared.lives.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::downgrade(&l));
        l
    }

    /// Tells when something right in one of these folders comes, goes or changes, as long as what comes back is held. For whoever reads
    /// folders from the index itself, and should read them after this: what happens before it isn't told.
    pub fn watch(&self, folders: Vec<String>, tell: impl Fn() + Send + Sync + 'static) -> Arc<Watch> {
        let w = Arc::new(Watch { folders, on: Default::default(), tell: Box::new(tell) });
        self.with(|l| l.iter().enumerate().for_each(|(at, d)| _ = w.sees(at, d, &Changed::default())));
        self.shared.watches.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::downgrade(&w));
        w
    }

    /// Asks the disk what these are like now, for a list that somebody looks at: a file that is still being written, for
    /// example, is only reported when it is closed.
    pub fn check(&self, hits: &[Hit]) {
        for (k, kept) in self.disks().iter().enumerate() {
            kept.check(&hits.iter().filter(|h| h.disk == k).map(|h| h.entry).collect::<Vec<_>>());
        }
    }

    /// Is somebody looking at what there is: does a search stay open, or is a folder watched?
    pub fn is_used(&self) -> bool {
        !self.shared.lives().is_empty() || !self.shared.watches().is_empty()
    }

    /// Nobody needs the lists for now: those leave memory that can be brought up to date later. See [`Kept::sleep`].
    pub fn sleep(&self) {
        self.disks().iter().for_each(|k| k.sleep());
    }

    /// Somebody needs the lists again. Returns whether all of them are there after this time at most.
    pub fn wake(&self, most: Duration) -> bool {
        let (end, all) = (Instant::now() + most, self.disks());
        // All of them at the same time.
        all.iter().for_each(|k| _ = k.wake(Duration::ZERO));
        all.iter().filter(|k| !k.wake(end.saturating_duration_since(Instant::now()))).count() == 0
    }

    /// Lets go of the disk with this path, so that it can be taken out. See [`Kept::let_go`].
    pub fn let_go(&self, path: &str, most: Duration) -> bool {
        let path = self.real_path(path);
        let all = self.disks();
        let k = all.iter().filter(|k| below(&path, &k.root).is_some()).max_by_key(|k| k.root.trim_end_matches('/').len());
        k.is_some_and(|k| k.let_go(most))
    }

    /// Reads all disks again.
    pub fn read_again(&self) {
        self.disks().iter().for_each(|k| k.read_again());
    }

    /// Something that only `others` know has changed: all searches that ask them are done again.
    pub fn others_changed(&self) {
        for l in self.shared.lives() {
            if l.plan().needs_store() {
                l.dirty.store(true, Relaxed);
            }
        }
        self.shared.wake();
    }
}

impl Drop for Seeker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.shared.lives().iter().for_each(|l| l.give_up());
        self.shared.wake();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        self.keepers.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// Starts to index disks that aren't yet. Returns how many there are now.
fn begin(shared: &Arc<Shared>, keepers: &Mutex<Vec<Keeper>>) -> Result<usize, String> {
    let s = &shared.setup;
    let places: Vec<(String, String, Options)> = if s.roots.is_empty() {
        let wanted = |p: &Place| (s.loose || !p.loose) && (s.far || !p.far);
        disks().into_iter().filter(wanted).map(|p| (p.root.clone(), p.number.clone(), options(&s.options, &p))).collect()
    } else {
        s.roots.iter().map(|r| (r.clone(), String::new(), s.options.clone())).collect()
    };
    let mut keepers = keepers.lock().unwrap_or_else(|e| e.into_inner());
    for (root, number, options) in places {
        let known = keepers.iter().any(|k| {
            let was = k.kept.disk().about.number.clone();
            k.kept.asked == root && (was.is_empty() || number.is_empty() || was == number)
        });
        if known {
            continue;
        }
        let file = s.dir.as_ref().map(|d| d.join(file_name(&root, &number)));
        let at = shared.disks.read().unwrap_or_else(|e| e.into_inner()).len();
        let weak = Arc::downgrade(shared);
        let k = Keeper::start(&root, options, file, move |k, n| {
            if let Some(s) = weak.upgrade() {
                s.news(at, k, n);
            }
        });
        match k {
            Ok(k) => {
                shared.disks.write().unwrap_or_else(|e| e.into_inner()).push(k.kept.clone());
                keepers.push(k);
            }
            Err(e) if !s.roots.is_empty() => return Err(e),
            Err(_) => {}
        }
    }
    Ok(keepers.len())
}

/// Without what was thrown away, where nothing tells what has changed since the last time, and all folders are read each time:
/// it can be far more than the rest, and opening one of 100,000 folders that are side by side takes long on such disks.
fn options(o: &Options, p: &Place) -> Options {
    let mut o = o.clone();
    if cfg!(windows) && p.system != "NTFS" {
        o.skip.push(format!("{}/$RECYCLE.BIN", p.root.trim_end_matches('/')));
    }
    o
}

/// Another disk that comes up under the same letter gets a file of its own. One that gets another letter is read again:
/// that is rare, and all paths are different then.
fn file_name(root: &str, number: &str) -> String {
    let clean =
        |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect::<String>().trim_matches('-').to_string();
    let (r, n) = (clean(root), clean(number));
    // Long paths, and those in other scripts, would all look the same.
    let code = root.bytes().chain(number.bytes()).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)) as u32;
    let short: String = if n.is_empty() { r } else { format!("{n}-{r}") }.chars().take(60).collect();
    format!("{short}-{code:08x}.idx").trim_start_matches('-').to_string()
}

impl Shared {
    fn disks(&self) -> Vec<Arc<Kept>> {
        self.disks.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn with<R>(&self, f: impl FnOnce(&[&Disk]) -> R) -> R {
        let kept = self.disks();
        let open: Vec<_> = kept.iter().map(|k| k.disk()).collect();
        f(&open.iter().map(|d| &**d).collect::<Vec<_>>())
    }

    fn lives(&self) -> Vec<Arc<Live>> {
        let mut l = self.lives.lock().unwrap_or_else(|e| e.into_inner());
        l.retain(|w| w.strong_count() > 0);
        l.iter().filter_map(Weak::upgrade).collect()
    }

    fn watches(&self) -> Vec<Arc<Watch>> {
        let mut l = self.watches.lock().unwrap_or_else(|e| e.into_inner());
        l.retain(|w| w.strong_count() > 0);
        l.iter().filter_map(Weak::upgrade).collect()
    }

    fn wake(&self) {
        *self.work.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.wake.notify_all();
    }

    /// From the thread that keeps the disk `at`.
    fn news(&self, at: usize, k: &Kept, n: &News) {
        match n {
            News::State(_) => (self.tell)(&Event::Disks, View(self)),
            News::Again => {
                (self.tell)(&Event::Again(at), View(self));
                self.lives().iter().for_each(|l| l.dirty.store(true, Relaxed));
                self.watches().iter().for_each(|w| (w.tell)());
                self.wake();
            }
            News::Changed(c) => {
                // First whoever may be asked by the searches below.
                (self.tell)(&Event::Changed(at, c.clone()), View(self));
                let (mut some, d) = (false, k.disk());
                let mut told = vec![];
                for l in self.lives() {
                    match l.take_in(at, &d, c) {
                        Some(true) => told.push(l),
                        Some(false) => {}
                        None => {
                            l.dirty.store(true, Relaxed);
                            some = true;
                        }
                    }
                }
                let seen: Vec<_> = self.watches().into_iter().filter(|w| w.sees(at, &d, c)).collect();
                drop(d);
                told.iter().for_each(|l| (l.tell)(l));
                seen.iter().for_each(|w| (w.tell)());
                if some {
                    self.wake();
                }
            }
        }
    }

    /// Searches again where that is needed, and looks for disks that come.
    fn work(self: &Arc<Self>, keepers: &Mutex<Vec<Keeper>>) {
        let mut stamp = crate::sys::stamp();
        let mut looked = Instant::now();
        while !self.stop.load(Relaxed) {
            self.lives().iter().for_each(|l| l.time_goes_on());
            let dirty: Vec<Arc<Live>> = self.lives().into_iter().filter(|l| l.dirty.load(Relaxed) && l.has_begun()).collect();
            // Searching again takes no more than a tenth of the time, and can wait a little for more changes.
            let next = dirty.iter().map(|l| l.due()).min();
            if next.is_none_or(|n| n > Duration::ZERO) {
                let most = next.unwrap_or(Duration::from_secs(2)).min(Duration::from_secs(2));
                let g = self.work.lock().unwrap_or_else(|e| e.into_inner());
                *self.wake.wait_timeout_while(g, most, |w| !*w).unwrap_or_else(|e| e.into_inner()).0 = false;
            } else {
                dirty.iter().filter(|l| l.due() == Duration::ZERO).for_each(|l| l.refresh());
            }
            if looked.elapsed() > Duration::from_secs(2) && self.setup.roots.is_empty() {
                looked = Instant::now();
                let now = crate::sys::stamp();
                if now != stamp {
                    stamp = now;
                    let was = self.disks().len();
                    if begin(self, keepers).is_ok_and(|n| n != was) {
                        (self.tell)(&Event::Disks, View(self));
                        self.lives().iter().for_each(|l| l.dirty.store(true, Relaxed));
                    }
                }
            }
        }
    }
}

/// Folders that somebody looks at: see [`Seeker::watch`].
pub struct Watch {
    folders: Vec<String>,
    /// Their entries on each disk, and the stamp of the disk that these belong to.
    on: Mutex<Vec<(u64, FxHashSet<u32>)>>,
    tell: Box<dyn Fn() + Send + Sync>,
}

impl Watch {
    /// Has one of these folders changed, or something right in it?
    fn sees(&self, at: usize, d: &Disk, c: &Changed) -> bool {
        let mut on = self.on.lock().unwrap_or_else(|e| e.into_inner());
        if on.len() <= at {
            on.resize(at + 1, Default::default());
        }
        let (stamp, l) = &mut on[at];
        let in_one = |l: &FxHashSet<u32>| {
            let mut all = [&c.came, &c.went, &c.other].into_iter().flatten();
            !l.is_empty() && all.any(|e| l.contains(e) || d.parent(*e).is_some_and(|p| l.contains(&p)))
        };
        let seen = *stamp == d.stamp && in_one(l);
        // One of them can come back, or only come now.
        if *stamp != d.stamp || c.came.iter().any(|e| d.is_there(*e) && d.is_folder(*e)) {
            (*stamp, *l) = (d.stamp, self.folders.iter().filter_map(|f| d.at_path(f)).collect());
            return seen || in_one(l);
        }
        seen
    }
}

struct Shown {
    /// Whoever has it keeps it as it is.
    found: Arc<Found>,
    /// 0: nothing was searched yet.
    version: u64,
}

/// A search that stays open.
pub struct Live {
    plan: RwLock<Arc<Plan>>,
    make: Box<dyn Fn(&Now) -> Plan + Send + Sync>,
    /// It is another search as time goes on; when it was last asked.
    timely: bool,
    made: Mutex<Instant>,
    needs: Needs,
    others: Arc<dyn Others + Send>,
    /// The first search.
    first: Once,
    state: Mutex<Shown>,
    /// It has to be searched again.
    dirty: AtomicBool,
    /// Nobody waits for it any more.
    over: AtomicBool,
    /// How long the last search took, in microseconds.
    took: AtomicU64,
    last: Mutex<Instant>,
    shared: Weak<Shared>,
    tell: Box<dyn Fn(&Live) + Send + Sync>,
}

impl Live {
    fn state(&self) -> MutexGuard<'_, Shown> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn shown(&self) -> (Arc<Found>, u64) {
        let s = self.state();
        (s.found.clone(), s.version)
    }

    /// Searches for the first time, or waits until somebody else has who does.
    pub fn begin(&self) {
        self.first.call_once_force(|_| {
            self.search();
            // Something that came up meanwhile.
            if self.dirty.load(Relaxed)
                && let Some(s) = self.shared.upgrade()
            {
                s.wake();
            }
        });
    }

    /// Whether there is something to see.
    pub fn has_begun(&self) -> bool {
        self.first.is_completed()
    }

    /// Nobody waits for it any more: a search that is under way ends at once, and there are no others.
    pub fn give_up(&self) {
        self.over.store(true, Relaxed);
    }

    /// How many fit.
    pub fn total(&self) -> usize {
        self.begin();
        self.state().found.total
    }

    /// Another number each time that the list is different.
    pub fn version(&self) -> u64 {
        self.state().version
    }

    pub fn plan(&self) -> Arc<Plan> {
        self.plan.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Does it mean something else by now?
    fn time_goes_on(&self) {
        let mut m = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if !self.timely || m.elapsed() < Duration::from_secs(60) {
            return;
        }
        *m = Instant::now();
        let new = (self.make)(&Now::here());
        if new.node_text() != self.plan().node_text() {
            *self.plan.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(new);
            self.dirty.store(true, Relaxed);
        }
    }

    /// Does something with the list and its version while the disks stay as they are. None: the program ends, somebody has given it
    /// up, or the disks are read anew all the time.
    pub fn with<R>(&self, f: impl FnOnce(&Arc<Found>, u64, &[&Disk]) -> R) -> Option<R> {
        self.begin();
        let mut f = Some(f);
        for _ in 0..4 {
            let r = self.shared.upgrade()?.with(|d| {
                let (found, version) = self.shown();
                if found.is_of(d) { f.take().map(|f| f(&found, version, d)) } else { None }
            });
            if r.is_some() {
                return r;
            }
            // A disk was sorted anew just now.
            self.refresh();
        }
        None
    }

    /// These rows of the list, as they are now.
    pub fn rows(&self, rows: Range<usize>) -> Vec<Row> {
        self.with(|f, _, d| f.rows(d, rows).unwrap_or_default().into_iter().map(|h| Row::of(d[h.disk], h)).collect()).unwrap_or_default()
    }

    /// In which row is this?
    pub fn row_of(&self, h: Hit) -> Option<usize> {
        self.with(|f, _, d| f.row_of(d, h))?
    }

    /// Searches again soon: what was asked of others is different now.
    pub fn again(&self) {
        self.dirty.store(true, Relaxed);
        if let Some(s) = self.shared.upgrade() {
            s.wake();
        }
    }

    /// In another order from now on.
    pub fn sort(&self, sort: Sort) {
        let mut s = self.state();
        let mut f = s.found.copy();
        f.sort_by(sort);
        s.found = Arc::new(f);
        s.version += 1;
    }

    /// Searches again, and tells if something else has come out.
    fn refresh(&self) {
        if self.search() {
            (self.tell)(self);
        }
    }

    /// Searches, and returns whether something else has come out.
    fn search(&self) -> bool {
        let Some(s) = self.shared.upgrade().filter(|s| !s.stop.load(Relaxed)) else { return false };
        self.dirty.store(false, Relaxed);
        let start = Instant::now();
        let changed = s.with(|d| {
            // Whoever asks what there is gets the last one until then.
            let sort = self.state().found.sort;
            let mut found = search(d, &self.plan(), sort, &*self.others, Some(&self.over));
            if self.over.load(Relaxed) {
                return false;
            }
            // (No disk can change before this is done.)
            let mut s = self.state();
            if found.sort != s.found.sort {
                found.sort_by(s.found.sort);
            }
            let changed = s.version == 0 || !found.same(&s.found);
            s.found = Arc::new(found);
            s.version += changed as u64;
            changed
        });
        self.took.store(start.elapsed().as_micros() as u64, Relaxed);
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        changed
    }

    /// How long it should wait until it is searched again.
    fn due(&self) -> Duration {
        let pause = Duration::from_micros(self.took.load(Relaxed) * 10).clamp(Duration::from_millis(30), Duration::from_secs(5));
        pause.saturating_sub(self.last.lock().unwrap_or_else(|e| e.into_inner()).elapsed())
    }

    /// Asks only what has changed. Is the list different now? None: everything has to be searched again.
    fn take_in(&self, at: usize, d: &Disk, c: &Changed) -> Option<bool> {
        if self.dirty.load(Relaxed) || self.needs == Needs::All {
            return None;
        }
        // The first search sees it: it hasn't the disks yet, or it would be done by now.
        let (was, version) = self.shown();
        if version == 0 {
            return Some(false);
        }
        let plan = self.plan();
        let l = d.look(&plan, &*self.others, None);
        if l.elsewhere(&plan.node) {
            return was.has(at, d).then_some(false);
        }
        // If a folder has moved, all that is in it has another path.
        if self.needs == Needs::Path && c.came.iter().any(|e| d.is_there(*e) && d.is_folder(*e) && !d.kids(*e).is_empty()) {
            return None;
        }
        if !was.has(at, d) {
            return None;
        }
        let mut asked: FxHashSet<u32> = Default::default();
        // What fits now and didn't, or the other way around; and whether something that fits is different.
        let (mut put, mut other, mut left) = (vec![], false, vec![]);
        let mut ask = |e: u32, new: bool| {
            let fits = d.is_there(e) && l.fits(&plan, e);
            if was.on[at].get(e) != fits {
                put.push((e, fits));
            }
            other |= new && fits;
        };
        for (list, new) in [(&c.went, false), (&c.came, false), (&c.other, true)] {
            for e in list {
                if asked.insert(*e) {
                    ask(*e, new);
                }
                // The folders above it have another size now, and may be empty or not any more.
                left.push(*e);
            }
        }
        if self.needs != Needs::Itself {
            while let Some(e) = left.pop() {
                if let Some(p) = d.parent(e).filter(|p| asked.insert(*p)) {
                    ask(p, true);
                    left.push(p);
                }
            }
        }
        drop(was);
        if put.is_empty() && !other {
            return Some(false);
        }
        let mut s = self.state();
        // Nobody else has changed it: of this disk, only this is told, and all others have to let go of it before.
        if Arc::get_mut(&mut s.found).is_none() {
            s.found = Arc::new(s.found.copy());
        }
        let f = Arc::get_mut(&mut s.found)?;
        for (e, fits) in put {
            f.put(at, d, e, fits)?;
        }
        f.changed(plan.count);
        s.version += 1;
        Some(true)
    }
}

impl Kept {
    /// Asks the disk what these entries are like now.
    pub fn check(&self, entries: &[u32]) {
        let paths: Vec<(u32, String)> = {
            let d = self.disk();
            entries.iter().filter(|e| (**e as usize) < d.len() && d.is_there(**e)).map(|e| (*e, d.path(*e))).collect()
        };
        let new: Vec<(u32, String, crate::disk::Meta)> = paths
            .into_iter()
            .filter_map(|(e, p)| match look(p.as_bytes()) {
                Look::There(m) => Some((e, p, m)),
                _ => None,
            })
            .collect();
        self.take(new);
    }
}

/// Is this file an index that nobody needs any more?
pub fn old_files(dir: &Path, days: u64) -> Vec<PathBuf> {
    let old =
        |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(days * 86_400));
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "idx") && old(p)).collect()
}
