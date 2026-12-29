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

/// Round numbers between two values.
pub fn ticks(from: f64, to: f64, count: f64) -> Vec<Tick> {
    if to <= from || !(to - from).is_finite() {
        return vec![];
    }
    let raw = (to - from) / count.max(1.0);
    let p = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|k| k * p).find(|s| *s >= raw * 0.999).unwrap_or(raw);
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
}

pub struct Graph<'a> {
    id: &'a str,
    series: &'a [Series],
    form: Form,
    names: &'a [String],
    time: bool,
    unit: &'a str,
    x_title: &'a str,
    y_title: &'a str,
    goal: Option<(f64, &'a str)>,
    legend: bool,
    high: f32,
    from_zero: bool,
    say: Option<&'a dyn Fn(f64) -> String>,
}

impl<'a> Graph<'a> {
    pub fn new(id: &'a str, series: &'a [Series]) -> Graph<'a> {
        Graph { id, series, form: Form::Line, names: &[], time: false, unit: "", x_title: "", y_title: "", goal: None, legend: true, high: 0.0, from_zero: true, say: None }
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
    /// A line across: a goal, a limit.
    pub fn goal(mut self, v: f64, text: &'a str) -> Self {
        self.goal = Some((v, text));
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

    fn write(&self, v: f64, step: f64) -> String {
        match self.say {
            Some(f) => f(v),
            None if self.unit.is_empty() => short(v, step),
            None => format!("{} {}", short(v, step), self.unit),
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
            legend(ui, &t, self.series.iter().map(|s| (s.name.as_str(), s.color)), &mut off);
            ui.data_mut(|d| d.insert_temp(id, off.clone()));
        }
        let high = if self.high > 0.0 { self.high } else { ui.available_height().clamp(90.0, 4000.0) };
        let (all, response) = ui.allocate_exact_size(vec2(ui.available_width().max(40.0), high), Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {}", self.id)));
        let on: Vec<(usize, &Series)> = self.series.iter().enumerate().filter(|(i, s)| !off.contains(i) && !s.points.is_empty()).collect();
        let bars = matches!(self.form, Form::Bars | Form::Pile);
        let piled = matches!(self.form, Form::Stack | Form::Pile);
        // Where each point starts and ends in height: on top of the ones before it, if they are piled.
        let mut tops: Vec<Vec<(f64, f64, f64)>> = vec![];
        let mut sums: std::collections::BTreeMap<u64, f64> = Default::default();
        for (_, s) in &on {
            tops.push(s.points.iter().map(|[x, y]| {
                let base = if piled { let b = sums.entry(x.to_bits()).or_default(); let was = *b; *b += y; was } else { 0.0 };
                (*x, base, base + y)
            }).collect());
        }
        let each = || tops.iter().flatten();
        let (mut x0, mut x1) = (each().map(|p| p.0).fold(f64::MAX, f64::min), each().map(|p| p.0).fold(f64::MIN, f64::max));
        let (mut y0, mut y1) = (each().map(|p| p.1.min(p.2)).fold(f64::MAX, f64::min), each().map(|p| p.2).fold(f64::MIN, f64::max));
        if on.is_empty() {
            ui.painter().text(all.center(), Align2::CENTER_CENTER, "Nothing to show yet", t.font(), t.c.faint);
            return Graphed { response, over: None, clicked: None };
        }
        if !self.names.is_empty() {
            (x0, x1) = (0.0, self.names.len() as f64 - 1.0);
        }
        if !self.from_zero && !bars {
            y0 = each().map(|p| p.2).fold(f64::MAX, f64::min);
            let room = (y1 - y0).max(y1.abs() * 0.02).max(1e-9) * 0.12;
            (y0, y1) = (y0 - room, y1 + room);
        } else {
            y0 = y0.min(0.0);
        }
        if let Some((g, _)) = self.goal {
            (y0, y1) = (y0.min(g), y1.max(g * 1.04));
        }
        if y1 <= y0 {
            y1 = y0 + 1.0;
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
        // Dragging looks closer; a double click looks at everything again.
        let zid = id.with("zoom");
        if let Some((a, b)) = ui.data(|d| d.get_temp::<(f64, f64)>(zid)) {
            (x0, x1) = (a, b);
        }
        let marks = ticks(y0, y1, (all.height() / 44.0).clamp(2.0, 9.0) as f64);
        let gap = if marks.len() > 1 { marks[1].at - marks[0].at } else { 1.0 };
        if self.from_zero && y1 > 0.0 {
            y1 = y1.max(marks.last().map_or(y1, |m| m.at)) + (y1 - y0) * 0.04;
        }
        let texts: Vec<_> = marks.iter().map(|m| line(ui, &self.write(m.at, gap), t.small(), t.c.muted, 90.0)).collect();
        let left = texts.iter().map(|g| g.size().x).fold(0.0, f32::max) + 8.0 + if self.y_title.is_empty() { 0.0 } else { t.size.small + 4.0 };
        let down = t.size.small + 8.0 + if self.x_title.is_empty() { 0.0 } else { t.size.small + 4.0 };
        let r = Rect::from_min_max(all.min + vec2(left, 6.0), all.max - vec2(6.0, down));
        if r.width() < 10.0 || r.height() < 10.0 {
            return Graphed { response, over: None, clicked: None };
        }
        let at = |x: f64, y: f64| pos2(r.min.x + ((x - x0) / (x1 - x0)) as f32 * r.width(), r.max.y - ((y - y0) / (y1 - y0)) as f32 * r.height());
        let p = ui.painter();
        for (m, g) in marks.iter().zip(texts) {
            let y = at(x0, m.at).y.round() + 0.5;
            p.hline(r.x_range(), y, Stroke::new(1.0, if m.strong { t.c.border_strong } else { mix(t.c.panel, t.c.border, 0.6) }));
            p.galley(pos2(r.min.x - 6.0 - g.size().x, y - g.size().y / 2.0), g, t.c.muted);
        }
        if self.time {
            for m in time_ticks(x0, x1, r.width(), 62.0) {
                let x = at(m.at, 0.0).x.round() + 0.5;
                p.vline(x, r.max.y..=r.max.y + 4.0, Stroke::new(1.0, t.c.border_strong));
                let g = line(ui, &m.text, t.small(), if m.strong { t.c.text } else { t.c.muted }, 80.0);
                let w = g.size().x;
                p.galley(pos2((x - w / 2.0).clamp(all.min.x, all.max.x - w), r.max.y + 5.0), g, t.c.muted);
            }
        } else if !self.names.is_empty() {
            let one = r.width() / ((x1 - x0) as f32).max(1.0);
            let every = (46.0 / one).ceil().max(1.0) as usize;
            for (i, n) in self.names.iter().enumerate().step_by(every) {
                let x = at(i as f64, 0.0).x;
                if x < r.min.x - 1.0 || x > r.max.x + 1.0 {
                    continue;
                }
                let g = line(ui, n, t.small(), t.c.muted, (one * every as f32 - 6.0).max(24.0));
                p.galley(pos2(x - g.size().x / 2.0, r.max.y + 5.0), g, t.c.muted);
            }
        } else {
            for m in ticks(x0, x1, (r.width() / 70.0).max(1.0) as f64) {
                let x = at(m.at, 0.0).x;
                p.text(pos2(x, r.max.y + 5.0), Align2::CENTER_TOP, &m.text, t.small(), t.c.muted);
            }
        }
        if !self.x_title.is_empty() {
            p.text(pos2(r.center().x, all.max.y), Align2::CENTER_BOTTOM, self.x_title, t.small(), t.c.text_2);
        }
        if !self.y_title.is_empty() {
            super::nest::upwards(ui, pos2(all.min.x, r.center().y), self.y_title, t.small(), t.c.text_2, r.height());
        }
        let c = p.with_clip_rect(r.expand2(vec2(1.0, 3.0)).intersect(p.clip_rect()));
        let mouse = response.hover_pos().filter(|m| r.expand(4.0).contains(*m));
        // The place on the axis that the mouse is nearest to.
        let near = mouse.map(|m| {
            let x = x0 + ((m.x - r.min.x) / r.width()) as f64 * (x1 - x0);
            each().map(|p| p.0).min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs())).unwrap_or(x)
        });
        let wide = (step / (x1 - x0)) as f32 * r.width();
        if let Some(x) = near {
            if bars {
                c.rect_filled(Rect::from_center_size(pos2(at(x, 0.0).x, r.center().y), vec2(wide, r.height())), 0.0, t.c.text.gamma_multiply(0.05));
            } else {
                c.vline(at(x, 0.0).x, r.y_range(), Stroke::new(1.0, t.c.border_strong));
            }
        }
        for (k, ((_, s), l)) in on.iter().zip(&tops).enumerate() {
            match self.form {
                Form::Bars | Form::Pile => {
                    let n = if self.form == Form::Bars { on.len() as f32 } else { 1.0 };
                    let one = (wide * 0.76 / n).max(1.0);
                    for (x, a, b) in l {
                        let mid = at(*x, 0.0).x + if self.form == Form::Bars { (k as f32 - (n - 1.0) / 2.0) * one } else { 0.0 };
                        let b = Rect::from_two_pos(pos2(mid - one / 2.0, at(0.0, *a).y), pos2(mid + one / 2.0 - f32::from(n > 1.0 && one > 4.0), at(0.0, *b).y));
                        if b.max.x > r.min.x && b.min.x < r.max.x && b.height() > 0.2 {
                            let round = if piled { 0.0 } else { (one * 0.18).min(3.0) };
                            c.rect_filled(b, egui::CornerRadius { nw: round as u8, ne: round as u8, sw: 0, se: 0 }, if near == Some(*x) { mix(s.color, t.c.text_strong, 0.15) } else { s.color });
                        }
                    }
                }
                _ => {
                    let mut top: Vec<Pos2> = vec![];
                    let mut low: Vec<Pos2> = vec![];
                    for (x, a, b) in l {
                        let (hi, lo) = (at(*x, *b), at(*x, *a));
                        if self.form == Form::Steps && let Some(q) = top.last().copied() {
                            top.push(pos2(hi.x, q.y));
                            low.push(pos2(lo.x, low.last().unwrap().y));
                        }
                        top.push(hi);
                        low.push(lo);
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
                    if s.dots || top.len() * 9 < r.width() as usize || top.len() == 1 {
                        top.iter().for_each(|q| { c.circle_filled(*q, 2.6, s.color); });
                    }
                    if !s.dots {
                        c.add(Shape::line(top, Stroke::new(1.8, s.color)));
                    }
                }
            }
        }
        if let Some((g, text)) = self.goal {
            let y = at(0.0, g).y;
            c.extend(Shape::dashed_line(&[pos2(r.min.x, y), pos2(r.max.x, y)], Stroke::new(1.4, t.c.star), 6.0, 4.0));
            p.text(pos2(r.max.x - 3.0, y - 2.0), Align2::RIGHT_BOTTOM, text, t.small(), t.c.star);
        }
        // Which series is nearest to the mouse there.
        let mut over = None;
        if let (Some(x), Some(m)) = (near, mouse) {
            let mut rows: Vec<(usize, usize, f64, Pos2)> = vec![];
            for ((i, _), l) in on.iter().zip(&tops) {
                if let Some(n) = l.iter().position(|p| p.0 == x) {
                    rows.push((*i, n, self.series[*i].points[n][1], at(x, l[n].2)));
                }
            }
            over = rows.iter().min_by(|a, b| (a.3.y - m.y).abs().total_cmp(&(b.3.y - m.y).abs())).map(|r| (r.0, r.1));
            if !bars {
                rows.iter().for_each(|q| { c.circle(q.3, 3.6, self.series[q.0].color, Stroke::new(1.5, t.c.text_strong)); });
            }
            let head = if self.time { moment(x) } else if let Some(n) = self.names.get(x.round().max(0.0) as usize) { n.clone() } else { short(x, (x1 - x0) / 100.0) };
            rows.reverse();
            let sum: f64 = rows.iter().map(|r| r.2).sum();
            let say = |v: f64| self.write(v, gap / 10.0);
            tooltip(ui, &response, &head, rows.iter().map(|q| (self.series[q.0].color, self.series[q.0].name.clone(), say(q.2))).chain((piled && rows.len() > 1).then(|| (Color32::TRANSPARENT, "Together".to_string(), say(sum)))).collect());
        }
        if let (true, Some(a), Some(b)) = (response.dragged(), ui.input(|i| i.pointer.press_origin()), response.interact_pointer_pos()) {
            c.rect(Rect::from_x_y_ranges(a.x.min(b.x)..=a.x.max(b.x), r.y_range()), 0.0, t.c.accent.gamma_multiply(0.18), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
        }
        if response.drag_stopped() && let (Some(a), Some(b)) = (ui.input(|i| i.pointer.press_origin()), response.interact_pointer_pos().or(ui.input(|i| i.pointer.latest_pos()))) && (a.x - b.x).abs() > 8.0 {
            let x = |v: f32| x0 + ((v.clamp(r.min.x, r.max.x) - r.min.x) / r.width()) as f64 * (x1 - x0);
            ui.data_mut(|d| d.insert_temp(zid, (x(a.x.min(b.x)), x(a.x.max(b.x)))));
        }
        if response.double_clicked() {
            ui.data_mut(|d| d.remove::<(f64, f64)>(zid));
        }
        let clicked = over.filter(|_| response.clicked());
        Graphed { response, over, clicked }
    }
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

/// What the colors stand for. A click hides one, or shows it again.
pub fn legend<'a>(ui: &mut Ui, t: &Theme, all: impl Iterator<Item = (&'a str, Color32)>, off: &mut HashSet<usize>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 2.0);
        for (i, (name, c)) in all.enumerate() {
            let on = !off.contains(&i);
            let g = line(ui, name, t.small(), t.c.text, 160.0);
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 14.0, t.size.small * 1.5), Sense::click());
            let at = Rect::from_center_size(pos2(r.min.x + 5.0, r.center().y), vec2(9.0, 9.0));
            if on { ui.painter().rect_filled(at, 2.0, c); } else { ui.painter().rect_stroke(at, 2.0, Stroke::new(1.0, c), StrokeKind::Inside); }
            put(ui.painter(), r.with_min_x(r.min.x + 14.0), g, if resp.hovered() { t.c.text_strong } else if on { t.c.text_2 } else { t.c.faint });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            use super::Tips;
            if resp.tip(if on { "Click hides it" } else { "Click shows it" }).clicked() {
                if on { off.insert(i); } else { off.remove(&i); }
            }
        }
    });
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

pub fn bubbles(ui: &mut Ui, id: &str, all: &[Bubble], time: bool, titles: (&str, &str), high: f32) -> Option<usize> {
    let t = th(ui);
    let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(60.0), high.max(80.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {id}")));
    if all.is_empty() {
        return None;
    }
    let ends = |f: &dyn Fn(&Bubble) -> f64| {
        let (a, b) = all.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let room = ((b - a) * 0.08).max(if b == a { b.abs().max(1.0) * 0.5 } else { 0.0 });
        (a - room, b + room)
    };
    let ((x0, x1), (y0, y1)) = (ends(&|b| b.x), ends(&|b| b.y));
    let r = Rect::from_min_max(area.min + vec2(48.0, 6.0), area.max - vec2(8.0, t.size.small * 2.0 + 12.0));
    let at = |x: f64, y: f64| pos2(r.min.x + ((x - x0) / (x1 - x0)) as f32 * r.width(), r.max.y - ((y - y0) / (y1 - y0)) as f32 * r.height());
    let p = ui.painter();
    for m in ticks(y0, y1, (r.height() / 44.0) as f64) {
        let y = at(x0, m.at).y;
        p.hline(r.x_range(), y, Stroke::new(1.0, mix(t.c.panel, t.c.border, 0.6)));
        p.text(pos2(r.min.x - 6.0, y), Align2::RIGHT_CENTER, m.text, t.small(), t.c.muted);
    }
    let xs = if time { time_ticks(x0, x1, r.width(), 62.0) } else { ticks(x0, x1, (r.width() / 70.0) as f64) };
    for m in xs {
        p.text(pos2(at(m.at, y0).x, r.max.y + 5.0), Align2::CENTER_TOP, m.text, t.small(), t.c.muted);
    }
    p.text(pos2(r.center().x, area.max.y), Align2::CENTER_BOTTOM, titles.0, t.small(), t.c.text_2);
    super::nest::upwards(ui, pos2(area.min.x, r.center().y), titles.1, t.small(), t.c.text_2, r.height());
    let most = all.iter().map(|b| b.size).fold(0.0, f64::max).max(1e-12);
    let big = (r.width().min(r.height()) * 0.09).clamp(5.0, 42.0);
    let rad = |b: &Bubble| ((b.size.max(0.0) / most).sqrt() as f32 * big).max(3.0);
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|a, b| all[*b].size.total_cmp(&all[*a].size));
    let over = resp.hover_pos().and_then(|m| order.iter().rev().copied().find(|i| at(all[*i].x, all[*i].y).distance(m) <= rad(&all[*i]) + 1.0));
    for i in &order {
        let b = &all[*i];
        let (c, q) = (at(b.x, b.y), rad(b));
        p.circle(c, q, b.color.gamma_multiply(if over == Some(*i) { 0.9 } else { 0.6 }), Stroke::new(1.2, if over == Some(*i) { t.c.text_strong } else { b.color }));
        if q > 16.0 {
            let g = line(ui, &b.name, t.small(), t.c.text_strong, q * 1.8);
            p.galley(c - g.size() / 2.0, g, t.c.text_strong);
        }
    }
    if let Some(i) = over {
        let b = &all[i];
        tooltip(ui, &resp, &b.name, vec![(Color32::TRANSPARENT, titles.0.into(), if time { moment(b.x) } else { short(b.x, 0.01) }), (Color32::TRANSPARENT, titles.1.into(), short(b.y, 0.01)), (Color32::TRANSPARENT, "Size".into(), short(b.size, 0.01))]);
    }
    over.filter(|_| resp.clicked())
}

/// Part of a whole, which may have parts itself.
#[derive(Clone, Debug, Default)]
pub struct Share {
    pub name: String,
    pub value: f64,
    pub color: Color32,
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

/// Areas as large as the values, those with parts holding them. Returns what was clicked, from the outermost in.
pub fn treemap(ui: &mut Ui, id: &str, all: &[Share], unit: &str, high: f32) -> Option<Vec<usize>> {
    let t = th(ui);
    let (area, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(40.0), high.max(60.0)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {id}")));
    let sum: f64 = all.iter().map(|s| s.value).sum();
    let mouse = resp.hover_pos();
    let mut over: Option<(Vec<usize>, String, f64)> = None;
    #[allow(clippy::too_many_arguments)]
    fn go(ui: &Ui, t: &Theme, all: &[Share], r: Rect, path: &mut Vec<usize>, names: &str, mouse: Option<Pos2>, over: &mut Option<(Vec<usize>, String, f64)>) {
        let v: Vec<f64> = all.iter().map(|s| s.value.max(0.0)).collect();
        for (i, q) in squares(&v, r).into_iter().enumerate() {
            let q = q.shrink(0.75);
            if q.width() < 1.0 || q.height() < 1.0 || !q.is_finite() {
                continue;
            }
            let s = &all[i];
            path.push(i);
            let here = mouse.is_some_and(|m| q.contains(m));
            let name = if names.is_empty() { s.name.clone() } else { format!("{names} › {}", s.name) };
            if here {
                *over = Some((path.clone(), name.clone(), s.value));
            }
            let deep = !s.parts.is_empty() && q.width() > 46.0 && q.height() > 40.0;
            ui.painter().rect_filled(q, 3.0, if deep { mix(t.c.panel, s.color, 0.35) } else { mix(s.color, t.c.text_strong, if here { 0.18 } else { 0.0 }).gamma_multiply(0.85) });
            if q.width() > 26.0 && q.height() > t.size.small + 4.0 {
                let g = line(ui, &s.name, t.small(), t.c.text_strong, q.width() - 8.0);
                ui.painter().with_clip_rect(q).galley(q.min + vec2(4.0, 2.0), g, t.c.text_strong);
            }
            if deep {
                go(ui, t, &s.parts, Rect::from_min_max(q.min + vec2(3.0, t.size.small + 6.0), q.max - vec2(3.0, 3.0)), path, &name, mouse, over);
            }
            path.pop();
        }
    }
    go(ui, &t, all, area, &mut vec![], "", mouse, &mut over);
    let (path, name, v) = over?;
    tooltip(ui, &resp, &name, vec![(Color32::TRANSPARENT, format!("{} {unit}", short(v, v.abs() / 100.0)), format!("{:.1} %", v / sum.max(1e-12) * 100.0))]);
    resp.clicked().then_some(path)
}

/// A pie, with its parts' parts in a ring around it. In the middle, what is under the mouse.
pub fn rings(ui: &mut Ui, id: &str, all: &[Share], size: f32, middle: &str, say: &dyn Fn(f64) -> String) -> Option<Vec<usize>> {
    let t = th(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {id}")));
    let sum: f64 = all.iter().map(|s| s.value).sum();
    if sum <= 0.0 {
        ui.painter().circle_stroke(r.center(), size * 0.36, Stroke::new(size * 0.12, t.c.inset));
        return None;
    }
    let deep = all.iter().any(|s| !s.parts.is_empty());
    let (c, out) = (r.center(), size / 2.0 - 2.0);
    let edges = if deep { [out * 0.42, out * 0.72, out] } else { [out * 0.58, out, out] };
    let mouse = resp.hover_pos().map(|m| ((m - c).length(), ((m - c).angle() / std::f32::consts::TAU + 0.25).rem_euclid(1.0)));
    let mut over: Option<(Vec<usize>, String, f64)> = None;
    let mut from = 0.0f32;
    for (i, s) in all.iter().enumerate() {
        let to = from + (s.value / sum) as f32;
        let here = mouse.is_some_and(|(d, a)| d >= edges[0] && d < edges[1] && a >= from && a < to);
        if here {
            over = Some((vec![i], s.name.clone(), s.value));
        }
        slice(ui, c, edges[0], edges[1] - 1.0, from - 0.25, to - 0.25, if here { mix(s.color, t.c.text_strong, 0.2) } else { s.color });
        let mut a = from;
        for (k, q) in s.parts.iter().enumerate() {
            let b = a + (q.value / sum) as f32;
            let here = mouse.is_some_and(|(d, x)| d >= edges[1] && d < edges[2] && x >= a && x < b);
            if here {
                over = Some((vec![i, k], format!("{} › {}", s.name, q.name), q.value));
            }
            slice(ui, c, edges[1], edges[2], a - 0.25, b - 0.25, if here { mix(q.color, t.c.text_strong, 0.2) } else { q.color });
            a = b;
        }
        if all.len() > 1 {
            let d = |f: f32| { let a = (f - 0.25) * std::f32::consts::TAU; vec2(a.cos(), a.sin()) };
            ui.painter().line_segment([c + d(from) * edges[0], c + d(from) * edges[2]], Stroke::new(1.2, t.c.panel));
        }
        from = to;
    }
    let (name, v) = over.as_ref().map_or((middle.to_string(), sum), |o| (o.1.clone(), o.2));
    let g = line(ui, &say(v), t.title(), t.c.text_strong, edges[0] * 1.8);
    ui.painter().galley(c - vec2(g.size().x / 2.0, g.size().y * 0.9), g, t.c.text_strong);
    let g = line(ui, &if over.is_some() { format!("{:.0} %", v / sum * 100.0) } else { name.clone() }, t.small(), t.c.muted, edges[0] * 1.7);
    ui.painter().galley(c + vec2(-g.size().x / 2.0, 3.0), g, t.c.muted);
    if over.is_some() {
        tooltip(ui, &resp, &name, vec![(Color32::TRANSPARENT, say(v), format!("{:.1} %", v / sum * 100.0))]);
    }
    over.map(|o| o.0).filter(|_| resp.clicked())
}

/// Colored squares in rows and columns. `value` gives none where there is nothing.
#[allow(clippy::too_many_arguments)]
pub fn heat(ui: &mut Ui, id: &str, columns: &[String], rows: &[String], value: &dyn Fn(usize, usize) -> Option<f64>, color: Color32, cell: f32, say: &dyn Fn(usize, usize, f64) -> (String, String)) -> Option<(usize, usize)> {
    let t = th(ui);
    let left = rows.iter().map(|r| line(ui, r, t.small(), t.c.muted, 120.0).size().x).fold(0.0, f32::max) + 6.0;
    let head = t.size.small + 5.0;
    let (r, resp) = ui.allocate_exact_size(vec2(left + columns.len() as f32 * cell, head + rows.len() as f32 * cell), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {id}")));
    let most = (0..columns.len()).flat_map(|c| (0..rows.len()).filter_map(move |r| value(c, r))).fold(0.0, f64::max).max(1e-12);
    let p = ui.painter();
    let mut last = f32::MIN;
    for (i, c) in columns.iter().enumerate().filter(|c| !c.1.is_empty()) {
        let x = r.min.x + left + i as f32 * cell;
        let g = line(ui, c, t.small(), t.c.muted, 80.0);
        if x > last + 4.0 {
            last = x + g.size().x;
            p.galley(pos2(x, r.min.y), g, t.c.muted);
        }
    }
    let mut over = None;
    for (k, name) in rows.iter().enumerate() {
        let y = r.min.y + head + k as f32 * cell;
        if cell >= t.size.small || k % 2 == 0 {
            p.text(pos2(r.min.x, y + cell / 2.0), Align2::LEFT_CENTER, name, t.small(), t.c.muted);
        }
        for i in 0..columns.len() {
            let q = Rect::from_min_size(pos2(r.min.x + left + i as f32 * cell, y), vec2(cell, cell)).shrink((cell * 0.07).max(0.5));
            let Some(v) = value(i, k) else { continue };
            let part = if v <= 0.0 { 0.0 } else { 0.15 + 0.85 * (v / most).sqrt() as f32 };
            let here = resp.hover_pos().is_some_and(|m| q.expand(cell * 0.07).contains(m));
            p.rect_filled(q, (cell * 0.16).min(3.0), mix(t.c.inset, color, part));
            if here {
                p.rect_stroke(q, (cell * 0.16).min(3.0), Stroke::new(1.2, t.c.text_strong), StrokeKind::Outside);
                over = Some((i, k, v));
            }
        }
    }
    let (i, k, v) = over?;
    let (head, text) = say(i, k, v);
    tooltip(ui, &resp, &head, vec![(Color32::TRANSPARENT, text, String::new())]);
    resp.clicked().then_some((i, k))
}

/// Days as weeks beside each other, as on a wall calendar. Days count from 1970. Returns the one that was clicked.
pub fn heat_days(ui: &mut Ui, id: &str, from: i64, to: i64, value: &dyn Fn(i64) -> Option<f64>, color: Color32, cell: f32, say: &dyn Fn(f64) -> String) -> Option<i64> {
    let monday = from - weekday(from) as i64;
    let weeks = ((to - monday) / 7 + 1).max(1) as usize;
    let columns: Vec<String> = (0..weeks).map(|w| {
        let (_, m, d) = civil(monday + w as i64 * 7 + 6);
        if d <= 7 { MONTHS[m as usize - 1].to_string() } else { String::new() }
    }).collect();
    let rows: Vec<String> = WEEKDAYS.iter().map(|s| s.to_string()).collect();
    let day = |w: usize, d: usize| monday + (w * 7 + d) as i64;
    heat(ui, id, &columns, &rows, &|w, d| (from..=to).contains(&day(w, d)).then(|| value(day(w, d)).unwrap_or(0.0)), color, cell, &|w, d, v| (moment(day(w, d) as f64 * DAY), say(v))).map(|(w, d)| day(w, d))
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub icon: String,
    pub color: Color32,
    pub size: f32,
}

#[derive(Clone, Debug, Default)]
struct Places {
    at: Vec<egui::Vec2>,
    warm: f32,
    shift: egui::Vec2,
    zoom: f32,
    held: Option<usize>,
}

/// Things and how they are connected. They push each other away, and what is connected pulls together.
pub fn nodes(ui: &mut Ui, id: &str, all: &[Node], links: &[(usize, usize)], high: f32) -> Option<usize> {
    let t = th(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(60.0), high.max(80.0)), Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("graph {id}")));
    let key = Id::unique(("nodes", id));
    let mut s: Places = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let n = all.len();
    if s.at.len() != n {
        // A spiral, so that nothing starts on top of something else.
        s = Places { at: (0..n).map(|i| { let a = i as f32 * 2.4; vec2(a.cos(), a.sin()) * 26.0 * (i as f32 + 0.5).sqrt() }).collect(), warm: 1.0, zoom: 1.0, ..Default::default() };
    }
    if s.zoom <= 0.0 {
        s.zoom = 1.0;
    }
    let rounds = if s.warm > 0.02 { if s.warm > 0.9 { 60 } else { 3 } } else { 0 };
    for _ in 0..rounds {
        let mut f = vec![egui::Vec2::ZERO; n];
        for i in 0..n {
            for k in i + 1..n {
                let d = s.at[i] - s.at[k];
                let l = d.length_sq().max(16.0);
                let push = d * (2600.0 / l / l.sqrt()).min(3.0);
                f[i] += push;
                f[k] -= push;
            }
            f[i] -= s.at[i] * 0.012;
        }
        for (a, b) in links.iter().filter(|l| l.0 < n && l.1 < n && l.0 != l.1) {
            let d = s.at[*b] - s.at[*a];
            let pull = d * (0.045 * (1.0 - 70.0 / d.length().max(1.0)));
            f[*a] += pull;
            f[*b] -= pull;
        }
        for i in (0..n).filter(|i| s.held != Some(*i)) {
            let m = f[i].length();
            s.at[i] += f[i] * (s.warm * 12.0 / m.max(1.0)).min(1.0) * 1.6;
        }
        s.warm *= 0.985;
    }
    if s.warm > 0.02 {
        ui.ctx().request_repaint();
    }
    let place = |s: &Places, i: usize| r.center() + s.shift + s.at[i] * s.zoom;
    let rad = |i: usize| (5.0 + all[i].size * 9.0) * 0.6f32.max(ui.data(|_| 1.0)).min(1.4);
    let over = resp.hover_pos().and_then(|m| (0..n).rev().find(|i| place(&s, *i).distance(m) < rad(*i) + 3.0));
    if resp.drag_started() {
        s.held = over;
    }
    if resp.dragged() {
        match s.held {
            Some(i) if i < n => {
                let z = s.zoom;
                s.at[i] += resp.drag_delta() / z;
                s.warm = s.warm.max(0.3);
            }
            _ => s.shift += resp.drag_delta(),
        }
    }
    if resp.drag_stopped() {
        s.held = None;
    }
    let w = if ui.input(|i| i.modifiers.alt) { super::draw::wheel(ui, &resp) } else { 0.0 };
    if w != 0.0 {
        s.zoom = (s.zoom * 1.12f32.powf(w)).clamp(0.2, 4.0);
    }
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let near = |i: usize| over.is_some_and(|o| o == i || links.iter().any(|l| (l.0 == o && l.1 == i) || (l.1 == o && l.0 == i)));
    for (a, b) in links.iter().filter(|l| l.0 < n && l.1 < n) {
        let lit = over.is_some_and(|o| o == *a || o == *b);
        p.line_segment([place(&s, *a), place(&s, *b)], Stroke::new(if lit { 1.8 } else { 1.0 }, if lit { t.c.accent } else { t.c.border_strong }));
    }
    for i in 0..n {
        let (c, q) = (place(&s, i), rad(i));
        let dim = over.is_some() && !near(i);
        p.circle(c, q, if dim { mix(all[i].color, t.c.panel, 0.6) } else { all[i].color }, Stroke::new(1.2, if over == Some(i) { t.c.text_strong } else { mix(all[i].color, t.c.text, 0.25) }));
        if q > 9.0 {
            crate::icons::paint(&p, c, &all[i].icon, q * 1.05, t.c.ink);
        }
        if s.zoom > 0.6 || near(i) {
            let g = line(ui, &all[i].name, t.small(), if dim { t.c.faint } else { t.c.text }, 130.0);
            p.galley(c + vec2(-g.size().x / 2.0, q + 2.0), g, t.c.text);
        }
    }
    ui.data_mut(|d| d.insert_temp(key, s));
    over.filter(|_| resp.clicked())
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
    fn squares_fill_all() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 200.0));
        let l = squares(&[6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0], r);
        let sum: f32 = l.iter().map(|r| r.area()).sum();
        assert!((sum - r.area()).abs() < 1.0);
        assert!(l.iter().all(|q| r.expand(0.1).contains_rect(*q)));
    }
}
