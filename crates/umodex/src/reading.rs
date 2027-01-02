//! Looks into files, a few at a time, while nobody has to wait for it: [`crate::inside`] reads them, and what stands in them
//! becomes [`crate::facts`] of their items.
//!
//! What was read is kept in `inside.jsonl` beside the indexes of the disks, by the path, the time and the size of each file,
//! so that every file is read only once. That file can be deleted at any time. Times count in seconds in the indexes: of a file
//! that was read in the second in which it was changed, the exact time is kept too (`exactly`, in billionths of a second). It
//! can have been changed once more in that second, after Umodex had ended.

use crate::bind::{disk_of, numbers_of};
use crate::facts::Facts;
use crate::items::Id;
use crate::{Core, inside, lock, side_by_side};
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use seekore::disk::{Disk, Meta};
use seekore::seeker::Seeker;
use seekore::sys::{Look, look};
use serde::Deserialize;
use serde_json::{Value as Json, json};
use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use umodo_formats::types::common::Infos;
use umodo_formats::types::info::Act;

/// So many are read before anybody is told.
const SOME: usize = 64;
/// So many at the same time: most of the time goes by waiting for a disk or for a virus scanner.
const AT_ONCE: usize = 8;
/// So many of those that were kept are taken in at a time.
const LINES: usize = 4096;

#[derive(Debug, Default)]
pub struct Reading {
    /// Where it is kept what was read.
    kept: Option<PathBuf>,
    open: VecDeque<String>,
    /// The same paths, so that none is there twice.
    waits: FxHashSet<String>,
    /// So many are being read just now.
    doing: usize,
    /// Files in which nothing stands, by the time and size that they had: they needn't be read again either.
    silent: FxHashMap<u64, (u32, u64)>,
}

/// A line of what was kept.
#[derive(Deserialize)]
struct Line {
    file: String,
    #[serde(default)]
    time: u32,
    #[serde(default)]
    size: u64,
    exactly: Option<i64>,
    says: Option<Says>,
}

#[derive(Default, Deserialize)]
struct Says {
    is: Option<String>,
    #[serde(default)]
    set: Infos,
    #[serde(default)]
    add: Infos,
}

/// A file that was read, what it was like then, its exact time if it was fresh, and what stands in it.
type Done = (String, Meta, Option<i64>, Option<Act>);

fn short(path: &str) -> u64 {
    let mut h = FxHasher::default();
    path.hash(&mut h);
    h.finish()
}

/// Was it changed so shortly ago that it could be changed again without another time?
fn is_fresh(time: u32) -> bool {
    umodo_formats::time::now().div_euclid(1_000_000) <= time as i64 + 2
}

fn exact_time(path: &str) -> Option<i64> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    i64::try_from(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos()).ok()
}

fn line(path: &str, time: u32, size: u64, exactly: Option<i64>, says: Option<Json>) -> String {
    let mut v = json!({"file": path, "time": time, "size": size});
    if let Some(t) = exactly {
        v["exactly"] = t.into();
    }
    if let Some(s) = says {
        v["says"] = s;
    }
    format!("{v}\n")
}

fn first_line() -> String {
    format!("{}\n", json!({"inside": inside::VERSION}))
}

impl Reading {
    pub fn new(dir: Option<&PathBuf>) -> Reading {
        Reading { kept: dir.map(|d| d.join("inside.jsonl")), ..Default::default() }
    }

    pub fn left(&self) -> usize {
        self.open.len() + self.doing
    }

    fn add(&mut self, l: impl IntoIterator<Item = String>) {
        for p in l {
            if self.waits.insert(p.clone()) {
                self.open.push_back(p);
            }
        }
    }

    fn next(&mut self) -> Vec<String> {
        let l: Vec<String> = self.open.drain(..self.open.len().min(SOME)).collect();
        l.iter().for_each(|p| _ = self.waits.remove(p));
        self.doing += l.len();
        l
    }

    /// Writes down what was read. If that isn't possible, it is read again the next time.
    fn keep(&self, lines: &str) {
        let Some(p) = self.kept.as_ref().filter(|_| !lines.is_empty()) else { return };
        let write = || -> std::io::Result<()> {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p)?;
            if f.metadata()?.len() == 0 {
                f.write_all(first_line().as_bytes())?;
            }
            f.write_all(lines.as_bytes())
        };
        if let Err(e) = write() {
            eprintln!("umodex: {}: {e}", p.display());
        }
    }
}

impl Core {
    /// Looks into files for a second at most; `all`: until there is nothing more to read.
    pub(crate) fn read_inside(&self, seeker: &Seeker, all: bool) {
        if self.read().looks.is_empty() {
            return;
        }
        // Whoever wants all of it waits until the worker is through with what it has begun.
        let _one = lock(&self.looking);
        let start = Instant::now();
        let mut ids: Vec<Id> = vec![];
        if self.inside.swap(false, Relaxed) {
            self.list_inside(seeker, &mut ids);
        }
        let (new, along) = {
            let mut s = self.write();
            (std::mem::take(&mut s.to_look), std::mem::take(&mut s.along))
        };
        lock(&self.reading).add(new);
        if !along.is_empty() {
            let s = self.read();
            let kept: String = along
                .iter()
                .filter_map(|n| Some((s.items.facts(*n)?, s.path_of(*n)?)))
                .map(|(f, p)| line(&p, f.time, f.size, f.exactly, Some(f.json(&s.items))))
                .collect();
            drop(s);
            lock(&self.reading).keep(&kept);
        }
        loop {
            let l = lock(&self.reading).next();
            if l.is_empty() {
                break;
            }
            // As the index knows them: if they are changed while they are read, it says so afterwards.
            let there: Vec<(String, Meta)> = seeker.with(|disks| {
                let known = as_known(disks, l.iter().map(|p| p.as_str()));
                l.iter().zip(known).filter_map(|(p, k)| Some((p.clone(), k?.2))).collect()
            });
            let read = side_by_side(AT_ONCE, &there, |(p, m)| {
                let exactly = if is_fresh(m.time) { Some(exact_time(p)?) } else { None };
                let a = match inside::read(p) {
                    Ok(a) => Some(a).filter(says),
                    // Another program may keep it from others just now. Once it is through, there is news of the file, or it is
                    // tried again with the next start.
                    Err(_) if std::fs::File::open(p).is_err() => return None,
                    Err(_) => None,
                };
                // Another file may have taken its place since: there is news of that one too.
                matches!(look(p.as_bytes()), Look::There(now) if is_same(m, &now)).then_some((a, exactly))
            });
            let mut kept = String::new();
            let mut done: Vec<Done> = vec![];
            for ((p, m), read) in there.into_iter().zip(read) {
                let Some((a, exactly)) = read else { continue };
                kept += &line(&p, m.time, m.size, exactly, a.as_ref().map(as_kept));
                done.push((p, m, exactly, a));
            }
            lock(&self.reading).keep(&kept);
            self.give_inside(seeker, done, &mut ids);
            lock(&self.reading).doing -= l.len();
            if !all && start.elapsed() > Duration::from_secs(1) {
                // The rest right after whatever else there is to do.
                self.wake();
                break;
            }
        }
        ids.sort_unstable();
        ids.dedup();
        self.items_changed(ids, seeker);
    }

    /// Which files on all disks have to be looked into. Most were read before.
    fn list_inside(&self, seeker: &Seeker, ids: &mut Vec<Id>) {
        let mut open: FxHashMap<String, Meta> = seeker.with(|disks| {
            let (s, r) = (self.read(), lock(&self.reading));
            let mut out = FxHashMap::default();
            for d in disks {
                for p in &s.looks {
                    for e in d.find(p).iter().filter(|e| !d.is_folder(*e) && inside::can(&d.name(*e))) {
                        let m = d.meta_but_id(e);
                        let is = |n: u32| s.items.facts(n).is_some_and(|f| (f.time, f.size) == (m.time, m.size));
                        if s.at(d, e).any(is) {
                            continue;
                        }
                        let path = d.path(e);
                        if r.silent.get(&short(&path)) != Some(&(m.time, m.size)) {
                            out.insert(path, m);
                        }
                    }
                }
            }
            out
        });
        if !open.is_empty() {
            self.take_kept(seeker, &mut open, ids);
        }
        let mut l: Vec<String> = open.into_keys().collect();
        l.sort_unstable();
        lock(&self.reading).add(l);
    }

    /// Takes in what was read earlier, of these files.
    fn take_kept(&self, seeker: &Seeker, open: &mut FxHashMap<String, Meta>, ids: &mut Vec<Id>) {
        let Some(path) = lock(&self.reading).kept.clone() else { return };
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let mut lines: Vec<&str> = text.lines().collect();
        if lines.first().is_none_or(|l| format!("{l}\n") != first_line()) {
            // By another version.
            let _ = std::fs::remove_file(&path);
            return;
        }
        lines.remove(0);
        // The last line about a file is the one that counts.
        let mut seen: FxHashSet<String> = Default::default();
        let mut useful = vec![false; lines.len()];
        for (at, part) in lines.chunks(LINES).enumerate().rev() {
            let read: Vec<Option<Line>> = crate::aside(part, |l| serde_json::from_str(l).ok());
            let mut done: Vec<Done> = vec![];
            let mut fresh: Vec<(Line, Meta)> = vec![];
            let act = |s: Says| Act { r#is: s.is, set: s.set, add: s.add, ..Default::default() };
            seeker.with(|disks| {
                for (i, l) in read.into_iter().enumerate().rev() {
                    let Some(l) = l.filter(|l| !seen.contains(&l.file)) else { continue };
                    seen.insert(l.file.clone());
                    // What is on a disk that isn't there just now is kept.
                    let there = disk_of(disks, &l.file).is_none_or(|d| d.at_path(&l.file).is_some_and(|e| is_as(d, e, &l)));
                    useful[at * LINES + i] = there;
                    if open.get(&l.file).is_some_and(|m| (m.time, m.size) == (l.time, l.size)) {
                        let m = open.remove(&l.file).unwrap();
                        if l.exactly.is_some() { fresh.push((l, m)) } else { done.push((l.file, m, None, l.says.map(act))) }
                    }
                }
            });
            let same = side_by_side(AT_ONCE, &fresh, |(l, _)| exact_time(&l.file) == l.exactly);
            for ((l, m), same) in fresh.into_iter().zip(same) {
                if same { done.push((l.file, m, l.exactly, l.says.map(act))) } else { _ = open.insert(l.file, m) }
            }
            self.give_inside(seeker, done, ids);
        }
        let n = useful.iter().filter(|u| **u).count();
        if lines.len() > 2 * n + 1000 {
            let rest: String = first_line() + &lines.iter().zip(&useful).filter(|x| *x.1).map(|x| format!("{}\n", x.0)).collect::<String>();
            if let Err(e) = umodo_formats::disk::write(&path, &rest) {
                eprintln!("umodex: {}: {e}", path.display());
            }
        }
    }

    fn give_inside(&self, seeker: &Seeker, mut done: Vec<Done>, ids: &mut Vec<Id>) {
        // Not too many at once: others want to have a look at the items too.
        while done.len() > 256 {
            let rest = done.split_off(256);
            self.give_inside(seeker, std::mem::replace(&mut done, rest), ids);
        }
        if done.is_empty() {
            return;
        }
        seeker.with(|disks| {
            let known = as_known(disks, done.iter().map(|x| x.0.as_str()));
            let (mut s, mut r) = (self.write(), lock(&self.reading));
            for ((path, was, exactly, act), known) in done.into_iter().zip(known) {
                // The index may have heard by now that another file is there: that one is read again.
                let Some((d, e, now)) = known.filter(|k| is_same(&was, &k.2) && (k.2.time, k.2.size) == (was.time, was.size)) else { continue };
                let (time, size) = (was.time, was.size);
                let facts = act.map(|a| Facts::new(&mut s.items, &a, inside::is_said(&path), (time, size, exactly))).filter(|f| !f.is_empty());
                let n = match facts {
                    Some(f) => {
                        r.silent.remove(&short(&path));
                        Some(s.give_facts(d, e, now.id, Box::new(f)))
                    }
                    None => {
                        r.silent.insert(short(&path), (time, size));
                        let had = s.at(d, e).find(|n| s.items.facts(*n).is_some());
                        had.inspect(|n| _ = s.drop_facts(*n))
                    }
                };
                ids.extend(n.map(|n| s.items.list[n as usize].id));
            }
        });
    }
}

/// What the index knows of files, with their numbers.
fn as_known<'a, 'b>(disks: &[&'a Disk], paths: impl Iterator<Item = &'b str>) -> Vec<Option<(&'a Disk, u32, Meta)>> {
    let find = |p: &str| {
        let k = disk_of(disks, p).and_then(|d| disks.iter().position(|x| x.stamp == d.stamp))?;
        Some((k, disks[k].at_path(p).filter(|e| !disks[k].is_folder(*e))?))
    };
    let at: Vec<Option<(usize, u32)>> = paths.map(find).collect();
    let numbers = numbers_of(disks, &at);
    at.into_iter().zip(numbers).map(|(x, id)| x.map(|(k, e)| (disks[k], e, Meta { id, ..disks[k].meta_but_id(e) }))).collect()
}

/// Is it still the same file? Where files have no numbers, their time and size have to say so. (Where they have, a folder may
/// not know the present time and size of one that has several names.)
fn is_same(was: &Meta, now: &Meta) -> bool {
    if was.id != 0 && now.id != 0 { was.id == now.id } else { (was.time, was.size) == (now.time, now.size) }
}

fn is_as(d: &Disk, e: u32, l: &Line) -> bool {
    let m = d.meta_but_id(e);
    (m.time, m.size) == (l.time, l.size)
}

fn says(a: &Act) -> bool {
    a.r#is.is_some() || !a.set.0.is_empty() || !a.add.0.is_empty()
}

fn as_kept(a: &Act) -> Json {
    let mut m = json!({});
    for (name, v) in [("is", a.r#is.as_ref().map(|k| json!(k))), ("set", some(&a.set)), ("add", some(&a.add))] {
        if let Some(v) = v {
            m[name] = v;
        }
    }
    m
}

fn some(i: &Infos) -> Option<Json> {
    (!i.0.is_empty()).then(|| Json::Object(i.0.clone()))
}
