//! What tracks are made of, as apps work with them, and the kinds of tracks that Umodo knows by itself. What a kind means is
//! written down in `formats/kinds.md`.

use super::track::Shape;
use crate::time::read_utc;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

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

    /// As it stands in its file.
    pub fn line(&self) -> String {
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

    pub fn read(line: &str) -> Option<Rec> {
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

/// How much was in each hour: how long each program was in front, how many keys were pressed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hour {
    pub t: i64,
    pub v: BTreeMap<String, f64>,
}

/// What everybody can know about a kind.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub name: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub shape: Shape,
    /// As UCUM writes it.
    pub unit: &'static str,
    /// The key of the value that says what it was, if the value has several.
    pub main: &'static str,
    /// Where it stands among the tracks: "Devices", "Health", "Apps".
    pub group: &'static str,
    pub about: &'static str,
}

const fn k(name: &'static str, title: &'static str, icon: &'static str, shape: Shape, unit: &'static str, main: &'static str, group: &'static str, about: &'static str) -> Known {
    Known { name, title, icon, shape, unit, main, group, about }
}

pub const KINDS: &[Known] = &[
    k("app.focus", "Programs", "app-window", Shape::State, "", "app", "Devices", "Which program was in front, the title of its window, and its document."),
    k("device.active", "At the device", "mouse-pointer-2", Shape::State, "", "", "Devices", "Whether somebody was there: the mouse or the keys were used in the last minutes."),
    k("input.activity", "Keys and clicks", "keyboard", Shape::Sample, "/min", "keys", "Devices", "How many keys and clicks there were in a minute. Never which ones."),
    k("web.page", "Web pages", "globe", Shape::State, "", "site", "Devices", "Which page was open in the browser."),
    k("media.play", "Music and films", "music", Shape::State, "", "title", "Devices", "What was playing."),
    k("body.weight", "Weight", "scale", Shape::Sample, "kg", "", "Health", "Weighed by hand, or by a scale."),
    k("body.steps", "Steps", "footprints", Shape::Sample, "{steps}", "", "Health", "How many steps in the time that a record lasts."),
    k("body.heart-rate", "Heart rate", "heart-pulse", Shape::Sample, "/min", "", "Health", "Beats per minute."),
    k("body.sleep", "Sleep", "moon", Shape::Span, "", "", "Health", "From falling asleep to waking up."),
    k("food.meal", "Meals", "utensils", Shape::Event, "", "name", "Health", "What was eaten, with what is in it."),
    k("training.battery", "Batteries", "dumbbell", Shape::Span, "", "routine", "Health", "A training, from its first set to its last."),
    k("training.set", "Sets", "repeat", Shape::Span, "", "exercise", "Health", "One set of an exercise: repetitions, weight, and the time between the first and the last."),
    k("tracker.project", "Projects", "folder-kanban", Shape::Span, "", "project", "Projects", "What a stretch of time was for, as somebody said by hand."),
];

pub fn known(kind: &str) -> Option<&'static Known> {
    KINDS.iter().find(|k| k.name == kind)
}
