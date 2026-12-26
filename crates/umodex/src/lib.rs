//! Umodex: Umodo's index.
//!
//! Files are found by [`seekore`]. Umodex adds what is said about them, by people, apps and agents: infos such as ratings
//! and tags, what kind of thing they are, and what belongs together. It does the same for things that aren't files.
//!
//! What was said stands in logs, one per device and month ([`log`]), from which the items are put together ([`items`]).
//! [`bind`] knows which files on this device they are, [`find`] searches them.

pub mod anchor;
pub mod bind;
pub mod companion;
pub mod find;
pub mod items;
pub mod link;
pub mod log;
pub mod results;
pub mod serve;

use bind::{Moved, State};
use find::Say;
use items::{Id, id_text, new_id, read_id};
use log::Logs;
use results::{Live, Results, Sort};
use seekore::disk::Disk;
use seekore::seeker::{Event, Seeker, View};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use umodo_formats::time::now;
use umodo_formats::types::common::Target;
use umodo_formats::types::info::Act;

/// Where everything is.
#[derive(Clone, Debug, Default)]
pub struct Setup {
    /// The folder with the logs of all devices, `your-stuff/umodex`.
    pub logs: PathBuf,
    /// The name of this device: nobody else writes the logs in the folder of this name.
    pub device: String,
    /// Which files are indexed.
    pub files: seekore::seeker::Setup,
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
        let mut state = State::new(&setup.device);
        let mut logs = Logs::new(&setup.logs, &setup.device);
        let told = logs.refresh(&mut state.items);
        state.told(&told.items, &[]);
        let core = Arc::new(Core {
            state: Arc::new(RwLock::new(state)),
            logs: Mutex::new(logs),
            lives: Default::default(),
            moved: Default::default(),
            work: Default::default(),
            wake: Default::default(),
            search: AtomicBool::new(true),
            companions: AtomicBool::new(true),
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
        seeker.with(|d| core.write().bind(d));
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
        let path = path.replace('\\', "/");
        // One that only a companion speaks of has no lasting ID yet.
        if let Some(id) = self.id_of(&path).filter(|id| id >> 76 & 0xf != 8) {
            return Ok(Act { item: Some(id_text(id)), ..Default::default() });
        }
        let of = anchor::target(&path).ok_or_else(|| format!("there is nothing at {path}"))?;
        Ok(Act { item: Some(id_text(new_id(now()))), of: Some(of), ..Default::default() })
    }

    /// The item that a file is, if it is one.
    pub fn id_of(&self, path: &str) -> Option<Id> {
        self.seeker.with(|disks| {
            let s = self.core.read();
            let found = bind::disk_of(disks, path).and_then(|d| {
                let l = s.at(d, d.find_path(path)?);
                l.iter().copied().filter(|n| s.items.list[*n as usize].is_there()).min_by_key(|n| s.items.list[*n as usize].id)
            });
            // On a disk that isn't indexed, only the paths themselves can tell.
            found.or_else(|| s.with_path(path)).map(|n| s.items.list[n as usize].id)
        })
    }

    /// Searches once.
    pub fn search(&self, text: &str, sort: &Sort) -> Results {
        self.seeker.with(|d| Results::new(&self.core.state, text, sort, d))
    }

    /// Searches, and keeps the result up to date as long as it is held.
    pub fn live(&self, text: &str, sort: &Sort, tell: impl Fn(&Live) + Send + Sync + 'static) -> Arc<Live> {
        let l = Live::start(&self.seeker, self.core.state.clone(), text, sort, Box::new(tell));
        lock(&self.core.lives).push(Arc::downgrade(&l));
        l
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
    }
}

impl Core {
    fn read(&self) -> RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, State> {
        self.state.write().unwrap_or_else(|e| e.into_inner())
    }

    fn wake(&self) {
        *lock(&self.work) = true;
        self.wake.notify_all();
    }

    /// A disk has changed. The searches that are open are told after this.
    fn event(&self, e: &Event, v: View) {
        match e {
            Event::Changed(at, c) => {
                let (moved, dirty) = v.with(|disks| {
                    let Some(d) = disks.get(*at) else { return (vec![], false) };
                    let mut s = self.write();
                    s.touched(c.came.iter().chain(&c.went).chain(&c.other).map(|e| d.path(*e)));
                    (s.changed(d, c), !s.companions.dirty.is_empty())
                });
                if dirty {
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
                v.with(|disks| self.write().bind(disks));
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
            acts.iter().for_each(|a| s.bare(a, &logs.device));
            logs.take_in(&acts, &mut s.items)?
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
            self.round(seeker, all.elapsed() > Duration::from_secs(60));
            if all.elapsed() > Duration::from_secs(60) {
                all = Instant::now();
            }
            let g = lock(&self.work);
            *self.wake.wait_timeout_while(g, Duration::from_secs(2), |w| !*w).unwrap_or_else(|e| e.into_inner()).0 = false;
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
                let t = logs.take(new, &mut |a, device, told| {
                    s.bare(a, device);
                    s.items.act(a, device, told)
                });
                Some(t)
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
        let read: Vec<companion::Read> = list.par_iter().with_max_len(1).map(|(p, t)| companion::read(p, *t)).collect();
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
        lock(&self.lives).retain(|l| l.upgrade().map(|l| l.items_changed()).is_some());
        (self.tell)(&News::Items(ids));
    }

    /// Looks for the files of items that aren't where they were, or that only another device has said something about.
    fn find_missing(&self, seeker: &Seeker) {
        let guesses = seeker.with(|disks| {
            let s = self.read();
            let l = s.searched();
            if l.is_empty() { vec![] } else { s.guesses(&l, disks) }
        });
        let mut acts = vec![];
        let mut done = rustc_hash::FxHashSet::default();
        for g in guesses {
            if done.contains(&g.item) {
                continue;
            }
            let (quick, id) = {
                let s = self.read();
                let i = &s.items.list[g.item as usize];
                (i.of.as_ref().and_then(|o| o.quick.1.clone()), i.id)
            };
            // Reading a little of it says whether it is the same.
            let same = g.how == 4 || match &quick {
                Some(q) => anchor::quick(&g.path).is_ok_and(|x| x == *q),
                None => g.how >= 3,
            };
            if same {
                done.insert(g.item);
                let of = anchor::target(&g.path);
                acts.push(Act { item: Some(id_text(id)), by: Some("umodex".into()), of, ..Default::default() });
            }
        }
        if let Err(e) = self.say(acts, seeker) {
            eprintln!("umodex: {e}");
        }
    }
}

fn moved_act(s: &State, m: Moved) -> Act {
    let by = Some("umodex".to_string());
    match m {
        Moved::Folder(from, to) => Act { by, moved: Some(umodo_formats::types::info::Moved { from, to, ..Default::default() }), ..Default::default() },
        Moved::Item(n, path) => {
            let i = &s.items.list[n as usize];
            let old = i.of.as_ref().and_then(|o| o.path(s.device)).unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
            let folder = s.place[n as usize].folder;
            let mut of = Target::default();
            if !old.is_empty() && path.rsplit('/').next() != Some(&old) {
                of.names.push(old);
            }
            *(if folder { &mut of.folder } else { &mut of.file }) = Some(path);
            Act { by, item: Some(id_text(i.id)), of: Some(of), ..Default::default() }
        }
    }
}

impl State {
    /// Goes through all items, for a path on a disk that isn't indexed.
    fn with_path(&self, path: &str) -> Option<u32> {
        let f = umodo_formats::fold::fold(path);
        (0..self.items.list.len() as u32).find(|n| {
            let i = &self.items.list[*n as usize];
            i.is_there() && i.of.as_ref().and_then(|o| o.path(self.device)).is_some_and(|p| p.len() == path.len() && umodo_formats::fold::fold(p) == f)
        })
    }
}

/// The ID in a text, if it is one.
pub fn id(text: &str) -> Option<Id> {
    read_id(text)
}

/// For searching in files with what the items know.
pub fn others(state: Arc<RwLock<State>>) -> Say {
    Say(state)
}

/// All disks, as they are held for a search.
pub type Disks<'a> = [&'a Disk];
