//! Following a link to a file, wherever that was moved to.
//!
//! The ways to find it are tried from the cheapest to the dearest: the path beside the link, the path on this device, the
//! number that the disk gave the file, a file with the same name and size, one with the same content under any name, and
//! at last its item in Umodex and its address on the web.

use crate::Umodex;
use crate::anchor;
use crate::items::{id_text, read_id};
use seekore::disk::attr;
use seekore::sys::{Number, number_of, short};
use std::path::Path;
use umodo_formats::address::{Address, path_text};
use umodo_formats::fold::fold;
use umodo_formats::time::read_utc;
use umodo_formats::types::common::Target;

/// How sure it is that this is the file that was meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sure {
    /// It has the name and the size, but nothing else can be compared.
    Maybe,
    /// It is where the file should be, but its content is another one: it was changed since, or replaced.
    Place,
    Same,
}

/// Which way led to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// The path from the folder of the link.
    Beside,
    /// The path that was noted for this device.
    Device,
    /// The number that the disk gave it.
    Number,
    /// Its name and size.
    Name,
    /// Its content, under another name.
    Content,
    /// What Umodex knows about the item.
    Item,
}

/// Where a link leads.
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    File {
        path: String,
        folder: bool,
        sure: Sure,
        way: Way,
    },
    /// Not on this device, but there is an address.
    Web(String),
    /// An item that isn't a file.
    Item(u128),
}

fn same(path: &str, t: &Target, size: u64) -> Option<bool> {
    if t.size.is_some_and(|s| s != size) {
        return Some(false);
    }
    if let Some(q) = &t.quick {
        return anchor::quick(path).ok().map(|x| x == *q);
    }
    t.hash.as_ref().filter(|h| h.starts_with("blake3:")).and_then(|h| anchor::whole(path).ok().map(|x| x == *h))
}

impl Umodex {
    /// Finds what a link leads to. `folder`: where the link itself is.
    pub fn follow(&self, t: &Target, folder: &str) -> Option<To> {
        let is_folder = t.folder.is_some();
        let here = |path: &str, way: Way| -> Option<To> {
            let m = std::fs::metadata(path).ok()?;
            if m.is_dir() != is_folder && (is_folder || t.file.is_some()) {
                return None;
            }
            let sure = if m.is_dir() {
                Sure::Same
            } else {
                match same(path, t, m.len()) {
                    Some(true) => Sure::Same,
                    _ => Sure::Place,
                }
            };
            Some(To::File { path: path.trim_end_matches('/').into(), folder: m.is_dir(), sure, way })
        };
        // Whatever is in its place is what the link means: files are changed and written anew all the time.
        if let Some(a) = t.file.as_deref().or(t.folder.as_deref())
            && let Some(p) = self.place(a, Path::new(folder))
            && let Some(f) = here(&path_text(&p), Way::Beside)
        {
            return Some(f);
        }
        let device = {
            let s = self.state();
            s.items.devices.name(s.device).to_string()
        };
        if let Some(f) = t.paths.get(&device).and_then(|p| p.as_str()).and_then(|p| here(p, Way::Device)) {
            return Some(f);
        }
        let numbers: Vec<Number> = t.ids.iter().filter_map(|i| i.parse().ok()).collect();
        for n in &numbers {
            if let Some(p) = self.by_number(n, is_folder) {
                // A disk gives the number of a deleted file to another one at some time, and not every disk can tell them apart.
                let ok = match here(&p, Way::Number) {
                    Some(To::File { sure: Sure::Same, .. }) => true,
                    Some(_) => is_folder || number_of(&p).is_some_and(|i| i.is(n) == Some(true)),
                    None => false,
                };
                if ok {
                    return here(&p, Way::Number);
                }
            }
        }
        if let Some(f) = self.by_name(t, is_folder) {
            return Some(f);
        }
        if let Some(f) = self.by_content(t).filter(|_| !is_folder) {
            return Some(f);
        }
        if let Some(id) = t.item.as_deref().and_then(read_id) {
            let s = self.state();
            if let Some(n) = s.items.by_id.get(&id).map(|n| s.items.real(*n)).filter(|n| s.items.list[*n as usize].is_there()) {
                let i = &s.items.list[n as usize];
                match i.of.as_ref().and_then(|o| o.path(s.device)).map(str::to_string) {
                    Some(p) => {
                        drop(s);
                        if let Some(To::File { path, folder, .. }) = here(&p, Way::Item) {
                            return Some(To::File { path, folder, sure: Sure::Same, way: Way::Item });
                        }
                    }
                    None => return Some(To::Item(i.id)),
                }
            }
        }
        t.web.first().map(|w| To::Web(w.clone()))
    }

    fn by_number(&self, n: &Number, folder: bool) -> Option<String> {
        self.files().with(|disks| {
            let d = disks.iter().find(|d| d.about.number.eq_ignore_ascii_case(&n.disk))?;
            if let Some(p) = seekore::sys::path_of(&d.about.root, n.file) {
                return Some(p);
            }
            // Perhaps another file has it by now, and the disk can tell them apart.
            let is = |p: &String| number_of(p).is_none_or(|i| i.is(n) != Some(false));
            d.by_id(short(n)?).into_iter().filter(|e| d.is_folder(*e) == folder).map(|e| d.path(e)).find(is)
        })
    }

    fn by_name(&self, t: &Target, folder: bool) -> Option<To> {
        let last = |p: &str| fold(p.trim_end_matches('/').rsplit('/').next().unwrap_or(""));
        let mut names: Vec<String> = t.file.iter().chain(&t.folder).map(|p| last(p)).chain(t.names.iter().map(|n| fold(n))).collect();
        names.extend(t.paths.values().filter_map(|p| p.as_str()).map(last));
        names.retain(|n| !n.is_empty());
        // Of folders nothing but their names can be compared, and many are called the same.
        if names.is_empty() || !folder && t.size.is_none() {
            return None;
        }
        let time = t.changed.as_deref().and_then(read_utc).map(|t| t.div_euclid(1_000_000) as u32);
        let mut l: Vec<(bool, String, u64)> = vec![];
        self.files().with(|disks| {
            for d in disks {
                d.with_names(&|n| names.iter().any(|x| x == n), &mut |_, e| {
                    let m = d.meta_but_id(e);
                    if (m.attr & attr::FOLDER != 0) == folder && (folder || Some(m.size) == t.size) {
                        l.push((Some(m.time) == time, d.path(e), m.size));
                    }
                });
            }
        });
        l.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.len().cmp(&b.1.len())).then_with(|| a.1.cmp(&b.1)));
        let file = |path: &str, sure| Some(To::File { path: path.trim_end_matches('/').into(), folder, sure, way: Way::Name });
        for (_, p, size) in l.iter().filter(|_| !folder).take(200) {
            if same(p, t, *size) == Some(true) {
                return file(p, Sure::Same);
            }
        }
        let comparable = t.quick.is_some() || t.hash.is_some();
        match l.as_slice() {
            [one] if folder || !comparable => file(&one.1, Sure::Maybe),
            _ => None,
        }
    }

    /// Any file with the same size, and then the same content.
    fn by_content(&self, t: &Target) -> Option<To> {
        let size = t.size.filter(|s| *s > 0)?;
        if t.quick.is_none() && t.hash.is_none() {
            return None;
        }
        let plan = seekore::plan::Plan::read(&format!("@file size:={size}"), &umodo_formats::time::Now::here());
        let l: Vec<String> =
            self.files().with(|disks| disks.iter().flat_map(|d| d.find(&plan).iter().map(|e| d.path(e)).collect::<Vec<_>>()).take(2000).collect());
        l.into_iter().find(|p| same(p, t, size) == Some(true)).map(|path| To::File { path, folder: false, sure: Sure::Same, way: Way::Content })
    }

    /// A link to this file, with everything by which it is found again. `folder`: where the link will be.
    pub fn link_to(&self, path: &str, folder: &str) -> Result<Target, String> {
        let path = path.replace('\\', "/");
        let mut t = anchor::target(&path, true).ok_or_else(|| format!("there is nothing at {path}"))?;
        let near = Address::from_to(Path::new(folder), Path::new(&path)).to_string();
        if t.folder.is_some() {
            t.folder = Some(near);
        } else {
            t.file = Some(near);
        }
        let s = self.state();
        t.paths.insert(s.items.devices.name(s.device).into(), path.clone().into());
        drop(s);
        t.item = self.id_of(&path).filter(crate::lasts).map(id_text);
        t.seen = Some(umodo_formats::time::utc_text(umodo_formats::time::now()));
        Ok(t)
    }
}
