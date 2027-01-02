//! Umodex: Umodo's index.
//!
//! Files are found by [`seekore`]. Umodex adds what is said about them, by people, apps and agents: infos such as ratings
//! and tags, what kind of thing they are, and what belongs together. It does the same for things that aren't files.
//!
//! What was said stands in logs, one per device and month ([`log`]), from which the items are put together ([`items`]).
//! [`bind`] knows which files on this device they are, [`find`] searches them, [`see`] tells what is known about a result,
//! and [`results`] puts what was found in order.

pub mod anchor;
pub mod ask;
pub mod bind;
pub mod brought;
pub mod bundle;
pub mod companion;
pub mod export;
pub mod facts;
pub mod find;
pub mod inside;
pub mod items;
pub mod link;
pub mod live;
pub mod log;
pub mod places;
mod reading;
pub mod results;
pub mod see;
pub mod serve;

use ask::Ask;
use bind::{Guess, Noted, State};
use find::Say;
use items::{Id, id_text, new_id, read_id};
use live::Live;
use log::Logs;
use parking_lot::{RwLock, RwLockReadGuard, RwLockWriteGuard};
use places::Here;
use results::{Page, Results};
use seekore::disk::Disk;
use seekore::hurry::quietly;
use seekore::seeker::{Event, Seeker, View};
use serde_json::Value as Json;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use umodo_formats::time::{Micros, Now, now};
use umodo_formats::types::common::Target;
use umodo_formats::types::info::{Act, Seek};

/// Where everything is.
#[derive(Clone, Debug, Default)]
pub struct Setup {
    /// The folder with the logs of all devices, `your-stuff/umodex`.
    pub logs: PathBuf,
    /// The name of this device: nobody else writes the logs in the folder of this name.
    pub device: String,
    /// Which files are indexed.
    pub files: seekore::seeker::Setup,
    /// Where Umodo is installed, for addresses like `umodo:/apps`.
    pub umodo: Option<PathBuf>,
    /// Files into which it looks for infos ([`inside`]), as searches by names, places, sizes and times: `@audio in:C:/Music`,
    /// `@note`. None: only what is said about files is known, and what stands in Umodo's own ones.
    pub inside: Vec<String>,
}

/// Does something with each of these, with so many at a time. It has its own threads: those of the searches mustn't wait
/// for a disk.
fn side_by_side<T: Sync, R: Send>(most: usize, l: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = l.len().min(most);
    if n < 2 {
        return l.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || std::iter::from_fn(|| Some(next.fetch_add(1, Relaxed)).filter(|i| *i < l.len())).map(|i| (i, f(&l[i]))).collect::<Vec<_>>();
    let mut all: Vec<(usize, R)> = std::thread::scope(|s| {
        let t: Vec<_> = (0..n).map(|_| s.spawn(work)).collect();
        t.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    all.sort_unstable_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// The same for work that is no waiting, if there is much of it. Nobody who changes the items may leave something to the threads that the
/// searches share: these may all be waiting until he is done.
fn aside<T: Sync, R: Send>(l: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 8);
    if n < 2 || l.len() < 1024 {
        return l.iter().map(f).collect();
    }
    std::thread::scope(|s| {
        let t: Vec<_> = l.chunks(l.len().div_ceil(n)).map(|l| s.spawn(|| l.iter().map(&f).collect::<Vec<R>>())).collect();
        t.into_iter().flat_map(|t| t.join().unwrap()).collect()
    })
}

/// What a program that shows items wants to know.
#[derive(Clone, Debug)]
pub enum News {
    /// A disk came, went, or was read.
    Disks,
    /// Something was said about these, or their files were moved.
    Items(Vec<Id>),
    /// Apps should bring something else than until now: see [`Umodex::wanted`].
    Wanted,
}

/// The items and their logs. Whoever needs several of these at once takes them in this order: `saying`, the disks, the logs,
/// the state.
struct Core {
    /// Held from when something is said until it is known which files it is about.
    saying: Mutex<()>,
    state: Arc<RwLock<State>>,
    places: Mutex<Here>,
    logs: Mutex<Logs>,
    lives: Mutex<Vec<Weak<Live>>>,
    /// The searches for things that come for a stretch of time have their own index. Held while something is brought, and then before
    /// the disks.
    tables: Mutex<Vec<Weak<brought::Table>>>,
    wants: Mutex<brought::Wants>,
    /// To be written down by the worker.
    moved: Mutex<Noted>,
    /// The worker has something to do.
    work: Mutex<bool>,
    wake: Condvar,
    /// Files that were missing may be there now.
    search: AtomicBool,
    /// Files with infos in them have to be looked for on all disks: Umodo's own ones, and others.
    companions: AtomicBool,
    inside: AtomicBool,
    reading: Mutex<reading::Reading>,
    /// Only one looks into files at a time.
    looking: Mutex<()>,
    /// Files of items came or went, and the open searches haven't been told yet.
    news: AtomicBool,
    /// The lists of files aren't in memory: see [`Umodex::rest`]. It only changes while nobody makes a round, says something, or
    /// takes in what a disk tells.
    resting: AtomicBool,
    /// Held while the worker, or somebody in its place, looks for what there is to do. Before all others.
    rounds: Mutex<()>,
    /// Held by all who take in what a disk tells. Before the disks.
    hearing: RwLock<()>,
    stop: AtomicBool,
    tell: Box<dyn Fn(&News) + Send + Sync>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Umodex {
    core: Arc<Core>,
    seeker: Arc<Seeker>,
    worker: Option<JoinHandle<()>>,
}

impl Umodex {
    pub fn open(setup: Setup, tell: impl Fn(&News) + Send + Sync + 'static) -> Result<Umodex, String> {
        let places = Here { profile: setup.logs.parent().map(Into::into), umodo: setup.umodo, disks: vec![] };
        let mut state = State::new(&setup.device);
        state.looks = setup.inside.iter().map(|s| seekore::plan::Plan::read(s, &Now::here())).collect();
        let mut logs = Logs::new(&setup.logs, &setup.device);
        state.clock = logs.clock.clone();
        let told = logs.refresh(&mut state.items);
        state.told(&told.items, &[]);
        let core = Arc::new(Core {
            saying: Default::default(),
            state: Arc::new(RwLock::new(state)),
            places: Mutex::new(places),
            logs: Mutex::new(logs),
            lives: Default::default(),
            tables: Default::default(),
            wants: Default::default(),
            moved: Default::default(),
            work: Default::default(),
            wake: Default::default(),
            search: AtomicBool::new(true),
            companions: AtomicBool::new(true),
            inside: AtomicBool::new(true),
            reading: Mutex::new(reading::Reading::new(setup.files.dir.as_ref())),
            looking: Default::default(),
            news: Default::default(),
            resting: Default::default(),
            rounds: Default::default(),
            hearing: Default::default(),
            stop: Default::default(),
            tell: Box::new(tell),
        });
        let weak = Arc::downgrade(&core);
        let seeker = Arc::new(Seeker::start(setup.files, move |e, v| {
            if let Some(c) = weak.upgrade() {
                c.event(e, v);
            }
        })?);
        // What was there before anybody could be told.
        seeker.with(|d| core.disks(d));
        let (c, s) = (core.clone(), seeker.clone());
        let worker = std::thread::Builder::new().name("umodex".into()).spawn(move || quietly(|| c.work(&s))).map_err(|e| e.to_string())?;
        Ok(Umodex { core, seeker, worker: Some(worker) })
    }

    /// The files.
    pub fn files(&self) -> &Seeker {
        &self.seeker
    }

    /// So many files are still to be looked into.
    pub fn to_read(&self) -> usize {
        lock(&self.core.reading).left() + self.core.read().to_look.len()
    }

    /// Is somebody looking at what there is: does a search stay open, or is a folder watched?
    pub fn is_used(&self) -> bool {
        !self.core.lives().is_empty() || self.seeker.is_used()
    }

    /// Nobody needs the files for now: their lists leave memory where the disks can tell later what has changed meanwhile.
    ///
    /// What is known about items stays as it is. They can still be found by what was said about them, by [`Umodex::search`] and
    /// [`Umodex::row_of`], and something can be said about them. Everything else has to wait for [`Umodex::wake`]: whoever
    /// searches for files finds none, or only some. False: it has something to do, or somebody looks at what there is.
    pub fn rest(&self) -> bool {
        if !self.is_used() {
            // What apps have brought goes too.
            self.core.see_wanted(&self.seeker, Duration::ZERO);
        }
        let Ok(_round) = self.core.rounds.try_lock() else { return false };
        let Ok(_one) = self.core.saying.try_lock() else { return false };
        let busy = || self.to_read() > 0 || !lock(&self.core.moved).acts.is_empty();
        let ready = || self.seeker.disks().iter().all(|k| k.state() != seekore::watch::State::Reading);
        if self.is_resting() || self.is_used() || busy() || !ready() {
            return self.is_resting();
        }
        {
            let _all = self.core.hearing.write();
            self.core.write().rests(true);
            self.core.resting.store(true, Relaxed);
        }
        self.seeker.sleep();
        true
    }

    /// Are the lists of files out of memory?
    pub fn is_resting(&self) -> bool {
        self.core.resting.load(Relaxed)
    }

    /// Somebody needs the files again: their lists are read, and where the files of the items are is looked up anew. It waits so
    /// long at most; a disk that takes longer comes later, as after the start.
    pub fn wake(&self, most: Duration) {
        self.core.wake_up(&self.seeker, most);
    }

    /// Writes down what it only knows itself so far, as at the end: where files went, and by what they are found again.
    pub fn settle(&self) {
        let _round = lock(&self.core.rounds);
        if !self.is_resting() {
            self.core.write_moved(&self.seeker, true);
            self.core.note_again(&self.seeker, None);
        }
    }

    /// The items as they are now. Nothing can be said while this is held.
    pub fn state(&self) -> RwLockReadGuard<'_, State> {
        self.core.read()
    }

    /// Waits until all disks are read.
    pub fn wait(&self, most: Duration) -> bool {
        self.seeker.wait(most)
    }

    /// Says something about items: writes it down, and returns when it is safe on the disk. The answer is which items it is
    /// about, in the same order. That is another one than the act says if somebody else has just made an item of the same
    /// file.
    pub fn say(&self, mut acts: Vec<Act>) -> Result<Vec<Option<String>>, String> {
        // It is said now, whatever time stands there.
        acts.iter_mut().for_each(|a| a.time.clear());
        // Is a file that is spoken of an item already? Only the lists can tell for sure.
        if acts.iter().filter_map(|a| a.of.as_ref()).any(|o| o.file.is_some() || o.folder.is_some()) {
            self.wake(A_LONG_WHILE);
        }
        self.name_things(&mut acts);
        self.core.say(acts, &self.seeker)
    }

    /// An act about the file or folder at this path, for filling in what is said. If it isn't an item yet, it becomes one
    /// by being spoken of.
    pub fn about(&self, path: &str) -> Result<Act, String> {
        self.about_part(path, "")
    }

    /// The same about a part of a file, like `page=3`.
    pub fn about_part(&self, path: &str, part: &str) -> Result<Act, String> {
        self.about_all(&[(path, part)]).remove(0)
    }

    /// The same about many: paths, each with a part or "". Nobody should have to wait until the content of all of them is read:
    /// if there are more than a few, that is done afterwards.
    pub fn about_all(&self, l: &[(&str, &str)]) -> Vec<Result<Act, String>> {
        self.wake(A_LONG_WHILE);
        let read = l.len() <= 16;
        let numbers = (!read).then(|| self.core.read().numbers());
        let mut found = side_by_side(8, l, |(path, part)| {
            let path = self.seeker.real_path(path);
            if let Some(id) = self.core.id_at(&self.seeker, &path, part, numbers.as_ref()).filter(lasts) {
                return Ok((path, Act { item: Some(id_text(id)), ..Default::default() }));
            }
            let mut of = anchor::target(&path, read).ok_or_else(|| format!("there is nothing at {path}"))?;
            of.part = Some(part.to_string()).filter(|p| !p.is_empty());
            Ok((path, Act { item: Some(id_text(new_id(now()))), of: Some(of), ..Default::default() }))
        });
        // The same thing twice is still one thing.
        let mut ids: rustc_hash::FxHashMap<(&str, &str), String> = Default::default();
        for (f, (_, part)) in found.iter_mut().zip(l) {
            let Ok((path, act)) = f else { continue };
            let id = act.item.get_or_insert_default();
            *id = ids.entry((path, part)).or_insert_with(|| id.clone()).clone();
        }
        found.into_iter().map(|f| f.map(|x| x.1)).collect()
    }

    /// The item that a file is, if it is one.
    pub fn id_of(&self, path: &str) -> Option<Id> {
        self.id_of_part(path, "")
    }

    pub fn id_of_part(&self, path: &str, part: &str) -> Option<Id> {
        self.core.id_at(&self.seeker, &self.seeker.real_path(path), part, None)
    }

    /// Searches once, and shows these rows.
    pub fn search(&self, ask: impl Into<Ask>, rows: Range<usize>) -> Page {
        self.search_until(ask, rows, &AtomicBool::new(false))
    }

    /// The same. If somebody sets the mark meanwhile, it ends soon, and has found nothing, or not everything.
    pub fn search_until(&self, ask: impl Into<Ask>, rows: Range<usize>, over: &AtomicBool) -> Page {
        let (ask, now) = (ask.into(), Now::here());
        let s = umodo_formats::query::parse(&ask.find);
        let (needs, table) = self.core.sought(&s.query, &now);
        let say = table.as_ref().map_or_else(|| Say(self.core.state.clone()), |t| t.say.clone());
        let asked = say.state().infos_asked(&s.query);
        let s = live::worded(&s, &needs);
        let plan = if table.is_some() { results::no_plan() } else { results::plan(&s, asked.as_ref(), &now) };
        self.seeker.with(|d| {
            let found = seekore::found::search(d, &plan, results::index_sort(&ask), &say, Some(over));
            if over.load(Relaxed) {
                return Page::default();
            }
            let r = Results::make(&ask, &s, &say, d, &found, &now);
            r.page(&say.state(), d, Some(&found), rows).unwrap_or_default()
        })
    }

    /// The values that an info has among what a search finds, with how many things have each, the most frequent ones first. Many
    /// different numbers and times are put in fitting steps.
    pub fn values(&self, find: &str, info: &str) -> Vec<(serde_json::Value, usize)> {
        let now = Now::here();
        let q = umodo_formats::query::parse(find).query;
        let (needs, table) = self.core.sought(&q, &now);
        let say = table.as_ref().map_or_else(|| Say(self.core.state.clone()), |t| t.say.clone());
        let q = if needs.is_empty() { q } else { brought::in_wording(&q) };
        let Some(asked) = say.state().values_asked(info, q) else { return vec![] };
        let s = umodo_formats::query::Search::default();
        let mut l: Vec<(serde_json::Value, usize)> =
            self.seeker.with(|d| bundle::bundles(&say, &asked, &s, d, &now).0.iter().map(|b| (b.from.write(), b.count())).collect());
        l.sort_by_key(|x| std::cmp::Reverse(x.1));
        l
    }

    /// Searches, and keeps the result up to date as long as it is held. `tell` is called when there may be something else
    /// to see.
    pub fn live(&self, ask: impl Into<Ask>, tell: impl Fn(&Live) + Send + Sync + 'static) -> Arc<Live> {
        self.wake(A_LONG_WHILE);
        let l = Live::new(&self.core, &self.seeker, ask.into(), false, Box::new(tell));
        l.begin();
        lock(&self.core.lives).push(Arc::downgrade(&l));
        self.core.see_wanted(&self.seeker, brought::A_BREAK);
        l
    }

    /// The same for whoever can't wait, such as a window that shows the list. A thread of its own searches, and makes the list anew when
    /// something is different. `tell` is called when [`Live::seen`] gives something else, and nobody waits for anything there.
    pub fn live_soon(&self, ask: impl Into<Ask>, tell: impl Fn(&Live) + Send + Sync + 'static) -> Arc<Live> {
        let l = Live::new(&self.core, &self.seeker, ask.into(), true, Box::new(tell));
        // Whatever changes from now on, it hears of it.
        lock(&self.core.lives).push(Arc::downgrade(&l));
        l.work_on();
        l
    }

    /// Where the named places of addresses are, as a file in this folder sees them.
    pub fn place(&self, address: &str, folder: &Path) -> Option<PathBuf> {
        let here = lock(&self.core.places).clone();
        umodo_formats::address::Address::read(address).path(folder, &places::Seen(&here, folder))
    }

    /// What the saved search in this file asks for.
    pub fn saved(&self, path: &str) -> Result<Ask, String> {
        let f = umodo_formats::doc::File::<Seek>::load(Path::new(path)).map_err(|e| e.to_string())?;
        self.ask_of(&f.data, Path::new(path).parent().unwrap_or(Path::new("")))
    }

    /// What a saved search asks for. `folder` is where its file is.
    pub fn ask_of(&self, seek: &Seek, folder: &Path) -> Result<Ask, String> {
        let here = lock(&self.core.places).clone();
        Ask::of_seek(seek, folder, &places::Seen(&here, folder))
    }

    /// Does everything now that the worker would do in its own time: reads what other devices have said, looks for missing
    /// files, and looks into all files that it should.
    pub fn catch_up(&self) {
        self.core.search.store(true, Relaxed);
        self.core.round(&self.seeker, true);
        let _round = lock(&self.core.rounds);
        if !self.is_resting() {
            self.core.read_inside(&self.seeker, true);
        }
    }
}

impl Drop for Umodex {
    fn drop(&mut self) {
        self.core.stop.store(true, Relaxed);
        self.core.wake();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        // Those that have threads of their own hold on to the files for a moment.
        let lives = self.core.lives();
        lives.iter().for_each(|l| l.give_up());
        lives.iter().for_each(|l| _ = l.settle(Duration::from_secs(2)));
        drop(lives);
        // All was written down before the lists went.
        if self.is_resting() {
            return;
        }
        // Nobody sees where files go from now on. What the index knows already is heard of in a moment.
        let start = Instant::now();
        while start.elapsed() < A_WHILE && self.seeker.with(|disks| self.core.read().is_late(disks)) {
            std::thread::sleep(Duration::from_millis(2));
        }
        self.core.write_moved(&self.seeker, true);
        self.core.note_again(&self.seeker, None);
    }
}

impl Core {
    fn read(&self) -> RwLockReadGuard<'_, State> {
        find::read(&self.state)
    }

    fn write(&self) -> RwLockWriteGuard<'_, State> {
        self.state.write()
    }

    /// See [`Umodex::wake`].
    fn wake_up(&self, seeker: &Seeker, most: Duration) {
        let rests = || self.resting.load(Relaxed) && !self.stop.load(Relaxed);
        // (Who hears of news can come here in the middle of a round.)
        if !rests() {
            return;
        }
        let round = lock(&self.rounds);
        if !rests() {
            return;
        }
        let end = Instant::now() + most;
        seeker.wake(most);
        // What has changed meanwhile is mostly there in no time.
        seeker.wait(end.saturating_duration_since(Instant::now()).min(Duration::from_millis(300)));
        let one = lock(&self.saying);
        let all = self.hearing.write();
        seeker.with(|disks| {
            self.resting.store(false, Relaxed);
            self.other_disks(disks);
            let mut s = self.write();
            s.rests(false);
            s.bind_anew(disks);
        });
        drop((all, one, round));
        self.all_again();
        (self.tell)(&News::Disks);
    }

    pub(crate) fn wake(&self) {
        *lock(&self.work) = true;
        self.wake.notify_all();
    }

    /// The disks are other ones now, or their entries have other numbers.
    fn disks(&self, disks: &[&Disk]) {
        self.other_disks(disks);
        self.write().bind(disks);
    }

    fn other_disks(&self, disks: &[&Disk]) {
        lock(&self.places).disks = disks.iter().map(|d| (d.about.number.clone(), d.about.root.clone())).collect();
    }

    /// Nobody knows yet what there is on the disks for the worker.
    fn all_again(&self) {
        for what in [&self.news, &self.search, &self.companions, &self.inside] {
            what.store(true, Relaxed);
        }
        self.wake();
    }

    /// The searches that are open. They may only be told while none of the locks is held.
    fn lives(&self) -> Vec<Arc<Live>> {
        let mut l = lock(&self.lives);
        l.retain(|l| l.strong_count() > 0);
        l.iter().filter_map(Weak::upgrade).collect()
    }

    /// A disk has changed. The searches that are open are told after this.
    fn event(&self, e: &Event, v: View) {
        let all = self.hearing.read();
        // All of it is looked up anew when somebody needs it again.
        if self.resting.load(Relaxed) {
            return;
        }
        match e {
            Event::Changed(at, c) => {
                let wake = v.with(|disks| {
                    let Some(d) = disks.get(*at) else { return false };
                    let mut s = self.write();
                    s.touched(d, c);
                    let version = s.version;
                    let noted = s.changed(d, c);
                    // Before anybody can see that it was moved: he may be the last one, and end the program.
                    let mut m = lock(&self.moved);
                    for a in noted.back {
                        match m.acts.iter().rposition(|x| x.item == a.item) {
                            // Nobody has written down yet that it was away.
                            Some(i) => drop(m.acts.remove(i)),
                            None => m.acts.push(a),
                        }
                    }
                    m.acts.extend(noted.acts);
                    m.items.extend(noted.items);
                    if s.version != version {
                        self.news.store(true, Relaxed);
                    }
                    s.version != version || !s.companions.dirty.is_empty() || !s.to_look.is_empty()
                });
                if wake {
                    self.wake();
                }
                if !c.came.is_empty() {
                    self.search.store(true, Relaxed);
                }
            }
            Event::Disks | Event::Again(_) => {
                v.with(|disks| self.disks(disks));
                self.all_again();
                drop(all);
                if matches!(e, Event::Disks) {
                    (self.tell)(&News::Disks);
                }
            }
        }
    }

    /// The item, or the part of it, at a path as the index writes it. `numbers`: see [`State::by_number`].
    ///
    /// Programs and people speak of files right after they have made or moved them, and the index hears of that a moment later:
    /// it gets the time for it. If it doesn't hear, the number that the disk has for the file can tell what it is. The disk is
    /// asked while nothing is locked: it may have to wake up first.
    fn id_at(&self, seeker: &Seeker, path: &str, part: &str, numbers: Option<&bind::Numbers>) -> Option<Id> {
        let number = seekore::sys::number_of(path).and_then(|n| Some((seekore::sys::short(&n)?, n)));
        let is_there = number.is_some() || std::fs::symlink_metadata(path).is_ok();
        let short = number.as_ref().map(|n| n.0);
        let behind = || seeker.with(|disks| bind::disk_of(disks, path).is_some_and(|d| self.read().is_behind(d, path, short)));
        let mut late = is_there && behind();
        if late && seeker.follows(path) {
            let start = Instant::now();
            while late && start.elapsed() < A_WHILE {
                std::thread::sleep(Duration::from_millis(2));
                late = behind();
            }
        }
        // The index can have a file at its new place already, and at its old one still. Then its item is at the old one, and
        // another one can be here: the one whose file was here before.
        let mut known: Vec<(u8, Id)> = vec![];
        if let Some((short, number)) = &number {
            let l = seeker.with(|disks| bind::disk_of(disks, path).map_or(vec![], |d| self.read().by_number(d, *short, numbers)));
            let rank = |n: &bind::Numbered| match &n.path {
                Some(p) if p == path => Some(1),
                p => n.is_at(path, number).then_some(if p.is_some() { 0 } else { 2 }),
            };
            known.extend(l.iter().filter(|n| n.part == part).filter_map(|n| Some((rank(n)?, n.id))));
        }
        let known = known.into_iter().min();
        if let Some((_, id)) = known.filter(|k| late || k.0 < 2) {
            return Some(id);
        }
        let here = seeker.with(|disks| {
            let s = self.read();
            let d = bind::disk_of(disks, path);
            let found = d.and_then(|d| {
                s.all_at(d, d.at_path(path)?)
                    .filter(|n| s.part_of(*n) == part && s.items.list[*n as usize].is_there())
                    .min_by_key(|n| s.items.list[*n as usize].id)
            });
            let id = |n: u32| s.items.list[n as usize].id;
            // Where nothing is, or nothing is indexed, only what was said about the paths can tell.
            found.map(id).or(known.map(|k| k.1)).or_else(|| s.missing_at(path, part, d).map(id))
        });
        if here.is_none() && number.is_none() && is_there && part.is_empty() { self.moved_here(seeker, path) } else { here }
    }

    /// The item whose file was moved to this path just now, by its content: for files that have no number. The index can have
    /// heard that something came here, and not yet from where.
    fn moved_here(&self, seeker: &Seeker, path: &str) -> Option<Id> {
        let m = std::fs::metadata(path).ok()?;
        let changed = anchor::changed(&m)?;
        let mut l = seeker.with(|disks| bind::disk_of(disks, path).map_or(vec![], |d| self.read().alike(d, m.len(), changed)));
        l.retain(|(_, was, _)| was != path && anchor::is_gone(was));
        if l.is_empty() {
            return None;
        }
        let quick = anchor::quick(path).ok()?;
        l.retain(|x| x.2 == quick);
        // Two with the same in them: nobody knows which one it is.
        l.pop().filter(|_| l.is_empty()).map(|x| x.0)
    }

    fn say(&self, mut acts: Vec<Act>, seeker: &Seeker) -> Result<Vec<Option<String>>, String> {
        if acts.is_empty() {
            return Ok(vec![]);
        }
        acts.iter().try_for_each(items::check)?;
        let one = lock(&self.saying);
        self.same_files(&mut acts, seeker);
        let mut logs = lock(&self.logs);
        // On the disk first: nobody should see what would be gone after a crash.
        let acts = logs.write(acts)?;
        let told = {
            let mut s = self.write();
            logs.take_in(&acts, &mut |a, device, told| s.act(a, device, told))?
        };
        drop(logs);
        let ids = self.told(told, seeker);
        drop(one);
        self.items_changed(ids, seeker);
        Ok(acts.into_iter().map(|a| a.item).collect())
    }

    /// Two can speak of the same file at once, and each of them has made an item of it. Then it is the one that came first.
    fn same_files(&self, acts: &mut [Act], seeker: &Seeker) {
        let new: Vec<(String, String, String)> = {
            let s = self.read();
            let new = |a: &Act| {
                let (id, of) = (a.item.as_deref()?, a.of.as_ref()?);
                let path = of.file.as_ref().or(of.folder.as_ref()).filter(|_| !s.items.by_id.contains_key(&read_id(id).unwrap()))?;
                Some((id.to_string(), path.clone(), of.part.clone().unwrap_or_default()))
            };
            acts.iter().filter_map(new).collect()
        };
        let numbers = (new.len() > 16).then(|| self.read().numbers());
        let is = |(id, path, part): &(String, String, String)| Some((id.clone(), id_text(self.id_at(seeker, path, part, numbers.as_ref()).filter(lasts)?)));
        let to: rustc_hash::FxHashMap<String, String> = side_by_side(8, &new, is).into_iter().flatten().collect();
        if to.is_empty() {
            return;
        }
        for a in acts {
            if a.item.as_ref().is_some_and(|i| to.contains_key(i)) {
                a.of = None;
            }
            let ties = a.ties.values_mut().chain(a.unties.values_mut()).flat_map(|v| match v {
                Json::Array(l) => l.iter_mut().collect(),
                v => vec![v],
            });
            let ties = ties.filter_map(|v| if let Json::String(s) = v { Some(s) } else { None });
            for id in a.item.iter_mut().chain(&mut a.same_as).chain(ties) {
                if let Some(t) = to.get(id) {
                    *id = t.clone();
                }
            }
        }
    }

    /// Something was taken in, from here or from another device: finds the files that it is about.
    fn told(&self, told: items::Told, seeker: &Seeker) -> Vec<Id> {
        if told.items.is_empty() {
            return vec![];
        }
        seeker.with(|disks| {
            let mut s = self.write();
            s.told(&told.items, disks);
            told.items.iter().map(|n| s.items.list[*n as usize].id).collect()
        })
    }

    fn work(&self, seeker: &Seeker) {
        let mut all = Instant::now();
        while !self.stop.load(Relaxed) {
            let old_ones = all.elapsed() > Duration::from_secs(60);
            // A program that fails at what it does with the news must not be the end of this. (What went wrong has been
            // written to the error output by then.)
            let r = catch_unwind(AssertUnwindSafe(|| {
                if self.news.swap(false, Relaxed) {
                    self.lives().iter().for_each(|l| l.items_changed());
                }
                self.round(seeker, old_ones);
            }));
            if r.is_err() {
                std::thread::sleep(Duration::from_millis(500));
            }
            if old_ones {
                all = Instant::now();
            }
            let wait = self.lives().iter().filter_map(|l| l.time_goes_on()).min();
            self.see_wanted(seeker, brought::A_BREAK);
            let g = lock(&self.work);
            *self
                .wake
                .wait_timeout_while(g, wait.unwrap_or(Duration::from_secs(2)).min(Duration::from_secs(2)), |w| !*w)
                .unwrap_or_else(|e| e.into_inner())
                .0 = false;
        }
    }

    /// Writes down what was moved: not at once, because it may only be a program that saves. `all`: whatever there is.
    fn write_moved(&self, seeker: &Seeker, all: bool) {
        let (acts, items) = {
            let mut m = lock(&self.moved);
            let old = now() - bind::A_MOMENT.as_micros() as Micros;
            let n = m.acts.iter().take_while(|a| all || umodo_formats::time::read_utc(&a.time).is_none_or(|t| t < old)).count();
            (m.acts.drain(..n).collect(), std::mem::take(&mut m.items))
        };
        if let Err(e) = self.say(acts, seeker) {
            eprintln!("umodex: {e}");
        }
        self.items_changed(items, seeker);
    }

    /// `all`: looks at the old logs too, which hardly ever change.
    fn round(&self, seeker: &Seeker, all: bool) {
        let round = lock(&self.rounds);
        // Without the lists there is only to hear what other devices have said; the rest is about files.
        let rests = self.resting.load(Relaxed);
        let round = if rests {
            drop(round);
            None
        } else {
            Some(round)
        };
        if !rests {
            self.write_moved(seeker, all);
        }
        let one = lock(&self.saying);
        let mut logs = lock(&self.logs);
        let new = logs.new_lines(all);
        if !new.is_empty() {
            let told = {
                let mut s = self.write();
                logs.take(new, &mut |a, device, told| s.act(a, device, told))
            };
            drop(logs);
            let ids = self.told(told, seeker);
            drop(one);
            self.items_changed(ids, seeker);
            self.search.store(true, Relaxed);
        } else {
            drop((logs, one));
        }
        if rests {
            return;
        }
        self.read_companions(seeker);
        self.read_inside(seeker, false);
        if self.search.swap(false, Relaxed) {
            self.find_missing(seeker, all);
        }
        self.note_again(seeker, Some(A_DAY));
        drop(round);
    }

    /// Notes by what files are found again: of those that were never read for that, and of those that were changed since, if
    /// it was noted longer ago than this.
    fn note_again(&self, seeker: &Seeker, after: Option<Micros>) {
        let start = Instant::now();
        let t = now();
        let l: Vec<(u32, Id, String)> = {
            let s = self.read();
            let due = |n: &u32| {
                let noted = s.items.list[*n as usize].of.as_ref().filter(|o| o.quick.1.is_some()).map_or(0, |o| o.changed.0.time.max(o.size.0.time));
                let p = s.placed(*n);
                // Not while it is still being written.
                p.stamp != 0 && after.is_none_or(|a| t - noted > a && !(0..A_MINUTE).contains(&(t - p.time as i64 * 1_000_000)))
            };
            s.stale.iter().copied().filter(due).filter_map(|n| Some((n, s.items.list[n as usize].id, s.path_of(n)?))).collect()
        };
        for l in l.chunks(64) {
            // At the end of the program nobody wants to wait for this.
            if start.elapsed() > Duration::from_secs(2) {
                break;
            }
            let read = side_by_side(4, l, |x| anchor::target(&x.2, true).unwrap_or_default());
            let acts = {
                let mut s = self.write();
                let new = |((n, id, _), of): (&(u32, Id, String), Target)| {
                    Some(Act { item: Some(id_text(*id)), by: Some("umodex".into()), of: Some(s.was_read(*n, of)?), ..Default::default() })
                };
                l.iter().zip(read).filter_map(new).collect()
            };
            if let Err(e) = self.say(acts, seeker) {
                eprintln!("umodex: {e}");
            }
        }
    }

    /// Reads the files with infos in them that are new or were changed.
    fn read_companions(&self, seeker: &Seeker) {
        let all = self.companions.swap(false, Relaxed);
        let list = seeker.with(|disks| {
            let mut l = self.write().dirty(disks);
            if all {
                let there = companion::all(disks);
                l.extend(self.read().to_read(there));
            }
            l
        });
        let (givers, list): (Vec<_>, Vec<_>) = list.into_iter().partition(|l| brought::is_giver(&l.0));
        self.bring_files((!all).then(|| givers.into_iter().map(|g| g.0).collect()), seeker);
        if list.is_empty() {
            return;
        }
        // Reading many small files at the same time is quicker, and nobody has to wait for it.
        let here = lock(&self.places).clone();
        let mut ids = vec![];
        for list in list.chunks(64) {
            let read = side_by_side(8, list, |(p, t)| companion::read(p, *t, &here));
            // (Not all at once: others want to have a look at the items too.)
            ids.extend(seeker.with(|disks| {
                let spread: Vec<_> = read.iter().map(|r| if r.each.is_empty() { vec![] } else { companion::spread(r, disks) }).collect();
                let mut s = self.write();
                let mut l: Vec<u32> = read.into_iter().zip(spread).flat_map(|(r, x)| s.give(r, x, disks)).collect();
                l.sort_unstable();
                l.dedup();
                s.told(&l, disks);
                l.into_iter().map(|n| s.items.list[n as usize].id).collect::<Vec<_>>()
            }));
        }
        ids.sort_unstable();
        ids.dedup();
        self.items_changed(ids, seeker);
    }

    /// Whoever hears of this may say something himself, so none of the locks can be held.
    fn items_changed(&self, ids: Vec<Id>, seeker: &Seeker) {
        if ids.is_empty() {
            return;
        }
        self.said_in_tables(&ids);
        seeker.others_changed();
        self.lives().iter().for_each(|l| l.items_changed());
        (self.tell)(&News::Items(ids));
    }

    /// Looks for the files of items that aren't where they were, or that only another device has said something about.
    fn find_missing(&self, seeker: &Seeker, all: bool) {
        let l = {
            let _one = lock(&self.saying);
            let (l, soon) = self.read().searched(if all { Duration::ZERO } else { bind::A_MOMENT });
            if soon {
                self.search.store(true, Relaxed);
            }
            l
        };
        let guesses = if l.is_empty() { vec![] } else { seeker.with(|disks| self.read().guesses(&l, disks)) };
        let by = Some("umodex".to_string());
        let mut acts = vec![];
        // An item, one that is the same if nothing speaks against it, and how sure that is.
        let mut twins: Vec<(Id, Id, u32, items::Of, items::Of)> = vec![];
        for l in guesses.chunk_by(|a, b| a.item == b.item) {
            let (of, id) = {
                let s = self.read();
                let i = &s.items.list[l[0].item as usize];
                (i.of.clone().unwrap_or_default(), i.id)
            };
            let ids: Vec<seekore::sys::Number> = of.ids.iter().filter_map(|i| i.1.parse().ok()).collect();
            // The number that it has now says whether it is the same, or else reading a little of it.
            let same = |g: &Guess| {
                let now = seekore::sys::number_of(&g.path);
                let is = |r: Option<bool>| now.as_ref().is_some_and(|n| ids.iter().any(|i| n.is(i) == r));
                if is(Some(true)) {
                    return true;
                }
                // By now there can be something else, or nothing.
                let sure = !g.numbered || is(None);
                match &of.quick.1 {
                    _ if g.how == 4 && sure => true,
                    Some(q) => g.how > 1 && anchor::quick(&g.path).is_ok_and(|x| x == *q),
                    None => g.how >= 3 && sure,
                }
            };
            // What these files are already.
            let taken: Vec<Option<(Id, items::Of)>> = seeker.with(|disks| {
                let s = self.read();
                let at = |g: &Guess| {
                    s.all_at(disks.iter().find(|d| d.stamp == g.stamp)?, g.entry)
                        .find(|n| !s.is_made(*n) && s.part_of(*n) == s.part_of(g.item))
                        .map(|n| &s.items.list[n as usize])
                };
                l.iter().map(|g| at(g).map(|i| (i.id, i.of.as_deref().cloned().unwrap_or_default()))).collect()
            });
            // One that was a file on this device is none of its copies that are items themselves.
            let was_here = of.path(self.read().device).is_some();
            let mut good = l.iter().zip(&taken).filter(|(g, t)| (t.is_none() || !was_here) && same(g));
            let Some((g, taken)) = good.next() else { continue };
            let Some((other, its)) = taken else {
                // Meanwhile somebody may have said where it is.
                if self.read().placed(g.item).stamp != 0 {
                    continue;
                }
                if let Some(of) = anchor::target(&g.path, true) {
                    acts.push(Act { item: Some(id_text(id)), by: by.clone(), of: Some(of), ..Default::default() });
                }
                continue;
            };
            // The same file on two devices, about which something was said on both. Not if it could be another one here just as
            // well, nor if it is a small file with a name that many have.
            let tail = if g.how == 4 { u32::MAX } else { g.tail };
            if tail == u32::MAX || (tail > 1 || of.size.1.is_some_and(|s| s >= 4096)) && !good.any(|(x, _)| x.tail >= tail) {
                twins.push((id, *other, tail, (*of).clone(), its.clone()));
            }
        }
        // Nor if one device has both, or another one that could be it just as well.
        let both = |a: &items::Of, b: &items::Of| a.paths.iter().any(|p| b.path(p.device).is_some_and(|x| x != p.path.1));
        for (id, other, tail, of, its) in &twins {
            if !both(of, its) && !twins.iter().any(|t| t.1 == *other && t.0 != *id && t.2 >= *tail && both(&t.3, of)) {
                acts.push(Act { item: Some(id_text(*id.max(other))), same_as: Some(id_text(*id.min(other))), by: by.clone(), ..Default::default() });
            }
        }
        if let Err(e) = self.say(acts, seeker) {
            eprintln!("umodex: {e}");
        }
    }
}

/// An item that only a companion speaks of has an ID that isn't written down anywhere, until something is said about it.
fn lasts(id: &Id) -> bool {
    id >> 76 & 0xf != 8
}

/// So long the index may take to hear of a file that somebody speaks of. Mostly it is a tenth of that.
const A_WHILE: Duration = Duration::from_millis(500);
/// So long somebody waits at most for lists that aren't in memory. Mostly they are there after some tenths of a second.
const A_LONG_WHILE: Duration = Duration::from_secs(20);
const A_MINUTE: Micros = 60_000_000;
const A_DAY: Micros = 24 * 60 * A_MINUTE;

/// The ID in a text, if it is one.
pub fn id(text: &str) -> Option<Id> {
    read_id(text)
}

/// The examples in the README are compiled with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
