//! What Linux, Android and Apple's systems have in common: folders are held open while they are read, and what is in them
//! is asked by the name in the open folder. So it doesn't matter if a folder is moved meanwhile.

use super::here::{Mounts, list, stat};
use super::{Fail, Item, Look, Number};
use crate::disk::{Meta, attr};
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Arc;

/// A folder that is open for reading.
pub struct Dir {
    pub(super) fd: OwnedFd,
    pub path: Vec<u8>,
    /// Its number on the disk.
    pub(crate) id: u32,
    pub(super) dev: Dev,
    pub(super) mounts: Arc<Mounts>,
}

/// For opening a folder only to look at names in it, which is allowed for more folders than reading them.
#[cfg(any(target_os = "linux", target_os = "android"))]
const LOOK: i32 = libc::O_PATH;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
const LOOK: i32 = libc::O_RDONLY;

/// Which disk, or part of a disk.
pub(super) type Dev = (u32, u32);

/// Opens further folders of the same disk.
#[derive(Clone)]
pub struct Opener(Arc<Mounts>);

impl Opener {
    /// `id`: the number that the folder had when it was listed. By now, another one can be in its place.
    pub fn open(&self, path: &[u8], id: u32) -> Result<Dir, Fail> {
        let fd = open(path, libc::O_RDONLY)?;
        let s = stat_fd(&fd)?;
        if id != 0 && s.meta.id != id { Err(Fail::Gone) } else { Ok(Dir { fd, path: path.to_vec(), id: s.meta.id, dev: s.dev, mounts: self.0.clone() }) }
    }

    /// Does what is in this folder belong to the same index? None: it isn't at this path any more.
    pub fn belongs(&self, path: &[u8]) -> Option<bool> {
        if path == self.0.root {
            return Some(true);
        }
        let i = path.iter().rposition(|c| *c == b'/').unwrap_or(0);
        let up = stat(libc::AT_FDCWD, &c(&path[..i.max(1)]), b"").ok()?;
        Some(self.0.enters(&stat(libc::AT_FDCWD, &c(path), b"").ok()?, up.dev, path))
    }
}

/// A folder in which single names are looked at. As long as it is open, it is the same folder, wherever it is moved.
pub struct At(OwnedFd);

impl At {
    /// `id`: the number that the folder has to have; another one can be in its place by now.
    pub fn open(path: &[u8], id: u32) -> Result<At, Fail> {
        let fd = open(path, LOOK | libc::O_NOFOLLOW)?;
        if id != 0 && stat_fd(&fd)?.meta.id != id { Err(Fail::Gone) } else { Ok(At(fd)) }
    }

    pub fn look(&self, name: &[u8]) -> Look {
        said(stat(self.0.as_raw_fd(), &c(name), name))
    }

    /// Was it that folder all the time?
    pub fn still(&self) -> bool {
        true
    }
}

pub(super) fn c(path: &[u8]) -> CString {
    // No name has a 0 in it.
    CString::new(path).unwrap_or_default()
}

pub(super) fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

pub(super) fn fail() -> Fail {
    if matches!(errno(), libc::ENOENT | libc::ENOTDIR | libc::ESTALE) { Fail::Gone } else { Fail::Closed }
}

fn open(path: &[u8], how: i32) -> Result<OwnedFd, Fail> {
    let fd = unsafe { libc::open(c(path).as_ptr(), how | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if fd < 0 { Err(fail()) } else { Ok(unsafe { OwnedFd::from_raw_fd(fd) }) }
}

/// One file, and where it is.
pub(super) struct Stat {
    pub meta: Meta,
    pub dev: Dev,
    /// Another disk, or a part of one, is mounted here.
    pub top: bool,
    pub ino: u64,
}

/// The number by which a file is known in the index. Several disks can be in one index and use the same numbers, so it is
/// mixed with that of the disk.
pub(super) fn number(ino: u64, dev: Dev) -> u32 {
    let n = (ino as u32) ^ ((ino >> 32) as u32).wrapping_mul(0x9E37_79B1) ^ (dev.0 << 20 ^ dev.1).wrapping_mul(0x85EB_CA6B).rotate_left(13);
    // 0 is for those that have none.
    n.max(1)
}

/// The number of an open file.
pub(crate) fn id_of(fd: &OwnedFd) -> Option<u32> {
    stat_fd(fd).ok().map(|s| s.meta.id)
}

fn stat_fd(fd: &OwnedFd) -> Result<Stat, Fail> {
    stat(fd.as_raw_fd(), c"", b"")
}

pub(super) fn what(mode: u32, links: u64, name: &[u8]) -> u16 {
    let kind = mode & libc::S_IFMT as u32;
    let mut a = u16::from(name.first() == Some(&b'.')) * attr::HIDDEN;
    if kind == libc::S_IFDIR as u32 {
        a |= attr::FOLDER;
    } else if kind == libc::S_IFLNK as u32 {
        return a | attr::LINK;
    } else if kind != libc::S_IFREG as u32 {
        // Pipes, sockets and devices.
        a |= attr::SYSTEM;
    } else if links > 1 {
        a |= attr::NAMES;
    }
    a | u16::from(mode & 0o222 == 0) * attr::READ_ONLY
}

pub(super) fn secs(t: i64) -> u32 {
    t.clamp(0, u32::MAX as i64 - 1) as u32
}

impl Dir {
    pub fn open(path: &[u8]) -> Result<Dir, Fail> {
        let fd = open(path, libc::O_RDONLY)?;
        let s = stat_fd(&fd)?;
        let m = Mounts::below(path, s.dev);
        Ok(Dir { fd, path: path.to_vec(), id: s.meta.id, dev: s.dev, mounts: Arc::new(m) })
    }

    pub fn opener(&self) -> Opener {
        Opener(self.mounts.clone())
    }

    pub(crate) fn fd(&self) -> i32 {
        self.fd.as_raw_fd()
    }

    pub fn meta(&self) -> Meta {
        let name = self.path.rsplit(|c| *c == b'/').next().unwrap_or(b"");
        let m = stat_fd(&self.fd).map_or(Meta { attr: attr::FOLDER, ..Default::default() }, |s| s.meta);
        Meta { attr: m.attr | u16::from(name.first() == Some(&b'.')) * attr::HIDDEN, ..m }
    }

    /// Everything that is directly in it.
    pub fn list(&self, each: &mut dyn FnMut(Item)) -> Result<(), Fail> {
        list(self, each)
    }
}

pub fn look(path: &[u8]) -> Look {
    let name = path.rsplit(|c| *c == b'/').next().unwrap_or(b"");
    said(stat(libc::AT_FDCWD, &c(path), name))
}

/// Systems whose files keep their numbers. Others make them up each time that a disk is mounted.
const KEEP: &[&str] = &["ext2", "ext3", "ext4", "xfs", "btrfs", "f2fs", "zfs", "jfs", "bcachefs", "apfs", "hfs", "hfsplus"];

/// Which disk has which number, for the disks that were asked for so far.
static KNOWN: std::sync::Mutex<Vec<(Dev, String, String)>> = std::sync::Mutex::new(vec![]);

/// The number that the disk gave a file, if it keeps it wherever the file is moved on the same disk.
pub fn number_of(path: &str) -> Option<Number> {
    let s = stat(libc::AT_FDCWD, &c(path.as_bytes()), b"").ok()?;
    let mut l = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let i = l.iter().position(|d| d.0 == s.dev).unwrap_or_else(|| {
        let up = path.rfind('/').map_or("/", |i| &path[..i.max(1)]);
        let a = super::here::about(if s.top { path } else { up });
        l.push((s.dev, a.system, a.number));
        l.len() - 1
    });
    let (_, system, disk) = &l[i];
    if !KEEP.contains(&system.as_str()) {
        return None;
    }
    let mut n = Number { system: system.clone(), disk: disk.clone(), file: s.ino, generation: None };
    drop(l);
    if n.turn().is_none() {
        n.generation = super::here::generation(path.as_bytes(), s.ino);
    }
    Some(n)
}

/// The number as the index has it. None: there is no such disk here.
pub fn short(n: &Number) -> Option<u32> {
    let find = || KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|d| d.1 == n.system && d.2 == n.disk).map(|d| number(n.file, d.0));
    find().or_else(|| {
        super::here::mounts().iter().filter(|m| m.system == n.system).for_each(|m| drop(number_of(&m.at)));
        find()
    })
}

/// These systems don't say where a file with a number is. The index knows it.
pub fn path_of(_: &str, _: u64) -> Option<String> {
    None
}

fn said(s: Result<Stat, Fail>) -> Look {
    match s {
        Ok(s) => Look::There(s.meta),
        Err(Fail::Gone) => Look::Gone,
        Err(Fail::Closed) => Look::Closed,
    }
}
