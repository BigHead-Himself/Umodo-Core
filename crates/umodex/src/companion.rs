//! Infos that stand in files: in a `.jinfo` beside what it describes, and at the beginning of Umodo's own files.
//!
//! They count as if they had been said when the file was last written. So of a rating in a jinfo and one that somebody
//! gave in Umodo, the later one holds, while tags from both add up. What a file no longer says is no longer there.

use crate::bind::{State, disk_of, each_in, new_folders, plain};
use crate::brought::is_giver;
use crate::facts::{WEAK, file_id};
use crate::items::{Id, Item, Stamp, Told, id_text, read_id, tight};
use crate::places::{Here, Seen};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use seekore::disk::Disk;
use seekore::live::Changed;
use seekore::plan::Plan;
use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;
use std::path::Path;
use umodo_formats::address::{Address, path_text};
use umodo_formats::doc::File;
use umodo_formats::fold::fold;
use umodo_formats::pattern::{Paths, fill, holes};
use umodo_formats::query::words::{key_stem, kind_stem};
use umodo_formats::registry::{Role, TYPES};
use umodo_formats::time::{Now, utc_text};
use umodo_formats::types::common::{Head, Infos, Link, Things};
use umodo_formats::types::info::{Act, Each, Item as Listed, Jinfo};
use umodo_formats::value::{Kind, Value};

/// What a companion speaks of.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Whom {
    /// The file or folder at this path.
    Path(String),
    /// Something that isn't a file.
    Item(Id),
}

/// A file with infos in it, and where it is.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub path: String,
    /// When it was last written, in seconds.
    pub time: u32,
    pub said: Vec<(Whom, Act)>,
    /// It speaks of all files that fit, below this folder.
    pub each: Vec<Each>,
    pub folder: String,
    /// What its infos are and how items of this kind are shown.
    pub shape: Option<Box<Jinfo>>,
    pub wrong: Option<String>,
}

/// What companions have said about an item, above what the logs say.
#[derive(Debug, Default)]
pub struct Layer {
    pub(crate) bare: Item,
    pub(crate) said: Vec<(String, Act, Stamp)>,
}

impl Companions {
    /// What a jinfo has declared a key to hold, for this kind of items or for all.
    pub fn type_of(&self, key: &str, kind: &str) -> Option<Kind> {
        let l = self.types.get(key)?;
        let k = kind_stem(kind);
        l.iter().find(|t| t.0 == k).or_else(|| l.iter().find(|t| t.0.is_empty())).map(|t| t.1)
    }

    /// Nothing that this giver has speaks of the path any more.
    pub(crate) fn waits_no_more(&mut self, path: &str, giver: &str) {
        let p = fold(path.trim_end_matches('/'));
        if let Some(l) = self.waits.get_mut(&p) {
            l.retain(|c| c != giver);
            if l.is_empty() {
                self.waits.remove(&p);
            }
        }
    }

    /// Puts together what all of them have declared, and what apps say of their types.
    pub(crate) fn declare(&mut self) {
        self.same.clear();
        self.types.clear();
        let mut l: Vec<(&String, &Jinfo)> = self.shapes.iter().collect();
        l.sort_by_key(|s| s.0);
        for (_, j) in l {
            for (_, k) in j.keys.each() {
                let stem = key_stem(&k.key);
                let all: Vec<String> = std::iter::once(stem.clone()).chain(k.also.iter().map(|a| key_stem(a))).collect();
                for a in &all {
                    let to = self.same.entry(a.clone()).or_default();
                    to.extend(all.iter().filter(|b| *b != a).cloned());
                    to.sort();
                    to.dedup();
                }
                if let Some(t) = k.value.r#type {
                    let of =
                        if k.of.is_empty() { j.item.iter().map(|i| kind_stem(i)).collect() } else { k.of.iter().map(|i| kind_stem(i)).collect::<Vec<_>>() };
                    let of = if of.is_empty() { vec![String::new()] } else { of };
                    all.iter().for_each(|a| self.types.entry(a.clone()).or_default().extend(of.iter().map(|o| (o.clone(), t))));
                }
            }
        }
        self.same.retain(|_, l| !l.is_empty());
        for (key, kind, t) in &self.apps {
            self.types.entry(key.clone()).or_default().push((kind.clone(), *t));
        }
    }
}

#[derive(Debug, Default)]
pub struct Companions {
    /// Other keys that mean the same.
    pub same: FxHashMap<String, Vec<String>>,
    /// What the values of keys are: for a kind of items, or for all.
    pub types: FxHashMap<String, Vec<(String, Kind)>>,
    /// The same of things that apps bring: the key, the kind of things, and what its values are.
    pub(crate) apps: Vec<(String, String, Kind)>,
    pub layers: FxHashMap<u32, Layer>,
    /// By the path of the companion: when it was read, and the items that it speaks of. In order, for finding all that were
    /// in a folder.
    given: BTreeMap<String, (u32, Vec<u32>)>,
    /// Paths that companions speak of: when something comes or goes there, they are read again.
    waits: FxHashMap<String, Vec<String>>,
    /// Folders below which every file can matter.
    under: Vec<(String, String)>,
    pub shapes: FxHashMap<String, Jinfo>,
    pub wrong: FxHashMap<String, String>,
    /// To be read again.
    pub dirty: FxHashSet<String>,
}

/// The types of files whose first lines can have a title, tags and infos.
fn with_heads() -> Vec<&'static str> {
    TYPES.iter().filter(|t| matches!(t.role, Role::Item | Role::Both | Role::Companion)).filter_map(|t| t.ext).collect()
}

/// All companions on these disks, with the time when each was written.
pub fn all(disks: &[&Disk]) -> Vec<(String, u32)> {
    let mut ext = with_heads();
    ext.sort_unstable();
    ext.dedup();
    let plan = Plan::read(&format!("@file ext:{}", ext.join(";")), &Now::here());
    let one = |d: &Disk| d.find(&plan).iter().map(|e| (d.path(e), d.meta_but_id(e).time)).filter(|c| is_companion(&c.0)).collect::<Vec<_>>();
    disks.iter().flat_map(|d| one(d)).collect()
}

/// Copies of old files that Umodo keeps in `_saves` say nothing.
fn is_companion(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, e)| with_heads().iter().any(|x| x.eq_ignore_ascii_case(e))) && !path.contains("/_saves/")
}

/// The same ID each time for the same thing in the same place. Nobody writes it down.
pub(crate) fn made_id(text: &str) -> Id {
    let h = blake3::hash(text.as_bytes());
    u128::from_le_bytes(h.as_bytes()[..16].try_into().unwrap()) & !(0xf << 76) | 8 << 76
}

fn act(kind: &Option<String>, title: &Option<String>, infos: &Infos, tags: &[String]) -> Act {
    let mut a = Act { by: Some("file".into()), r#is: kind.clone(), set: infos.clone(), ..Default::default() };
    if let Some(t) = title {
        a.set.put("title", t.clone());
    }
    if !tags.is_empty() {
        a.add.put("tag", tags);
    }
    a
}

fn says(a: &Act) -> bool {
    a.r#is.is_some() || !a.set.0.is_empty() || !a.add.0.is_empty() || !a.ties.is_empty()
}

/// The place that a link in this folder leads to.
fn place(l: &Link, folder: &str, here: &Here) -> Option<Whom> {
    if let Link::More(t) = l
        && let Some(id) = t.item.as_deref().and_then(read_id)
    {
        return Some(Whom::Item(id));
    }
    let p = Address::read(l.address()?).path(Path::new(folder), &Seen(here, Path::new(folder)))?;
    Some(Whom::Path(path_text(&p).trim_end_matches('/').to_string()))
}

/// Reads one companion. This doesn't look at any other file.
pub fn read(path: &str, time: u32, here: &Here) -> Read {
    let mut out = Read { path: path.into(), time, folder: path.rsplit_once('/').map_or("", |x| x.0).into(), ..Default::default() };
    let text = match std::fs::read(path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) => {
            out.wrong = Some(e.to_string());
            return out;
        }
    };
    if !path.to_lowercase().ends_with(".jinfo") {
        // Files of lines have it in their first one.
        let head = serde_json::from_str::<Head>(&text).or_else(|_| serde_json::from_str::<Head>(text.lines().next().unwrap_or("")));
        if let Ok(h) = head {
            let a = act(&None, &h.title, &h.infos, &h.tags);
            if says(&a) {
                out.said.push((Whom::Path(path.into()), a));
            }
        }
        return out;
    }
    let j = match File::<Jinfo>::read(&text) {
        Ok(f) => f.data,
        Err(e) => {
            out.wrong = Some(e.to_string());
            return out;
        }
    };
    let name = path.rsplit('/').next().unwrap_or("");
    let beside = &name[..name.len() - ".jinfo".len()];
    let whom = match (&j.id, &j.of) {
        (Some(id), None) if read_id(id).is_some() => Whom::Item(read_id(id).unwrap()),
        (_, Some(l)) => place(l, &out.folder, here).unwrap_or_else(|| Whom::Item(made_id(path))),
        _ if beside == "_" => Whom::Path(out.folder.clone()),
        _ => Whom::Path(format!("{}/{beside}", out.folder)),
    };
    let a = act(&j.item, &j.head.title, &j.head.infos, &j.head.tags);
    if says(&a) {
        out.said.push((whom.clone(), a));
    }
    listed(&j.items, &whom, path, (&out.folder, here), &mut out.said);
    out.each = j.each.good().cloned().collect();
    if !j.keys.is_empty() || j.view.is_some() || !j.show.is_empty() {
        out.shape = Some(Box::new(j));
    }
    out
}

/// Items inside of others, which are their parents.
fn listed(l: &Things<Listed>, parent: &Whom, at: &str, from: (&str, &Here), out: &mut Vec<(Whom, Act)>) {
    for (n, i) in l.each() {
        let at = format!("{at}|{n}|{}|{}", i.item, i.title.as_deref().unwrap_or(""));
        let whom = match (i.id.as_deref().and_then(read_id), &i.of) {
            (Some(id), _) => Whom::Item(id),
            (None, Some(l)) => place(l, from.0, from.1).unwrap_or(Whom::Item(made_id(&at))),
            _ => Whom::Item(made_id(&at)),
        };
        let mut a = act(&Some(i.item.clone()), &i.title, &i.infos, &i.tags);
        a.ties.insert("parent".into(), tie(parent));
        out.push((whom.clone(), a));
        listed(&i.items, &whom, &at, from, out);
    }
}

/// A tie to a file is written with its path until the item is known.
fn tie(to: &Whom) -> Json {
    Json::Array(vec![Json::String(match to {
        Whom::Item(id) => id_text(*id),
        Whom::Path(p) => format!("path:{p}"),
    })])
}

/// Puts what stands in the holes into the infos. `"{track}"` alone becomes a number if it is one.
fn filled(v: &Json, with: &BTreeMap<String, String>) -> Json {
    match v {
        Json::String(s) if s.contains('{') => {
            let t = fill(s, with);
            let alone = s.starts_with('{') && s.ends_with('}') && holes(s).len() == 1;
            match Value::read(&Json::String(t.clone()), None) {
                Value::Number(n) if alone => umodo_formats::value::number(n),
                _ => match t.trim().parse::<f64>() {
                    Ok(n) if alone && t.len() < 16 => umodo_formats::value::number(n),
                    _ => Json::String(t),
                },
            }
        }
        Json::Array(l) => Json::Array(l.iter().map(|v| filled(v, with)).collect()),
        Json::Object(o) => Json::Object(o.iter().map(|(k, v)| (k.clone(), filled(v, with))).collect()),
        v => v.clone(),
    }
}

/// What the patterns of a companion say about each file that fits.
pub fn spread(r: &Read, disks: &[&Disk]) -> Vec<(Whom, Act)> {
    let Some(d) = disk_of(disks, &r.folder) else { return vec![] };
    let Some(top) = d.at_path(&r.folder) else { return vec![] };
    let rules: Vec<(&Each, Paths, Vec<Paths>)> =
        r.each.iter().filter_map(|e| Some((e, Paths::read(&e.files).ok()?, e.except.iter().filter_map(|x| Paths::read(x).ok()).collect()))).collect();
    let mut open = vec![(top, String::new())];
    let mut files: Vec<(String, bool)> = vec![];
    while let Some((f, path)) = open.pop() {
        for k in d.kids(f) {
            let p = if path.is_empty() { d.name(k).into_owned() } else { format!("{path}/{}", d.name(k)) };
            let folder = d.is_folder(k);
            if folder {
                open.push((k, p.clone()));
            }
            files.push((p, folder));
        }
    }
    files.sort();
    type Made = (Whom, Act, Vec<(String, String)>);
    let mut made: Vec<Made> = files
        .par_iter()
        .with_min_len(64)
        .flat_map_iter(|(p, folder)| {
            rules.iter().filter_map(move |(e, files, except)| {
                if files.folders != *folder || except.iter().any(|x| x.folders == *folder && x.fits(p).is_some()) {
                    return None;
                }
                let with = files.fits(p)?;
                let infos = Infos(e.infos.0.iter().map(|(k, v)| (k.clone(), filled(v, &with))).collect());
                let a = act(&e.item, &e.title.as_ref().map(|t| fill(t, &with)), &infos, &e.tags.iter().map(|t| fill(t, &with)).collect::<Vec<_>>());
                let parents =
                    e.parent.0.iter().filter_map(|(k, v)| Some((k.clone(), Value::read(&filled(v, &with), None).say())).filter(|x| !x.1.is_empty())).collect();
                Some((Whom::Path(format!("{}/{p}", r.folder.trim_end_matches('/'))), a, parents))
            })
        })
        .collect();
    // The parents: an item of this kind and name that a pattern has made, the one nearest above; otherwise a new one.
    let mut named: FxHashMap<(String, String), Vec<String>> = FxHashMap::default();
    for (w, a, _) in &made {
        if let (Whom::Path(p), Some(k), Some(Json::String(t))) = (w, &a.r#is, a.set.0.get("title")) {
            named.entry((fold(k), fold(t))).or_default().push(p.clone());
        }
    }
    let mut new: BTreeMap<Id, Act> = BTreeMap::new();
    for (w, a, parents) in &mut made {
        let Whom::Path(path) = w else { continue };
        let mut ties = vec![];
        for (kind, title) in std::mem::take(parents) {
            let own = named.get(&(fold(&kind), fold(&title))).into_iter().flatten().filter(|p| *p != path);
            let near = own.max_by_key(|p| (path.bytes().zip(p.bytes()).take_while(|(a, b)| a == b).count(), std::cmp::Reverse(p.len())));
            ties.push(match near {
                Some(p) => format!("path:{p}"),
                None => {
                    let id = made_id(&format!("{}|{}|{}", r.path, fold(&kind), fold(&title)));
                    new.entry(id).or_insert_with(|| act(&Some(kind), &Some(title), &Infos(Map::new()), &[]));
                    id_text(id)
                }
            });
        }
        if !ties.is_empty() {
            a.ties.insert("parent".into(), Json::Array(ties.into_iter().map(Json::String).collect()));
        }
    }
    made.into_iter().map(|m| (m.0, m.1)).chain(new.into_iter().map(|(id, a)| (Whom::Item(id), a))).collect()
}

impl State {
    /// Something came, went, or was changed: which companions does that concern?
    pub fn touched(&mut self, d: &Disk, changed: &Changed) {
        let c = &mut self.companions;
        // A folder brings all that is in it, and takes it along, without anybody saying so.
        for e in new_folders(d, changed) {
            each_in(d, e, &plain(d, e), &mut |_, p| {
                if is_companion(p) {
                    c.dirty.insert(p.into());
                }
                true
            });
        }
        for p in changed.went.iter().map(|e| d.path(*e)).filter(|p| p.ends_with('/')) {
            c.dirty.extend(c.given.range(p.clone()..).map(|g| g.0).take_while(|g| g.starts_with(&p)).cloned());
        }
        for p in changed.came.iter().chain(&changed.went).chain(&changed.other).chain(&changed.written).map(|e| d.path(*e)) {
            let f = fold(p.trim_end_matches('/'));
            if is_companion(&p) || c.given.contains_key(&p) {
                c.dirty.insert(p);
            }
            if let Some(l) = c.waits.get(&f) {
                c.dirty.extend(l.iter().cloned());
            }
            for (folder, companion) in &c.under {
                if f.strip_prefix(folder.as_str()).is_some_and(|r| r.starts_with('/')) {
                    c.dirty.insert(companion.clone());
                }
            }
        }
    }

    /// The companions that were touched since they were read, with the times when they were written.
    pub fn dirty(&mut self, disks: &[&Disk]) -> Vec<(String, u32)> {
        std::mem::take(&mut self.companions.dirty)
            .into_iter()
            .map(|p| {
                let t = disk_of(disks, &p).and_then(|d| Some(d.meta_but_id(d.at_path(&p)?).time)).unwrap_or(0);
                (p, t)
            })
            .collect()
    }

    /// Companions that are new, or were written since they were read.
    pub fn to_read(&self, all: Vec<(String, u32)>) -> Vec<(String, u32)> {
        let here: FxHashSet<&str> = all.iter().map(|a| a.0.as_str()).collect();
        let gone: Vec<(String, u32)> = self.companions.given.keys().filter(|k| !here.contains(k.as_str())).map(|k| (k.clone(), 0)).collect();
        let known = |a: &(String, u32)| self.companions.given.get(&a.0).is_some_and(|g| g.0 == a.1) && !self.companions.dirty.contains(&a.0);
        all.iter().filter(|a| !known(a)).cloned().chain(gone).collect()
    }

    /// Takes in what a companion says now, instead of what it has said before.
    pub fn give(&mut self, r: Read, spread: Vec<(Whom, Act)>, disks: &[&Disk]) -> Vec<u32> {
        let mut touched: Vec<u32> = vec![];
        if let Some((_, l)) = self.companions.given.remove(&r.path) {
            self.companions.waits.retain(|_, l| {
                l.retain(|c| *c != r.path);
                !l.is_empty()
            });
            for n in l {
                if let Some(x) = self.companions.layers.get_mut(&n) {
                    x.said.retain(|s| s.0 != r.path);
                }
                touched.push(n);
            }
        }
        self.companions.under.retain(|u| u.1 != r.path);
        let shaped = self.companions.shapes.remove(&r.path).is_some() | r.shape.is_some();
        self.companions.wrong.remove(&r.path);
        self.companions.dirty.remove(&r.path);
        let mut items = vec![];
        let here = disk_of(disks, &r.path).is_some_and(|d| d.at_path(&r.path).is_some());
        if here {
            let at = Stamp { time: r.time as i64 * 1_000_000, device: 0 };
            for (w, mut a) in r.said.into_iter().chain(spread) {
                let Some(n) = self.whom(&w, &r.path, disks) else { continue };
                // Ties to files, now that their items are known.
                for v in a.ties.values_mut().filter_map(Json::as_array_mut).flatten() {
                    if let Some(p) = v.as_str().and_then(|s| s.strip_prefix("path:")).map(str::to_string)
                        && let Some(o) = self.whom(&Whom::Path(p), &r.path, disks)
                    {
                        *v = Json::String(id_text(self.items.list[o as usize].id));
                    }
                }
                a.time = utc_text(at.time);
                let bare = &self.items.list[n as usize];
                tight(&mut self.companions.layers.entry(n).or_insert_with(|| Layer { bare: bare.clone(), said: vec![] }).said, (r.path.clone(), a, at));
                items.push(n);
            }
            if !r.each.is_empty() {
                self.companions.under.push((fold(&r.folder), r.path.clone()));
            }
            if let Some(s) = r.shape {
                self.companions.shapes.insert(r.path.clone(), *s);
            }
            if let Some(w) = r.wrong {
                self.companions.wrong.insert(r.path.clone(), w);
            }
            items.sort_unstable();
            items.dedup();
            touched.extend(&items);
            self.companions.given.insert(r.path, (r.time, items));
        }
        if shaped {
            self.companions.declare();
        }
        touched.sort_unstable();
        touched.dedup();
        touched.iter().for_each(|n| self.layer(*n));
        touched
    }

    /// The item that a companion speaks of. A file that isn't one becomes one that only exists as long as a companion
    /// speaks of it.
    pub(crate) fn whom(&mut self, w: &Whom, companion: &str, disks: &[&Disk]) -> Option<u32> {
        match w {
            Whom::Item(id) => Some(self.items.item(*id)),
            Whom::Path(p) => {
                let l = self.companions.waits.entry(fold(p)).or_default();
                if !l.iter().any(|c| c == companion) {
                    l.push(companion.into());
                }
                let d = disk_of(disks, p)?;
                let e = d.at_path(p)?;
                let known = self.at(d, e).find(|n| !self.is_made(*n));
                Some(known.unwrap_or_else(|| {
                    let n = self.items.item(file_id(d, p));
                    let of = self.items.list[n as usize].of.get_or_insert_default();
                    of.put_here(self.device, WEAK, p, d.is_folder(e));
                    n
                }))
            }
        }
    }

    /// Something was written down about a file that only companions had spoken of so far: what they say belongs to the new
    /// item from now on.
    pub(crate) fn adopt(&mut self, items: &[u32]) {
        for n in items {
            let p = self.placed(*n);
            if p.stamp == 0 || self.is_made(*n) || self.is_part(*n) {
                continue;
            }
            let made: Vec<u32> = self
                .on
                .iter()
                .find(|o| o.stamp == p.stamp)
                .and_then(|o| o.items.get(&p.entry))
                .into_iter()
                .flatten()
                .copied()
                .filter(|m| self.is_made(*m))
                .collect();
            for m in made {
                self.hand_over(m, *n);
                self.brought_to(m, *n);
                let Some(l) = self.companions.layers.get_mut(&m) else { continue };
                let said = std::mem::take(&mut l.said);
                for (c, ..) in &said {
                    if let Some(g) = self.companions.given.get_mut(c) {
                        g.1.iter_mut().filter(|x| **x == m).for_each(|x| *x = *n);
                    }
                }
                let bare = &self.items.list[*n as usize];
                self.companions.layers.entry(*n).or_insert_with(|| Layer { bare: bare.clone(), said: vec![] }).said.extend(said);
                self.layer(m);
                self.layer(*n);
            }
        }
    }

    /// Was it only made for a companion, and never written down?
    pub fn is_made(&self, n: u32) -> bool {
        self.items.list[n as usize].id >> 76 & 0xf == 8
    }

    /// Puts together what the logs and the companions say.
    pub(crate) fn layer(&mut self, n: u32) {
        let Some(mut l) = self.companions.layers.remove(&n) else { return };
        let was = std::mem::replace(&mut self.items.list[n as usize], l.bare.clone());
        // Where it is was found out here, not by the companion.
        if self.is_made(n) {
            self.items.list[n as usize].of = was.of.clone();
        }
        l.said.sort_by(|a, b| (a.2, &a.0).cmp(&(b.2, &b.0)));
        for (_, a, at) in &l.said {
            self.items.lay(n, a, *at);
        }
        if l.said.iter().any(|s| is_giver(&s.0)) {
            // What an app has brought wasn't said now.
            let said = l.said.iter().filter(|s| !is_giver(&s.0)).map(|s| s.2).max().unwrap_or_default();
            self.items.list[n as usize].last = l.bare.last.max(said).max(WEAK);
        }
        if self.items.facts(n).is_some() {
            let i = &mut self.items.list[n as usize];
            i.last = i.last.max(WEAK);
        }
        self.items.had(n, &was);
        if !l.said.is_empty() {
            self.companions.layers.insert(n, l);
        }
    }

    /// Takes in one act of a log. What companions say about the same items stays on top of it.
    pub(crate) fn act(&mut self, a: &Act, device: &str, told: &mut Told) -> Result<(), String> {
        if self.companions.layers.is_empty() {
            return self.items.act(a, device, told);
        }
        let mut on: Vec<u32> = [&a.item, &a.same_as].into_iter().flatten().filter_map(|id| self.items.by_id.get(&read_id(id)?).copied()).collect();
        on.extend(on.clone().into_iter().map(|n| self.items.real(n)));
        on.retain(|n| self.companions.layers.contains_key(n));
        on.sort_unstable();
        on.dedup();
        for n in &on {
            self.items.list[*n as usize] = self.companions.layers[n].bare.clone();
        }
        let r = self.items.act(a, device, told);
        for n in &on {
            self.companions.layers.get_mut(n).unwrap().bare = self.items.list[*n as usize].clone();
            self.layer(*n);
        }
        if a.moved.is_some() {
            for l in self.companions.layers.values_mut() {
                self.items.move_too(&mut l.bare, a, device);
            }
        }
        r
    }

    /// How items of this kind are shown, and what their infos are, as far as a jinfo says so.
    pub fn shape(&self, kind: &str) -> Option<&Jinfo> {
        let k = kind_stem(kind);
        let mut l: Vec<(&String, &Jinfo)> = self.companions.shapes.iter().filter(|s| s.1.item.as_deref().is_some_and(|i| kind_stem(i) == k)).collect();
        l.sort_by_key(|s| s.0);
        l.first().map(|s| s.1)
    }
}
