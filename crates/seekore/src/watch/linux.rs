//! Linux and Android. Anybody may ask to be told of changes in a folder (inotify), one folder at a time, and up to a
//! number of folders that the system sets. Whoever is root can ask for a whole disk at once (fanotify), which costs
//! nothing per folder.

use super::{Ends, How, Kept, Round, State, poll};
use crate::disk::NONE;
use crate::sys::{Dir, Look, look};
use rustc_hash::{FxHashMap, FxHashSet};
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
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
    /// fanotify: a name in a folder, whether something has come or gone there, and for a move the other folder and name.
    Disk(Vec<u8>, Vec<u8>, bool, Option<(Vec<u8>, Vec<u8>)>),
}

#[derive(Default)]
struct Ear {
    heard: Mutex<Vec<Heard>>,
    /// Too much at once: some of it is lost.
    lost: AtomicBool,
}

/// Reads the disk and keeps up with it, until it is told to stop or has to start again.
pub(super) fn keep(k: &Kept) -> Result<(), String> {
    if k.options.poll.is_some() {
        return poll(k);
    }
    match Whole::new(&k.root) {
        Some(w) => with(k, w.fd.as_raw_fd(), &w, parse_whole),
        None => {
            let fd = own(unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) })?;
            let w = Watches::new(fd.as_raw_fd(), &k.root)?;
            with(k, fd.as_raw_fd(), &w, parse_watches)
        }
    }
}

/// The two ways to hear of changes, as far as they differ.
trait Way: Sync {
    /// Called for each folder before it is read.
    fn folder(&self, _: &Dir) {}
    /// Is this folder being watched?
    fn watched(&self, _: u32) -> bool {
        true
    }
    /// Returns whether more has to come before all of it can be used.
    fn take(&self, r: &mut Round, l: Vec<Heard>) -> bool;
    /// After each round, with the folders that there are now.
    fn after(&self, _: &mut Round) {}
    /// Folders that can't be watched.
    fn blind(&self) -> Vec<u32> {
        vec![]
    }
    /// The disk is gone.
    fn over(&self) -> bool {
        false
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
        let _ends = Ends(&end);
        follow(k, w, &ear, &some)
    })
}

fn follow(k: &Kept, w: &dyn Way, ear: &Ear, some: &Stop) -> Result<(), String> {
    let found = k.read_all(&|d| w.folder(d))?;
    k.put(found.disk);
    let (each, watched) = (|d: &Dir| w.folder(d), |id| w.watched(id));
    // Behind these, another program does the work, and says so before the system has taken note.
    let early = ["fuse", "sdcardfs", "nfs", "cifs", "smb3", "9p", "virtiofs"].iter().any(|s| k.disk().about.system.starts_with(s));
    let mut r = Round::new(k, How { numbers: true, early, each: &each, watched: &watched, ..Default::default() })?;
    r.miss(&found.missed, |_| None);
    let (mut last, mut more, mut ready, mut around) = (Instant::now(), false, false, 0);
    // So often the folders without a watch are looked at. Tests can't wait that long.
    let often = Duration::from_millis(std::env::var("SEEKORE_LOOK").ok().and_then(|m| m.parse().ok()).unwrap_or(30_000));
    loop {
        // What was reported while the disk was read is taken in at once.
        let most = if !ready {
            0
        } else if more {
            50
        } else {
            r.pause(often.min(Duration::from_secs(2))).as_millis() as u64
        };
        let quiet = match wait(&[k.stop.0.as_raw_fd(), some.0.as_raw_fd()], Duration::from_millis(most)) {
            Some(0) => {
                k.stop.quiet();
                return Ok(());
            }
            Some(_) => {
                some.quiet();
                std::thread::sleep(Duration::from_millis(30));
                false
            }
            None => ready && !more && !r.waits(),
        };
        if quiet {
            k.has_nothing_to_do();
        }
        if ear.lost.load(Relaxed) {
            k.lose_track();
        }
        if k.again.load(Relaxed) || w.over() || r.gone() {
            return Ok(());
        }
        let l = std::mem::take(&mut *ear.heard.lock().unwrap_or_else(|e| e.into_inner()));
        if last.elapsed() >= often {
            around += 1;
            look_around(&mut r, w.blind(), around % 20 == 0);
            last = Instant::now();
        }
        more = w.take(&mut r, l);
        r.finish();
        w.after(&mut r);
        if !ready {
            ready = true;
            k.set_state(State::Ready);
        }
        k.tidy(quiet, |to| r.renumber(to));
    }
}

/// Folders that nobody reports about: their time says whether something came or went. If only the contents of a file have
/// changed, it doesn't, so now and then all files in them are looked at.
fn look_around(r: &mut Round, folders: Vec<u32>, all: bool) {
    // Times count in seconds: what changed in the same one could have been missed.
    let long_ago = crate::scan::now() / 1_000_000 - 60;
    for id in folders {
        let l: Vec<(Vec<u8>, u32)> = {
            let d = r.kept.disk();
            r.places(&d, id).into_iter().map(|(n, p)| (p, d.meta_but_id(d.dirs[n as usize]).time)).collect()
        };
        for (path, time) in l {
            let Look::There(m) = look(&path) else { continue };
            if m.id != id || !all && m.time == time && (m.time as i64) < long_ago {
                continue;
            }
            r.list(id);
            // The folder's own time, by which it is known the next time.
            let i = path.iter().rposition(|c| *c == b'/').unwrap_or(0);
            if let Look::There(u) = look(&path[..i.max(1)]) {
                r.look(u.id, &path[i + 1..]);
            }
        }
    }
}

/// inotify: a watch on every folder.
struct Watches {
    fd: i32,
    of: Mutex<Of>,
    /// So many watches a user can have, if the system says it.
    most: usize,
    /// Below here, folders get the last watches.
    home: Vec<u8>,
    root: u32,
    over: AtomicBool,
}

#[derive(Default)]
struct Of {
    /// Which folder a watch is on, by its number on the disk.
    of: FxHashMap<i32, u32>,
    /// How many watches there are on a folder. The number of one that was deleted can be given again before all is read
    /// that was reported of the old one.
    on: FxHashMap<u32, u32>,
    /// Folders for which the system had no watch left.
    blind: FxHashSet<u32>,
    /// Moves of which only the first half was read so far.
    half: FxHashMap<u32, (u32, Vec<u8>, Instant)>,
    /// No more can be had.
    full: bool,
}

const WHAT: u32 = libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_CLOSE_WRITE
    | libc::IN_ATTRIB
    | libc::IN_ONLYDIR
    | libc::IN_EXCL_UNLINK;

fn parse_watches(b: &[u8], ear: &Ear, l: &mut Vec<Heard>) {
    let at = |o: usize| u32::from_ne_bytes(b[o..o + 4].try_into().unwrap());
    let mut o = 0;
    while o + 16 <= b.len() {
        let (wd, mask, cookie, len) = (at(o) as i32, at(o + 4), at(o + 8), at(o + 12) as usize);
        if mask & (libc::IN_Q_OVERFLOW | libc::IN_UNMOUNT) != 0 {
            ear.lost.store(true, Relaxed);
        }
        let name = &b[o + 16..(o + 16 + len).min(b.len())];
        l.push(Heard::Watch(wd, mask, cookie, name[..memchr::memchr(0, name).unwrap_or(name.len())].to_vec()));
        o += 16 + len;
    }
}

impl Watches {
    fn new(fd: i32, root: &str) -> Result<Watches, String> {
        let root = Dir::open(root.as_bytes()).map_err(|_| format!("{root} isn't there"))?.id;
        let most = std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches").ok().and_then(|s| s.trim().parse().ok()).unwrap_or(usize::MAX);
        let home = std::env::var("HOME").ok().filter(|h| h.len() > 1).unwrap_or_default().into_bytes();
        Ok(Watches { fd, of: Default::default(), most, home, root, over: AtomicBool::new(false) })
    }

    fn of(&self) -> std::sync::MutexGuard<'_, Of> {
        self.of.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Of {
    fn forget(&mut self, wd: i32) -> Option<u32> {
        let id = self.of.remove(&wd)?;
        if let Some(n) = self.on.get_mut(&id) {
            *n -= 1;
            if *n == 0 {
                self.on.remove(&id);
            }
        }
        Some(id)
    }
}

impl Way for Watches {
    fn folder(&self, d: &Dir) {
        let spare = {
            let of = self.of();
            // The last quarter is kept for the user's own files.
            !of.full && (of.of.len() < self.most / 4 * 3 || self.home.is_empty() || d.path.starts_with(&self.home))
        };
        let mut wd = -1;
        if spare {
            // The open folder itself, whatever its path is by now.
            let own = CString::new(format!("/proc/self/fd/{}", d.fd())).unwrap_or_default();
            wd = unsafe { libc::inotify_add_watch(self.fd, own.as_ptr(), WHAT) };
        }
        let error = std::io::Error::last_os_error().raw_os_error();
        let mut of = self.of();
        if wd >= 0 {
            // The same as before if it was watched already.
            if of.of.insert(wd, d.id) != Some(d.id) {
                *of.on.entry(d.id).or_default() += 1;
            }
            of.blind.remove(&d.id);
        } else {
            of.full |= spare && error == Some(libc::ENOSPC);
            of.blind.insert(d.id);
        }
    }

    fn watched(&self, id: u32) -> bool {
        let of = self.of();
        of.on.contains_key(&id) || of.blind.contains(&id)
    }

    fn take(&self, r: &mut Round, l: Vec<Heard>) -> bool {
        for h in l {
            let Heard::Watch(wd, mask, cookie, name) = h else { continue };
            let mut of = self.of();
            if mask & libc::IN_IGNORED != 0 {
                if of.forget(wd) == Some(self.root) && !of.on.contains_key(&self.root) {
                    self.over.store(true, Relaxed);
                }
                // So there is one to be had again.
                of.full = false;
                continue;
            }
            // Without a name it is about the folder itself; the one that it is in says so too.
            let Some(id) = of.of.get(&wd).copied().filter(|_| !name.is_empty()) else { continue };
            if mask & libc::IN_MOVED_FROM != 0 {
                of.half.insert(cookie, (id, name, Instant::now()));
                continue;
            }
            let from = if mask & libc::IN_MOVED_TO != 0 { of.half.remove(&cookie) } else { None };
            drop(of);
            match from {
                Some(f) => r.moved((f.0, &f.1), (id, &name)),
                None if mask & (libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVED_TO) != 0 => r.look_anew(id, &name),
                None => r.look(id, &name),
            }
        }
        // It was moved to where nobody watches, if the other half doesn't come soon.
        let mut of = self.of();
        let old: Vec<u32> = of.half.iter().filter(|h| h.1.2.elapsed() > Duration::from_millis(40)).map(|h| *h.0).collect();
        let old: Vec<_> = old.iter().filter_map(|h| of.half.remove(h)).collect();
        old.iter().for_each(|h| r.look_anew(h.0, &h.1));
        !of.half.is_empty()
    }

    fn after(&self, r: &mut Round) {
        // Folders that were deleted lose their watch by themselves; those that were moved away keep it.
        let mut of = self.of();
        let d = r.kept.disk();
        if r.waits() || of.of.len() < d.folders() / 8 * 9 + 1000 {
            return;
        }
        let there: FxHashSet<u32> = d.dirs.iter().filter(|e| **e != NONE).map(|e| d.id(*e)).collect();
        drop(d);
        let gone: Vec<i32> = of.of.iter().filter(|w| !there.contains(w.1)).map(|w| *w.0).collect();
        for wd in &gone {
            of.forget(*wd);
            unsafe { libc::inotify_rm_watch(self.fd, *wd as _) };
        }
        of.blind.retain(|id| there.contains(id));
        of.full &= gone.is_empty();
    }

    fn blind(&self) -> Vec<u32> {
        self.of().blind.iter().copied().collect()
    }

    fn over(&self) -> bool {
        self.over.load(Relaxed)
    }
}

/// fanotify: one report for everything on a disk.
struct Whole {
    fd: OwnedFd,
    /// For asking which folder it is, by what the report calls it.
    root: OwnedFd,
    known: Mutex<FxHashMap<Vec<u8>, u32>>,
}

const FAN_REPORT_DFID_NAME: u32 = 0xC00;
const FAN_MARK_FILESYSTEM: u32 = 0x100;
const FAN_RENAME: u64 = 0x1000_0000;
const FAN_ONDIR: u64 = 0x4000_0000;
/// Created, deleted.
const FAN_CAME: u64 = 0x100 | 0x200;
/// Those, closed after writing, other attributes.
const FAN_WHAT: u64 = FAN_CAME | 0x8 | 0x4 | FAN_ONDIR;
const FAN_MOVED: u64 = 0x40 | 0x80;

impl Whole {
    /// None: not allowed, or this kernel or disk can't do it.
    fn new(root: &str) -> Option<Whole> {
        if unsafe { libc::geteuid() } != 0 || std::env::var_os("SEEKORE_INOTIFY").is_some() {
            return None;
        }
        let fd =
            own(unsafe { libc::syscall(libc::SYS_fanotify_init, FAN_REPORT_DFID_NAME | 1 | 2, libc::O_RDONLY | libc::O_CLOEXEC | libc::O_LARGEFILE) } as i32)
                .ok()?;
        for p in &Dir::open(root.as_bytes()).ok()?.places() {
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

    /// The number that a folder has on the disk, from how the report calls it.
    fn id(&self, folder: &[u8]) -> Option<u32> {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(id) = known.get(folder) {
            return Some(*id);
        }
        // The number of the disk (8 bytes), then what the system calls a handle: its length, its kind, its bytes.
        let mut h: Vec<u32> = folder[8..].chunks(4).map(|c| c.iter().rev().fold(0, |n, b| n << 8 | *b as u32)).collect();
        h.resize(h.len() + 2, 0);
        // None: it was deleted meanwhile.
        let fd =
            own(unsafe { libc::syscall(libc::SYS_open_by_handle_at, self.root.as_raw_fd(), h.as_mut_ptr(), libc::O_PATH | libc::O_CLOEXEC) } as i32).ok()?;
        let id = crate::sys::id_of(&fd)?;
        if known.len() > 100_000 {
            known.clear();
        }
        known.insert(folder.to_vec(), id);
        Some(id)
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
            (_, Some(a), Some(b)) => l.push(Heard::Disk(a.0, a.1, false, Some(b))),
            // `.` is the folder itself.
            (Some(a), ..) if a.1 != b"." => l.push(Heard::Disk(a.0, a.1, mask & (FAN_CAME | FAN_MOVED) != 0, None)),
            _ => {}
        }
        o += len;
    }
}

impl Way for Whole {
    fn take(&self, r: &mut Round, l: Vec<Heard>) -> bool {
        for h in l {
            let Heard::Disk(folder, name, anew, to) = h else { continue };
            let to = to.map(|(f, n)| (self.id(&f), n));
            match (self.id(&folder), to) {
                (Some(a), Some((Some(b), new))) => r.moved((a, &name), (b, &new)),
                (Some(a), None) if !anew => r.look(a, &name),
                (Some(a), _) => r.look_anew(a, &name),
                (None, Some((Some(b), new))) => r.look_anew(b, &new),
                _ => {}
            }
        }
        false
    }
}
