//! Windows: on NTFS the disk's own journal says which files have changed, also while nobody was watching. On other
//! disks Windows tells it, as long as somebody listens.

use super::{Change, Changed, Ends, How, Kept, Round, State, is_still, poll};
use crate::disk::{Disk, Ids, Journal, Meta, NONE, attr};
use crate::ntfs::{self, Now, READ_JOURNAL, READ_JOURNAL_WITHOUT_NAMES, ROOT, Table};
use crate::sys::{Handle, Look, NtfsFile, by_number, last_error, look, open, u32_at};
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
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

    /// Waits for the answer: how many bytes came. None: it was told to stop, or `gone` says that there is no more to come.
    fn answer(&mut self, h: &Handle, stop: &Stop, gone: &mut dyn FnMut() -> bool) -> Result<Option<usize>, u32> {
        unsafe {
            let two = [self.event.0, stop.0.0];
            let stopped = loop {
                match WaitForMultipleObjects(2, two.as_ptr(), 0, 1000) {
                    0 => break false,
                    258 if !gone() => {}
                    _ => break true,
                }
            };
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
    if k.options.poll.is_some() {
        return poll(k);
    }
    let letter = k.root.get(..2).filter(|l| l.ends_with(':')).unwrap_or("");
    let system = crate::sys::about(&k.root).system;
    if system.is_empty() {
        return Err(format!("{} isn't there", k.root));
    }
    if system == "NTFS"
        && let Some(j) = Source::open(letter)
    {
        return j.keep(k);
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
    /// Files that weren't as reported: when each is asked for once more, and how many times it was so far.
    doubt: RefCell<Vec<(ntfs::Entry, Instant, usize)>>,
}

/// A report can be there a moment before what it says is true: a deleted file may still be seen, or not say anything about
/// itself. So long after, in milliseconds, it is asked again.
const AGAIN: [u64; 4] = [60, 300, 1000, 3000];

/// Is this folder of the disk the indexed one, or in it?
fn within(root: &str, letter: &str, path: &[u8]) -> bool {
    let r = &root.as_bytes()[letter.len()..];
    let r = r.strip_suffix(b"/").unwrap_or(r);
    path.len() >= r.len() && path[..r.len()].eq_ignore_ascii_case(r) && path.get(r.len()).is_none_or(|c| *c == b'/')
}

/// Only changes that an index would show: contents, names, attributes, links. And that a file was closed, because its
/// size is often only right then.
const REASONS: u32 = 0x7 | 0x100 | 0x200 | 0x3000 | 0x8000 | 0x10000 | 0x60000 | 0x100000 | 0x8000_0000;
const CREATED: u32 = 0x100;
const DELETED: u32 = 0x200;
const MOVED: u32 = 0x3000;
/// It has got another name, or has lost one of several.
const LINKED: u32 = 0x10000;

/// What a file is like now, whoever was asked.
enum Found {
    /// With its names, each in a folder that is known by its number or by its path.
    There(Meta, Vec<(In, Vec<u8>)>),
    Gone,
    Closed,
}

enum In {
    Number(u32),
    Path(Vec<u8>),
    /// The number counts; the path can be older or newer, but says whether it can be below the root at all.
    Both(u64, Vec<u8>),
}

/// Where that is in the index.
enum Spot {
    In(u32),
    Outside,
    /// It is being moved: this can only be said later.
    Moving,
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
        Some(Source { letter: letter.into(), table, root, journal, lost: Cell::new(None), doubt: Default::default() })
    }

    /// Reads what the journal has. `wait`: until there is something. None: told to stop.
    fn read(&self, j: Journal, wait: bool, buf: &mut [u64], ask: &mut Ask, stop: &Stop, gone: &mut dyn FnMut() -> bool) -> Result<Option<usize>, u32> {
        let mut q = ntfs::question(j, wait);
        q[8..12].copy_from_slice(&REASONS.to_le_bytes());
        let code = if self.table.is_some() { READ_JOURNAL } else { READ_JOURNAL_WITHOUT_NAMES };
        let ok = unsafe {
            DeviceIoControl(
                self.journal.0,
                code,
                q.as_ptr() as *const c_void,
                40,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32 * 8,
                null_mut(),
                ask.ready(),
            )
        };
        if ok == 0 && last_error() != 997 {
            return Err(last_error());
        }
        ask.answer(&self.journal, stop, gone)
    }

    fn keep(&self, k: &Kept) -> Result<(), String> {
        let mut ask = Ask::new()?;
        let mut buf = vec![0u64; 1 << 17];
        let mut missed = (vec![], vec![]);
        // Is what was kept from the last time good enough to go on from?
        let mut at = {
            let d = k.disk();
            let now = ntfs::journal_of(&self.root).map_err(|e| format!("the journal of {} can't be read (error {e})", self.letter))?;
            d.about
                .journal
                .filter(|j| j.id == now.0.id && j.next >= now.1 && j.next <= now.0.next && matches!(d.ids, Ids::ByRecord { .. }) && !k.again.load(Relaxed))
                .filter(|_| k.same_root())
        };
        if at.is_none() {
            let mut w = k.read_best()?;
            at = w.disk.about.journal;
            // (The table knows each file only once.)
            if w.disk.about.how != "file table" {
                same_file(&mut w.disk);
            }
            // As long as something is missing, the next start can't go on from here.
            w.disk.about.journal = at.filter(|_| w.missed.is_empty());
            k.put(w.disk);
            missed = (w.missed, w.numbers);
        }
        let Some(mut at) = at else { return Err(format!("{} has no journal", self.letter)) };
        let mut ready = false;
        let mut round = Round::new(k, How { exact: true, ..Default::default() })?;
        round.miss(&missed.0, |n| missed.1.get(n as usize).copied());
        loop {
            // Everything that there is already, then wait for more. What comes in a burst is taken together.
            let mut files: Vec<ntfs::Entry> = vec![];
            let mut place: FxHashMap<u32, usize> = FxHashMap::default();
            loop {
                let n = match self.read(at, false, &mut buf, &mut ask, &k.stop, &mut || false) {
                    Ok(Some(n)) => n,
                    // Somebody wants something: what came so far is taken in first, unless it has to stop.
                    Ok(None) => break,
                    // The journal was made anew, or has forgotten what comes next: from the start.
                    Err(1178 | 1179 | 1181 | 87) => {
                        k.lose_track();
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
            if k.stopping() || k.again.load(Relaxed) || round.gone() {
                return Ok(());
            }
            let all = files.len();
            let mine = may_be_in(&k.disk(), &files, &place);
            let mut mine = mine.into_iter();
            files.retain(|_| mine.next().unwrap());
            let then = Instant::now();
            let mut asked: FxHashMap<u32, usize> = FxHashMap::default();
            {
                let mut doubt = self.doubt.borrow_mut();
                // What is reported now counts, also because it can be another file: numbers are used again.
                doubt.retain(|d| !place.contains_key(&(d.0.file as u32)));
                for (f, _, n) in doubt.extract_if(.., |d| d.1 <= then) {
                    asked.insert(f.file as u32, n);
                    // What is in it has to be read if it only comes in now.
                    files.push(ntfs::Entry { reason: f.reason | MOVED, ..f });
                }
            }
            if !self.settle(&mut round, &files, &asked, at) {
                return Ok(());
            }
            if !ready && all < 1000 {
                ready = true;
                k.set_state(State::Ready);
            }
            k.tidy(files.is_empty(), |to| round.renumber(to));
            if round.waits() || !self.doubt.borrow().is_empty() {
                std::thread::sleep(Duration::from_millis(50));
            } else if all < 1000 {
                k.has_nothing_to_do();
                // All is in the list, and nobody needs it.
                if k.dozes() {
                    return Ok(());
                }
                match self.read(at, true, &mut buf, &mut ask, &k.stop, &mut || round.gone()) {
                    Ok(Some(_)) => std::thread::sleep(Duration::from_millis(30)),
                    Ok(None) => {}
                    Err(1179 | 1181) => {
                        k.lose_track();
                        return Ok(());
                    }
                    Err(e) => return Err(format!("the journal of {} can't be read (error {e})", self.letter)),
                }
            }
        }
    }

    fn now(&self, file: u64) -> Found {
        if let Some(t) = &self.table {
            return match t.now(file as u32) {
                Now::There(m, names) => Found::There(m, names.into_iter().map(|(d, n)| (In::Number(d), n)).collect()),
                Now::Gone => Found::Gone,
            };
        }
        match by_number(&self.root, &self.letter, file) {
            NtfsFile::There(m, paths, one) => {
                let mut l: Vec<(In, Vec<u8>)> = paths
                    .into_iter()
                    .filter_map(|p| {
                        let i = p.iter().rposition(|c| *c == b'/')?;
                        Some((In::Path(p[..i].to_vec()), p[i + 1..].to_vec()))
                    })
                    .collect();
                if let (Some((folder, name)), Some((place, n))) = (one, l.first_mut())
                    && let In::Path(p) = place
                {
                    (*place, *n) = (In::Both(folder, std::mem::take(p)), name);
                }
                Found::There(m, l)
            }
            NtfsFile::Gone => Found::Gone,
            NtfsFile::Closed => Found::Closed,
        }
    }

    /// Makes the index say about these files what the disk says. `asked`: how many times some were asked for already.
    /// Returns whether the root was at its place all the time.
    fn settle(&self, r: &mut Round, files: &[ntfs::Entry], asked: &FxHashMap<u32, usize>, at: Journal) -> bool {
        let (k, mut away) = (r.kept, false);
        for files in files.chunks(2000) {
            let now: Vec<Found> = files.iter().map(|f| self.now(f.file)).collect();
            for (f, s) in files.iter().zip(&now) {
                let n = asked.get(&(f.file as u32)).copied().unwrap_or(0);
                let most = match s {
                    Found::Closed => AGAIN.len(),
                    Found::There(..) => usize::from(f.reason & DELETED != 0),
                    Found::Gone => usize::from(f.reason & DELETED == 0),
                };
                if n < most {
                    self.doubt.borrow_mut().push((*f, Instant::now() + Duration::from_millis(AGAIN[n]), n + 1));
                }
            }
            let (mut lists, mut moved, mut new, mut lost) = (vec![], vec![], vec![], false);
            let mut d = k.change();
            let mut p = Pass {
                s: self,
                k,
                d: &mut d,
                out: std::mem::take(&mut r.out),
                fresh: vec![],
                outside: Default::default(),
                away: false,
                again: vec![],
                last: false,
            };
            for (f, s) in files.iter().zip(now) {
                p.d.rest();
                let n = asked.get(&(f.file as u32)).copied().unwrap_or(0);
                p.last = n >= AGAIN.len();
                match s {
                    Found::There(m, names) => {
                        let mine = names.iter().any(|n| matches!(&n.0, In::Path(p) | In::Both(_, p) if within(&k.root, &self.letter, p)))
                            || !p.d.by_id(f.folder).is_empty()
                            || !p.d.by_id(f.file as u32).is_empty();
                        // A new folder is empty, or what is in it will be reported too, unless it was moved already.
                        let there = p.there(f.file as u32, m, names, f.reason & (CREATED | MOVED) != CREATED, 0);
                        lost |= mine && !there;
                        if there && m.attr & (attr::FOLDER | attr::LINK) == attr::FOLDER {
                            if f.reason & MOVED != 0 {
                                moved.push(f.file as u32);
                            } else if f.reason & CREATED != 0 {
                                new.push(f.file as u32);
                            }
                        }
                    }
                    Found::Gone => p.d.by_id(f.file as u32).into_iter().for_each(|e| p.d.remove(e, &mut p.out)),
                    Found::Closed => {
                        // The one that had this number before is gone, whatever this is.
                        if n == 0 && f.reason & DELETED != 0 {
                            p.d.by_id(f.file as u32).into_iter().for_each(|e| p.d.remove(e, &mut p.out));
                        }
                        // Its folder may still tell what it is like.
                        lists.extend(p.d.by_id(f.folder).first().map(|e| p.d.folder(*e).unwrap_or(NONE)));
                    }
                }
                if !std::mem::take(&mut p.again).is_empty() {
                    let mut doubt = self.doubt.borrow_mut();
                    doubt.retain(|d| d.0.file as u32 != f.file as u32);
                    doubt.push((*f, Instant::now() + Duration::from_millis(AGAIN[n]), n + 1));
                }
            }
            // The files are asked one after the other where they are. If a folder is moved in between, some seem to be
            // nowhere: then what is in the moved folder is compared once more.
            if lost {
                moved.append(&mut new);
                self.lost.set(Some(Instant::now()));
                let id = p.d.id(p.d.root());
                away |= p.away || !p.d.ask(|| is_still(&k.root, id));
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
            lists.into_iter().for_each(|n| r.list(n));
        }
        r.finish();
        // Kept with the entries, so that both are saved together. What was reported while the root was elsewhere couldn't be
        // told from things that have nothing to do with it, so then all has to be read again; also if it ends here while
        // folders still wait to be read.
        k.change().about.journal = (!away && r.later.is_empty()).then_some(at);
        !away
    }
}

/// The journal tells of all files of the disk. Which of these can have to do with the index? Those that it has, those in its
/// folders, and those in folders that have come there just now themselves. The others needn't be asked for.
fn may_be_in(d: &Disk, files: &[ntfs::Entry], place: &FxHashMap<u32, usize>) -> Vec<bool> {
    // Of a file with several names, only one folder is reported.
    let sure = |f: &ntfs::Entry| f.folder == 0 || f.reason & LINKED != 0 || d.has_id(f.folder) || d.has_id(f.file as u32);
    let mut is: Vec<Option<bool>> = files.iter().map(|f| sure(f).then_some(true)).collect();
    for i in 0..files.len() {
        let (mut way, mut last) = (vec![], i);
        let yes = loop {
            if let Some(yes) = is[last] {
                break yes;
            }
            is[last] = Some(true);
            way.push(last);
            match place.get(&files[last].folder) {
                Some(up) => last = *up,
                None => break false,
            }
        };
        way.into_iter().for_each(|i| is[i] = Some(yes));
    }
    is.into_iter().map(|x| x == Some(true)).collect()
}

/// Some files on their way into the index.
struct Pass<'a, 'b> {
    s: &'a Source,
    k: &'a Kept,
    d: &'a mut Change<'b>,
    out: Changed,
    /// New folders whose contents have to be read, by their numbers.
    fresh: Vec<u32>,
    /// Folders that don't belong to the index, by their records.
    outside: rustc_hash::FxHashSet<u32>,
    /// The root itself isn't at its place: nothing can be said about what is in it.
    away: bool,
    /// Files that were being moved while they were asked for.
    again: Vec<u32>,
    /// This one isn't asked for again.
    last: bool,
}

impl Pass<'_, '_> {
    /// `moved`: what is in it may be unknown yet, because it can come from somewhere that isn't indexed. Returns whether
    /// it has a place in the index.
    fn there(&mut self, number: u32, m: Meta, names: Vec<(In, Vec<u8>)>, moved: bool, deep: u32) -> bool {
        let root = self.d.root();
        let mut want: Vec<(u32, Vec<u8>, In)> = vec![];
        let mut moving = false;
        for (place, name) in names {
            match self.spot(&place, &name, number, deep) {
                Spot::In(f) if m.attr & attr::FOLDER != 0 && self.k.options.skips(&crate::join(&self.d.path_bytes(f), &name)) => {}
                Spot::In(f) => want.push((f, name, place)),
                Spot::Outside => {}
                Spot::Moving => moving = !self.last,
            }
        }
        if moving {
            self.again.push(number);
        }
        // Finding one can have taken away another that had its place.
        want.retain(|w| self.d.is_there(w.0));
        let there = !want.is_empty();
        let d = &mut *self.d;
        let mut old = d.by_id(number);
        if !there && !old.is_empty() && !old.contains(&root) {
            let id = d.id(root);
            if self.away || !d.ask(|| is_still(&self.k.root, id)) {
                self.away = true;
                return false;
            }
        }
        if old.contains(&root) {
            d.change(root, m, &mut self.out);
            return true;
        }
        // Those that are right already.
        let folder = m.attr & attr::FOLDER != 0;
        old.retain(|e| {
            let here = (d.parent(*e).unwrap_or(NONE), d.name_bytes(*e).into_owned());
            match want.iter().position(|w| w.0 == here.0 && w.1 == here.1).filter(|_| d.is_folder(*e) == folder) {
                Some(i) => {
                    want.swap_remove(i);
                    d.touch(*e, m, &mut self.out);
                    false
                }
                None => true,
            }
        });
        for (mut f, name, place) in want {
            let (d, mut read) = (&mut *self.d, moved);
            // One name less and one more: it was renamed.
            if let Some(i) = old.iter().position(|e| d.is_there(*e) && d.is_folder(*e) == folder) {
                let e = old.swap_remove(i);
                if let Some(e) = d.rename_as(e, f, &name, Some(number), &mut self.out) {
                    d.change(e, m, &mut self.out);
                    continue;
                }
                // The index still has the new place below the old one: that was moved out before. Both are read anew.
                d.remove(e, &mut self.out);
                read = true;
            }
            if !d.is_there(f) {
                let Spot::In(now) = self.spot(&place, &name, number, deep) else { continue };
                f = now;
            }
            if let Some(e) = self.d.put(f, &name, m, &mut self.out)
                && read
                && m.attr & (attr::FOLDER | attr::LINK) == attr::FOLDER
            {
                self.fresh.push(self.d.folder(e).unwrap_or(NONE));
            }
        }
        // A name whose folder was moved just now is still there.
        if moving {
            return there;
        }
        // If the folder was moved while everything was read, the index can have it in two places, and what came into it
        // since then in the wrong one.
        let mixed = old.iter().any(|e| self.d.is_there(*e) && self.d.is_folder(*e) && !self.d.kids(*e).is_empty());
        old.into_iter().for_each(|e| self.d.remove(e, &mut self.out));
        if let Some(e) = self.known(number).filter(|_| mixed) {
            self.fresh.push(self.d.folder(e).unwrap_or(NONE));
        }
        there
    }

    /// The entry of the folder with this number. A file that had the number before doesn't count.
    fn known(&self, number: u32) -> Option<u32> {
        self.d.by_id(number).into_iter().find(|e| self.d.is_folder(*e))
    }

    /// Where `name` of the file with this number belongs.
    fn spot(&mut self, place: &In, name: &[u8], number: u32, deep: u32) -> Spot {
        let inside = |p: &[u8]| within(&self.k.root, &self.s.letter, p);
        let e = match place {
            In::Number(n) => self.folder(*n as u64, deep),
            In::Both(n, p) => match self.known(*n as u32) {
                None if inside(p) => self.folder(*n, deep),
                e => e,
            },
            In::Path(p) if !inside(p) => None,
            In::Path(p) => {
                // The folder is asked after the file, and then the file once more: both have to be what they were.
                let e = self.folder_at(p, deep);
                let still = |l: Look| matches!(l, Look::There(m) if m.id == number) || matches!(l, Look::Closed);
                let whole = crate::join(&[self.s.letter.as_bytes(), p].concat(), name);
                match e.filter(|_| still(self.d.ask(|| look(&whole)))) {
                    None => return Spot::Moving,
                    e => e,
                }
            }
        };
        e.map_or(Spot::Outside, Spot::In)
    }

    /// The entry of a folder, which is brought in if it isn't known yet. (The upper 16 bits of its number say how many
    /// times the number was used before, if that is known.)
    fn folder(&mut self, whole: u64, deep: u32) -> Option<u32> {
        let number = whole as u32;
        if let Some(e) = self.known(number) {
            return Some(e);
        }
        // Above the root, there is nothing to look for.
        if number == ROOT || deep > 200 || self.outside.contains(&number) {
            return None;
        }
        if let Found::There(m, names) = self.d.ask(|| self.s.now(whole))
            && m.attr & attr::FOLDER != 0
        {
            self.there(number, m, names, true, deep + 1);
        }
        let e = self.known(number);
        if e.is_none() {
            self.outside.insert(number);
        }
        e
    }

    /// The entry of the folder that has this path now. The index can have another one there, or this one elsewhere, until
    /// it has caught up; so it is asked for by its number.
    fn folder_at(&mut self, path: &[u8], deep: u32) -> Option<u32> {
        let whole = [self.s.letter.as_bytes(), path].concat();
        // None: only what is below the root is wanted.
        let (e, at) = self.d.find_exact(&whole)?;
        let there = at == whole.len() && self.d.is_folder(e);
        if there && e == self.d.root() {
            return Some(e);
        }
        let m = match self.d.ask(|| look(&whole)) {
            Look::There(m) if m.id != 0 => m,
            Look::Gone => return None,
            // One that says nothing about itself is where it was, for all that is known.
            _ => return there.then_some(e),
        };
        if m.attr & (attr::FOLDER | attr::LINK) != attr::FOLDER || self.outside.contains(&m.id) || deep > 200 {
            return None;
        }
        if let Some(e) = self.known(m.id) {
            return Some(e);
        }
        let i = path.iter().rposition(|c| *c == b'/')?;
        self.there(m.id, m, vec![(In::Path(path[..i].to_vec()), path[i + 1..].to_vec())], true, deep + 1);
        let e = self.known(m.id);
        if e.is_none() {
            self.outside.insert(m.id);
        }
        e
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
        if let Look::There(m) = look(&d.path_bytes(l[0])) {
            l.iter().for_each(|e| d.change(*e, m, &mut Changed::default()));
        }
    }
}

/// Disks without a journal: Windows says which paths have changed.
fn listen(k: &Kept) -> Result<(), String> {
    let far = k.root.starts_with("//")
        || k.root.starts_with("\\\\")
        || unsafe { GetDriveTypeW(wide(&format!("{}\\", &k.root[..2.min(k.root.len())])).as_ptr()) } == 4;
    // Over a network, 64 KiB are the most.
    let size: usize = if far { 1 << 16 } else { 1 << 20 };
    let root = crate::os_path(k.root.as_bytes());
    let h = open(&wide(&root.to_string_lossy()), FILE_LIST_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED)
        .map_err(|e| format!("{} can't be watched (error {e})", k.root))?;
    let heard: Mutex<Vec<(u32, Vec<u8>)>> = Mutex::new(vec![]);
    let lost = AtomicBool::new(false);
    let some = Stop::new()?;
    let end = Stop::new()?;
    let (h, heard, lost, some, end) = (&h, &heard, &lost, &some, &end);
    let (hears, begun) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        // One thread does nothing but listen, from before the first folder is read until the end.
        let ear = s.spawn(move || -> Result<(), String> {
            let mut buf = vec![0u32; size / 4];
            let mut ask = Ask::new()?;
            const WHAT: u32 = FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_DIR_NAME
                | FILE_NOTIFY_CHANGE_ATTRIBUTES
                | FILE_NOTIFY_CHANGE_SIZE
                | FILE_NOTIFY_CHANGE_LAST_WRITE
                | FILE_NOTIFY_CHANGE_CREATION;
            let r = loop {
                if unsafe { ReadDirectoryChangesW(h.0, buf.as_mut_ptr() as *mut c_void, size as u32, 1, WHAT, null_mut(), ask.ready(), None) } == 0 {
                    break Err(format!("{} can't be watched (error {})", k.root, last_error()));
                }
                let _ = hears.send(());
                let n = match ask.answer(h, end, &mut || false) {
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
                        crate::names::from_wide(b[o + 12..o + 12 + len].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])), &mut name);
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
        // What changes before the first question to Windows is never told. (If there is none, the listener has ended.)
        let _ = begun.recv();
        let ends = Ends(end);
        let r = follow(k, heard, lost, some);
        drop(ends);
        let ear = ear.join().unwrap_or_else(|_| Err("the listener has failed".into()));
        r.and(ear)
    })
}

/// Reads the disk, and then takes over what was heard.
fn follow(k: &Kept, heard: &Mutex<Vec<(u32, Vec<u8>)>>, lost: &AtomicBool, some: &Stop) -> Result<(), String> {
    let w = k.read_all(&|_| {})?;
    k.put(w.disk);
    let mut r = Round::new(k, How { any_case: true, blind: true, ..Default::default() })?;
    r.miss(&w.missed, |n| w.numbers.get(n as usize).copied());
    k.set_state(State::Ready);
    // A folder that was renamed, but nobody has said yet how.
    let mut from: Option<(u32, Vec<u8>)> = None;
    loop {
        unsafe {
            let two = [some.0.0, k.stop.0.0];
            let quiet = WaitForMultipleObjects(2, two.as_ptr(), 0, if r.waits() { 50 } else { 2000 });
            if quiet == 1 {
                ResetEvent(k.stop.0.0);
                return Ok(());
            }
            ResetEvent(some.0.0);
            if r.gone() {
                return Ok(());
            }
            if quiet == 258 && !r.waits() {
                k.has_nothing_to_do();
                r.known_until(Instant::now());
                from = None;
                k.tidy(true, |to| r.renumber(to));
                continue;
            }
        }
        std::thread::sleep(Duration::from_millis(30));
        if lost.load(Relaxed) {
            k.lose_track();
        }
        if k.again.load(Relaxed) {
            return Ok(());
        }
        let l = std::mem::take(&mut *heard.lock().unwrap_or_else(|e| e.into_inner()));
        let then = Instant::now();
        for (what, path) in l {
            let old = from.take();
            let Some((folder, name)) = r.place(&path) else { continue };
            r.look(folder, &name);
            // 1: it came, 2: it went, 4 and 5: it was renamed, from and to. The rest are changes of the file itself.
            match (what, old) {
                (5, Some(f)) => r.moved((f.0, &f.1), (folder, &name)),
                (1 | 5, _) => {
                    r.look_anew(folder, &name);
                    r.turn(folder, &name, true)
                }
                (2, _) => {
                    r.look_anew(folder, &name);
                    r.turn(folder, &name, false)
                }
                (4, _) => {
                    r.turn(folder, &name, false);
                    from = Some((folder, name));
                }
                _ => {}
            }
        }
        r.finish();
        r.known_until(then);
        k.tidy(false, |to| {
            from = None;
            r.renumber(to)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After the table was read, the journal is asked from a little earlier on. For a place in the middle of a record it has
    /// no answer, and then everything would be read again, without end.
    #[test]
    fn the_journal_answers_for_the_place_before_the_table_was_read() {
        let letter = std::env::temp_dir().to_string_lossy()[..2].to_string();
        let Some(s) = Source::open(&letter) else { return };
        let (j, first) = ntfs::journal_of(&s.root).unwrap();
        let (mut ask, stop, mut buf) = (Ask::new().unwrap(), Stop::new().unwrap(), vec![0u64; 1 << 13]);
        // Wherever the end is by then.
        for n in 0..64 {
            let at = Journal { next: ntfs::before((j.next - n * 1000).max(first), first), ..j };
            let r = s.read(at, false, &mut buf, &mut ask, &stop, &mut || false);
            assert!(matches!(r, Ok(Some(_))), "{} from {first:x} to {:x}, asked for {:x}: {r:?}", s.letter, j.next, at.next);
        }
    }
}
