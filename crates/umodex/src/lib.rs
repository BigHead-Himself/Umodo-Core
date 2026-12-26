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
pub mod bundle;
pub mod companion;
pub mod export;
pub mod find;
pub mod items;
pub mod link;
pub mod live;
pub mod log;
pub mod places;
pub mod results;
pub mod see;
pub mod serve;

use ask::Ask;
use bind::{Guess, Moved, State};
use find::Say;
use items::{Id, id_text, new_id, read_id};
use live::Live;
use log::Logs;
use places::Here;
use results::{Page, Results};
use seekore::disk::Disk;
use seekore::seeker::{Event, Seeker, View};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard, Weak};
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

/// What a program that shows items wants to know.
#[derive(Clone, Debug)]
pub enum News {
    /// A disk came, went, or was read.
    Disks,
    /// Something was said about these, or their files were moved.
    Items(Vec<Id>),
}

/// The items and their logs. Whoever needs several of these at once takes them in this order: the disks, the logs, the
/// state.
struct Core {
    state: Arc<RwLock<State>>,
    places: Mutex<Here>,
    logs: Mutex<Logs>,
    lives: Mutex<Vec<Weak<Live>>>,
    /// To be written down by the worker.
    moved: Mutex<Vec<Moved>>,
    /// The worker has something to do.
    work: Mutex<bool>,
    wake: Condvar,
    /// Files that were missing may be there now.
    search: AtomicBool,
    /// Files with infos in them have to be looked for on all disks.
    companions: AtomicBool,
    /// Files of items came or went, and the open searches haven't been told yet.
    news: AtomicBool,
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
        let mut logs = Logs::new(&setup.logs, &setup.device);
        let told = logs.refresh(&mut state.items);
        state.told(&told.items, &[]);
        let core = Arc::new(Core {
            state: Arc::new(RwLock::new(state)),
            places: Mutex::new(places),
            logs: Mutex::new(logs),
            lives: Default::default(),
            moved: Default::default(),
            work: Default::default(),
            wake: Default::default(),
            search: AtomicBool::new(true),
            companions: AtomicBool::new(true),
            news: Default::default(),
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
        let worker = std::thread::Builder::new().name("umodex".into()).spawn(move || c.work(&s)).map_err(|e| e.to_string())?;
        Ok(Umodex { core, seeker, worker: Some(worker) })
    }

    /// The files.
    pub fn files(&self) -> &Seeker {
        &self.seeker
    }

    /// The items as they are now. Nothing can be said while this is held.
    pub fn state(&self) -> RwLockReadGuard<'_, State> {
        self.core.read()
    }

    /// Waits until all disks are read.
    pub fn wait(&self, most: Duration) -> bool {
        self.seeker.wait(most)
    }

    /// Says something about items: writes it down, and returns when it is safe on the disk.
    pub fn say(&self, acts: Vec<Act>) -> Result<(), String> {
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
        let read = l.len() <= 16;
        let mut found = side_by_side(8, l, |(path, part)| {
            let path = self.seeker.real_path(path);
            // One that only a companion speaks of has no lasting ID yet.
            if let Some(id) = self.id_of_part(&path, part).filter(|id| id >> 76 & 0xf != 8) {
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
        let path = &self.seeker.real_path(path)[..];
        self.seeker.with(|disks| {
            let s = self.core.read();
            let d = bind::disk_of(disks, path);
            let found = d.and_then(|d| s.all_at(d, d.at_path(path)?).filter(|n| s.part_of(*n) == part && s.items.list[*n as usize].is_there()).min_by_key(|n| s.items.list[*n as usize].id));
            // Where nothing is, or nothing is indexed, only what was said about the paths can tell.
            found.or_else(|| s.missing_at(path, part, d)).map(|n| s.items.list[n as usize].id)
        })
    }

    /// Searches once, and shows these rows.
    pub fn search(&self, ask: impl Into<Ask>, rows: Range<usize>) -> Page {
        let (ask, say, now) = (ask.into(), Say(self.core.state.clone()), Now::here());
        let s = umodo_formats::query::parse(&ask.find);
        let asked = self.core.read().infos_asked(&s.query);
        let plan = results::plan(&s, asked.as_ref(), &now);
        self.seeker.with(|d| {
            let found = seekore::found::search(d, &plan, results::index_sort(&ask), &say, None);
            let r = Results::make(&ask, &s, &say, d, &found, &now);
            r.page(&self.core.read(), d, Some(&found), rows).unwrap_or_default()
        })
    }

    /// Searches, and keeps the result up to date as long as it is held. `tell` is called when there may be something else
    /// to see.
    pub fn live(&self, ask: impl Into<Ask>, tell: impl Fn(&Live) + Send + Sync + 'static) -> Arc<Live> {
        let l = Live::start(&self.core, &self.seeker, ask.into(), Box::new(tell));
        lock(&self.core.lives).push(Arc::downgrade(&l));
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
    /// files.
    pub fn catch_up(&self) {
        self.core.search.store(true, Relaxed);
        self.core.round(&self.seeker, true);
    }
}

impl Drop for Umodex {
    fn drop(&mut self) {
        self.core.stop.store(true, Relaxed);
        self.core.wake();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        // Nobody sees where files go from now on.
        self.core.note_again(&self.seeker, None);
    }
}

impl Core {
    fn read(&self) -> RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, State> {
        self.state.write().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn wake(&self) {
        *lock(&self.work) = true;
        self.wake.notify_all();
    }

    /// The disks are other ones now, or their entries have other numbers.
    fn disks(&self, disks: &[&Disk]) {
        lock(&self.places).disks = disks.iter().map(|d| (d.about.number.clone(), d.about.root.clone())).collect();
        self.write().bind(disks);
    }

    /// The searches that are open. They may only be told while none of the locks is held.
    fn lives(&self) -> Vec<Arc<Live>> {
        let mut l = lock(&self.lives);
        l.retain(|l| l.strong_count() > 0);
        l.iter().filter_map(Weak::upgrade).collect()
    }

    /// A disk has changed. The searches that are open are told after this.
    fn event(&self, e: &Event, v: View) {
        match e {
            Event::Changed(at, c) => {
                let (moved, wake) = v.with(|disks| {
                    let Some(d) = disks.get(*at) else { return (vec![], false) };
                    let mut s = self.write();
                    s.touched(c.came.iter().chain(&c.went).chain(&c.other).map(|e| d.path(*e)));
                    let version = s.version;
                    let moved = s.changed(d, c);
                    if s.version != version {
                        self.news.store(true, Relaxed);
                    }
                    (moved, s.version != version || !s.companions.dirty.is_empty())
                });
                if wake {
                    self.wake();
                }
                if !c.came.is_empty() {
                    self.search.store(true, Relaxed);
                }
                if !moved.is_empty() {
                    lock(&self.moved).extend(moved);
                    self.wake();
                }
            }
            Event::Disks | Event::Again(_) => {
                v.with(|disks| self.disks(disks));
                self.news.store(true, Relaxed);
                self.search.store(true, Relaxed);
                self.companions.store(true, Relaxed);
                self.wake();
                if matches!(e, Event::Disks) {
                    (self.tell)(&News::Disks);
                }
            }
        }
    }

    fn say(&self, acts: Vec<Act>, seeker: &Seeker) -> Result<(), String> {
        if acts.is_empty() {
            return Ok(());
        }
        let mut logs = lock(&self.logs);
        // On the disk first: nobody should see what would be gone after a crash.
        let acts = logs.write(acts)?;
        let told = {
            let mut s = self.write();
            logs.take_in(&acts, &mut |a, device, told| s.act(a, device, told))?
        };
        drop(logs);
        self.told(told, seeker);
        Ok(())
    }

    /// After something was said, here or on another device.
    fn told(&self, told: items::Told, seeker: &Seeker) {
        if told.items.is_empty() {
            return;
        }
        let ids = seeker.with(|disks| {
            let mut s = self.write();
            s.told(&told.items, disks);
            told.items.iter().map(|n| s.items.list[*n as usize].id).collect()
        });
        self.items_changed(ids, seeker);
    }

    fn work(&self, seeker: &Seeker) {
        let mut all = Instant::now();
        while !self.stop.load(Relaxed) {
            if self.news.swap(false, Relaxed) {
                self.lives().iter().for_each(|l| l.items_changed());
            }
            self.round(seeker, all.elapsed() > Duration::from_secs(60));
            if all.elapsed() > Duration::from_secs(60) {
                all = Instant::now();
            }
            let wait = self.lives().iter().filter_map(|l| l.time_goes_on()).min();
            let g = lock(&self.work);
            *self.wake.wait_timeout_while(g, wait.unwrap_or(Duration::from_secs(2)).min(Duration::from_secs(2)), |w| !*w).unwrap_or_else(|e| e.into_inner()).0 = false;
        }
    }

    /// `all`: looks at the old logs too, which hardly ever change.
    fn round(&self, seeker: &Seeker, all: bool) {
        let moved = std::mem::take(&mut *lock(&self.moved));
        if !moved.is_empty() {
            let acts = {
                let s = self.read();
                moved.into_iter().map(|m| moved_act(&s, m)).collect()
            };
            if let Err(e) = self.say(acts, seeker) {
                eprintln!("umodex: {e}");
            }
        }
        let told = {
            let mut logs = lock(&self.logs);
            let new = logs.new_lines(all);
            if new.is_empty() {
                None
            } else {
                let mut s = self.write();
                Some(logs.take(new, &mut |a, device, told| s.act(a, device, told)))
            }
        };
        if let Some(t) = told {
            self.told(t, seeker);
            self.search.store(true, Relaxed);
        }
        self.read_companions(seeker);
        if self.search.swap(false, Relaxed) {
            self.find_missing(seeker);
        }
        self.note_again(seeker, Some(A_DAY));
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
                let new = |((n, id, _), of): (&(u32, Id, String), Target)| Some(Act { item: Some(id_text(*id)), by: Some("umodex".into()), of: Some(s.was_read(*n, of)?), ..Default::default() });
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
                l.extend(self.read().to_read(companion::all(disks)));
            }
            l
        });
        if list.is_empty() {
            return;
        }
        use rayon::prelude::*;
        // Reading many small files at the same time is quicker, and nobody has to wait for it.
        let here = lock(&self.places).clone();
        let read: Vec<companion::Read> = list.par_iter().with_max_len(1).map(|(p, t)| companion::read(p, *t, &here)).collect();
        let ids = seeker.with(|disks| {
            let spread: Vec<_> = read.iter().map(|r| if r.each.is_empty() { vec![] } else { companion::spread(r, disks) }).collect();
            let mut s = self.write();
            let mut l: Vec<u32> = read.into_iter().zip(spread).flat_map(|(r, x)| s.give(r, x, disks)).collect();
            l.sort_unstable();
            l.dedup();
            l.into_iter().map(|n| s.items.list[n as usize].id).collect::<Vec<_>>()
        });
        if !ids.is_empty() {
            self.items_changed(ids, seeker);
        }
    }

    fn items_changed(&self, ids: Vec<Id>, seeker: &Seeker) {
        seeker.others_changed();
        self.lives().iter().for_each(|l| l.items_changed());
        (self.tell)(&News::Items(ids));
    }

    /// Looks for the files of items that aren't where they were, or that only another device has said something about.
    fn find_missing(&self, seeker: &Seeker) {
        let guesses = seeker.with(|disks| {
            let s = self.read();
            let l = s.searched();
            if l.is_empty() { vec![] } else { s.guesses(&l, disks) }
        });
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
            // Reading a little of it says whether it is the same.
            let same = |g: &Guess| {
                g.how == 4
                    || match &of.quick.1 {
                        Some(q) if g.how > 1 => anchor::quick(&g.path).is_ok_and(|x| x == *q),
                        // NTFS never gives a number twice.
                        _ => g.how >= 3 && of.quick.1.is_none() || seekore::sys::number_of(&g.path).is_some_and(|n| n.system == "ntfs" && of.ids.iter().any(|i| i.1 == n.to_string())),
                    }
            };
            // What these files are already.
            let taken: Vec<Option<(Id, items::Of)>> = seeker.with(|disks| {
                let s = self.read();
                let at = |g: &Guess| s.all_at(disks.iter().find(|d| d.stamp == g.stamp)?, g.entry).find(|n| !s.is_made(*n) && s.part_of(*n) == s.part_of(g.item)).map(|n| &s.items.list[n as usize]);
                l.iter().map(|g| at(g).map(|i| (i.id, i.of.as_deref().cloned().unwrap_or_default()))).collect()
            });
            // One that was a file on this device is none of its copies that are items themselves.
            let was_here = of.path(self.read().device).is_some();
            let mut good = l.iter().zip(&taken).filter(|(g, t)| (t.is_none() || !was_here) && same(g));
            let Some((g, taken)) = good.next() else { continue };
            let Some((other, its)) = taken else {
                acts.push(Act { item: Some(id_text(id)), by: by.clone(), of: anchor::target(&g.path, true), ..Default::default() });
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

const A_MINUTE: Micros = 60_000_000;
const A_DAY: Micros = 24 * 60 * A_MINUTE;

fn moved_act(s: &State, m: Moved) -> Act {
    let by = Some("umodex".to_string());
    match m {
        Moved::Folder(from, to) => Act { by, moved: Some(umodo_formats::types::info::Moved { from, to, ..Default::default() }), ..Default::default() },
        Moved::Item(n, path) => {
            let i = &s.items.list[n as usize];
            let old = i.of.as_ref().and_then(|o| o.path(s.device)).unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
            let folder = s.placed(n).folder;
            let mut of = Target::default();
            if !old.is_empty() && path.rsplit('/').next() != Some(&old) {
                of.names.push(old);
            }
            *(if folder { &mut of.folder } else { &mut of.file }) = Some(path);
            Act { by, item: Some(id_text(i.id)), of: Some(of), ..Default::default() }
        }
    }
}

/// The ID in a text, if it is one.
pub fn id(text: &str) -> Option<Id> {
    read_id(text)
}

/// The examples in the README are compiled with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
