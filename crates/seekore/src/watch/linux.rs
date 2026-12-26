//! Linux and Android. Anybody may ask to be told of changes in a folder (inotify), one folder at a time, and up to a
//! number of folders that the system sets. Whoever is root can ask for a whole disk at once (fanotify), which costs
//! nothing per folder.

use super::{Kept, Round, State};
use crate::disk::NONE;
use crate::sys::{Dir, Look, look};
use rustc_hash::FxHashMap;
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Wakes whoever waits for changes, to stop or to read everything again.
pub(super) struct Stop(OwnedFd);

fn error() -> String {
    std::io::Error::last_os_error().to_string()
}

fn own(fd: i32) -> Result<OwnedFd, String> {
    if fd < 0 { Err(error()) } else { Ok(unsafe { OwnedFd::from_raw_fd(fd) }) }
}

impl Stop {
    pub fn new() -> Result<Stop, String> {
        own(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) }).map(Stop)
    }

    /// For good: whoever waits comes back at once from now on.
    pub fn now(&self) {
        self.wake();
    }

    pub fn wake(&self) {
        unsafe { libc::write(self.0.as_raw_fd(), 1u64.to_ne_bytes().as_ptr() as *const _, 8) };
    }

    fn quiet(&self) {
        let mut b = [0u8; 8];
        unsafe { libc::read(self.0.as_raw_fd(), b.as_mut_ptr() as *mut _, 8) };
    }

    pub fn wait(&self, most: Duration) {
        if wait(&[self.0.as_raw_fd()], most) == Some(0) {
            self.quiet();
        }
    }
}

/// Waits until one of these has something: which one, or none if the time is up.
fn wait(fds: &[i32], most: Duration) -> Option<usize> {
    let mut p: Vec<libc::pollfd> = fds.iter().map(|fd| libc::pollfd { fd: *fd, events: libc::POLLIN, revents: 0 }).collect();
    let n = unsafe { libc::poll(p.as_mut_ptr(), p.len() as _, most.as_millis().min(1 << 30) as i32) };
    if n > 0 { p.iter().position(|p| p.revents != 0) } else { None }
}

/// Something that was heard.
enum Heard {
    /// inotify: the number of the watch, what happened, the number that both ends of a move share, the name.
    Watch(i32, u32, u32, Vec<u8>),
    /// fanotify: a name in a folder, and for a move the other folder and name.
    Disk(Vec<u8>, Vec<u8>, Option<(Vec<u8>, Vec<u8>)>),
}

#[derive(Default)]
struct Ear {
    heard: Mutex<Vec<Heard>>,
    /// Too much at once: some of it is lost.
    lost: AtomicBool,
}

/// Reads the disk and keeps up with it, until it is told to stop or has to start again.
pub(super) fn keep(k: &Kept) -> Result<(), String> {
    match Whole::new(&k.root) {
        Some(w) => with(k, w.fd.as_raw_fd(), &w, parse_whole),
        None => {
            let fd = own(unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) })?;
            let w = Watches { fd: fd.as_raw_fd(), of: Default::default(), left: AtomicU32::new(0), full: AtomicBool::new(false) };
            with(k, fd.as_raw_fd(), &w, parse_watches)
        }
    }
}

/// The two ways to hear of changes, as far as they differ.
trait Way: Sync {
    /// Called for each folder before it is read.
    fn folder(&self, _: &Dir, _: u32) {}
    /// The folders that were just read have these numbers in the index.
    fn numbers(&self, _: &mut dyn Iterator<Item = (u32, u32)>) {}
    /// All folders have new numbers.
    fn renumber(&self, _: &[u32]) {}
    /// Folders have gone.
    fn gone(&self, _: &Kept) {}
    fn take(&self, r: &mut Round, l: Vec<Heard>);
    /// How often to look at folders that can't be watched, and which.
    fn blind(&self, _: &Kept) -> Vec<u32> {
        vec![]
    }
}

fn with(k: &Kept, fd: i32, w: &dyn Way, parse: fn(&[u8], &Ear, &mut Vec<Heard>)) -> Result<(), String> {
    let ear = Ear::default();
    let (some, end) = (Stop::new()?, Stop::new()?);
    std::thread::scope(|s| {
        // One thread does nothing but listen, from before the first folder is read until the end.
        s.spawn(|| {
            let mut buf = vec![0u64; 1 << 15];
            loop {
                if wait(&[fd, end.0.as_raw_fd()], Duration::from_secs(1 << 20)) == Some(1) {
                    break;
                }
                let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut _, buf.len() * 8) };
                if n <= 0 {
                    if n < 0 && matches!(std::io::Error::last_os_error().kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) {
                        continue;
                    }
                    ear.lost.store(true, Relaxed);
                    some.wake();
                    break;
                }
                let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize) };
                let mut l = ear.heard.lock().unwrap_or_else(|e| e.into_inner());
                parse(b, &ear, &mut l);
                drop(l);
                some.wake();
            }
        });
        let r = follow(k, w, &ear, &some);
        end.now();
        r
    })
}

fn follow(k: &Kept, w: &dyn Way, ear: &Ear, some: &Stop) -> Result<(), String> {
    let found = k.read_all(&|d, n| w.folder(d, n))?;
    let each = |d: &Dir, n: u32| w.folder(d, n);
    let mut r = Round::new(k, &each);
    r.folders = found.numbers.iter().enumerate().filter(|x| *x.1 != NONE).map(|(a, b)| (a as u32, *b)).collect();
    r.miss(&found.missed, 0);
    w.numbers(&mut r.folders.drain(..));
    k.put(found.disk);
    k.set_state(State::Ready);
    let mut last = Instant::now();
    loop {
        let most = Duration::from_millis(if r.waits() { 50 } else { 2000 });
        let quiet = match wait(&[some.0.as_raw_fd(), k.stop.0.as_raw_fd()], most) {
            Some(1) => {
                k.stop.quiet();
                return Ok(());
            }
            Some(_) => {
                some.quiet();
                std::thread::sleep(Duration::from_millis(30));
                false
            }
            None => !r.waits(),
        };
        if ear.lost.load(Relaxed) || k.again.load(Relaxed) {
            return Ok(());
        }
        let l = std::mem::take(&mut *ear.heard.lock().unwrap_or_else(|e| e.into_inner()));
        if quiet && last.elapsed() > Duration::from_secs(30) {
            last = Instant::now();
            look_around(&mut r, w.blind(k));
        }
        w.take(&mut r, l);
        r.finish();
        w.numbers(&mut r.folders.drain(..));
        w.gone(k);
        k.tidy(quiet, |to| {
            w.renumber(to);
            r.renumber(to);
        });
    }
}

/// Folders that nobody reports about: their time says whether something came or went.
fn look_around(r: &mut Round, folders: Vec<u32>) {
    for n in folders {
        let (e, path, time) = {
            let d = r.kept.disk();
            match d.dirs.get(n as usize) {
                Some(e) if *e != NONE => (*e, d.path_bytes(*e), d.meta_but_id(*e).time),
                _ => continue,
            }
        };
        let Look::There(m, _) = look(&path) else { continue };
        // Times count in seconds: what changed in the same one could have been missed.
        if m.time == time && (m.time as u64) < crate::scan::now() as u64 / 1_000_000 - 60 {
            continue;
        }
        let Ok(dir) = Dir::open(&path) else { continue };
        let (l, _) = crate::scan::listing(&dir);
        l.iter().for_each(|x| r.look(n, &x.0));
        let d = r.kept.disk();
        let old: Vec<Vec<u8>> = d.kids(e).into_iter().map(|e| d.name_bytes(e).into_owned()).collect();
        drop(d);
        old.iter().for_each(|x| r.look(n, x));
        r.kept.change().change(e, m, &mut r.out);
    }
}

/// inotify: a watch on every folder.
struct Watches {
    fd: i32,
    /// While folders are read: (watch, the folder's number in the walk). Afterwards: the watch and the number in the
    /// index.
    of: Mutex<(Vec<(i32, u32)>, FxHashMap<i32, u32>, Vec<u32>)>,
    left: AtomicU32,
    /// No more watches can be had.
    full: AtomicBool,
}

const WHAT: u32 = libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVED_FROM | libc::IN_MOVED_TO | libc::IN_CLOSE_WRITE | libc::IN_ATTRIB | libc::IN_ONLYDIR | libc::IN_EXCL_UNLINK;

fn parse_watches(b: &[u8], ear: &Ear, l: &mut Vec<Heard>) {
    let at = |o: usize| u32::from_ne_bytes(b[o..o + 4].try_into().unwrap());
    let mut o = 0;
    while o + 16 <= b.len() {
        let (wd, mask, cookie, len) = (at(o) as i32, at(o + 4), at(o + 8), at(o + 12) as usize);
        if mask & libc::IN_Q_OVERFLOW != 0 {
            ear.lost.store(true, Relaxed);
        }
        let name = &b[o + 16..(o + 16 + len).min(b.len())];
        l.push(Heard::Watch(wd, mask, cookie, name[..memchr::memchr(0, name).unwrap_or(name.len())].to_vec()));
        o += 16 + len;
    }
}

impl Way for Watches {
    fn folder(&self, d: &Dir, n: u32) {
        let mut wd = -1;
        if !self.full.load(Relaxed) {
            // The open folder itself, whatever its path is by now.
            let p = CString::new(format!("/proc/self/fd/{}", d.fd())).unwrap_or_default();
            wd = unsafe { libc::inotify_add_watch(self.fd, p.as_ptr(), WHAT) };
            if wd < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOSPC) {
                self.full.store(true, Relaxed);
            }
        }
        if wd < 0 {
            self.left.fetch_add(1, Relaxed);
        }
        self.of.lock().unwrap_or_else(|e| e.into_inner()).0.push((wd, n));
    }

    fn numbers(&self, l: &mut dyn Iterator<Item = (u32, u32)>) {
        let mut of = self.of.lock().unwrap_or_else(|e| e.into_inner());
        let (seen, map, blind) = &mut *of;
        if seen.is_empty() {
            return;
        }
        // Several walks can have used the same numbers; they come in their order.
        let mut by: FxHashMap<u32, Vec<i32>> = FxHashMap::default();
        seen.drain(..).rev().for_each(|(wd, n)| by.entry(n).or_default().push(wd));
        for (a, b) in l {
            match by.get_mut(&a).and_then(Vec::pop) {
                Some(-1) => blind.push(b),
                Some(wd) => drop(map.insert(wd, b)),
                None => {}
            }
        }
    }

    fn renumber(&self, to: &[u32]) {
        let mut of = self.of.lock().unwrap_or_else(|e| e.into_inner());
        let new = |n: u32| to.get(n as usize).copied().unwrap_or(NONE);
        of.1.values_mut().for_each(|n| *n = new(*n));
        of.2.iter_mut().for_each(|n| *n = new(*n));
        of.1.retain(|_, n| *n != NONE);
        of.2.retain(|n| *n != NONE);
    }

    fn gone(&self, k: &Kept) {
        // Folders that were deleted lose their watch by themselves; those that were moved away keep it.
        let d = k.disk();
        let mut of = self.of.lock().unwrap_or_else(|e| e.into_inner());
        if of.1.len() <= d.folders() {
            return;
        }
        of.1.retain(|wd, n| {
            let there = d.dirs.get(*n as usize).is_some_and(|e| *e != NONE);
            if !there {
                unsafe { libc::inotify_rm_watch(self.fd, *wd as _) };
            }
            there
        });
        of.2.retain(|n| d.dirs.get(*n as usize).is_some_and(|e| *e != NONE));
    }

    fn take(&self, r: &mut Round, l: Vec<Heard>) {
        let mut from: FxHashMap<u32, (u32, Vec<u8>)> = FxHashMap::default();
        for h in l {
            let Heard::Watch(wd, mask, cookie, name) = h else { continue };
            let n = {
                let mut of = self.of.lock().unwrap_or_else(|e| e.into_inner());
                if mask & libc::IN_IGNORED != 0 {
                    of.1.remove(&wd);
                    continue;
                }
                of.1.get(&wd).copied()
            };
            let n = match n {
                Some(n) => n,
                None => {
                    // A folder that is new itself: what is known of it so far has to go into the index first.
                    r.flush();
                    self.numbers(&mut r.folders.drain(..));
                    match self.of.lock().unwrap_or_else(|e| e.into_inner()).1.get(&wd) {
                        Some(n) => *n,
                        None => continue,
                    }
                }
            };
            if name.is_empty() {
                // The folder itself has other attributes; the one that it is in says so too.
                continue;
            }
            if mask & libc::IN_MOVED_FROM != 0 {
                from.insert(cookie, (n, name));
            } else if let Some(f) = from.remove(&cookie).filter(|_| mask & libc::IN_MOVED_TO != 0) {
                r.moved((f.0, &f.1), (n, &name));
            } else {
                r.look(n, &name);
            }
        }
        // Moved to where nobody watches, or the other end comes with the next reading and will be taken as new.
        from.into_values().for_each(|(n, name)| r.look(n, &name));
    }

    fn blind(&self, _: &Kept) -> Vec<u32> {
        self.of.lock().unwrap_or_else(|e| e.into_inner()).2.clone()
    }
}

/// fanotify: one report for everything on a disk.
struct Whole {
    fd: OwnedFd,
    /// For asking where a folder is, by what the report calls it.
    root: OwnedFd,
    known: Mutex<FxHashMap<Vec<u8>, u32>>,
}

const FAN_REPORT_DFID_NAME: u32 = 0xC00;
const FAN_MARK_FILESYSTEM: u32 = 0x100;
const FAN_RENAME: u64 = 0x1000_0000;
const FAN_ONDIR: u64 = 0x4000_0000;
/// Created, deleted, closed after writing, other attributes.
const FAN_WHAT: u64 = 0x100 | 0x200 | 0x8 | 0x4 | FAN_ONDIR;
const FAN_MOVED: u64 = 0x40 | 0x80;

impl Whole {
    /// None: not allowed, or this kernel or disk can't do it.
    fn new(root: &str) -> Option<Whole> {
        if unsafe { libc::geteuid() } != 0 || std::env::var_os("SEEKORE_INOTIFY").is_some() {
            return None;
        }
        let fd = own(unsafe { libc::syscall(libc::SYS_fanotify_init, FAN_REPORT_DFID_NAME | 1 | 2, libc::O_RDONLY | libc::O_CLOEXEC | libc::O_LARGEFILE) } as i32).ok()?;
        let places = crate::sys::Dir::open(root.as_bytes()).ok()?.places();
        for p in &places {
            let p = CString::new(p.as_slice()).ok()?;
            let mark = |what: u64| mark(fd.as_raw_fd(), what, &p) == 0;
            // Both ends of a move at once, since Linux 5.17.
            if !mark(FAN_WHAT | FAN_RENAME) && !mark(FAN_WHAT | FAN_MOVED) {
                return None;
            }
        }
        let p = CString::new(root).ok()?;
        let root = own(unsafe { libc::open(p.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) }).ok()?;
        Some(Whole { fd, root, known: Default::default() })
    }

    /// Where a folder is now, and the number that it has on the disk, from how the report calls it.
    fn path(&self, folder: &[u8]) -> Option<(Vec<u8>, u32)> {
        // The number of the disk (8 bytes), then what the system calls a handle: its length, its kind, its bytes.
        let mut h: Vec<u32> = folder[8..].chunks(4).map(|c| c.iter().rev().fold(0, |n, b| n << 8 | *b as u32)).collect();
        h.resize(h.len() + 2, 0);
        let fd = own(unsafe { libc::syscall(libc::SYS_open_by_handle_at, self.root.as_raw_fd(), h.as_mut_ptr(), libc::O_PATH | libc::O_CLOEXEC) } as i32).ok()?;
        use std::os::unix::ffi::OsStringExt;
        let p = std::fs::read_link(format!("/proc/self/fd/{}", fd.as_raw_fd())).ok()?.into_os_string().into_vec();
        let mut s: libc::stat64 = unsafe { std::mem::zeroed() };
        let ok = unsafe { libc::fstat64(fd.as_raw_fd(), &mut s) } == 0;
        (ok && p.starts_with(b"/") && !p.ends_with(b" (deleted)")).then_some((p, s.st_ino as u32))
    }

    /// The number of the folder in the index.
    fn number(&self, r: &mut Round, folder: &[u8]) -> Option<u32> {
        let there = |r: &Round, n: u32| r.kept.disk().dirs.get(n as usize).is_some_and(|e| *e != NONE);
        if let Some(n) = self.known.lock().unwrap_or_else(|e| e.into_inner()).get(folder).copied() {
            if there(r, n) {
                return Some(n);
            }
        }
        for again in [false, true] {
            if again {
                // It may be new itself, and only be reported so far.
                r.flush();
            }
            // Its path can be further on than the index, its number can't.
            let (path, id) = self.path(folder)?;
            let d = r.kept.disk();
            let crate::disk::Ids::ByEntry(ids) = &d.ids else { return None };
            let mut l = d.dirs.iter().enumerate().filter(|x| *x.1 != NONE && ids[*x.1 as usize] == id);
            let n = match (l.next(), l.next()) {
                (Some(x), None) => Some(x.0 as u32),
                // Several disks can use the same numbers.
                (Some(_), Some(_)) => d.find_exact(&path).filter(|x| x.1 == path.len()).and_then(|x| d.folder(x.0)),
                _ => None,
            };
            if let Some(n) = n {
                self.known.lock().unwrap_or_else(|e| e.into_inner()).insert(folder.to_vec(), n);
                return Some(n);
            }
        }
        None
    }
}

#[cfg(target_pointer_width = "64")]
fn mark(fd: i32, what: u64, p: &CString) -> i64 {
    unsafe { libc::syscall(libc::SYS_fanotify_mark, fd, 1 | FAN_MARK_FILESYSTEM, what, libc::AT_FDCWD, p.as_ptr()) }
}

#[cfg(not(target_pointer_width = "64"))]
fn mark(fd: i32, what: u64, p: &CString) -> i32 {
    // The number has 64 bits and goes in two halves.
    unsafe { libc::syscall(libc::SYS_fanotify_mark, fd, 1 | FAN_MARK_FILESYSTEM, what as u32, (what >> 32) as u32, libc::AT_FDCWD, p.as_ptr()) }
}

fn parse_whole(b: &[u8], ear: &Ear, l: &mut Vec<Heard>) {
    let mut o = 0;
    while o + 24 <= b.len() {
        let len = u32::from_ne_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let head = u16::from_ne_bytes([b[o + 6], b[o + 7]]) as usize;
        let mask = u64::from_ne_bytes(b[o + 8..o + 16].try_into().unwrap());
        if len < 24 || o + len > b.len() {
            break;
        }
        if mask & 0x4000 != 0 {
            ear.lost.store(true, Relaxed);
        }
        let (mut one, mut old, mut new) = (None, None, None);
        let mut i = o + head;
        while i + 4 <= o + len {
            let (kind, n) = (b[i], u16::from_ne_bytes([b[i + 2], b[i + 3]]) as usize);
            if n < 20 || i + n > o + len {
                break;
            }
            let x = &b[i + 4..i + n];
            let h = u32::from_ne_bytes(x[8..12].try_into().unwrap()) as usize;
            if 16 + h <= x.len() {
                let name = &x[16 + h..];
                let name = &name[..memchr::memchr(0, name).unwrap_or(name.len())];
                let y = Some((x[..16 + h].to_vec(), name.to_vec()));
                match kind {
                    2 => one = y,
                    10 => old = y,
                    12 => new = y,
                    _ => {}
                }
            }
            i += n;
        }
        match (one, old, new) {
            (_, Some(a), Some(b)) => l.push(Heard::Disk(a.0, a.1, Some(b))),
            // `.` is the folder itself.
            (Some(a), ..) if a.1 != b"." => l.push(Heard::Disk(a.0, a.1, None)),
            _ => {}
        }
        o += len;
    }
}

impl Way for Whole {
    fn renumber(&self, to: &[u32]) {
        let mut k = self.known.lock().unwrap_or_else(|e| e.into_inner());
        k.values_mut().for_each(|n| *n = to.get(*n as usize).copied().unwrap_or(NONE));
        k.retain(|_, n| *n != NONE);
    }

    fn take(&self, r: &mut Round, l: Vec<Heard>) {
        for h in l {
            let Heard::Disk(folder, name, to) = h else { continue };
            let n = self.number(r, &folder);
            let Some((other, new)) = to else {
                if let Some(n) = n {
                    r.look(n, &name);
                }
                continue;
            };
            match (n, self.number(r, &other)) {
                (Some(a), Some(b)) => r.moved((a, &name), (b, &new)),
                (Some(a), None) => r.look(a, &name),
                (None, Some(b)) => r.look(b, &new),
                _ => {}
            }
        }
    }
}
