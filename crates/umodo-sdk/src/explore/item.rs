//! Items and their infos.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use std::hash::{DefaultHasher, Hash, Hasher};
use umodo_formats::formula;
use umodo_formats::infos::InfoPath;
use umodo_formats::time::Now;
use umodo_formats::types::info::{InfoLook, Place};
use umodo_formats::value::Value;

/// One thing that is shown: a file, a hotkey, a meal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: String,
    /// "hotkey"
    #[serde(skip_serializing_if = "usual")]
    pub kind: String,
    #[serde(skip_serializing_if = "usual")]
    pub title: String,
    #[serde(skip_serializing_if = "usual")]
    pub icon: String,
    #[serde(skip_serializing_if = "usual")]
    pub hue: Option<f32>,
    /// The folder it is in: "Blender/Dopesheet".
    #[serde(skip_serializing_if = "usual")]
    pub at: String,
    #[serde(skip_serializing_if = "usual")]
    pub folder: bool,
    #[serde(skip_serializing_if = "usual")]
    pub infos: Map<String, Json>,
    /// A picture file that stands for it.
    #[serde(skip_serializing_if = "usual")]
    pub picture: Option<String>,
    /// Off, or not there any more.
    #[serde(skip_serializing_if = "usual")]
    pub dim: bool,
}

fn usual<T: Default + PartialEq>(x: &T) -> bool {
    *x == T::default()
}

/// A thing for formulas.
pub struct Of<'a>(pub &'a Item);

impl formula::Infos for Of<'_> {
    fn get(&self, p: &InfoPath) -> Vec<Value> {
        match self.0.get(&p.to_string()) {
            Json::Null => vec![],
            Json::Array(a) => a.iter().map(|x| Value::read(x, None)).collect(),
            j => vec![Value::read(&j, None)],
        }
    }
}

/// What a formula gives for a thing.
pub fn worked_out(i: &Item, f: &str) -> Json {
    let Ok(f) = formula::parse(f.trim()) else { return Json::Null };
    f.run(&Of(i), &Now::here()).value().map_or(Json::Null, |v| v.write())
}

impl Item {
    /// Another number if anything of it is different.
    pub(crate) fn mark(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (&self.id, &self.kind, &self.title, &self.icon, self.hue.map(f32::to_bits), &self.at, self.folder, &self.picture, self.dim).hash(&mut h);
        for (k, v) in &self.infos {
            (k, v).hash(&mut h);
        }
        h.finish()
    }
    pub fn new(kind: &str, id: impl Into<String>, title: impl Into<String>, icon: &str) -> Item {
        Item { id: id.into(), kind: kind.into(), title: title.into(), icon: icon.into(), ..Default::default() }
    }
    pub fn at(mut self, folder: impl Into<String>) -> Self {
        self.at = folder.into();
        self
    }
    pub fn hue(mut self, h: f32) -> Self {
        self.hue = Some(h);
        self
    }
    pub fn dim(mut self, d: bool) -> Self {
        self.dim = d;
        self
    }
    pub fn picture(mut self, p: impl Into<String>) -> Self {
        self.picture = Some(p.into());
        self
    }
    /// Empty texts, lists and null are no infos.
    pub fn info(mut self, key: &str, v: impl Into<Json>) -> Self {
        let v = v.into();
        let empty = match &v {
            Json::Null => true,
            Json::String(s) => s.is_empty(),
            Json::Array(a) => a.is_empty(),
            _ => false,
        };
        if !empty {
            self.infos.insert(key.into(), v);
        }
        self
    }

    /// An info by its name; its title, its kind and its folder are infos too.
    pub fn get(&self, key: &str) -> Json {
        match key {
            "title" | "name" => Json::String(self.title.clone()),
            "kind" | "type" if !self.infos.contains_key(key) => Json::String(self.kind.clone()),
            "folder" | "path" if !self.infos.contains_key(key) => Json::String(self.at.clone()),
            _ => match (self.infos.get(key), key.strip_prefix('=')) {
                (Some(v), _) => v.clone(),
                // Worked out from the others.
                (None, Some(f)) => worked_out(self, f),
                _ => Json::Null,
            },
        }
    }
    pub fn text(&self, key: &str) -> &str {
        self.infos.get(key).and_then(Json::as_str).unwrap_or("")
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        match self.get(key) {
            Json::Null => None,
            j => Value::read(&j, None).summand(),
        }
    }
    pub fn list(&self, key: &str) -> Vec<String> {
        match self.infos.get(key) {
            Some(Json::Array(a)) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
            Some(Json::String(s)) if !s.is_empty() => vec![s.clone()],
            _ => vec![],
        }
    }
    pub fn flag(&self, key: &str) -> bool {
        self.infos.get(key).and_then(Json::as_bool).unwrap_or(false)
    }
}

/// How an info is shown and changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shown {
    #[default]
    Text,
    Code,
    Number(String),
    Size,
    Stars,
    Tags,
    Flag,
    /// A moment.
    Time,
    Duration,
    /// Keys of a hotkey.
    Keys,
    Color,
    /// A part of 1.
    Progress,
    /// One of a few values: what is stored, how it is called, its icon and its color.
    Choice(Vec<(String, String, String, Option<f32>)>),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InfoKind {
    pub name: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    pub shown: Shown,
    /// How wide its column is at first.
    pub wide: f32,
    /// It can be changed right here.
    pub edit: bool,
    /// The Filters section offers its values.
    pub filter: bool,
    /// Shown from the start.
    pub seen: bool,
    /// Who made it: an app, a plugin, or "You". Empty: it comes with Umodo.
    pub from: String,
    /// When it was changed last, in microseconds. 0: that isn't known.
    pub changed: i64,
    /// Where it stands beside the name of a thing, if it has no column of its own.
    pub place: Option<Place>,
    /// How its values look in a table, if not as usual.
    pub look: Option<InfoLook>,
    /// So many letters of it are shown.
    pub longest: Option<u32>,
}

impl InfoKind {
    pub fn new(name: &str, title: &str, icon: &str, shown: Shown) -> InfoKind {
        let wide = match &shown {
            Shown::Text | Shown::Code => 160.0,
            Shown::Tags => 150.0,
            Shown::Keys | Shown::Time => 130.0,
            Shown::Stars => 86.0,
            Shown::Choice(_) => 110.0,
            Shown::Progress => 100.0,
            _ => 80.0,
        };
        InfoKind { name: name.into(), title: title.into(), icon: icon.into(), shown, wide, seen: true, ..Default::default() }
    }
    pub fn text(name: &str, title: &str, icon: &str) -> InfoKind {
        InfoKind::new(name, title, icon, Shown::Text)
    }
    /// `all`: value, title, icon and hue.
    pub fn choice(name: &str, title: &str, icon: &str, all: &[(&str, &str, &str, f32)]) -> InfoKind {
        let l = all.iter().map(|c| (c.0.into(), c.1.into(), c.2.into(), (c.3 >= 0.0).then_some(c.3))).collect();
        InfoKind { filter: true, ..InfoKind::new(name, title, icon, Shown::Choice(l)) }
    }
    pub fn tags() -> InfoKind {
        InfoKind { edit: true, ..InfoKind::new("tags", "Tags", "tag", Shown::Tags) }
    }
    pub fn stars() -> InfoKind {
        InfoKind { edit: true, filter: true, ..InfoKind::new("rating", "Rating", "star", Shown::Stars) }
    }
    pub fn about(mut self, s: &str) -> Self {
        self.about = s.into();
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.wide = w;
        self
    }
    pub fn edit(mut self) -> Self {
        self.edit = true;
        self
    }
    pub fn filter(mut self) -> Self {
        self.filter = true;
        self
    }
    pub fn from(mut self, s: &str) -> Self {
        self.from = s.into();
        self
    }
    /// Not shown until it is asked for.
    pub fn unseen(mut self) -> Self {
        self.seen = false;
        self
    }

    /// A value as people read it.
    pub fn say(&self, v: &Json, now: &Now) -> String {
        match (&self.shown, v) {
            (_, Json::Null) => String::new(),
            (_, Json::Array(a)) => a.iter().map(|x| self.say(x, now)).collect::<Vec<_>>().join(", "),
            (Shown::Choice(l), Json::String(s)) => l.iter().find(|c| c.0 == *s).map_or_else(|| s.clone(), |c| c.1.clone()),
            (Shown::Flag, Json::Bool(b)) => if *b { "Yes" } else { "No" }.into(),
            (Shown::Number(u), Json::Number(n)) => {
                let n = umodo_formats::words::number(n.as_f64().unwrap_or(0.0), 0.01);
                if u.is_empty() { n } else { format!("{n} {u}") }
            }
            (Shown::Size, Json::Number(n)) => umodo_formats::value::size_text(n.as_f64().unwrap_or(0.0)),
            (Shown::Duration, Json::Number(n)) => umodo_formats::words::duration(n.as_f64().unwrap_or(0.0) * 1e6),
            (Shown::Progress, Json::Number(n)) => format!("{:.0} %", n.as_f64().unwrap_or(0.0) * 100.0),
            (Shown::Time, _) => say_time(v, now),
            (_, Json::String(s)) => s.clone(),
            _ => Value::read(v, None).say(),
        }
    }
}

/// A moment, as short as it can be: "14:30" today, "Yesterday 14:30", "Nov 12", "Nov 12, 2024".
pub fn say_time(v: &Json, now: &Now) -> String {
    let Some(us) = local_us(v, now) else { return Value::read(v, None).say() };
    const DAY: f64 = 86400e6;
    let today = (local_now(now) / DAY).floor() as i64;
    let day = (us / DAY).floor() as i64;
    let timeless = us.rem_euclid(DAY) < 1.0;
    let hour = umodo_formats::words::hour(us, false);
    let (y, m, d) = umodo_formats::words::civil(day);
    let (ny, _, _) = umodo_formats::words::civil(today);
    let date = if y == ny { format!("{} {d}", umodo_formats::words::MONTHS[m as usize - 1]) } else { format!("{} {d}, {y}", umodo_formats::words::MONTHS[m as usize - 1]) };
    match today - day {
        0 if timeless => "Today".into(),
        0 => hour,
        1 if timeless => "Yesterday".into(),
        1 => format!("Yesterday {hour}"),
        -1 if timeless => "Tomorrow".into(),
        -1 => format!("Tomorrow {hour}"),
        2..=300 if !timeless && today - day < 7 => format!("{} {hour}", umodo_formats::words::WEEKDAYS[umodo_formats::words::weekday(day)]),
        _ => date,
    }
}

/// What a group of times is called: "Today", "Mon, Nov 16", "Last week", "October". None: what it says is good enough.
pub fn say_step(by: &umodo_formats::arrange::By, v: &Value, now: &Now) -> Option<String> {
    use umodo_formats::words::{MONTHS, WEEKDAYS, civil, weekday};
    use umodo_formats::{arrange::Step, time::Unit};
    let Some(Step::Time(1, unit)) = by.step else { return None };
    const DAY: f64 = 86400e6;
    let day = (wall(v.span(&now.zone)?.from, now) / DAY).floor() as i64;
    let today = (local_now(now) / DAY).floor() as i64;
    let ((y, m, d), this) = (civil(day), civil(today).0);
    let month = |m: u32| MONTHS[m as usize - 1];
    let year = |s: &str| if y == this { String::new() } else { format!("{s} {y}") };
    Some(match unit {
        Unit::Day => match today - day {
            0 => "Today".into(),
            1 => "Yesterday".into(),
            -1 => "Tomorrow".into(),
            _ => format!("{}, {} {d}{}", WEEKDAYS[weekday(day)], month(m), year(",")),
        },
        Unit::Week => match today - day {
            0..7 => "This week".into(),
            7..14 => "Last week".into(),
            -7..0 => "Next week".into(),
            _ => {
                let (_, n, e) = civil(day + 6);
                format!("{} {d} to {}{e}{}", month(m), if n == m { String::new() } else { format!("{} ", month(n)) }, year(","))
            }
        },
        Unit::Month => format!("{}{}", ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][m as usize - 1], year("")),
        _ => return None,
    })
}

/// A moment by the clock on the wall, in microseconds since 1970, as graphs want it.
pub fn local_us(v: &Json, now: &Now) -> Option<f64> {
    let span = Value::read(v, None).span(&now.zone)?;
    Some(wall(span.from, now))
}

pub fn local_now(now: &Now) -> f64 {
    wall(now.at, now)
}

/// By the clock on the wall.
pub fn wall(at: i64, now: &Now) -> f64 {
    let d = Now { at, ..now.clone() }.local();
    let day = umodo_formats::words::days(d.year() as i64, d.month() as u32, d.day() as u32);
    day as f64 * 86400e6 + (d.hour() as f64 * 3600.0 + d.minute() as f64 * 60.0 + d.second() as f64) * 1e6 + d.subsec_nanosecond() as f64 / 1e3
}

/// What kinds of items there are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kind {
    pub name: String,
    pub title: String,
    pub icon: String,
    /// "Disk", "Umodo", "Time"
    pub group: String,
}

impl Kind {
    pub fn new(name: &str, title: &str, icon: &str, group: &str) -> Kind {
        Kind { name: name.into(), title: title.into(), icon: icon.into(), group: group.into() }
    }
}

/// A folder in one of the trees.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fold {
    pub path: String,
    pub title: String,
    pub icon: String,
    pub hue: Option<f32>,
    /// How many items are in it and below it.
    pub count: Option<usize>,
    /// It has folders in it.
    pub deeper: bool,
}
