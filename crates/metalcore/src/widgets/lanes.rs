//! Lanes: things that take time, beside a ruler, sideways or downwards. The wheel with Alt looks closer.

pub use umodo_formats::words::duration;
use super::draw::{line, put};
use super::graph::{civil, hour, moment, time_ticks, weekday};
use crate::theme::mix;
use crate::{Theme, icons, th};
use egui::{Color32, CornerRadius, CursorIcon, FontId, Id, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use std::sync::Arc;

/// One that ends where it begins is a moment, and is drawn as a mark.
#[derive(Clone, Debug, Default)]
pub struct Span {
    pub id: u64,
    pub from: f64,
    pub to: f64,
    pub text: String,
    pub icon: String,
    pub color: Color32,
    /// What its tooltip says besides its name and its time.
    pub about: String,
    /// Not sure, or only planned.
    pub faint: bool,
    /// Below its name, where there is room.
    pub more: String,
    /// It can't be moved.
    pub fixed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Lane {
    pub title: String,
    pub icon: String,
    pub color: Option<Color32>,
    pub spans: Vec<Span>,
    /// Values over time, drawn behind the spans, from 0 to 1.
    pub curve: Vec<(f64, f32)>,
    pub high: f32,
    /// What the time in sight is counted from: with a lane for each day, its midnight.
    pub start: f64,
    /// Behind everything.
    pub back: Vec<(f64, f64, Color32)>,
    /// It stands out: the selected one, or today.
    pub lit: bool,
    /// Nothing in it can be changed. Dragging marks a stretch of time.
    pub fixed: bool,
    /// Along its far edge, and narrow: what really was, beside what was planned.
    pub side: Vec<Span>,
}

/// What takes whole lanes, in rows above them: where each lane is a day, something that goes on for days.
#[derive(Clone, Debug, Default)]
pub struct Top {
    pub id: u64,
    /// Its first and its last lane. They may lie beside those that are there.
    pub from: i64,
    pub to: i64,
    pub text: String,
    pub icon: String,
    pub color: Color32,
    /// What its tooltip says besides its name.
    pub about: String,
    /// Not sure, or only planned.
    pub faint: bool,
    /// It can't be moved.
    pub fixed: bool,
}

/// More rows than this aren't shown above the lanes. How many things that leaves out is said beside them.
const ROWS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaneDid {
    Clicked { lane: usize, id: u64 },
    Double { lane: usize, id: u64 },
    Menu { lane: usize, id: u64 },
    /// An empty place was clicked, at this moment.
    Empty { lane: usize, at: f64 },
    EmptyDouble { lane: usize, at: f64 },
    EmptyMenu { lane: usize, at: f64 },
    /// Dragged out in an empty place.
    New { lane: usize, from: f64, to: f64 },
    /// Marked in a lane where nothing can be changed.
    Range { lane: usize, from: f64, to: f64 },
    /// A span was moved, or one of its ends. `lane`: where it is now, `was`: where it was.
    Changed { lane: usize, was: usize, id: u64, from: f64, to: f64 },
    /// The ruler was clicked.
    Ruler(f64),
    /// The name of a lane was clicked.
    Head(usize),
    HeadMenu(usize),
    /// A lane was dragged to the place of another.
    Order { from: usize, to: usize },
    /// What takes whole lanes was carried to those so much further on.
    Top { id: u64, by: i64 },
    /// An empty place above a lane was clicked, where whatever takes whole lanes is.
    Above { lane: usize },
    AboveDouble { lane: usize },
    AboveMenu { lane: usize },
}

/// Where everything is.
#[derive(Clone, Debug)]
pub struct Geo {
    pub down: bool,
    /// Where time runs, without the names and the ruler.
    pub area: Rect,
    pub view: (f64, f64),
    /// Where the names of the lanes end, and what takes whole lanes begins.
    names: f32,
    bands: Vec<(f32, f32)>,
    starts: Vec<f64>,
}

impl Geo {
    fn ends(&self) -> (f32, f32) {
        if self.down { (self.area.min.y, self.area.max.y) } else { (self.area.min.x, self.area.max.x) }
    }
    /// The place of a moment, counted from the start of its lane.
    pub fn place(&self, at: f64) -> f32 {
        let (a, b) = self.ends();
        a + ((at - self.view.0) / (self.view.1 - self.view.0)) as f32 * (b - a)
    }
    pub fn when(&self, u: f32) -> f64 {
        let (a, b) = self.ends();
        self.view.0 + ((u - a) / (b - a)) as f64 * (self.view.1 - self.view.0)
    }
    fn u(&self, p: Pos2) -> f32 {
        if self.down { p.y } else { p.x }
    }
    fn v(&self, p: Pos2) -> f32 {
        if self.down { p.x } else { p.y }
    }
    fn rect(&self, u: (f32, f32), v: (f32, f32)) -> Rect {
        if self.down { Rect::from_min_max(pos2(v.0, u.0), pos2(v.1, u.1)) } else { Rect::from_min_max(pos2(u.0, v.0), pos2(u.1, v.1)) }
    }
    /// The whole of a lane, as far as it can be seen.
    pub fn band(&self, lane: usize) -> Rect {
        self.rect(self.ends(), self.bands.get(lane).copied().unwrap_or_default())
    }
    pub fn span(&self, lane: usize, from: f64, to: f64) -> Rect {
        let s = self.starts.get(lane).copied().unwrap_or(0.0);
        self.rect((self.place(from - s), self.place(to - s)), self.bands.get(lane).copied().unwrap_or_default())
    }
    /// The lane and the moment under a point.
    pub fn at(&self, p: Pos2) -> Option<(usize, f64)> {
        let n = self.lane(p)?;
        self.area.contains(p).then(|| (n, self.when(self.u(p)) + self.starts[n]))
    }
    fn lane(&self, p: Pos2) -> Option<usize> {
        self.bands.iter().position(|b| (b.0..b.1).contains(&self.v(p)))
    }
}

/// What is under the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LaneOver {
    #[default]
    Nothing,
    Ruler,
    Head(usize),
    Lane(usize),
    Moment(usize, u64),
    Span(usize, u64),
    End(usize, u64),
    /// What takes whole lanes, and an empty place beside it.
    Top(u64),
    Above(usize),
}

impl LaneOver {
    pub fn name(self) -> &'static str {
        match self {
            LaneOver::Nothing => "nothing",
            LaneOver::Ruler => "ruler",
            LaneOver::Head(_) | LaneOver::Lane(_) => "lane",
            LaneOver::Moment(..) => "moment",
            LaneOver::Span(..) => "span",
            LaneOver::End(..) => "end",
            LaneOver::Top(_) => "top",
            LaneOver::Above(_) => "above",
        }
    }
}

pub struct LanesShown {
    pub did: Option<LaneDid>,
    pub over: LaneOver,
    pub geo: Geo,
    /// Where each span was drawn, for what opens beside one.
    pub spots: Vec<(u64, Rect)>,
    pub response: Response,
}

/// What came of drawing the lanes.
#[derive(Default)]
struct Drawn {
    over: LaneOver,
    /// The moments that something can cling to.
    close: Vec<f64>,
    spots: Vec<(u64, Rect)>,
    /// One at the edge of a lane is under the mouse.
    side: Option<(usize, usize)>,
}

pub struct Lanes<'a> {
    id: &'a str,
    lanes: &'a [Lane],
    view: &'a mut (f64, f64),
    /// As far as one can go.
    all: (f64, f64),
    now: Option<f64>,
    head: Option<f64>,
    chosen: Option<u64>,
    range: Option<(usize, f64, f64)>,
    left: f32,
    edit: bool,
    snap: f64,
    near: bool,
    down: bool,
    share: bool,
    within: bool,
    hours: bool,
    played: bool,
    names: bool,
    name_tip: &'a str,
    tops: Option<&'a [Top]>,
    long: f32,
    least: f32,
}

#[derive(Clone, Copy, Debug)]
enum Held {
    Move { lane: usize, id: u64, from: f64, to: f64, at: f64 },
    From { lane: usize, id: u64, to: f64 },
    To { lane: usize, id: u64, from: f64 },
    New(usize, f64, bool),
    Pan,
    Playhead,
    Lane(usize),
    Top(u64, usize),
}

/// Spans of one lane that lie over each other share its width: for each one its place among how many.
fn shares(l: &[Span]) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..l.len()).collect();
    order.sort_by(|a, b| l[*a].from.total_cmp(&l[*b].from).then(l[*b].to.total_cmp(&l[*a].to)));
    let mut out = vec![(0, 1); l.len()];
    let (mut knot, mut ends): (Vec<usize>, Vec<f64>) = (vec![], vec![]);
    let mut close = |knot: &mut Vec<usize>, ends: &mut Vec<f64>| {
        knot.drain(..).for_each(|k| out[k].1 = ends.len());
        ends.clear();
    };
    let mut cols = vec![0; l.len()];
    for i in order {
        let (from, to) = (l[i].from, l[i].to.max(l[i].from + 1.0));
        if ends.iter().all(|e| *e <= from) {
            close(&mut knot, &mut ends);
        }
        let c = ends.iter().position(|e| *e <= from).unwrap_or_else(|| {
            ends.push(0.0);
            ends.len() - 1
        });
        ends[c] = to;
        cols[i] = c;
        knot.push(i);
    }
    close(&mut knot, &mut ends);
    for (o, c) in out.iter_mut().zip(cols) {
        o.0 = c;
    }
    out
}

/// The name of the day, the month or the year at the beginning of what is in sight.
fn sight(from: f64, to: f64) -> String {
    const DAY: f64 = 86_400e6;
    let d = (from / DAY).floor() as i64;
    let (y, m, day) = civil(d);
    match (to - from) / DAY {
        w if w < 5.0 => format!("{} {} {day}", super::graph::WEEKDAYS[weekday(d)], super::graph::MONTHS[m as usize - 1]),
        w if w < 200.0 => format!("{} {y}", super::time::MONTHS[m as usize - 1]),
        _ => y.to_string(),
    }
}

impl<'a> Lanes<'a> {
    /// How wide the ruler is when lanes go downwards.
    pub const RULER: f32 = 54.0;

    /// `view` is the stretch of time that is seen. It changes as one looks closer or moves along.
    pub fn new(id: &'a str, lanes: &'a [Lane], view: &'a mut (f64, f64), all: (f64, f64)) -> Lanes<'a> {
        Lanes { id, lanes, view, all, now: None, head: None, chosen: None, range: None, left: 130.0, edit: false, snap: 0.0, near: false, down: false, share: false, within: false, hours: false, played: false, names: true, name_tip: "", tops: None, long: 0.0, least: 60.0 }
    }
    pub fn now(mut self, at: f64) -> Self {
        self.now = Some(at);
        self
    }
    /// A playhead, which the ruler moves.
    pub fn head(mut self, at: f64) -> Self {
        self.head = Some(at);
        self
    }
    pub fn chosen(mut self, id: Option<u64>) -> Self {
        self.chosen = id;
        self
    }
    /// A stretch of time that is marked in a lane.
    pub fn range(mut self, r: Option<(usize, f64, f64)>) -> Self {
        self.range = r;
        self
    }
    pub fn left(mut self, w: f32) -> Self {
        self.left = w;
        self
    }
    /// Spans can be moved and drawn. Their ends keep to steps of `snap`.
    pub fn edit(mut self, snap: f64) -> Self {
        (self.edit, self.snap) = (true, snap);
        self
    }
    /// What is dragged clings to the ends of other spans, to now, and to the playhead.
    pub fn near(mut self) -> Self {
        self.near = true;
        self
    }
    /// Time runs from top to bottom.
    pub fn down(mut self, yes: bool) -> Self {
        self.down = yes;
        self
    }
    /// What happens at the same time in a lane lies side by side.
    pub fn share(mut self) -> Self {
        self.share = true;
        self
    }
    /// Nothing outside of what there is can be seen.
    pub fn within(mut self) -> Self {
        self.within = true;
        self
    }
    /// The ruler only says the time of the day.
    pub fn hours(mut self) -> Self {
        self.hours = true;
        self
    }
    /// The ruler says how far everything is from the beginning, as in a film.
    pub fn played(mut self) -> Self {
        (self.hours, self.played) = (true, true);
        self
    }
    /// The app writes the names of the lanes itself.
    pub fn no_names(mut self) -> Self {
        self.names = false;
        self
    }
    /// What a click on the name of a lane does.
    pub fn name_tip(mut self, s: &'a str) -> Self {
        self.name_tip = s;
        self
    }
    /// Above lanes that go downwards, what takes whole ones. There is room for it even if there is nothing.
    pub fn tops(mut self, l: &'a [Top]) -> Self {
        self.tops = Some(l);
        self
    }
    /// How much room time has when it runs downwards.
    pub fn long(mut self, h: f32) -> Self {
        self.long = h;
        self
    }
    /// No lane that goes downwards gets narrower than this.
    pub fn least(mut self, w: f32) -> Self {
        self.least = w;
        self
    }

    pub fn show(self, ui: &mut Ui) -> LanesShown {
        let t = th(ui);
        let n = self.lanes.len();
        if self.view.1 <= self.view.0 {
            *self.view = self.all;
        }
        let across = t.size.small + 11.0;
        let highs: Vec<f32> = self.lanes.iter().map(|l| if l.high > 0.0 { l.high } else { t.row() * 1.35 }).collect();
        let (size, left) = if self.down {
            let long = if self.long > 0.0 { self.long } else { ui.available_height().max(120.0) };
            (vec2(ui.available_width().max(Self::RULER + self.least * n as f32), long), 0.0)
        } else {
            (vec2(ui.available_width().max(80.0), across + highs.iter().sum::<f32>() + 2.0), self.left.min(ui.available_width() * 0.35))
        };
        let (all, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        crate::fingers::held_first(&resp);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("lanes {}", self.id)));
        let name_high = if self.names { across + 4.0 } else { 0.0 };
        let tops = self.tops.filter(|_| self.down).map(|l| super::weeks::stacked(&l.iter().map(|x| (x.from, x.to)).collect::<Vec<_>>(), n));
        let row = (t.row() * 0.86).round();
        let rows = tops.iter().flatten().map(|x| x.0 + 1).max().unwrap_or(0).min(ROWS);
        let above = if tops.is_some() { (rows as f32 * (row + 2.0)).max(8.0) + 3.0 } else { 0.0 };
        let area = if self.down { Rect::from_min_max(all.min + vec2(Self::RULER, name_high + above), all.max) } else { Rect::from_min_max(all.min + vec2(left, across), all.max) };
        let mut bands = vec![];
        if self.down {
            let w = area.width() / n.max(1) as f32;
            bands.extend((0..n).map(|k| (area.min.x + k as f32 * w, area.min.x + (k + 1) as f32 * w)));
        } else {
            let mut y = area.min.y;
            for h in &highs {
                bands.push((y, y + h));
                y += h;
            }
        }
        let g = Geo { down: self.down, area, view: *self.view, names: all.min.y + name_high, bands, starts: self.lanes.iter().map(|l| l.start).collect() };
        let clip = all.intersect(ui.clip_rect());
        let p = ui.painter().with_clip_rect(clip);
        self.ruler(ui, &p, &t, &g, all, across);
        let mouse = resp.hover_pos();
        let mut d = self.spans(ui, &p, &t, &g, all, mouse);
        if let Some(l) = &tops {
            self.above(ui, &p, &t, &g, all, l, row, &resp, &mut d);
        }
        // Now, and the playhead.
        for (at, c, whole) in [(self.now, t.c.danger, false), (self.head, t.c.accent, true)] {
            let Some(at) = at else { continue };
            for k in 0..n.max(1) {
                let u = g.place(at - g.starts.get(k).copied().unwrap_or(0.0));
                let (a, b) = g.ends();
                if !(a..=b).contains(&u) {
                    continue;
                }
                let one = g.starts.iter().all(|s| *s == g.starts[0]);
                let v = if one { if self.down { (g.area.min.x, g.area.max.x) } else { (g.area.min.y, g.area.max.y) } } else { g.bands[k] };
                let q = g.rect((u, u), v);
                p.line_segment([q.min, q.max], Stroke::new(1.5, c));
                let tip = q.min;
                let (x, y) = if self.down { (vec2(0.0, 5.0), vec2(6.0, 0.0)) } else { (vec2(5.0, 0.0), vec2(0.0, 6.0)) };
                if !whole || !self.down {
                    p.add(Shape::convex_polygon(vec![tip - x, tip + x, tip + y], c, Stroke::NONE));
                }
                if one {
                    break;
                }
            }
        }
        if let Some((k, a, b)) = self.range {
            p.rect(g.span(k, a.min(b), a.max(b)), 2.0, t.c.accent.gamma_multiply(0.2), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
        }
        let (over, spots) = (d.over, std::mem::take(&mut d.spots));
        let did = self.mouse(ui, &p, &t, &g, all, &resp, &d);
        LanesShown { did, over, geo: g, spots, response: resp }
    }

    /// What takes whole lanes, in rows between their names and the time.
    #[expect(clippy::too_many_arguments)]
    fn above(&self, ui: &Ui, p: &egui::Painter, t: &Theme, g: &Geo, all: Rect, l: &[(usize, usize, usize, usize)], row: f32, resp: &Response, d: &mut Drawn) {
        let Some(tops) = self.tops else { return };
        p.hline(all.x_range(), g.area.min.y - 0.5, Stroke::new(1.0, t.c.border));
        let mouse = resp.hover_pos();
        for (k, a, b, i) in l.iter().filter(|x| x.0 < ROWS) {
            let s = &tops[*i];
            let y = g.names + *k as f32 * (row + 2.0);
            let q = Rect::from_min_max(pos2(g.bands[*a].0 + 2.0, y), pos2(g.bands[*b].1 - 2.0, y + row));
            let here = mouse.is_some_and(|m| q.contains(m));
            if here {
                d.over = LaneOver::Top(s.id);
            }
            d.spots.push((s.id, q));
            super::weeks::bar(ui, p, t, q, &s.text, &s.icon, s.color, s.faint, self.chosen == Some(s.id), here);
        }
        let out: Vec<&str> = l.iter().filter(|x| x.0 >= ROWS).map(|x| &*tops[x.3].text).collect();
        if !out.is_empty() {
            let q = Rect::from_min_max(pos2(all.min.x, g.names), pos2(g.area.min.x, g.area.min.y));
            p.text(q.center(), egui::Align2::CENTER_CENTER, format!("+{}", out.len()), t.small(), t.c.text_2);
            if mouse.is_some_and(|m| q.contains(m)) {
                use super::Tips;
                let _ = resp.clone().tip(out.join("\n"));
            }
        }
    }

    fn ruler(&self, ui: &Ui, p: &egui::Painter, t: &Theme, g: &Geo, all: Rect, across: f32) {
        let r = g.area;
        let back = mix(t.c.panel, t.c.inset, 0.6);
        let bar = if self.down { Rect::from_min_max(pos2(all.min.x, r.min.y), pos2(r.min.x, r.max.y)) } else { Rect::from_min_max(pos2(r.min.x, all.min.y), pos2(r.max.x, r.min.y)) };
        p.rect_filled(bar, 0.0, back);
        let (v0, v1) = g.view;
        let (long, least) = if self.down { (r.height(), 34.0) } else { (r.width(), 66.0) };
        let ticks = time_ticks(v0, v1, long, least);
        let faint = mix(t.c.panel, t.c.border, 0.55);
        // What is in sight has a name at its start, also when its own mark is out of sight. No other text lies half below it.
        let name = (!self.hours && !self.down).then(|| line(ui, &sight(v0, v1), t.strong_small(), t.c.text_strong, 140.0));
        let first = ticks.iter().find(|m| m.strong).map_or(f32::MAX, |m| g.place(m.at));
        let name = name.map(|l| (bar.min.x + l.size().x + 12.0, l)).filter(|x| first > x.0);
        for m in &ticks {
            let at = g.place(m.at).round() + 0.5;
            let strong = m.strong && !self.hours;
            let c = if strong { t.c.border_strong } else { faint };
            let text = if self.played { super::time::clock((m.at / 1000.0) as i64, false) } else if self.hours { hour(m.at, false) } else { m.text.clone() };
            let l = line(ui, &text, t.small(), if strong { t.c.text } else { t.c.muted }, 90.0);
            if self.down {
                p.hline(r.min.x - if strong { bar.width() } else { 5.0 }..=r.max.x, at, Stroke::new(1.0, c));
                if at + l.size().y < r.max.y + 2.0 {
                    p.galley(pos2(bar.max.x - 7.0 - l.size().x, at + 1.0), l, t.c.muted);
                }
            } else {
                p.vline(at, all.min.y + if strong { 0.0 } else { across - 5.0 }..=r.max.y, Stroke::new(1.0, c));
                if name.as_ref().is_none_or(|x| at + 2.0 > x.0) {
                    p.with_clip_rect(bar.union(r).intersect(p.clip_rect())).galley(pos2(at + 4.0, all.min.y + 3.0), l, t.c.muted);
                }
            }
        }
        if let Some((to, l)) = name {
            p.rect_filled(Rect::from_min_max(bar.min, pos2(to, bar.min.y + across)), 0.0, back);
            p.galley(pos2(bar.min.x + 5.0, bar.min.y + 3.0), l, t.c.text_strong);
        }
    }

    /// Draws the lanes.
    #[expect(clippy::too_many_arguments)]
    fn spans(&self, ui: &Ui, p: &egui::Painter, t: &Theme, g: &Geo, all: Rect, mouse: Option<Pos2>) -> Drawn {
        let Drawn { mut over, mut close, mut spots, mut side } = Drawn::default();
        let (v0, v1) = g.view;
        if let Some(m) = mouse {
            let in_names = if g.down { m.y < g.area.min.y } else { m.x < g.area.min.x };
            let on_ruler = if g.down { m.x < g.area.min.x } else { m.y < g.area.min.y };
            over = match g.lane(m) {
                _ if on_ruler => LaneOver::Ruler,
                Some(k) if in_names && g.down && m.y >= g.names => LaneOver::Above(k),
                Some(k) if in_names => LaneOver::Head(k),
                Some(k) => LaneOver::Lane(k),
                None => LaneOver::Nothing,
            };
        }
        let border = mix(t.c.panel, t.c.border, 0.6);
        for (n, l) in self.lanes.iter().enumerate() {
            let band = g.band(n);
            let row = if g.down { band.with_min_y(all.min.y) } else { band.with_min_x(all.min.x) };
            if !ui.is_rect_visible(row) {
                continue;
            }
            if l.lit {
                p.rect_filled(row, 0.0, t.c.accent.gamma_multiply(0.07));
            } else if n % 2 == 1 && !g.down {
                p.rect_filled(row, 0.0, t.c.text.gamma_multiply(0.022));
            }
            let s0 = l.start;
            for (a, b, c) in &l.back {
                p.rect_filled(g.span(n, a.max(v0 + s0), b.min(v1 + s0)), 0.0, *c);
            }
            if g.down {
                p.vline(row.max.x - 0.5, row.y_range(), Stroke::new(1.0, border));
            } else {
                p.hline(row.x_range(), row.max.y - 0.5, Stroke::new(1.0, border));
            }
            if self.names {
                let head = if g.down { Rect::from_min_max(row.min, pos2(row.max.x, g.names)) } else { Rect::from_min_max(row.min, pos2(g.area.min.x, row.max.y)) };
                if over == LaneOver::Head(n) {
                    p.rect_filled(head.shrink(1.0), 3.0, t.c.row_hover);
                }
                let ic = if l.icon.is_empty() { 0.0 } else { t.size.text * 1.5 };
                let c = if l.lit || over == LaneOver::Head(n) { t.c.text_strong } else { t.c.text };
                let c = l.color.filter(|_| g.down && l.icon.is_empty()).unwrap_or(c);
                // Where there is only room for its icon, that says it.
                let room = head.width() - ic - 12.0;
                let name = line(ui, if ic > 0.0 && room < t.size.text * 1.5 { "" } else { &l.title }, if l.lit { t.strong() } else { t.font() }, c, room);
                // Above its lane a name is in the middle, as in the head of a table.
                let x = if g.down { (head.center().x - (ic + name.size().x) / 2.0).max(head.min.x + 6.0) } else { head.min.x + 6.0 };
                if ic > 0.0 {
                    icons::paint(p, pos2(x + ic * 0.4, head.center().y), &l.icon, t.size.text * 1.1, l.color.unwrap_or(t.c.text_2));
                }
                put(p, head.with_min_x(x + ic), name, c);
            }
            let c = p.with_clip_rect(band.intersect(p.clip_rect()));
            for (k, s) in l.side.iter().enumerate().filter(|(_, s)| s.to - s0 >= v0 && s.from - s0 <= v1) {
                let q = g.rect((g.place(s.from - s0), g.place(s.to - s0)), (g.bands[n].1 - 7.0, g.bands[n].1 - 1.0));
                if q.width().min(q.height()) < 0.5 {
                    continue;
                }
                c.rect_filled(q, 1.0, s.color.gamma_multiply(0.75));
                if mouse.is_some_and(|m| q.expand2(if g.down { vec2(2.0, 0.0) } else { vec2(0.0, 2.0) }).contains(m) && g.area.contains(m)) {
                    side = Some((n, k));
                }
            }
            if l.curve.len() > 1 {
                let color = l.color.unwrap_or(t.c.accent);
                let room = (v1 - v0) * 0.1;
                let (a, b) = g.bands[n];
                let line: Vec<_> = l.curve.iter().filter(|q| q.0 - s0 >= v0 - room && q.0 - s0 <= v1 + room).map(|(at, v)| {
                    let u = g.place(at - s0);
                    let v = v.clamp(0.0, 1.0) * (b - a - 6.0);
                    if g.down { pos2(a + 3.0 + v, u) } else { pos2(u, b - 3.0 - v) }
                }).collect();
                c.add(Shape::line(line, Stroke::new(1.4, color)));
            }
            let parts = if self.share { shares(&l.spans) } else { vec![] };
            for (k, s) in l.spans.iter().enumerate().filter(|(_, s)| s.to - s0 >= v0 && s.from - s0 <= v1) {
                if self.near {
                    close.extend([s.from - s0, s.to - s0]);
                }
                let (a, mut b) = (g.place(s.from - s0), g.place(s.to - s0));
                let (mut c0, mut c1) = g.bands[n];
                if g.down { (c0, c1) = (c0 + 1.5, c1 - 6.0) } else { (c0, c1) = (c0 + 2.5, c1 - 3.5) }
                if s.to <= s.from {
                    // A moment.
                    let m = g.rect((a, a), ((c0 + c1) / 2.0, (c0 + c1) / 2.0)).center();
                    let r = t.size.small * 0.85;
                    let here = mouse.is_some_and(|q| q.distance(m) < r + 2.0);
                    if here {
                        over = LaneOver::Moment(n, s.id);
                    }
                    spots.push((s.id, Rect::from_center_size(m, vec2(r * 2.0, r * 2.0))));
                    c.circle(m, r, if here { mix(s.color, t.c.text_strong, 0.18) } else { s.color }, Stroke::new(if self.chosen == Some(s.id) { 2.5 } else { 1.0 }, if self.chosen == Some(s.id) { t.c.text_strong } else { t.c.panel }));
                    icons::paint(&c, m, if s.icon.is_empty() { "dot" } else { &s.icon }, t.size.small, on(s.color));
                    continue;
                }
                b = b.max(a + 2.0);
                if let Some((at, of)) = parts.get(k).filter(|x| x.1 > 1) {
                    let w = (c1 - c0) / *of as f32;
                    (c0, c1) = (c0 + w * *at as f32, c0 + w * (*at + 1) as f32 - 1.5);
                }
                let q = g.rect((a, b), (c0, c1));
                spots.push((s.id, q.intersect(g.area)));
                let here = mouse.is_some_and(|m| q.expand2(vec2(1.0, 1.0)).contains(m) && g.area.contains(m));
                if here {
                    let u = g.u(mouse.unwrap());
                    let end = self.edit && !l.fixed && !s.fixed && b - a > 14.0 && (u < a + 4.0 || u > b - 4.0);
                    over = if end { LaneOver::End(n, s.id) } else { LaneOver::Span(n, s.id) };
                }
                self.span(ui, &c, t, g, q, s, here, (c1 - c0, b - a));
            }
        }
        Drawn { over, close, spots, side }
    }

    #[expect(clippy::too_many_arguments)]
    fn span(&self, ui: &Ui, c: &egui::Painter, t: &Theme, g: &Geo, q: Rect, s: &Span, here: bool, (wide, long): (f32, f32)) {
        let chosen = self.chosen == Some(s.id);
        let round = (long / 3.0).min(4.0);
        c.rect_filled(q, round, if s.faint { mix(t.c.panel, s.color, if here { 0.4 } else { 0.27 }) } else if here { mix(s.color, t.c.text_strong, 0.18) } else { s.color });
        if s.faint || chosen {
            c.rect_stroke(q, round, Stroke::new(if chosen { 2.0 } else { 1.0 }, if chosen { t.c.text_strong } else { s.color }), StrokeKind::Inside);
        } else if g.down {
            c.rect_stroke(q, round, Stroke::new(1.0, mix(s.color, t.c.panel, 0.35)), StrokeKind::Inside);
        }
        let ink = if s.faint { t.c.text } else { on(s.color) };
        let ic = if s.icon.is_empty() { 0.0 } else { t.size.small * 1.4 };
        // The text stays in sight as long as the span is.
        let from = pos2(q.min.x.max(g.area.min.x) + 5.0, q.min.y.max(g.area.min.y));
        if g.down {
            let small = t.size.small * 1.35;
            if long < small * 0.8 || wide < 16.0 {
                return;
            }
            let room = Rect::from_min_max(from + vec2(0.0, if long < small + 5.0 { (long - small) / 2.0 } else { 2.5 }), q.max - vec2(3.0, 1.0));
            let one = c.with_clip_rect(q.intersect(c.clip_rect()));
            // An icon only where the first word has room beside it.
            let word = s.text.split(' ').next().unwrap_or("");
            let ic = if ic > 0.0 && line(ui, word, t.strong_small(), ink, f32::INFINITY).size().x + ic > room.width() { 0.0 } else { ic };
            let rows = ((room.height() + 2.0) / small).floor().max(1.0) as usize;
            let mut job = egui::text::LayoutJob::default();
            let f = |font: FontId, c: Color32| egui::TextFormat { font_id: font, color: c, line_height: Some(small), ..Default::default() };
            job.append(&s.text, ic, f(t.strong_small(), ink));
            if !s.more.is_empty() {
                job.append(&format!("{}{}", if rows > 1 { "\n" } else { "  " }, s.more), 0.0, f(t.small(), ink.gamma_multiply(0.8)));
            }
            job.wrap = egui::text::TextWrapping { max_width: room.width().max(4.0), max_rows: rows, ..Default::default() };
            let l: Arc<egui::Galley> = ui.painter().layout_job(job);
            if ic > 0.0 {
                icons::paint(&one, room.min + vec2(ic * 0.4, small * 0.5), &s.icon, t.size.small * 1.05, ink);
            }
            one.galley(room.min, l, ink);
        } else if long > 20.0 && q.max.x - from.x > 12.0 {
            icons::paint(c, pos2(from.x + ic * 0.4, q.center().y), &s.icon, t.size.small * 1.1, ink);
            put(c, Rect::from_min_max(pos2(from.x + ic, q.min.y), q.max), line(ui, &s.text, t.small(), ink, q.max.x - from.x - ic - 3.0), ink);
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn mouse(self, ui: &mut Ui, p: &egui::Painter, t: &Theme, g: &Geo, all: Rect, resp: &Response, d: &Drawn) -> Option<LaneDid> {
        let (over, close) = (d.over, &d.close);
        let (v0, v1) = g.view;
        let per = (v1 - v0) / (g.ends().1 - g.ends().0).max(1.0) as f64;
        let start = |lane: usize| g.starts.get(lane).copied().unwrap_or(0.0);
        // Steps, and what is close by.
        let snap = |v: f64| {
            if self.near && let Some(c) = close.iter().chain([self.now, self.head].iter().flatten()).min_by(|a, b| (*a - v).abs().total_cmp(&(*b - v).abs())) && (c - v).abs() < per * 6.0 {
                return *c;
            }
            if self.snap > 0.0 { (v / self.snap).round() * self.snap } else { v }
        };
        let of = |id: u64| self.lanes.iter().enumerate().find_map(|(n, l)| l.spans.iter().find(|s| s.id == id).map(|s| (n, s)));
        let key = Id::unique(("lanes", self.id));
        let mut held: Option<Held> = ui.data(|d| d.get_temp(key)).flatten();
        let mut did = None;
        let mouse = resp.interact_pointer_pos().or(resp.hover_pos());
        let u = mouse.map(|m| g.u(m));
        let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
        if resp.drag_started()
            && let Some(from) = ui.input(|i| i.pointer.press_origin())
        {
            let at = g.when(g.u(from));
            let force = self.edit && (shift || alt);
            // What was under the mouse when it went down.
            held = Some(if ui.input(|i| i.pointer.button_down(PointerButton::Middle)) { Held::Pan } else {
                match over {
                    LaneOver::Ruler if self.head.is_some() => Held::Playhead,
                    LaneOver::Head(n) => Held::Lane(n),
                    LaneOver::Top(id) if self.tops.into_iter().flatten().any(|s| s.id == id && !s.fixed) => Held::Top(id, g.lane(from).unwrap_or(0)),
                    LaneOver::Lane(n) | LaneOver::Moment(n, _) | LaneOver::Span(n, _) | LaneOver::End(n, _) if self.lanes[n].fixed => if shift { Held::Pan } else { Held::New(n, snap(at), true) },
                    LaneOver::Span(n, id) | LaneOver::Moment(n, id) if self.edit && !force => match of(id) {
                        Some((_, s)) if !s.fixed => Held::Move { lane: n, id, from: s.from, to: s.to, at: at + start(n) },
                        _ => Held::New(n, snap(at), false),
                    },
                    LaneOver::End(n, id) if !force => match of(id) {
                        Some((_, s)) if at + start(n) < (s.from + s.to) / 2.0 => Held::From { lane: n, id, to: s.to },
                        Some((_, s)) => Held::To { lane: n, id, from: s.from },
                        None => Held::Pan,
                    },
                    LaneOver::Lane(n) | LaneOver::Span(n, _) | LaneOver::End(n, _) | LaneOver::Moment(n, _) if self.edit => Held::New(n, snap(at), false),
                    _ => Held::Pan,
                }
            });
        }
        if let (Some(h), Some(u)) = (held, u) {
            let at = g.when(u);
            let ghost = |from: f64, to: f64, lane: usize| {
                let (a, b) = (from.min(to), from.max(to));
                let q = g.span(lane, a + start(lane), b + start(lane)).shrink2(if g.down { vec2(1.5, 0.0) } else { vec2(0.0, 2.5) });
                p.rect(q, 4.0, t.c.accent.gamma_multiply(0.35), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
                let text = if b > a { format!("{} – {}  {}", hour(a, false), hour(b, false), duration(b - a)) } else { hour(a, false) };
                let l = line(ui, &text, t.strong_small(), t.c.text_strong, 300.0);
                let place = if g.down { q.left_top() + vec2(4.0, 2.0) } else { pos2(q.center().x - l.size().x / 2.0, q.min.y - l.size().y) };
                p.rect_filled(Rect::from_min_size(place, l.size()).expand2(vec2(4.0, 1.0)), 3.0, t.c.raised.gamma_multiply(0.9));
                p.galley(place, l, t.c.text_strong);
            };
            let done = resp.drag_stopped();
            let least = self.snap.max(per);
            match h {
                Held::Pan => {
                    let d = if g.down { resp.drag_delta().y } else { resp.drag_delta().x } as f64 * per;
                    *self.view = (v0 - d, v1 - d);
                }
                Held::Playhead => did = Some(LaneDid::Ruler(at)),
                Held::Lane(from) => {
                    let to = mouse.and_then(|m| g.lane(m)).unwrap_or(from);
                    let (a, b) = g.bands[to];
                    let edge = if to > from { b } else { a };
                    let q = if g.down { Rect::from_min_max(pos2(edge - 1.0, all.min.y), pos2(edge + 1.0, all.max.y)) } else { Rect::from_min_max(pos2(all.min.x, edge - 1.0), pos2(all.max.x, edge + 1.0)) };
                    if to != from {
                        p.rect_filled(q, 1.0, t.c.accent);
                    }
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    if done && to != from {
                        did = Some(LaneDid::Order { from, to });
                    }
                }
                Held::Top(id, from) => {
                    let by = mouse.and_then(|m| g.lane(m)).map_or(0, |to| to as i64 - from as i64);
                    if let Some(s) = self.tops.into_iter().flatten().find(|s| s.id == id) {
                        let most = g.bands.len() as i64 - 1;
                        let (a, b) = ((s.from + by).clamp(0, most) as usize, (s.to + by).clamp(0, most) as usize);
                        let q = Rect::from_min_max(pos2(g.bands[a].0 + 1.0, g.names - 1.0), pos2(g.bands[b].1 - 1.0, g.area.min.y - 1.0));
                        p.rect(q, t.round_small(), t.c.accent.gamma_multiply(0.12), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
                    }
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    if done && by != 0 {
                        did = Some(LaneDid::Top { id, by });
                    }
                }
                Held::Move { lane, id, from, to, at: o } => {
                    let now = mouse.and_then(|m| g.lane(m)).filter(|l| !self.lanes[*l].fixed).unwrap_or(lane);
                    // From where it was in its lane to where it is in this one.
                    let a = snap(from - start(lane) + at - (o - start(lane)));
                    ghost(a, a + to - from, now);
                    if done {
                        did = Some(LaneDid::Changed { lane: now, was: lane, id, from: a + start(now), to: a + to - from + start(now) });
                    }
                }
                Held::From { lane, id, to } => {
                    let a = snap(at).min(to - start(lane) - least);
                    ghost(a, to - start(lane), lane);
                    if done {
                        did = Some(LaneDid::Changed { lane, was: lane, id, from: a + start(lane), to });
                    }
                }
                Held::To { lane, id, from } => {
                    let b = snap(at).max(from - start(lane) + least);
                    ghost(from - start(lane), b, lane);
                    if done {
                        did = Some(LaneDid::Changed { lane, was: lane, id, from, to: b + start(lane) });
                    }
                }
                Held::New(lane, a, range) => {
                    let b = snap(at);
                    ghost(a, b, lane);
                    if done && a != b {
                        let (from, to) = (a.min(b) + start(lane), a.max(b) + start(lane));
                        did = Some(if range { LaneDid::Range { lane, from, to } } else { LaneDid::New { lane, from, to } });
                    }
                }
            }
            if done {
                held = None;
            }
        }
        if !resp.dragged() && !resp.drag_started() {
            held = None;
        }
        ui.data_mut(|d| d.insert_temp(key, held));
        if alt || shift != self.down {
            let w = super::draw::wheel(ui, resp) as f64;
            if let (true, Some(u)) = (w != 0.0, u) {
                if alt {
                    let mid = g.when(u);
                    let long = ((v1 - v0) * 1.2f64.powf(-w)).clamp(if self.within { 1800e6 } else { 1e4 }, (self.all.1 - self.all.0).max(1e6) * if self.within { 1.0 } else { 1.2 });
                    let part = (mid - v0) / (v1 - v0);
                    *self.view = (mid - long * part, mid + long * (1.0 - part));
                } else {
                    let d = (v1 - v0) * 0.12 * w;
                    *self.view = (v0 - d, v1 - d);
                }
            }
        }
        if self.within {
            let v = &mut *self.view;
            let long = (v.1 - v.0).min(self.all.1 - self.all.0);
            v.0 = v.0.clamp(self.all.0, self.all.1 - long);
            v.1 = v.0 + long;
        }
        if held.is_some() {
            return did;
        }
        let whole = |id: u64| of(id);
        match over {
            LaneOver::Span(n, id) | LaneOver::End(n, id) | LaneOver::Moment(n, id) => {
                let icon = match over {
                    LaneOver::End(..) if g.down => CursorIcon::ResizeVertical,
                    LaneOver::End(..) => CursorIcon::ResizeHorizontal,
                    _ => CursorIcon::PointingHand,
                };
                ui.ctx().set_cursor_icon(icon);
                if let Some((_, s)) = whole(id) {
                    let mut rows = vec![if s.to > s.from { (s.color, format!("{} – {}", moment(s.from), hour(s.to, false)), duration(s.to - s.from)) } else { (s.color, moment(s.from), String::new()) }];
                    if !s.about.is_empty() {
                        rows.push((Color32::TRANSPARENT, s.about.clone(), String::new()));
                    }
                    super::graph::tooltip(ui, resp, if s.text.is_empty() { &self.lanes[n].title } else { &s.text }, rows);
                }
                if resp.double_clicked() {
                    did = Some(LaneDid::Double { lane: n, id });
                } else if resp.clicked() {
                    did = Some(LaneDid::Clicked { lane: n, id });
                } else if resp.secondary_clicked() {
                    did = Some(LaneDid::Menu { lane: n, id });
                }
            }
            LaneOver::Top(id) => {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if let Some(s) = self.tops.into_iter().flatten().find(|s| s.id == id) {
                    super::graph::tooltip(ui, resp, &s.text, s.about.lines().map(|l| (Color32::TRANSPARENT, l.to_string(), String::new())).collect());
                }
                let lane = mouse.and_then(|m| g.lane(m)).unwrap_or(0);
                if resp.double_clicked() {
                    did = Some(LaneDid::Double { lane, id });
                } else if resp.clicked() {
                    did = Some(LaneDid::Clicked { lane, id });
                } else if resp.secondary_clicked() {
                    did = Some(LaneDid::Menu { lane, id });
                }
            }
            LaneOver::Above(lane) => {
                if resp.double_clicked() {
                    did = Some(LaneDid::AboveDouble { lane });
                } else if resp.clicked() {
                    did = Some(LaneDid::Above { lane });
                } else if resp.secondary_clicked() {
                    did = Some(LaneDid::AboveMenu { lane });
                }
            }
            LaneOver::Head(n) => {
                if !self.name_tip.is_empty() {
                    use super::Tips;
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    let _ = resp.clone().tip(self.name_tip);
                }
                if resp.clicked() {
                    did = Some(LaneDid::Head(n));
                } else if resp.secondary_clicked() {
                    did = Some(LaneDid::HeadMenu(n));
                }
            }
            _ => if let Some(m) = resp.interact_pointer_pos().or(resp.hover_pos()) {
                if let Some(s) = d.side.and_then(|(n, k)| self.lanes[n].side.get(k)) {
                    let mut rows = vec![(s.color, format!("{} – {}", moment(s.from), hour(s.to, false)), duration(s.to - s.from))];
                    rows.extend(s.about.lines().map(|l| (Color32::TRANSPARENT, l.to_string(), String::new())));
                    super::graph::tooltip(ui, resp, &s.text, rows);
                }
                let at = g.when(g.u(m));
                match over {
                    LaneOver::Ruler if resp.clicked() => did = Some(LaneDid::Ruler(at)),
                    LaneOver::Lane(lane) => {
                        let at = at + start(lane);
                        if resp.double_clicked() {
                            did = Some(LaneDid::EmptyDouble { lane, at });
                        } else if resp.clicked() {
                            did = Some(LaneDid::Empty { lane, at });
                        } else if resp.secondary_clicked() {
                            did = Some(LaneDid::EmptyMenu { lane, at });
                        }
                    }
                    _ => {}
                }
            },
        }
        did
    }
}

/// What can be read on a color: white, unless it is too light for that.
pub fn on(c: Color32) -> Color32 {
    if crate::theme::contrast(c, Color32::WHITE) < 3.0 { Color32::from_gray(20) } else { Color32::WHITE }
}

/// A corner that isn't used says that a part goes on elsewhere.
pub fn cut(round: f32, before: bool, after: bool) -> CornerRadius {
    let r = round as u8;
    CornerRadius { nw: if before { 0 } else { r }, sw: if before { 0 } else { r }, ne: if after { 0 } else { r }, se: if after { 0 } else { r } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_by_side() {
        let s = |from: f64, to: f64| Span { from, to, ..Default::default() };
        assert_eq!(shares(&[s(0.0, 2.0), s(1.0, 3.0), s(2.0, 4.0), s(5.0, 6.0)]), vec![(0, 2), (1, 2), (0, 2), (0, 1)]);
        assert_eq!(sight(0.0, 1e9), "Thu Jan 1");
    }
}
