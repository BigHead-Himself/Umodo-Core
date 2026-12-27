//! Windows: folders are read 64 KiB at a time, with all that the index needs in one go.

use super::{Fail, Item, Look, Number, Place};
use crate::disk::{About, Meta, attr};
use crate::names::{from_wide, to_wide};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::DeviceIoControl;

pub(crate) struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

pub(crate) fn last_error() -> u32 {
    unsafe { GetLastError() }
}

pub(crate) fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
pub(crate) fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
pub(crate) fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// The path with `\\?\` in front, with which it can be longer than 260 letters and end with a dot or a space.
fn wide(path: &[u8]) -> Vec<u16> {
    let mut w = to_wide(path);
    w.iter_mut().filter(|c| **c == u16::from(b'/')).for_each(|c| *c = u16::from(b'\\'));
    let net = w.starts_with(&[92, 92]);
    let mut out: Vec<u16> = (if net { r"\\?\UNC" } else { r"\\?\" }).encode_utf16().collect();
    out.extend_from_slice(if net { &w[1..] } else { &w });
    // C: alone would be the disk itself instead of its topmost folder.
    if out.last() == Some(&u16::from(b':')) {
        out.push(92);
    }
    out.push(0);
    out
}

pub(crate) fn open(wide: &[u16], access: u32, flags: u32) -> Result<Handle, u32> {
    let h = unsafe { CreateFileW(wide.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, flags, null_mut()) };
    if h == INVALID_HANDLE_VALUE { Err(last_error()) } else { Ok(Handle(h)) }
}

/// Asks the disk something. Returns how many bytes came back.
pub(crate) fn ioctl(h: &Handle, code: u32, input: &[u8], out: &mut [u8]) -> Result<usize, u32> {
    let mut n = 0u32;
    let i = if input.is_empty() { null() } else { input.as_ptr() as *const c_void };
    let ok = unsafe { DeviceIoControl(h.0, code, i, input.len() as u32, out.as_mut_ptr() as *mut c_void, out.len() as u32, &mut n, null_mut()) };
    if ok == 0 { Err(last_error()) } else { Ok(n as usize) }
}

/// Reads from a disk; place and length are whole sectors.
pub(crate) fn read_at(h: &Handle, at: u64, buf: &mut [u8]) -> Result<usize, u32> {
    let mut n = 0u32;
    unsafe {
        let mut o: windows_sys::Win32::System::IO::OVERLAPPED = std::mem::zeroed();
        o.Anonymous.Anonymous.Offset = at as u32;
        o.Anonymous.Anonymous.OffsetHigh = (at >> 32) as u32;
        if ReadFile(h.0, buf.as_mut_ptr(), buf.len() as u32, &mut n, &mut o) == 0 {
            return Err(last_error());
        }
    }
    Ok(n as usize)
}

/// Seconds since 1970 from tenths of millionths of a second since 1601. 0: not known.
pub(crate) fn secs(t: u64) -> u32 {
    (t as i64 / 10_000_000).checked_sub(11_644_473_600).filter(|s| *s > 0).map_or(0, |s| s.min(u32::MAX as i64 - 1) as u32)
}

/// The attributes of Windows as those of the index. `tag` says what kind of link it is.
pub(crate) fn what(a: u32, tag: u32) -> u16 {
    let link = a & FILE_ATTRIBUTE_REPARSE_POINT != 0 && matches!(tag, 0xA000_000C | 0xA000_0003);
    [
        (FILE_ATTRIBUTE_DIRECTORY, attr::FOLDER),
        (FILE_ATTRIBUTE_HIDDEN, attr::HIDDEN),
        (FILE_ATTRIBUTE_SYSTEM, attr::SYSTEM),
        (FILE_ATTRIBUTE_READONLY, attr::READ_ONLY),
        (FILE_ATTRIBUTE_COMPRESSED, attr::COMPRESSED),
        (FILE_ATTRIBUTE_ENCRYPTED, attr::ENCRYPTED),
        (FILE_ATTRIBUTE_TEMPORARY, attr::TEMPORARY),
        (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, attr::OFFLINE),
    ]
    .iter()
    .filter(|x| a & x.0 != 0)
    .fold(if link { attr::LINK } else { 0 }, |s, x| s | x.1)
}

/// A folder that is open for reading.
pub struct Dir {
    handle: Handle,
    pub path: Vec<u8>,
    /// Files on this disk are known by their numbers.
    sure: bool,
}

/// Opens further folders of the same disk.
#[derive(Clone)]
pub struct Opener {
    sure: bool,
}

impl Opener {
    /// `id`: the number that the folder had when it was listed. By now, another one can be in its place.
    pub fn open(&self, path: &[u8], id: u32) -> Result<Dir, Fail> {
        let d = Dir { sure: self.sure, ..Dir::open_any(path)? };
        if self.sure && id != 0 && d.meta().id != id { Err(Fail::Gone) } else { Ok(d) }
    }

    /// Does what is in this folder belong to the same index? None: it isn't at this path any more.
    pub fn belongs(&self, _: &[u8]) -> Option<bool> {
        // Where other disks begin is a kind of link here.
        Some(true)
    }
}

/// A folder in which single names are looked at.
pub struct At(Vec<u8>);

impl At {
    pub fn open(path: &[u8], _: u32) -> Result<At, Fail> {
        Ok(At(path.to_vec()))
    }

    pub fn look(&self, name: &[u8]) -> Look {
        look(&crate::join(&self.0, name))
    }

    /// Was it that folder all the time?
    pub fn still(&self) -> bool {
        match look(&self.0) {
            Look::There(m) => m.attr & attr::FOLDER != 0,
            Look::Closed => true,
            Look::Gone => false,
        }
    }
}

const LIST: u32 = FILE_LIST_DIRECTORY | SYNCHRONIZE;

impl Dir {
    pub fn open(path: &[u8]) -> Result<Dir, Fail> {
        let mut d = Dir::open_any(path)?;
        let mut kind = [0u16; 32];
        d.sure = unsafe { GetVolumeInformationByHandleW(d.handle.0, null_mut(), 0, null_mut(), null_mut(), null_mut(), kind.as_mut_ptr(), 32) } != 0
            && kind.starts_with(&[78, 84, 70, 83, 0]);
        Ok(d)
    }

    fn open_any(path: &[u8]) -> Result<Dir, Fail> {
        match open(&wide(path), LIST, FILE_FLAG_BACKUP_SEMANTICS) {
            Ok(handle) => Ok(Dir { handle, path: path.to_vec(), sure: false }),
            Err(2 | 3 | 267) => Err(Fail::Gone),
            Err(_) => Err(Fail::Closed),
        }
    }

    pub fn opener(&self) -> Opener {
        Opener { sure: self.sure }
    }

    pub fn meta(&self) -> Meta {
        by_handle(&self.handle).map_or(Meta { attr: attr::FOLDER, ..Default::default() }, |x| x.0)
    }

    /// Everything that is directly in it. Damaged folders tell what can still be read, and then fail.
    pub fn list(&self, each: &mut dyn FnMut(Item)) -> Result<(), Fail> {
        thread_local!(static BUF: std::cell::RefCell<(Vec<u64>, Vec<u8>)> = std::cell::RefCell::new((vec![0; 8192], vec![])));
        BUF.with_borrow_mut(|(buf, name)| {
            let (mut again, mut class, mut size, mut none) = (None, FileIdBothDirectoryInfo, 65536, true);
            loop {
                let h = again.as_ref().unwrap_or(&self.handle);
                if unsafe { GetFileInformationByHandleEx(h.0, class, buf.as_mut_ptr() as *mut c_void, size) } == 0 {
                    match last_error() {
                        18 => return Ok(()),
                        // A disk that has no numbers for its files.
                        87 if none && class == FileIdBothDirectoryInfo => class = FileFullDirectoryInfo,
                        // One bad entry spoils 64 KiB of good ones: with less at a time, more of them can be saved.
                        1392 if size > 4096 && none => {
                            again = Some(open(&wide(&self.path), LIST, FILE_FLAG_BACKUP_SEMANTICS).map_err(|_| Fail::Closed)?);
                            (class, size) = (FileFullDirectoryInfo, 4096);
                        }
                        2 | 3 => return Err(Fail::Gone),
                        _ => return Err(Fail::Closed),
                    }
                    continue;
                }
                none = false;
                let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len() * 8) };
                let mut o = 0;
                loop {
                    let e = &b[o..];
                    let (a, len, tag) = (u32_at(e, 56), u32_at(e, 60) as usize, u32_at(e, 64));
                    let (at, id) = if class == FileIdBothDirectoryInfo { (104, u32_at(e, 96)) } else { (68, 0) };
                    let w: &[u16] = unsafe { std::slice::from_raw_parts(e[at..at + len].as_ptr() as *const u16, len / 2) };
                    if w != [46] && w != [46, 46] {
                        name.clear();
                        from_wide(w.iter().copied(), name);
                        let attr = what(a, tag);
                        let folder = attr & attr::FOLDER != 0;
                        each(Item {
                            name,
                            meta: Meta { size: if folder { 0 } else { u64_at(e, 40) }, time: secs(u64_at(e, 24)), made: secs(u64_at(e, 8)), attr, id },
                            enter: folder && attr & attr::LINK == 0,
                        });
                    }
                    match u32_at(e, 0) as usize {
                        0 => break,
                        n => o += n,
                    }
                }
            }
        })
    }
}

/// What an open file is like, and how many names it has.
fn by_handle(h: &Handle) -> Option<(Meta, u32)> {
    unsafe {
        let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(h.0, &mut i) == 0 {
            return None;
        }
        let mut tag: FILE_ATTRIBUTE_TAG_INFO = std::mem::zeroed();
        if i.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            GetFileInformationByHandleEx(h.0, FileAttributeTagInfo, &mut tag as *mut _ as *mut c_void, 8);
        }
        let t = |f: windows_sys::Win32::Foundation::FILETIME| secs((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64);
        let attr = what(i.dwFileAttributes, tag.ReparseTag);
        let size = (i.nFileSizeHigh as u64) << 32 | i.nFileSizeLow as u64;
        Some((
            Meta { size: if attr & attr::FOLDER != 0 { 0 } else { size }, time: t(i.ftLastWriteTime), made: t(i.ftCreationTime), attr, id: i.nFileIndexLow },
            i.nNumberOfLinks,
        ))
    }
}

const ONLY_LOOK: u32 = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;

pub fn look(path: &[u8]) -> Look {
    let w = wide(path);
    match open(&w, FILE_READ_ATTRIBUTES, ONLY_LOOK) {
        Ok(h) => by_handle(&h).map_or(Look::Closed, |x| Look::There(x.0)),
        Err(2 | 3 | 123 | 161 | 267) => Look::Gone,
        // Some files let nobody near them, like the page file; their folder still knows them.
        Err(_) => unsafe {
            let mut d: WIN32_FIND_DATAW = std::mem::zeroed();
            let h = FindFirstFileExW(w.as_ptr(), FindExInfoBasic, &mut d as *mut _ as *mut c_void, FindExSearchNameMatch, null(), 0);
            if h == INVALID_HANDLE_VALUE {
                return if matches!(last_error(), 2 | 3 | 18) { Look::Gone } else { Look::Closed };
            }
            FindClose(h);
            let t = |f: windows_sys::Win32::Foundation::FILETIME| secs((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64);
            Look::There(Meta {
                size: (d.nFileSizeHigh as u64) << 32 | d.nFileSizeLow as u64,
                time: t(d.ftLastWriteTime),
                made: t(d.ftCreationTime),
                attr: what(d.dwFileAttributes, d.dwReserved0),
                id: 0,
            })
        },
    }
}

/// A file as it is now, found by the number that NTFS gave it.
pub(crate) enum NtfsFile {
    /// With all its paths, without the letter of the disk: `/Work/a.txt`. If there is only one, also with the number of its
    /// folder and its name there: these two are told at once, so they belong together even while folders are moved.
    There(Meta, Vec<Vec<u8>>, Option<(u64, Vec<u8>)>),
    Gone,
    Closed,
}

/// `root`: any open file or folder of the disk.
pub(crate) fn by_number(root: &Handle, letter: &str, number: u64) -> NtfsFile {
    let h = unsafe {
        let mut d: FILE_ID_DESCRIPTOR = std::mem::zeroed();
        d.dwSize = size_of::<FILE_ID_DESCRIPTOR>() as u32;
        d.Type = FileIdType;
        d.Anonymous.FileId = number as i64;
        OpenFileById(root.0, &d, FILE_READ_ATTRIBUTES, 7, null(), ONLY_LOOK)
    };
    if h == INVALID_HANDLE_VALUE {
        return if matches!(last_error(), 2 | 3 | 87) { NtfsFile::Gone } else { NtfsFile::Closed };
    }
    let h = Handle(h);
    let Some((meta, links)) = by_handle(&h) else { return NtfsFile::Closed };
    let mut buf = vec![0u32; 16 * 1024 + 2];
    if unsafe { GetFileInformationByHandleEx(h.0, FileNameInfo, buf.as_mut_ptr() as *mut c_void, buf.len() as u32 * 4) } == 0 {
        // Deleted, but somebody has it open still.
        return if matches!(last_error(), 2 | 3 | 5 | 303) { NtfsFile::Gone } else { NtfsFile::Closed };
    }
    let w = unsafe { std::slice::from_raw_parts((buf.as_ptr() as *const u16).add(2), buf[0] as usize / 2) };
    let path = |w: &[u16]| {
        let mut b = vec![];
        from_wide(w.iter().copied(), &mut b);
        b.iter_mut().filter(|c| **c == b'\\').for_each(|c| *c = b'/');
        b
    };
    let first = path(w);
    if links < 2 {
        return NtfsFile::There(meta, vec![first], in_folder(&h));
    }
    // All names of a file that has several.
    let mut all = vec![];
    let full = [letter.as_bytes(), &first].concat();
    let mut name = vec![0u16; 32 * 1024];
    let mut n = name.len() as u32;
    unsafe {
        let f = FindFirstFileNameW(wide(&full).as_ptr(), 0, &mut n, name.as_mut_ptr());
        if f == INVALID_HANDLE_VALUE {
            // It was moved just now, or it lets nobody near its names.
            return NtfsFile::Closed;
        }
        loop {
            all.push(path(&name[..n.saturating_sub(1) as usize]));
            n = name.len() as u32;
            if FindNextFileNameW(f, &mut n, name.as_mut_ptr()) == 0 {
                break;
            }
        }
        FindClose(f);
    }
    NtfsFile::There(meta, all, None)
}

/// The number of the folder that an open file is in, and its name there. What the journal hides from normal users, a file
/// says about itself to everybody who may open it.
fn in_folder(h: &Handle) -> Option<(u64, Vec<u8>)> {
    const READ_FILE_USN_DATA: u32 = 0x0009_00EB;
    let mut b = [0u8; 1024];
    let n = ioctl(h, READ_FILE_USN_DATA, &[], &mut b).ok()?;
    let (len, at) = (u16_at(&b, 56) as usize, u16_at(&b, 58) as usize);
    if u16_at(&b, 4) != 2 || at + len > n {
        return None;
    }
    let mut name = vec![];
    from_wide(b[at..at + len].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])), &mut name);
    Some((u64_at(&b, 16), name))
}

/// The number that the disk gave a file, if it keeps it wherever the file is moved on the same disk.
pub fn number_of(path: &str) -> Option<Number> {
    let h = open(&wide(path.as_bytes()), FILE_READ_ATTRIBUTES, ONLY_LOOK).ok()?;
    let (mut id, mut system) = ([0u8; 24], [0u16; 32]);
    unsafe {
        if GetVolumeInformationByHandleW(h.0, null_mut(), 0, null_mut(), null_mut(), null_mut(), system.as_mut_ptr(), 32) == 0 || text(&system) != "NTFS" {
            return None;
        }
        if GetFileInformationByHandleEx(h.0, FileIdInfo, id.as_mut_ptr() as *mut c_void, 24) == 0 {
            return None;
        }
    }
    Some(Number { system: "ntfs".into(), disk: format!("{:016x}", u64_at(&id, 0)), file: u64_at(&id, 8), generation: None })
}

/// The number as the index has it.
pub fn short(n: &Number) -> Option<u32> {
    (n.system == "ntfs").then_some(n.file as u32)
}

/// Where the file with this number is now, on the disk that has this letter.
pub fn path_of(root: &str, file: u64) -> Option<String> {
    let letter = root.get(..2).filter(|l| l.ends_with(':'))?;
    let h = open(&wide(format!("{letter}/").as_bytes()), FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS).ok()?;
    match by_number(&h, letter, file) {
        NtfsFile::There(_, l, _) => Some(format!("{letter}{}", String::from_utf8_lossy(l.first()?))),
        _ => None,
    }
}

fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// What is known about the disk that a folder is on.
pub fn about(root: &str) -> About {
    let letter = root.get(..2).filter(|l| l.ends_with(':'));
    let mut w = wide(letter.map_or(root.to_string(), |l| format!("{l}/")).as_bytes());
    if w[w.len() - 2] != 92 {
        w.insert(w.len() - 1, 92);
    }
    let (mut label, mut system, mut number) = ([0u16; 261], [0u16; 261], 0u32);
    unsafe { GetVolumeInformationW(w.as_ptr(), label.as_mut_ptr(), 261, &mut number, null_mut(), null_mut(), system.as_mut_ptr(), 261) };
    // The drive's own number has 64 bits on NTFS, and is known to anybody who can open the topmost folder.
    let long = open(&w, FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS).ok().and_then(|h| {
        let mut out = [0u8; 24];
        (unsafe { GetFileInformationByHandleEx(h.0, FileIdInfo, out.as_mut_ptr() as *mut c_void, 24) } != 0).then(|| u64_at(&out, 0))
    });
    About {
        root: root.into(),
        system: text(&system),
        label: text(&label),
        number: long.map_or(format!("{number:08x}"), |l| format!("{l:016x}")),
        ..Default::default()
    }
}

/// All disks that have a letter.
pub fn disks() -> Vec<Place> {
    let mut buf = [0u16; 512];
    let n = unsafe { GetLogicalDriveStringsW(511, buf.as_mut_ptr()) } as usize;
    buf[..n.min(511)]
        .split(|c| *c == 0)
        .filter(|s| !s.is_empty())
        .filter_map(|s| {
            let mut w = s.to_vec();
            w.push(0);
            // 2 removable, 3 fixed, 4 on another computer, 5 a CD, 6 in memory.
            let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
            let root = String::from_utf16_lossy(s).replace('\\', "/");
            let a = about(&root);
            (matches!(kind, 2..=4 | 6) && !a.system.is_empty()).then_some(Place {
                root,
                system: a.system,
                label: a.label,
                number: a.number,
                loose: kind == 2,
                far: kind == 4,
            })
        })
        .collect()
}

/// Another number when disks have come or gone. Asking for it wakes no disk.
pub fn stamp() -> u64 {
    unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() as u64 }
}

/// Bytes of memory that this program takes: now in use, and at most so far.
pub fn memory() -> (u64, u64) {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    unsafe {
        let mut c: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        c.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        GetProcessMemoryInfo(windows_sys::Win32::System::Threading::GetCurrentProcess(), &mut c as *mut _ as *mut _, c.cb);
        (c.PrivateUsage as u64, c.PeakPagefileUsage as u64)
    }
}
