//! Charts of what was found: what each mark stands for, and what a click on it does. What a chart needs is worked out once,
//! and kept until something else is shown.

use crate::explorer::{Did, Explorer};
use umodo_sdk::explore::{InfoKind, Item, Shown, local_now, local_us};
use crate::options::Opts;
use crate::source::{Bond, Tree, plain};
use crate::table::sum_up;
use crate::views::{ALL, is_number};
use crate::want::Want;
use egui::{Color32, Rect, Response, ScrollArea, Sense, Ui, pos2, vec2};
use metalcore::graph::{self, Bubble, Bubbles, Counts, Form, Graph, Heat, Names, Node, Nodes, Ranges, Rings, Series, Share, Tie, Treemap, Weeks};
use metalcore::theme::mix;
use metalcore::{Btn, Theme, Tips, flow};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use umodo_formats::time::Now;
use umodo_formats::types::info::{View, ViewKind};
use umodo_host::{Cx, How};

const DAY: f64 = 86400e6;

/// "avg rating" is the average of the ratings; "rating" is as the option "Sum up by" says.
fn how_of(s: &str) -> (&str, &str) {
    match s.split_once(' ') {
        Some((h @ ("avg" | "sum" | "max" | "min" | "last"), k)) => (h, k),
        _ => ("", s),
    }
}

/// A number that marks show: an info, and how several of them become one.
#[derive(Clone)]
struct Num {
    name: String,
    how: String,
    kind: Option<InfoKind>,
    now: Now,
}

impl Num {
    fn new(e: &Explorer, name: &str, o: &Opts, now: &Now) -> Num {
        let (how, name) = how_of(name);
        let kind = if name == "count" { None } else { Some(e.source.infos(&e.ask.kind).into_iter().find(|k| k.name == name).unwrap_or_else(|| e.info_named(name))) };
        let how = if name == "count" { "sum".into() } else if how.is_empty() { Some(o.word("sum")).filter(|s| !s.is_empty()).unwrap_or("sum".into()) } else { how.into() };
        Num { name: name.into(), how, kind, now: now.clone() }
    }

    /// What one thing adds to it.
    fn read(&self, i: &Item) -> Option<f64> {
        match &self.kind {
            None => Some(1.0),
            Some(k) if k.shown == Shown::Time => local_us(&i.get(&self.name), &self.now),
            _ => i.number(&self.name),
        }
    }

    fn sum(&self, l: &[Item], of: &[usize]) -> Option<f64> {
        sum_up(&self.how, &of.iter().filter_map(|n| self.read(&l[*n])).collect::<Vec<_>>())
    }

    /// Things without it count as nothing, instead of not being known.
    fn adds(&self) -> bool {
        matches!(self.how.as_str(), "sum" | "count")
    }

    /// What its numbers are made of, for the marks of an axis.
    fn counts(&self) -> Counts {
        match &self.kind {
            Some(k) if self.how != "count" => match k.shown { Shown::Size => Counts::Bytes, Shown::Duration => Counts::Seconds, Shown::Time => Counts::Moments, _ => Counts::Things },
            _ => Counts::Whole,
        }
    }

    /// Whether a number alone doesn't say enough.
    fn has_unit(&self) -> bool {
        self.how != "count" && self.kind.as_ref().is_some_and(|k| match &k.shown { Shown::Number(u) => !u.is_empty(), s => matches!(s, Shown::Size | Shown::Duration | Shown::Progress | Shown::Time) })
    }

    fn title(&self) -> String {
        match &self.kind {
            None => "How many".into(),
            Some(k) => match crate::options::SUMS.iter().find(|s| s.0 == self.how && s.0 != "sum") { Some(s) => format!("{} ({})", k.title, s.2.to_lowercase()), None => k.title.clone() },
        }
    }

    /// What somebody typed for it: "1 MB", "5 min", "80 %".
    fn typed(&self, s: &str) -> Option<f64> {
        use umodo_formats::{time::read_duration, value::read_size};
        match self.kind.as_ref().filter(|_| self.how != "count").map(|k| &k.shown) {
            Some(Shown::Size) => read_size(&s.replace(',', ".")).map(|x| x.0),
            Some(Shown::Duration) => read_duration(s).map(|x| x.0 as f64 / 1e6),
            Some(Shown::Progress) => metalcore::number::read(s).map(|v| v / 100.0),
            _ => None,
        }
        .or_else(|| metalcore::number::read(s))
    }

    fn say(&self, v: f64) -> String {
        let few = |v: f64| metalcore::number::write((v * 100.0).round() / 100.0, 0.01);
        match &self.kind {
            Some(k) if self.how != "count" => match &k.shown {
                Shown::Time => graph::moment(v),
                Shown::Size | Shown::Duration | Shown::Progress => k.say(&json!(v), &self.now),
                Shown::Number(u) if !u.is_empty() => format!("{} {u}", few(v)),
                _ => few(v),
            },
            _ => few(v),
        }
    }
}

/// How much time one point stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Per { Hour, Day, Week, Month, Quarter, Year }

impl Per {
    fn read(s: &str) -> Option<Per> {
        Some(match s { "hour" => Per::Hour, "day" => Per::Day, "week" => Per::Week, "month" => Per::Month, "quarter" => Per::Quarter, "year" => Per::Year, _ => return None })
    }

    /// One that makes neither too many nor too few points out of so many days. `most`: for so many there is room.
    fn fit(days: f64, most: f64) -> Per {
        [(Per::Hour, 2.0, 24.0), (Per::Day, 92.0, 1.0), (Per::Week, 800.0, 1.0 / 7.0), (Per::Month, 4000.0, 1.0 / 30.4)].into_iter().find(|p| days <= p.1 && days * p.2 <= most).map_or(Per::Year, |p| p.0)
    }

    /// When the stretch begins that a moment is in.
    fn start(self, us: f64) -> f64 {
        let d = (us / DAY).floor() as i64;
        let (y, m, _) = graph::civil(d);
        (match self {
            Per::Hour => return (us / 3600e6).floor() * 3600e6,
            Per::Day => d,
            Per::Week => d - graph::weekday(d) as i64,
            Per::Month => graph::days(y, m, 1),
            Per::Quarter => graph::days(y, (m - 1) / 3 * 3 + 1, 1),
            Per::Year => graph::days(y, 1, 1),
        }) as f64 * DAY
    }

    /// When the next one begins.
    fn next(self, start: f64) -> f64 {
        match self { Per::Hour => start + 3600e6, Per::Day => start + DAY, Per::Week => start + 7.0 * DAY, Per::Month => self.start(start + 32.0 * DAY), Per::Quarter => self.start(start + 95.0 * DAY), Per::Year => self.start(start + 367.0 * DAY) }
    }

    fn say(self, us: f64) -> String {
        let (y, m, d) = graph::civil((us / DAY).floor() as i64);
        let month = graph::MONTHS[m as usize - 1];
        match self { Per::Hour => graph::hour(us, false), Per::Day | Per::Week => format!("{month} {d}"), Per::Month => format!("{month} {y}"), Per::Quarter => format!("Q{} {y}", (m + 2) / 3), Per::Year => y.to_string() }
    }

    /// All that is in it, as a filter.
    fn want(self, start: f64) -> Want {
        let to = self.next(start);
        if self == Per::Hour { Want::between(Some(wall_text(start)), Some(wall_text(to - 60e6))) } else { Want::between(Some(wall_text(start)[..10].into()), Some(wall_text(to - DAY)[..10].into())) }
    }
}

/// Where stretches of numbers begin, so that there are few enough of them. The last one is the end of the last stretch.
fn bins(v: &[f64]) -> Vec<f64> {
    let (a, b) = v.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    if a > 0.0 && b / a > 1000.0 {
        // Very different ones: each stretch goes ten times as far as the one before it.
        let (a, b) = (a.log10().floor() as i32, b.log10().floor() as i32 + 1);
        return (a..=b).map(|k| 10f64.powi(k)).collect();
    }
    let step = graph::nice((b - a).max(1e-9) / 12.0);
    let from = (a / step).floor();
    let n = ((b / step).floor() - from) as i32 + 1;
    (0..=n).map(|k| (from + k as f64) * step).collect()
}

/// Hues for so many things, starting from the ones that they would have: none is too close to another.
fn distinct(l: &mut [f32]) {
    let far = (150.0 / l.len().max(1) as f32).min(24.0);
    for i in 1..l.len() {
        for _ in 0..24 {
            let near = |h: f32| l[..i].iter().any(|o| { let d = (o - h).rem_euclid(360.0); d.min(360.0 - d) < far });
            if !near(l[i]) {
                break;
            }
            l[i] = (l[i] + 31.0) % 360.0;
        }
    }
}

/// What decides the color of the marks.
#[derive(Default)]
struct Paint {
    k: Option<InfoKind>,
    /// What each color stands for.
    names: Vec<(String, Color32)>,
    ends: (f64, f64),
}

impl Paint {
    fn new(e: &Explorer, name: Option<&str>, l: &[Item], t: &Theme, now: &Now) -> Paint {
        let Some(k) = name.map(|n| e.source.infos(&e.ask.kind).into_iter().find(|k| k.name == n).unwrap_or_else(|| e.info_named(n))) else { return Paint::default() };
        if is_number(&k) || k.shown == Shown::Time {
            let v: Vec<f64> = l.iter().filter_map(|i| if k.shown == Shown::Time { local_us(&i.get(&k.name), now) } else { i.number(&k.name) }).collect();
            let ends = v.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            let mut p = Paint { k: Some(k), ends, names: vec![] };
            if ends.0 <= ends.1 {
                let say = |v: f64| if p.k.as_ref().unwrap().shown == Shown::Time { graph::moment(v)[4..].split(',').next().unwrap_or("").to_string() } else { p.k.as_ref().unwrap().say(&json!((v * 100.0).round() / 100.0), now) };
                p.names = (0..if ends.0 == ends.1 { 1 } else { 5 }).map(|n| ends.0 + (ends.1 - ends.0) * n as f64 / 4.0).map(|v| (say(v), p.shade(v, t))).collect();
            }
            return p;
        }
        let mut count: Vec<(Json, usize)> = vec![];
        let mut at: HashMap<String, usize> = HashMap::new();
        for i in l {
            let j = keys(i, &k.name).swap_remove(0);
            let n = *at.entry(plain(&j)).or_insert_with(|| { count.push((j, 0)); count.len() - 1 });
            count[n].1 += 1;
        }
        match &k.shown {
            Shown::Choice(c) => count.sort_by_key(|s| c.iter().position(|c| c.0 == plain(&s.0)).unwrap_or(usize::MAX)),
            _ => count.sort_by(|a, b| b.1.cmp(&a.1)),
        }
        let own: Vec<Option<f32>> = count.iter().map(|c| e.hue_by(&k, &c.0)).collect();
        let mut hues: Vec<f32> = own.iter().map(|h| h.unwrap_or(0.0)).collect();
        if !matches!(k.shown, Shown::Choice(_)) {
            distinct(&mut hues);
        }
        let names = count.iter().zip(own.iter().zip(&hues)).map(|((j, _), (own, h))| (named(&k, j, now), if own.is_some() { t.hue(*h) } else { mix(t.c.main, t.c.muted, 0.6) })).collect();
        Paint { k: Some(k), names, ends: (0.0, 0.0) }
    }

    fn is_scale(&self) -> bool {
        self.ends != (0.0, 0.0)
    }

    /// From one color to another one. If some are below zero and others above, both have their own.
    fn shade(&self, v: f64, t: &Theme) -> Color32 {
        let (a, b) = self.ends;
        if a < 0.0 && b > 0.0 {
            let far = (v.abs() / a.abs().max(b)) as f32;
            return mix(mix(t.c.main, t.c.muted, 0.4), t.hue(if v < 0.0 { 0.0 } else { 140.0 }), far.sqrt());
        }
        let p = if b > a { ((v - a) / (b - a)) as f32 } else { 1.0 };
        mix(t.hue(215.0), t.hue(35.0), p)
    }

    /// The color of a thing, and which name it stands for.
    fn of(&self, e: &Explorer, i: &Item, t: &Theme, now: &Now) -> (Color32, usize) {
        let Some(k) = &self.k else { return (t.hue(i.hue.or_else(|| Some(crate::views::hue_of(&i.kind)).filter(|_| !i.kind.is_empty())).unwrap_or(210.0)), 0) };
        let _ = e;
        if self.is_scale() {
            let v = if k.shown == Shown::Time { local_us(&i.get(&k.name), now) } else { i.number(&k.name) };
            return v.map_or((mix(t.c.main, t.c.muted, 0.5), 0), |v| (self.shade(v, t), 0));
        }
        let s = named(k, &keys(i, &k.name).swap_remove(0), now);
        self.names.iter().position(|n| n.0 == s).map_or((t.c.muted, 0), |n| (self.names[n].1, n))
    }
}

/// The values that a thing has: several, if it is a list.
fn keys(i: &Item, info: &str) -> Vec<Json> {
    match i.get(info) {
        Json::Array(a) if a.is_empty() => vec![Json::Null],
        Json::Array(a) => a,
        j => vec![j],
    }
}

fn named(k: &InfoKind, j: &Json, now: &Now) -> String {
    let s = k.say(j, now);
    if j.is_null() || s.is_empty() { "None".into() } else { s }
}

/// How bars or lines are drawn. `parts`: there is one for each value of another info. `adds`: together they make up a whole.
fn form_of(o: &Opts, bars: bool, parts: bool, adds: bool) -> Form {
    match (bars, o.word("together").as_str()) {
        (true, "pile" | "shares") => Form::Pile,
        (true, "side") => Form::Bars,
        // Parts of a whole are on top of each other, unless their sum says nothing.
        (true, _) => if parts && adds { Form::Pile } else { Form::Bars },
        (_, "pile" | "shares") => Form::Stack,
        _ if o.is("form", "steps") => Form::Steps,
        _ if o.on("area") => Form::Area,
        _ => Form::Line,
    }
}

/// A place on the axis of a line or bar chart.
struct Spot {
    at: f64,
    want: Want,
}

struct Lines {
    x: String,
    x_title: String,
    split: Option<(String, Vec<Want>)>,
    series: Vec<Series>,
    nums: Vec<Num>,
    names: Vec<String>,
    spots: Vec<Spot>,
    /// The things of each series, by their places.
    cells: Vec<BTreeMap<usize, Vec<usize>>>,
    time: bool,
    mean: Option<f64>,
}

struct Dots {
    all: Vec<Bubble>,
    of: Vec<usize>,
    class: Vec<usize>,
    x: Num,
    y: Num,
    size: Option<Num>,
    paint: Paint,
}

/// A part of a whole: a group, or a thing.
#[derive(Default)]
struct Cut {
    name: String,
    value: f64,
    color: Color32,
    class: Option<usize>,
    items: Vec<usize>,
    parts: Vec<Cut>,
}

struct Fields {
    columns: Vec<String>,
    rows: Vec<String>,
    cells: HashMap<(usize, usize), (Option<f64>, Vec<usize>)>,
    wants: (Vec<Want>, Vec<Want>),
    infos: (String, String),
    /// The fields are days.
    weeks: Option<(Weeks, i64, i64)>,
    y: Num,
    middle: f64,
}

/// A dot that is none of the things, but holds some of them together.
#[derive(Clone, Debug, PartialEq)]
enum Hub {
    /// Its path.
    Folder(String),
    Tag(String),
}

struct Net {
    nodes: Vec<Node>,
    /// The things that each dot stands for.
    of: Vec<Vec<usize>>,
    hubs: Vec<Option<Hub>>,
    class: Vec<usize>,
    links: Vec<(usize, usize, Tie)>,
    paint: Paint,
}

#[derive(Default)]
enum What {
    #[default]
    Nothing,
    /// It can't be drawn: why, and what would help.
    Wrong(&'static str, &'static str),
    Lines(Lines),
    Bubbles(Dots),
    Parts(Vec<Cut>, Num, Paint),
    Heat(Fields),
    Nodes(Net),
}

#[derive(Clone, PartialEq)]
struct Key {
    finds: u64,
    view: View,
    kind: ViewKind,
    tab: usize,
    colors: [Color32; 2],
    around: String,
    wide: usize,
}

/// A chart, ready to be drawn.
#[derive(Default)]
pub(crate) struct Made {
    key: Option<Key>,
    items: Vec<Item>,
    ids: HashMap<String, usize>,
    what: What,
}

impl Explorer {
    /// A chart, and the same things as a table below it if somebody wants that.
    pub(crate) fn graph(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, kind: ViewKind) {
        let o = self.opts();
        if !o.on("below") {
            self.chart(ui, cx, t, now, &kind);
            return;
        }
        let all = ui.available_rect_before_wrap();
        let id = ui.scope_id().with("below");
        let part = ui.data(|d| d.get_temp::<f32>(id)).or(o.value("below-part").map(|p| p as f32)).unwrap_or(0.6);
        let high = (all.height() * part).clamp(80.0, (all.height() - 80.0).max(80.0)).floor();
        let top = Rect::from_min_size(all.min, vec2(all.width(), high));
        flow::within(ui, top, "chart", |ui| self.chart(ui, cx, t, now, &kind));
        let below = Rect::from_min_max(pos2(all.min.x, top.max.y + 7.0), all.max);
        flow::within(ui, below, "table", |ui| self.table(ui, cx, t, now));
        ui.allocate_rect(all, Sense::hover());
        let edge = flow::lower_edge(ui, id.with("edge"), top.expand2(vec2(0.0, 3.0)));
        if edge.dragged() && let Some(p) = edge.interact_pointer_pos() {
            ui.data_mut(|d| d.insert_temp(id, ((p.y - all.min.y) / all.height()).clamp(0.12, 0.88)));
        }
        if edge.drag_stopped() {
            ui.data_mut(|d| d.remove::<f32>(id));
            self.set_option("below-part", json!((part * 1000.0).round() / 1000.0));
        }
        edge.tip("Drag it to give one of them more room");
    }

    /// The infos that a chart has along its axes, also those that nobody has chosen: what it is as long as it says "Auto".
    pub(crate) fn chart_axes(&self, kind: &ViewKind) -> (String, String) {
        let v = self.view();
        let infos = self.source.infos(&self.ask.kind);
        let nums: Vec<&InfoKind> = infos.iter().filter(|k| is_number(k)).collect();
        let first = || v.group.first().map(|g| umodo_formats::arrange::By::read(g).map_or(g.clone(), |b| b.what.to_string()));
        let choice = || infos.iter().find(|k| matches!(k.shown, Shown::Choice(_))).map(|k| k.name.clone());
        let kinds = || infos.iter().any(|k| k.name == "kind").then(|| "kind".to_string());
        let any = || infos.first().map_or("kind".into(), |k| k.name.clone());
        let y = v.y.first().cloned();
        match kind {
            ViewKind::Bubbles => {
                let x = v.x.clone().or(nums.first().map(|k| k.name.clone())).or_else(|| self.time_info()).unwrap_or_else(any);
                let y = y.or(nums.iter().find(|k| k.name != x).map(|k| k.name.clone())).unwrap_or(x.clone());
                (x, y)
            }
            ViewKind::HeatMap => {
                let x = v.x.clone().or_else(|| self.time_info()).or_else(first).or_else(kinds).unwrap_or_else(any);
                let other = [v.color.clone(), first(), choice(), kinds()].into_iter().flatten().find(|c| *c != x || v.color.as_ref() == Some(c));
                (x, other.or_else(|| infos.iter().find(|k| k.name != "title").map(|k| k.name.clone())).unwrap_or_else(any))
            }
            ViewKind::Treemap | ViewKind::Pie => (v.color.clone().or_else(first).or_else(|| choice().filter(|_| *kind == ViewKind::Pie)).or_else(kinds).unwrap_or_else(any), y.unwrap_or("count".into())),
            _ => (v.x.clone().or_else(|| self.time_info()).or_else(first).or_else(choice).or_else(kinds).unwrap_or_else(any), y.unwrap_or("count".into())),
        }
    }

    /// The number that the marks of the chart show, for lines across at one of its values.
    fn measure(&self) -> Num {
        let y = self.view().y.first().cloned().unwrap_or("count".into());
        Num::new(self, &y, &self.opts(), &Now::here())
    }
    pub(crate) fn value_typed(&self, s: &str) -> Option<f64> {
        self.measure().typed(s)
    }
    pub(crate) fn value_said(&self, v: f64) -> String {
        self.measure().say(v)
    }

    /// What is along one axis goes to the other one.
    pub(crate) fn swap_axes(&mut self) {
        let kind = self.kind_of_view();
        let (x, y) = self.chart_axes(&kind);
        match kind {
            ViewKind::Lines | ViewKind::Bars => { let v = self.view_mut(); v.sideways = !v.sideways; }
            ViewKind::Bubbles => { let v = self.view_mut(); (v.x, v.y) = (Some(y), vec![x]); }
            _ => { let v = self.view_mut(); (v.x, v.color) = (Some(y), Some(x)); }
        }
        self.did.push(Did::Changed);
    }

    // ---- What it is made of.

    fn make(&mut self, t: &Theme, now: &Now, kind: &ViewKind, wide: f32) {
        let o = self.opts();
        let around = if *kind == ViewKind::Nodes && (o.num("around") > 0.0 || wide < 320.0) { self.active.as_ref().map_or(String::new(), |a| a.id.clone()) } else { String::new() };
        // What fits depends on the room, but not on each point of it.
        let key = Key { finds: self.finds, view: self.view(), kind: kind.clone(), tab: self.tab, colors: [t.c.main, t.c.accent], around, wide: (wide / 60.0) as usize };
        if self.made.key.as_ref() == Some(&key) {
            return;
        }
        let items = self.part_items(100_000);
        let what = match kind {
            ViewKind::Lines | ViewKind::Bars => self.make_lines(&items, t, now, &o, kind, wide),
            ViewKind::Bubbles => self.make_bubbles(&items, t, now, &o),
            ViewKind::Treemap | ViewKind::Pie => self.make_parts(&items, t, now, &o, kind),
            ViewKind::HeatMap => self.make_heat(&items, now, &o),
            _ => self.make_nodes(&items, t, now, &o, wide),
        };
        let ids = items.iter().enumerate().map(|(n, i)| (i.id.clone(), n)).collect();
        if self.made.key.as_ref().is_none_or(|k| k.kind != *kind || k.view.group != key.view.group) {
            self.dive.clear();
        }
        self.made = Made { key: Some(key), items, ids, what };
    }

    fn kind_named(&self, name: &str) -> InfoKind {
        self.source.infos(&self.ask.kind).into_iter().find(|k| k.name == name).unwrap_or_else(|| self.info_named(name))
    }

    /// Where things are along an axis: a name for each place, and what finds the things that are there.
    #[allow(clippy::type_complexity)]
    fn places_of(&self, l: &[Item], k: &InfoKind, most: usize, now: &Now) -> (Vec<(String, Want)>, Vec<Vec<usize>>) {
        let all: Vec<Vec<Json>> = l.iter().map(|i| keys(i, &k.name)).collect();
        let mut count: HashMap<String, (Json, usize)> = HashMap::new();
        for j in all.iter().flatten() {
            count.entry(plain(j)).or_insert_with(|| (j.clone(), 0)).1 += 1;
        }
        // Many different numbers are put together.
        if is_number(k) && count.len() > 24 {
            let v: Vec<f64> = l.iter().filter_map(|i| i.number(&k.name)).collect();
            if v.len() > 1 {
                let b = bins(&v);
                let whole = v.iter().all(|v| v.fract() == 0.0);
                let say = |v: f64| k.say(&json!(v), now);
                let mut names: Vec<(String, Want)> = b.windows(2).map(|w| (format!("{} to {}", say(w[0]), say(w[1])), Want::between(Some(w[0].to_string()), Some((if whole { w[1] - 1.0 } else { w[1] }).to_string())))).collect();
                let none = names.len();
                let of = l.iter().map(|i| vec![i.number(&k.name).map_or(none, |v| b.partition_point(|e| *e <= v).saturating_sub(1).min(none - 1))]).collect::<Vec<_>>();
                if of.iter().any(|o| o[0] == none) {
                    names.push(("None".into(), Want::one_of(&[""])));
                }
                return (names, of);
            }
        }
        let mut l: Vec<(String, (Json, usize))> = count.into_iter().collect();
        l.sort_by(|a, b| umodo_formats::query::natural(&a.0, &b.0));
        match &k.shown {
            Shown::Choice(c) => l.sort_by_key(|s| c.iter().position(|c| c.0 == s.0).unwrap_or(usize::MAX)),
            _ if l.iter().all(|s| s.1.0.is_number() || s.1.0.is_null()) => l.sort_by(|a, b| a.1.0.as_f64().unwrap_or(f64::MAX).total_cmp(&b.1.0.as_f64().unwrap_or(f64::MAX))),
            _ => l.sort_by(|a, b| b.1.1.cmp(&a.1.1)),
        }
        // Those that don't fit any more are in the last one. The most frequent ones stay.
        let keep: HashSet<String> = if l.len() > most {
            let mut by: Vec<_> = l.iter().map(|s| (s.1.1, s.0.clone())).collect();
            by.sort_by(|a, b| b.0.cmp(&a.0));
            by.into_iter().take(most.saturating_sub(1).max(1)).map(|s| s.1).collect()
        } else { l.iter().map(|s| s.0.clone()).collect() };
        let (l, rest): (Vec<_>, Vec<_>) = l.into_iter().partition(|s| keep.contains(&s.0));
        let mut at: HashMap<&str, usize> = l.iter().enumerate().map(|(n, s)| (s.0.as_str(), n)).collect();
        rest.iter().for_each(|s| { at.insert(&s.0, l.len()); });
        let of = all.iter().map(|k| { let mut o: Vec<usize> = k.iter().map(|j| at[plain(j).as_str()]).collect(); o.dedup(); o }).collect();
        let mut names: Vec<(String, Want)> = l.iter().map(|(s, (j, _))| (named(k, j, now), Want::one_of(&[s]))).collect();
        if !rest.is_empty() {
            names.push((format!("Other ({})", rest.len()), Want { is: vec![], not: Want::one_of(&l.iter().map(|s| &s.0).collect::<Vec<_>>()).is }));
        }
        (names, of)
    }

    fn make_lines(&self, l: &[Item], t: &Theme, now: &Now, o: &Opts, kind: &ViewKind, wide: f32) -> What {
        let v = self.view();
        let bars = *kind == ViewKind::Bars;
        let (x, _) = self.chart_axes(kind);
        let k = self.kind_named(&x);
        let ys: Vec<String> = if v.y.is_empty() { vec!["count".into()] } else { v.y.clone() };
        let nums: Vec<Num> = ys.iter().map(|y| Num::new(self, y, o, now)).collect();
        let split = v.color.as_ref().map(|c| self.kind_named(c));
        let by_color = split.as_ref().map(|c| self.places_of(l, c, 14, now));
        // So many marks stand beside each other in one place.
        let beside = if !bars || form_of(o, true, split.is_some(), nums[0].adds()) == Form::Pile { 1 } else { by_color.as_ref().map_or(nums.len(), |p| p.0.len()).max(1) };
        let mut time = k.shown == Shown::Time;
        // Where each thing is.
        let mut names: Vec<String> = vec![];
        let mut spots: Vec<Spot> = vec![];
        let of: Vec<Vec<usize>>;
        if time {
            let at: Vec<Option<f64>> = l.iter().map(|i| local_us(&i.get(&x), now)).collect();
            let ends = at.iter().flatten().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            if ends.0 > ends.1 {
                return What::Wrong("None of them has a time", "Another info along X may say more.");
            }
            let per = Per::read(&o.word("per")).unwrap_or(Per::fit((ends.1 - ends.0) / DAY, (wide - 60.0).max(60.0) as f64 / if bars { 5.0 * beside as f64 + 2.0 } else { 3.0 }));
            let mut s = per.start(ends.0);
            while s <= ends.1 && spots.len() < 4000 {
                spots.push(Spot { at: s, want: per.want(s) });
                s = per.next(s);
            }
            of = at.iter().map(|a| a.map(|a| spots.partition_point(|s| s.at <= a).saturating_sub(1)).into_iter().collect()).collect();
            // Few bars have a name each.
            if bars && spots.len() <= 60 {
                names = spots.iter().map(|s| per.say(s.at)).collect();
                spots.iter_mut().enumerate().for_each(|(n, s)| s.at = n as f64);
                time = false;
            }
        } else {
            let fit = if bars && !v.sideways { (wide / (9.0 * beside as f32).max(22.0)) as usize } else { 40 };
            let most = match o.num("most") as usize { 0 => fit.clamp(5, 60), n => n };
            let (p, f) = self.places_of(l, &k, most, now);
            of = f;
            (names, spots) = p.into_iter().enumerate().map(|(n, (s, want))| (s, Spot { at: n as f64, want })).unzip();
        }
        // A series for each value of another info, or for each number.
        let mut series: Vec<(String, Color32, usize)> = vec![];
        let mut cells: Vec<BTreeMap<usize, Vec<usize>>> = vec![];
        let mut wants = None;
        match split.as_ref().zip(by_color) {
            Some((c, (p, f))) => {
                let mut hues: Vec<f32> = p.iter().map(|s| match &c.shown { Shown::Choice(all) => all.iter().find(|x| x.1 == s.0).and_then(|x| x.3), _ => None }.unwrap_or(crate::views::hue_of(&s.0))).collect();
                distinct(&mut hues);
                cells = vec![Default::default(); p.len()];
                for (n, (at, s)) in of.iter().zip(&f).enumerate() {
                    for (a, s) in at.iter().flat_map(|a| s.iter().map(move |s| (*a, *s))) {
                        cells[s].entry(a).or_default().push(n);
                    }
                }
                series = p.iter().zip(hues).map(|(s, h)| (s.0.clone(), if s.0 == "None" { mix(t.c.main, t.c.muted, 0.7) } else { t.hue(h) }, 0)).collect();
                wants = Some((c.name.clone(), p.into_iter().map(|p| p.1).collect()));
            }
            None => {
                let mut m: BTreeMap<usize, Vec<usize>> = Default::default();
                of.iter().enumerate().for_each(|(n, at)| at.iter().for_each(|a| m.entry(*a).or_default().push(n)));
                let one = [210.0, 140.0, 35.0, 280.0, 0.0, 180.0];
                for (n, y) in nums.iter().enumerate() {
                    series.push((y.title(), if nums.len() == 1 { t.hue(210.0) } else { t.hue(one.get(n).copied().unwrap_or((n as f32 * 137.5) % 360.0)) }, n));
                    cells.push(m.clone());
                }
            }
        }
        let gaps = o.on("gaps");
        let last = o.num("smooth").max(1.0) as usize;
        let series: Vec<Series> = series.into_iter().zip(&cells).map(|((name, color, n), m)| {
            let y = &nums[n];
            let mut points: Vec<[f64; 2]> = vec![];
            for (k, s) in spots.iter().enumerate() {
                match m.get(&k).and_then(|of| y.sum(l, of)) {
                    Some(v) => points.push([s.at, v]),
                    // Days on which nothing happened are not the same as days that nothing is known about.
                    None if gaps => points.push([s.at, f64::NAN]),
                    None if !bars && y.adds() && (split.is_none() || time) => points.push([s.at, 0.0]),
                    None => {}
                }
            }
            if last > 1 {
                let was = points.clone();
                for (n, p) in points.iter_mut().enumerate().filter(|p| p.1[1].is_finite()) {
                    let l: Vec<f64> = was[(n + 1).saturating_sub(last)..=n].iter().map(|p| p[1]).filter(|v| v.is_finite()).collect();
                    p[1] = l.iter().sum::<f64>() / l.len() as f64;
                }
            }
            Series::new(name, color, points)
        }).collect();
        if series.iter().all(|s| s.points.iter().all(|p| !p[1].is_finite())) {
            return What::Wrong("None of them has a number for that", "Another info along Y may say more.");
        }
        let v: Vec<f64> = series.iter().flat_map(|s| &s.points).map(|p| p[1]).filter(|v| v.is_finite()).collect();
        What::Lines(Lines { x, x_title: k.title, split: wants, mean: sum_up("average", &v), series, nums, names, spots, cells, time })
    }

    fn make_bubbles(&self, l: &[Item], t: &Theme, now: &Now, o: &Opts) -> What {
        let v = self.view();
        let (x, y) = self.chart_axes(&ViewKind::Bubbles);
        let (x, y) = (Num::new(self, &x, o, now), Num::new(self, &y, o, now));
        let size = v.dot.as_ref().map(|d| Num::new(self, d, o, now));
        let paint = Paint::new(self, v.color.as_deref(), l, t, now);
        let (mut all, mut of, mut class) = (vec![], vec![], vec![]);
        for (n, i) in l.iter().enumerate() {
            let (Some(a), Some(b)) = (x.read(i), y.read(i)) else { continue };
            let c = paint.of(self, i, t, now);
            all.push(Bubble { name: i.title.clone(), x: a, y: b, size: size.as_ref().map_or(Some(1.0), |s| s.read(i)).unwrap_or(0.0), color: c.0 });
            of.push(n);
            class.push(c.1);
            if all.len() == 4000 {
                break;
            }
        }
        if all.is_empty() {
            return What::Wrong("Bubbles need two numbers", "Choose infos along X and Y that these things have.");
        }
        What::Bubbles(Dots { all, of, class, x, y, size, paint })
    }

    fn make_parts(&self, l: &[Item], t: &Theme, now: &Now, o: &Opts, kind: &ViewKind) -> What {
        let v = self.view();
        let pie = *kind == ViewKind::Pie;
        let (by, y) = self.chart_axes(kind);
        let y = Num::new(self, &y, o, now);
        let paint = Paint::new(self, v.color.as_deref(), l, t, now);
        let value = |of: &[usize]| y.sum(l, of).unwrap_or(0.0).max(0.0);
        // Things too, if they don't make up too little of it.
        let things = |of: &[usize], own: Option<Color32>, most: usize| -> Vec<Cut> {
            let mut c: Vec<Cut> = of.iter().map(|n| {
                let i = &l[*n];
                let (color, class) = if paint.k.is_some() { let c = paint.of(self, i, t, now); (c.0, Some(c.1)) } else { (own.map_or_else(|| paint.of(self, i, t, now).0, |c| mix(c, t.c.main, 0.12 * (n % 3) as f32)), None) };
                Cut { name: i.title.clone(), value: y.read(i).unwrap_or(0.0).max(0.0), color, class, items: vec![*n], parts: vec![] }
            }).filter(|c| c.value > 0.0).collect();
            c.sort_by(|a, b| b.value.total_cmp(&a.value));
            rest(c, most, t)
        };
        let groups = self.found.as_ref().unwrap().groups();
        let slices = match o.num("most") as usize { 0 => 40, n => n };
        let mut cuts: Vec<Cut> = vec![];
        if !groups.is_empty() {
            fn go(e: &Explorer, l: &[crate::source::Group], level: usize, t: &Theme, value: &dyn Fn(&[usize]) -> f64, things: &dyn Fn(&[usize], Option<Color32>, usize) -> Vec<Cut>, pie: Option<usize>, n: usize) -> Vec<Cut> {
                let k = e.group_info(level);
                let mut hues: Vec<f32> = l.iter().map(|g| k.as_ref().and_then(|k| e.hue_by(k, &g.value)).unwrap_or(crate::views::hue_of(&g.title))).collect();
                distinct(&mut hues);
                let mut l: Vec<Cut> = l.iter().zip(hues).map(|(g, h)| {
                    let items: Vec<usize> = (g.start.min(n)..(g.start + g.count).min(n)).collect();
                    let color = if g.title.is_empty() { mix(t.c.main, t.c.muted, 0.6) } else { t.hue(h) };
                    let parts = if !g.groups.is_empty() { go(e, &g.groups, level + 1, t, value, things, pie, n) } else if pie.is_some() { vec![] } else { things(&items, Some(color), 90) };
                    Cut { name: if g.title.is_empty() { "None".into() } else { g.title.clone() }, value: value(&items), color, class: None, items, parts }
                }).filter(|c| c.value > 0.0).collect();
                if let Some(most) = pie {
                    l.sort_by(|a, b| b.value.total_cmp(&a.value));
                    l = rest(l, most, t);
                    // In the rings around it, each slice has shades of the color that it began with.
                    fn shade(l: &mut [Cut], from: Color32, t: &Theme) {
                        let last = l.len().saturating_sub(1).max(1) as f32;
                        for (n, c) in l.iter_mut().enumerate() {
                            c.color = mix(from, t.c.main, 0.12 + 0.42 * n as f32 / last);
                            let own = c.color;
                            shade(&mut c.parts, own, t);
                        }
                    }
                    if level == 0 {
                        l.iter_mut().for_each(|c| { let own = c.color; shade(&mut c.parts, own, t); });
                    }
                }
                l
            }
            cuts = go(self, &groups, 0, t, &value, &things, pie.then_some(slices), l.len());
        } else if pie {
            let k = self.kind_named(&by);
            let (names, of) = self.places_of(l, &k, 40, now);
            let mut items: Vec<Vec<usize>> = vec![vec![]; names.len()];
            of.iter().enumerate().for_each(|(n, p)| p.iter().for_each(|p| items[*p].push(n)));
            let mut hues: Vec<f32> = names.iter().map(|s| match &k.shown { Shown::Choice(all) => all.iter().find(|x| x.1 == s.0).and_then(|x| x.3), _ => None }.unwrap_or(crate::views::hue_of(&s.0))).collect();
            distinct(&mut hues);
            cuts = names.into_iter().zip(items).zip(hues).map(|((s, items), h)| Cut { value: value(&items), color: if s.0 == "None" { mix(t.c.main, t.c.muted, 0.6) } else { t.hue(h) }, name: s.0, items, ..Default::default() }).filter(|c| c.value > 0.0).collect();
        } else {
            cuts.extend(things(&(0..l.len()).collect::<Vec<_>>(), None, 500));
        }
        if cuts.is_empty() {
            return What::Wrong("None of them has a number for that", "Choose another info that makes the parts large.");
        }
        if pie {
            cuts.sort_by(|a, b| b.value.total_cmp(&a.value));
        }
        // Those that are too small are one part together.
        let sum: f64 = cuts.iter().map(|c| c.value).sum();
        let least = o.num("other") / 100.0 * sum;
        fn small(l: Vec<Cut>, least: f64, t: &Theme) -> Vec<Cut> {
            let mut l: Vec<Cut> = l.into_iter().map(|c| Cut { parts: small(c.parts, least, t), ..c }).collect();
            l.sort_by(|a, b| b.value.total_cmp(&a.value));
            let n = l.iter().filter(|c| c.value >= least).count();
            if l.len() - n > 1 { rest(l, n + 1, t) } else { l }
        }
        if least > 0.0 && !pie {
            cuts = small(cuts, least, t);
        }
        if pie {
            cuts = rest(cuts, slices, t);
        }
        What::Parts(cuts, y, paint)
    }

    fn make_heat(&self, l: &[Item], now: &Now, o: &Opts) -> What {
        let (x, other) = self.chart_axes(&ViewKind::HeatMap);
        let y = Num::new(self, self.view().y.first().map_or("count", |s| s), o, now);
        let k = self.kind_named(&x);
        let mut cells: HashMap<(usize, usize), (Option<f64>, Vec<usize>)> = HashMap::new();
        let mut weeks = None;
        let (columns, rows, wants);
        if k.shown == Shown::Time {
            let days: Vec<Option<i64>> = l.iter().map(|i| local_us(&i.get(&x), now).map(|us| (us / DAY).floor() as i64)).collect();
            let today = (local_now(now) / DAY).floor() as i64;
            let Some(last) = days.iter().flatten().max().copied() else { return What::Wrong("None of them has a time", "Another info for the columns may say more.") };
            // Up to today, if it is about what has been.
            let last = if last < today && today - last < 60 { today } else { last };
            let first = days.iter().flatten().min().copied().unwrap_or(last).max(last - 7 * 260).min(last - 7 * 12);
            let w = Weeks::new(first, last);
            for (n, d) in days.iter().enumerate().filter_map(|(n, d)| d.filter(|d| *d >= first).map(|d| (n, d))) {
                let at = d - w.monday;
                cells.entry(((at / 7) as usize, (at % 7) as usize)).or_default().1.push(n);
            }
            (columns, rows, wants) = (w.columns.clone(), w.rows.clone(), (vec![], vec![]));
            weeks = Some((w, first, last));
        } else {
            let (c, a) = self.places_of(l, &k, 60, now);
            let (r, b) = self.places_of(l, &self.kind_named(&other), 60, now);
            for (n, (a, b)) in a.iter().zip(&b).enumerate() {
                a.iter().for_each(|a| b.iter().for_each(|b| cells.entry((*a, *b)).or_default().1.push(n)));
            }
            let (c, cw): (Vec<_>, Vec<_>) = c.into_iter().unzip();
            let (r, rw): (Vec<_>, Vec<_>) = r.into_iter().unzip();
            (columns, rows, wants) = (c, r, (cw, rw));
        }
        cells.values_mut().for_each(|c| c.0 = y.sum(l, &c.1));
        let v: Vec<f64> = cells.values().filter_map(|c| c.0).collect();
        let middle = o.value("middle").or(sum_up("average", &v)).unwrap_or(0.0);
        What::Heat(Fields { columns, rows, cells, wants, infos: (x, other), weeks, y, middle })
    }

    fn make_nodes(&self, l: &[Item], t: &Theme, now: &Now, o: &Opts, wide: f32) -> What {
        let v = self.view();
        let paint = Paint::new(self, v.color.as_deref(), l, t, now);
        let mut links: Vec<(usize, usize, Tie)> = vec![];
        let mut had: HashSet<(usize, usize)> = HashSet::new();
        let mut add = |a: usize, b: usize, k: Tie| if a != b && had.insert((a.min(b), a.max(b))) { links.push((a, b, k)) };
        for k in self.source.links(l) {
            match k.how {
                Bond::Child if o.on("parents") => add(k.from, k.to, Tie::Child),
                Bond::Sibling if o.on("siblings") => add(k.from, k.to, Tie::Sibling),
                Bond::Text if o.on("texts") => add(k.from, k.to, Tie::Other),
                Bond::Other if o.on("others") => add(k.from, k.to, Tie::Other),
                _ => {}
            }
        }
        // Folders that aren't among them and tags have dots of their own.
        let mut hubs: Vec<(Hub, Vec<usize>)> = vec![];
        if o.on("parents") {
            let ids: HashSet<&str> = l.iter().map(|i| i.id.as_str()).collect();
            let mut by: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
            l.iter().enumerate().filter(|(_, i)| !i.at.is_empty() && !ids.contains(i.at.as_str())).for_each(|(n, i)| by.entry(&i.at).or_default().push(n));
            hubs.extend(by.into_iter().filter(|x| x.1.len() > 1).map(|(at, of)| (Hub::Folder(at.into()), of)));
        }
        if o.on("tags") {
            let mut by: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            l.iter().enumerate().for_each(|(n, i)| i.list("tags").into_iter().for_each(|s| by.entry(s).or_default().push(n)));
            hubs.extend(by.into_iter().map(|(s, of)| (Hub::Tag(s), of)));
        }
        for (n, (h, of)) in hubs.iter().enumerate() {
            of.iter().for_each(|i| add(l.len() + n, *i, if matches!(h, Hub::Tag(_)) { Tie::Other } else { Tie::Child }));
        }
        let all = l.len() + hubs.len();
        let mut keep: Vec<bool> = vec![true; all];
        let around = match o.num("around") as usize { 0 if wide < 320.0 => 1, n => n };
        if around > 0 && let Some(a) = self.active.as_ref().and_then(|a| l.iter().position(|i| i.id == a.id)) {
            keep = vec![false; all];
            keep[a] = true;
            for _ in 0..around {
                let was = keep.clone();
                links.iter().filter(|k| was[k.0] || was[k.1]).for_each(|k| { keep[k.0] = true; keep[k.1] = true; });
            }
        }
        let mut count = vec![0usize; all];
        links.iter().for_each(|k| { count[k.0] += 1; count[k.1] += 1; });
        if !o.on("alone") {
            (0..all).for_each(|n| keep[n] &= count[n] > 0);
        }
        // Many of them can't be told apart: those with the most links stay.
        let mut of: Vec<usize> = (0..all).filter(|n| keep[*n]).collect();
        if of.len() > 400 {
            of.sort_by_key(|n| std::cmp::Reverse(count[*n]));
            of.truncate(400);
            of.sort();
        }
        let new: HashMap<usize, usize> = of.iter().enumerate().map(|(n, o)| (*o, n)).collect();
        let size = v.dot.as_ref().map(|d| Num::new(self, d, o, now));
        let big = |n: usize| match (&size, l.get(n)) { (None, _) => count[n] as f64, (Some(s), Some(i)) => s.read(i).unwrap_or(0.0).max(0.0), _ => 0.0 };
        let most = of.iter().map(|n| big(*n)).fold(1e-9, f64::max);
        let groups = self.found.as_ref().unwrap().groups();
        let mut class = vec![];
        let nodes = of.iter().map(|n| {
            let size = (big(*n) / most).sqrt() as f32;
            let Some(i) = l.get(*n) else {
                class.push(usize::MAX);
                return match &hubs[*n - l.len()].0 {
                    Hub::Folder(at) => Node { name: at.rsplit('/').next().unwrap_or(at).into(), icon: "folder".into(), color: mix(t.c.main, t.hue(45.0), 0.55), size, group: None },
                    Hub::Tag(s) => Node { name: format!("#{s}"), icon: "tag".into(), color: mix(t.c.main, t.hue(crate::views::hue_of(s)), 0.55), size, group: None },
                };
            };
            let c = paint.of(self, i, t, now);
            class.push(c.1);
            Node { name: i.title.clone(), icon: i.icon.clone(), color: c.0, size, group: groups.iter().position(|g| (g.start..g.start + g.count).contains(n)) }
        }).collect();
        if of.is_empty() {
            return What::Wrong("None of them is linked with another one", "Things without links can be shown too.");
        }
        let links = links.into_iter().filter_map(|(a, b, k)| Some((*new.get(&a)?, *new.get(&b)?, k))).collect();
        let at = of.iter().map(|n| if *n < l.len() { (vec![*n], None) } else { let (h, of) = &hubs[*n - l.len()]; (of.clone(), Some(h.clone())) });
        let (of, hubs) = at.unzip();
        What::Nodes(Net { nodes, links, of, hubs, class, paint })
    }

    // ---- How it is drawn.

    fn chart(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, kind: &ViewKind) {
        self.make(t, now, kind, ui.available_width());
        let made = std::mem::take(&mut self.made);
        let l = &made.items;
        let o = self.opts();
        let v = self.view();
        let lit: HashSet<usize> = self.selected.iter().take(3000).filter_map(|id| made.ids.get(id).copied()).collect();
        // What the mouse did: which things it chose, and where a double click goes.
        let mut chosen: Option<Vec<usize>> = None;
        let mut resp: Option<Response> = None;
        let mut into: Vec<(String, Want)> = vec![];
        let mut on_mark = false;
        let mut open: Option<usize> = None;
        let mut pin: Option<usize> = None;
        let mut hub: Option<Hub> = None;
        match &made.what {
            What::Nothing => {}
            What::Wrong(a, b) => {
                let icon = ALL.iter().find(|k| k.0 == *kind).map_or("chart-column", |k| k.2);
                metalcore::show::nothing(ui, icon, a, b);
            }
            What::Lines(m) => {
                let says: Vec<Box<dyn Fn(f64) -> String>> = m.nums.iter().map(|n| { let n = n.clone(); Box::new(move |v| n.say(v)) as Box<dyn Fn(f64) -> String> }).collect();
                let says: Vec<&dyn Fn(f64) -> String> = (0..m.series.len()).map(|n| &*says[if m.split.is_none() { n } else { 0 }] as &dyn Fn(f64) -> String).collect();
                let several = m.series.len() > 1;
                let form = match form_of(&o, *kind == ViewKind::Bars, m.split.is_some(), m.nums[0].adds()) { Form::Stack if !several => Form::Area, f => f };
                let spots: Vec<f64> = if lit.is_empty() { vec![] } else { m.spots.iter().enumerate().filter(|(n, _)| m.cells.iter().any(|c| c.get(n).is_some_and(|l| l.iter().any(|i| lit.contains(i))))).map(|s| s.1.at).collect() };
                let y_title = if m.nums.len() == 1 { m.nums[0].title() } else { String::new() };
                let name = o.info("called").unwrap_or("Goal".into());
                let mut g = Graph::new("explorer", &m.series).form(form).names(&m.names).titles(&m.x_title, &y_title).says(says).flip(v.sideways).log(o.on("log")).values(o.on("values")).smooth(o.is("form", "smooth")).shares(o.is("together", "shares")).picks().chosen(&spots)
                    .ranges(match o.word("ranges").as_str() { "normal" => Ranges::Normal, "own" => Ranges::Own, _ => Ranges::Shared })
                    .points(match o.word("points").as_str() { "on" => Some(true), "off" => Some(false), _ => None });
                g = g.counts(if m.nums.len() == 1 { vec![m.nums[0].counts()] } else { m.nums.iter().map(Num::counts).collect() });
                let say = |v: f64| m.nums[0].say(v);
                if m.nums.len() == 1 && m.nums[0].has_unit() {
                    g = g.say(&say);
                }
                if m.time {
                    g = g.time();
                }
                if !o.on("zero") {
                    g = g.floating();
                }
                if let Some(v) = o.value("line") {
                    g = g.goal(v, &name);
                }
                if let Some(v) = m.mean.filter(|_| o.on("mean")) {
                    g = g.goal(v, "Average");
                }
                let done = g.show(ui);
                let at = |(s, p): (usize, usize)| { let x = m.series[s].points[p][0]; (s, m.spots.iter().position(|q| q.at == x).unwrap_or(0)) };
                let of = |(s, n): (usize, usize)| m.cells[s].get(&n).cloned().unwrap_or_default();
                on_mark = done.over.is_some();
                if let Some(p) = done.clicked.or(done.over.filter(|_| done.response.secondary_clicked())) {
                    chosen = Some(of(at(p)));
                } else if done.response.clicked() {
                    chosen = Some(vec![]);
                }
                if let Some((a, b)) = done.range {
                    let mut all: BTreeSet<usize> = BTreeSet::new();
                    // Bars stand in the middle of their places.
                    m.spots.iter().enumerate().filter(|s| s.1.at >= a && s.1.at <= b).for_each(|(n, _)| m.cells.iter().for_each(|c| all.extend(c.get(&n).into_iter().flatten())));
                    chosen = Some(all.into_iter().collect());
                }
                if let Some(p) = done.double {
                    let (s, n) = at(p);
                    into.push((m.x.clone(), m.spots[n].want.clone()));
                    if let Some((c, w)) = &m.split {
                        into.push((c.clone(), w[s].clone()));
                    }
                }
                resp = Some(done.response);
            }
            What::Bubbles(m) => {
                let off = self.colors(ui, t, &m.paint);
                let keep: Vec<usize> = (0..m.all.len()).filter(|n| m.paint.is_scale() || !off.contains(&m.class[*n])).collect();
                let all: Vec<Bubble> = keep.iter().map(|n| m.all[*n].clone()).collect();
                let on: HashSet<usize> = keep.iter().enumerate().filter(|(_, k)| lit.contains(&m.of[**k])).map(|k| k.0).collect();
                let (x, y, s) = (|v| m.x.say(v), |v| m.y.say(v), |v| m.size.as_ref().map_or(String::new(), |s| s.say(v)));
                let title = m.size.as_ref().map_or(String::new(), |s| s.title());
                let hit = Bubbles::new("explorer", &all).time(m.x.kind.as_ref().is_some_and(|k| k.shown == Shown::Time)).titles(&m.x.title(), &m.y.title(), &title).says(&x, &y, &s).counts(m.x.counts(), m.y.counts()).chosen(&on).trend(o.on("trend")).log(o.on("log") && m.y.counts() != Counts::Moments)
                    .names(match o.word("names").as_str() { "chosen" => Names::Chosen, "off" => Names::Off, _ => Names::Fit })
                    .sizes(if m.size.is_some() { o.num("small") as f32 } else { 5.0 }, if m.size.is_some() { o.num("large") as f32 } else { 10.0 }).show(ui);
                let of = |n: usize| m.of[keep[n]];
                on_mark = hit.over.is_some();
                chosen = hit.clicked.or(hit.menu).map(|n| vec![of(n)]).or(hit.range.map(|l| l.into_iter().map(of).collect())).or(hit.response.clicked().then(Vec::new));
                open = hit.double.map(of);
                resp = Some(hit.response);
            }
            What::Parts(cuts, y, paint) => {
                let off = if *kind == ViewKind::Treemap { self.colors(ui, t, paint) } else { HashSet::new() };
                self.way_out(ui, t);
                // Inside of the group that somebody went into.
                let mut here = cuts;
                for name in &self.dive {
                    match here.iter().find(|c| c.name == *name && !c.parts.is_empty()) { Some(c) => here = &c.parts, None => break }
                }
                let say = |v: f64| y.say(v);
                let (hit, went) = if *kind == ViewKind::Treemap {
                    let s = shares(here, &off, &lit);
                    (Treemap::new("explorer", &s).depth(o.num("depth") as usize).least(o.num("least") as f32).say(&say).show(ui), None)
                } else {
                    self.pie(ui, t, here, &lit, &o, &say)
                };
                let at = |p: &[usize]| { let mut c = &here[p[0]]; for n in &p[1..] { c = &c.parts[*n] } c };
                // The things of a group that somebody has hidden are not among those that are counted.
                let real = |p: &Vec<usize>| -> Vec<usize> { let mut l = here; p.iter().map(|n| { let k = l.iter().enumerate().filter(|c| !c.1.class.is_some_and(|c| off.contains(&c))).nth(*n).map_or(0, |c| c.0); l = &l[k].parts; k }).collect() };
                on_mark = hit.over.is_some();
                if let Some(p) = hit.clicked.as_ref().or(hit.menu.as_ref()) {
                    chosen = Some(at(&real(p)).items.clone());
                } else if hit.response.clicked() {
                    chosen = Some(vec![]);
                }
                if let Some(p) = hit.double.as_ref().map(real).or(went) {
                    let c = at(&p);
                    if c.parts.is_empty() && c.items.len() == 1 {
                        open = Some(c.items[0]);
                    } else {
                        let mut names = vec![];
                        let mut at = here;
                        for n in &p {
                            if at[*n].parts.is_empty() {
                                break;
                            }
                            names.push(at[*n].name.clone());
                            at = &at[*n].parts;
                        }
                        self.dive.extend(names);
                    }
                }
                resp = Some(hit.response);
            }
            What::Heat(m) => {
                let value = |c: usize, r: usize| match &m.weeks {
                    Some((w, a, b)) => (*a..=*b).contains(&w.day(c, r)).then(|| m.cells.get(&(c, r)).and_then(|v| v.0).unwrap_or(0.0)),
                    None => m.cells.get(&(c, r)).and_then(|v| v.0),
                };
                let say = |v: f64| m.y.say(v);
                let on = |c: usize, r: usize| m.cells.get(&(c, r)).is_some_and(|v| v.1.iter().any(|n| lit.contains(n)));
                let mut h = Heat::new("explorer", &m.columns, &m.rows, t.c.accent, &value).steps(o.on("steps")).legend().chosen(&on);
                if o.is("colors", "two") {
                    h = h.two(t.hue(0.0), m.middle);
                }
                if o.on("values") {
                    h = h.values(&say);
                }
                // As large as the room allows, and in the middle of it.
                let room = ui.available_size() - vec2(4.0, 4.0);
                let around = h.around(ui);
                let one = (room - around) / vec2(m.columns.len().max(1) as f32, m.rows.len().max(1) as f32);
                let cell = if m.weeks.is_some() { let c = one.x.min(one.y).clamp(11.0, 64.0).floor(); vec2(c, c) } else { vec2(one.x.clamp(18.0, 260.0).floor(), one.y.clamp(18.0, 110.0).floor()) };
                let all = around + cell * vec2(m.columns.len() as f32, m.rows.len() as f32);
                let hit = ScrollArea::both().id_salt("heat").auto_shrink(false).stick_to_right(m.weeks.is_some()).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.add_space(((room.y - all.y) / 2.0).max(0.0));
                    ui.horizontal(|ui| {
                        ui.add_space(((room.x - all.x) / 2.0).max(0.0));
                        h.cell(cell.x, cell.y).show(ui, &|c, r, v| {
                            let head = match &m.weeks { Some((w, ..)) => graph::moment(w.day(c, r) as f64 * DAY), None => format!("{} · {}", m.columns[c], m.rows[r]) };
                            (head, format!("{}: {}", m.y.title(), say(v)))
                        })
                    }).inner
                }).inner;
                let of = |p: &(usize, usize)| m.cells.get(p).map_or(vec![], |c| c.1.clone());
                on_mark = hit.over.is_some();
                chosen = hit.clicked.as_ref().or(hit.menu.as_ref()).map(of).or(hit.response.clicked().then(Vec::new));
                if let Some((c, r)) = hit.double {
                    match &m.weeks {
                        Some((w, ..)) => into.push((m.infos.0.clone(), Per::Day.want(w.day(c, r) as f64 * DAY))),
                        None => into.extend([(m.infos.0.clone(), m.wants.0[c].clone()), (m.infos.1.clone(), m.wants.1[r].clone())]),
                    }
                }
                resp = Some(hit.response);
            }
            What::Nodes(m) => {
                let off = self.colors(ui, t, &m.paint);
                let keep: Vec<usize> = (0..m.nodes.len()).filter(|n| m.paint.is_scale() || !off.contains(&m.class[*n])).collect();
                let new: HashMap<usize, usize> = keep.iter().enumerate().map(|(n, k)| (*k, n)).collect();
                let all: Vec<Node> = keep.iter().map(|n| m.nodes[*n].clone()).collect();
                let links: Vec<_> = m.links.iter().filter_map(|(a, b, k)| Some((*new.get(a)?, *new.get(b)?, *k))).collect();
                let on: HashSet<usize> = keep.iter().enumerate().filter(|(_, k)| m.of[**k].iter().all(|n| lit.contains(n))).map(|k| k.0).collect();
                if let Some(n) = self.unpin.take() {
                    Nodes::let_go(ui, "explorer", n);
                }
                let hit = Nodes::new("explorer", &all, &links).push(o.num("push") as f32).chosen(&on).show(ui);
                on_mark = hit.over.is_some();
                pin = hit.menu.filter(|n| Nodes::is_pinned(ui, "explorer", *n));
                // A folder or a tag stands for all that it is linked with. A frame around some of them chooses only what is in it.
                chosen = hit.clicked.or(hit.menu).map(|n| m.of[keep[n]].clone()).or(hit.range.map(|l| l.into_iter().filter(|n| m.hubs[keep[*n]].is_none()).flat_map(|n| m.of[keep[n]].clone()).collect())).or(hit.response.clicked().then(Vec::new));
                match hit.double.map(|n| (&m.hubs[keep[n]], &m.of[keep[n]])) {
                    Some((Some(h), _)) => hub = Some(h.clone()),
                    Some((None, of)) => open = of.first().copied(),
                    None => {}
                }
                resp = Some(hit.response);
            }
        }
        if let Some(r) = resp {
            if r.secondary_clicked() {
                (self.mark_menu, self.pinned) = (on_mark, pin);
            }
            if let Some(of) = chosen {
                let keep = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                // A right click on something that is selected is about all that is.
                let menu = r.secondary_clicked();
                if !(menu && (of.is_empty() || of.iter().all(|n| self.selected.contains(&l[*n].id)))) {
                    if !keep {
                        self.selected.clear();
                    }
                    self.selected.extend(of.iter().map(|n| l[*n].id.clone()));
                    self.active = of.first().map(|n| l[*n].clone());
                    self.cursor = None;
                    self.did.push(Did::Picked);
                }
            }
            if let Some(n) = open {
                self.did.push(Did::Open(l[n].clone(), How::Best));
            }
            if on_mark && !r.dragged() {
                r.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            match self.active.clone().filter(|_| self.mark_menu) { Some(a) => self.item_menu(&r, &a), None => self.ground_menu(&r) }
            self.drop_on(cx, &r);
        }
        self.made = made;
        if let Some(h) = hub {
            self.note();
            self.selected.clear();
            match h {
                Hub::Folder(at) => self.go_in(Tree::Folders, &at),
                Hub::Tag(s) => { self.ask.tags = vec![(s, true)]; self.did.push(Did::Changed); }
            }
        }
        // Only what is in there is shown from now on. "Back" leaves it again.
        if !into.is_empty() {
            self.note();
            into.into_iter().for_each(|(k, w)| self.ask.set_want(&k, w));
            self.selected.clear();
            self.did.push(Did::Changed);
        }
    }

    /// What the colors stand for. A click hides those with one of them. Returns the hidden ones.
    fn colors(&mut self, ui: &mut Ui, t: &Theme, p: &Paint) -> HashSet<usize> {
        if p.k.is_none() || p.names.len() < 2 {
            return HashSet::new();
        }
        let key = (self.kind_of_view(), p.k.as_ref().map(|k| k.name.clone()).unwrap_or_default());
        if self.hidden.0 != key {
            self.hidden = (key, HashSet::new());
        }
        if p.is_scale() {
            let title = p.k.as_ref().map(|k| k.title.clone()).unwrap_or_default();
            flow::row(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.label(egui::RichText::new(&title).font(t.small()).color(t.c.text_2));
                ui.add_space(4.0);
                for (n, (s, c)) in p.names.iter().enumerate() {
                    if n == 0 { ui.label(egui::RichText::new(s).font(t.small()).color(t.c.muted)); }
                    let (r, resp) = ui.allocate_exact_size(vec2(t.size.small * 1.5, t.size.small), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, *c);
                    resp.tip(s.as_str());
                    if n + 1 == p.names.len() && n > 0 { ui.label(egui::RichText::new(s).font(t.small()).color(t.c.muted)); }
                }
            });
            return HashSet::new();
        }
        graph::legend(ui, t, p.names.iter().take(24).map(|n| (n.0.as_str(), n.1)), &mut self.hidden.1);
        self.hidden.1.clone()
    }

    /// Where somebody has gone into, with the way back out.
    fn way_out(&mut self, ui: &mut Ui, t: &Theme) {
        if self.dive.is_empty() {
            return;
        }
        let mut to = None;
        flow::strip(ui, "way-out", |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if ui.add(Btn::new("All").icon("corner-left-up").flat().tip("Back to all groups")).clicked() {
                to = Some(0);
            }
            for (n, s) in self.dive.iter().enumerate() {
                ui.label(egui::RichText::new("›").font(t.font()).color(t.c.muted));
                let last = n + 1 == self.dive.len();
                if ui.add(Btn::new(s.as_str()).flat().on(last).tip(if last { "What is shown now" } else { "Back to this group" })).clicked() && !last {
                    to = Some(n + 1);
                }
            }
        });
        if let Some(n) = to {
            self.dive.truncate(n);
        }
    }

    /// A pie with its names beside it, or below it if there is little room. Also returns the part whose name was clicked twice.
    #[allow(clippy::too_many_arguments)]
    fn pie(&mut self, ui: &mut Ui, t: &Theme, cuts: &[Cut], lit: &HashSet<usize>, o: &Opts, say: &dyn Fn(f64) -> String) -> (graph::Hit<Vec<usize>>, Option<Vec<usize>>) {
        let s = shares(cuts, &HashSet::new(), lit);
        let sum: f64 = s.iter().map(|s| s.value).sum::<f64>().max(1e-12);
        let room = ui.available_size() - vec2(4.0, 6.0);
        let line = t.size.text * 1.65;
        let values = o.is("show", "values");
        let texts: Vec<(String, String)> = s.iter().map(|s| (s.name.clone(), if values { say(s.value) } else { format!("{:.0} %", s.value / sum * 100.0) })).collect();
        let w = |s: &str| metalcore::draw::line(ui, s, t.font(), t.c.text, 260.0).size().x;
        let (a, b) = (texts.iter().map(|t| w(&t.0)).fold(0.0, f32::max), texts.iter().map(|t| w(&t.1)).fold(0.0, f32::max));
        let names = 16.0 + a + 14.0 + b + 8.0;
        let beside = room.x > room.y.min(room.x * 0.6) + names + 20.0;
        let list = s.len() as f32 * line;
        let size = if beside { room.y.min(room.x - names - 24.0) } else { room.x.min(room.y - list.min(room.y * 0.45) - 10.0) }.max(70.0);
        let mut went = None;
        let mut legend = |ui: &mut Ui, high: f32| {
            ScrollArea::vertical().id_salt("names").max_height(high).auto_shrink([true, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (n, (name, text)) in texts.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(names, line), Sense::click());
                    if resp.hovered() || s[n].on {
                        ui.painter().rect_filled(r, t.round_small(), if s[n].on { t.c.accent.gamma_multiply(0.2) } else { t.c.hover });
                    }
                    ui.painter().rect_filled(Rect::from_center_size(pos2(r.min.x + 8.0, r.center().y), vec2(9.0, 9.0)), 2.0, s[n].color);
                    metalcore::draw::put(ui.painter(), r.with_min_x(r.min.x + 18.0), metalcore::draw::line(ui, name, t.font(), t.c.text, a + 1.0), t.c.text);
                    let g = metalcore::draw::line(ui, text, t.font(), t.c.text_2, b + 1.0);
                    let x = r.max.x - 6.0 - g.size().x;
                    metalcore::draw::put(ui.painter(), r.with_min_x(x), g, t.c.text_2);
                    if resp.clicked() {
                        went = Some((n, false));
                    }
                    if resp.double_clicked() {
                        went = Some((n, true));
                    }
                }
            });
        };
        let pie = |ui: &mut Ui| Rings::new("explorer", &s, size, say).hole(o.on("hole")).values(values).show(ui);
        let hit = if beside {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((room.x - size - 20.0 - names) / 2.0).max(0.0));
                let hit = ui.vertical(|ui| { ui.add_space(((room.y - size) / 2.0).max(0.0)); pie(ui) }).inner;
                ui.add_space(20.0);
                ui.vertical(|ui| { ui.add_space(((room.y - list) / 2.0).max(0.0)); legend(ui, room.y) });
                hit
            }).inner
        } else {
            ui.vertical_centered(|ui| {
                ui.add_space(((room.y - size - 10.0 - list) / 2.0).max(0.0));
                let hit = pie(ui);
                ui.add_space(10.0);
                let high = ui.available_height();
                ui.allocate_ui(vec2(names, high), |ui| legend(ui, high));
                hit
            }).inner
        };
        // A name does what its slice does.
        match went {
            Some((n, true)) => (hit, Some(vec![n])),
            Some((n, false)) => (graph::Hit { clicked: Some(vec![n]), ..hit }, None),
            None => (hit, None),
        }
    }
}

/// The largest ones, and one that stands for all others.
fn rest(mut l: Vec<Cut>, most: usize, t: &Theme) -> Vec<Cut> {
    if l.len() > most && most > 0 {
        let others = l.split_off(most - 1);
        let items: Vec<usize> = others.iter().flat_map(|c| c.items.iter().copied()).collect();
        l.push(Cut { name: format!("Other ({})", others.len()), value: others.iter().map(|c| c.value).sum(), color: mix(t.c.main, t.c.muted, 0.45), items, ..Default::default() });
    }
    l
}

/// As the graphs want them, without those whose color is hidden.
fn shares(l: &[Cut], off: &HashSet<usize>, lit: &HashSet<usize>) -> Vec<Share> {
    l.iter().filter(|c| !c.class.is_some_and(|c| off.contains(&c))).map(|c| {
        let parts = shares(&c.parts, off, lit);
        // A group is as large as what is still seen of it.
        let part = |l: f64, all: f64| if all > 0.0 { l / all } else { 1.0 };
        let value = if c.parts.is_empty() || off.is_empty() { c.value } else { c.value * part(parts.iter().map(|p| p.value).sum(), c.parts.iter().map(|p| p.value).sum()) };
        Share { name: c.name.clone(), value, color: c.color, on: !lit.is_empty() && !c.items.is_empty() && c.items.iter().all(|n| lit.contains(n)), parts }
    }).collect()
}

/// "2026-11-18T14:30", from microseconds by the clock on the wall.
pub fn wall_text(us: f64) -> String {
    let d = (us / DAY).floor() as i64;
    let (y, m, day) = graph::civil(d);
    format!("{y:04}-{m:02}-{day:02}T{}", graph::hour(us, us.rem_euclid(60e6) >= 1e6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_of_time() {
        let d = graph::days(2026, 11, 18) as f64 * DAY + 3600e6 * 14.5;
        let say = |p: Per| (wall_text(p.start(d)), wall_text(p.next(p.start(d))), p.say(p.start(d)));
        assert_eq!(say(Per::Hour), ("2026-11-18T14:00".into(), "2026-11-18T15:00".into(), "14:00".into()));
        assert_eq!(say(Per::Week), ("2026-11-16T00:00".into(), "2026-11-23T00:00".into(), "Nov 16".into()));
        assert_eq!(say(Per::Month), ("2026-11-01T00:00".into(), "2026-12-01T00:00".into(), "Nov 2026".into()));
        assert_eq!(say(Per::Quarter), ("2026-10-01T00:00".into(), "2027-01-01T00:00".into(), "Q4 2026".into()));
        assert_eq!(say(Per::Year), ("2026-01-01T00:00".into(), "2027-01-01T00:00".into(), "2026".into()));
        assert_eq!(Per::Month.want(Per::Month.start(d)).text("created"), "created:2026-11-01..2026-11-30");
    }

    #[test]
    fn stretches_of_numbers() {
        assert_eq!(bins(&[3.0, 12.0, 98.0]), (0..=10).map(|k| k as f64 * 10.0).collect::<Vec<_>>());
        assert_eq!(bins(&[5.0, 50.0, 90000.0]), [1.0, 10.0, 100.0, 1000.0, 10000.0, 100000.0]);
        let mut h = [10.0, 12.0, 11.0, 200.0];
        distinct(&mut h);
        assert!(h.iter().enumerate().all(|(i, a)| h[..i].iter().all(|b| (a - b).abs() > 20.0)), "{h:?}");
    }
}
