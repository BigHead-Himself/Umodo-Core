//! Windows: on NTFS the disk's own journal says which files have changed, also while nobody was watching. On other
//! disks Windows tells it, as long as somebody listens.

use super::{Changed, Kept, Round, State};
use crate::disk::{Disk, Ids, Journal, Meta, NONE, attr};
use crate::ntfs::{self, Now, READ_JOURNAL, READ_JOURNAL_WITHOUT_NAMES, ROOT, Table};
use crate::sys::{Dir, Handle, Look, NtfsFile, by_number, last_error, look, open, u32_at};
use rustc_hash::FxHashMap;
use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::GENERIC_READ;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects};

/// Wakes whoever waits for changes, to stop or to read everything again.
pub(super) struct Stop(Handle);

fn event() -> Result<Handle, String> {
    let h = unsafe { CreateEventW(null(), 1, 0, null()) };
    if h.is_null() { Err(format!("error {}", last_error())) } else { Ok(Handle(h)) }
}

impl Stop {
    pub fn new() -> Result<Stop, String> {
        event().map(Stop)
    }

    /// For good: whoever waits comes back at once from now on.
    pub fn now(&self) {
        self.wake();
    }

    pub fn wake(&self) {
        unsafe { SetEvent(self.0.0) };
    }

    pub fn wait(&self, most: Duration) {
        unsafe {
            WaitForMultipleObjects(1, &self.0.0, 0, most.as_millis() as u32);
            ResetEvent(self.0.0);
        }
    }
}

/// Something that is asked of a disk and answered later.
struct Ask {
    o: Box<OVERLAPPED>,
    event: Handle,
}

impl Ask {
    fn new() -> Result<Ask, String> {
        let event = event()?;
        Ok(Ask { o: Box::new(unsafe { std::mem::zeroed() }), event })
    }

    fn ready(&mut self) -> *mut OVERLAPPED {
        *self.o = unsafe { std::mem::zeroed() };
        self.o.hEvent = self.event.0;
        &mut *self.o
    }

    /// Waits for the answer: how many bytes came. None: it was told to stop.
    fn answer(&mut self, h: &Handle, stop: &Stop) -> Result<Option<usize>, u32> {
        unsafe {
            let two = [self.event.0, stop.0.0];
            let stopped = WaitForMultipleObjects(2, two.as_ptr(), 0, u32::MAX) != 0;
            if stopped {
                CancelIoEx(h.0, &*self.o);
            }
            // Also after stopping: until it is over, Windows may still write into the buffer.
            let mut n = 0;
            let ok = GetOverlappedResult(h.0, &*self.o, &mut n, 1) != 0;
            if stopped {
                ResetEvent(stop.0.0);
                return Ok(None);
            }
            if ok { Ok(Some(n as usize)) } else { Err(last_error()) }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Reads the disk and keeps up with it, until it is told to stop or has to start again.
pub(super) fn keep(k: &Kept) -> Result<(), String> {
    let letter = k.root.get(..2).filter(|l| l.ends_with(':')).unwrap_or("");
    let system = crate::sys::about(&k.root).system;
    if system.is_empty() {
        return Err(format!("{} isn't there", k.root));
    }
    if system == "NTFS" {
        if let Some(j) = Source::open(letter) {
            return j.keep(k);
        }
    }
    listen(k)
}

/// Where changes on an NTFS disk come from.
struct Source {
    letter: String,
    /// The table of the disk, if it may be read: then names come from there.
    table: Option<Table>,
    root: Handle,
    /// For reading the journal, with answers that come later.
    journal: Handle,
    /// When a file was last found in no place that is known.
    lost: Cell<Option<Instant>>,
}

/// Is this path of the disk in the indexed folder?
fn below(root: &str, letter: &str, path: &[u8]) -> bool {
    let r = &root.as_bytes()[letter.len()..];
    let r = r.strip_suffix(b"/").unwrap_or(r);
    path.len() > r.len() && path[..r.len()].eq_ignore_ascii_case(r) && path[r.len()] == b'/'
}

/// Only changes that an index would show: contents, names, attributes, links. And that a file was closed, because its
/// size is often only right then.
const REASONS: u32 = 0x7 | 0x100 | 0x200 | 0x3000 | 0x8000 | 0x10000 | 0x60000 | 0x100000 | 0x8000_0000;
const CREATED: u32 = 0x100;
const MOVED: u32 = 0x3000;

/// What a file is like now, wherever that was asked.
enum State2 {
    /// With its names, each in a folder that is known by its number or by its path.
    There(Meta, Vec<(In, Vec<u8>)>),
    Gone,
    Closed,
}

enum In {
    Number(u32),
    Path(Vec<u8>),
}

impl Source {
    fn open(letter: &str) -> Option<Source> {
        let root = open(&wide(&format!("{letter}\\")), FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS).ok()?;
        ntfs::journal_of(&root).ok()?;
        let table = Table::open(letter).ok();
        let journal = match &table {
            Some(_) => open(&wide(&format!(r"\\.\{letter}")), GENERIC_READ, FILE_FLAG_OVERLAPPED),
            None => open(&wide(&format!("{letter}\\")), FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED),
        }
        .ok()?;
        Some(Source { letter: letter.into(), table, root, journal, lost: Cell::new(None) })
    }

    /// Reads what the journal has. `wait`: until there is something. None: told to stop.
    fn read(&self, j: Journal, wait: bool, buf: &mut [u64], ask: &mut Ask, stop: &Stop) -> Result<Option<usize>, u32> {
        let mut q = ntfs::question(j, wait);
        q[8..12].copy_from_slice(&REASONS.to_le_bytes());
        let code = if self.table.is_some() { READ_JOURNAL } else { READ_JOURNAL_WITHOUT_NAMES };
        let ok = unsafe { DeviceIoControl(self.journal.0, code, q.as_ptr() as *const c_void, 40, buf.as_mut_ptr() as *mut c_void, buf.len() as u32 * 8, null_mut(), ask.ready()) };
        if ok == 0 && last_error() != 997 {
            return Err(last_error());
        }
        ask.answer(&self.journal, stop)
    }

    fn keep(&self, k: &Kept) -> Result<(), String> {
        let mut ask = Ask::new()?;
        let mut buf = vec![0u64; 1 << 17];
        // Is what was kept from the last time good enough to go on from?
        let mut at = {
            let d = k.disk();
            let now = ntfs::journal_of(&self.root).map_err(|e| format!("the journal of {} can't be read (error {e})", self.letter))?;
            d.about.journal.filter(|j| j.id == now.0.id && j.next >= now.1 && j.next <= now.0.next && matches!(d.ids, Ids::ByRecord { .. }) && !k.again.load(Relaxed))
        };
        if at.is_none() {
            let mut d = k.read_best()?;
            at = d.about.journal;
            if self.table.is_none() {
                same_file(&mut d);
            }
            k.put(d);
        }
        let Some(mut at) = at else { return Err(format!("{} has no journal", self.letter)) };
        let mut ready = false;
        let mut round = Round::new(k, &|_, _| {});
        round.exact = true;
        loop {
            // Everything that there is already, then wait for more. What comes in a burst is taken together.
            let mut files: Vec<ntfs::Entry> = vec![];
            let mut place: FxHashMap<u32, usize> = FxHashMap::default();
            loop {
                let n = match self.read(at, false, &mut buf, &mut ask, &k.stop) {
                    Ok(Some(n)) => n,
                    Ok(None) => return Ok(()),
                    // The journal was made anew, or has forgotten what comes next: from the start.
                    Err(1178 | 1179 | 1181 | 87) => {
                        k.again.store(true, Relaxed);
                        return Ok(());
                    }
                    Err(e) => return Err(format!("the journal of {} can't be read (error {e})", self.letter)),
                };
                let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n) };
                let next = ntfs::entries(b, |e| {
                    let i = *place.entry(e.file as u32).or_insert(files.len());
                    match files.get_mut(i) {
                        Some(f) => (f.file, f.folder, f.reason) = (e.file, e.folder, f.reason | e.reason),
                        None => files.push(e),
                    }
                });
                if next <= at.next || n <= 8 {
                    at.next = next.max(at.next);
                    break;
                }
                at.next = next;
                if files.len() > 200_000 {
                    break;
                }
            }
            if k.stopping() || k.again.load(Relaxed) {
                return Ok(());
            }
            self.settle(&mut round, &files, at);
            if !ready && files.len() < 1000 {
                ready = true;
                k.set_state(State::Ready);
            }
            k.tidy(files.is_empty(), |to| round.renumber(to));
            if round.waits() {
                std::thread::sleep(Duration::from_millis(50));
            } else if files.len() < 1000 {
                match self.read(at, true, &mut buf, &mut ask, &k.stop) {
                    Ok(Some(_)) => std::thread::sleep(Duration::from_millis(30)),
                    Ok(None) => return Ok(()),
                    Err(e) => return if e == 1179 || e == 1181 { Ok(()) } else { Err(format!("the journal of {} can't be read (error {e})", self.letter)) },
                }
            }
        }
    }

    fn now(&self, file: u64) -> State2 {
        if let Some(t) = &self.table {
            return match t.now(file as u32) {
                Now::There(m, names) => State2::There(m, names.into_iter().map(|(d, n)| (In::Number(d), n)).collect()),
                Now::Gone => State2::Gone,
            };
        }
        match by_number(&self.root, &self.letter, file) {
            NtfsFile::There(m, paths) => State2::There(
                m,
                paths
                    .into_iter()
                    .filter_map(|p| {
                        let i = p.iter().rposition(|c| *c == b'/')?;
                        Some((In::Path(p[..i].to_vec()), p[i + 1..].to_vec()))
                    })
                    .collect(),
            ),
            NtfsFile::Gone => State2::Gone,
            NtfsFile::Closed => State2::Closed,
        }
    }

    /// Makes the index say about these files what the disk says.
    fn settle(&self, r: &mut Round, files: &[ntfs::Entry], at: Journal) {
        let k = r.kept;
        for files in files.chunks(2000) {
            let now: Vec<State2> = files.iter().map(|f| self.now(f.file)).collect();
            let (mut lists, mut moved, mut lost) = (vec![], vec![], false);
            let mut d = k.change();
            let mut p = Pass { s: self, k, d: &mut d, out: std::mem::take(&mut r.out), fresh: vec![], outside: Default::default() };
            for (f, s) in files.iter().zip(now) {
                match s {
                    State2::There(m, names) => {
                        let mine = names.iter().any(|n| matches!(&n.0, In::Path(p) if below(&k.root, &self.letter, p))) || !p.d.by_id(f.folder).is_empty() || !p.d.by_id(f.file as u32).is_empty();
                        // A new folder is empty, unless it was moved already.
                        let there = p.there(f.file as u32, m, names, f.reason & (CREATED | MOVED) != CREATED, 0);
                        lost |= mine && !there;
                        if there && f.reason & MOVED != 0 && m.attr & (attr::FOLDER | attr::LINK) == attr::FOLDER {
                            moved.push(f.file as u32);
                        }
                    }
                    State2::Gone => p.d.by_id(f.file as u32).into_iter().for_each(|e| p.d.remove(e, &mut p.out)),
                    // Its folder may still tell what it is like.
                    State2::Closed => lists.extend(p.d.by_id(f.folder).first().map(|e| p.d.folder(*e).unwrap_or(NONE))),
                }
            }
            // The files are asked one after the other where they are. If a folder is moved in between, some seem to be
            // nowhere: then what is in the moved folder is compared once more.
            if lost {
                self.lost.set(Some(Instant::now()));
            }
            if self.lost.get().is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
                for e in moved.into_iter().flat_map(|n| p.d.by_id(n)) {
                    p.fresh.push(p.d.folder(e).unwrap_or(NONE));
                }
            }
            let Pass { out: o, fresh, .. } = p;
            drop(d);
            r.out = o;
            fresh.into_iter().for_each(|n| r.read(n));
            lists.sort_unstable();
            lists.dedup();
            lists.into_iter().for_each(|n| list_again(r, n));
        }
        // Kept with the entries, so that both are saved together.
        k.change().about.journal = Some(at);
        r.finish();
    }
}

/// Some files on their way into the index.
struct Pass<'a> {
    s: &'a Source,
    k: &'a Kept,
    d: &'a mut Disk,
    out: Changed,
    /// New folders whose contents have to be read, by their numbers.
    fresh: Vec<u32>,
    /// Folders that don't belong to the index, by their records.
    outside: rustc_hash::FxHashSet<u32>,
}

impl Pass<'_> {
    /// `moved`: what is in it may be unknown yet, because it can come from somewhere that isn't indexed. Returns whether
    /// it has a place in the index.
    fn there(&mut self, number: u32, m: Meta, names: Vec<(In, Vec<u8>)>, moved: bool, deep: u32) -> bool {
        let root = self.d.root();
        let mut want: Vec<(u32, Vec<u8>)> = vec![];
        for (place, name) in names {
            let folder = match &place {
                In::Number(n) => self.folder(*n, deep),
                In::Path(p) => self.folder_at(p, deep),
            };
            if let Some(f) = folder {
                if m.attr & attr::FOLDER == 0 || !self.k.options.skips(&crate::join(&self.d.path_bytes(f), &name)) {
                    want.push((f, name));
                }
            }
        }
        let there = !want.is_empty();
        let d = &mut *self.d;
        let mut old = d.by_id(number);
        if old.contains(&root) {
            d.change(root, m, &mut self.out);
            return true;
        }
        // Those that are right already.
        let folder = m.attr & attr::FOLDER != 0;
        old.retain(|e| {
            let here = (d.parent(*e).unwrap_or(NONE), d.name_bytes(*e).into_owned());
            match want.iter().position(|w| *w == here).filter(|_| d.is_folder(*e) == folder) {
                Some(i) => {
                    want.swap_remove(i);
                    d.change(*e, m, &mut self.out);
                    false
                }
                None => true,
            }
        });
        for (f, name) in want {
            // One name less and one more: it was renamed.
            if let Some(i) = old.iter().position(|e| d.is_there(*e) && d.is_folder(*e) == folder) {
                let e = old.swap_remove(i);
                if let Some(e) = d.rename_as(e, f, &name, Some(number), &mut self.out) {
                    d.change(e, m, &mut self.out);
                    continue;
                }
            }
            if let Some(e) = d.put(f, &name, m, &mut self.out) {
                if moved && m.attr & (attr::FOLDER | attr::LINK) == attr::FOLDER {
                    self.fresh.push(d.folder(e).unwrap_or(NONE));
                }
            }
        }
        old.into_iter().for_each(|e| d.remove(e, &mut self.out));
        there
    }

    /// The entry of a folder, which is brought in if it isn't known yet.
    fn folder(&mut self, number: u32, deep: u32) -> Option<u32> {
        if let Some(e) = self.d.by_id(number).into_iter().find(|e| self.d.is_folder(*e)) {
            return Some(e);
        }
        // Above the root, there is nothing to look for.
        if number == ROOT || deep > 200 || self.outside.contains(&number) {
            return None;
        }
        if let State2::There(m, names) = self.s.now(number as u64) {
            if m.attr & attr::FOLDER != 0 {
                self.there(number, m, names, true, deep + 1);
            }
        }
        let e = self.d.by_id(number).into_iter().find(|e| self.d.is_folder(*e));
        if e.is_none() {
            self.outside.insert(number);
        }
        e
    }

    fn folder_at(&mut self, path: &[u8], deep: u32) -> Option<u32> {
        let whole = [self.s.letter.as_bytes(), path].concat();
        for _ in 0..200 {
            // None: only what is below the root is wanted.
            let (e, at) = self.d.find_exact(&whole)?;
            if at == whole.len() {
                return self.d.is_folder(e).then_some(e);
            }
            if deep > 200 {
                return None;
            }
            // The first one that is missing. It can be known under another name.
            let end = whole[at + 1..].iter().position(|c| *c == b'/').map_or(whole.len(), |i| at + 1 + i);
            let Look::There(m, _) = look(&whole[..end]) else { return None };
            if m.attr & (attr::FOLDER | attr::LINK) != attr::FOLDER || self.outside.contains(&m.id) {
                return None;
            }
            let (up, name) = (whole[self.s.letter.len()..at].to_vec(), whole[at + 1..end].to_vec());
            self.there(m.id, m, vec![(In::Path(up), name)], true, deep + 1);
            if self.d.find_exact(&whole)?.1 <= at {
                self.outside.insert(m.id);
                return None;
            }
        }
        None
    }
}

/// A folder knows the size and time of a file only from when it was last opened by its name in that folder. If names of
/// one file disagree, the file itself is asked.
fn same_file(d: &mut Disk) {
    let Ids::ByRecord { first, more } = &d.ids else { return };
    let what = |e: u32| {
        let m = d.meta_but_id(e);
        (m.size, m.time, m.attr)
    };
    let odd: Vec<Vec<u32>> = more.iter().map(|(r, l)| [&[first[*r as usize]], &l[..]].concat()).filter(|l| l.iter().any(|e| what(*e) != what(l[0]))).collect();
    for l in odd {
        if let Look::There(m, _) = look(&d.path_bytes(l[0])) {
            l.iter().for_each(|e| d.change(*e, m, &mut Changed::default()));
        }
    }
}

/// Compares one folder with the index, without going into those below.
fn list_again(r: &mut Round, folder: u32) {
    let (e, path) = {
        let d = r.kept.disk();
        match d.dirs.get(folder as usize) {
            Some(e) if *e != NONE => (*e, d.path_bytes(*e)),
            _ => return,
        }
    };
    let Ok(dir) = Dir::open(&path) else { return };
    let (l, ok) = crate::scan::listing(&dir);
    let mut d = r.kept.change();
    let mut old: rustc_hash::FxHashSet<u32> = d.kids(e).into_iter().collect();
    let mut fresh = vec![];
    for (name, m, enter) in l {
        let known = d.kid(folder, &name).is_some();
        if m.attr & attr::FOLDER != 0 && r.kept.options.skips(&crate::join(&path, &name)) {
            continue;
        }
        if let Some(x) = d.put(e, &name, m, &mut r.out) {
            old.remove(&x);
            if enter && !known {
                fresh.push(d.folder(x).unwrap_or(NONE));
            }
        }
    }
    if ok.is_ok() {
        old.into_iter().for_each(|x| d.remove(x, &mut r.out));
    }
    drop(d);
    fresh.into_iter().for_each(|n| r.read(n));
}

/// Disks without a journal: Windows says which paths have changed.
fn listen(k: &Kept) -> Result<(), String> {
    let far = k.root.starts_with("//") || k.root.starts_with("\\\\") || unsafe { GetDriveTypeW(wide(&format!("{}\\", &k.root[..2.min(k.root.len())])).as_ptr()) } == 4;
    // Over a network, 64 KiB are the most.
    let size: usize = if far { 1 << 16 } else { 1 << 20 };
    let root = crate::os_path(k.root.as_bytes());
    let h = open(&wide(&root.to_string_lossy()), FILE_LIST_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED).map_err(|e| format!("{} can't be watched (error {e})", k.root))?;
    let heard: Mutex<Vec<(u32, Vec<u8>)>> = Mutex::new(vec![]);
    let lost = AtomicBool::new(false);
    let some = Stop::new()?;
    let end = Stop::new()?;
    std::thread::scope(|s| {
        // One thread does nothing but listen, from before the first folder is read until the end.
        let ear = s.spawn(|| -> Result<(), String> {
            let mut buf = vec![0u32; size / 4];
            let mut ask = Ask::new()?;
            const WHAT: u32 = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_ATTRIBUTES | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_CREATION;
            let r = loop {
                if unsafe { ReadDirectoryChangesW(h.0, buf.as_mut_ptr() as *mut c_void, size as u32, 1, WHAT, null_mut(), ask.ready(), None) } == 0 {
                    break Err(format!("{} can't be watched (error {})", k.root, last_error()));
                }
                let n = match ask.answer(&h, &end) {
                    Ok(Some(n)) => n,
                    Ok(None) => break Ok(()),
                    // Too much at once.
                    Err(1022) => 0,
                    Err(e) => break Err(format!("{} can't be watched any more (error {e})", k.root)),
                };
                if n == 0 {
                    lost.store(true, Relaxed);
                } else {
                    let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n) };
                    let mut l = heard.lock().unwrap_or_else(|e| e.into_inner());
                    let mut o = 0;
                    loop {
                        let len = u32_at(b, o + 8) as usize;
                        let mut name = vec![];
                        crate::names::from_wide(b[o + 12..o + 12 + len].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])), &mut name);
                        name.iter_mut().filter(|c| **c == b'\\').for_each(|c| *c = b'/');
                        l.push((u32_at(b, o + 4), name));
                        match u32_at(b, o) as usize {
                            0 => break,
                            n => o += n,
                        }
                    }
                }
                some.wake();
            };
            lost.store(true, Relaxed);
            some.wake();
            r
        });
        let r = follow(k, &heard, &lost, &some);
        end.now();
        let ear = ear.join().unwrap_or_else(|_| Err("the listener has failed".into()));
        r.and(ear)
    })
}

/// Reads the disk, and then takes over what was heard.
fn follow(k: &Kept, heard: &Mutex<Vec<(u32, Vec<u8>)>>, lost: &AtomicBool, some: &Stop) -> Result<(), String> {
    let w = k.read_all(&|_, _| {})?;
    let mut r = Round::new(k, &|_, _| {});
    r.any_case = true;
    r.folders = w.numbers.iter().enumerate().map(|(a, b)| (a as u32, *b)).collect();
    r.miss(&w.missed, 0);
    k.put(w.disk);
    k.set_state(State::Ready);
    loop {
        unsafe {
            let two = [some.0.0, k.stop.0.0];
            let quiet = WaitForMultipleObjects(2, two.as_ptr(), 0, if r.waits() { 50 } else { 2000 });
            if quiet == 1 {
                ResetEvent(k.stop.0.0);
                return Ok(());
            }
            ResetEvent(some.0.0);
            if quiet == 258 && !r.waits() {
                k.tidy(true, |_| {});
                continue;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
        if lost.load(Relaxed) || k.again.load(Relaxed) {
            // Something was missed, so everything has to be read again.
            return Ok(());
        }
        let l = std::mem::take(&mut *heard.lock().unwrap_or_else(|e| e.into_inner()));
        r.folders.clear();
        let mut from: Option<(u32, Vec<u8>)> = None;
        for (what, path) in l {
            let Some((folder, name)) = place(&mut r, &path) else { continue };
            match what {
                4 => from = Some((folder, name)),
                5 => match from.take() {
                    Some(f) => r.moved((f.0, &f.1), (folder, &name)),
                    None => r.look(folder, &name),
                },
                _ => r.look(folder, &name),
            }
        }
        r.finish();
        k.tidy(false, |to| r.renumber(to));
    }
}

/// The number of the folder, and the name in it, of a path below the root.
fn place(r: &mut Round, path: &[u8]) -> Option<(u32, Vec<u8>)> {
    let (up, name) = match path.iter().rposition(|c| *c == b'/') {
        Some(i) => (&path[..i], &path[i + 1..]),
        None => (&b""[..], path),
    };
    for again in [false, true] {
        if again {
            // The folder may be new itself, and only be reported so far.
            r.flush();
        }
        let d = r.kept.disk();
        let whole = if up.is_empty() { d.path_bytes(d.root()) } else { crate::join(&d.path_bytes(d.root()), up) };
        let e = if up.is_empty() { Some(d.root()) } else { d.find_exact(&whole).filter(|x| x.1 == whole.len()).map(|x| x.0).or_else(|| d.find_path(&String::from_utf8_lossy(&whole))) };
        if let Some(n) = e.and_then(|e| d.folder(e)) {
            return Some((n, name.to_vec()));
        }
    }
    None
}
