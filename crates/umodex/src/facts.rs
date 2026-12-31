//! What stands in files of other programs, as infos of these files. [`crate::inside`] reads it.
//!
//! A file that isn't an item becomes one by it that nobody writes down, as it does by a companion. Facts hold less than
//! anything that was said: a title that somebody has given a song counts more than the one in its tags. Only those of a note
//! count as if they had been said when it was last written, because people write them by hand. They belong to the file: an
//! item has them as long as its file is there.

use crate::bind::{State, plain};
use crate::companion::made_id;
use crate::items::{Id, Info, Items, Stamp, Val};
use rustc_hash::FxHashSet;
use seekore::disk::Disk;
use serde_json::{Map, Value as Json, json};
use umodo_formats::fold::fold;
use umodo_formats::query::words::key_stem;
use umodo_formats::time::now;
use umodo_formats::types::info::Act;

/// Before anything that anybody can have said.
pub(crate) const WEAK: Stamp = Stamp { time: 1, device: 0 };

/// What stands in one file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// It counts as if it had been said then.
    pub at: Stamp,
    /// What the file was like when it was read.
    pub time: u32,
    pub size: u64,
    /// The time in billionths of a second, if that was in the same second or soon after.
    pub exactly: Option<i64>,
    pub kind: Option<Box<str>>,
    /// By the number of the key, sorted. Those with several values are there several times.
    pub infos: Box<[(u32, Val)]>,
    /// The key of the tags: they come to those that somebody has given it.
    tag: u32,
}

impl Facts {
    /// `said`: it counts from when the file was last written.
    pub fn new(items: &mut Items, a: &Act, said: bool, (time, size, exactly): (u32, u64, Option<i64>)) -> Facts {
        let mut l: Vec<(u32, Val)> = vec![];
        for (key, v) in a.set.0.iter().chain(&a.add.0) {
            let k = items.key(key);
            match v {
                Json::Array(v) => l.extend(v.iter().map(|v| (k, Val::new(v)))),
                v => l.push((k, Val::new(v))),
            }
        }
        l.sort_by_key(|x| x.0);
        let at = if said { Stamp { time: (time as i64 * 1_000_000).max(1), device: 0 } } else { WEAK };
        Facts { at, time, size, exactly, kind: a.r#is.as_deref().map(Into::into), infos: l.into(), tag: items.key("tag") }
    }

    pub fn is_empty(&self) -> bool {
        self.infos.is_empty() && self.kind.is_none()
    }

    fn of(&self, key: u32) -> &[(u32, Val)] {
        let from = self.infos.partition_point(|x| x.0 < key);
        let to = from + self.infos[from..].partition_point(|x| x.0 == key);
        &self.infos[from..to]
    }

    /// As it is written down: `{"is": "song", "set": {"title": "Sinnerman"}}`.
    pub fn json(&self, items: &Items) -> Json {
        let (mut set, mut add) = (Map::new(), Map::new());
        for l in self.infos.chunk_by(|a, b| a.0 == b.0) {
            let to = if l[0].0 == self.tag { &mut add } else { &mut set };
            let v = if let [one] = l { one.1.json() } else { l.iter().map(|x| x.1.json()).collect() };
            to.insert(items.written[l[0].0 as usize].clone(), v);
        }
        let mut m = Map::new();
        if let Some(k) = &self.kind {
            m.insert("is".into(), json!(k));
        }
        for (name, l) in [("set", set), ("add", add)] {
            if !l.is_empty() {
                m.insert(name.into(), l.into());
            }
        }
        m.into()
    }
}

impl Items {
    pub fn facts(&self, n: u32) -> Option<&Facts> {
        self.facts.get(n as usize)?.as_deref()
    }

    /// Returns what it was before.
    fn put_facts(&mut self, n: u32, f: Option<Box<Facts>>) -> Option<Box<Facts>> {
        if self.facts.len() <= n as usize {
            f.as_ref()?;
            self.facts.resize_with(self.list.len(), || None);
        }
        let old = std::mem::replace(&mut self.facts[n as usize], f);
        if let Some(f) = &self.facts[n as usize] {
            for l in f.infos.chunk_by(|a, b| a.0 == b.0) {
                if old.as_ref().is_none_or(|o| o.of(l[0].0).is_empty()) {
                    self.having[l[0].0 as usize].push(n);
                }
            }
            if let Some(k) = f.kind.clone() {
                self.be(n, &k);
            }
        }
        old
    }

    /// What it mainly is.
    pub fn kind_of(&self, n: u32) -> &str {
        let k = &self.list[n as usize].kind.1;
        if k.is_empty() { self.facts(n).and_then(|f| f.kind.as_deref()).unwrap_or("") } else { k }
    }

    /// The values of a key that hold: those from its file, and those that were said.
    pub fn values(&self, n: u32, key: u32) -> impl Iterator<Item = &Val> {
        let info: Option<&Info> = self.list[n as usize].info(key);
        let (at, more, l) = self.facts(n).map_or((WEAK, true, &[][..]), |f| (f.at, f.tag == key, f.of(key)));
        // Taken away since, replaced by something else, or said again.
        let since = move |v: &Val| info.is_some_and(|i| i.set > at || i.said.iter().any(|s| s.on.max(s.off) >= at && s.value.core() == v.core()));
        let own = l.iter().map(|x| &x.1).filter(move |v| !since(v));
        let instead = move |s: &crate::items::Said| s.on < at && (!more && !l.is_empty() || l.iter().any(|x| x.1.core() == s.value.core()));
        own.chain(info.into_iter().flat_map(Info::values).filter(move |s| !instead(s)).map(|s| &s.value))
    }

    /// The keys that it has values for, or had once.
    pub fn keys_of(&self, n: u32) -> Vec<u32> {
        let mut l: Vec<u32> = self.list[n as usize].infos.iter().map(|i| i.0).collect();
        if let Some(f) = self.facts(n) {
            l.extend(f.infos.iter().map(|x| x.0));
            l.sort_unstable();
            l.dedup();
        }
        l
    }
}

/// The ID of the item that a file is as long as nobody has said anything about it.
pub(crate) fn file_id(d: &Disk, path: &str) -> Id {
    made_id(&format!("file:{}", if d.minds_capitals() { path.to_string() } else { fold(path) }))
}

impl State {
    /// Is this a file that has to be looked into?
    pub(crate) fn looks_into(&self, d: &Disk, e: u32) -> bool {
        !self.looks.is_empty() && !d.is_folder(e) && crate::inside::can(&d.name(e)) && self.looks.iter().any(|p| d.fits(p, e))
    }

    /// This stands in the file: the item that it is has it from now on.
    pub(crate) fn give_facts(&mut self, d: &Disk, e: u32, number: u32, f: Box<Facts>) -> u32 {
        let known = self.at(d, e).min_by_key(|n| (self.is_made(*n), *n));
        let n = known.unwrap_or_else(|| {
            let p = plain(d, e);
            let n = self.items.item(file_id(d, &p));
            let of = self.items.list[n as usize].of.get_or_insert_default();
            **of = Default::default();
            of.put_here(self.device, WEAK, &p, false);
            self.place_at(d, e, number, n);
            n
        });
        let i = &mut self.items.list[n as usize];
        i.last = i.last.max(WEAK);
        self.items.put_facts(n, Some(f));
        self.version += 1;
        n
    }

    /// It has nothing from its file any more. An item that is only one by that isn't one any longer.
    pub(crate) fn drop_facts(&mut self, n: u32) -> Option<Box<Facts>> {
        let f = self.items.put_facts(n, None)?;
        self.version += 1;
        if self.is_made(n) && !self.companions.layers.contains_key(&n) {
            self.items.list[n as usize].last = Stamp::default();
            self.take(n);
        }
        Some(f)
    }

    /// The file of this item is at `to` now, and still the same: what stands in it goes along.
    pub(crate) fn take_along(&mut self, d: &Disk, n: u32, to: u32, known: &mut FxHashSet<u32>) {
        if self.items.facts(n).is_none() {
            return;
        }
        if !self.looks_into(d, to) {
            self.drop_facts(n);
            return;
        }
        let n = if self.is_made(n) {
            let f = self.drop_facts(n).unwrap();
            self.give_facts(d, to, d.id(to), f)
        } else {
            n
        };
        self.along.push(n);
        // It may have been written before or after it was moved, and within the same second that doesn't show.
        let m = d.meta_but_id(to);
        let f = self.items.facts(n).unwrap();
        if (f.time, f.size) == (m.time, m.size) && (m.time as i64) < now() / 1_000_000 - 2 {
            known.insert(to);
        }
    }

    /// The item of a file that nobody has said anything about becomes one that lasts: it is still the same file.
    pub(crate) fn hand_over(&mut self, from: u32, to: u32) {
        if let Some(f) = self.drop_facts(from)
            && self.items.facts(to).is_none()
        {
            self.items.put_facts(to, Some(f));
        }
    }
}

/// The key of an info, as it is compared, of which a list would only be in the way: it is shown if somebody asks for it.
pub(crate) fn is_long(key: &str) -> bool {
    matches!(key_stem(key).as_str(), "titles" | "links-to")
}
