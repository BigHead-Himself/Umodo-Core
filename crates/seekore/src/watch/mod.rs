//! Keeping the index right while files change.
//!
//! Every system has its own way to tell of changes, and all of them can come late, twice, in another order, or say less
//! than one would like. So what they say is never taken as it is: a report only means "look at this name in this folder
//! again", and what is there then goes into the index. Only that something was moved is believed, because a folder with
//! all its contents would have to be read again otherwise.

use crate::build::Batch;
use crate::disk::{Disk, Ids, Journal, Meta, NONE, attr};
use crate::hurry::{hurries, quietly, together};
use crate::live::Changed;
use crate::scan::{Missed, Options, Progress, Walked, best, by_folders, walk};
use crate::sys::{At, Dir, Fail, Look, Opener, look};
use parking_lot::{RwLock, RwLockReadGuard, RwLockWriteGuard};
use rustc_hash::{FxHashMap, FxHashSet};
use std::ops::{Deref, DerefMut};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(any(target_os = "linux", target_os = "android"), path = "linux.rs")]
#[cfg_attr(any(target_os = "macos", target_os = "ios"), path = "apple.rs")]
#[cfg_attr(not(any(windows, target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios")), path = "other.rs")]
mod here;
#[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
mod stop;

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
    /// Nobody needs its list for now, and it isn't in memory: see [`Kept::sleep`].
    Asleep,
}

type Tell = dyn Fn(&Kept, &News) + Send + Sync;

/// What somebody said who gave up.
fn said(e: &(dyn std::any::Any + Send)) -> &str {
    e.downcast_ref::<String>().map(|s| s.as_str()).or(e.downcast_ref::<&str>().copied()).unwrap_or("nobody knows what")
}

/// Why a disk is away that was let go.
const LET_GO: &str = "it was let go, so that it can be taken out";

/// So much of what the disk's journal has told since the list was written down is taken in again in no time, in bytes: it
/// needn't be written down anew for that.
const LITTLE: u64 = 2 << 20;

/// How much the disk's own journal has told since this place, and how much of it is kept at least, in bytes. None: nobody can go
/// on from there.
#[cfg(windows)]
fn told_since(root: &str, at: Journal) -> Option<(u64, u64)> {
    let (n, all) = crate::ntfs::told_since(root, at)?;
    #[cfg(test)]
    let all = all.min(tests::KEEPS.load(Relaxed));
    Some((n, all))
}

#[cfg(not(windows))]
fn told_since(_: &str, _: Journal) -> Option<(u64, u64)> {
    None
}

/// An index that is kept up to date by a thread of its own.
pub struct Kept {
    pub root: String,
    /// The root as it was asked for, which can be a link to it.
    pub asked: String,
    pub options: Options,
    /// Where the index is kept while the program doesn't run.
    pub file: Option<PathBuf>,
    pub progress: Progress,
    disk: RwLock<Disk>,
    /// Bytes that it took when somebody last looked.
    bytes: AtomicU64,
    state: Mutex<State>,
    news: Condvar,
    /// How many times it had nothing to do.
    idle: AtomicU64,
    /// Read everything again. It holds until that has begun.
    again: AtomicBool,
    /// That is because changes were missed.
    missed: AtomicBool,
    /// It was let go.
    rest: AtomicBool,
    /// Nobody needs its list for now.
    doze: AtomicBool,
    /// How far the journal of the disk is in the list that the file has.
    written: Mutex<Option<Journal>>,
    stop: here::Stop,
    tell: Box<Tell>,
}

/// An index while it is being changed. Only one thread gives its entries other places, and what it knows of them still holds after others
/// have had a look.
struct Change<'a> {
    disk: RwLockWriteGuard<'a, Disk>,
    since: Instant,
}

impl Change<'_> {
    /// Lets others have a look if it has taken a while, between two things that are changed.
    fn rest(&mut self) {
        if self.since.elapsed() > Duration::from_millis(2) {
            RwLockWriteGuard::bump(&mut self.disk);
            self.since = Instant::now();
        }
    }

    /// Asks the disk something. It can have to wake up first, and nobody has to wait for that.
    #[allow(dead_code)]
    fn ask<R>(&mut self, f: impl FnOnce() -> R) -> R {
        let r = RwLockWriteGuard::unlocked(&mut self.disk, f);
        self.since = Instant::now();
        r
    }
}

impl Deref for Change<'_> {
    type Target = Disk;
    fn deref(&self) -> &Disk {
        &self.disk
    }
}

impl DerefMut for Change<'_> {
    fn deref_mut(&mut self) -> &mut Disk {
        &mut self.disk
    }
}

/// Stops keeping it when it goes.
pub struct Keeper {
    pub kept: Arc<Kept>,
    thread: Option<JoinHandle<()>>,
}

impl Keeper {
    /// Begins to index `root`, and to keep the index up to date.
    pub fn start(root: &str, options: Options, file: Option<PathBuf>, tell: impl Fn(&Kept, &News) + Send + Sync + 'static) -> Result<Keeper, String> {
        let asked = root.to_string();
        #[cfg(unix)]
        let root = &behind(root)[..];
        let kept = Arc::new(Kept {
            asked,
            root: root.into(),
            options,
            file,
            progress: Default::default(),
            disk: RwLock::new(nothing(root)),
            bytes: AtomicU64::new(0),
            state: Mutex::new(State::Reading),
            news: Condvar::new(),
            idle: AtomicU64::new(0),
            again: AtomicBool::new(false),
            missed: AtomicBool::new(false),
            rest: AtomicBool::new(false),
            doze: AtomicBool::new(false),
            written: Mutex::new(None),
            stop: here::Stop::new().map_err(|e| format!("{root} can't be watched: {e}"))?,
            tell: Box::new(tell),
        });
        let k = kept.clone();
        let thread = std::thread::Builder::new().name("seekore-watch".into()).spawn(move || k.run()).map_err(|e| e.to_string())?;
        Ok(Keeper { kept, thread: Some(thread) })
    }
}

/// If this folder is a link, or behind one, the folder that it leads to: that is where changes are told.
#[cfg(unix)]
pub(crate) fn behind(root: &str) -> String {
    use std::os::unix::fs::MetadataExt;
    let same = |p: &std::path::Path| std::fs::metadata(root).ok().zip(std::fs::metadata(p).ok()).is_some_and(|(a, b)| (a.dev(), a.ino()) == (b.dev(), b.ino()));
    match std::fs::canonicalize(root) {
        // Android's shared storage can say `/` for any folder whose name it has just forgotten.
        Ok(p) if same(&p) => p.to_string_lossy().into_owned(),
        _ => root.into(),
    }
}

/// The same: a short name, another letter for a folder, or a folder that is a link.
#[cfg(not(unix))]
pub(crate) fn behind(root: &str) -> String {
    std::fs::canonicalize(root).map_or(root.into(), |p| umodo_formats::address::path_text(&p))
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

/// Lets the thread that listens end, however whoever takes over what it hears ends.
#[allow(dead_code)]
struct Ends<'a>(&'a here::Stop);

impl Drop for Ends<'_> {
    fn drop(&mut self) {
        self.0.now();
    }
}

/// How long to wait before everything is read again, after changes were missed so many times in a row. The first time, at once.
fn pause(missed: u32) -> Option<Duration> {
    (missed > 1).then(|| Duration::from_secs(1 << missed.min(9)))
}

/// Is this folder still the one with this number?
fn is_still(root: &str, id: u32) -> bool {
    match look(root.as_bytes()) {
        Look::There(m) => m.attr & attr::FOLDER != 0 && (m.id == id || id == 0 || m.id == 0),
        Look::Gone => false,
        Look::Closed => true,
    }
}

/// An index with nothing but its root.
fn nothing(root: &str) -> Disk {
    crate::build::build(
        crate::disk::About { root: root.into(), ..Default::default() },
        1,
        Meta { attr: attr::FOLDER, ..Default::default() },
        crate::build::Numbers::Any,
        vec![],
    )
}

impl Kept {
    /// Its index. It can't change meanwhile. Whoever [hurries](crate::hurry::hurry) gets it before changes that are in line.
    pub fn disk(&self) -> RwLockReadGuard<'_, Disk> {
        if hurries() { self.disk.read_recursive() } else { self.disk.read() }
    }

    /// Bytes of memory that it takes. Nobody is waited for: while it is being changed, it is what it was before.
    pub fn memory(&self) -> u64 {
        if let Some(d) = self.disk.try_read() {
            self.bytes.store(d.memory() as u64, Relaxed);
        }
        self.bytes.load(Relaxed)
    }

    fn change(&self) -> Change<'_> {
        Change { disk: self.disk.write(), since: Instant::now() }
    }

    /// Another index in the place of this one. Letting go of the old one takes a moment, and nobody has to wait for that.
    fn swap(&self, d: Disk) {
        let old = std::mem::replace(&mut *self.change(), d);
        drop(old);
    }

    fn now(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> State {
        self.now().clone()
    }

    fn set_state(&self, s: State) {
        *self.now() = s.clone();
        self.news.notify_all();
        (self.tell)(self, &News::State(s));
    }

    /// Waits until it is up to date for the first time, or can't be.
    pub fn wait(&self, most: Duration) -> State {
        let l = self.now();
        self.news.wait_timeout_while(l, most, |s| *s == State::Reading).unwrap_or_else(|e| e.into_inner()).0.clone()
    }

    /// Reads the whole disk again.
    pub fn read_again(&self) {
        self.again.store(true, Relaxed);
        self.stop.wake();
    }

    /// Nobody can say any more what has changed: everything has to be read again.
    fn lose_track(&self) {
        self.missed.store(true, Relaxed);
        self.again.store(true, Relaxed);
    }

    /// Lets go of the disk, so that it can be taken out: nothing on it stays open. What is known of it can still be
    /// searched. Once it has been gone and is back, it is watched again. Returns whether it was let go in this time.
    pub fn let_go(&self, most: Duration) -> bool {
        self.rest.store(true, Relaxed);
        self.read_again();
        let away = |s: &State| matches!(s, State::Away(e) if e == LET_GO);
        let l = self.now();
        let l = self.news.wait_timeout_while(l, most, |s| !away(s)).unwrap_or_else(|e| e.into_inner()).0;
        away(&l)
    }

    /// The disk stays after all.
    pub fn take_up(&self) {
        self.rest.store(false, Relaxed);
        self.stop.wake();
    }

    /// Nobody needs its list for now. If the disk can tell later what has changed meanwhile, as NTFS does, the list leaves memory
    /// a moment after this, as soon as the file has all that matters of it. Otherwise it stays: everything would have to be
    /// read again.
    pub fn sleep(&self) {
        if self.file.is_some() && self.disk().about.journal.is_some() && !self.doze.swap(true, Relaxed) {
            self.stop.wake();
        }
    }

    /// Somebody needs the list again. Waits at most so long until it is there, and returns whether it is; what has changed
    /// meanwhile comes a moment later.
    pub fn wake(&self, most: Duration) -> bool {
        // (Whoever is about to put it away looks at this under the same lock.)
        let l = self.now();
        if self.doze.swap(false, Relaxed) {
            self.stop.wake();
        }
        *self.news.wait_timeout_while(l, most, |s| *s == State::Asleep).unwrap_or_else(|e| e.into_inner()).0 != State::Asleep
    }

    /// Nobody needs the list, and nothing speaks against putting it away.
    fn dozes(&self) -> bool {
        self.doze.load(Relaxed) && !self.again.load(Relaxed) && !self.rest.load(Relaxed) && self.file.is_some() && self.disk().about.journal.is_some()
    }

    /// Puts the list away if nobody needs it. Returns whether it did.
    fn falls_asleep(&self) -> bool {
        // One after the other: each can need as much memory again as its list takes, until it is written down.
        static ONE: Mutex<()> = Mutex::new(());
        if !self.dozes() || *self.now() != State::Ready {
            return false;
        }
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut s = self.now();
            if !self.doze.load(Relaxed) {
                return false;
            }
            *s = State::Asleep;
        }
        let was = *self.written.lock().unwrap_or_else(|e| e.into_inner());
        let near = was.and_then(|at| told_since(&self.root, at)).is_some_and(|(n, all)| n < LITTLE.min(all / 8));
        if !near && let Err(e) = self.save() {
            eprintln!("seekore: {} stays in memory: {e}", self.root);
            self.doze.store(false, Relaxed);
            self.set_state(State::Ready);
            return false;
        }
        self.swap(nothing(&self.root));
        drop(one);
        self.set_state(State::Asleep);
        true
    }

    /// Waits until somebody needs the list, or until the journal is about to forget what comes next. Then the list is there
    /// again, as it was written down.
    fn sleeps(&self) {
        while self.doze.load(Relaxed) && !self.again.load(Relaxed) && !self.rest.load(Relaxed) && !self.stopping() {
            let was = *self.written.lock().unwrap_or_else(|e| e.into_inner());
            if !was.and_then(|at| told_since(&self.root, at)).is_some_and(|(n, all)| n < all / 2) {
                break;
            }
            self.stop.wait(Duration::from_secs(5));
        }
        if !self.stopping() {
            self.load();
        }
    }

    /// How many times everything that was reported had been taken in, and it had to wait for more. If the number grows,
    /// what happened before is in the index.
    pub fn idle(&self) -> u64 {
        self.idle.load(Relaxed)
    }

    fn has_nothing_to_do(&self) {
        self.idle.fetch_add(1, Relaxed);
    }

    fn stopping(&self) -> bool {
        self.progress.stop.load(Relaxed)
    }

    /// Another index in the place of this one.
    fn put(&self, mut d: Disk) {
        d.about.skip = self.options.skip.clone();
        self.swap(d);
        // It can always be read again, so nobody has to know that it couldn't be kept.
        let _ = self.save();
        (self.tell)(self, &News::Again);
    }

    fn save(&self) -> Result<(), String> {
        let f = self.file.as_ref().ok_or("there is no file for it")?;
        let d = self.disk();
        let all: &Disk = &d;
        quietly(|| together(|| all.save(f)))?;
        *self.written.lock().unwrap_or_else(|e| e.into_inner()) = d.about.journal;
        Ok(())
    }

    /// The list as it was written down, if that is one of the same folder without the same things.
    fn load(&self) {
        let d = self.file.as_ref().and_then(|f| Disk::load(f).ok()).filter(|d| d.about.root == self.root && d.about.skip == self.options.skip);
        if let Some(d) = d {
            *self.written.lock().unwrap_or_else(|e| e.into_inner()) = d.about.journal;
            self.swap(d);
            (self.tell)(self, &News::Again);
        }
    }

    /// Takes in what somebody else has found out about these entries, if they are still what they were.
    pub(crate) fn take(&self, l: Vec<(u32, String, Meta)>) {
        let mut out = Changed::default();
        {
            let mut d = self.change();
            for (e, path, m) in l {
                if (e as usize) < d.len() && d.is_there(e) && d.is_folder(e) == (m.attr & attr::FOLDER != 0) && d.path(e) == path {
                    d.change(e, m, &mut out);
                }
            }
        }
        self.say(out);
    }

    fn say(&self, c: Changed) {
        if !c.is_empty() {
            (self.tell)(self, &News::Changed(Arc::new(c)));
        }
    }

    /// Is it still the folder that was read?
    fn same_root(&self) -> bool {
        let id = {
            let d = self.disk();
            d.id(d.root())
        };
        is_still(&self.root, id)
    }

    /// Is there something to read? If another disk is in the place of the one that is known, it isn't: what was known would
    /// be lost, and it may come back.
    fn there(&self) -> Result<(), String> {
        if !matches!(look(self.root.as_bytes()), Look::There(m) if m.attr & attr::FOLDER != 0) {
            return Err(format!("{} isn't there", self.root));
        }
        let (was, now) = (self.disk().about.number.clone(), crate::sys::about(&self.root).number);
        if was.is_empty() || now.is_empty() || was == now { Ok(()) } else { Err(format!("another disk is at {}", self.root)) }
    }

    fn run(&self) {
        // What was known the last time can be searched at once.
        self.load();
        let (mut failed, mut missed) = (0, 0);
        while !self.stopping() {
            if self.falls_asleep() {
                self.sleeps();
                continue;
            }
            if self.rest.load(Relaxed) {
                if self.state() != State::Away(LET_GO.into()) {
                    // This was only for it to stop. It can go on from here, unless it had lost track.
                    self.again.store(missed > 0, Relaxed);
                    let _ = self.save();
                    self.set_state(State::Away(LET_GO.into()));
                }
                self.stop.wait(Duration::from_secs(1));
                if self.there().is_err() {
                    self.rest.store(false, Relaxed);
                }
                continue;
            }
            self.set_state(State::Reading);
            // Reading a disk keeps the whole computer busy. If it loses track again and again, it must not do nothing else.
            if let Some(p) = pause(missed) {
                self.stop.wait(p);
                if self.stopping() || self.rest.load(Relaxed) {
                    continue;
                }
            }
            // Comes back when it has to stop, when too much has happened at once, or when the disk is gone. A mistake in here, or
            // in what the program does with the news, must not leave an index that is never up to date again: everything is
            // read anew then, but not again and again without a pause.
            let begun = Instant::now();
            let r = catch_unwind(AssertUnwindSafe(|| self.there().and_then(|_| here::keep(self))));
            failed = if r.is_ok() {
                0
            } else if begun.elapsed() > Duration::from_secs(600) {
                1
            } else {
                failed + 1
            };
            missed = if !self.missed.swap(false, Relaxed) {
                0
            } else if begun.elapsed() > Duration::from_secs(600) {
                1
            } else {
                missed + 1
            };
            if let Err(e) = r.unwrap_or_else(|e| Err(format!("something went wrong: {}", said(&*e)))) {
                if self.stopping() {
                    break;
                }
                self.set_state(State::Away(e));
                self.stop.wait(Duration::from_secs(1 << failed.clamp(1, 9)));
            }
        }
        // (While the list is away, the file has all that is known.)
        let s = self.state();
        if s == State::Ready || s != State::Asleep && self.disk().untidy() > 0 {
            let _ = self.save();
        }
    }

    /// Everything is read from now on.
    fn begin(&self) {
        self.again.store(false, Relaxed);
        self.progress.entries.store(0, Relaxed);
        self.progress.closed.store(0, Relaxed);
    }

    /// Reads all of it, with `each` called for every folder before it is read.
    #[allow(dead_code)]
    fn read_all(&self, each: &(dyn Fn(&Dir) + Sync)) -> Result<Walked, String> {
        self.begin();
        by_folders(&self.root, &self.options, &self.progress, each)
    }

    #[allow(dead_code)]
    fn read_best(&self) -> Result<Walked, String> {
        self.begin();
        best(&self.root, &self.options, &self.progress)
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
        let (new, to) = {
            let d = self.disk();
            let all: &Disk = &d;
            quietly(|| together(|| all.tidy()))
        };
        self.swap(new);
        numbers(&to);
        (self.tell)(self, &News::Again);
    }
}

/// Reports on their way into the index.
///
/// By the time that a report is read, the disk may be further on: the folder that it is about can have another name
/// already, which will only be reported next. So where files have numbers, a report calls the folder by its number, and
/// names in it are only looked at if that folder really is where the index has it. If it isn't, the report waits until
/// the index has caught up. On other disks, folders are called by their number in the index, and what is found by a path
/// can belong to another folder: once it is reported that folders were moved, those are read again.
struct Round<'a> {
    kept: &'a Kept,
    opener: Opener,
    folders: Folders,
    looks: Vec<(u32, Vec<u8>)>,
    known: FxHashSet<(u32, Vec<u8>)>,
    /// What has to wait: a name in a folder, or a whole folder that has to be read.
    later: Vec<(u32, Option<Vec<u8>>, Instant)>,
    /// What will be looked at once more: when, and how many times it was so far.
    twice: FxHashMap<(u32, Vec<u8>), (Instant, usize)>,
    /// When the folder itself was last looked for.
    there: Instant,
    out: Changed,
    how: How<'a>,
    /// Files with several names, by their numbers: if one changes, nobody says so for the others.
    twins: FxHashSet<u32>,
    /// Names that are only looked at because another name of the file was.
    asked: FxHashSet<(u32, Vec<u8>)>,
    /// For disks without numbers.
    blind: Blind,
    /// Names where something has come or gone since the index looked there last. What is moved from there next can be another
    /// file than the one that the index has there.
    turned: FxHashSet<(u32, Vec<u8>)>,
}

/// What was looked at by path, where nobody can say whether that was the right folder. Noted until all is known that had
/// happened by then.
#[derive(Default)]
struct Blind {
    /// When all was read.
    all: Option<Instant>,
    /// When something in a folder was looked at last, by the number that the folder has in the index.
    seen: FxHashMap<u32, Instant>,
    /// Names, in small letters, that were given up. Another folder can have come in the place of the old one.
    left: FxHashMap<(u32, String), Instant>,
    /// Folders that came in such a place.
    came: Vec<(u32, Vec<u8>)>,
}

/// So long it takes at most until the system reports something.
const REPORTED: Duration = Duration::from_secs(5);

/// What is special about the reports of a system.
#[derive(Clone, Copy)]
struct How<'a> {
    /// Reports call folders by their number on the disk.
    numbers: bool,
    /// Names can come with other capitals than on the disk.
    any_case: bool,
    /// What a folder says about its files can be old: ask them.
    exact: bool,
    /// A change can be reported before it can be seen: everything is looked at a few times.
    early: bool,
    /// The files have no numbers, or nobody asks for them.
    blind: bool,
    /// Called for each folder that comes new, before it is read.
    each: &'a (dyn Fn(&Dir) + Sync),
    /// Will changes in this folder be reported? If not, it has to be read again, with `each`.
    watched: &'a dyn Fn(u32) -> bool,
}

impl Default for How<'_> {
    fn default() -> Self {
        How { numbers: false, any_case: false, exact: false, early: false, blind: false, each: &|_| {}, watched: &|_| true }
    }
}

/// Where the folders of the disk are in the index.
#[derive(Default)]
struct Folders {
    /// Number on the disk << 32 | number in the index, sorted.
    first: Vec<u64>,
    /// Those that came since.
    more: FxHashMap<u32, Vec<u32>>,
    /// All entries before this one are known.
    upto: usize,
}

impl Folders {
    fn renew(&mut self, d: &Disk) {
        // The folders above the root have entries too, but don't belong to the index.
        self.first = d.dirs.iter().enumerate().filter(|x| *x.1 != NONE && d.is_there(*x.1)).map(|(n, e)| (d.id(*e) as u64) << 32 | n as u64).collect();
        self.first.sort_unstable();
        self.more.clear();
        self.upto = d.len();
    }

    /// The numbers in the index of the folder that has this number on the disk. Mostly it is one; while the index
    /// catches up, a folder can be in two places.
    fn find(&mut self, d: &Disk, id: u32) -> Vec<u32> {
        for e in self.upto..d.len() {
            if let Some(n) = d.folder(e as u32) {
                let l = self.more.entry(d.id(e as u32)).or_default();
                if !l.contains(&n) {
                    l.push(n);
                }
            }
        }
        self.upto = d.len();
        let from = self.first.partition_point(|x| *x < (id as u64) << 32);
        let first = self.first[from..].iter().take_while(|x| (**x >> 32) as u32 == id).map(|x| *x as u32);
        let mut l: Vec<u32> = first
            .chain(self.more.get(&id).into_iter().flatten().copied())
            .filter(|n| d.dirs.get(*n as usize).is_some_and(|e| *e != NONE && d.is_there(*e) && d.id(*e) == id))
            .collect();
        l.dedup();
        l
    }
}

/// So long something may wait before everything is read again.
const PATIENCE: Duration = Duration::from_secs(10);

/// Where a change can be reported before it can be seen, everything is looked at again after so many milliseconds. Mostly
/// the first time is enough, but a phone with much to do can take seconds until a deleted file is gone.
const AGAIN: [u64; 4] = [300, 1000, 3000, 8000];

impl<'a> Round<'a> {
    fn new(kept: &'a Kept, how: How<'a>) -> Result<Round<'a>, String> {
        let opener = Dir::open(kept.root.as_bytes()).map_err(|_| format!("{} isn't there", kept.root))?.opener();
        let mut r = Round {
            kept,
            opener,
            folders: Default::default(),
            looks: vec![],
            known: Default::default(),
            later: vec![],
            twice: Default::default(),
            there: Instant::now(),
            out: Default::default(),
            how,
            twins: Default::default(),
            asked: Default::default(),
            blind: Default::default(),
            turned: Default::default(),
        };
        r.blind.all = Some(Instant::now());
        r.renumber(&[]);
        Ok(r)
    }

    /// The numbers in the index of a folder.
    fn find(&mut self, d: &Disk, who: u32) -> Vec<u32> {
        if self.how.numbers { self.folders.find(d, who) } else { d.dirs.get(who as usize).filter(|e| **e != NONE).map(|_| who).into_iter().collect() }
    }

    /// The same with the paths.
    fn places(&mut self, d: &Disk, who: u32) -> Vec<(u32, Vec<u8>)> {
        self.find(d, who).into_iter().map(|n| (n, d.path_bytes(d.dirs[n as usize]))).collect()
    }

    /// How reports call this folder.
    fn who(&self, d: &Disk, e: u32) -> u32 {
        if self.how.numbers { d.id(e) } else { d.folder(e).unwrap_or(NONE) }
    }

    /// The number that a folder has to have where the index has it.
    fn id(&self, who: u32) -> u32 {
        if self.how.numbers { who } else { 0 }
    }

    /// Something about this name in a folder may be different.
    fn look(&mut self, who: u32, name: &[u8]) {
        if self.known.insert((who, name.to_vec())) {
            self.looks.push((who, name.to_vec()));
        }
    }

    /// The same, and it was reported that something has come or gone there.
    fn look_anew(&mut self, who: u32, name: &[u8]) {
        self.turned.insert((who, name.to_vec()));
        self.look(who, name);
    }

    /// It was moved from one place to another. The index does the same, so that what is in a folder needn't be read
    /// again; whether that was right is looked at afterwards.
    fn moved(&mut self, from: (u32, &[u8]), to: (u32, &[u8])) {
        // Is what the index has there what was moved?
        let sure = !self.turned.remove(&(from.0, from.1.to_vec()));
        let new = (to.0, to.1.to_vec());
        if sure {
            self.turned.remove(&new);
        } else {
            self.turned.insert(new);
        }
        let mut d = self.kept.change();
        let (a, b) = (self.find(&d, from.0), self.find(&d, to.0));
        if let (&[a], &[b]) = (&a[..], &b[..]) {
            let went = self.out.went.len();
            if let Some(e) = d.kid(a, from.1) {
                let known = d.kid(b, to.1).filter(|x| *x != e && self.how.numbers && d.is_folder(*x) && d.is_folder(e) && d.id(*x) == d.id(e));
                let new = if known.is_some() {
                    // It was found at its new place already, and read there.
                    d.remove(e, &mut self.out);
                    known
                } else {
                    let t = d.dirs[b as usize];
                    let new = d.rename(e, t, to.1, &mut self.out);
                    if let Some(n) = new.and_then(|e| d.folder(e)).filter(|n| self.unsure(&d, *n)) {
                        self.later.push((n, None, Instant::now()));
                    }
                    new
                };
                self.out.moved.extend(new.filter(|x| sure && *x != e).map(|x| (e, x)));
            }
            let went = self.out.went[went..].to_vec();
            self.twins(&d, &went);
        }
        drop(d);
        self.look(from.0, from.1);
        self.look(to.0, to.1);
    }

    /// Can the index have something in this folder that was found in another one?
    fn unsure(&self, d: &Disk, n: u32) -> bool {
        let up = |t: &u32| std::iter::successors(d.dirs.get(*t as usize).copied().filter(|e| *e != NONE), |e| d.parent(*e)).any(|e| e == d.dirs[n as usize]);
        self.how.blind && (self.blind.all.is_some() || self.blind.seen.keys().any(up))
    }

    /// It was reported that a name isn't used any more, or that something has come under this name. If both, a folder can
    /// be another one than the one that the index has there.
    #[allow(dead_code)]
    fn turn(&mut self, folder: u32, name: &[u8], came: bool) {
        let low = (folder, umodo_formats::fold::fold(&String::from_utf8_lossy(name)));
        if !came {
            self.blind.left.insert(low, Instant::now());
        } else if self.blind.left.contains_key(&low) {
            self.blind.came.push((folder, name.to_vec()));
        }
    }

    /// All that was reported until then has been taken in.
    #[allow(dead_code)]
    fn known_until(&mut self, then: Instant) {
        let over = |t: &Instant| *t + REPORTED < then;
        self.blind.all = self.blind.all.filter(|t| !over(t));
        self.blind.seen.retain(|_, t| !over(t));
        self.blind.left.retain(|_, t| !over(t));
    }

    /// Notes which of these entries are only one name of a file.
    fn twins(&mut self, d: &Disk, l: &[u32]) {
        if self.how.numbers {
            self.twins.extend(l.iter().filter(|e| d.attr(**e) & (attr::NAMES | attr::FOLDER) == attr::NAMES).map(|e| d.id(*e)));
        }
    }

    /// Asks for all names of files that have changed.
    fn others(&mut self) {
        let twins = std::mem::take(&mut self.twins);
        if twins.is_empty() {
            return;
        }
        let l: Vec<(u32, Vec<u8>)> = {
            let d = self.kept.disk();
            d.named(&twins).into_iter().filter_map(|e| Some((self.who(&d, d.parent(e)?), d.name_bytes(e).into_owned()))).collect()
        };
        l.iter().for_each(|x| self.look(x.0, &x.1));
        self.asked.extend(l);
    }

    /// Looks at everything that was reported, also at what had to wait, and tells what is different.
    fn finish(&mut self) {
        let old: FxHashMap<(u32, Option<Vec<u8>>), Instant> = std::mem::take(&mut self.later).into_iter().map(|(n, name, since)| ((n, name), since)).collect();
        if old.values().any(|t| t.elapsed() > PATIENCE) {
            // Nobody has reported what became of a folder.
            self.kept.lose_track();
        }
        let long: FxHashSet<u32> = old.iter().filter(|x| x.1.elapsed() > Duration::from_secs(1)).map(|x| x.0.0).collect();
        for who in long {
            // Perhaps one of the folders above it isn't watched: each of them is looked at.
            let up: Vec<(u32, Vec<u8>)> = {
                let d = self.kept.disk();
                let mut l = vec![];
                for n in self.find(&d, who) {
                    let mut e = d.dirs[n as usize];
                    while let Some(p) = d.parent(e).filter(|_| e != d.root()) {
                        l.push((self.who(&d, p), d.name_bytes(e).into_owned()));
                        e = p;
                    }
                }
                l
            };
            up.into_iter().for_each(|(p, name)| self.look(p, &name));
        }
        for (n, name) in old.keys() {
            match name {
                Some(name) => self.look(*n, name),
                None => self.read(*n),
            }
        }
        self.flush();
        for (folder, name) in std::mem::take(&mut self.blind.came) {
            let n = {
                let d = self.kept.disk();
                d.kid(folder, &name)
                    .or_else(|| d.other_case(folder, &name))
                    .filter(|e| d.attr(*e) & (attr::FOLDER | attr::LINK) == attr::FOLDER)
                    .and_then(|e| d.folder(e))
            };
            if let Some(n) = n {
                self.read(n);
            }
        }
        for l in &mut self.later {
            if let Some(t) = old.get(&(l.0, l.1.clone())) {
                l.2 = *t;
            }
        }
        let now = Instant::now();
        let due: Vec<_> = self.twice.extract_if(|_, t| t.0 <= now).collect();
        if !due.is_empty() {
            let rest = std::mem::take(&mut self.twice);
            due.iter().for_each(|((who, name), _)| self.look(*who, name));
            self.flush();
            self.twice = due.into_iter().filter_map(|(l, (_, n))| Some((l, (Instant::now() + Duration::from_millis(*AGAIN.get(n)?), n + 1)))).collect();
            // What has been reported anew meanwhile counts from there.
            self.twice.extend(rest);
        }
        if !self.out.is_empty() {
            self.kept.say(std::mem::take(&mut self.out));
        }
    }

    /// Looks at what was reported so far.
    fn flush(&mut self) {
        self.turned.clear();
        for _ in 0..50 {
            if self.looks.is_empty() {
                self.others();
            }
            if self.looks.is_empty() || self.kept.stopping() {
                break;
            }
            let asked = std::mem::take(&mut self.asked);
            self.known.clear();
            if self.how.early {
                let at = Instant::now() + Duration::from_millis(AGAIN[0]);
                self.twice.extend(self.looks.iter().map(|l| (l.clone(), (at, 1))));
            }
            let mut by: FxHashMap<u32, Vec<Vec<u8>>> = FxHashMap::default();
            std::mem::take(&mut self.looks).into_iter().for_each(|(who, name)| by.entry(who).or_default().push(name));
            let at: Vec<_> = {
                let d = self.kept.disk();
                by.into_iter().map(|(who, names)| (who, names, self.places(&d, who))).collect()
            };
            let mut seen = vec![];
            for (who, names, places) in at {
                if places.is_empty() {
                    // It isn't in the index. If it comes in, all that is in it will be read.
                    continue;
                }
                let mut there = false;
                for (n, path) in places {
                    match At::open(&path, self.id(who)) {
                        Ok(at) => {
                            let l: Vec<Look> = names.iter().map(|name| at.look(name)).collect();
                            if at.still() {
                                seen.push((who, n, path, names.iter().cloned().zip(l).collect::<Vec<_>>()));
                                there = true;
                                break;
                            }
                        }
                        // What is in there can't be known.
                        Err(Fail::Closed) => there = true,
                        Err(Fail::Gone) => {}
                    }
                }
                if !there {
                    let now = Instant::now();
                    self.turned.extend(names.iter().map(|name| (who, name.clone())));
                    self.later.extend(names.into_iter().map(|name| (who, Some(name), now)));
                }
            }
            let mut fresh = vec![];
            let went = self.out.went.len();
            let looked: Vec<u32> = seen.iter().map(|s| s.1).collect();
            let mut d = self.kept.change();
            for (who, n, path, names) in seen {
                for (name, l) in names {
                    d.rest();
                    let e = d.dirs[n as usize];
                    if e == NONE {
                        // It went because of something else that was seen. Wherever it is now, it will be read there.
                        break;
                    }
                    let old = d.kid(n, &name).or_else(|| if self.how.any_case { d.other_case(n, &name) } else { None });
                    match l {
                        Look::There(m) if m.attr & attr::FOLDER == 0 || !self.kept.options.skips(&crate::join(&path, &name)) => {
                            let folder = m.attr & attr::FOLDER != 0;
                            let same = old.filter(|o| d.is_folder(*o) == folder && !(self.how.numbers && folder && d.id(*o) != m.id));
                            let mut new = None;
                            if let Some(o) = same {
                                if self.how.numbers && !folder && d.id(o) != m.id {
                                    // Another file has taken its place, as programs do when they save.
                                    self.twins(&d, &[o]);
                                    d.set_id(o, m.id);
                                }
                                d.touch(o, m, &mut self.out);
                                // Another folder can have the name and the number of one that was deleted just now.
                                if folder && !(self.how.watched)(m.id) {
                                    new = Some(o);
                                }
                            } else {
                                // Also if another folder has taken its place.
                                if let Some(o) = old {
                                    d.remove(o, &mut self.out);
                                }
                                new = d.put(e, &name, m, &mut self.out);
                            }
                            if let Some(e) = new.filter(|_| m.attr & (attr::FOLDER | attr::LINK) == attr::FOLDER) {
                                fresh.push(self.who(&d, e));
                            }
                            if self.how.numbers && m.attr & (attr::NAMES | attr::FOLDER) == attr::NAMES && !asked.contains(&(who, name)) {
                                self.twins.insert(m.id);
                            }
                        }
                        Look::There(_) | Look::Gone => {
                            if let Some(o) = old {
                                d.remove(o, &mut self.out);
                            }
                        }
                        Look::Closed => {}
                    }
                }
            }
            let went = self.out.went[went..].to_vec();
            self.twins(&d, &went);
            drop(d);
            if self.how.blind {
                let now = Instant::now();
                self.blind.seen.extend(looked.into_iter().map(|n| (n, now)));
            }
            // What was put into a new folder before anybody watched it.
            fresh.into_iter().for_each(|who| self.read(who));
        }
    }

    /// Reads a folder with everything below it, and puts what is different into the index.
    fn read(&mut self, who: u32) {
        let places = {
            let d = self.kept.disk();
            self.places(&d, who)
        };
        // Otherwise it is gone, with everything that was in it.
        let mut wait = false;
        for (n, path) in places {
            match self.opener.open(&path, self.id(who)).and_then(|dir| if self.is_it(n, &dir) { Ok(dir) } else { Err(Fail::Gone) }) {
                Ok(dir) => match self.opener.belongs(&path) {
                    Some(true) => return self.take_in(n, dir),
                    Some(false) => return,
                    None => wait = true,
                },
                Err(Fail::Closed) => return,
                Err(Fail::Gone) => wait = true,
            }
        }
        if wait {
            self.later.push((who, None, Instant::now()));
        }
    }

    /// Is this the folder that has this number in the index, and not one that is in its place by now?
    fn is_it(&self, n: u32, dir: &Dir) -> bool {
        let d = self.kept.disk();
        if !matches!(d.ids, Ids::ByRecord { .. }) {
            // The one who opened it has compared the numbers, if there are any.
            return true;
        }
        let id = dir.meta().id;
        id == 0 || d.dirs.get(n as usize).is_some_and(|e| d.by_id(id).contains(e))
    }

    /// `n`: the number in the index of the folder that was opened.
    fn take_in(&mut self, n: u32, dir: Dir) {
        let (batches, missed) = walk(dir, 1, &self.kept.options, &Progress::default(), self.how.each);
        let mut d = self.kept.change();
        let Some(e) = d.dirs.get(n as usize).copied().filter(|e| *e != NONE) else { return };
        let (from, went) = ((self.out.came.len(), self.out.other.len()), self.out.went.len());
        let mut numbers = vec![];
        d.merge(e, 1, &batches, &missed, &mut self.out, &mut numbers);
        let l = [&self.out.went[went..], &self.out.came[from.0..], &self.out.other[from.1..]].concat();
        self.twins(&d, &l);
        drop(d);
        if self.how.blind {
            let now = Instant::now();
            self.blind.seen.extend(numbers.iter().map(|x| (x.1, now)));
        }
        self.miss(&missed, |n| numbers.iter().find(|x| x.0 == n).map(|x| x.1));
        if self.how.exact {
            let d = self.kept.disk();
            let new: Vec<(u32, Vec<u8>)> = self.out.came[from.0..]
                .iter()
                .chain(&self.out.other[from.1..])
                .filter(|e| d.is_there(**e) && !d.is_folder(**e))
                .map(|e| (*e, d.path_bytes(*e)))
                .collect();
            drop(d);
            for l in new.chunks(1000) {
                let now: Vec<Look> = l.iter().map(|x| look(&x.1)).collect();
                let mut d = self.kept.change();
                for (x, n) in l.iter().zip(now) {
                    if let Look::There(m) = n {
                        d.change(x.0, m, &mut self.out);
                    }
                }
            }
        }
    }

    /// Compares one folder with the index, without going into those below.
    #[allow(dead_code)]
    fn list(&mut self, who: u32) {
        let places = {
            let d = self.kept.disk();
            self.places(&d, who)
        };
        let Some((n, dir)) = places.into_iter().find_map(|(n, path)| Some((n, self.opener.open(&path, self.id(who)).ok()?))).filter(|x| self.is_it(x.0, &x.1))
        else {
            return;
        };
        // It may not have been watched so far.
        (self.how.each)(&dir);
        let (l, ok) = crate::scan::listing(&dir);
        let mut d = self.kept.change();
        let e = d.dirs[n as usize];
        let mut old: FxHashSet<u32> = d.kids(e).into_iter().collect();
        let mut fresh = vec![];
        for (name, m, enter) in l {
            let known = d.kid(n, &name);
            if m.attr & attr::FOLDER != 0 && self.kept.options.skips(&crate::join(&dir.path, &name)) {
                continue;
            }
            d.rest();
            if let Some(x) = d.put(e, &name, m, &mut self.out) {
                old.remove(&x);
                // Another folder can have the name of an old one.
                if enter && known != Some(x) {
                    fresh.push(self.who(&d, x));
                }
            }
        }
        if ok.is_ok() {
            old.into_iter().for_each(|x| d.remove(x, &mut self.out));
        }
        drop(d);
        fresh.into_iter().for_each(|who| self.read(who));
    }

    /// The folder, and the name in it, of a path below the root.
    #[allow(dead_code)]
    fn place(&mut self, path: &[u8]) -> Option<(u32, Vec<u8>)> {
        let (up, name) = match path.iter().rposition(|c| *c == b'/') {
            Some(i) => (&path[..i], &path[i + 1..]),
            None => (&b""[..], path),
        };
        for again in [false, true] {
            if again {
                // The folder may be new itself, and only be reported so far.
                self.flush();
            }
            let d = self.kept.disk();
            let root = d.path_bytes(d.root());
            let e = if up.is_empty() {
                Some(d.root())
            } else {
                let whole = crate::join(&root, up);
                d.find_exact(&whole).filter(|x| x.1 == whole.len()).map(|x| x.0).or_else(|| d.find_path(&String::from_utf8_lossy(&whole)))
            };
            if let Some(e) = e.filter(|e| d.is_folder(*e)) {
                return Some((self.who(&d, e), name.to_vec()));
            }
        }
        None
    }

    /// Folders that weren't where they should be when their turn came: they are gone, or something above them was
    /// moved. `at` says which number in the index one has by the number that it had in the walk.
    fn miss(&mut self, missed: &[Missed], at: impl Fn(u32) -> Option<u32>) {
        let now = Instant::now();
        self.later.extend(missed.iter().filter_map(|m| if self.how.numbers { Some(m.1) } else { at(m.0) }).map(|who| (who, None, now)));
    }

    /// Something waits.
    fn waits(&self) -> bool {
        !self.later.is_empty() || !self.twice.is_empty()
    }

    /// How long nothing has to be done if nothing is reported, but `most` at most.
    #[allow(dead_code)]
    fn pause(&self, most: Duration) -> Duration {
        let now = Instant::now();
        let next = self.twice.values().map(|t| t.0.saturating_duration_since(now)).min().unwrap_or(most);
        if self.later.is_empty() { next.min(most) } else { Duration::from_millis(50) }
    }

    /// Has the folder itself gone, or is another one in its place? Nobody says so, because its name is in a folder that
    /// isn't in the index.
    fn gone(&mut self) -> bool {
        if self.there.elapsed() < Duration::from_secs(1) {
            return false;
        }
        self.there = Instant::now();
        !self.kept.same_root()
    }

    /// All folders have new numbers in the index.
    fn renumber(&mut self, to: &[u32]) {
        if self.how.numbers {
            let k = self.kept;
            self.folders.renew(&k.disk());
        } else {
            let to = |n: u32| to.get(n as usize).copied().unwrap_or(NONE);
            self.later.iter_mut().for_each(|l| l.0 = to(l.0));
            self.later.retain(|l| l.0 != NONE);
            self.blind.seen = self.blind.seen.drain().map(|(n, t)| (to(n), t)).collect();
            self.blind.left = self.blind.left.drain().map(|((n, name), t)| ((to(n), name), t)).collect();
        }
    }
}

/// For disks that nobody tells of changes on: compares everything again and again, the less often the longer it takes.
#[allow(dead_code)]
fn poll(k: &Kept) -> Result<(), String> {
    let start = Instant::now();
    let w = k.read_all(&|_| {})?;
    k.put(w.disk);
    let mut r = Round::new(k, How { numbers: cfg!(unix), ..Default::default() })?;
    k.set_state(State::Ready);
    let mut took = start.elapsed();
    loop {
        k.has_nothing_to_do();
        k.stop.wait(k.options.poll.unwrap_or((took * 30).clamp(Duration::from_secs(2), Duration::from_secs(600))));
        if k.stopping() || k.again.load(Relaxed) {
            return Ok(());
        }
        let start = Instant::now();
        if Dir::open(k.root.as_bytes()).is_err() {
            return Err(format!("{} isn't there any more", k.root));
        }
        let root = {
            let d = k.disk();
            r.who(&d, d.root())
        };
        r.read(root);
        r.finish();
        k.tidy(true, |to| r.renumber(to));
        took = start.elapsed();
    }
}

impl Disk {
    /// A name that only differs in capitals.
    pub(crate) fn other_case(&self, folder: u32, name: &[u8]) -> Option<u32> {
        let mut one = crate::names::Names::new();
        one.push(name);
        self.kids_of(folder).find(|e| self.folded(*e) == one.folded(0))
    }

    /// All entries that are one of these files.
    fn named(&self, ids: &FxHashSet<u32>) -> Vec<u32> {
        self.by_ids(ids).into_iter().map(|x| x.1).filter(|e| !self.is_folder(*e)).collect()
    }

    fn set_id(&mut self, e: u32, id: u32) {
        if let crate::disk::Ids::ByEntry(v) = &mut self.ids {
            v[e as usize] = id;
        }
    }
}

impl Change<'_> {
    /// Makes what is below a folder the same as what a walk has found. `first` is the number that the folder had in the
    /// walk. Folders that were missed keep what was known of them. `numbers` gets the numbers of all folders, in the walk
    /// and in the index.
    fn merge(&mut self, folder: u32, first: u32, found: &[Batch], missed: &[Missed], out: &mut Changed, numbers: &mut Vec<(u32, u32)>) {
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
                self.rest();
                if let Some(x) = self.put(e, name, m, out) {
                    old.remove(&x);
                    if own != NONE && m.attr & attr::LINK == 0 {
                        open.push((x, own));
                    }
                }
            }
            if !missed.iter().any(|m| m.0 == key) {
                old.into_iter().for_each(|x| self.remove(x, out));
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// How much the journal keeps, as far as the tests are concerned.
    pub static KEEPS: AtomicU64 = AtomicU64::new(u64::MAX);

    /// Nobody needs the list for so long that the journal would forget what comes after it: it is written down anew in time.
    #[test]
    fn before_the_journal_forgets() {
        let dir = std::env::temp_dir().join(format!("seekore-forgets-{}", std::process::id()));
        let root = dir.join("root");
        std::fs::create_dir_all(&root).unwrap();
        let real = behind(&root.to_string_lossy());
        let k = Keeper::start(&real, Options::default(), Some(dir.join("kept.idx")), |_, _| {}).unwrap();
        let until = |what: &str, f: &dyn Fn(&Kept) -> bool| {
            let start = Instant::now();
            while !f(&k.kept) {
                assert!(start.elapsed() < Duration::from_secs(20), "{what}: {:?}", k.kept.state());
                k.kept.stop.wake();
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        assert_eq!(k.kept.wait(Duration::from_secs(20)), State::Ready);
        if k.kept.disk().about.journal.is_some() {
            let asleep = |k: &Kept| k.state() == State::Asleep && k.disk().count() == 1;
            let written = |k: &Kept| k.written.lock().unwrap().map_or(0, |j| j.next);
            k.kept.sleep();
            until("it sleeps", &asleep);
            let was = written(&k.kept);
            (0..40).for_each(|n| std::fs::write(root.join(format!("{n}.txt")), "a").unwrap());
            KEEPS.store(4000, Relaxed);
            until("it is written down anew", &|k| written(k) > was && asleep(k));
            // Nobody has woken it, and now all is there at once.
            KEEPS.store(u64::MAX, Relaxed);
            assert!(k.kept.wake(Duration::from_secs(20)));
            assert_eq!(k.kept.disk().count(), 41);
            assert!(k.kept.progress.entries.load(Relaxed) < 40, "the disk was read again");
        }
        drop(k);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
