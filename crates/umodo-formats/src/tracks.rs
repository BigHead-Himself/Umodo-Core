//! The tracks of a device: what a program notes down while it happens, a file per kind and month:
//! `tracks/<device>/<program>/<kind>/2026-12.jsonl`. How it is now is the last line of the newest file.

use crate::doc::Lines;
use crate::time::{self, Micros};
use crate::types::track::{Moment, Record, Shape, TrackHead};
use crate::{disk, json};
use serde_json::{Map, Value};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The tracks that one program notes on one device.
#[derive(Clone, Debug)]
pub struct Tracks {
    folder: PathBuf,
    device: String,
    program: String,
    /// What the first line of a new file says about where the records come from.
    pub source: Map<String, Value>,
}

/// What this device is called as long as Umodo's core has given it no name: the computer's own, in small letters.
pub fn device() -> String {
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).or_else(|_| std::fs::read_to_string("/etc/hostname")).unwrap_or_default();
    let name: String = name.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' }).collect();
    if name.is_empty() { "this-device".into() } else { name }
}

impl Tracks {
    /// `folder`: the one called `tracks`.
    pub fn new(folder: &Path, device: &str, program: &str) -> Tracks {
        let source = [("app".to_string(), Value::from(program))].into_iter().collect();
        Tracks { folder: folder.into(), device: device.into(), program: program.into(), source }
    }

    fn place(&self, kind: &str) -> PathBuf {
        self.folder.join(&self.device).join(&self.program).join(kind.split('/').next().unwrap_or(kind))
    }

    /// Notes a record down. `kind`: what its value is, with the version of its meaning: "app.focus/1".
    pub fn add(&self, kind: &str, shape: Shape, r: &Record) -> Result<(), String> {
        let t = r.t.micros().unwrap_or_else(time::now);
        let (year, month, _) = time::civil(t.div_euclid(86_400_000_000));
        let at = self.place(kind).join(format!("{year:04}-{month:02}.jsonl"));
        let mut text = String::new();
        if !at.exists() {
            let name = kind.split('/').next().unwrap_or(kind);
            let head = TrackHead {
                track: Some(format!("{}/{}/{name}", self.device, self.program)),
                kind: Some(kind.into()),
                shape: Some(shape),
                source: self.source.clone(),
                ..TrackHead::default()
            };
            text = Lines::<TrackHead>::new(head, vec![]).text();
        }
        text.push_str(&json::line(&serde_json::to_value(r).map_err(|e| e.to_string())?));
        disk::append(&at, &text)
    }

    /// The files of a kind, the oldest first.
    fn files(&self, kind: &str) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = std::fs::read_dir(self.place(kind))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .collect();
        all.sort();
        all
    }

    /// The last record: for a state, how it is now.
    pub fn last(&self, kind: &str) -> Option<Record> {
        self.files(kind).iter().rev().find_map(|p| last_in(p))
    }

    /// The records from one time up to another, in the order in which they were noted. Of a state also the one that held at the
    /// beginning.
    pub fn between(&self, kind: &str, from: Micros, to: Micros) -> Vec<Record> {
        let mut out: Vec<Record> = vec![];
        let month = |t: Micros| {
            let (y, m, _) = time::civil(t.div_euclid(86_400_000_000));
            format!("{y:04}-{m:02}")
        };
        let (first, last) = (month(from), month(to));
        let mut held = None;
        for p in self.files(kind).iter().rev() {
            let name = p.file_stem().and_then(|n| n.to_str()).unwrap_or_default();
            if name > last.as_str() {
                continue;
            }
            let Ok(track) = Lines::<TrackHead>::load(p) else { continue };
            let state = track.head().shape == Some(Shape::State);
            let mut here = vec![];
            for (_, r) in track.good() {
                match r.t.micros() {
                    Some(t) if t < from => {
                        if state && held.as_ref().is_none_or(|(at, _)| *at <= t) {
                            held = Some((t, r));
                        }
                    }
                    Some(t) if t <= to => here.push(r),
                    _ => {}
                }
            }
            here.append(&mut out);
            out = here;
            if name < first.as_str() || !state || held.is_some() {
                break;
            }
        }
        held.map(|h| h.1).into_iter().chain(out).collect()
    }
}

fn last_in(p: &Path) -> Option<Record> {
    let mut f = File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    let mut take = 1 << 16;
    loop {
        let from = len.saturating_sub(take);
        let mut b = vec![];
        f.seek(SeekFrom::Start(from)).ok()?;
        f.read_to_end(&mut b).ok()?;
        let text = String::from_utf8_lossy(&b);
        // Without the first piece, unless it is the first line, which describes the file.
        let found = text.lines().skip(1).filter_map(|l| serde_json::from_str::<Record>(l).ok()).last();
        if found.is_some() || from == 0 {
            return found;
        }
        take *= 16;
    }
}

/// A record of now.
pub fn now(v: Value) -> Record {
    Record { t: Moment::Micros(time::now()), v: Some(v), ..Record::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_a_program_notes_down() {
        let d = std::env::temp_dir().join(format!("umodo-tracks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut t = Tracks::new(&d, "pc-main", "drawdoo");
        t.source.insert("version".into(), "1.2.0".into());
        assert!(t.last("draw.view/1").is_none());
        let at = |s: &str| time::read_utc(s).unwrap();
        let say = |s: &str, v: Value| t.add("draw.view/1", Shape::State, &Record { t: Moment::Micros(at(s)), v: Some(v), ..Record::default() }).unwrap();
        say("2026-10-30T10:00:00Z", json!(1));
        say("2026-12-26T10:00:00Z", json!(2));
        say("2026-12-26T11:00:00Z", json!(3));
        say("2027-01-01T00:00:00Z", Value::Null);
        let text = std::fs::read_to_string(d.join("pc-main/drawdoo/draw.view/2026-12.jsonl")).unwrap();
        let first = text.lines().next().unwrap();
        assert_eq!(
            first,
            r#"{"umodo":"track/1","track":"pc-main/drawdoo/draw.view","kind":"draw.view/1","shape":"state","source":{"app":"drawdoo","version":"1.2.0"}}"#
        );
        assert_eq!(text.lines().count(), 3);
        // Nothing is a value too: it ended.
        assert_eq!(t.last("draw.view").unwrap().t.micros(), Some(at("2027-01-01T00:00:00Z")));
        let values = |a: &str, b: &str| t.between("draw.view", at(a), at(b)).into_iter().map(|r| r.v.unwrap_or_default()).collect::<Vec<_>>();
        assert_eq!(values("2026-12-26T10:30:00Z", "2026-12-26T12:00:00Z"), [json!(2), json!(3)]);
        assert_eq!(values("2026-12-26T10:30:00Z", "2026-12-26T10:40:00Z"), [json!(2)]);
        assert_eq!(values("2026-12-01T00:00:00Z", "2027-02-01T00:00:00Z"), [json!(1), json!(2), json!(3), Value::Null]);
        assert_eq!(values("2026-01-01T00:00:00Z", "2026-11-01T00:00:00Z"), [json!(1)]);
        // A line that a crash cut short is passed over, and so is one that is longer than what is read at first.
        let p = d.join("pc-main/drawdoo/draw.view/2027-01.jsonl");
        let long = "x".repeat(200_000);
        say("2027-01-02T00:00:00Z", json!(long));
        std::fs::write(&p, std::fs::read_to_string(&p).unwrap() + "{\"t\":17").unwrap();
        assert_eq!(t.last("draw.view").unwrap().v, Some(json!(long)));
        say("2027-01-03T00:00:00Z", json!(5));
        assert_eq!(t.last("draw.view").unwrap().v, Some(json!(5)));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
