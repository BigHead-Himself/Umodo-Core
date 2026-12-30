//! macOS and iOS: a folder says what all its files are like in one go (`getattrlistbulk`).
//!
//! None of this has run on a Mac or an iPhone yet, it only compiles for them. So the quick way doesn't have to be
//! trusted: for the first few hundred files it is compared with the plain one, and if they ever differ, everything is
//! read in the plain way.

use super::unix::{Dev, Dir, Stat, fail, number, secs, what};
use super::{Fail, Item, Place};
use crate::disk::{About, Meta, attr};
use std::ffi::{CStr, c_void};
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

/// The disks of these systems never give a number again.
pub(super) fn generation(_: &[u8], _: u64) -> Option<u32> {
    None
}

/// Other disks below the folder.
#[derive(Debug, Default)]
pub(crate) struct Mounts {
    others: Vec<Vec<u8>>,
    pub root: Vec<u8>,
}

impl Mounts {
    /// Does what is in this folder belong to the same index?
    pub fn enters(&self, _: &Stat, _: Dev, path: &[u8]) -> bool {
        // The system and the user's files are two disks that look like one: folders of the second stand in the first,
        // without being places of another disk (firmlinks). So only where disks really begin, the index ends.
        path == self.root || !self.others.iter().any(|o| o == path)
    }

    pub fn below(path: &[u8], _: Dev) -> Mounts {
        Mounts { others: mounts().into_iter().map(|m| m.at.into_bytes()).filter(|m| m != path).collect(), root: path.to_vec() }
    }
}

fn flags(f: u32) -> u16 {
    /// The contents are only in iCloud.
    const DATALESS: u32 = 0x4000_0000;
    u16::from(f & libc::UF_HIDDEN != 0) * attr::HIDDEN
        | u16::from(f & libc::UF_COMPRESSED != 0) * attr::COMPRESSED
        | u16::from(f & DATALESS != 0) * attr::OFFLINE
}

pub(super) fn stat(fd: i32, path: &CStr, name: &[u8]) -> Result<Stat, Fail> {
    unsafe {
        let mut s: libc::stat = std::mem::zeroed();
        if if path.is_empty() { libc::fstat(fd, &mut s) } else { libc::fstatat(fd, path.as_ptr(), &mut s, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
            return Err(fail());
        }
        let a = what(s.st_mode as u32, s.st_nlink as u64, name) | flags(s.st_flags);
        let dev = (s.st_dev as u32, 0);
        Ok(Stat {
            meta: Meta {
                size: if a & attr::FOLDER != 0 { 0 } else { s.st_size as u64 },
                time: secs(s.st_mtime),
                made: secs(s.st_birthtime),
                attr: a,
                id: number(s.st_ino, dev),
            },
            dev,
            top: false,
            ino: s.st_ino,
        })
    }
}

/// So many files have to be the same in both ways before the quick one is believed.
const ENOUGH: usize = 500;

/// Everything that is directly in a folder.
pub(super) fn list(d: &Dir, each: &mut dyn FnMut(Item)) -> Result<(), Fail> {
    static SAME: AtomicUsize = AtomicUsize::new(0);
    static WRONG: AtomicBool = AtomicBool::new(false);
    if WRONG.load(Relaxed) {
        return plain(d, each);
    }
    if SAME.load(Relaxed) >= ENOUGH {
        return bulk(d, d.fd.as_raw_fd(), each);
    }
    let own = |how: &dyn Fn(&mut dyn FnMut(Item)) -> Result<(), Fail>| {
        let mut l = vec![];
        let r = how(&mut |i| l.push((i.name.to_vec(), i.meta)));
        l.sort_by(|a, b| a.0.cmp(&b.0));
        (l, r)
    };
    let quick = own(&|e| {
        let again = unsafe { libc::openat(d.fd.as_raw_fd(), c".".as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
        if again < 0 {
            return Err(fail());
        }
        let again = unsafe { OwnedFd::from_raw_fd(again) };
        bulk(d, again.as_raw_fd(), e)
    });
    if quick == own(&|e| plain(d, e)) {
        SAME.fetch_add(quick.0.len(), Relaxed);
    } else if quick != own(&|e| plain(d, e)) {
        // Not because something has changed in between.
        WRONG.store(true, Relaxed);
    }
    plain(d, each)
}

fn give(d: &Dir, name: &[u8], s: Stat, each: &mut dyn FnMut(Item)) {
    let folder = s.meta.attr & attr::FOLDER != 0;
    each(Item { name, meta: s.meta, enter: folder && (s.dev == d.dev || d.mounts.enters(&s, d.dev, &crate::join(&d.path, name))) });
}

/// One name after the other.
fn plain(d: &Dir, each: &mut dyn FnMut(Item)) -> Result<(), Fail> {
    unsafe {
        let own = libc::openat(d.fd.as_raw_fd(), c".".as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC);
        if own < 0 {
            return Err(fail());
        }
        let own = OwnedFd::from_raw_fd(own);
        let l = libc::fdopendir(own.as_raw_fd());
        if l.is_null() {
            return Err(fail());
        }
        // From here on it is closed with the list.
        let _ = own.into_raw_fd();
        loop {
            let e = libc::readdir(l);
            if e.is_null() {
                break;
            }
            let path = CStr::from_ptr((*e).d_name.as_ptr());
            let name = path.to_bytes();
            if !matches!(name, b"" | b"." | b"..") {
                if let Ok(s) = stat(d.fd.as_raw_fd(), path, name) {
                    give(d, name, s, each);
                }
            }
        }
        libc::closedir(l);
    }
    Ok(())
}

/// Many files with every call.
fn bulk(d: &Dir, fd: i32, each: &mut dyn FnMut(Item)) -> Result<(), Fail> {
    const ERROR: u32 = 0x2000_0000;
    let mut want: libc::attrlist = unsafe { std::mem::zeroed() };
    want.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    want.commonattr = libc::ATTR_CMN_RETURNED_ATTRS
        | ERROR
        | libc::ATTR_CMN_NAME
        | libc::ATTR_CMN_OBJTYPE
        | libc::ATTR_CMN_CRTIME
        | libc::ATTR_CMN_MODTIME
        | libc::ATTR_CMN_ACCESSMASK
        | libc::ATTR_CMN_FLAGS
        | libc::ATTR_CMN_FILEID;
    want.fileattr = libc::ATTR_FILE_LINKCOUNT | libc::ATTR_FILE_DATALENGTH;
    let mut buf = vec![0u64; 1 << 15];
    let mut z = vec![];
    loop {
        let n = unsafe { libc::getattrlistbulk(fd, &mut want as *mut _ as *mut c_void, buf.as_mut_ptr() as *mut c_void, buf.len() * 8, 0) };
        if n < 0 {
            return Err(fail());
        }
        if n == 0 {
            return Ok(());
        }
        let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len() * 8) };
        let mut o = 0;
        for _ in 0..n {
            let len = u32_at(b, o) as usize;
            // Its length, then five sets that say which of the values come next.
            let e = &b[o..o + len];
            let (common, file) = (u32_at(e, 4), u32_at(e, 16));
            let mut at = 24;
            let mut next = |there: bool, size: usize| {
                let was = at;
                at += if there { size } else { 0 };
                was
            };
            let error = next(common & ERROR != 0, 4);
            let name = next(common & libc::ATTR_CMN_NAME != 0, 8);
            let kind = next(common & libc::ATTR_CMN_OBJTYPE != 0, 4);
            let made = next(common & libc::ATTR_CMN_CRTIME != 0, 16);
            let time = next(common & libc::ATTR_CMN_MODTIME != 0, 16);
            let mode = next(common & libc::ATTR_CMN_ACCESSMASK != 0, 4);
            let flag = next(common & libc::ATTR_CMN_FLAGS != 0, 4);
            let ino = next(common & libc::ATTR_CMN_FILEID != 0, 8);
            let links = next(file & libc::ATTR_FILE_LINKCOUNT != 0, 4);
            let size = next(file & libc::ATTR_FILE_DATALENGTH != 0, 8);
            o += len;
            if common & libc::ATTR_CMN_NAME == 0 {
                continue;
            }
            // Where the name begins, counted from here, and its length with the 0 at its end.
            let (from, n) = (name + u32_at(e, name) as usize, u32_at(e, name + 4) as usize);
            z.clear();
            z.extend_from_slice(&e[from..from + n]);
            if z.last() != Some(&0) {
                z.push(0);
            }
            let Ok(path) = CStr::from_bytes_until_nul(&z) else { continue };
            let name = path.to_bytes();
            let all = libc::ATTR_CMN_OBJTYPE
                | libc::ATTR_CMN_CRTIME
                | libc::ATTR_CMN_MODTIME
                | libc::ATTR_CMN_ACCESSMASK
                | libc::ATTR_CMN_FLAGS
                | libc::ATTR_CMN_FILEID;
            let known = common & all == all && file == want.fileattr && (common & ERROR == 0 || u32_at(e, error) == 0);
            // 1: a file. Folders can be the place of another disk, and links have a size of their own: these are asked.
            if known && u32_at(e, kind) == 1 {
                let a = what(u32_at(e, mode) & 0o7777 | libc::S_IFREG as u32, u32_at(e, links) as u64, name) | flags(u32_at(e, flag));
                let meta = Meta {
                    size: u64_at(e, size),
                    time: secs(u64_at(e, time) as i64),
                    made: secs(u64_at(e, made) as i64),
                    attr: a,
                    id: number(u64_at(e, ino), d.dev),
                };
                each(Item { name, meta, enter: false });
            } else if let Ok(s) = stat(d.fd.as_raw_fd(), path, name) {
                give(d, name, s, each);
            }
        }
    }
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_ne_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_ne_bytes(b[o..o + 8].try_into().unwrap())
}

pub(super) struct Mount {
    pub at: String,
    pub system: String,
    from: String,
    flags: u32,
}

pub(super) fn mounts() -> Vec<Mount> {
    let text = |c: &[libc::c_char]| {
        let b: Vec<u8> = c.iter().map(|c| *c as u8).take_while(|c| *c != 0).collect();
        String::from_utf8_lossy(&b).into_owned()
    };
    unsafe {
        // The first call says how many there are.
        let n = libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT);
        let mut l: Vec<libc::statfs> = vec![std::mem::zeroed(); n.max(0) as usize + 8];
        let n = libc::getfsstat(l.as_mut_ptr(), (l.len() * size_of::<libc::statfs>()) as i32, libc::MNT_NOWAIT);
        l.truncate(n.max(0) as usize);
        l.iter().map(|m| Mount { at: text(&m.f_mntonname), system: text(&m.f_fstypename), from: text(&m.f_mntfromname), flags: m.f_flags }).collect()
    }
}

/// The number that a disk keeps wherever it is put in.
fn uuid(at: &str) -> Option<String> {
    let mut want: libc::attrlist = unsafe { std::mem::zeroed() };
    want.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    want.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
    let mut b = [0u8; 64];
    let path = std::ffi::CString::new(at).ok()?;
    let ok = unsafe { libc::getattrlist(path.as_ptr(), &mut want as *mut _ as *mut c_void, b.as_mut_ptr() as *mut c_void, b.len(), 0) } == 0;
    (ok && u32_at(&b, 0) >= 20)
        .then(|| b[4..20].iter().enumerate().map(|(i, x)| format!("{}{x:02X}", if matches!(i, 4 | 6 | 8 | 10) { "-" } else { "" })).collect())
}

/// What is known about the disk that a folder is on.
pub fn about(root: &str) -> About {
    let mut a = About { root: root.into(), ..Default::default() };
    let whole = std::fs::canonicalize(root).map_or(root.to_string(), |p| p.to_string_lossy().into_owned());
    let on = mounts().into_iter().filter(|m| m.at == "/" || whole == m.at || whole.starts_with(&format!("{}/", m.at))).max_by_key(|m| m.at.len());
    if let Some(m) = on {
        // The user's files are on a second disk that looks like a part of the first.
        let data = if m.at == "/" { "/System/Volumes/Data" } else { &m.at };
        a.number = uuid(data).or_else(|| uuid(&m.at)).unwrap_or(m.from);
        a.label = m.at.strip_prefix("/Volumes/").unwrap_or("").into();
        a.system = m.system;
    }
    a
}

/// All disks. An app on an iPhone only sees its own folder; others come from the user, who picks them.
pub fn disks() -> Vec<Place> {
    let place = |root: &str, loose, far| {
        let a = about(root);
        Place { root: root.into(), system: a.system, label: a.label, number: a.number, loose, far }
    };
    if cfg!(target_os = "ios") {
        let home = std::env::var("HOME").unwrap_or_default();
        return vec![place(&format!("{home}/Documents"), false, false)];
    }
    let shown = |m: &Mount| m.flags & libc::MNT_DONTBROWSE as u32 == 0 && m.at != "/" && !matches!(m.system.as_str(), "devfs" | "autofs");
    let mut l = vec![place("/", false, false)];
    l.extend(mounts().iter().filter(|m| shown(m)).map(|m| place(&m.at, true, m.flags & libc::MNT_LOCAL as u32 == 0)));
    l
}

/// Another number when disks have come or gone.
pub fn stamp() -> u64 {
    let l = mounts();
    super::code(l.iter().flat_map(|m| [m.at.as_bytes(), m.from.as_bytes()]))
}

/// Bytes of memory that this program has taken at most (twice: what it takes now isn't asked).
pub fn memory() -> (u64, u64) {
    unsafe {
        let mut u: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut u);
        (u.ru_maxrss as u64, u.ru_maxrss as u64)
    }
}
