//! trakore keeps what happens on a device: which program is in front, whether somebody is there, and what apps say, such as a
//! set of an exercise. One record per line, and one file per month (UTC):
//! `tracks/<device>/<source>/<kind>/2026-12.jsonl`. Months that are over are packed.
//!
//! All times are microseconds since 1970, UTC.

pub mod kinds;
mod pack;
mod rules;

pub use kinds::{KINDS, Known, known};
pub use rules::{Keep, Rules};

use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use umodo_formats::time::{civil, read_utc};
use umodo_formats::types::common::Head;
use umodo_formats::types::track::{Shape, TrackHead};

pub const SECOND: i64 = 1_000_000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

/// One record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rec {
    /// When, or when it began. No two records of a track have the same.
    pub t: i64,
    /// How long it lasted.
    pub d: i64,
    pub v: Value,
    /// Who: "user", "rule:work", "import:fit". Without it, whatever records the track.
    pub by: Option<String>,
}

impl Rec {
    pub fn new(t: i64, d: i64, v: Value) -> Rec {
        Rec { t, d, v, by: None }
    }
    pub fn by(mut self, who: &str) -> Rec {
        self.by = Some(who.into());
        self
    }
    pub fn end(&self) -> i64 {
        self.t + self.d
    }
    /// What it was, in a word: the key that says so of a value with several.
    pub fn what(&self, main: &str) -> &str {
        if main.is_empty() { self.v.as_str() } else { self.v.get(main).and_then(Value::as_str).or(self.v.as_str()) }.unwrap_or("")
    }

    fn line(&self) -> String {
        let mut m = Map::new();
        m.insert("t".into(), self.t.into());
        if self.d != 0 {
            m.insert("d".into(), self.d.into());
        }
        m.insert("v".into(), self.v.clone());
        if let Some(b) = &self.by {
            m.insert("by".into(), b.clone().into());
        }
        Value::Object(m).to_string()
    }

    fn read(line: &str) -> Option<Rec> {
        let mut v: Value = serde_json::from_str(line).ok()?;
        let t = v.get("t")?;
        let t = t.as_i64().or_else(|| read_utc(t.as_str()?))?;
        Some(Rec { t, d: v.get("d").and_then(Value::as_i64).unwrap_or(0), by: v.get("by").and_then(Value::as_str).map(String::from), v: v.get_mut("v").map(Value::take).unwrap_or_default() })
    }

    /// As apps get it: `[t, d, v, by]`.
    pub fn json(&self) -> Value {
        match &self.by {
            Some(b) => json!([self.t, self.d, self.v, b]),
            None => json!([self.t, self.d, self.v]),
        }
    }
    pub fn of_json(v: &Value) -> Option<Rec> {
        Some(Rec { t: v.get(0)?.as_i64()?, d: v.get(1).and_then(Value::as_i64).unwrap_or(0), v: v.get(2).cloned().unwrap_or_default(), by: v.get(3).and_then(Value::as_str).map(String::from) })
    }
}

/// What a track is, as its files say.
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    /// "pc-main/core/app.focus"
    pub track: String,
    pub kind: String,
    pub title: String,
    pub icon: String,
    pub shape: Shape,
    pub unit: String,
    /// The month of its first file, as in "2026-12".
    pub since: String,
}

impl About {
    pub fn device(&self) -> &str {
        self.track.split('/').next().unwrap_or("")
    }
    pub fn source(&self) -> &str {
        self.track.split('/').nth(1).unwrap_or("")
    }
    pub fn json(&self) -> Value {
        json!({"track": self.track, "kind": self.kind, "title": self.title, "icon": self.icon, "shape": self.shape, "unit": self.unit, "since": self.since})
    }
}

/// "2026-12"
pub fn month(t: i64) -> String {
    let (y, m, _) = civil(t.div_euclid(DAY));
    format!("{y}-{m:02}")
}

fn next_month(m: &str) -> String {
    let (y, n) = m.split_once('-').and_then(|(y, n)| Some((y.parse::<i64>().ok()?, n.parse::<u32>().ok()?))).unwrap_or((1970, 1));
    if n == 12 { format!("{}-01", y + 1) } else { format!("{y}-{:02}", n + 1) }
}

type Month = Arc<Vec<Rec>>;

/// How much was in each hour: how long each program was in front, how many keys were pressed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hour {
    pub t: i64,
    pub v: BTreeMap<String, f64>,
}

pub struct Tracks {
    folder: PathBuf,
    /// The name of this device. Only its tracks are ever written.
    pub device: String,
    months: Mutex<HashMap<(String, String), Month>>,
    hours: Mutex<HashMap<(String, String), Arc<Vec<Hour>>>>,
    abouts: RwLock<Vec<About>>,
    /// The latest value of each track, also of those that are kept nowhere.
    latest: RwLock<BTreeMap<String, Rec>>,
    pub rules: RwLock<Rules>,
    writing: Mutex<()>,
    /// Counts up with every change.
    pub mark: AtomicU64,
}

/// A name for a folder.
fn plain(s: &str) -> String {
    let t: String = s.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect();
    if t.trim_matches(['.', '-']).is_empty() { "unnamed".into() } else { t }
}

fn err(p: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", p.display())
}

/// Writes a file so that it is there as a whole or as it was.
fn write_whole(p: &Path, data: &[u8]) -> Result<(), String> {
    let t = p.with_extension("new");
    std::fs::write(&t, data).and_then(|_| umodo_formats::disk::replace(&t, p)).map_err(err(p))
}

impl Tracks {
    /// `folder`: where the tracks of all devices lie, `your-stuff/tracks`.
    pub fn open(folder: impl Into<PathBuf>, device: &str) -> Tracks {
        let t = Tracks { folder: folder.into(), device: plain(device), months: Default::default(), hours: Default::default(), abouts: Default::default(), latest: Default::default(), rules: Default::default(), writing: Default::default(), mark: AtomicU64::new(0) };
        t.look();
        t
    }

    fn changed(&self) {
        self.mark.fetch_add(1, Relaxed);
    }

    /// Reads again which tracks there are.
    pub fn look(&self) {
        let mut l = vec![];
        let below = |p: &Path| -> Vec<PathBuf> {
            let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('_'))).collect();
            v.sort();
            v
        };
        let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        for d in below(&self.folder) {
            for s in below(&d) {
                for k in below(&s) {
                    let track = format!("{}/{}/{}", name(&d), name(&s), name(&k));
                    let Some(first) = self.months_of(&track).into_iter().next() else { continue };
                    let head = pack::read(&k, &first).ok().and_then(|t| serde_json::from_str::<TrackHead>(t.lines().next().unwrap_or("")).ok()).unwrap_or_default();
                    l.push(about(&track, &head, first));
                }
            }
        }
        *self.abouts.write().unwrap() = l;
        self.months.lock().unwrap().clear();
        self.hours.lock().unwrap().clear();
        self.changed();
    }

    pub fn all(&self) -> Vec<About> {
        self.abouts.read().unwrap().clone()
    }

    pub fn about(&self, track: &str) -> Option<About> {
        self.abouts.read().unwrap().iter().find(|a| a.track == track).cloned()
    }

    /// The tracks that are meant: by their whole names, or all of a kind on all devices ("app.focus").
    pub fn meant(&self, what: &str) -> Vec<String> {
        self.abouts.read().unwrap().iter().filter(|a| a.track == what || a.kind == what).map(|a| a.track.clone()).collect()
    }

    fn path(&self, track: &str) -> PathBuf {
        track.split('/').fold(self.folder.clone(), |p, s| p.join(plain(s)))
    }

    /// The months that a track has files of.
    pub fn months_of(&self, track: &str) -> Vec<String> {
        let mut l: Vec<String> = std::fs::read_dir(self.path(track)).into_iter().flatten().flatten().filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let m = n.strip_suffix(".zst").unwrap_or(&n).strip_suffix(".jsonl")?.to_string();
            (m.len() == 7 && m.as_bytes()[4] == b'-').then_some(m)
        }).collect();
        l.sort();
        l.dedup();
        l
    }

    fn month(&self, track: &str, m: &str) -> Month {
        let key = (track.to_string(), m.to_string());
        if let Some(l) = self.months.lock().unwrap().get(&key) {
            return l.clone();
        }
        let text = pack::read(&self.path(track), m).unwrap_or_default();
        let mut l: Vec<Rec> = text.lines().skip(1).filter_map(Rec::read).collect();
        l.sort_by_key(|r| r.t);
        let l = Arc::new(l);
        let mut all = self.months.lock().unwrap();
        // It doesn't grow for ever: what was asked for long ago can be read again.
        if all.len() > 400 {
            all.clear();
        }
        all.insert(key, l.clone());
        l
    }

    fn shape(&self, track: &str) -> Shape {
        self.about(track).map_or(Shape::Event, |a| a.shape)
    }

    /// The records of a track that touch a stretch of time, in order. What holds from then on gets its length: up to the next
    /// record, or up to `now`.
    pub fn read(&self, track: &str, from: i64, to: i64, now: i64) -> Vec<Rec> {
        let all = self.months_of(track);
        let state = self.shape(track) == Shape::State;
        let (first, last) = (month(from), month(to.max(from)));
        // What began before may still have lasted.
        let before = all.iter().rposition(|m| *m < first);
        let mut l: Vec<Rec> = vec![];
        for (n, m) in all.iter().enumerate() {
            if *m > last && !(state && *m == next_month(&last)) || *m < first && Some(n) != before {
                continue;
            }
            l.extend(self.month(track, m).iter().cloned());
        }
        if state {
            for n in 0..l.len() {
                let end = l.get(n + 1).map_or(now.max(l[n].t), |r| r.t);
                l[n].d = end - l[n].t;
            }
            l.retain(|r| !r.v.is_null() && r.d > 0);
        }
        l.retain(|r| r.t < to && (r.end() > from || r.t >= from));
        l
    }

    /// The latest value of a track, or of the first of a kind that this device has.
    pub fn state(&self, what: &str) -> Option<Rec> {
        let l = self.latest.read().unwrap();
        if let Some(r) = l.get(what) {
            return Some(r.clone());
        }
        l.iter().find(|(k, _)| k.rsplit('/').next() == Some(what)).map(|(_, r)| r.clone())
    }

    pub fn states(&self) -> Vec<(String, Rec)> {
        self.latest.read().unwrap().iter().map(|(k, r)| (k.clone(), r.clone())).collect()
    }

    /// Notes something down, in the track of this device that belongs to the source and the kind. Two records never have the
    /// same time, so it may get one a microsecond later; that is what comes back. None: the user's rules keep nothing.
    pub fn add(&self, source: &str, kind: &str, mut r: Rec, head: Option<&TrackHead>) -> Result<Option<i64>, String> {
        let track = format!("{}/{}/{}", self.device, plain(source), plain(kind));
        let keep = self.rules.read().unwrap().keep(&track);
        if keep == Keep::Never {
            return Ok(None);
        }
        self.latest.write().unwrap().insert(track.clone(), r.clone());
        if keep == Keep::Memory {
            self.changed();
            return Ok(None);
        }
        let _one = self.writing.lock().unwrap();
        let m = month(r.t);
        let old = self.month(&track, &m);
        while old.binary_search_by_key(&r.t, |x| x.t).is_ok() {
            r.t += 1;
        }
        let folder = self.path(&track);
        if self.about(&track).is_none() {
            let mut h = head.cloned().unwrap_or_default();
            h.track = Some(track.clone());
            self.abouts.write().unwrap().push(about(&track, &h, m.clone()));
        }
        let p = folder.join(format!("{m}.jsonl"));
        if folder.join(format!("{m}.jsonl.zst")).exists() {
            // A month that is over and packed is opened once more.
            let mut l = (*old).clone();
            let at = l.partition_point(|x| x.t < r.t);
            l.insert(at, r.clone());
            self.write(&track, &m, l, head)?;
            self.recount(&track, r.t, r.end())?;
        } else {
            std::fs::create_dir_all(&folder).map_err(err(&folder))?;
            let mut text = if p.exists() { String::new() } else { self.head(&track, head) + "\n" };
            text.push_str(&r.line());
            text.push('\n');
            use std::io::Write;
            std::fs::File::options().create(true).append(true).open(&p).and_then(|mut f| f.write_all(text.as_bytes())).map_err(err(&p))?;
            drop(old);
            let mut all = self.months.lock().unwrap();
            let l = Arc::make_mut(all.entry((track.clone(), m.clone())).or_default());
            let at = l.partition_point(|x| x.t < r.t);
            l.insert(at, r.clone());
        }
        self.hours.lock().unwrap().remove(&(track, m));
        self.changed();
        Ok(Some(r.t))
    }

    /// Takes in many records at once, such as an export of another program. What is there at the same moments stays.
    pub fn import(&self, source: &str, kind: &str, l: Vec<Rec>, head: Option<&TrackHead>) -> Result<usize, String> {
        let track = format!("{}/{}/{}", self.device, plain(source), plain(kind));
        let _one = self.writing.lock().unwrap();
        let mut months: BTreeMap<String, Vec<Rec>> = BTreeMap::new();
        for r in l {
            months.entry(month(r.t)).or_default().push(r);
        }
        let mut n = 0;
        for (m, new) in months {
            let mut all = (*self.month(&track, &m)).clone();
            let old = all.len();
            all.extend(new);
            all.sort_by_key(|r| r.t);
            all.dedup_by_key(|r| r.t);
            n += all.len() - old;
            self.write(&track, &m, all, head)?;
        }
        self.look();
        Ok(n)
    }

    fn head(&self, track: &str, head: Option<&TrackHead>) -> String {
        let kind = track.rsplit('/').next().unwrap_or("");
        let mut h = head.cloned().unwrap_or_default();
        h.head = Head { title: h.head.title, icon: h.head.icon, tags: h.head.tags, ..Head::new("track", 1) };
        h.track = Some(track.into());
        h.kind.get_or_insert_with(|| format!("{kind}/1"));
        if let Some(k) = known(kind) {
            h.shape.get_or_insert(k.shape);
            if !k.unit.is_empty() {
                h.unit.get_or_insert_with(|| k.unit.into());
            }
        }
        serde_json::to_string(&h).unwrap_or_default()
    }

    /// Writes a month anew. Nothing left: its file goes.
    fn write(&self, track: &str, m: &str, l: Vec<Rec>, head: Option<&TrackHead>) -> Result<(), String> {
        let folder = self.path(track);
        let (p, packed) = (folder.join(format!("{m}.jsonl")), folder.join(format!("{m}.jsonl.zst")));
        let first = pack::read(&folder, m).ok().and_then(|t| t.lines().next().map(String::from)).unwrap_or_else(|| self.head(track, head));
        if l.is_empty() {
            for f in [&p, &packed] {
                if f.exists() {
                    std::fs::remove_file(f).map_err(err(f))?;
                }
            }
        } else {
            let mut t = first + "\n";
            for r in &l {
                t.push_str(&r.line());
                t.push('\n');
            }
            std::fs::create_dir_all(&folder).map_err(err(&folder))?;
            write_whole(&p, t.as_bytes())?;
            if packed.exists() {
                std::fs::remove_file(&packed).map_err(err(&packed))?;
            }
        }
        self.months.lock().unwrap().insert((track.into(), m.into()), Arc::new(l));
        self.hours.lock().unwrap().remove(&(track.into(), m.into()));
        Ok(())
    }

    /// Counts hours again that are in a summary, after records in them have changed.
    fn recount(&self, track: &str, from: i64, to: i64) -> Result<(), String> {
        let (from, to) = (from.div_euclid(HOUR) * HOUR, (to.max(from + 1) + HOUR - 1).div_euclid(HOUR) * HOUR);
        let mut m = month(from);
        while m <= month(to) {
            let y = m[..4].to_string();
            let year = self.path(track).join(format!("summary-{y}.jsonl"));
            if let Ok(t) = std::fs::read_to_string(&year) {
                let mut l: Vec<String> = t.lines().filter(|l| Rec::read(l).is_none_or(|r| r.t < from || r.t >= to)).map(String::from).collect();
                l.extend(self.count(track, from, to, i64::MAX / 2).into_iter().filter(|h| month(h.t)[..4] == y).map(|h| Rec::new(h.t, HOUR, json!(h.v)).line()));
                write_whole(&year, (l.join("\n") + "\n").as_bytes())?;
            }
            m = format!("{}-01", y.parse::<i64>().unwrap_or(1970) + 1);
        }
        self.hours.lock().unwrap().clear();
        Ok(())
    }

    /// Puts another record in the place of the one at `t`. None: it goes. A track of another device can't be changed.
    pub fn put(&self, track: &str, t: i64, r: Option<Rec>) -> Result<Option<i64>, String> {
        self.mine(track)?;
        {
            let _one = self.writing.lock().unwrap();
            let m = month(t);
            let mut l = (*self.month(track, &m)).clone();
            let at = l.binary_search_by_key(&t, |x| x.t).map_err(|_| "There is no such record any more".to_string())?;
            let old = l.remove(at);
            self.write(track, &m, l, None)?;
            self.recount(track, old.t, old.end())?;
            self.changed();
        }
        match r {
            None => Ok(None),
            Some(r) => {
                let mut p = track.split('/').skip(1);
                self.add(p.next().unwrap_or(""), p.next().unwrap_or(""), r, None)
            }
        }
    }

    fn mine(&self, track: &str) -> Result<(), String> {
        if track.split('/').next() == Some(&self.device) { Ok(()) } else { Err("What another device has recorded can only be changed there".into()) }
    }

    /// Changes what a track of this device says about itself: its title, its icon.
    pub fn alter(&self, track: &str, f: impl Fn(&mut TrackHead)) -> Result<(), String> {
        self.mine(track)?;
        let _one = self.writing.lock().unwrap();
        for m in self.months_of(track) {
            let folder = self.path(track);
            let text = pack::read(&folder, &m)?;
            let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
            let mut h: TrackHead = serde_json::from_str(first).map_err(|e| e.to_string())?;
            f(&mut h);
            write_whole(&folder.join(format!("{m}.jsonl")), format!("{}\n{rest}", serde_json::to_string(&h).unwrap_or_default()).as_bytes())?;
            let packed = folder.join(format!("{m}.jsonl.zst"));
            if packed.exists() {
                std::fs::remove_file(&packed).map_err(err(&packed))?;
            }
        }
        self.look();
        Ok(())
    }

    /// Takes a stretch of time out of tracks of this device, for good. Says how many records went or became shorter.
    pub fn forget(&self, tracks: &[String], from: i64, to: i64, now: i64) -> Result<usize, String> {
        let mut n = 0;
        for track in tracks {
            self.mine(track)?;
            let state = self.shape(track) == Shape::State;
            // What held at the end holds on from there.
            let after = state.then(|| self.read(track, to, to + 1, now).into_iter().find(|r| r.t < to)).flatten();
            let began = state && self.read(track, from, from + 1, now).iter().any(|r| r.t < from);
            let _one = self.writing.lock().unwrap();
            for m in self.months_of(track).into_iter().filter(|m| *m <= month(to) && next_month(m) >= month(from)) {
                let old = self.month(track, &m);
                let mut l: Vec<Rec> = vec![];
                for r in old.iter() {
                    let end = if state { r.t } else { r.end() };
                    if r.t >= from && r.t < to || end > from && r.t < to {
                        n += 1;
                        if !state && r.t < from {
                            l.push(Rec { d: from - r.t, ..r.clone() });
                        }
                        if !state && end > to {
                            l.push(Rec { t: to, d: end - to, ..r.clone() });
                        }
                    } else {
                        l.push(r.clone());
                    }
                }
                if state {
                    if began && month(from) == m {
                        n += 1;
                        l.push(Rec::new(from, 0, Value::Null));
                    }
                    if let Some(r) = after.as_ref().filter(|_| month(to) == m && to < now) {
                        l.push(Rec { t: to, d: 0, ..r.clone() });
                    }
                }
                l.sort_by_key(|r| r.t);
                l.dedup_by_key(|r| r.t);
                if l.len() != old.len() || l.iter().ne(old.iter()) {
                    self.write(track, &m, l, None)?;
                }
            }
            self.recount(track, from, to)?;
        }
        self.changed();
        Ok(n)
    }

    /// How much there was in each hour. Months that are over are only counted once.
    pub fn hours(&self, track: &str, from: i64, to: i64, now: i64) -> Vec<Hour> {
        let mut out = vec![];
        let folder = self.path(track);
        let mut years: HashMap<String, Vec<Hour>> = HashMap::new();
        let mut all = self.months_of(track);
        // What is kept only as a summary has no months any more.
        for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if let Some(y) = n.strip_prefix("summary-").and_then(|n| n.strip_suffix(".jsonl")) {
                let l: Vec<Hour> = std::fs::read_to_string(e.path()).unwrap_or_default().lines().filter_map(|l| {
                    let r = Rec::read(l)?;
                    Some(Hour { t: r.t, v: r.v.as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect() })
                }).collect();
                all.extend(l.iter().map(|h| month(h.t)));
                years.insert(y.into(), l);
            }
        }
        all.sort();
        all.dedup();
        for m in all.iter().filter(|m| **m >= month(from) && **m <= month(to)) {
            let key = (track.to_string(), m.clone());
            let known = self.hours.lock().unwrap().get(&key).cloned();
            let l = known.unwrap_or_else(|| {
                let mut l: Vec<Hour> = years.get(&m[..4]).into_iter().flatten().filter(|h| month(h.t) == *m).cloned().collect();
                if l.is_empty() || self.is_open(track, m) {
                    let known: std::collections::HashSet<i64> = l.iter().map(|h| h.t).collect();
                    l.extend(self.count_month(track, m, now).into_iter().filter(|h| !known.contains(&h.t)));
                    l.sort_by_key(|h| h.t);
                }
                let l = Arc::new(l);
                if *m != month(now) {
                    self.hours.lock().unwrap().insert(key, l.clone());
                }
                l
            });
            out.extend(l.iter().filter(|h| h.t + HOUR > from && h.t < to).cloned());
        }
        out
    }

    /// Not packed yet: its hours may not all be in a summary.
    fn is_open(&self, track: &str, m: &str) -> bool {
        self.path(track).join(format!("{m}.jsonl")).exists()
    }

    fn count_month(&self, track: &str, m: &str, now: i64) -> Vec<Hour> {
        let from = read_utc(&format!("{m}-01T00:00:00Z")).unwrap_or(0);
        self.count(track, from, read_utc(&format!("{}-01T00:00:00Z", next_month(m))).unwrap_or(from), now)
    }

    fn count(&self, track: &str, from: i64, to: i64, now: i64) -> Vec<Hour> {
        let main = known(track.rsplit('/').next().unwrap_or("")).map_or("", |k| k.main);
        let shape = self.shape(track);
        let mut l: BTreeMap<i64, BTreeMap<String, f64>> = BTreeMap::new();
        for r in self.read(track, from, to, now) {
            match shape {
                Shape::State | Shape::Span => {
                    let mut a = r.t.max(from);
                    let end = r.end().min(to);
                    let what = match &r.v { Value::Bool(b) => if *b { "yes" } else { "no" }.to_string(), Value::Number(n) => n.to_string(), _ => r.what(main).to_string() };
                    while a < end {
                        let h = a.div_euclid(HOUR) * HOUR;
                        let b = end.min(h + HOUR);
                        *l.entry(h).or_default().entry(what.clone()).or_default() += (b - a) as f64;
                        a = b;
                    }
                }
                _ if r.t >= from && r.t < to => {
                    let h = l.entry(r.t.div_euclid(HOUR) * HOUR).or_default();
                    *h.entry("count".into()).or_default() += 1.0;
                    let mut put = |k: &str, v: f64| *h.entry(k.into()).or_default() += v;
                    match &r.v {
                        Value::Number(v) => put("sum", v.as_f64().unwrap_or(0.0)),
                        Value::Object(o) => for (k, v) in o { if let Some(v) = v.as_f64() { put(k, v) } },
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        l.into_iter().map(|(t, v)| Hour { t, v }).collect()
    }

    /// Counts and packs the months that are over, and lets go of what the user's rules don't keep any longer. Pinned
    /// stretches of time stay as they are.
    pub fn tidy(&self, now: i64) -> Result<(), String> {
        let (this, pins) = (month(now), self.pins());
        for a in self.all().into_iter().filter(|a| a.device() == self.device) {
            let keep = self.rules.read().unwrap().keep(&a.track);
            let folder = self.path(&a.track);
            // What its hours were, for those that no summary has yet.
            let sum_up = |m: &str, until: i64| -> Result<(), String> {
                let year = folder.join(format!("summary-{}.jsonl", &m[..4]));
                let old = std::fs::read_to_string(&year).unwrap_or_default();
                let head = if old.is_empty() { self.head(&a.track, None) + "\n" } else { String::new() };
                let known: std::collections::HashSet<i64> = old.lines().filter_map(Rec::read).map(|r| r.t).collect();
                let new: String = self.count_month(&a.track, m, now).into_iter().filter(|h| h.t + HOUR <= until && !known.contains(&h.t)).map(|h| Rec::new(h.t, HOUR, json!(h.v)).line() + "\n").collect();
                if new.is_empty() { Ok(()) } else { write_whole(&year, (old + &head + &new).as_bytes()) }
            };
            for m in self.months_of(&a.track).into_iter().filter(|m| *m < this && self.is_open(&a.track, m)) {
                sum_up(&m, i64::MAX)?;
            }
            let most = match keep { Keep::Days(n) => Some(n as i64), Keep::Summary => Some(2), _ => None };
            if let Some(n) = most {
                // By whole hours, so that none is half in a summary.
                let until = (now - n * DAY).div_euclid(HOUR) * HOUR;
                let _one = self.writing.lock().unwrap();
                for m in self.months_of(&a.track).into_iter().filter(|m| *m <= month(until)) {
                    let l = self.month(&a.track, &m);
                    let stays: Vec<Rec> = l.iter().filter(|r| r.t >= until || pins.iter().any(|p| r.t < p.to && r.end().max(r.t + 1) > p.from)).cloned().collect();
                    if stays.len() != l.len() {
                        if m == this {
                            sum_up(&m, until)?;
                        }
                        self.write(&a.track, &m, stays, None)?;
                    }
                }
            }
            for m in self.months_of(&a.track).into_iter().filter(|m| *m < this) {
                pack::pack(&folder, &m)?;
            }
        }
        Ok(())
    }

    // ----- Pins: stretches of time that are kept past every rule.

    fn pins_path(&self) -> PathBuf {
        self.folder.join(&self.device).join("_pins.jsonl")
    }

    pub fn pins(&self) -> Vec<Pin> {
        std::fs::read_to_string(self.pins_path()).unwrap_or_default().lines().filter_map(|l| {
            let r = Rec::read(l)?;
            Some(Pin { name: r.v.as_str()?.into(), from: r.t, to: r.end() })
        }).collect()
    }

    /// Keeps everything from then to then, for as long as something called so needs it.
    pub fn pin(&self, name: &str, from: i64, to: i64) -> Result<(), String> {
        let mut l = self.pins();
        l.retain(|p| p.name != name);
        l.push(Pin { name: name.into(), from, to });
        self.write_pins(l)
    }

    pub fn unpin(&self, name: &str) -> Result<(), String> {
        let mut l = self.pins();
        l.retain(|p| p.name != name);
        self.write_pins(l)
    }

    fn write_pins(&self, mut l: Vec<Pin>) -> Result<(), String> {
        l.sort_by_key(|p| p.from);
        let p = self.pins_path();
        if let Some(f) = p.parent() {
            std::fs::create_dir_all(f).map_err(err(f))?;
        }
        write_whole(&p, l.iter().map(|p| Rec::new(p.from, p.to - p.from, json!(p.name)).line() + "\n").collect::<String>().as_bytes())
    }
}

/// A stretch of time that something needs at full detail.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub name: String,
    pub from: i64,
    pub to: i64,
}

fn about(track: &str, h: &TrackHead, since: String) -> About {
    let kind = track.rsplit('/').next().unwrap_or("").to_string();
    let k = known(&kind);
    let title = h.head.title.clone().or(k.map(|k| k.title.into())).unwrap_or_else(|| {
        let s = kind.rsplit('.').next().unwrap_or(&kind).replace('-', " ");
        let mut c = s.chars();
        c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
    });
    About {
        track: track.into(),
        title,
        icon: h.head.icon.clone().or(k.map(|k| k.icon.into())).unwrap_or("activity".into()),
        shape: h.shape.or(k.map(|k| k.shape)).unwrap_or(Shape::Event),
        unit: h.unit.clone().or(k.map(|k| k.unit.into())).unwrap_or_default(),
        kind,
        since,
    }
}
