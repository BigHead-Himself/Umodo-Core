//! Graphs. All share the same frame: axes with round numbers or dates, a legend whose entries hide what they stand for, and
//! a tooltip that follows the mouse. Moments are microseconds since 1970 by the clock on the wall, so that nothing here has
//! to know of time zones.

use super::draw::{line, put};
use super::show::slice;
use crate::theme::{Theme, mix};
use crate::th;
use egui::{Align2, Color32, Id, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use std::collections::HashSet;

/// Values that belong together.
#[derive(Clone, Debug, Default)]
pub struct Series {
    pub name: String,
    pub color: Color32,
    pub points: Vec<[f64; 2]>,
    /// Without a line between them.
    pub dots: bool,
}

impl Series {
    pub fn new(name: impl Into<String>, color: Color32, points: Vec<[f64; 2]>) -> Series {
        Series { name: name.into(), color, points, dots: false }
    }
    /// Only dots, without a line between them.
    pub fn dots(mut self) -> Series {
        self.dots = true;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    #[default]
    Line,
    /// A value holds until the next one.
    Steps,
    Area,
    /// Areas on top of each other.
    Stack,
    Bars,
    /// Bars on top of each other.
    Pile,
}

pub struct Tick {
    pub at: f64,
    pub text: String,
    /// A new day, month or year begins.
    pub strong: bool,
}

const SECOND: f64 = 1e6;
const DAY: f64 = 86400.0 * SECOND;

/// Year, month and day of a day since 1970.
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = ((doy - (153 * mp + 2) / 5 + 1) as u32, if mp < 10 { mp + 3 } else { mp - 9 } as u32);
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The other way around.
pub fn days(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Monday is 0.
pub fn weekday(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

/// "14:30", with seconds if they matter.
pub fn hour(us: f64, seconds: bool) -> String {
    let s = (us.rem_euclid(DAY) / SECOND).floor() as i64;
    if seconds { format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 3600, s / 60 % 60) }
}

/// "Wed Nov 18", with the time if it isn't midnight.
pub fn moment(us: f64) -> String {
    let d = (us / DAY).floor() as i64;
    let (y, m, day) = civil(d);
    let date = format!("{} {} {day}, {y}", WEEKDAYS[weekday(d)], MONTHS[m as usize - 1]);
    if us.rem_euclid(DAY) < 1.0 { date } else { format!("{date} {}", hour(us, us.rem_euclid(60.0 * SECOND) >= SECOND)) }
}

/// Where a ruler of time has its marks, no closer than `least` points.
pub fn time_ticks(from: f64, to: f64, wide: f32, least: f32) -> Vec<Tick> {
    let mut out = vec![];
    if to <= from || wide <= 0.0 {
        return out;
    }
    let want = (to - from) / (wide / least).max(1.0) as f64;
    const STEPS: [f64; 20] = [0.001, 0.01, 0.1, 1.0, 5.0, 15.0, 30.0, 60.0, 300.0, 900.0, 1800.0, 3600.0, 7200.0, 10800.0, 21600.0, 43200.0, 86400.0, 172800.0, 604800.0, 1209600.0];
    if let Some(step) = STEPS.iter().map(|s| s * SECOND).find(|s| *s >= want) {
        // Weeks begin on Mondays.
        let shift = if step >= 604800.0 * SECOND { 4.0 * DAY } else { 0.0 };
        let mut at = ((from - shift) / step).ceil() * step + shift;
        while at <= to && out.len() < 400 {
            let midnight = at.rem_euclid(DAY) < 1.0;
            let day = (at / DAY).round() as i64;
            let (y, m, d) = civil(day);
            let (text, strong) = if step >= DAY {
                let first = d <= if step > 2.0 * DAY { 7 } else { (step / DAY) as u32 };
                if first { (if m == 1 { format!("{y}") } else { MONTHS[m as usize - 1].to_string() }, true) } else if step <= 2.0 * DAY { (format!("{} {d}", WEEKDAYS[weekday(day)]), false) } else { (format!("{} {d}", MONTHS[m as usize - 1]), false) }
            } else if midnight {
                (format!("{} {d}", WEEKDAYS[weekday(day)]), true)
            } else if step < SECOND {
                (format!("{:.3}", at.rem_euclid(60.0 * SECOND) / SECOND), false)
            } else {
                (hour(at, step < 60.0 * SECOND), false)
            };
            out.push(Tick { at, text, strong });
            at += step;
        }
        return out;
    }
    // Months and years are not all of the same length.
    let months = [1i64, 3, 6, 12, 24, 60, 120, 240, 600, 1200].into_iter().find(|m| *m as f64 * 28.0 * DAY >= want).unwrap_or(1200);
    let (y, m, _) = civil((from / DAY).floor() as i64);
    let mut n = (y * 12 + m as i64 - 1).div_euclid(months) * months;
    loop {
        let (y, m) = (n.div_euclid(12), n.rem_euclid(12) as u32 + 1);
        let at = days(y, m, 1) as f64 * DAY;
        if at > to || out.len() > 400 {
            return out;
        }
        if at >= from {
            out.push(Tick { at, text: if m == 1 { y.to_string() } else { MONTHS[m as usize - 1].into() }, strong: m == 1 });
        }
        n += months;
    }
}

/// What the numbers of an axis count, so that its marks are round: a megabyte has 1024 kilobytes, a minute 60 seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Counts {
    #[default]
    Things,
    /// There are no halves of them.
    Whole,
    Bytes,
    Seconds,
    /// Days and hours, as microseconds since 1970.
    Moments,
}

impl Counts {
    /// A round number that is at least so large.
    pub fn nice(self, least: f64) -> f64 {
        const SECONDS: [f64; 19] = [1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0, 7200.0, 10800.0, 21600.0, 43200.0, 86400.0, 172800.0];
        let enough = |s: &f64| *s >= least * 0.999;
        match self {
            Counts::Whole => nice(least.max(1.0)).ceil(),
            // So that a few of them make up one of the next unit: 256 KB, 512 KB, 768 KB, 1 MB.
            Counts::Bytes => 2f64.powf((least.max(1.0) * 0.999).log2().ceil()),
            Counts::Seconds if least > 1.0 => SECONDS.into_iter().find(enough).unwrap_or_else(|| nice(least / 86400.0) * 86400.0),
            _ => nice(least),
        }
    }

    /// The marks of an axis on which each step is about ten times the one before it, so many decades from here.
    fn decade(self, k: i32) -> f64 {
        match self { Counts::Bytes if k > 0 => 10f64.powi(k % 3) * 1024f64.powi(k / 3), _ => 10f64.powi(k) }
    }

    /// The last of them that isn't larger than this.
    fn decade_below(self, v: f64) -> i32 {
        let k = v.max(1e-300).log10().floor() as i32;
        if self.decade(k) > v { k - 1 } else { k }
    }
}

/// A round number that is at least so large: 1, 2, 2.5 or 5, or ten times that, and so on.
pub fn nice(least: f64) -> f64 {
    let p = 10f64.powf(least.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|k| k * p).find(|s| *s >= least * 0.999).unwrap_or(least)
}

/// Round numbers between two values.
pub fn ticks(from: f64, to: f64, count: f64) -> Vec<Tick> {
    ticks_of(Counts::Things, from, to, count)
}

pub fn ticks_of(what: Counts, from: f64, to: f64, count: f64) -> Vec<Tick> {
    if to <= from || !(to - from).is_finite() {
        return vec![];
    }
    let mut step = what.nice((to - from) / count.max(1.0));
    // Quarters of a megabyte can't be told apart as "1.2 MB" and "1.5 MB".
    if what == Counts::Bytes && to > 1.0 {
        let unit = 1024f64.powf(to.log(1024.0).floor());
        step = if to > unit * 1.01 { step.max(unit / 2.0) } else { step };
    }
    let first = (from / step).ceil() as i64;
    let last = (to / step + 1e-9).floor() as i64;
    (first..=last.min(first + 200)).map(|i| Tick { at: i as f64 * step, text: short(i as f64 * step, step), strong: i == 0 }).collect()
}

/// A number as short as the step between two marks allows: 1200000 is "1.2 M".
pub fn short(v: f64, step: f64) -> String {
    let (k, unit) = match v.abs().max(step) {
        x if x >= 1e9 => (1e9, " G"),
        x if x >= 1e6 => (1e6, " M"),
        x if x >= 1e4 => (1e3, " k"),
        _ => (1.0, ""),
    };
    let s = step / k;
    let digits = if s >= 1.0 && (v / k).fract().abs() < 1e-9 { 0 } else { (-s.max(1e-9).log10()).ceil().clamp(0.0, 6.0) as usize + usize::from(s < 1.0 && (s * 10f64.powi((-s.log10()).ceil() as i32)).fract() > 1e-6) };
    let t = format!("{:.digits$}", v / k);
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t };
    format!("{}{unit}", if t == "-0" { "0".into() } else { t })
}

/// What the mouse did with a graph.
pub struct Graphed {
    pub response: Response,
    /// The series and its point under the mouse.
    pub over: Option<(usize, usize)>,
    pub clicked: Option<(usize, usize)>,
    pub double: Option<(usize, usize)>,
    /// From where to where somebody dragged along the axis, if that chooses something.
    pub range: Option<(f64, f64)>,
}

/// How values that can't be compared stand beside each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ranges {
    /// All share one axis.
    #[default]
    Shared,
    /// Each goes from its lowest to its highest value, so that only their shapes are compared.
    Normal,
    /// Each has an axis of its own, in its color.
    Own,
}

/// From where to where an axis goes.
#[derive(Clone, Copy, Debug)]
struct Axis {
    lo: f64,
    hi: f64,
    log: bool,
    counts: Counts,
}

impl Axis {
    fn part(&self, v: f64) -> f32 {
        if self.log {
            let l = |v: f64| v.max(self.lo).log10();
            ((l(v) - l(self.lo)) / (l(self.hi) - l(self.lo)).max(1e-9)) as f32
        } else {
            ((v - self.lo) / (self.hi - self.lo)) as f32
        }
    }
    fn at(&self, part: f32) -> f64 {
        if self.log { 10f64.powf(self.lo.log10() + part as f64 * (self.hi.log10() - self.lo.log10())) } else { self.lo + part as f64 * (self.hi - self.lo) }
    }
    fn ticks(&self, count: f64) -> Vec<Tick> {
        if self.log { log_ticks(self.counts, self.lo, self.hi, count) } else if self.counts == Counts::Moments { time_ticks(self.lo, self.hi, count as f32, 1.0) } else { ticks_of(self.counts, self.lo, self.hi, count) }
    }
}

/// Each step is ten times the one before it. If there are few of them, 2 and 5 stand between.
fn log_ticks(what: Counts, from: f64, to: f64, count: f64) -> Vec<Tick> {
    let (a, b) = (what.decade_below(from), what.decade_below(to) + 1);
    let every = (((b - a) as f64 / count).ceil() as i32).max(1);
    let few = ((b - a) as f64) * 3.0 <= count + 1.0;
    let mut out = vec![];
    for k in (a..=b).filter(|k| (k - a) % every == 0) {
        for (m, strong) in [(1.0, true), (2.0, false), (5.0, false)] {
            let at = m * what.decade(k);
            if at >= from * 0.999 && at <= to * 1.001 && (m == 1.0 || few) {
                out.push(Tick { at, text: short(at, at), strong });
            }
        }
    }
    out
}

/// A line across a graph.
#[derive(Clone, Copy, Debug)]
struct Goal<'a>(f64, &'a str);

pub struct Graph<'a> {
    id: &'a str,
    series: &'a [Series],
    form: Form,
    names: &'a [String],
    time: bool,
    unit: &'a str,
    x_title: &'a str,
    y_title: &'a str,
    goals: Vec<Goal<'a>>,
    legend: bool,
    high: f32,
    from_zero: bool,
    say: Option<&'a dyn Fn(f64) -> String>,
    says: Vec<&'a dyn Fn(f64) -> String>,
    flip: bool,
    log: bool,
    ranges: Ranges,
    points: Option<bool>,
    smooth: bool,
    values: bool,
    shares: bool,
    picks: bool,
    chosen: &'a [f64],
    counts: Vec<Counts>,
}

impl<'a> Graph<'a> {
    pub fn new(id: &'a str, series: &'a [Series]) -> Graph<'a> {
        Graph {
            id, series, form: Form::Line, names: &[], time: false, unit: "", x_title: "", y_title: "", goals: vec![], legend: true, high: 0.0, from_zero: true, say: None, says: vec![],
            flip: false, log: false, ranges: Ranges::Shared, points: None, smooth: false, values: false, shares: false, picks: false, chosen: &[], counts: vec![],
        }
    }
    pub fn form(mut self, f: Form) -> Self {
        self.form = f;
        self
    }
    /// The places on the axis at the bottom have names; x counts them.
    pub fn names(mut self, n: &'a [String]) -> Self {
        self.names = n;
        self
    }
    /// x is a moment.
    pub fn time(mut self) -> Self {
        self.time = true;
        self
    }
    pub fn unit(mut self, u: &'a str) -> Self {
        self.unit = u;
        self
    }
    pub fn titles(mut self, x: &'a str, y: &'a str) -> Self {
        (self.x_title, self.y_title) = (x, y);
        self
    }
    /// A line across: a goal, a limit, an average.
    pub fn goal(mut self, v: f64, text: &'a str) -> Self {
        self.goals.push(Goal(v, text));
        self
    }
    pub fn no_legend(mut self) -> Self {
        self.legend = false;
        self
    }
    pub fn high(mut self, h: f32) -> Self {
        self.high = h;
        self
    }
    /// The axis at the left begins where the values do.
    pub fn floating(mut self) -> Self {
        self.from_zero = false;
        self
    }
    /// How values are written, if not as numbers.
    pub fn say(mut self, f: &'a dyn Fn(f64) -> String) -> Self {
        self.say = Some(f);
        self
    }
    /// How those of each series are written, if they are not all of the same kind.
    pub fn says(mut self, l: Vec<&'a dyn Fn(f64) -> String>) -> Self {
        self.says = l;
        self
    }
    /// What the numbers of each series count. One alone is for all of them.
    pub fn counts(mut self, l: Vec<Counts>) -> Self {
        self.counts = l;
        self
    }
    /// It lies on its side: the places are below each other, and the values go to the right.
    pub fn flip(mut self, f: bool) -> Self {
        self.flip = f;
        self
    }
    /// Each step upwards is ten times the one before it.
    pub fn log(mut self, l: bool) -> Self {
        self.log = l;
        self
    }
    pub fn ranges(mut self, r: Ranges) -> Self {
        self.ranges = r;
        self
    }
    /// A dot for each value: always, never, or if there are few.
    pub fn points(mut self, p: Option<bool>) -> Self {
        self.points = p;
        self
    }
    pub fn smooth(mut self, s: bool) -> Self {
        self.smooth = s;
        self
    }
    /// The numbers stand on their marks.
    pub fn values(mut self, v: bool) -> Self {
        self.values = v;
        self
    }
    /// What is on top of each other makes up 100 %.
    pub fn shares(mut self, s: bool) -> Self {
        self.shares = s;
        self
    }
    /// Dragging chooses what it covers, instead of looking closer.
    pub fn picks(mut self) -> Self {
        self.picks = true;
        self
    }
    /// The places on the axis that are chosen.
    pub fn chosen(mut self, l: &'a [f64]) -> Self {
        self.chosen = l;
        self
    }

    fn write(&self, series: Option<usize>, v: f64, step: f64) -> String {
        match (series.and_then(|n| self.says.get(n)).copied().or(self.say), self.unit) {
            (Some(f), _) => f(v),
            (None, "") => short(v, step),
            (None, u) => format!("{} {u}", short(v, step)),
        }
    }

    pub fn show(self, ui: &mut Ui) -> Graphed {
        ui.vertical(|ui| self.draw(ui)).inner
    }

    fn draw(self, ui: &mut Ui) -> Graphed {
        let t = th(ui);
        let id = Id::unique(("graph", self.id));
        let mut off: HashSet<usize> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        if self.legend && self.series.len() > 1 {
            let before = ui.cursor().min.y;
            legend(ui, &t, self.series.iter().map(|s| (s.name.as_str(), s.color)), &mut off);
            let _ = before;
            ui.data_mut(|d| d.insert_temp(id, off.clone()));
        }
        let high = if self.high > 0.0 { self.high } else { ui.available_height().clamp(90.0, 4000.0) };
        let (all, response) = ui.allocate_exact_size(vec2(ui.available_width().max(40.0), high), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {}", self.id)));
        let none = |response: Response| Graphed { response, over: None, clicked: None, double: None, range: None };
        let on: Vec<(usize, &Series)> = self.series.iter().enumerate().filter(|(i, s)| !off.contains(i) && !s.points.is_empty()).collect();
        if on.is_empty() {
            ui.painter().text(all.center(), Align2::CENTER_CENTER, "Nothing to show yet", t.font(), t.c.faint);
            return none(response);
        }
        let bars = matches!(self.form, Form::Bars | Form::Pile);
        let piled = matches!(self.form, Form::Stack | Form::Pile);
        // Where each point starts and ends in height: on top of the ones before it, if they are piled.
        let mut whole: std::collections::BTreeMap<u64, f64> = Default::default();
        for [x, y] in on.iter().flat_map(|s| &s.1.points).filter(|p| p[1].is_finite()) {
            *whole.entry(x.to_bits()).or_default() += y.abs();
        }
        // Where nothing is, there are no shares either.
        let share = |x: f64, y: f64| if !self.shares { y } else { match whole.get(&x.to_bits()) { Some(w) if *w > 1e-12 => y / w * 100.0, _ => f64::NAN } };
        let mut tops: Vec<Vec<(f64, f64, f64)>> = vec![];
        let mut sums: std::collections::BTreeMap<u64, f64> = Default::default();
        for (_, s) in &on {
            tops.push(s.points.iter().map(|[x, y]| {
                let y = if y.is_finite() || !piled { share(*x, *y) } else { 0.0 };
                let base = if piled && y.is_finite() { let b = sums.entry(x.to_bits()).or_default(); let was = *b; *b += y; was } else { 0.0 };
                (*x, base, base + y)
            }).collect());
        }
        let each = || tops.iter().flatten().filter(|p| p.2.is_finite());
        let (mut x0, mut x1) = (each().map(|p| p.0).fold(f64::MAX, f64::min), each().map(|p| p.0).fold(f64::MIN, f64::max));
        if x0 > x1 {
            return none(response);
        }
        if !self.names.is_empty() {
            (x0, x1) = (0.0, self.names.len() as f64 - 1.0);
        }
        // How far apart points are, for the width of bars.
        let step = if bars {
            let mut xs: Vec<f64> = each().map(|p| p.0).collect();
            xs.sort_by(f64::total_cmp);
            xs.dedup();
            xs.windows(2).map(|w| w[1] - w[0]).fold(f64::MAX, f64::min).min(if self.time { DAY * 400.0 } else { 1e18 })
        } else { 0.0 };
        let step = if step >= 1e17 { if self.time { DAY } else { 1.0 } } else { step };
        if bars {
            (x0, x1) = (x0 - step * 0.5, x1 + step * 0.5);
        }
        if x1 <= x0 {
            (x0, x1) = (x0 - 0.5, x1 + 0.5);
        }
        let ends = (x0, x1);
        // A closer look, until a double click shows everything again.
        let zid = id.with("zoom");
        if let Some((a, b)) = ui.data(|d| d.get_temp::<(f64, f64)>(zid)) {
            (x0, x1) = (a, b);
        }
        let several = self.ranges != Ranges::Shared && !piled && on.len() > 1;
        let count = (if self.flip { all.width() / 80.0 } else { all.height() / 44.0 }).clamp(2.0, 9.0) as f64;
        let counts = |k: usize| self.counts.get(k).or(self.counts.first().filter(|_| self.counts.len() == 1)).copied().unwrap_or_default();
        let axis = |l: &[(f64, f64, f64)], goals: bool, counts: Counts| {
            let l = || l.iter().filter(|p| p.2.is_finite());
            let mut hi = l().map(|p| p.1.max(p.2)).fold(f64::MIN, f64::max);
            if self.log {
                let least = l().map(|p| p.2).filter(|v| *v > 0.0).fold(f64::MAX, f64::min);
                let lo = counts.decade(if least == f64::MAX { 0 } else { counts.decade_below(least) });
                let hi = self.goals.iter().filter(|_| goals).map(|g| g.0).fold(hi, f64::max).max(lo * 5.0);
                // Numbers on the marks need room above the highest one.
                let hi = if self.values { hi * (hi / lo).powf(0.12) } else { hi * 1.15 };
                return Axis { lo, hi, log: true, counts };
            }
            let mut lo = l().map(|p| p.1.min(p.2)).fold(f64::MAX, f64::min).min(0.0);
            if !self.from_zero && !bars {
                lo = l().map(|p| p.2).fold(f64::MAX, f64::min);
                let room = (hi - lo).max(hi.abs() * 0.02).max(1e-9) * 0.12;
                (lo, hi) = (lo - room, hi + room);
            }
            for g in self.goals.iter().filter(|_| goals) {
                (lo, hi) = (lo.min(g.0), hi.max(g.0 * 1.04));
            }
            if hi <= lo {
                hi = lo + 1.0;
            }
            if self.shares {
                return Axis { lo: 0.0, hi: 100.0, log: false, counts: Counts::Things };
            }
            if self.from_zero && hi > 0.0 {
                hi = hi.max(ticks_of(counts, lo, hi, count).last().map_or(hi, |m| m.at)) + (hi - lo) * if self.values { 0.1 } else { 0.04 };
            }
            Axis { lo, hi, log: false, counts }
        };
        let axes: Vec<Axis> = if several { tops.iter().zip(&on).map(|(l, s)| axis(l, false, counts(s.0))).collect() } else { vec![axis(&tops.concat(), true, if self.counts.len() == 1 { self.counts[0] } else { Counts::Things })] };
        let axis = |k: usize| axes[if several { k } else { 0 }];
        // What is written along the axes, and how much room that takes.
        let labels: Vec<Vec<(f64, bool, std::sync::Arc<egui::Galley>)>> = axes.iter().enumerate().map(|(k, a)| {
            if self.ranges == Ranges::Normal && several {
                return vec![];
            }
            let l = a.ticks(count);
            let gap = if l.len() > 1 { l[1].at - l[0].at } else { 1.0 };
            let ink = if several { on[k].1.color } else { t.c.muted };
            l.into_iter().map(|m| { let s = if self.shares { format!("{:.0} %", m.at) } else { self.write(if several { Some(on[k].0) } else { None }, m.at, if a.log { m.at } else { gap }) }; (m.at, m.strong, line(ui, &s, t.small(), ink, 90.0)) }).collect()
        }).collect();
        let wide = |l: &[(f64, bool, std::sync::Arc<egui::Galley>)]| l.iter().map(|g| g.2.size().x).fold(0.0, f32::max) + 8.0;
        let small = t.size.small;
        let title = |s: &str| if s.is_empty() { 0.0 } else { small + 4.0 };
        let (side, under) = if self.flip { (self.x_title, self.y_title) } else { (self.y_title, self.x_title) };
        let (left, right, down) = if self.flip {
            let names = self.names.iter().map(|n| line(ui, n, t.small(), t.c.muted, (all.width() * 0.34).max(40.0)).size().x).fold(if self.names.is_empty() { 56.0 } else { 0.0 }, f32::max);
            (names + 10.0 + title(side), 12.0, (small + 6.0) * axes.len().max(1) as f32 + 2.0 + title(under))
        } else {
            (wide(&labels[0]) + title(side), 6.0 + labels.iter().skip(1).map(|l| wide(l)).sum::<f32>(), small + 8.0 + title(under))
        };
        let above = if self.values && !flip_only(self.form, self.flip) { small + 6.0 } else { 6.0 };
        let r = Rect::from_min_max(all.min + vec2(left, above), all.max - vec2(right + if self.flip && self.values && !piled { 40.0 } else { 0.0 }, down));
        if r.width() < 10.0 || r.height() < 10.0 {
            return none(response);
        }
        let flip = self.flip;
        let long = if flip { r.height() } else { r.width() };
        let along = |x: f64| ((x - x0) / (x1 - x0)) as f32 * long;
        let at = |k: usize, x: f64, y: f64| {
            let (u, v) = (along(x), axis(k).part(y));
            if flip { pos2(r.min.x + v * r.width(), r.min.y + u) } else { pos2(r.min.x + u, r.max.y - v * r.height()) }
        };
        let p = ui.painter();
        // The values, with a line across for each of the first axis.
        let mut off_side = 0.0;
        for (k, l) in labels.iter().enumerate() {
            for (m, strong, g) in l {
                let q = at(k, x0, *m);
                let s = Stroke::new(1.0, if *strong && !self.log { t.c.border_strong } else { mix(t.c.main, t.c.border, 0.6) });
                let c = if several { on[k].1.color } else { t.c.muted };
                if flip {
                    if k == 0 {
                        p.vline(q.x.round() + 0.5, r.y_range(), s);
                    }
                    p.galley(pos2((q.x - g.size().x / 2.0).clamp(all.min.x, all.max.x - g.size().x), r.max.y + 4.0 + k as f32 * (small + 6.0)), g.clone(), c);
                } else {
                    if k == 0 {
                        p.hline(r.x_range(), q.y.round() + 0.5, s);
                    }
                    let x = if k == 0 { r.min.x - 6.0 - g.size().x } else { r.max.x + off_side + 6.0 };
                    p.galley(pos2(x, q.y - g.size().y / 2.0), g.clone(), c);
                }
            }
            off_side += if k > 0 { wide(l) } else { 0.0 };
        }
        // The places along the other axis.
        if self.time {
            for m in time_ticks(x0, x1, long, if flip { 24.0 } else { 62.0 }) {
                let u = along(m.at).round() + 0.5;
                let g = line(ui, &m.text, t.small(), if m.strong { t.c.text } else { t.c.muted }, 80.0);
                let w = g.size();
                if flip {
                    p.hline(r.min.x - 4.0..=r.min.x, r.min.y + u, Stroke::new(1.0, t.c.border_strong));
                    p.galley(pos2(r.min.x - 7.0 - w.x, (r.min.y + u - w.y / 2.0).clamp(all.min.y, all.max.y - w.y)), g, t.c.muted);
                } else {
                    p.vline(r.min.x + u, r.max.y..=r.max.y + 4.0, Stroke::new(1.0, t.c.border_strong));
                    p.galley(pos2((r.min.x + u - w.x / 2.0).clamp(all.min.x, all.max.x - w.x), r.max.y + 5.0), g, t.c.muted);
                }
            }
        } else if !self.names.is_empty() {
            let one = long / ((x1 - x0) as f32).max(1.0);
            let every = ((if flip { small + 5.0 } else { 46.0 }) / one).ceil().max(1.0) as usize;
            for (i, n) in self.names.iter().enumerate().step_by(every) {
                let u = along(i as f64);
                if u < -1.0 || u > long + 1.0 {
                    continue;
                }
                if flip {
                    let g = line(ui, n, t.small(), t.c.muted, left - 10.0 - title(side));
                    p.galley(pos2(r.min.x - 7.0 - g.size().x, r.min.y + u - g.size().y / 2.0), g, t.c.muted);
                } else {
                    let g = line(ui, n, t.small(), t.c.muted, (one * every as f32 - 6.0).max(24.0));
                    p.galley(pos2(r.min.x + u - g.size().x / 2.0, r.max.y + 5.0), g, t.c.muted);
                }
            }
        } else {
            for m in ticks(x0, x1, (long / if flip { 34.0 } else { 70.0 }).max(1.0) as f64) {
                let u = along(m.at);
                if flip { p.text(pos2(r.min.x - 7.0, r.min.y + u), Align2::RIGHT_CENTER, &m.text, t.small(), t.c.muted); } else { p.text(pos2(r.min.x + u, r.max.y + 5.0), Align2::CENTER_TOP, &m.text, t.small(), t.c.muted); }
            }
        }
        if !under.is_empty() {
            p.text(pos2(r.center().x, all.max.y), Align2::CENTER_BOTTOM, under, t.small(), t.c.text_2);
        }
        if !side.is_empty() {
            super::nest::upwards(ui, pos2(all.min.x + small * 0.7, r.center().y), side, t.small(), t.c.text_2, r.height());
        }
        let c = p.with_clip_rect(r.expand2(vec2(3.0, 3.0)).intersect(p.clip_rect()));
        let mouse = response.hover_pos().filter(|m| r.expand(4.0).contains(*m));
        let back = |m: Pos2| x0 + ((if flip { m.y - r.min.y } else { m.x - r.min.x }) / long) as f64 * (x1 - x0);
        // The place on the axis that the mouse is nearest to.
        let near = mouse.map(|m| {
            let x = back(m);
            each().map(|p| p.0).min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs())).unwrap_or(x)
        });
        let wide = (step / (x1 - x0)) as f32 * long;
        // A strip across the graph, at a place on the axis.
        let strip = |x: f64, w: f32| if flip { Rect::from_center_size(pos2(r.center().x, r.min.y + along(x)), vec2(r.width(), w)) } else { Rect::from_center_size(pos2(r.min.x + along(x), r.center().y), vec2(w, r.height())) };
        for x in self.chosen {
            c.rect_filled(strip(*x, if bars { wide } else { 7.0 }), 0.0, t.c.accent.gamma_multiply(0.2));
        }
        if let Some(x) = near {
            if bars {
                c.rect_filled(strip(x, wide), 0.0, t.c.text.gamma_multiply(0.05));
            } else {
                c.rect_filled(strip(x, 1.0), 0.0, t.c.border_strong);
            }
        }
        // Where a number is written: outside of its mark, or inside if something else is there.
        let mut numbers: Vec<(Pos2, Align2, String, Color32)> = vec![];
        for (k, ((i, s), l)) in on.iter().zip(&tops).enumerate() {
            let said = |n: usize| if self.shares { format!("{:.0} %", l[n].2 - l[n].1) } else { self.write(Some(*i), s.points[n][1], s.points[n][1].abs() / 100.0) };
            if bars {
                let n = if self.form == Form::Bars { on.len() as f32 } else { 1.0 };
                let one = (wide * 0.76 / n).max(1.0);
                for (nth, (x, a, b)) in l.iter().enumerate().filter(|p| p.1.2.is_finite()) {
                    let shift = if self.form == Form::Bars { (k as f32 - (n - 1.0) / 2.0) * one } else { 0.0 };
                    let (from, to) = (at(k, *x, if self.log { axis(k).lo } else { *a }), at(k, *x, *b));
                    let gap = f32::from(n > 1.0 && one > 4.0);
                    let q = if flip { Rect::from_two_pos(pos2(from.x, from.y + shift - one / 2.0), pos2(to.x, to.y + shift + one / 2.0 - gap)) } else { Rect::from_two_pos(pos2(from.x + shift - one / 2.0, from.y), pos2(to.x + shift + one / 2.0 - gap, to.y)) };
                    let size = if flip { q.width() } else { q.height() };
                    if !q.intersects(r) || size <= 0.2 {
                        continue;
                    }
                    let round = if piled { 0 } else { (one * 0.18).min(3.0) as u8 };
                    let round = if flip { egui::CornerRadius { ne: round, se: round, nw: 0, sw: 0 } } else { egui::CornerRadius { nw: round, ne: round, sw: 0, se: 0 } };
                    c.rect_filled(q, round, if near == Some(*x) { mix(s.color, t.c.text_strong, 0.15) } else { s.color });
                    if self.values {
                        let text = said(nth);
                        let (w, h) = { let g = line(ui, &text, t.small(), t.c.text, 200.0); (g.size().x, g.size().y) };
                        if piled {
                            if q.width() >= w + 2.0 && q.height() >= h - 2.0 {
                                numbers.push((q.center(), Align2::CENTER_CENTER, text, super::lanes::on(s.color)));
                            }
                        } else if flip && one >= h - 4.0 {
                            numbers.push((pos2(q.max.x + 4.0, q.center().y), Align2::LEFT_CENTER, text, t.c.text_2));
                        } else if !flip && one + gap * 3.0 >= w - 6.0 {
                            numbers.push((pos2(q.center().x, q.min.y - 1.0), Align2::CENTER_BOTTOM, text, t.c.text_2));
                        }
                    }
                }
                continue;
            }
            // Where nothing is known, the line has a gap. Shares go on to the next place that has some.
            let runs: Vec<Vec<(f64, f64, f64)>> = if self.shares { vec![l.iter().filter(|p| p.2.is_finite()).copied().collect()] } else { l.split(|p| !p.2.is_finite()).map(<[_]>::to_vec).collect() };
            for run in runs.iter().filter(|l| !l.is_empty()) {
                let mut top: Vec<Pos2> = vec![];
                let mut low: Vec<Pos2> = vec![];
                for (x, a, b) in run {
                    let (hi, lo) = (at(k, *x, *b), at(k, *x, if self.log { axis(k).lo } else { *a }));
                    if self.form == Form::Steps && let Some(q) = top.last().copied() {
                        let turn = if flip { pos2(q.x, hi.y) } else { pos2(hi.x, q.y) };
                        top.push(turn);
                        low.push(if flip { pos2(lo.x, hi.y) } else { pos2(hi.x, lo.y) });
                    }
                    top.push(hi);
                    low.push(lo);
                }
                let marks = top.clone();
                if self.smooth && self.form != Form::Steps {
                    (top, low) = (curve(&top, flip), curve(&low, flip));
                }
                if matches!(self.form, Form::Area | Form::Stack) {
                    let mut m = Mesh::default();
                    for (i, (a, b)) in top.iter().zip(&low).enumerate() {
                        m.colored_vertex(*a, s.color.gamma_multiply(if piled { 0.75 } else { 0.38 }));
                        m.colored_vertex(*b, s.color.gamma_multiply(if piled { 0.75 } else { 0.05 }));
                        if i > 0 {
                            let k = i as u32 * 2;
                            m.add_triangle(k - 2, k - 1, k);
                            m.add_triangle(k - 1, k, k + 1);
                        }
                    }
                    c.add(Shape::mesh(m));
                }
                if s.dots || run.len() == 1 || self.points.unwrap_or(l.len() as f32 * 9.0 < long) {
                    marks.iter().for_each(|q| { c.circle_filled(*q, 2.6, s.color); });
                }
                if !s.dots {
                    c.add(Shape::line(top, Stroke::new(1.8, s.color)));
                }
            }
            if self.values {
                let mut last = f32::MIN;
                let mut same = None;
                for (n, (x, _, b)) in l.iter().enumerate().filter(|p| p.1.2.is_finite()) {
                    let q = at(k, *x, *b);
                    let text = said(n);
                    // As long as nothing changes, it is said once. Of many, those on the axis say it by lying there.
                    if same.as_ref() == Some(&text) || *b == 0.0 && l.len() > 20 {
                        continue;
                    }
                    let need = if flip { small + 2.0 } else { line(ui, &text, t.small(), t.c.text, 200.0).size().x + 6.0 };
                    let u = along(*x);
                    if u - last >= need {
                        last = u;
                        same = Some(text.clone());
                        numbers.push(if flip { (q + vec2(6.0, 0.0), Align2::LEFT_CENTER, text, t.c.text_2) } else { (q - vec2(0.0, 4.0), Align2::CENTER_BOTTOM, text, t.c.text_2) });
                    }
                }
            }
        }
        let mut taken: Vec<Rect> = vec![];
        for (q, a, s, ink) in numbers {
            let g = line(ui, &s, t.small(), ink, 200.0);
            let place = a.anchor_size(q, g.size());
            // One at an edge moves inwards rather than being cut. None is on top of another one.
            let place = Rect::from_min_size(pos2(place.min.x.clamp(all.min.x, (all.max.x - g.size().x).max(all.min.x)), place.min.y.max(all.min.y)), g.size());
            if r.expand(4.0).contains(q) && !taken.iter().any(|k| k.intersects(place)) {
                taken.push(place.shrink2(vec2(-2.0, 1.0)));
                p.galley(place.min, g, ink);
            }
        }
        for g in self.goals.iter().filter(|_| !several) {
            let q = at(0, x0, g.0);
            let (a, b) = if flip { (pos2(q.x, r.min.y), pos2(q.x, r.max.y)) } else { (pos2(r.min.x, q.y), pos2(r.max.x, q.y)) };
            c.extend(Shape::dashed_line(&[a, b], Stroke::new(1.4, t.c.star), 6.0, 4.0));
            if flip { p.text(pos2(q.x + 3.0, r.max.y - 2.0), Align2::LEFT_BOTTOM, g.1, t.small(), t.c.star); } else { p.text(pos2(r.max.x - 3.0, q.y - 2.0), Align2::RIGHT_BOTTOM, g.1, t.small(), t.c.star); }
        }
        // Which series is nearest to the mouse there.
        let mut over = None;
        if let (Some(x), Some(m)) = (near, mouse) {
            let mut rows: Vec<(usize, usize, f64, Pos2)> = vec![];
            for (k, ((i, _), l)) in on.iter().zip(&tops).enumerate() {
                if let Some(n) = l.iter().position(|p| p.0 == x && p.2.is_finite()) {
                    rows.push((*i, n, self.series[*i].points[n][1], at(k, x, l[n].2)));
                }
            }
            let far = |q: &Pos2| if flip { (q.x - m.x).abs() } else { (q.y - m.y).abs() };
            // In a pile, it is the part that the mouse is on.
            let inside = |q: &&(usize, usize, f64, Pos2)| !piled || { let k = on.iter().position(|o| o.0 == q.0).unwrap(); let a = at(k, x, tops[k][q.1].1); if flip { m.x >= a.x.min(q.3.x) && m.x <= a.x.max(q.3.x) } else { m.y <= a.y.max(q.3.y) && m.y >= a.y.min(q.3.y) } };
            over = rows.iter().filter(inside).min_by(|a, b| far(&a.3).total_cmp(&far(&b.3))).or(rows.last().filter(|_| piled)).map(|r| (r.0, r.1));
            if !bars {
                rows.iter().for_each(|q| { c.circle(q.3, 3.6, self.series[q.0].color, Stroke::new(1.5, t.c.text_strong)); });
            }
            let head = if self.time { moment(x) } else if let Some(n) = self.names.get(x.round().max(0.0) as usize) { n.clone() } else { short(x, (x1 - x0) / 100.0) };
            rows.reverse();
            let sum: f64 = rows.iter().map(|r| r.2).sum();
            let say = |i: usize, v: f64| { let s = self.write(Some(i), v, v.abs() / 1000.0); if self.shares && sum != 0.0 { format!("{s}  ({:.0} %)", v / sum * 100.0) } else { s } };
            tooltip(ui, &response, &head, rows.iter().map(|q| (self.series[q.0].color, self.series[q.0].name.clone(), say(q.0, q.2))).chain((piled && rows.len() > 1).then(|| (Color32::TRANSPARENT, "Together".to_string(), self.write(None, sum, sum.abs() / 1000.0)))).collect());
        }
        // The right mouse button moves along the axis, Alt and the wheel look closer or from farther away.
        let d = crate::pan::take(ui, r);
        if d != egui::Vec2::ZERO {
            let d = ((if flip { d.y } else { d.x }) / long) as f64 * (x1 - x0);
            ui.data_mut(|m| m.insert_temp(zid, (x0 - d, x1 - d)));
        }
        let w = if ui.input(|i| i.modifiers.alt) { super::draw::wheel(ui, &response) } else { 0.0 };
        if w != 0.0 && let Some(m) = mouse {
            let (x, k) = (back(m), 0.82f64.powf(w as f64));
            let (a, b) = (x - (x - x0) * k, x + (x1 - x) * k);
            if b - a >= (ends.1 - ends.0) * 1.02 { ui.data_mut(|d| d.remove::<(f64, f64)>(zid)); } else { ui.data_mut(|d| d.insert_temp(zid, (a, b))); }
        }
        let mut range = None;
        let drag = |ui: &Ui, last: Option<Pos2>| ui.input(|i| i.pointer.press_origin()).zip(last).map(|(a, b)| if flip { (a.y.min(b.y), a.y.max(b.y)) } else { (a.x.min(b.x), a.x.max(b.x)) });
        if response.dragged_by(egui::PointerButton::Primary) && let Some((a, b)) = drag(ui, response.interact_pointer_pos()) {
            let q = if flip { Rect::from_x_y_ranges(r.x_range(), a..=b) } else { Rect::from_x_y_ranges(a..=b, r.y_range()) };
            c.rect(q, 0.0, t.c.accent.gamma_multiply(0.18), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) && let Some((a, b)) = drag(ui, response.interact_pointer_pos().or(ui.input(|i| i.pointer.latest_pos()))) && b - a > 8.0 {
            let start = if flip { r.min.y } else { r.min.x };
            let x = |v: f32| x0 + ((v.clamp(start, start + long) - start) / long) as f64 * (x1 - x0);
            if self.picks { range = Some((x(a), x(b))); } else { ui.data_mut(|d| d.insert_temp(zid, (x(a), x(b)))); }
        }
        let double = over.filter(|_| response.double_clicked());
        if response.double_clicked() && (double.is_none() || !self.picks) {
            ui.data_mut(|d| d.remove::<(f64, f64)>(zid));
        }
        let clicked = over.filter(|_| response.clicked());
        Graphed { response, over, clicked, double, range }
    }
}

/// Its numbers stand inside of the marks, or beside them: none needs room above.
fn flip_only(f: Form, flip: bool) -> bool {
    flip || f == Form::Pile
}

/// A line through points that has no corners, and that never goes beyond them.
fn curve(l: &[Pos2], flip: bool) -> Vec<Pos2> {
    if l.len() < 3 {
        return l.to_vec();
    }
    let uv = |p: Pos2| if flip { (p.y, p.x) } else { (p.x, p.y) };
    let slope = |i: usize| { let ((a, b), (c, d)) = (uv(l[i]), uv(l[i + 1])); if c == a { 0.0 } else { (d - b) / (c - a) } };
    let n = l.len();
    let mut m: Vec<f32> = (0..n).map(|i| if i == 0 { slope(0) } else if i == n - 1 { slope(n - 2) } else { let (a, b) = (slope(i - 1), slope(i)); if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) } }).collect();
    for i in 0..n - 1 {
        if slope(i) == 0.0 {
            (m[i], m[i + 1]) = (0.0, 0.0);
        }
    }
    let mut out = vec![l[0]];
    for i in 0..n - 1 {
        let ((a, b), (c, d)) = (uv(l[i]), uv(l[i + 1]));
        let h = c - a;
        let steps = ((h.abs() / 5.0).ceil() as usize).clamp(1, 24);
        for k in 1..=steps {
            let s = k as f32 / steps as f32;
            let (s2, s3) = (s * s, s * s * s);
            let v = b * (2.0 * s3 - 3.0 * s2 + 1.0) + h * m[i] * (s3 - 2.0 * s2 + s) + d * (3.0 * s2 - 2.0 * s3) + h * m[i + 1] * (s3 - s2);
            let u = a + h * s;
            out.push(if flip { pos2(v, u) } else { pos2(u, v) });
        }
    }
    out
}

/// Beside the mouse: what is there, one line for each color.
pub fn tooltip(_ui: &Ui, r: &Response, head: &str, rows: Vec<(Color32, String, String)>) {
    use super::Tips;
    let mut r = r.clone();
    // Something large says it beside the mouse, not beside itself.
    if let Some(p) = r.ctx.pointer_latest_pos().filter(|_| r.rect.width() > 90.0 || r.rect.height() > 60.0) {
        r.rect = Rect::from_center_size(p, vec2(12.0, 14.0));
    }
    let _ = r.tip_ui(|ui| {
        let t = th(ui);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(egui::RichText::new(head).font(t.strong()).color(t.c.text_strong));
        let wide = rows.iter().map(|r| line(ui, &format!("{}   {}", r.1, r.2), t.font(), t.c.text, 400.0).size().x).fold(0.0, f32::max) + 22.0;
        for (c, name, v) in rows.iter().take(16) {
            let (r, _) = ui.allocate_exact_size(vec2(wide, t.size.text * 1.35), Sense::hover());
            if *c != Color32::TRANSPARENT {
                ui.painter().rect_filled(Rect::from_center_size(pos2(r.min.x + 5.0, r.center().y), vec2(9.0, 9.0)), 2.0, *c);
            }
            let g = line(ui, name, t.font(), t.c.text_2, 300.0);
            put(ui.painter(), r.with_min_x(r.min.x + 15.0), g, t.c.text_2);
            let g = line(ui, v, t.font(), t.c.text_strong, 200.0);
            put(ui.painter(), r.with_min_x(r.max.x - g.size().x), g, t.c.text_strong);
        }
    });
}

/// What the colors stand for, in the middle. A click hides one, or shows it again.
pub fn legend<'a>(ui: &mut Ui, t: &Theme, all: impl Iterator<Item = (&'a str, Color32)>, off: &mut HashSet<usize>) {
    let l: Vec<_> = all.map(|(name, c)| (name, c, line(ui, name, t.small(), t.c.text, 160.0))).collect();
    let needs: Vec<(f32, bool)> = l.iter().map(|x| (x.2.size().x + 14.0, false)).collect();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 2.0);
        super::flow::bricks(ui, "legend", &needs, 4, |ui, i, w| {
            let (name, c, g) = &l[i];
            let on = !off.contains(&i);
            let (r, resp) = ui.allocate_exact_size(vec2(w, t.size.small * 1.5), Sense::click());
            let at = Rect::from_center_size(pos2(r.min.x + 5.0, r.center().y), vec2(9.0, 9.0));
            if on { ui.painter().rect_filled(at, 2.0, *c); } else { ui.painter().rect_stroke(at, 2.0, Stroke::new(1.0, *c), StrokeKind::Inside); }
            put(ui.painter(), r.with_min_x(r.min.x + 14.0), g.clone(), if resp.hovered() { t.c.text_strong } else if on { t.c.text_2 } else { t.c.faint });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *name));
            use super::Tips;
            if resp.tip(if on { "Click hides it" } else { "Click shows it" }).clicked() {
                if on { off.insert(i); } else { off.remove(&i); }
            }
        });
    });
}

/// What the mouse did with the marks of a graph. A mark is a number, a path of numbers, or a column and a row.
pub struct Hit<T> {
    pub response: Response,
    pub over: Option<T>,
    pub clicked: Option<T>,
    pub double: Option<T>,
    /// A right click.
    pub menu: Option<T>,
    /// What somebody dragged over.
    pub range: Option<Vec<T>>,
}

impl<T: Clone> Hit<T> {
    fn new(response: Response, over: Option<T>) -> Hit<T> {
        let on = |b: bool| over.clone().filter(|_| b);
        Hit { clicked: on(response.clicked()), double: on(response.double_clicked()), menu: on(response.secondary_clicked()), over, range: None, response }
    }
}

/// A thing in a graph of things: it has a place, a size and a color.
#[derive(Clone, Debug, Default)]
pub struct Bubble {
    pub name: String,
    pub x: f64,
    pub y: f64,
    /// Counts as an area.
    pub size: f64,
    pub color: Color32,
}

/// Which names stand beside the marks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Names {
    /// All for which there is room.
    #[default]
    Fit,
    Chosen,
    Off,
}

pub struct Bubbles<'a> {
    id: &'a str,
    all: &'a [Bubble],
    time: bool,
    titles: (&'a str, &'a str, &'a str),
    high: f32,
    names: Names,
    small: f32,
    large: f32,
    trend: bool,
    log: bool,
    chosen: Option<&'a HashSet<usize>>,
    says: [Option<&'a dyn Fn(f64) -> String>; 3],
    counts: [Counts; 2],
}

/// The straight line that lies in the middle of points: how steep it is, and where it begins.
pub fn trend(l: impl Iterator<Item = (f64, f64)> + Clone) -> Option<(f64, f64)> {
    let n = l.clone().count() as f64;
    let (mx, my) = (l.clone().map(|p| p.0).sum::<f64>() / n, l.clone().map(|p| p.1).sum::<f64>() / n);
    let (a, b) = l.fold((0.0, 0.0), |(a, b), (x, y)| (a + (x - mx) * (y - my), b + (x - mx) * (x - mx)));
    (n > 1.0 && b > 0.0).then(|| (a / b, my - a / b * mx))
}

impl<'a> Bubbles<'a> {
    pub fn new(id: &'a str, all: &'a [Bubble]) -> Bubbles<'a> {
        Bubbles { id, all, time: false, titles: ("", "", ""), high: 0.0, names: Names::Fit, small: 3.0, large: 0.0, trend: false, log: false, chosen: None, says: [None; 3], counts: Default::default() }
    }
    /// x is a moment.
    pub fn time(mut self, t: bool) -> Self {
        self.time = t;
        self
    }
    /// What runs along the bottom, what runs upwards, and what makes them large.
    pub fn titles(mut self, x: &'a str, y: &'a str, size: &'a str) -> Self {
        self.titles = (x, y, size);
        self
    }
    pub fn high(mut self, h: f32) -> Self {
        self.high = h;
        self
    }
    pub fn names(mut self, n: Names) -> Self {
        self.names = n;
        self
    }
    /// How large the smallest and the largest one are. 0: as large as suits the graph.
    pub fn sizes(mut self, small: f32, large: f32) -> Self {
        (self.small, self.large) = (small.max(1.0), large);
        self
    }
    /// A line through the middle of all.
    pub fn trend(mut self, t: bool) -> Self {
        self.trend = t;
        self
    }
    pub fn log(mut self, l: bool) -> Self {
        self.log = l;
        self
    }
    pub fn chosen(mut self, c: &'a HashSet<usize>) -> Self {
        self.chosen = Some(c);
        self
    }
    /// What x and y count.
    pub fn counts(mut self, x: Counts, y: Counts) -> Self {
        self.counts = [x, y];
        self
    }
    /// How x, y and the size are written, if not as numbers.
    pub fn says(mut self, x: &'a dyn Fn(f64) -> String, y: &'a dyn Fn(f64) -> String, size: &'a dyn Fn(f64) -> String) -> Self {
        self.says = [Some(x), Some(y), Some(size)];
        self
    }

    pub fn show(self, ui: &mut Ui) -> Hit<usize> {
        let t = th(ui);
        let high = if self.high > 0.0 { self.high } else { ui.available_height() };
        let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(60.0), high.max(80.0)), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {}", self.id)));
        if self.all.is_empty() {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "Nothing to show yet", t.font(), t.c.faint);
            return Hit::new(resp, None);
        }
        let write = |n: usize, v: f64, step: f64| self.says[n].map_or_else(|| short(v, step), |f| f(v));
        let key = Id::unique(("bubbles", self.id));
        let ends = |f: &dyn Fn(&Bubble) -> f64, log: bool, counts: Counts| {
            let (a, b) = self.all.iter().map(f).filter(|v| !log || *v > 0.0).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            if a > b {
                return Axis { lo: 0.1, hi: 1.0, log, counts };
            }
            if log {
                return Axis { lo: a / 1.6, hi: b * 1.6, log, counts };
            }
            let room = ((b - a) * 0.08).max(if b == a { b.abs().max(1.0) * 0.5 } else { 0.0 });
            Axis { lo: a - room, hi: b + room, log, counts }
        };
        let whole = (ends(&|b| b.x, false, self.counts[0]), ends(&|b| b.y, self.log, self.counts[1]));
        let (mut ax, mut ay) = ui.data(|d| d.get_temp::<[f64; 4]>(key)).map_or(whole, |z| (Axis { lo: z[0], hi: z[1], ..whole.0 }, Axis { lo: z[2], hi: z[3], log: self.log && z[2] > 0.0, ..whole.1 }));
        let marks = ay.ticks(((area.height() / 44.0) as f64).max(2.0));
        let gap = if marks.len() > 1 { marks[1].at - marks[0].at } else { 1.0 };
        let texts: Vec<_> = marks.iter().map(|m| line(ui, &if ay.counts == Counts::Moments { m.text.clone() } else { write(1, m.at, if ay.log { m.at } else { gap }) }, t.small(), t.c.muted, 90.0)).collect();
        let left = texts.iter().map(|g| g.size().x).fold(0.0, f32::max) + 12.0 + t.size.small;
        let r = Rect::from_min_max(area.min + vec2(left, 6.0), area.max - vec2(8.0, t.size.small * 2.0 + 12.0));
        // The right mouse button moves everything, Alt and the wheel look closer.
        let mut z = None;
        let d = crate::pan::take(ui, area);
        if d != egui::Vec2::ZERO {
            let shift = |a: Axis, part: f32| Axis { lo: a.at(part), hi: a.at(1.0 + part), ..a };
            (ax, ay) = (shift(ax, -d.x / r.width()), shift(ay, d.y / r.height()));
            z = Some((ax, ay));
        }
        let w = if ui.input(|i| i.modifiers.alt) { super::draw::wheel(ui, &resp) } else { 0.0 };
        if w != 0.0 && let Some(m) = resp.hover_pos() {
            let k = 0.82f32.powf(w);
            let near = |a: Axis, u: f32| Axis { lo: a.at(u - u * k), hi: a.at(u + (1.0 - u) * k), ..a };
            (ax, ay) = (near(ax, (m.x - r.min.x) / r.width()), near(ay, (r.max.y - m.y) / r.height()));
            z = Some((ax, ay));
        }
        if let Some((a, b)) = z {
            if a.hi - a.lo > (whole.0.hi - whole.0.lo) * 1.3 { ui.data_mut(|d| d.remove::<[f64; 4]>(key)); } else { ui.data_mut(|d| d.insert_temp(key, [a.lo, a.hi, b.lo, b.hi])); }
        }
        let at = |x: f64, y: f64| pos2(r.min.x + ax.part(x) * r.width(), r.max.y - ay.part(y) * r.height());
        let p = ui.painter();
        for (m, g) in marks.iter().zip(texts) {
            let y = at(ax.lo, m.at).y;
            p.hline(r.x_range(), y, Stroke::new(1.0, mix(t.c.main, t.c.border, 0.6)));
            p.galley(pos2(r.min.x - 6.0 - g.size().x, y - g.size().y / 2.0), g, t.c.muted);
        }
        if self.time {
            for m in time_ticks(ax.lo, ax.hi, r.width(), 62.0) {
                p.text(pos2(at(m.at, ay.lo).x, r.max.y + 5.0), Align2::CENTER_TOP, m.text, t.small(), t.c.muted);
            }
        } else {
            let l = ax.ticks((r.width() / 70.0) as f64);
            let gap = if l.len() > 1 { l[1].at - l[0].at } else { 1.0 };
            for m in l {
                p.text(pos2(at(m.at, ay.lo).x, r.max.y + 5.0), Align2::CENTER_TOP, write(0, m.at, gap), t.small(), t.c.muted);
            }
        }
        p.text(pos2(r.center().x, area.max.y), Align2::CENTER_BOTTOM, self.titles.0, t.small(), t.c.text_2);
        super::nest::upwards(ui, pos2(area.min.x + t.size.small * 0.7, r.center().y), self.titles.1, t.small(), t.c.text_2, r.height());
        let most = self.all.iter().map(|b| b.size).fold(0.0, f64::max).max(1e-12);
        let big = if self.large > 0.0 { self.large / 2.0 } else { (r.width().min(r.height()) * 0.09).clamp(5.0, 42.0) }.max(self.small);
        let rad = |b: &Bubble| ((b.size.max(0.0) / most).sqrt() as f32 * big).max(self.small);
        let mut order: Vec<usize> = (0..self.all.len()).filter(|i| !ay.log || self.all[*i].y > 0.0).collect();
        order.sort_by(|a, b| self.all[*b].size.total_cmp(&self.all[*a].size));
        // Of those on top of each other, Tab goes from one to the next.
        let under: Vec<usize> = resp.hover_pos().map_or(vec![], |m| order.iter().rev().copied().filter(|i| at(self.all[*i].x, self.all[*i].y).distance(m) <= rad(&self.all[*i]) + 1.0).collect());
        let turn = key.with("turn");
        let mut nth: usize = ui.data(|d| d.get_temp(turn)).unwrap_or(0);
        if under.len() < 2 {
            nth = 0;
        } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
            nth += 1;
        }
        ui.data_mut(|d| d.insert_temp(turn, nth));
        let over = (!under.is_empty()).then(|| under[nth % under.len()]);
        let clip = p.with_clip_rect(r.expand(3.0).intersect(p.clip_rect()));
        // It is as straight as the axes are: on a logarithmic one, in the middle of the logarithms.
        let flat = |y: f64| if ay.log { y.log10() } else { y };
        if self.trend && let Some((a, b)) = trend(self.all.iter().filter(|b| !ay.log || b.y > 0.0).map(|b| (b.x, flat(b.y)))) {
            let high = |x: f64| r.max.y - ((a * x + b - flat(ay.lo)) / (flat(ay.hi) - flat(ay.lo)).max(1e-12)) as f32 * r.height();
            let (from, to) = (high(ax.lo), high(ax.hi));
            // Only what is in sight, however steep it is.
            let part = |y: f32| if (to - from).abs() < 1.0 { None } else { Some((y - from) / (to - from)) };
            let (u, v) = part(r.max.y + 4.0).zip(part(r.min.y - 4.0)).map_or((0.0, 1.0), |(u, v)| (u.min(v).max(0.0), u.max(v).min(1.0)));
            let l: Vec<Pos2> = if v > u { [u, v].into_iter().map(|k| pos2(r.min.x + r.width() * k, from + (to - from) * k)).collect() } else { vec![] };
            clip.extend(Shape::dashed_line(&l, Stroke::new(1.5, t.c.star), 7.0, 4.0));
        }
        let mut taken: Vec<Rect> = vec![];
        for i in &order {
            let b = &self.all[*i];
            let (c, q) = (at(b.x, b.y), rad(b));
            let on = self.chosen.is_some_and(|l| l.contains(i));
            let lit = over == Some(*i);
            clip.circle(c, q, b.color.gamma_multiply(if lit { 0.9 } else { 0.6 }), Stroke::new(if on { 2.2 } else { 1.2 }, if on { t.c.accent } else if lit { t.c.text_strong } else { b.color }));
        }
        for i in order.iter().filter(|i| over == Some(**i) || match self.names { Names::Fit => true, Names::Chosen => self.chosen.is_some_and(|l| l.contains(i)), Names::Off => false }).take(400) {
            let b = &self.all[*i];
            let (c, q) = (at(b.x, b.y), rad(b));
            if !r.contains(c) {
                continue;
            }
            // Inside if it fits, and beside it otherwise.
            let g = line(ui, &b.name, t.small(), t.c.text, 150.0);
            let inside = g.size().x < q * 1.8;
            let place = if inside { Rect::from_center_size(c, g.size()) } else { Rect::from_min_size(pos2(c.x + q + 4.0, c.y - g.size().y / 2.0), g.size()) };
            if !inside && self.names == Names::Fit && over != Some(*i) && (taken.iter().any(|k| k.intersects(place)) || place.max.x > r.max.x) {
                continue;
            }
            taken.push(place.expand(1.0));
            clip.galley(place.min, g, if inside { t.c.text_strong } else { t.c.text_2 });
        }
        if let Some(i) = over {
            let b = &self.all[i];
            let mut l = vec![(Color32::TRANSPARENT, self.titles.0.to_string(), if self.time { moment(b.x) } else { write(0, b.x, b.x.abs() / 1000.0) }), (Color32::TRANSPARENT, self.titles.1.into(), write(1, b.y, b.y.abs() / 1000.0))];
            if !self.titles.2.is_empty() {
                l.push((Color32::TRANSPARENT, self.titles.2.into(), write(2, b.size, b.size.abs() / 1000.0)));
            }
            tooltip(ui, &resp, &b.name, l);
        }
        let frame = |last: Option<Pos2>| ui.input(|i| i.pointer.press_origin()).zip(last).map(|(a, b)| Rect::from_two_pos(a, b));
        if resp.dragged_by(egui::PointerButton::Primary) && let Some(q) = frame(resp.interact_pointer_pos()) {
            clip.rect(q, 2.0, t.c.accent.gamma_multiply(0.12), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
        }
        let mut range = None;
        if resp.drag_stopped_by(egui::PointerButton::Primary) && let Some(q) = frame(resp.interact_pointer_pos().or(ui.input(|i| i.pointer.latest_pos()))) && q.area() > 40.0 {
            range = Some(order.iter().copied().filter(|i| q.expand(rad(&self.all[*i]) * 0.7).contains(at(self.all[*i].x, self.all[*i].y))).collect());
        }
        if resp.double_clicked() && over.is_none() {
            ui.data_mut(|d| d.remove::<[f64; 4]>(key));
        }
        Hit { range, ..Hit::new(resp, over) }
    }
}

/// Part of a whole, which may have parts itself.
#[derive(Clone, Debug, Default)]
pub struct Share {
    pub name: String,
    pub value: f64,
    pub color: Color32,
    /// It is chosen, or something in it is.
    pub on: bool,
    pub parts: Vec<Share>,
}

/// Where each value goes in a rectangle, as close to squares as it can be.
pub fn squares(values: &[f64], r: Rect) -> Vec<Rect> {
    let sum: f64 = values.iter().sum();
    let mut out = vec![Rect::NOTHING; values.len()];
    let mut order: Vec<usize> = (0..values.len()).filter(|i| values[*i] > 0.0).collect();
    order.sort_by(|a, b| values[*b].total_cmp(&values[*a]));
    let scale = r.area() as f64 / sum.max(1e-12);
    let (mut rest, mut from) = (r, 0);
    while from < order.len() {
        let side = rest.width().min(rest.height()) as f64;
        let worst = |n: usize| {
            let l = &order[from..from + n];
            let s: f64 = l.iter().map(|i| values[*i] * scale).sum();
            l.iter().map(|i| { let a = values[*i] * scale; (side * side * a / (s * s)).max(s * s / (side * side * a)) }).fold(0.0, f64::max)
        };
        let mut n = 1;
        while from + n < order.len() && worst(n + 1) <= worst(n) {
            n += 1;
        }
        let s: f64 = order[from..from + n].iter().map(|i| values[*i] * scale).sum();
        let thick = (s / side.max(1e-9)) as f32;
        let mut at = 0.0f32;
        for i in &order[from..from + n] {
            let long = (values[*i] * scale / thick.max(1e-9) as f64) as f32;
            out[*i] = if rest.width() >= rest.height() { Rect::from_min_size(pos2(rest.min.x, rest.min.y + at), vec2(thick, long)) } else { Rect::from_min_size(pos2(rest.min.x + at, rest.min.y), vec2(long, thick)) };
            at += long;
        }
        if rest.width() >= rest.height() { rest.min.x += thick } else { rest.min.y += thick }
        from += n;
    }
    out
}

/// Areas as large as the values, those with parts holding them.
pub struct Treemap<'a> {
    id: &'a str,
    all: &'a [Share],
    high: f32,
    depth: usize,
    least: f32,
    say: Option<&'a dyn Fn(f64) -> String>,
}

impl<'a> Treemap<'a> {
    pub fn new(id: &'a str, all: &'a [Share]) -> Treemap<'a> {
        Treemap { id, all, high: 0.0, depth: usize::MAX, least: 26.0, say: None }
    }
    pub fn high(mut self, h: f32) -> Self {
        self.high = h;
        self
    }
    /// So many levels are seen at once.
    pub fn depth(mut self, n: usize) -> Self {
        self.depth = n.max(1);
        self
    }
    /// One that is less wide has no name.
    pub fn least(mut self, w: f32) -> Self {
        self.least = w;
        self
    }
    pub fn say(mut self, f: &'a dyn Fn(f64) -> String) -> Self {
        self.say = Some(f);
        self
    }

    /// What is under the mouse is a path, from the outermost in.
    pub fn show(self, ui: &mut Ui) -> Hit<Vec<usize>> {
        let t = th(ui);
        let high = if self.high > 0.0 { self.high } else { ui.available_height() };
        let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(40.0), high.max(60.0)), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {}", self.id)));
        let sum: f64 = self.all.iter().map(|s| s.value).sum();
        struct Go<'a> { t: &'a Theme, mouse: Option<Pos2>, least: f32, over: Option<(Vec<usize>, String, f64)> }
        fn go(g: &mut Go, ui: &Ui, all: &[Share], r: Rect, path: &mut Vec<usize>, names: &str, depth: usize) {
            let t = g.t;
            let v: Vec<f64> = all.iter().map(|s| s.value.max(0.0)).collect();
            for (i, q) in squares(&v, r).into_iter().enumerate() {
                let q = q.shrink(0.75);
                if q.width() < 1.0 || q.height() < 1.0 || !q.is_finite() {
                    continue;
                }
                let s = &all[i];
                path.push(i);
                let here = g.mouse.is_some_and(|m| q.contains(m));
                let name = if names.is_empty() { s.name.clone() } else { format!("{names} › {}", s.name) };
                if here {
                    g.over = Some((path.clone(), name.clone(), s.value));
                }
                let deep = depth > 1 && !s.parts.is_empty() && q.width() > 46.0 && q.height() > 40.0;
                ui.painter().rect_filled(q, 3.0, if deep { mix(t.c.main, s.color, 0.35) } else { mix(s.color, t.c.text_strong, if here { 0.18 } else { 0.0 }).gamma_multiply(0.85) });
                if q.width() > g.least && q.height() > t.size.small + 4.0 {
                    let text = line(ui, &s.name, t.small(), t.c.text_strong, q.width() - 8.0);
                    // The name of a group stands above its parts, that of a part in its middle.
                    let at = if deep { pos2(q.center().x - text.size().x / 2.0, q.min.y + 2.0) } else { q.center() - text.size() / 2.0 };
                    ui.painter().with_clip_rect(q.intersect(ui.clip_rect())).galley(at, text, t.c.text_strong);
                }
                if s.on {
                    ui.painter().rect_stroke(q, 3.0, Stroke::new(1.8, t.c.accent), StrokeKind::Inside);
                }
                if deep {
                    go(g, ui, &s.parts, Rect::from_min_max(q.min + vec2(3.0, t.size.small + 6.0), q.max - vec2(3.0, 3.0)), path, &name, depth - 1);
                }
                path.pop();
            }
        }
        let mut g = Go { t: &t, mouse: resp.hover_pos(), least: self.least, over: None };
        go(&mut g, ui, self.all, area, &mut vec![], "", self.depth);
        if let Some((_, name, v)) = &g.over {
            let said = self.say.map_or_else(|| short(*v, v.abs() / 100.0), |f| f(*v));
            tooltip(ui, &resp, name, vec![(Color32::TRANSPARENT, said, format!("{:.1} %", v / sum.max(1e-12) * 100.0))]);
        }
        Hit::new(resp, g.over.map(|o| o.0))
    }
}

/// Areas as large as the values. Returns what was clicked, from the outermost in.
pub fn treemap(ui: &mut Ui, id: &str, all: &[Share], unit: &str, high: f32) -> Option<Vec<usize>> {
    Treemap::new(id, all).high(high).say(&|v| format!("{} {unit}", short(v, v.abs() / 100.0))).show(ui).clicked
}

/// A pie. The parts of its parts are in rings around it.
pub struct Rings<'a> {
    id: &'a str,
    all: &'a [Share],
    size: f32,
    middle: &'a str,
    hole: bool,
    values: bool,
    say: &'a dyn Fn(f64) -> String,
}

impl<'a> Rings<'a> {
    pub fn new(id: &'a str, all: &'a [Share], size: f32, say: &'a dyn Fn(f64) -> String) -> Rings<'a> {
        Rings { id, all, size, middle: "In all", hole: true, values: false, say }
    }
    /// What the number in the middle stands for.
    pub fn middle(mut self, s: &'a str) -> Self {
        self.middle = s;
        self
    }
    /// Without a hole, there is no number in the middle.
    pub fn hole(mut self, h: bool) -> Self {
        self.hole = h;
        self
    }
    /// Values are written on the slices, not percentages.
    pub fn values(mut self, v: bool) -> Self {
        self.values = v;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Hit<Vec<usize>> {
        let t = th(ui);
        let size = self.size;
        let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {}", self.id)));
        let sum: f64 = self.all.iter().map(|s| s.value).sum();
        if sum <= 0.0 {
            ui.painter().circle_stroke(r.center(), size * 0.36, Stroke::new(size * 0.12, t.c.inset));
            return Hit::new(resp, None);
        }
        fn levels(l: &[Share]) -> usize {
            1 + l.iter().map(|s| if s.parts.is_empty() { 0 } else { levels(&s.parts) }).max().unwrap_or(0)
        }
        let n = levels(self.all).min(5);
        let (c, out) = (r.center(), size / 2.0 - 2.0);
        let inner = if !self.hole { 0.0 } else if n == 1 { out * 0.58 } else { out * 0.36 };
        let edge = |k: usize| inner + (out - inner) * k as f32 / n as f32;
        let mouse = resp.hover_pos().map(|m| ((m - c).length(), ((m - c).angle() / std::f32::consts::TAU + 0.25).rem_euclid(1.0)));
        struct Go<'a> { t: &'a Theme, c: Pos2, mouse: Option<(f32, f32)>, edges: Vec<f32>, sum: f64, over: Option<(Vec<usize>, String, f64)>, texts: Vec<(Pos2, [String; 2], Color32, f32)>, between: Vec<(f32, f32)>, write: &'a dyn Fn(f64) -> String }
        fn go(g: &mut Go, ui: &Ui, l: &[Share], from: f32, level: usize, path: &mut Vec<usize>, names: &str) {
            let mut a = from;
            if level + 1 >= g.edges.len() {
                return;
            }
            let (low, high) = (g.edges[level], g.edges[level + 1]);
            for (i, s) in l.iter().enumerate() {
                let b = a + (s.value / g.sum) as f32;
                let here = g.mouse.is_some_and(|(d, x)| d >= low && d < high && x >= a && x < b);
                path.push(i);
                let name = if names.is_empty() { s.name.clone() } else { format!("{names} › {}", s.name) };
                if here {
                    g.over = Some((path.clone(), name.clone(), s.value));
                }
                slice(ui, g.c, low, high - 1.0, a - 0.25, b - 0.25, if here { mix(s.color, g.t.c.text_strong, 0.2) } else { s.color });
                let turn = ((a + b) / 2.0 - 0.25) * std::f32::consts::TAU;
                let far = (low.max(high * 0.3) + high) / 2.0;
                // Those of the first ring have their names beside the pie.
                let name_on_it = if level == 0 { String::new() } else { s.name.clone() };
                g.texts.push((g.c + vec2(turn.cos(), turn.sin()) * far, [name_on_it, (g.write)(s.value)], s.color, (b - a) * std::f32::consts::TAU * far));
                if s.on {
                    let l: Vec<Pos2> = (0..=24).map(|k| (a + (b - a) * k as f32 / 24.0 - 0.25) * std::f32::consts::TAU).map(|x| g.c + vec2(x.cos(), x.sin()) * (high - 1.6)).collect();
                    ui.painter().add(Shape::line(l, Stroke::new(2.4, g.t.c.accent)));
                }
                go(g, ui, &s.parts, a, level + 1, path, &name);
                if l.len() > 1 {
                    g.between.push((a, low));
                }
                path.pop();
                a = b;
            }
        }
        let write = |v: f64| if self.values { (self.say)(v) } else { format!("{:.0} %", v / sum * 100.0) };
        let mut g = Go { t: &t, c, mouse, edges: (0..=n).map(edge).collect(), sum, over: None, texts: vec![], between: vec![], write: &write };
        go(&mut g, ui, self.all, 0.0, 0, &mut vec![], "");
        // What divides two slices goes on through all rings around them.
        for (a, low) in &g.between {
            let d = { let a = (a - 0.25) * std::f32::consts::TAU; vec2(a.cos(), a.sin()) };
            ui.painter().line_segment([c + d * *low, c + d * out], Stroke::new(1.2, t.c.main));
        }
        let thick = (out - inner) / n as f32;
        for (at, l, color, long) in &g.texts {
            let l: Vec<_> = l.iter().filter(|s| !s.is_empty()).map(|s| line(ui, s, t.small(), super::lanes::on(*color), 110.0)).collect();
            let fits = |l: &[std::sync::Arc<egui::Galley>]| l.iter().all(|g| !g.elided && g.size().x + 4.0 < long.min(thick * 1.6)) && l.iter().map(|g| g.size().y).sum::<f32>() < thick.min(*long * 2.0);
            // Both, or at least one of them.
            if let Some(l) = [&l[..], &l[..1], &l[l.len() - 1..]].into_iter().find(|l| fits(l)) {
                let mut y = at.y - l.iter().map(|g| g.size().y).sum::<f32>() / 2.0;
                for g in l {
                    ui.painter().galley(pos2(at.x - g.size().x / 2.0, y), g.clone(), t.c.text);
                    y += g.size().y;
                }
            }
        }
        if self.hole {
            let (name, v) = g.over.as_ref().map_or((self.middle.to_string(), sum), |o| (o.1.clone(), o.2));
            let text = line(ui, &(self.say)(v), t.title(), t.c.text_strong, inner * 1.8);
            ui.painter().galley(c - vec2(text.size().x / 2.0, text.size().y * 0.9), text, t.c.text_strong);
            let text = line(ui, &if g.over.is_some() { format!("{:.0} %", v / sum * 100.0) } else { name }, t.small(), t.c.muted, inner * 1.7);
            ui.painter().galley(c + vec2(-text.size().x / 2.0, 3.0), text, t.c.muted);
        }
        if let Some((_, name, v)) = &g.over {
            tooltip(ui, &resp, name, vec![(Color32::TRANSPARENT, (self.say)(*v), format!("{:.1} %", v / sum * 100.0))]);
        }
        Hit::new(resp, g.over.map(|o| o.0))
    }
}

/// A pie with a hole, and what is under the mouse in the middle of it.
pub fn rings(ui: &mut Ui, id: &str, all: &[Share], size: f32, middle: &str, say: &dyn Fn(f64) -> String) -> Option<Vec<usize>> {
    Rings::new(id, all, size, say).middle(middle).show(ui).clicked
}

/// Colored fields in rows and columns.
pub struct Heat<'a> {
    id: &'a str,
    columns: &'a [String],
    rows: &'a [String],
    value: &'a dyn Fn(usize, usize) -> Option<f64>,
    color: Color32,
    two: Option<(Color32, f64)>,
    steps: bool,
    values: Option<&'a dyn Fn(f64) -> String>,
    legend: bool,
    cell: egui::Vec2,
    chosen: Option<&'a dyn Fn(usize, usize) -> bool>,
}

impl<'a> Heat<'a> {
    /// `value` gives none where there is nothing.
    pub fn new(id: &'a str, columns: &'a [String], rows: &'a [String], color: Color32, value: &'a dyn Fn(usize, usize) -> Option<f64>) -> Heat<'a> {
        Heat { id, columns, rows, value, color, two: None, steps: false, values: None, legend: false, cell: vec2(18.0, 18.0), chosen: None }
    }
    pub fn cell(mut self, wide: f32, high: f32) -> Self {
        self.cell = vec2(wide, high);
        self
    }
    /// What is less than this value has another color.
    pub fn two(mut self, low: Color32, middle: f64) -> Self {
        self.two = Some((low, middle));
        self
    }
    /// Five strengths instead of all between.
    pub fn steps(mut self, s: bool) -> Self {
        self.steps = s;
        self
    }
    /// The numbers stand in the fields.
    pub fn values(mut self, f: &'a dyn Fn(f64) -> String) -> Self {
        self.values = Some(f);
        self
    }
    /// A row below it says which color stands for which value.
    pub fn legend(mut self) -> Self {
        self.legend = true;
        self
    }
    pub fn chosen(mut self, f: &'a dyn Fn(usize, usize) -> bool) -> Self {
        self.chosen = Some(f);
        self
    }

    /// How much room it needs besides its fields.
    pub fn around(&self, ui: &Ui) -> egui::Vec2 {
        let t = th(ui);
        vec2(self.left(ui, &t), t.size.small + 5.0 + self.low(&t))
    }

    fn low(&self, t: &Theme) -> f32 {
        if self.legend { t.size.small * 1.4 + 10.0 } else { 0.0 }
    }

    fn left(&self, ui: &Ui, t: &Theme) -> f32 {
        self.rows.iter().map(|r| line(ui, r, t.small(), t.c.muted, 120.0).size().x).fold(0.0, f32::max) + 6.0
    }

    /// `say`: the head and the text of the tooltip of a field.
    pub fn show(self, ui: &mut Ui, say: &dyn Fn(usize, usize, f64) -> (String, String)) -> Hit<(usize, usize)> {
        let t = th(ui);
        let cell = self.cell;
        let left = self.left(ui, &t);
        let head = t.size.small + 5.0;
        let low = self.low(&t);
        let (r, resp) = ui.allocate_exact_size(vec2(left + self.columns.len() as f32 * cell.x, head + self.rows.len() as f32 * cell.y + low), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {}", self.id)));
        let (least, most) = (0..self.columns.len()).flat_map(|c| (0..self.rows.len()).filter_map(move |r| (self.value)(c, r))).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (least, most) = if least > most { (0.0, 1.0) } else { (least, most) };
        let paint = |v: f64| {
            let step = |p: f32| if self.steps { if p <= 0.0 { 0.0 } else { (p * 5.0).ceil().clamp(1.0, 5.0) / 5.0 } } else { p };
            match self.two {
                Some((low, middle)) => {
                    let (far, c) = if v < middle { ((middle - v) / (middle - least).max(1e-12), low) } else { ((v - middle) / (most - middle).max(1e-12), self.color) };
                    mix(t.c.inset, c, step(far as f32) * 0.95)
                }
                None => {
                    let p = if v <= 0.0 { 0.0 } else { (v / most.max(1e-12)).sqrt() as f32 };
                    mix(t.c.inset, self.color, if v <= 0.0 { 0.0 } else if self.steps { step(p) } else { 0.15 + 0.85 * p })
                }
            }
        };
        let p = ui.painter();
        let mut last = f32::MIN;
        for (i, c) in self.columns.iter().enumerate().filter(|c| !c.1.is_empty()) {
            let g = line(ui, c, t.small(), t.c.muted, cell.x.max(80.0));
            let mid = r.min.x + left + (i as f32 + 0.5) * cell.x;
            // A name that is wider than its column begins where the column does.
            let x = if g.size().x <= cell.x { mid - g.size().x / 2.0 } else { mid - cell.x / 2.0 };
            if x > last + 4.0 {
                last = x + g.size().x;
                p.galley(pos2(x, r.min.y), g, t.c.muted);
            }
        }
        let mut over = None;
        let every = ((t.size.small + 1.0) / cell.y).ceil().max(1.0) as usize;
        let gap = (cell.y.min(cell.x) * 0.07).max(0.5);
        let round = (cell.y * 0.16).min(3.0);
        for (k, name) in self.rows.iter().enumerate() {
            let y = r.min.y + head + k as f32 * cell.y;
            if k % every == 0 {
                let g = line(ui, name, t.small(), t.c.muted, 120.0);
                p.galley(pos2(r.min.x + left - 6.0 - g.size().x, y + (cell.y - g.size().y) / 2.0), g, t.c.muted);
            }
            for i in 0..self.columns.len() {
                let q = Rect::from_min_size(pos2(r.min.x + left + i as f32 * cell.x, y), cell).shrink(gap);
                let Some(v) = (self.value)(i, k) else { continue };
                let c = paint(v);
                p.rect_filled(q, round, c);
                if let Some(f) = self.values && v != 0.0 {
                    let g = line(ui, &f(v), t.small(), super::lanes::on(c), 200.0);
                    if g.size().x <= q.width() + 1.0 && g.size().y <= q.height() + 4.0 {
                        p.galley(q.center() - g.size() / 2.0, g, t.c.text);
                    }
                }
                if self.chosen.is_some_and(|f| f(i, k)) {
                    p.rect_stroke(q, round, Stroke::new(1.6, t.c.accent), StrokeKind::Outside);
                }
                if resp.hover_pos().is_some_and(|m| q.expand(gap).contains(m)) {
                    p.rect_stroke(q, round, Stroke::new(1.2, t.c.text_strong), StrokeKind::Outside);
                    over = Some((i, k, v));
                }
            }
        }
        if self.legend {
            let write = |v: f64| self.values.map_or_else(|| short(v, v.abs() / 100.0), |f| f(v));
            let (a, b) = (line(ui, &write(if self.two.is_some() { least } else { 0.0 }), t.small(), t.c.muted, 120.0), line(ui, &write(most), t.small(), t.c.muted, 120.0));
            let n = if self.two.is_some() { 10 } else { 5 };
            let one = t.size.small * 1.2;
            let long = a.size().x + b.size().x + 12.0 + n as f32 * (one + 2.0);
            let y = r.max.y - low + 8.0;
            let mut x = r.min.x + left + ((self.columns.len() as f32 * cell.x - long) / 2.0).max(-left);
            let w = a.size().x;
            p.galley(pos2(x, y), a, t.c.muted);
            x += w + 6.0;
            for i in 0..n {
                let part = if self.two.is_some() { i as f64 / (n - 1) as f64 } else { (i + 1) as f64 / n as f64 };
                let v = if self.two.is_some() { least + (most - least) * part } else { most * part * part };
                p.rect_filled(Rect::from_min_size(pos2(x, y + 1.0), vec2(one, one)), 2.0, paint(v));
                x += one + 2.0;
            }
            p.galley(pos2(x + 4.0, y), b, t.c.muted);
        }
        if let Some((i, k, v)) = over {
            let (head, text) = say(i, k, v);
            tooltip(ui, &resp, &head, vec![(Color32::TRANSPARENT, text, String::new())]);
        }
        Hit::new(resp, over.map(|o| (o.0, o.1)))
    }
}

/// Colored squares in rows and columns. `value` gives none where there is nothing.
#[allow(clippy::too_many_arguments)]
pub fn heat(ui: &mut Ui, id: &str, columns: &[String], rows: &[String], value: &dyn Fn(usize, usize) -> Option<f64>, color: Color32, cell: f32, say: &dyn Fn(usize, usize, f64) -> (String, String)) -> Option<(usize, usize)> {
    Heat::new(id, columns, rows, color, value).cell(cell, cell).show(ui, say).clicked
}

/// The weeks and the weekdays of a calendar on the wall. The day of a field is `day(week, weekday)`.
pub struct Weeks {
    pub monday: i64,
    pub columns: Vec<String>,
    pub rows: Vec<String>,
}

impl Weeks {
    pub fn new(from: i64, to: i64) -> Weeks {
        let monday = from - weekday(from) as i64;
        let weeks = ((to - monday) / 7 + 1).max(1) as usize;
        let columns = (0..weeks).map(|w| {
            let (_, m, d) = civil(monday + w as i64 * 7 + 6);
            if d <= 7 { MONTHS[m as usize - 1].to_string() } else { String::new() }
        }).collect();
        Weeks { monday, columns, rows: WEEKDAYS.iter().map(|s| s.to_string()).collect() }
    }
    pub fn day(&self, week: usize, day: usize) -> i64 {
        self.monday + (week * 7 + day) as i64
    }
}

/// Days as weeks beside each other, as on a wall calendar. Days count from 1970. Returns the one that was clicked.
#[allow(clippy::too_many_arguments)]
pub fn heat_days(ui: &mut Ui, id: &str, from: i64, to: i64, value: &dyn Fn(i64) -> Option<f64>, color: Color32, cell: f32, say: &dyn Fn(f64) -> String) -> Option<i64> {
    let w = Weeks::new(from, to);
    heat(ui, id, &w.columns, &w.rows, &|c, r| (from..=to).contains(&w.day(c, r)).then(|| value(w.day(c, r)).unwrap_or(0.0)), color, cell, &|c, r, v| (moment(w.day(c, r) as f64 * DAY), say(v))).map(|(c, r)| w.day(c, r))
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub icon: String,
    pub color: Color32,
    pub size: f32,
    /// Those with the same number keep together.
    pub group: Option<usize>,
}

/// How two things belong together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tie {
    /// In some way.
    #[default]
    Other,
    /// The first one holds the second one.
    Child,
    /// Both are in the same one.
    Sibling,
}

#[derive(Clone, Debug, Default)]
struct Places {
    at: Vec<egui::Vec2>,
    /// Whose places these are.
    names: Vec<u64>,
    warm: f32,
    shift: egui::Vec2,
    zoom: f32,
    /// Somebody has moved it or looked closer. Until then, all of it is in sight, as large as there is room.
    free: bool,
    held: Option<usize>,
    /// Those that were put somewhere stay there.
    pins: HashSet<usize>,
}

/// Things and how they are connected. They push each other away, and what is connected pulls together.
pub struct Nodes<'a> {
    id: &'a str,
    all: &'a [Node],
    links: &'a [(usize, usize, Tie)],
    high: f32,
    push: f32,
    chosen: Option<&'a HashSet<usize>>,
}

impl<'a> Nodes<'a> {
    pub fn new(id: &'a str, all: &'a [Node], links: &'a [(usize, usize, Tie)]) -> Nodes<'a> {
        Nodes { id, all, links, high: 0.0, push: 1.0, chosen: None }
    }
    pub fn high(mut self, h: f32) -> Self {
        self.high = h;
        self
    }
    /// How strongly they push each other away, and so how far they are apart. 1 is as usual.
    pub fn push(mut self, p: f32) -> Self {
        self.push = p;
        self
    }
    pub fn chosen(mut self, c: &'a HashSet<usize>) -> Self {
        self.chosen = Some(c);
        self
    }

    fn key(id: &str) -> Id {
        Id::unique(("nodes", id))
    }

    /// Whether somebody put it where it is.
    pub fn is_pinned(ui: &Ui, id: &str, n: usize) -> bool {
        ui.data(|d| d.get_temp::<Places>(Self::key(id))).is_some_and(|s| s.pins.contains(&n))
    }

    /// It moves with the others again.
    pub fn let_go(ui: &Ui, id: &str, n: usize) {
        if let Some(mut s) = ui.data(|d| d.get_temp::<Places>(Self::key(id))) {
            s.pins.remove(&n);
            s.warm = s.warm.max(0.4);
            ui.data_mut(|d| d.insert_temp(Self::key(id), s));
        }
    }

    pub fn show(self, ui: &mut Ui) -> Hit<usize> {
        let t = th(ui);
        let high = if self.high > 0.0 { self.high } else { ui.available_height() };
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(60.0), high.max(80.0)), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {}", self.id)));
        let key = Self::key(self.id);
        let (all, links) = (self.all, self.links);
        let mut s: Places = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        let n = all.len();
        let names: Vec<u64> = all.iter().map(|a| egui::util::hash((&a.name, &a.icon))).collect();
        let new = s.names != names;
        if new {
            // Those that were there already stay where they are. The others begin on a spiral, so that nothing is on top of
            // something else.
            let mut was: std::collections::HashMap<u64, Vec<usize>> = Default::default();
            s.names.iter().enumerate().rev().for_each(|(i, h)| was.entry(*h).or_default().push(i));
            let old: Vec<Option<usize>> = names.iter().map(|h| was.get_mut(h).and_then(Vec::pop)).collect();
            let known = old.iter().flatten().count();
            let at = old.iter().enumerate().map(|(i, o)| o.map_or_else(|| { let a = i as f32 * 2.4; vec2(a.cos(), a.sin()) * 26.0 * (i as f32 + 0.5).sqrt() }, |o| s.at[o])).collect();
            let pins = old.iter().enumerate().filter(|(_, o)| o.is_some_and(|o| s.pins.contains(&o))).map(|o| o.0).collect();
            s = Places { at, names, warm: if known * 2 > n { 0.8 } else { 1.0 }, zoom: s.zoom, shift: s.shift, free: s.free && known > 0, held: None, pins };
        }
        let push = key.with("push");
        if ui.data(|d| d.get_temp::<(f32, usize)>(push)) != Some((self.push, links.len())) {
            ui.data_mut(|d| d.insert_temp(push, (self.push, links.len())));
            s.warm = s.warm.max(0.7);
        }
        let groups = all.iter().filter_map(|a| a.group).max().map_or(0, |m| m + 1);
        let rounds = if s.warm > 0.02 { if s.warm > 0.9 { 60 } else { 3 } } else { 0 };
        // They are pulled to the middle, less so along the longer side, so that they fill the room.
        let long = (r.width() / r.height()).clamp(0.4, 3.0).sqrt();
        let down = vec2(0.012 / long, 0.012 * long);
        for _ in 0..rounds {
            let mut f = vec![egui::Vec2::ZERO; n];
            for i in 0..n {
                for k in i + 1..n {
                    let d = s.at[i] - s.at[k];
                    let l = d.length_sq().max(16.0);
                    let away = d * (2600.0 * self.push / l / l.sqrt()).min(3.0);
                    f[i] += away;
                    f[k] -= away;
                }
                f[i] -= s.at[i] * down;
            }
            for (a, b, tie) in links.iter().filter(|l| l.0 < n && l.1 < n && l.0 != l.1) {
                let d = s.at[*b] - s.at[*a];
                let pull = d * (0.045 * if *tie == Tie::Other { 0.6 } else { 1.0 } * (1.0 - 70.0 * self.push.sqrt() / d.length().max(1.0)));
                f[*a] += pull;
                f[*b] -= pull;
            }
            if groups > 1 {
                // Each goes to the middle of its group.
                let mut mid = vec![(egui::Vec2::ZERO, 0.0f32); groups];
                for (a, at) in all.iter().zip(&s.at) {
                    if let Some(g) = a.group {
                        mid[g] = (mid[g].0 + *at, mid[g].1 + 1.0);
                    }
                }
                for i in 0..n {
                    if let Some(g) = all[i].group {
                        f[i] += (mid[g].0 / mid[g].1 - s.at[i]) * 0.03;
                    }
                }
            }
            for i in (0..n).filter(|i| s.held != Some(*i) && !s.pins.contains(i)) {
                let m = f[i].length();
                s.at[i] += f[i] * (s.warm * 12.0 / m.max(1.0)).min(1.0) * 1.6;
            }
            s.warm *= 0.985;
        }
        if !s.free && s.held.is_none() && n > 0 {
            // Names need some room around the dots.
            let all = Rect::from_points(&s.at.iter().map(|v| v.to_pos2()).collect::<Vec<_>>());
            let room = (r.size() - vec2(120.0, 56.0)).max(vec2(20.0, 20.0));
            let zoom = (room.x / all.width().max(1.0)).min(room.y / all.height().max(1.0)).min(1.8) * self.push.max(0.05).sqrt();
            let shift = -all.center().to_vec2() * zoom - vec2(0.0, 5.0);
            // It follows them, without a jump.
            let k = if s.zoom <= 0.0 || new && s.warm >= 0.4 { 1.0 } else { 0.25 };
            if (zoom / s.zoom.max(1e-3) - 1.0).abs() > 0.002 || (shift - s.shift).length() > 0.5 {
                ui.ctx().request_repaint();
            }
            s.zoom += (zoom - s.zoom) * k;
            s.shift += (shift - s.shift) * k;
        }
        if s.zoom <= 0.0 {
            s.zoom = 1.0;
        }
        if s.warm > 0.02 {
            ui.ctx().request_repaint();
        }
        let place = |s: &Places, i: usize| r.center() + s.shift + s.at[i] * s.zoom;
        let grown = s.zoom.clamp(0.4, 1.8).sqrt();
        let rad = |i: usize| (5.0 + all[i].size * 9.0) * grown;
        let find = |s: &Places, p: Option<Pos2>| p.and_then(|m| (0..n).rev().find(|i| place(s, *i).distance(m) < rad(*i) + 3.0));
        let over = find(&s, resp.hover_pos());
        let mut range = None;
        let origin = ui.input(|i| i.pointer.press_origin());
        if resp.drag_started_by(egui::PointerButton::Primary) {
            s.held = find(&s, origin);
        }
        let moved = crate::pan::take(ui, r) + if resp.dragged_by(egui::PointerButton::Middle) { resp.drag_delta() } else { egui::Vec2::ZERO };
        if moved != egui::Vec2::ZERO {
            s.shift += moved;
            s.free = true;
        }
        if resp.dragged_by(egui::PointerButton::Primary) && let Some(i) = s.held.filter(|i| *i < n) {
            let z = s.zoom;
            s.at[i] += resp.drag_delta() / z;
            s.warm = s.warm.max(0.3);
            s.free = true;
        }
        let w = if ui.input(|i| i.modifiers.alt) { super::draw::wheel(ui, &resp) } else { 0.0 };
        if w != 0.0 && let Some(m) = resp.hover_pos() {
            let new = (s.zoom * 1.12f32.powf(w)).clamp(0.1, 6.0);
            // What is under the mouse stays there.
            s.shift = (m - r.center()) - ((m - r.center()) - s.shift) * (new / s.zoom);
            s.zoom = new;
            s.free = true;
        }
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let near = |i: usize| over.is_some_and(|o| o == i || links.iter().any(|l| (l.0 == o && l.1 == i) || (l.1 == o && l.0 == i)));
        for (a, b, tie) in links.iter().filter(|l| l.0 < n && l.1 < n && l.0 != l.1) {
            let lit = over.is_some_and(|o| o == *a || o == *b);
            let (from, to) = (place(&s, *a), place(&s, *b));
            let line = Stroke::new(if lit { 1.8 } else { 1.0 }, if lit { t.c.accent } else if over.is_some() { mix(t.c.main, t.c.border_strong, 0.5) } else { t.c.border_strong });
            let d = (to - from).normalized();
            match tie {
                Tie::Sibling => {
                    let side = vec2(-d.y, d.x) * 1.6;
                    p.line_segment([from + side, to + side], line);
                    p.line_segment([from - side, to - side], line);
                }
                Tie::Child => {
                    let end = to - d * (rad(*b) + 1.5);
                    p.line_segment([from, end], line);
                    let side = vec2(-d.y, d.x) * 3.4;
                    p.add(Shape::convex_polygon(vec![end, end - d * 7.0 + side, end - d * 7.0 - side], line.color, Stroke::NONE));
                }
                Tie::Other => { p.line_segment([from, to], line); }
            }
        }
        for i in 0..n {
            let (c, q) = (place(&s, i), rad(i));
            let dim = over.is_some() && !near(i);
            let on = self.chosen.is_some_and(|l| l.contains(&i));
            p.circle(c, q, if dim { mix(all[i].color, t.c.main, 0.6) } else { all[i].color }, Stroke::new(if on { 2.4 } else { 1.2 }, if on { t.c.accent } else if over == Some(i) { t.c.text_strong } else { mix(all[i].color, t.c.text, 0.25) }));
            if q > 9.0 {
                crate::icons::paint(&p, c, &all[i].icon, q * 1.05, t.c.ink);
            }
            if s.pins.contains(&i) {
                crate::icons::paint(&p, c + vec2(q * 0.75, -q * 0.75), "pin", 9.0, t.c.text_2);
            }
        }
        // As many names as there is room for, those of the largest ones first: below, above or beside their dots.
        let mut order: Vec<usize> = (0..n).filter(|i| r.expand(20.0).contains(place(&s, *i))).collect();
        let first = |i: usize| if over == Some(i) { 3 } else if near(i) { 2 } else { u8::from(self.chosen.is_some_and(|l| l.contains(&i))) };
        order.sort_by(|a, b| first(*b).cmp(&first(*a)).then(all[*b].size.total_cmp(&all[*a].size)));
        let dots: Vec<Rect> = order.iter().map(|i| Rect::from_center_size(place(&s, *i), egui::Vec2::splat(rad(*i) * 1.6))).collect();
        let mut taken: Vec<Rect> = vec![];
        for (k, i) in order.iter().enumerate() {
            let (c, q) = (place(&s, *i), rad(*i));
            let g = line(ui, &all[*i].name, t.small(), if over.is_some() && !near(*i) { t.c.faint } else { t.c.text }, 130.0);
            let w = g.size();
            let at = [c + vec2(-w.x / 2.0, q + 2.0), c - vec2(w.x / 2.0, q + 2.0 + w.y), c + vec2(q + 4.0, -w.y / 2.0), c - vec2(q + 4.0 + w.x, w.y / 2.0)].map(|m| Rect::from_min_size(m, w));
            let free = |m: &&Rect| r.expand(2.0).contains_rect(**m) && !taken.iter().any(|x| x.intersects(**m)) && !dots.iter().enumerate().any(|(o, x)| o != k && x.intersects(**m));
            let Some(m) = at.iter().find(free).or(Some(&at[0]).filter(|_| over == Some(*i))) else { continue };
            taken.push(*m);
            p.galley(m.min, g, t.c.text);
        }
        // Dragging from an empty place chooses what the frame touches.
        if s.held.is_none() && let Some(a) = origin {
            if resp.dragged_by(egui::PointerButton::Primary) && let Some(b) = resp.interact_pointer_pos() {
                p.rect(Rect::from_two_pos(a, b), 2.0, t.c.accent.gamma_multiply(0.12), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
            }
            if resp.drag_stopped_by(egui::PointerButton::Primary) && let Some(b) = resp.interact_pointer_pos().or(ui.input(|i| i.pointer.latest_pos())) {
                let q = Rect::from_two_pos(a, b);
                range = (q.area() > 40.0).then(|| (0..n).filter(|i| q.expand(rad(*i) * 0.7).contains(place(&s, *i))).collect());
            }
        }
        if resp.drag_stopped() && let Some(i) = s.held.take() {
            s.pins.insert(i);
        }
        if resp.double_clicked() && over.is_none() {
            s.free = false;
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(key, s));
        Hit { range, ..Hit::new(resp, over) }
    }
}

/// Things and lines between those that belong together.
pub fn nodes(ui: &mut Ui, id: &str, all: &[Node], links: &[(usize, usize)], high: f32) -> Option<usize> {
    let l: Vec<(usize, usize, Tie)> = links.iter().map(|l| (l.0, l.1, Tie::Other)).collect();
    Nodes::new(id, all, &l).high(high).show(ui).clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_marks() {
        assert_eq!(days(2026, 11, 18), 20775);
        assert_eq!(civil(20775), (2026, 11, 18));
        assert_eq!(WEEKDAYS[weekday(20775)], "Wed");
        let d = 20775.0 * DAY;
        assert_eq!(moment(d + 52200.0 * SECOND), "Wed Nov 18, 2026 14:30");
        let l: Vec<String> = time_ticks(d, d + DAY, 600.0, 60.0).into_iter().map(|t| t.text).collect();
        assert_eq!(l[..3], ["Wed 18", "03:00", "06:00"]);
        let l: Vec<String> = time_ticks(d, d + 300.0 * DAY, 600.0, 60.0).into_iter().map(|t| t.text).collect();
        assert!(l.contains(&"2027".to_string()) && l.contains(&"Apr".to_string()), "{l:?}");
        let l: Vec<String> = ticks(0.0, 1.0, 4.0).into_iter().map(|t| t.text).collect();
        assert_eq!(l, ["0", "0.25", "0.5", "0.75", "1"]);
        assert_eq!(short(1_200_000.0, 100_000.0), "1.2 M");
        assert_eq!(short(1500.0, 500.0), "1500");
    }

    #[test]
    fn round_marks_of_what_is_counted() {
        let l = |c: Counts, to: f64, n: f64| ticks_of(c, 0.0, to, n).into_iter().map(|t| t.at).collect::<Vec<_>>();
        const KB: f64 = 1024.0;
        assert_eq!(l(Counts::Bytes, 1100.0 * KB, 8.0), [0.0, 512.0 * KB, 1024.0 * KB]);
        assert_eq!(l(Counts::Bytes, 1000.0 * KB, 4.0), [0.0, 256.0 * KB, 512.0 * KB, 768.0 * KB]);
        assert_eq!(l(Counts::Bytes, 5.0 * KB, 5.0), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(|k| k * KB));
        assert_eq!(l(Counts::Seconds, 200.0, 4.0), [0.0, 60.0, 120.0, 180.0]);
        assert_eq!(l(Counts::Seconds, 5.0 * 3600.0, 5.0), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].map(|h| h * 3600.0));
        assert_eq!(l(Counts::Whole, 3.0, 9.0), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(l(Counts::Things, 1.0, 2.0), [0.0, 0.5, 1.0]);
        let l: Vec<f64> = log_ticks(Counts::Bytes, 50.0, 3.0 * KB * KB, 9.0).into_iter().map(|t| t.at).collect();
        assert_eq!(l, [100.0, KB, 10.0 * KB, 100.0 * KB, KB * KB]);
    }

    #[test]
    fn steps_of_ten() {
        let l: Vec<String> = log_ticks(Counts::Things, 1.0, 1000.0, 6.0).into_iter().map(|t| t.text).collect();
        assert_eq!(l, ["1", "10", "100", "1000"]);
        let l: Vec<String> = log_ticks(Counts::Things, 1.0, 12.0, 8.0).into_iter().map(|t| t.text).collect();
        assert_eq!(l, ["1", "2", "5", "10"]);
        let a = Axis { lo: 1.0, hi: 100.0, log: true, counts: Counts::Things };
        assert!((a.part(10.0) - 0.5).abs() < 1e-6 && (a.at(0.5) - 10.0).abs() < 1e-6 && a.part(0.0) == 0.0);
    }

    #[test]
    fn a_smooth_line_stays_between_its_points() {
        let l = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(20.0, 30.0), pos2(30.0, 30.0), pos2(40.0, 10.0)];
        for flip in [false, true] {
            let l: Vec<Pos2> = l.iter().map(|p| if flip { pos2(p.y, p.x) } else { *p }).collect();
            let c = curve(&l, flip);
            assert!(c.len() > 8 && l.iter().all(|p| c.iter().any(|q| q.distance(*p) < 1e-3)));
            assert!(c.iter().map(|p| if flip { p.x } else { p.y }).all(|v| (-1e-3..=30.001).contains(&v)));
        }
    }

    #[test]
    fn the_line_in_the_middle() {
        let (a, b) = trend([(0.0, 1.0), (1.0, 3.0), (2.0, 5.0)].into_iter()).unwrap();
        assert!((a - 2.0).abs() < 1e-9 && (b - 1.0).abs() < 1e-9);
        assert_eq!(trend([(1.0, 1.0), (1.0, 2.0)].into_iter()), None, "straight up");
    }

    #[test]
    fn squares_fill_all() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 200.0));
        let l = squares(&[6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0], r);
        let sum: f32 = l.iter().map(|r| r.area()).sum();
        assert!((sum - r.area()).abs() < 1.0);
        assert!(l.iter().all(|q| r.expand(0.1).contains_rect(*q)));
    }
}
