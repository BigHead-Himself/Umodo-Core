//! Linux and Android: folders are read with `getdents64`, and each file is asked with `statx`.

#[cfg(not(target_os = "android"))]
use super::unix::errno;
use super::unix::{Dev, Dir, Stat, fail, number, secs, what};
use super::{Fail, Item, Place};
use crate::disk::{About, Meta, attr};

/// Other disks that are part of the tree.
#[derive(Debug, Default)]
pub(crate) struct Mounts {
    /// Folders where another disk begins that belongs to the same index.
    enter: Vec<Vec<u8>>,
    btrfs: bool,
    pub root: Vec<u8>,
}

#[cfg(not(target_os = "android"))]
pub(super) fn stat(fd: i32, path: &std::ffi::CStr, name: &[u8]) -> Result<Stat, Fail> {
    unsafe {
        let mut s: libc::statx = std::mem::zeroed();
        let flags = libc::AT_SYMLINK_NOFOLLOW | libc::AT_NO_AUTOMOUNT | libc::AT_STATX_DONT_SYNC | if path.is_empty() { libc::AT_EMPTY_PATH } else { 0 };
        if libc::statx(fd, path.as_ptr(), flags, libc::STATX_BASIC_STATS | libc::STATX_BTIME, &mut s) != 0 {
            // Kernels before 4.11, and some boxes that programs are locked in.
            return if matches!(errno(), libc::ENOSYS | libc::EPERM) { stat_old(fd, path, name) } else { Err(fail()) };
        }
        let a = what(s.stx_mode as u32, s.stx_nlink as u64, name);
        let dev = (s.stx_dev_major, s.stx_dev_minor);
        let made = if s.stx_mask & libc::STATX_BTIME != 0 { secs(s.stx_btime.tv_sec) } else { 0 };
        Ok(Stat {
            meta: Meta { size: if a & attr::FOLDER != 0 { 0 } else { s.stx_size }, time: secs(s.stx_mtime.tv_sec), made, attr: a, id: number(s.stx_ino, dev) },
            dev,
            top: s.stx_attributes & libc::STATX_ATTR_MOUNT_ROOT as u64 != 0,
            ino: s.stx_ino,
        })
    }
}

/// On Android `statx` ends the program on some versions, so it isn't tried there.
#[cfg(target_os = "android")]
pub(super) fn stat(fd: i32, path: &std::ffi::CStr, name: &[u8]) -> Result<Stat, Fail> {
    stat_old(fd, path, name)
}

#[allow(clippy::unnecessary_cast)]
fn stat_old(fd: i32, path: &std::ffi::CStr, name: &[u8]) -> Result<Stat, Fail> {
    unsafe {
        let mut s: libc::stat64 = std::mem::zeroed();
        // An open file itself is asked in another way, which all kernels know.
        if if path.is_empty() { libc::fstat64(fd, &mut s) } else { libc::fstatat64(fd, path.as_ptr(), &mut s, libc::AT_SYMLINK_NOFOLLOW) } != 0 {
            return Err(fail());
        }
        let a = what(s.st_mode as u32, s.st_nlink as u64, name);
        let dev = s.st_dev as libc::dev_t;
        let dev = (libc::major(dev) as u32, libc::minor(dev) as u32);
        Ok(Stat {
            meta: Meta {
                size: if a & attr::FOLDER != 0 { 0 } else { s.st_size as u64 },
                time: secs(s.st_mtime as i64),
                made: 0,
                attr: a,
                id: number(s.st_ino as u64, dev),
            },
            dev,
            top: false,
            ino: s.st_ino as u64,
        })
    }
}

/// What the disk calls the generation of a file. The system has it in what it calls a handle: its length, its kind, and what
/// the disk writes there. Android doesn't let anybody ask for it.
pub(super) fn generation(path: &[u8], ino: u64) -> Option<u32> {
    #[cfg(target_os = "android")]
    return {
        _ = (path, ino);
        None
    };
    #[cfg(not(target_os = "android"))]
    {
        let (mut h, mut mount) = ([0u32; 34], 0i32);
        h[0] = 128;
        let p = super::unix::c(path);
        if unsafe { libc::syscall(libc::SYS_name_to_handle_at, libc::AT_FDCWD, p.as_ptr(), h.as_mut_ptr(), &mut mount, 0) } != 0 {
            return None;
        }
        // Two kinds are known: the number with 32 bits (ext2 to ext4, f2fs, jfs, xfs) or with 64 (xfs), and the generation.
        match (h[1], h[0]) {
            (1, 8) if h[2] as u64 == ino => Some(h[3]),
            (0x81, 12) if h[2] as u64 | (h[3] as u64) << 32 == ino => Some(h[4]),
            _ => None,
        }
    }
}

impl Dir {
    /// Where each disk begins that belongs to this folder.
    pub(crate) fn places(&self) -> Vec<Vec<u8>> {
        std::iter::once(self.path.clone()).chain(self.mounts.enter.iter().cloned()).collect()
    }
}

/// Everything that is directly in a folder.
pub(super) fn list(d: &Dir, each: &mut dyn FnMut(Item)) -> Result<(), Fail> {
    // A folder on btrfs only tells of what was in it when it was opened, or gone back to its beginning. Between that and now,
    // it began to be watched.
    unsafe { libc::lseek(d.fd(), 0, libc::SEEK_SET) };
    thread_local!(static BUF: std::cell::RefCell<(Vec<u64>, Vec<u8>, Vec<(u64, u32)>)> = std::cell::RefCell::new((vec![0; 8192], vec![], vec![])));
    BUF.with_borrow_mut(|(buf, names, list)| {
        names.clear();
        list.clear();
        loop {
            let n = unsafe { libc::syscall(libc::SYS_getdents64, d.fd(), buf.as_mut_ptr(), buf.len() * 8) };
            if n < 0 {
                return Err(fail());
            }
            if n == 0 {
                break;
            }
            let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize) };
            let mut o = 0;
            // The number of the file u64, where the next one is u64, the length u16, what it is u8, the name.
            while o + 19 <= b.len() {
                let len = u16::from_ne_bytes([b[o + 16], b[o + 17]]) as usize;
                if len < 20 {
                    break;
                }
                let e = &b[o..o + len];
                let name = &e[19..19 + memchr::memchr(0, &e[19..]).unwrap_or(0)];
                if !matches!(name, b"" | b"." | b"..") {
                    list.push((u64::from_ne_bytes(e[..8].try_into().unwrap()), names.len() as u32));
                    names.extend_from_slice(name);
                    names.push(0);
                }
                o += len;
            }
        }
        // By their numbers they mostly stand on the disk in this order, which saves a spinning disk much time.
        list.sort_unstable();
        for (_, at) in list.iter() {
            let z = &names[*at as usize..];
            let z = &z[..=memchr::memchr(0, z).unwrap_or(0)];
            let name = &z[..z.len() - 1];
            let Ok(path) = std::ffi::CStr::from_bytes_with_nul(z) else { continue };
            let Ok(s) = stat(d.fd(), path, name) else { continue };
            let folder = s.meta.attr & attr::FOLDER != 0;
            each(Item { name, meta: s.meta, enter: folder && (!s.top && s.dev == d.dev || d.mounts.enters(&s, d.dev, &crate::join(&d.path, name))) });
        }
        Ok(())
    })
}

pub(super) struct Mount {
    dev: String,
    /// What part of the disk it is; `/` for all of it.
    part: String,
    pub at: String,
    pub system: String,
    source: String,
}

pub(super) fn mounts() -> Vec<Mount> {
    // \040 is a space.
    let plain = |s: &str| {
        let b = s.as_bytes();
        let (mut out, mut i) = (vec![], 0);
        while i < b.len() {
            match b.get(i + 1..i + 4).filter(|_| b[i] == b'\\').and_then(|d| std::str::from_utf8(d).ok()).and_then(|d| u8::from_str_radix(d, 8).ok()) {
                Some(c) => {
                    out.push(c);
                    i += 4;
                }
                None => {
                    out.push(b[i]);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (a, b) = l.split_once(" - ")?;
            let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
            Some(Mount { dev: a.get(2)?.to_string(), part: plain(a.get(3)?), at: plain(a.get(4)?), system: b.first()?.to_string(), source: plain(b.get(1)?) })
        })
        .collect()
}

const DISKS: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "zfs", "f2fs", "jfs", "bcachefs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk", "hfsplus", "apfs", "udf", "iso9660",
    "reiserfs", "nilfs2",
];
const FAR: &[&str] = &["nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "fuse.rclone", "9p", "virtiofs", "vboxsf", "davfs", "fuse.davfs2"];

impl Mount {
    fn far(&self) -> bool {
        FAR.contains(&self.system.as_str())
    }

    /// A disk that can be taken away: it is mounted where such disks are, or says so.
    fn loose(&self) -> bool {
        ["/run/media/", "/media/", "/mnt/"].iter().any(|p| self.at.starts_with(p)) || {
            let sys = format!("/sys/dev/block/{}", self.dev);
            let one = |p: String| std::fs::read_to_string(p).is_ok_and(|s| s.trim() == "1");
            one(format!("{sys}/removable"))
                || one(format!("{sys}/../removable"))
                || std::fs::canonicalize(&sys).is_ok_and(|p| p.to_string_lossy().contains("/usb"))
        }
    }

    /// Only a part of a disk that is shown elsewhere too.
    fn again(&self) -> bool {
        self.part != "/" && self.system != "btrfs"
    }
}

impl Mounts {
    /// Does what is in this folder belong to the same index? `up`: the disk of the folder that it is in.
    pub fn enters(&self, s: &Stat, up: Dev, path: &[u8]) -> bool {
        if !s.top && s.dev == up || self.enter.iter().any(|e| e == path) {
            return true;
        }
        // Parts of a btrfs disk look like disks of their own. Old states of the disk are such parts too, and would come up
        // as many more copies of everything.
        let mut names = path.rsplit(|c| *c == b'/');
        !s.top && self.btrfs && s.ino == 256 && !names.any(|n| n == b".snapshots")
    }

    /// What belongs to an index of this folder: all disks that are built in.
    pub fn below(path: &[u8], dev: Dev) -> Mounts {
        let mut m = Mounts { root: path.to_vec(), ..Default::default() };
        if cfg!(target_os = "android") {
            return m;
        }
        let top = String::from_utf8_lossy(path).trim_end_matches('/').to_string();
        for x in mounts() {
            if x.dev == format!("{}:{}", dev.0, dev.1) {
                m.btrfs |= x.system == "btrfs";
            }
            let below = x.at.strip_prefix(&top).is_some_and(|r| r.len() > 1 && r.starts_with('/'));
            if below && DISKS.contains(&x.system.as_str()) && !x.again() && !x.loose() {
                m.enter.push(x.at.into_bytes());
            }
        }
        m
    }
}

/// The name under which `/dev/disk/<kind>` has the device.
fn named(kind: &str, source: &str) -> Option<String> {
    let dev = std::fs::canonicalize(source).ok()?;
    std::fs::read_dir(format!("/dev/disk/{kind}"))
        .ok()?
        .flatten()
        .find(|e| std::fs::canonicalize(e.path()).is_ok_and(|p| p == dev))
        .map(|e| e.file_name().to_string_lossy().replace("\\x20", " "))
}

/// What is known about the disk that a folder is on.
pub fn about(root: &str) -> About {
    let mut a = About { root: root.into(), ..Default::default() };
    // The one whose place is the longest beginning of the path; of several at the same place, the last covers the others.
    let whole = std::fs::canonicalize(root).map_or(root.to_string(), |p| p.to_string_lossy().into_owned());
    let on = mounts().into_iter().filter(|m| m.at == "/" || whole == m.at || whole.starts_with(&format!("{}/", m.at))).max_by_key(|m| m.at.len());
    if let Some(m) = on {
        a.number = named("by-uuid", &m.source).unwrap_or_else(|| {
            // /storage/1A2B-3C4D: the card is known by this number. Otherwise the name of the device has to do, in a form that
            // can stand in an address. What all apps share on Android has none.
            let l = m.at.rsplit('/').next().unwrap_or("");
            match m.source.strip_prefix("/dev/").unwrap_or(&m.source) {
                _ if m.at.starts_with("/storage/") && l.len() == 9 => l.into(),
                "fuse" => String::new(),
                s => s.replace('/', "_"),
            }
        });
        a.label = named("by-label", &m.source).unwrap_or_default();
        a.system = m.system;
    }
    a
}

/// All disks. Those that are built in are one with the topmost folder.
pub fn disks() -> Vec<Place> {
    if cfg!(target_os = "android") {
        let mut l = vec!["/storage/emulated/0".to_string()];
        l.extend(
            mounts().into_iter().map(|m| m.at).filter(|p| {
                p.starts_with("/storage/") && !p.starts_with("/storage/emulated") && !p.starts_with("/storage/self") && p.matches('/').count() == 2
            }),
        );
        l.dedup();
        return l
            .into_iter()
            .filter(|p| std::path::Path::new(p).exists())
            .map(|root| {
                let a = about(&root);
                Place { loose: !root.contains("emulated"), root, system: a.system, label: a.label, number: a.number, far: false }
            })
            .collect();
    }
    let mut out: Vec<Place> = vec![];
    for m in mounts() {
        let far = m.far();
        if (m.at == "/" || far || DISKS.contains(&m.system.as_str()) && !m.again() && m.loose()) && !out.iter().any(|p| p.root == m.at) {
            let a = about(&m.at);
            out.push(Place { root: m.at.clone(), system: a.system, label: a.label, number: a.number, loose: m.at != "/" && !far, far });
        }
    }
    out
}

/// Another number when disks have come or gone.
pub fn stamp() -> u64 {
    let text = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
    // On Android, apps only see their own mounts, but the shared disks have folders here.
    let more = std::fs::read_dir("/storage").into_iter().flatten().flatten().map(|e| e.file_name().into_encoded_bytes()).collect::<Vec<_>>();
    super::code(std::iter::once(&text[..]).chain(more.iter().map(|m| &m[..])))
}

/// Bytes of memory that this program takes: now in use, and at most so far.
pub fn memory() -> (u64, u64) {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let get = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.trim().trim_end_matches(" kB").trim().parse::<u64>().ok()).unwrap_or(0) * 1024;
    (get("VmRSS:"), get("VmHWM:"))
}
