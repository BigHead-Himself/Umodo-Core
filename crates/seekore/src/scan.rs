//! Reading a whole disk, or a folder with all that is below it.

use crate::build::{Batch, Numbers, build_numbered};
use crate::disk::{Disk, Meta, NONE, attr};
use crate::sys::{Dir, Fail, Opener, about};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use umodo_formats::fold::fold;

/// What to read, and what to leave out.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Folders that aren't indexed: a whole path (`C:/Windows/WinSxS`), or a name that is left out wherever it comes up
    /// (`node_modules`).
    pub skip: Vec<String>,
    /// Go through the folders, even if the table of all files could be read at once.
    pub by_folders: bool,
    /// How many folders are read at the same time; 0: as many as is good.
    pub threads: usize,
    /// Don't rely on being told of changes, but compare everything again after so long. For disks on other computers that
    /// don't tell.
    pub poll: Option<std::time::Duration>,
}

impl Options {
    pub(crate) fn skips(&self, path: &[u8]) -> bool {
        !self.skip.is_empty() && {
            let path = String::from_utf8_lossy(path);
            let whole = fold(&path);
            let name = whole.rsplit('/').next().unwrap_or("");
            self.skip.iter().any(|s| {
                let s = fold(&s.replace('\\', "/"));
                let s = s.trim_end_matches('/');
                if s.contains('/') { s == whole } else { s == name }
            })
        }
    }
}

/// How far a scan is, for whoever waits for it, and a way to stop it.
#[derive(Debug, Default)]
pub struct Progress {
    pub entries: AtomicUsize,
    pub closed: AtomicU32,
    pub stop: AtomicBool,
}

/// Reads everything below `root`, in whatever way is the quickest.
pub fn scan(root: &str, o: &Options, p: &Progress) -> Result<Disk, String> {
    best(root, o, p).map(|x| x.disk)
}

pub(crate) fn best(root: &str, o: &Options, p: &Progress) -> Result<Walked, String> {
    #[cfg(windows)]
    if !o.by_folders && o.skip.is_empty() {
        match crate::ntfs::scan(root, p) {
            Ok(disk) => return Ok(Walked { disk, numbers: vec![], missed: vec![] }),
            Err(crate::ntfs::No::NotHere) => {}
            Err(crate::ntfs::No::Broken(e)) => return Err(e),
        }
    }
    by_folders(root, o, p, &|_| {})
}

/// What came out of going through all folders.
pub(crate) struct Walked {
    pub disk: Disk,
    /// Which number each folder has in the index, by the number that it had in the walk.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub numbers: Vec<u32>,
    /// Folders that weren't there any more when their turn came.
    pub missed: Vec<Missed>,
}

/// The number that the folder had in the walk, and the one that it has on the disk.
pub(crate) type Missed = (u32, u32);

/// Goes through all folders. `each` is called for every folder before it is read.
pub(crate) fn by_folders(root: &str, o: &Options, p: &Progress, each: &(dyn Fn(&Dir) + Sync)) -> Result<Walked, String> {
    let mut a = about(root);
    a.how = "folders".into();
    a.read = now();
    #[cfg(windows)]
    {
        // What changes while the scan runs can be read in the journal afterwards.
        a.journal = crate::ntfs::journal(root).ok();
    }
    let top = Dir::open(root.as_bytes()).map_err(|f| if f == Fail::Gone { format!("{root} isn't there") } else { format!("{root} can't be read") })?;
    let meta = top.meta();
    let (batches, missed) = walk(top, 1, o, p, each);
    if p.stop.load(Relaxed) {
        return Err("stopped".into());
    }
    a.closed = p.closed.load(Relaxed);
    // On NTFS changes are told by the number of the file.
    let numbers = if a.journal.is_some() { Numbers::Records } else { Numbers::Any };
    let (disk, numbers) = build_numbered(a, 1, meta, numbers, batches);
    Ok(Walked { disk, numbers, missed })
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64)
}

struct Walk<'a> {
    o: &'a Options,
    p: &'a Progress,
    each: &'a (dyn Fn(&Dir) + Sync),
    next: AtomicU32,
    /// One for each thread.
    out: Vec<Mutex<Vec<Batch>>>,
    missed: Mutex<Vec<Missed>>,
}

/// Entries in one batch.
const BATCH: usize = 1 << 16;

/// Reads the folder and everything below it, many folders at a time. `first` is the number of the folder itself. Also
/// returns the folders that weren't there any more when their turn came.
pub(crate) fn walk(top: Dir, first: u32, o: &Options, p: &Progress, each: &(dyn Fn(&Dir) + Sync)) -> (Vec<Batch>, Vec<Missed>) {
    // Reading folders is mostly waiting, so more of them at a time than there are processors.
    let threads = if o.threads > 0 { o.threads } else { std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 16) };
    let w = Walk { o, p, each, next: AtomicU32::new(first + 1), out: (0..threads).map(|_| Default::default()).collect(), missed: Default::default() };
    // Small folders come up all the time while watching: those need no other threads.
    let (w, start, mut n) = (&w, Instant::now(), 0);
    let mut open = w.folder(&top, first);
    while n < 32
        && start.elapsed() < Duration::from_millis(20)
        && let Some(f) = open.pop()
    {
        open.extend(w.open(f));
        n += 1;
    }
    drop(top);
    if !open.is_empty() {
        match rayon::ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| format!("seekore-scan-{i}")).build() {
            Ok(pool) => pool.scope(|s| open.into_iter().for_each(|f| s.spawn(move |s| w.go_on(s, f)))),
            Err(_) => {
                while let Some(f) = open.pop() {
                    open.extend(w.open(f));
                }
            }
        }
    }
    let all = w.out.iter().flat_map(|m| std::mem::take(&mut *m.lock().unwrap_or_else(|e| e.into_inner()))).collect();
    (all, std::mem::take(&mut *w.missed.lock().unwrap_or_else(|e| e.into_inner())))
}

/// A folder that hasn't been read yet.
struct Below {
    path: Vec<u8>,
    opener: Opener,
    /// The number that it has in the walk, and the one on the disk.
    own: u32,
    id: u32,
}

impl Walk<'_> {
    /// Reads a folder, and those below it in other threads.
    fn go_on<'s>(&'s self, s: &rayon::Scope<'s>, f: Below) {
        for f in self.open(f) {
            s.spawn(move |s| self.go_on(s, f));
        }
    }

    fn open(&self, f: Below) -> Vec<Below> {
        match f.opener.open(&f.path, f.id) {
            Ok(d) => return self.folder(&d, f.own),
            Err(Fail::Closed) => drop(self.p.closed.fetch_add(1, Relaxed)),
            Err(Fail::Gone) => self.missed.lock().unwrap_or_else(|e| e.into_inner()).push((f.own, f.id)),
        }
        vec![]
    }

    /// Reads a folder. What comes back are those in it: each is only opened when its turn comes, so that there are never many open
    /// at a time.
    fn folder(&self, dir: &Dir, number: u32) -> Vec<Below> {
        if self.p.stop.load(Relaxed) {
            return vec![];
        }
        (self.each)(dir);
        let mut out = self.out[rayon::current_thread_index().unwrap_or(0) % self.out.len()].lock().unwrap_or_else(|e| e.into_inner());
        if out.last().is_none_or(|b| b.len() >= BATCH) {
            out.push(Batch::default());
        }
        let b = out.last_mut().unwrap();
        let from = b.len();
        let mut below = vec![];
        let r = dir.list(&mut |i| {
            let mut own = NONE;
            if i.meta.attr & attr::FOLDER != 0 {
                if !self.o.skip.is_empty() && self.o.skips(&crate::join(&dir.path, i.name)) {
                    return;
                }
                own = self.next.fetch_add(1, Relaxed);
                if i.enter {
                    below.push(Below { path: crate::join(&dir.path, i.name), opener: dir.opener(), own, id: i.meta.id });
                }
            }
            b.push(number, own, i.name, i.meta);
        });
        self.p.entries.fetch_add(b.len() - from, Relaxed);
        drop(out);
        match r {
            Err(Fail::Closed) => drop(self.p.closed.fetch_add(1, Relaxed)),
            Err(Fail::Gone) => self.missed.lock().unwrap_or_else(|e| e.into_inner()).push((number, dir.meta().id)),
            Ok(()) => {}
        }
        below
    }
}

/// What a folder holds now, itself not included.
pub(crate) fn listing(dir: &Dir) -> (Vec<(Vec<u8>, Meta, bool)>, Result<(), Fail>) {
    let mut l = vec![];
    let r = dir.list(&mut |i| l.push((i.name.to_vec(), i.meta, i.enter)));
    (l, r)
}
