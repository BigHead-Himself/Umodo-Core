//! Changing the index while the disk changes. All of it takes millionths of a second and can be told in any order:
//! what is said twice changes nothing.

use crate::disk::{Disk, Ids, Meta, NONE, attr};

/// What a call changed, for searches that stay open: which entries came, went or are different.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub came: Vec<u32>,
    pub went: Vec<u32>,
    pub other: Vec<u32>,
    /// Files that somebody may have written, although size and time are what they were: twice within one second, or it was
    /// still open when it was looked at. Whoever reads what is in them wants to know.
    pub written: Vec<u32>,
    /// Entries that went, and those that came for them: the system itself has said that these were moved. Their numbers can't
    /// always tell: some disks have none, and others give that of a deleted file to the next one at once.
    pub moved: Vec<(u32, u32)>,
}

impl Changed {
    pub fn is_empty(&self) -> bool {
        self.came.is_empty() && self.went.is_empty() && self.other.is_empty() && self.written.is_empty()
    }
}

impl Disk {
    /// How much has changed since the index was sorted, in entries.
    pub fn untidy(&self) -> usize {
        self.new.len() + self.base.gone.count()
    }

    /// The entry with this name in a folder.
    pub fn in_folder(&self, folder: u32, name: &[u8]) -> Option<u32> {
        self.kid(self.folder(folder)?, name)
    }

    /// There is a file or a folder with this name in `folder`: adds it, or notes what is different about it.
    pub fn put(&mut self, folder: u32, name: &[u8], m: Meta, out: &mut Changed) -> Option<u32> {
        let d = self.folder(folder)?;
        if let Some(e) = self.kid(d, name) {
            // On NTFS it is another file if it has another record: the old one was replaced, and will be reported gone.
            let mut other = false;
            let same = match &mut self.ids {
                Ids::ByEntry(v) => {
                    // Where all files have numbers, a folder with another number is another folder.
                    let was = v[e as usize];
                    other = was != m.id && was != 0 && m.id != 0;
                    let same = !cfg!(unix) || m.attr & attr::FOLDER == 0 || !other;
                    if same {
                        v[e as usize] = m.id;
                    }
                    same
                }
                Ids::ByRecord { first, more } => m.id == 0 || first.get(m.id as usize) == Some(&e) || more.get(&m.id).is_some_and(|l| l.contains(&e)),
            };
            if same && self.is_folder(e) == (m.attr & attr::FOLDER != 0) {
                // Another file can have the size and the time of the old one.
                if other {
                    self.touch(e, m, out)
                } else {
                    self.change(e, m, out)
                }
                return Some(e);
            }
            // Or a file where a folder was, or the other way around.
            self.remove(e, out);
        }
        let e = self.add(d, name, m);
        let mut size = m.size as i64;
        if m.attr & attr::FOLDER != 0 {
            let n = self.dirs.len() as u32;
            self.dirs.push(e);
            self.below.push(Default::default());
            self.new_dirs.insert(e, n);
            size = 0;
        }
        self.weigh(d, size, 1);
        out.came.push(e);
        Some(e)
    }

    /// Adds the entry alone, without its weight.
    fn add(&mut self, d: u32, name: &[u8], mut m: Meta) -> u32 {
        let e = self.len() as u32;
        self.changes += 1;
        if m.attr & attr::FOLDER != 0 {
            m.size = 0;
        }
        self.new.push(name, d, &m);
        self.new_kids.entry(d).or_default().push(e);
        self.new_names.insert((d, name.into()), e);
        // The table of an NTFS disk isn't told of what is gone; whoever reads it leaves that out.
        let free = matches!(&self.ids, Ids::ByRecord { first, .. } if first.get(m.id as usize).is_none_or(|x| *x == NONE || !self.is_there(*x)));
        match &mut self.ids {
            Ids::ByEntry(v) => v.push(m.id),
            Ids::ByRecord { first, more } if m.id != 0 => {
                let r = m.id as usize;
                if first.len() <= r {
                    first.resize(r + 1 + r / 64, NONE);
                }
                if free { first[r] = e } else { more.entry(m.id).or_default().push(e) }
            }
            _ => {}
        }
        e
    }

    /// Counts what was added to or taken from a folder, in it and in all above it.
    fn weigh(&mut self, d: u32, size: i64, kids: i32) {
        let b = &mut self.below[d as usize];
        b.kids = b.kids.saturating_add_signed(kids);
        if size == 0 {
            return;
        }
        let mut at = d;
        for _ in 0..4000 {
            let b = &mut self.below[at as usize];
            b.size = b.size.saturating_add_signed(size);
            let e = self.dirs[at as usize];
            if e == NONE {
                break;
            }
            let (p, i) = self.part(e);
            at = p.parent[i as usize];
            if at == NONE {
                break;
            }
        }
    }

    /// Its size, its times or what it is may have changed.
    pub fn change(&mut self, e: u32, m: Meta, out: &mut Changed) {
        let folder = self.is_folder(e);
        let (p, i) = self.part_mut(e);
        let k = i as usize;
        let was = (p.size(i), p.time[k], p.made[k], p.attr[k]);
        let size = if folder { 0 } else { m.size };
        if was == (size, m.time, m.made, m.attr) {
            return;
        }
        p.set_size(i, size);
        (p.time[k], p.made[k], p.attr[k]) = (m.time, m.made, m.attr);
        let d = p.parent[k];
        if size != was.0 && d != NONE {
            self.weigh(d, size as i64 - was.0 as i64, 0);
        }
        out.other.push(e);
    }

    /// The same after the system has said that something happened to it.
    pub fn touch(&mut self, e: u32, m: Meta, out: &mut Changed) {
        let n = out.other.len();
        self.change(e, m, out);
        if out.other.len() == n && !self.is_folder(e) {
            out.written.push(e);
        }
    }

    /// It is gone, with everything below it.
    pub fn remove(&mut self, e: u32, out: &mut Changed) {
        if !self.is_there(e) || e == self.root() {
            return;
        }
        let size = self.size(e) as i64;
        let (p, i) = self.part(e);
        let d = p.parent[i as usize];
        let mut all = vec![e];
        while let Some(e) = all.pop() {
            if let Some(n) = self.folder(e) {
                all.extend(self.kids_of(n));
                self.dirs[n as usize] = NONE;
                self.below[n as usize] = Default::default();
                self.new_dirs.remove(&e);
            }
            self.drop_entry(e);
            out.went.push(e);
        }
        self.weigh(d, -size, -1);
    }

    /// Takes the entry out of all lists, but doesn't count.
    fn drop_entry(&mut self, e: u32) {
        self.changes += 1;
        let name = if e as usize >= self.base.len() { Some(self.name_bytes(e).into_owned()) } else { None };
        let (p, i) = self.part_mut(e);
        p.gone.set(i);
        let d = p.parent[i as usize];
        if let Some(name) = name {
            let key = (d, name.into_boxed_slice());
            if self.new_names.get(&key) == Some(&e) {
                self.new_names.remove(&key);
            }
            if let Some(k) = self.new_kids.get_mut(&d) {
                // Mostly it is one of the last that came.
                if let Some(at) = k.iter().rposition(|x| *x == e) {
                    k.swap_remove(at);
                }
            }
        }
    }

    /// It has another name, or is in another folder. What is below it stays.
    pub fn rename(&mut self, e: u32, folder: u32, name: &[u8], out: &mut Changed) -> Option<u32> {
        self.rename_as(e, folder, name, None, out)
    }

    /// `id`: its number on the disk, if it is known already.
    pub(crate) fn rename_as(&mut self, e: u32, folder: u32, name: &[u8], id: Option<u32>, out: &mut Changed) -> Option<u32> {
        let to = self.folder(folder)?;
        if !self.is_there(e) || e == self.root() {
            return None;
        }
        let (p, i) = self.part(e);
        let from = p.parent[i as usize];
        if from == to && *self.name_bytes(e) == *name {
            return Some(e);
        }
        // Never into itself: a disk can't do that, but reports that come late can look like it.
        let mut up = Some(folder);
        while let Some(x) = up {
            if x == e {
                return None;
            }
            up = self.parent(x);
        }
        if let Some(there) = self.kid(to, name) {
            self.remove(there, out);
            // It was below the one whose place it takes. No disk does that; a report that came late can say it.
            if !self.is_there(e) {
                return None;
            }
        }
        let size = self.size(e);
        let mut m = self.meta_but_id(e);
        m.id = id.unwrap_or_else(|| self.id(e));
        let n = self.folder(e);
        self.weigh(from, -(size as i64), -1);
        self.drop_entry(e);
        m.size = size;
        let new = self.add(to, name, m);
        if let Some(n) = n {
            self.new_dirs.remove(&e);
            self.new_dirs.insert(new, n);
            self.dirs[n as usize] = new;
        }
        self.weigh(to, size as i64, 1);
        out.went.push(e);
        out.came.push(new);
        Some(new)
    }
}
