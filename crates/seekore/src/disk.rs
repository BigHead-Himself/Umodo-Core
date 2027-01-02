//! The index of one disk, or of one folder and all that is below it.
//!
//! Every file and folder is an entry, and an entry is a number. The numbers go by the order of the names, so whatever a
//! search finds comes out in that order by itself. Each thing that is known about the entries stands in a list of its
//! own, and names that several entries share are kept once. On a disk of mostly system files and programs that is about 72 bytes
//! for an entry, and 32 of them are its name.
//!
//! What changes on the disk later stands behind the others, in `new`, until [`Disk::tidy`] sorts it in.

use crate::bits::{Bits, Ranks, Set};
use crate::names::{Names, natural, order};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// No entry, no folder.
pub const NONE: u32 = u32::MAX;

/// What is known about an entry beside its name and place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub size: u64,
    /// Seconds since 1970; 0 if it isn't known.
    pub time: u32,
    pub made: u32,
    /// See [`attr`].
    pub attr: u16,
    /// The number that the disk has for the file: the record of its NTFS table, or the lower half of its inode.
    pub id: u32,
}

/// What an entry is, one bit each.
pub mod attr {
    pub const FOLDER: u16 = 1;
    pub const HIDDEN: u16 = 2;
    pub const SYSTEM: u16 = 4;
    pub const READ_ONLY: u16 = 8;
    /// A link to another place: a symbolic link or a junction. What is behind it is indexed where it really is.
    pub const LINK: u16 = 16;
    pub const COMPRESSED: u16 = 32;
    pub const ENCRYPTED: u16 = 64;
    /// It is in the cloud, and opening it would download it.
    pub const OFFLINE: u16 = 128;
    pub const TEMPORARY: u16 = 256;
    /// A folder that couldn't be read.
    pub const CLOSED: u16 = 512;
    /// A file that has other names too, here or elsewhere on the disk. Only known on Linux and Apple's systems.
    pub const NAMES: u16 = 1024;
}

/// What is known about the disk itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct About {
    /// `C:/`, `/`, `/storage/emulated/0`, with `/` between the parts.
    pub root: String,
    /// The file system: NTFS, ext4, exFAT…
    pub system: String,
    pub label: String,
    /// The number of the disk, by which it is known again when it comes up under another letter.
    pub number: String,
    /// How it was read: "file table", "folders".
    pub how: String,
    /// When reading it began, in microseconds since 1970.
    pub read: i64,
    /// Up to where the disk's own journal of changes was followed.
    pub journal: Option<Journal>,
    /// Folders that couldn't be read.
    pub closed: u32,
    /// What was left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub id: u64,
    pub next: i64,
}

/// Entries with their names. A disk has two: the sorted one, and the new ones behind it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Part {
    pub names: Names,
    /// The first entry with each name, and behind the last one the number of entries.
    pub first: Vec<u32>,
    /// The entries that are the first with their name. Not kept for the new ones, where each has a name of its own.
    pub starts: Bits,
    pub ranks: Ranks,
    /// The number of the folder that it is in.
    pub parent: Vec<u32>,
    /// Bytes. Sizes of 4 GiB and more are in `big`, with [`NONE`] here. 0 for folders.
    pub size: Vec<u32>,
    pub time: Vec<u32>,
    pub made: Vec<u32>,
    pub attr: Vec<u16>,
    pub big: FxHashMap<u32, u64>,
    /// Entries that are no longer there.
    pub gone: Bits,
}

impl Part {
    pub fn len(&self) -> usize {
        self.parent.len()
    }

    /// The number of the name of the entry `i`.
    #[inline]
    pub fn name(&self, i: u32) -> usize {
        if self.starts.is_empty() { i as usize } else { self.ranks.before(&self.starts, i) + self.starts.get(i) as usize - 1 }
    }

    #[inline]
    pub fn size(&self, i: u32) -> u64 {
        match self.size[i as usize] {
            NONE => self.big.get(&i).copied().unwrap_or(NONE as u64),
            s => s as u64,
        }
    }

    pub fn set_size(&mut self, i: u32, size: u64) {
        if size >= NONE as u64 {
            self.big.insert(i, size);
            self.size[i as usize] = NONE;
        } else {
            if self.size[i as usize] == NONE {
                self.big.remove(&i);
            }
            self.size[i as usize] = size as u32;
        }
    }

    pub fn push(&mut self, name: &[u8], parent: u32, m: &Meta) {
        let i = self.len() as u32;
        self.names.push(name);
        self.first.push(i + 1);
        self.parent.push(parent);
        self.size.push(0);
        self.set_size(i, m.size);
        self.time.push(m.time);
        self.made.push(m.made);
        self.attr.push(m.attr);
        self.gone.push(false);
    }

    fn empty() -> Part {
        Part { names: Names::new(), first: vec![0], ..Default::default() }
    }
}

/// Which entry belongs to a number that the disk uses.
#[derive(Clone, Debug)]
pub(crate) enum Ids {
    /// The number of each entry.
    ByEntry(Vec<u32>),
    /// The entry of each record of an NTFS table, where changes are reported by record. A file with several names has
    /// several entries.
    ByRecord { first: Vec<u32>, more: FxHashMap<u32, Vec<u32>> },
}

/// What is in a folder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Below {
    /// Bytes of all files below it.
    pub size: u64,
    /// Files and folders directly in it.
    pub kids: u32,
}

#[derive(Clone, Debug)]
pub struct Disk {
    pub about: About,
    pub(crate) base: Part,
    pub(crate) new: Part,
    /// The entry of each folder, by the folder's number.
    pub(crate) dirs: Vec<u32>,
    /// Which entries of `base` were folders when it was sorted: the n-th of them is the folder n.
    pub(crate) base_dirs: Bits,
    pub(crate) base_ranks: Ranks,
    pub(crate) new_dirs: FxHashMap<u32, u32>,
    /// What was in each folder when `base` was sorted: `kids[kids_at[n]..kids_at[n + 1]]`, in the order of the names.
    pub(crate) kids_at: Vec<u32>,
    pub(crate) kids: Vec<u32>,
    pub(crate) new_kids: FxHashMap<u32, Vec<u32>>,
    pub(crate) new_names: FxHashMap<(u32, Box<[u8]>), u32>,
    pub(crate) below: Vec<Below>,
    pub(crate) ids: Ids,
    /// The number of the topmost folder that is indexed.
    pub(crate) root: u32,
    /// Another number for every state in which the entries have the same numbers.
    pub stamp: u64,
    /// How often something has come or gone in this state.
    pub changes: u64,
}

pub(crate) fn next_stamp() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Disk {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn from_parts(
        about: About,
        base: Part,
        dirs: Vec<u32>,
        base_dirs: Bits,
        kids_at: Vec<u32>,
        kids: Vec<u32>,
        below: Vec<Below>,
        ids: Ids,
        root: u32,
    ) -> Disk {
        let base_ranks = Ranks::new(&base_dirs);
        Disk {
            about,
            base,
            new: Part::empty(),
            dirs,
            base_dirs,
            base_ranks,
            new_dirs: Default::default(),
            kids_at,
            kids,
            new_kids: Default::default(),
            new_names: Default::default(),
            below,
            ids,
            root,
            stamp: next_stamp(),
            changes: 0,
        }
    }

    /// How many numbers entries have, with those that are gone.
    pub fn len(&self) -> usize {
        self.base.len() + self.new.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many files and folders there are.
    pub fn count(&self) -> usize {
        self.len() - self.base.gone.count() - self.new.gone.count()
    }

    pub fn folders(&self) -> usize {
        // Those above the root have a place too, but aren't part of it.
        self.dirs.iter().filter(|e| **e != NONE && self.is_there(**e)).count()
    }

    #[inline]
    pub(crate) fn part(&self, e: u32) -> (&Part, u32) {
        let n = self.base.len() as u32;
        if e < n { (&self.base, e) } else { (&self.new, e - n) }
    }

    #[inline]
    pub(crate) fn part_mut(&mut self, e: u32) -> (&mut Part, u32) {
        let n = self.base.len() as u32;
        if e < n { (&mut self.base, e) } else { (&mut self.new, e - n) }
    }

    pub fn is_there(&self, e: u32) -> bool {
        (e as usize) < self.len() && {
            let (p, i) = self.part(e);
            !p.gone.get(i)
        }
    }

    pub fn attr(&self, e: u32) -> u16 {
        let (p, i) = self.part(e);
        p.attr[i as usize]
    }

    #[inline]
    pub fn is_folder(&self, e: u32) -> bool {
        self.attr(e) & attr::FOLDER != 0
    }

    /// The bytes of a file, or of everything below a folder.
    pub fn size(&self, e: u32) -> u64 {
        match self.folder(e) {
            Some(d) => self.below[d as usize].size,
            None => {
                let (p, i) = self.part(e);
                p.size(i)
            }
        }
    }

    pub fn meta(&self, e: u32) -> Meta {
        Meta { id: self.id(e), ..self.meta_but_id(e) }
    }

    /// Without its number on the disk, which can take long to find.
    pub fn meta_but_id(&self, e: u32) -> Meta {
        let (p, i) = self.part(e);
        let k = i as usize;
        Meta { size: self.size(e), time: p.time[k], made: p.made[k], attr: p.attr[k], id: 0 }
    }

    /// The number that the disk has for it. On NTFS this looks through a long list.
    pub fn id(&self, e: u32) -> u32 {
        match &self.ids {
            Ids::ByEntry(v) => v[e as usize],
            Ids::ByRecord { first, more } => {
                first.iter().position(|x| *x == e).map(|r| r as u32).or_else(|| more.iter().find(|m| m.1.contains(&e)).map(|m| *m.0)).unwrap_or(0)
            }
        }
    }

    /// The same where another file with the same name can get the entry of the old one, and so an entry another number. None on
    /// NTFS: there it gets an entry of its own.
    pub fn own_id(&self, e: u32) -> Option<u32> {
        match &self.ids {
            Ids::ByEntry(v) => Some(v[e as usize]).filter(|id| *id != 0),
            Ids::ByRecord { .. } => None,
        }
    }

    /// Has the disk this number for it?
    pub fn is_number(&self, e: u32, id: u32) -> bool {
        match &self.ids {
            Ids::ByEntry(v) => v[e as usize] == id,
            Ids::ByRecord { first, more } => first.get(id as usize) == Some(&e) || more.get(&id).is_some_and(|l| l.contains(&e)),
        }
    }

    /// The numbers that the disk has for many entries, in one go.
    pub fn ids_of(&self, entries: &[u32]) -> Vec<u32> {
        if entries.is_empty() {
            return vec![];
        }
        let Ids::ByRecord { first, more } = &self.ids else { return entries.iter().map(|e| self.id(*e)).collect() };
        let mut want = crate::bits::Bits::none(self.len());
        entries.iter().for_each(|e| want.set(*e));
        let mut found = FxHashMap::default();
        for (r, e) in first.iter().enumerate().filter(|x| want.get(*x.1)) {
            found.insert(*e, r as u32);
        }
        for (r, l) in more {
            found.extend(l.iter().filter(|e| want.get(**e)).map(|e| (*e, *r)));
        }
        entries.iter().map(|e| found.get(e).copied().unwrap_or(0)).collect()
    }

    /// The entries that have this number on the disk. There is more than one if the file has several names.
    pub fn by_id(&self, id: u32) -> Vec<u32> {
        match &self.ids {
            Ids::ByEntry(v) => v.iter().enumerate().filter(|(e, x)| **x == id && self.is_there(*e as u32)).map(|x| x.0 as u32).collect(),
            Ids::ByRecord { first, more } => {
                first.get(id as usize).into_iter().chain(more.get(&id).into_iter().flatten()).copied().filter(|e| *e != NONE && self.is_there(*e)).collect()
            }
        }
    }

    /// Is there an entry with this number?
    pub fn has_id(&self, id: u32) -> bool {
        match &self.ids {
            Ids::ByEntry(v) => v.iter().zip(0..).any(|(x, e)| *x == id && self.is_there(e)),
            Ids::ByRecord { first, more } => {
                first.get(id as usize).into_iter().chain(more.get(&id).into_iter().flatten()).any(|e| *e != NONE && self.is_there(*e))
            }
        }
    }

    /// The same for many numbers, in one go: numbers and their entries.
    pub fn by_ids(&self, ids: &FxHashSet<u32>) -> Vec<(u32, u32)> {
        match &self.ids {
            _ if ids.is_empty() => vec![],
            Ids::ByEntry(v) => v.iter().zip(0..).filter(|(id, e)| ids.contains(id) && self.is_there(*e)).map(|(id, e)| (*id, e)).collect(),
            Ids::ByRecord { .. } => ids.iter().flat_map(|id| self.by_id(*id).into_iter().map(|e| (*id, e))).collect(),
        }
    }

    /// The name as it is on disk: UTF-8, or whatever bytes the disk has.
    pub fn name_bytes(&self, e: u32) -> Cow<'_, [u8]> {
        let (p, i) = self.part(e);
        p.names.exact(p.name(i))
    }

    pub fn name(&self, e: u32) -> Cow<'_, str> {
        let (p, i) = self.part(e);
        p.names.say(p.name(i))
    }

    #[inline]
    pub(crate) fn folded(&self, e: u32) -> &[u8] {
        let (p, i) = self.part(e);
        p.names.folded(p.name(i))
    }

    /// The number of a folder, by which its contents know it.
    #[inline]
    pub(crate) fn folder(&self, e: u32) -> Option<u32> {
        let n = self.base.len() as u32;
        if e >= n {
            return self.new_dirs.get(&e).copied();
        }
        // A file that became a folder is a new entry, so this never changes.
        self.base_dirs.get(e).then(|| self.base_ranks.before(&self.base_dirs, e) as u32)
    }

    /// The folder that it is in.
    pub fn parent(&self, e: u32) -> Option<u32> {
        let (p, i) = self.part(e);
        match p.parent[i as usize] {
            NONE => None,
            d => Some(self.dirs[d as usize]).filter(|e| *e != NONE),
        }
    }

    /// The topmost folder.
    pub fn root(&self) -> u32 {
        self.dirs[self.root as usize]
    }

    /// The whole path, with `/` between the parts.
    pub fn path(&self, e: u32) -> String {
        String::from_utf8(self.path_bytes(e)).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
    }

    pub fn path_bytes(&self, e: u32) -> Vec<u8> {
        let mut parts = vec![];
        let mut at = Some(e);
        while let Some(e) = at {
            parts.push(self.name_bytes(e));
            at = self.parent(e);
            if parts.len() > 4000 {
                break;
            }
        }
        let mut out = Vec::with_capacity(parts.iter().map(|p| p.len() + 1).sum());
        for (n, p) in parts.iter().rev().enumerate() {
            if n > 0 {
                out.push(b'/');
            }
            out.extend_from_slice(p);
        }
        // C: alone would be another folder, and the root of Linux has no name.
        if out.is_empty() || (parts.len() == 1 && out.ends_with(b":")) {
            out.push(b'/');
        }
        out
    }

    /// The path that the system opens it by.
    pub fn os_path(&self, e: u32) -> std::path::PathBuf {
        crate::os_path(&self.path_bytes(e))
    }

    /// Bytes of these entries together. What is in a folder that is among them counts once.
    pub fn size_of(&self, l: &Set) -> u64 {
        // For each folder, once it is known: 2 if it or one above it is among them, otherwise 1.
        let known: Vec<AtomicU8> = self.dirs.iter().map(|_| AtomicU8::new(0)).collect();
        let above = |e: u32| {
            let (p, i) = self.part(e);
            p.parent[i as usize]
        };
        let inside = |first: u32| {
            let (mut way, mut d, mut is) = (vec![], first, 1);
            while d != NONE {
                is = known[d as usize].load(Relaxed);
                if is != 0 {
                    break;
                }
                way.push(d);
                let e = self.dirs[d as usize];
                (is, d) = if e == NONE {
                    (1, NONE)
                } else if l.get(e) {
                    (2, NONE)
                } else {
                    (1, above(e))
                };
            }
            way.iter().for_each(|d| known[*d as usize].store(is, Relaxed));
            is == 2
        };
        crate::hurry::together(|| l.par().filter(|e| !inside(above(*e))).map(|e| self.size(e)).sum())
    }

    /// What is directly in a folder, in the order of the names. What came later stands at the end.
    pub fn kids(&self, folder: u32) -> Vec<u32> {
        self.folder(folder).map_or(vec![], |d| self.kids_of(d).collect())
    }

    pub(crate) fn kids_of(&self, d: u32) -> impl Iterator<Item = u32> + '_ {
        self.base_kids(d).iter().copied().chain(self.new_kids.get(&d).into_iter().flatten().copied()).filter(|e| self.is_there(*e))
    }

    fn base_kids(&self, d: u32) -> &[u32] {
        match self.kids_at.get(d as usize + 1) {
            Some(b) => &self.kids[self.kids_at[d as usize] as usize..*b as usize],
            None => &[],
        }
    }

    /// What in a folder has this name, which is folded: capitals don't count.
    pub(crate) fn called(&self, d: u32, name: &[u8]) -> Vec<u32> {
        // These lie in the order of their names.
        let l = self.base_kids(d);
        let from = l.partition_point(|e| natural(self.folded(*e), name).is_lt());
        let old = l[from..].iter().take_while(|e| natural(self.folded(**e), name).is_eq());
        old.chain(self.new_kids.get(&d).into_iter().flatten()).copied().filter(|e| self.is_there(*e) && self.folded(*e) == name).collect()
    }

    /// The entry with exactly this name in a folder.
    pub(crate) fn kid(&self, d: u32, name: &[u8]) -> Option<u32> {
        if !self.new_names.is_empty()
            && let Some(e) = self.new_names.get(&(d, Box::from(name)))
        {
            return Some(*e);
        }
        let list = self.base_kids(d);
        if list.is_empty() {
            return None;
        }
        let mut one = Names::new();
        one.push(name);
        let find = |x: &u32| {
            let n = self.base.name(*x);
            order((self.base.names.folded(n), &self.base.names.exact(n)), (one.folded(0), name))
        };
        let i = list.binary_search_by(find).ok()?;
        // Twice the same name can't be, but a name that was given again after it was gone can.
        Some(list[i]).filter(|e| self.is_there(*e))
    }

    /// The entry at a path. Capitals only count if two names differ in nothing else.
    pub fn find_path(&self, path: &str) -> Option<u32> {
        let parts = path_parts(path);
        let tops = path_parts(&self.about.root);
        if parts.len() < tops.len() {
            return None;
        }
        let mut one = Names::new();
        parts.iter().for_each(|p| one.push(p.as_bytes()));
        // The folders above the root of the index are named in its own path.
        for (i, t) in tops.iter().enumerate() {
            if one.folded_str(i) != umodo_formats::fold::fold(t) {
                return None;
            }
        }
        let mut at = self.root();
        for i in tops.len()..parts.len() {
            let d = self.folder(at)?;
            at = self.kid(d, parts[i].as_bytes()).or_else(|| self.kids_of(d).find(|e| self.folded(*e) == one.folded(i)))?;
        }
        Some(at)
    }

    /// Does this disk tell `A.txt` from `a.txt`? Those of Linux do. Those of Windows and macOS don't, nor do disks that are
    /// made for all of them, nor the shared storage of phones.
    pub fn minds_capitals(&self) -> bool {
        const ONE: &[&str] = &["vfat", "msdos", "exfat", "ntfs", "ntfs3", "sdcardfs", "esdfs", "cifs", "smb3", "smbfs", "hfs", "hfsplus"];
        let s = self.about.system.to_ascii_lowercase();
        cfg!(any(target_os = "linux", target_os = "android", target_os = "ios")) && !ONE.contains(&s.as_str()) && !s.starts_with("fuse")
    }

    /// The entry that the system would open at this path. [`Disk::find_path`] is for what people type: it finds `a.txt` for
    /// `A.txt` on every disk.
    pub fn at_path(&self, path: &str) -> Option<u32> {
        let whole = path.trim_end_matches('/');
        match self.find_exact(whole.as_bytes()) {
            Some((e, at)) if at == whole.len() => Some(e),
            _ if self.minds_capitals() => None,
            _ => self.find_path(path),
        }
    }

    /// Follows a path letter by letter as far as it is known. Returns the entry where that ends, and up to which byte of
    /// the path it goes. None: the path doesn't even begin like the root.
    pub(crate) fn find_exact(&self, path: &[u8]) -> Option<(u32, usize)> {
        let root = self.about.root.trim_end_matches(['/', '\\']).as_bytes();
        let mut at = root.len();
        if path.len() < at || !path[..at].eq_ignore_ascii_case(root) || path.get(at).is_some_and(|c| *c != b'/') {
            return None;
        }
        let mut e = self.root();
        while at < path.len() {
            let end = path[at + 1..].iter().position(|c| *c == b'/').map_or(path.len(), |i| at + 1 + i);
            if end > at + 1 {
                match self.folder(e).and_then(|d| self.kid(d, &path[at + 1..end])) {
                    Some(k) => e = k,
                    None => return Some((e, at)),
                }
            }
            at = end;
        }
        Some((e, at))
    }

    /// Bytes of memory that it takes.
    pub fn memory(&self) -> usize {
        fn v<T>(x: &Vec<T>) -> usize {
            x.capacity() * std::mem::size_of::<T>()
        }
        let part = |p: &Part| {
            p.names.bytes()
                + v(&p.first)
                + p.starts.words().len() * 8
                + p.starts.words().len() / 2
                + v(&p.parent)
                + v(&p.size)
                + v(&p.time)
                + v(&p.made)
                + v(&p.attr)
                + p.big.capacity() * 13
                + p.gone.words().len() * 8
        };
        let ids = match &self.ids {
            Ids::ByEntry(x) => v(x),
            Ids::ByRecord { first, more } => v(first) + more.len() * 48,
        };
        part(&self.base)
            + part(&self.new)
            + v(&self.dirs)
            + self.base_dirs.words().len() * 9
            + v(&self.kids_at)
            + v(&self.kids)
            + v(&self.below)
            + ids
            + self.new.len() * 80
    }
}

/// `C:/Work/a.txt` as `C:`, `Work`, `a.txt`; `/home` as an empty name and `home`.
pub fn path_parts(path: &str) -> Vec<&str> {
    let p = path.trim_end_matches(['/', '\\']);
    p.split(['/', '\\']).collect()
}
