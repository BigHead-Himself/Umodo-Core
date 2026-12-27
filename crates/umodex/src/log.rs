//! The logs: what each device said about items, one file per device and month.
//!
//! Only the device itself writes its logs, and only at their end. So folders that are kept in step between devices never
//! have two versions of the same file.

use crate::items::{Items, Told};
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};
use umodo_formats::time::{Micros, now, read_utc, utc_text};
use umodo_formats::types::info::Act;

/// The time that acts get. It never goes back, never says the same twice, and is later than everything that this device
/// has seen, so that an answer never seems to be older than what it answers, even if a clock is wrong. A copy is the same
/// clock.
#[derive(Clone, Debug, Default)]
pub struct Clock(Arc<AtomicI64>);

/// If another device's clock is further ahead than this, it isn't followed.
const TOO_FAR: Micros = 24 * 3_600_000_000;

impl Clock {
    pub fn next(&self) -> Micros {
        let mut last = self.0.load(SeqCst);
        loop {
            let next = now().max(last + 1);
            match self.0.compare_exchange(last, next, SeqCst, SeqCst) {
                Ok(_) => return next,
                Err(l) => last = l,
            }
        }
    }

    pub fn saw(&self, t: Micros) {
        if t < now() + TOO_FAR {
            self.0.fetch_max(t, SeqCst);
        }
    }
}

/// How far a log was read.
#[derive(Clone, Debug, Default)]
struct Read1 {
    size: u64,
    time: Option<std::time::SystemTime>,
}

/// A line that couldn't be read. It stays in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bad {
    pub file: PathBuf,
    pub line: usize,
    pub why: String,
}

/// Lines that weren't there the last time.
pub struct New {
    file: PathBuf,
    device: String,
    text: Vec<u8>,
}

/// All logs in one folder.
pub struct Logs {
    /// `<profile>/umodex`
    pub dir: PathBuf,
    pub device: String,
    pub clock: Clock,
    read: FxHashMap<PathBuf, Read1>,
    /// The log that is being written: which month, and the open file.
    open: Option<(String, File)>,
    pub bad: Vec<Bad>,
}

impl Logs {
    pub fn new(dir: &Path, device: &str) -> Logs {
        Logs { dir: dir.into(), device: device.into(), clock: Clock::default(), read: Default::default(), open: None, bad: vec![] }
    }

    /// The logs of all devices, those of one device in the order in which they were written.
    fn files(&self) -> Vec<(String, Vec<PathBuf>)> {
        let mut out = vec![];
        for d in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let mut l: Vec<PathBuf> =
                std::fs::read_dir(d.path()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "jsonl")).collect();
            // A sync program may leave copies like `2026-12.sync-conflict-….jsonl`: they hold lines too, and what is taken
            // in twice does no harm.
            l.sort();
            if !l.is_empty() {
                out.push((d.file_name().to_string_lossy().into_owned(), l));
            }
        }
        out.sort();
        out
    }

    /// Takes in everything that is new in the logs since the last time.
    pub fn refresh(&mut self, items: &mut Items) -> Told {
        let new = self.new_lines(true);
        self.take(new, &mut |a, device, told| items.act(a, device, told))
    }

    /// What is new in the logs since the last time. `all`: also in the old ones, not only in the two newest of each device.
    pub fn new_lines(&mut self, all: bool) -> Vec<New> {
        let mut out = vec![];
        for (device, files) in self.files() {
            let old = if all { 0 } else { files.len().saturating_sub(2) };
            for f in files.into_iter().skip(old) {
                let Ok(m) = std::fs::metadata(&f) else { continue };
                let was = self.read.get(&f).cloned().unwrap_or_default();
                if was.size == m.len() && was.time == m.modified().ok() {
                    continue;
                }
                let Ok((mut text, from)) = tail(&f, was.size) else { continue };
                // What stands behind the last line end is still being written, or being copied.
                let end = text.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1);
                self.read.insert(f.clone(), Read1 { size: from + end as u64, time: if end == text.len() { m.modified().ok() } else { None } });
                text.truncate(end);
                if end > 0 {
                    out.push(New { file: f, device: device.clone(), text });
                }
            }
        }
        out
    }

    /// Hands these lines to `act`, one after the other.
    pub fn take(&mut self, new: Vec<New>, act: &mut dyn FnMut(&Act, &str, &mut Told) -> Result<(), String>) -> Told {
        let mut told = Told::default();
        for n in new {
            self.lines(&n.file, &n.device, &n.text, act, &mut told);
        }
        told.items.sort_unstable();
        told.items.dedup();
        told
    }

    fn lines(&mut self, file: &Path, device: &str, text: &[u8], act: &mut dyn FnMut(&Act, &str, &mut Told) -> Result<(), String>, told: &mut Told) {
        let lines: Vec<&[u8]> = text.split(|c| *c == b'\n').filter(|l| !l.trim_ascii().is_empty()).collect();
        // Not all at once, because read acts take much more room than their text.
        for (part, lines) in lines.chunks(1 << 15).enumerate() {
            let acts: Vec<Result<Option<Act>, String>> = lines.par_iter().with_min_len(256).map(|l| read(l)).collect();
            for (n, a) in acts.into_iter().enumerate() {
                let r = match a {
                    Ok(None) => continue,
                    Ok(Some(a)) => {
                        if let Some(t) = read_utc(&a.time) {
                            self.clock.saw(t);
                        }
                        act(&a, device, told)
                    }
                    Err(e) => Err(e),
                };
                if let Err(why) = r {
                    self.bad.push(Bad { file: file.into(), line: (part << 15) + n + 1, why });
                }
            }
        }
    }

    /// Writes acts to this device's log, each with a time of its own, and takes them in.
    pub fn say(&mut self, acts: Vec<Act>, items: &mut Items) -> Result<Told, String> {
        let acts = self.write(acts)?;
        self.take_in(&acts, &mut |a, device, told| items.act(a, device, told))
    }

    /// Hands what this device has just written to `act`.
    pub fn take_in(&self, acts: &[Act], act: &mut dyn FnMut(&Act, &str, &mut Told) -> Result<(), String>) -> Result<Told, String> {
        let mut told = Told::default();
        for a in acts {
            act(a, &self.device, &mut told)?;
        }
        told.items.sort_unstable();
        told.items.dedup();
        Ok(told)
    }

    /// Writes acts to this device's log. Returns them with the times that they have got, if they had none.
    pub fn write(&mut self, acts: Vec<Act>) -> Result<Vec<Act>, String> {
        let mut text: FxHashMap<String, String> = Default::default();
        let mut months = vec![];
        let mut done = vec![];
        for mut a in acts {
            if a.time.is_empty() {
                a.time = utc_text(self.clock.next());
            }
            let month = a.time[..7].to_string();
            if !months.contains(&month) {
                months.push(month.clone());
            }
            let t = text.entry(month).or_default();
            t.push_str(&serde_json::to_string(&a).map_err(|e| e.to_string())?);
            t.push('\n');
            done.push(a);
        }
        for m in months {
            self.append(&m, &text[&m])?;
        }
        Ok(done)
    }

    fn append(&mut self, month: &str, text: &str) -> Result<(), String> {
        let path = self.dir.join(&self.device).join(format!("{month}.jsonl"));
        let say = |e: std::io::Error| format!("{}: {e}", path.display());
        if self.open.as_ref().is_none_or(|o| o.0 != month) {
            std::fs::create_dir_all(path.parent().unwrap()).map_err(say)?;
            let mut f = OpenOptions::new().create(true).read(true).append(true).open(&path).map_err(say)?;
            let size = f.metadata().map_err(say)?.len();
            if size == 0 {
                let head = serde_json::json!({"umodo": "store/1", "device": self.device});
                f.write_all(format!("{head}\n").as_bytes()).map_err(say)?;
            } else {
                // If the power went while the last line was written, it ends here.
                let mut last = [0];
                f.seek(SeekFrom::End(-1)).and_then(|_| f.read_exact(&mut last)).map_err(say)?;
                if last != *b"\n" {
                    f.write_all(b"\n").map_err(say)?;
                }
            }
            self.open = Some((month.into(), f));
        }
        let f = &mut self.open.as_mut().unwrap().1;
        f.write_all(text.as_bytes()).and_then(|_| f.sync_data()).map_err(say)?;
        // Its own words needn't be read again, unless somebody else has written there.
        let m = f.metadata().map_err(say)?;
        self.read.insert(path.clone(), Read1 { size: m.len(), time: m.modified().ok() });
        Ok(())
    }
}

/// The end of a file from this byte on, or all of it if it isn't a longer version of what it was.
fn tail(p: &Path, from: u64) -> std::io::Result<(Vec<u8>, u64)> {
    let mut f = File::open(p)?;
    let mut from = from;
    if from > 0 {
        let mut last = [0];
        // The byte before must still be the end of a line.
        let same = f.seek(SeekFrom::Start(from - 1)).and_then(|_| f.read_exact(&mut last)).is_ok() && last == *b"\n" && f.metadata()?.len() >= from;
        if !same {
            from = 0;
        }
    }
    f.seek(SeekFrom::Start(from))?;
    let mut text = vec![];
    f.read_to_end(&mut text)?;
    Ok((text, from))
}

/// None: the first line.
fn read(line: &[u8]) -> Result<Option<Act>, String> {
    if let Ok(a) = serde_json::from_slice::<Act>(line) {
        // The first line has no time of an act, but `umodo`.
        return Ok(Some(a));
    }
    let v: serde_json::Value = serde_json::from_slice(line).map_err(|e| e.to_string())?;
    if v.get("umodo").is_some() { Ok(None) } else { serde_json::from_value::<Act>(v).map(Some).map_err(|e| e.to_string()) }
}
