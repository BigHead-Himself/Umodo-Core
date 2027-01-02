//! NTFS keeps one table with a record for every file. Read as a whole, it tells the names, sizes and times of millions
//! of files in seconds. And it keeps a journal of what has changed, which still knows it after the computer was off.
//!
//! The table can only be read by whoever may read the disk itself: administrators, and for many USB disks everybody.
//! The journal can be read by everybody, though without names.
//!
//! What stands where in a record: `FILE`@0, fixups u16@4 and their count u16@6, first attribute u16@20, flags u16@22
//! (1 in use, 2 folder), bytes used u32@24, base record u64@32 (0 for a base record itself). An attribute: type u32@0,
//! length u32@4, not resident u8@8, length of its name u8@9; resident: length u32@16, place u16@20; not resident: first
//! cluster u64@16, runs u16@32, size u64@48.

use crate::build::{Batch, Numbers, build};
use crate::disk::{Disk, Journal, Meta, NONE, attr};
use crate::names::from_wide;
use crate::scan::Progress;
use crate::sys::{Handle, about, ioctl, open, read_at, secs, u16_at, u32_at, u64_at, what};
use rustc_hash::FxHashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;
use windows_sys::Win32::Foundation::GENERIC_READ;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES};

const GET_VOLUME_DATA: u32 = 0x0009_0064;
const GET_RECORD: u32 = 0x0009_0068;
const QUERY_JOURNAL: u32 = 0x0009_00F4;
pub(crate) const READ_JOURNAL: u32 = 0x0009_00BB;
pub(crate) const READ_JOURNAL_WITHOUT_NAMES: u32 = 0x0009_03AB;

/// Why the table can't be read.
#[derive(Debug)]
pub enum No {
    /// It is another kind of disk, only a folder, or not allowed.
    NotHere,
    Broken(String),
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// `C:` out of `C:/`.
pub(crate) fn letter(root: &str) -> Option<&str> {
    let l = root.trim_end_matches(['/', '\\']);
    (l.len() == 2 && l.ends_with(':')).then_some(l)
}

/// The disk itself, to read its table and to ask for single records.
pub(crate) struct Table {
    pub disk: Handle,
    cluster: u64,
    record: usize,
    /// Bytes of the table that were ever used.
    valid: u64,
    /// Where on the disk the table is: (place in bytes or none, length in bytes).
    runs: Vec<(Option<u64>, u64)>,
    /// One bit for each record: is it in use?
    map: Option<Vec<u8>>,
}

/// What a record says.
#[derive(Default)]
struct Record {
    base: u32,
    folder: bool,
    attributes: u32,
    made: u32,
    time: u32,
    size: Option<u64>,
    /// What kind of link it is.
    tag: u32,
    /// (folder, place and length of the name in the record).
    names: Vec<(u32, usize, usize)>,
    /// More of it stands in other records.
    list: Option<(usize, usize)>,
}

impl Record {
    fn meta(&self, number: u32) -> Meta {
        let a = what(self.attributes, self.tag) | (u16::from(self.folder) * attr::FOLDER);
        Meta { size: if self.folder { 0 } else { self.size.unwrap_or(0) }, time: self.time, made: self.made, attr: a, id: number }
    }
}

/// The last two bytes of each sector stand elsewhere in the record, so that a record that was only half written shows.
fn mend(r: &mut [u8]) -> bool {
    let (at, n) = (u16_at(r, 4) as usize, u16_at(r, 6) as usize);
    if n < 2 || at + n * 2 > r.len() || (n - 1) * 512 > r.len() {
        return false;
    }
    let mark = [r[at], r[at + 1]];
    for i in 1..n {
        let end = i * 512;
        if r[end - 2..end] != mark {
            return false;
        }
        (r[end - 2], r[end - 1]) = (r[at + i * 2], r[at + i * 2 + 1]);
    }
    true
}

/// Goes through the attributes of a record: (type, where it starts, where it ends).
fn attributes(r: &[u8], mut f: impl FnMut(u32, usize, usize)) {
    let mut o = u16_at(r, 20) as usize;
    let end = (u32_at(r, 24) as usize).min(r.len());
    while o + 24 <= end {
        let (kind, len) = (u32_at(r, o), u32_at(r, o + 4) as usize);
        if kind == u32::MAX || len < 24 || o + len > end {
            break;
        }
        f(kind, o, o + len);
        o += len;
    }
}

/// Where the value of an attribute stands, if it is in the record itself.
fn value(r: &[u8], a: usize, b: usize) -> Option<(usize, usize)> {
    let (len, at) = (u32_at(r, a + 16) as usize, u16_at(r, a + 20) as usize);
    (r[a + 8] == 0 && a + at + len <= b).then_some((a + at, len))
}

/// Reads a record. None: it isn't in use, or is damaged.
fn record(r: &[u8], out: &mut Record) -> bool {
    out.names.clear();
    *out = Record { names: std::mem::take(&mut out.names), ..Default::default() };
    if r.len() < 48 || &r[..4] != b"FILE" || u16_at(r, 22) & 1 == 0 {
        return false;
    }
    out.base = u32_at(r, 32);
    out.folder = u16_at(r, 22) & 2 != 0;
    attributes(r, |kind, a, b| match kind {
        // Times and attributes.
        0x10 => {
            if let Some((v, n)) = value(r, a, b).filter(|v| v.1 >= 36) {
                let _ = n;
                (out.made, out.time, out.attributes) = (secs(u64_at(r, v)), secs(u64_at(r, v + 8)), u32_at(r, v + 32));
            }
        }
        0x20 => out.list = Some((a, b)),
        // A name, and the folder that it is in. 2 is the short name of DOS times.
        0x30 => {
            if let Some((v, n)) = value(r, a, b).filter(|v| v.1 >= 66) {
                let len = r[v + 64] as usize * 2;
                if r[v + 65] != 2 && 66 + len <= n {
                    out.names.push((u32_at(r, v), v + 66, len));
                }
            }
        }
        // The contents: only how much there is. Contents with a name of their own aren't the file's.
        0x80 if r[a + 9] == 0 => {
            if r[a + 8] == 0 {
                out.size = Some(u32_at(r, a + 16) as u64);
            } else if u64_at(r, a + 16) == 0 && a + 56 <= b {
                out.size = Some(u64_at(r, a + 48));
            }
        }
        0xC0 => {
            if let Some((v, _)) = value(r, a, b).filter(|v| v.1 >= 4) {
                out.tag = u32_at(r, v);
            }
        }
        _ => {}
    });
    true
}

/// Where on the disk something is that has more than one piece, in clusters.
fn runs(b: &[u8]) -> Vec<(Option<i64>, u64)> {
    let (mut out, mut o, mut at) = (vec![], 0, 0i64);
    while o < b.len() && b[o] != 0 {
        let (l, p) = ((b[o] & 15) as usize, (b[o] >> 4) as usize);
        o += 1;
        if l > 8 || p > 8 || o + l + p > b.len() {
            break;
        }
        let len = (0..l).fold(0u64, |n, k| n | (b[o + k] as u64) << (8 * k));
        o += l;
        if p == 0 {
            out.push((None, len));
        } else {
            let mut d = (0..p).fold(0i64, |n, k| n | (b[o + k] as i64) << (8 * k));
            if b[o + p - 1] & 0x80 != 0 && p < 8 {
                d |= -1 << (8 * p);
            }
            at += d;
            out.push((Some(at), len));
        }
        o += p;
    }
    out
}

/// What a file is like now, and all its names: the number of the folder that each is in, and the name.
pub(crate) enum Now {
    There(Meta, Vec<(u32, Vec<u8>)>),
    Gone,
}

impl Table {
    pub fn open(root: &str) -> Result<Table, No> {
        let letter = letter(root).ok_or(No::NotHere)?;
        let disk = open(&wide(&format!(r"\\.\{letter}")), GENERIC_READ, 0).map_err(|_| No::NotHere)?;
        let mut v = [0u8; 512];
        ioctl(&disk, GET_VOLUME_DATA, &[], &mut v).map_err(|_| No::NotHere)?;
        let cluster = u32_at(&v, 44) as u64;
        let mut t = Table {
            disk,
            cluster,
            record: u32_at(&v, 48) as usize,
            valid: u64_at(&v, 56),
            runs: vec![(Some(u64_at(&v, 64) * cluster), cluster.max(4096))],
            map: None,
        };
        if !(512..=65536).contains(&t.record) || cluster == 0 {
            return Err(No::Broken(format!("{letter} has records of {} bytes in clusters of {cluster}", t.record)));
        }
        t.find_table().map_err(No::Broken)?;
        Ok(t)
    }

    /// The first record is the table's own and says where the rest of it is.
    fn find_table(&mut self) -> Result<(), String> {
        let r = self.first(0)?;
        let (mut found, mut map) = (vec![], None);
        let mut list = None;
        attributes(&r, |kind, a, b| {
            if kind == 0x20 {
                list = Some((a, b))
            }
        });
        let mut take = |t: &Table, r: &[u8]| {
            let mut all = vec![];
            attributes(r, |kind, a, b| all.push((kind, a, b)));
            for (kind, a, b) in all {
                match kind {
                    0x80 if r[a + 9] == 0 && r[a + 8] != 0 => found.push((u64_at(r, a + 16), runs(&r[a + u16_at(r, a + 32) as usize..b]))),
                    0xB0 if map.is_none() => map = t.whole(r, a, b).ok(),
                    _ => {}
                }
            }
            found.sort_by_key(|x| x.0);
            found.dedup_by_key(|x| x.0);
            found.iter().flat_map(|x| &x.1).map(|(p, n)| (p.map(|p: i64| p as u64 * t.cluster), n * t.cluster)).collect::<Vec<_>>()
        };
        self.runs = take(self, &r);
        if let Some((a, b)) = list {
            // A table in very many pieces: the places of the later ones stand in other records.
            let mut more: Vec<u32> = self.others(&r, a, b)?.into_iter().filter(|x| matches!(x.0, 0x80 | 0xB0) && x.1 != 0).map(|x| x.1).collect();
            more.dedup();
            for n in more {
                let r = self.first(n)?;
                self.runs = take(self, &r);
            }
        }
        if self.runs.iter().map(|r| r.1).sum::<u64>() < self.valid {
            return Err("not all of the file table can be found".into());
        }
        self.map = map;
        Ok(())
    }

    /// One record, read from the disk itself.
    fn first(&self, n: u32) -> Result<Vec<u8>, String> {
        let at = n as u64 * self.record as u64;
        let from = (at % 4096) as usize;
        let mut b = vec![0u8; (from + self.record).div_ceil(4096) * 4096];
        self.read(at - from as u64, &mut b)?;
        let mut r = b[from..from + self.record].to_vec();
        if &r[..4] != b"FILE" || !mend(&mut r) {
            return Err(format!("the record {n} of the file table is damaged"));
        }
        Ok(r)
    }

    fn used(&self, n: u32) -> bool {
        self.map.as_ref().is_none_or(|m| m.get(n as usize / 8).is_some_and(|b| b & 1 << (n % 8) != 0))
    }

    /// Reads a stretch of the table, wherever its pieces are.
    fn read(&self, mut at: u64, mut out: &mut [u8]) -> Result<(), String> {
        for (place, len) in &self.runs {
            if out.is_empty() {
                break;
            }
            if at >= *len {
                at -= len;
                continue;
            }
            let n = (len - at).min(out.len() as u64) as usize;
            let (now, later) = out.split_at_mut(n);
            match place {
                Some(p) => {
                    let got = read_at(&self.disk, p + at, now).map_err(|e| format!("reading the disk failed (error {e})"))?;
                    if got < n {
                        return Err("the disk ends too early".into());
                    }
                }
                None => now.fill(0),
            }
            out = later;
            at = 0;
        }
        out.fill(0);
        Ok(())
    }

    /// The value of an attribute, also if it stands somewhere else on the disk.
    fn whole(&self, r: &[u8], a: usize, b: usize) -> Result<Vec<u8>, String> {
        if let Some((v, n)) = value(r, a, b) {
            return Ok(r[v..v + n].to_vec());
        }
        let size = u64_at(r, a + 48) as usize;
        let mut out = vec![];
        for (place, n) in runs(&r[a + u16_at(r, a + 32) as usize..b]) {
            let from = out.len();
            out.resize(from + (n * self.cluster) as usize, 0);
            if let Some(p) = place {
                read_at(&self.disk, p as u64 * self.cluster, &mut out[from..]).map_err(|e| format!("reading the disk failed (error {e})"))?;
            }
            if out.len() >= size {
                break;
            }
        }
        out.truncate(size);
        Ok(out)
    }

    /// The other records that belong to this one, and what is in them: (type, number).
    fn others(&self, r: &[u8], a: usize, b: usize) -> Result<Vec<(u32, u32)>, String> {
        let l = self.whole(r, a, b)?;
        let (mut out, mut o) = (vec![], 0);
        while o + 26 <= l.len() {
            let len = u16_at(&l, o + 4) as usize;
            if len < 26 {
                break;
            }
            out.push((u32_at(&l, o), u32_at(&l, o + 16)));
            o += len;
        }
        Ok(out)
    }

    /// A record as Windows has it at this moment, though it may not be on the disk yet.
    fn ask(&self, n: u32, out: &mut Vec<u8>) -> bool {
        out.resize(self.record + 16, 0);
        // For a record that isn't in use, it gives the one before.
        ioctl(&self.disk, GET_RECORD, &(n as u64).to_le_bytes(), out).is_ok() && u32_at(out, 0) == n && {
            out.drain(..12);
            true
        }
    }

    /// How many nanoseconds it would take to get these records from Windows; none if they aren't in memory.
    fn try_piece(&self, a: u32, b: u32) -> Option<u64> {
        let mut out = vec![0u8; self.record + 16];
        let (mut sum, mut n) = (0, 0);
        for k in 0..8 {
            let Some(r) = (a + (b - a) / 8 * k..b).find(|r| self.used(*r)) else { continue };
            let start = Instant::now();
            let _ = ioctl(&self.disk, GET_RECORD, &(r as u64).to_le_bytes(), &mut out);
            let ns = start.elapsed().as_nanos() as u64;
            if ns > 300_000 {
                return None;
            }
            sum += ns;
            n += 1;
        }
        (n > 0).then(|| sum / n * (a..b).filter(|r| self.used(*r)).count() as u64)
    }

    /// Gets the records from `a` to before `b` from Windows. False if that would take longer than `most` nanoseconds.
    fn piece(&self, a: u32, b: u32, most: u64, buf: &mut [u8]) -> bool {
        buf.fill(0);
        let start = Instant::now();
        let mut out = vec![0u8; self.record + 16];
        for (i, slot) in buf.chunks_exact_mut(self.record).enumerate() {
            let n = a + i as u32;
            if !self.used(n) {
                continue;
            }
            if i % 32 == 31 && start.elapsed().as_nanos() as u64 > most / 5 + most * 4 / 5 * i as u64 / (b - a) as u64 {
                return false;
            }
            if ioctl(&self.disk, GET_RECORD, &(n as u64).to_le_bytes(), &mut out).is_ok() && u32_at(&out, 0) == n {
                slot.copy_from_slice(&out[12..12 + self.record]);
            }
        }
        true
    }

    /// What the file with this number is like now.
    pub fn now(&self, number: u32) -> Now {
        let (mut r, mut x) = (vec![], Record::default());
        if !self.ask(number, &mut r) || !record(&r, &mut x) || x.base != 0 {
            return Now::Gone;
        }
        let name = |r: &[u8], (d, a, n): (u32, usize, usize)| {
            let mut b = vec![];
            from_wide(r[a..a + n].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])), &mut b);
            (d, b)
        };
        let mut names: Vec<(u32, Vec<u8>)> = x.names.iter().map(|n| name(&r, *n)).collect();
        if let Some((a, b)) = x.list {
            let mut more: Vec<u32> = self.others(&r, a, b).unwrap_or_default().into_iter().map(|x| x.1).filter(|n| *n != number).collect();
            more.sort_unstable();
            more.dedup();
            let (mut s, mut y) = (vec![], Record::default());
            for n in more {
                if self.ask(n, &mut s) && record(&s, &mut y) && y.base == number {
                    names.extend(y.names.iter().map(|n| name(&s, *n)));
                    x.size = x.size.or(y.size);
                    x.tag |= y.tag;
                }
            }
        }
        if names.is_empty() { Now::Gone } else { Now::There(x.meta(number), names) }
    }
}

/// Where the journal of the disk stands that a path is on. Everybody may ask that.
pub fn journal(path: &str) -> Result<Journal, u32> {
    let l = path.get(..2).filter(|l| l.ends_with(':')).ok_or(0u32)?;
    let h = open(&wide(&format!("{l}\\")), FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS)?;
    journal_of(&h).map(|x| x.0)
}

/// The journal, and the oldest place in it that can still be read.
pub(crate) fn journal_of(h: &Handle) -> Result<(Journal, i64), u32> {
    let mut b = [0u8; 80];
    ioctl(h, QUERY_JOURNAL, &[], &mut b)?;
    Ok((Journal { id: u64_at(&b, 0), next: u64_at(&b, 16) as i64 }, u64_at(&b, 8) as i64))
}

/// How much the journal of the disk with this folder has told since this place, and how much of it the disk keeps at least, in
/// bytes. None: nobody can go on from there.
pub(crate) fn told_since(path: &str, at: Journal) -> Option<(u64, u64)> {
    let l = path.get(..2).filter(|l| l.ends_with(':'))?;
    let h = open(&wide(&format!("{l}\\")), FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS).ok()?;
    let mut b = [0u8; 80];
    ioctl(&h, QUERY_JOURNAL, &[], &mut b).ok()?;
    let (id, first, next, most) = (u64_at(&b, 0), u64_at(&b, 8) as i64, u64_at(&b, 16) as i64, u64_at(&b, 40));
    (id == at.id && (first..=next).contains(&at.next)).then(|| ((next - at.next) as u64, most))
}

/// Something that the journal says about a file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    /// With the number of times that the record was used before, in the upper 16 bits.
    pub file: u64,
    pub folder: u32,
    pub reason: u32,
}

/// Goes through what a read of the journal has brought. Returns where to go on.
pub(crate) fn entries(b: &[u8], mut f: impl FnMut(Entry)) -> i64 {
    let mut o = 8;
    while o + 60 <= b.len() {
        let len = u32_at(b, o) as usize;
        if len < 60 || o + len > b.len() {
            break;
        }
        // Version 2 of the records; disks that use 3 aren't NTFS.
        if u16_at(b, o + 4) == 2 {
            f(Entry { file: u64_at(b, o + 8), folder: u32_at(b, o + 16), reason: u32_at(b, o + 40) });
        }
        o += len;
    }
    if b.len() < 8 { 0 } else { u64_at(b, 0) as i64 }
}

/// The question for the next stretch of the journal. `wait`: until there is one.
pub(crate) fn question(j: Journal, wait: bool) -> [u8; 40] {
    let mut q = [0u8; 40];
    q[..8].copy_from_slice(&j.next.to_le_bytes());
    q[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    q[24..32].copy_from_slice(&u64::from(wait).to_le_bytes());
    q[32..].copy_from_slice(&j.id.to_le_bytes());
    q
}

/// How far back the journal is read again after a scan: the table on the disk can be some seconds behind.
const BEHIND: i64 = 4 << 20;

/// Where that is. The journal only answers for a place where a record begins, and one begins at every 4 KiB.
pub(crate) fn before(next: i64, first: i64) -> i64 {
    ((next - BEHIND) & !0xfff).max(first)
}

/// Records that are read at a time.
const PIECE: usize = 4 << 20;

/// Reads the whole table.
pub fn scan(root: &str, p: &Progress) -> Result<Disk, No> {
    let t = Table::open(root)?;
    let mut a = about(root);
    if a.system != "NTFS" {
        return Err(No::NotHere);
    }
    a.how = "file table".into();
    a.read = crate::scan::now();
    a.journal = journal_of(&t.disk).ok().map(|(j, first)| Journal { next: before(j.next, first), ..j });
    // Large parts of an old table are often empty.
    let size = t.record;
    let (all, block) = ((t.valid / size as u64) as u32, ((1 << 20) / size) as u32);
    let mut pieces: Vec<(u32, u32)> = vec![];
    for a in (0..all).step_by(block as usize) {
        let b = (a + block).min(all);
        if (a..b).any(|n| t.used(n)) {
            match pieces.last_mut() {
                Some(l) if l.1 == a && (b - l.0) as usize * size <= PIECE => l.1 = b,
                _ => pieces.push((a, b)),
            }
        }
    }

    // There are two ways to a piece of the table: from the disk itself, where one thread reads at a time so that it
    // goes straight on, or record by record from Windows, which has much of the table in memory if the computer runs for
    // a while. For a slow disk the second can be ten times as fast, and for a fast one it is the slower one: a few
    // records, asked for first, show what it would be this time.
    let next = AtomicUsize::new(0);
    let reading = Mutex::new(());
    let from_disk = AtomicU64::new(40_000_000);
    let cold = AtomicUsize::new(0);
    let fail: Mutex<Option<String>> = Mutex::new(None);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let work = || {
        let mut out = Part::default();
        let mut buf = vec![0u8; PIECE];
        while let Some((a, b)) = pieces.get(next.fetch_add(1, Relaxed)).copied() {
            if p.stop.load(Relaxed) || fail.lock().is_ok_and(|f| f.is_some()) {
                break;
            }
            let buf = &mut buf[..(b - a) as usize * size];
            let mut one = reading.lock().unwrap_or_else(|e| e.into_inner());
            let most = from_disk.load(Relaxed) * threads as u64 / 2;
            if cold.load(Relaxed) < 10 || a / block % 32 == 0 {
                if t.try_piece(a, b).is_some_and(|ns| ns < most) {
                    drop(one);
                    if t.piece(a, b, most, buf) {
                        cold.store(0, Relaxed);
                        out.piece(buf, a, size, true, p);
                        continue;
                    }
                    one = reading.lock().unwrap_or_else(|e| e.into_inner());
                } else {
                    cold.fetch_add(1, Relaxed);
                }
            }
            let start = Instant::now();
            let r = t.read(a as u64 * size as u64, buf);
            from_disk.store(start.elapsed().as_nanos() as u64 * PIECE as u64 / buf.len() as u64, Relaxed);
            drop(one);
            if let Err(e) = r {
                *fail.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                break;
            }
            out.piece(buf, a, size, false, p);
        }
        out
    };
    let parts: Vec<Part> = std::thread::scope(|s| {
        let l: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        l.into_iter().map(|w| w.join().unwrap_or_default()).collect()
    });
    if let Some(e) = fail.into_inner().unwrap_or_default() {
        return Err(No::Broken(e));
    }
    if p.stop.load(Relaxed) {
        return Err(No::Broken("stopped".into()));
    }

    // Files with more than one record: their parts were met in any order.
    let mut late: FxHashMap<u32, (Option<Meta>, Vec<(u32, Vec<u8>)>, Option<u64>, u32)> = FxHashMap::default();
    let mut batches = vec![];
    let mut top = Meta { attr: attr::FOLDER, ..Default::default() };
    for x in parts {
        batches.extend(x.batches);
        top = x.top.unwrap_or(top);
        for l in x.late {
            let e = late.entry(l.0).or_default();
            e.0 = e.0.or(l.1);
            e.1.extend(l.2);
            e.2 = e.2.or(l.3);
            e.3 |= l.4;
        }
    }
    let mut b = Batch::default();
    for (n, (m, names, size, tag)) in late {
        let Some(mut m) = m else { continue };
        if m.attr & attr::FOLDER == 0 {
            m.size = size.unwrap_or(0);
        }
        if matches!(tag, 0xA000_000C | 0xA000_0003) {
            m.attr |= attr::LINK;
        }
        names.iter().for_each(|(d, name)| b.push(*d, if m.attr & attr::FOLDER != 0 { n } else { NONE }, name, m));
    }
    batches.push(b);
    Ok(build(a, ROOT, top, Numbers::Records, batches))
}

/// The record of the topmost folder.
pub(crate) const ROOT: u32 = 5;

type Late = (u32, Option<Meta>, Vec<(u32, Vec<u8>)>, Option<u64>, u32);

/// What one thread has found.
#[derive(Default)]
struct Part {
    batches: Vec<Batch>,
    top: Option<Meta>,
    late: Vec<Late>,
}

impl Part {
    /// `mended`: the records come from Windows, which has done that already.
    fn piece(&mut self, buf: &mut [u8], first: u32, size: usize, mended: bool, p: &Progress) {
        let mut b = Batch::default();
        let (mut x, mut name) = (Record::default(), vec![]);
        for (i, r) in buf.chunks_exact_mut(size).enumerate() {
            let n = first + i as u32;
            if &r[..4] != b"FILE" || u16_at(r, 22) & 1 == 0 || !(mended || mend(r)) || !record(r, &mut x) {
                continue;
            }
            // The first 16 are the disk's own files.
            if n < 16 {
                if n == ROOT {
                    self.top = Some(x.meta(n));
                }
                continue;
            }
            let say = |(d, a, len): (u32, usize, usize), out: &mut Vec<u8>| {
                out.clear();
                from_wide(r[a..a + len].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])), out);
                d
            };
            if x.base != 0 || x.list.is_some() {
                let names = x.names.iter().map(|n| (say(*n, &mut name), name.clone())).collect();
                self.late.push((if x.base != 0 { x.base } else { n }, (x.base == 0).then(|| x.meta(n)), names, x.size, x.tag));
                continue;
            }
            let m = x.meta(n);
            for k in &x.names {
                let d = say(*k, &mut name);
                b.push(d, if x.folder { n } else { NONE }, &name, m);
            }
        }
        p.entries.fetch_add(b.len(), Relaxed);
        self.batches.push(b);
    }
}
