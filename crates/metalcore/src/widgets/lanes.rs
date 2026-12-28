//! Lanes: things that take time, beside a ruler. The wheel with Alt looks closer, dragging moves along.

use super::draw::{line, put};
use super::graph::{moment, time_ticks};
use crate::theme::mix;
use crate::{icons, th};
use egui::{Color32, Id, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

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
}

#[derive(Clone, Debug, Default)]
pub struct Lane {
    pub title: String,
    pub icon: String,
    pub color: Option<Color32>,
    pub spans: Vec<Span>,
    /// Values over time, drawn behind the spans.
    pub curve: Vec<(f64, f32)>,
    pub high: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaneDid {
    Clicked { lane: usize, id: u64 },
    Double { lane: usize, id: u64 },
    Menu { lane: usize, id: u64 },
    /// An empty place was clicked, at this moment.
    Empty { lane: usize, at: f64 },
    /// Dragged out in an empty place.
    New { lane: usize, from: f64, to: f64 },
    /// A span was moved, or one of its ends.
    Changed { lane: usize, id: u64, from: f64, to: f64 },
    /// The ruler was clicked.
    Ruler(f64),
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
    left: f32,
    edit: bool,
    snap: f64,
}

#[derive(Clone, Copy, Debug)]
enum Held {
    Move(usize, u64, f64, f64, f64),
    From(usize, u64, f64),
    To(usize, u64, f64),
    New(usize, f64),
    Pan,
    Head,
}

impl<'a> Lanes<'a> {
    /// `view` is the stretch of time that is seen. It changes as one looks closer or moves along.
    pub fn new(id: &'a str, lanes: &'a [Lane], view: &'a mut (f64, f64), all: (f64, f64)) -> Lanes<'a> {
        Lanes { id, lanes, view, all, now: None, head: None, chosen: None, left: 130.0, edit: false, snap: 0.0 }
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
    pub fn left(mut self, w: f32) -> Self {
        self.left = w;
        self
    }
    /// Spans can be moved and drawn. Their ends keep to steps of `snap`.
    pub fn edit(mut self, snap: f64) -> Self {
        (self.edit, self.snap) = (true, snap);
        self
    }

    pub fn show(self, ui: &mut Ui) -> (Option<LaneDid>, Response) {
        let t = th(ui);
        let ruler = t.size.small + 11.0;
        let highs: Vec<f32> = self.lanes.iter().map(|l| if l.high > 0.0 { l.high } else { t.row() * 1.35 }).collect();
        let high = ruler + highs.iter().sum::<f32>() + 2.0;
        let left = self.left.min(ui.available_width() * 0.35);
        let (all, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(80.0), high), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("lanes {}", self.id)));
        let r = Rect::from_min_max(pos2(all.min.x + left, all.min.y), all.max);
        if self.view.1 <= self.view.0 {
            *self.view = self.all;
        }
        let (v0, v1) = *self.view;
        let x = |at: f64| r.min.x + ((at - v0) / (v1 - v0)) as f32 * r.width();
        let when = |x: f32| v0 + ((x - r.min.x) / r.width()) as f64 * (v1 - v0);
        let snap = |v: f64| if self.snap > 0.0 { (v / self.snap).round() * self.snap } else { v };
        let p = ui.painter().with_clip_rect(all.intersect(ui.clip_rect()));
        p.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), ruler)), 0.0, mix(t.c.panel, t.c.inset, 0.6));
        for m in time_ticks(v0, v1, r.width(), 66.0) {
            let at = x(m.at).round() + 0.5;
            p.vline(at, r.min.y + if m.strong { 0.0 } else { ruler - 5.0 }..=r.max.y, Stroke::new(1.0, if m.strong { t.c.border_strong } else { mix(t.c.panel, t.c.border, 0.55) }));
            let g = line(ui, &m.text, t.small(), if m.strong { t.c.text } else { t.c.muted }, 90.0);
            p.with_clip_rect(r.intersect(p.clip_rect())).galley(pos2(at + 4.0, r.min.y + 3.0), g, t.c.muted);
        }
        let mouse = resp.hover_pos();
        let mut over: Option<(usize, &Span, i8)> = None;
        let mut lane_at = None;
        let mut y = all.min.y + ruler;
        for (n, (l, h)) in self.lanes.iter().zip(&highs).enumerate() {
            let row = Rect::from_min_max(pos2(all.min.x, y), pos2(all.max.x, y + h));
            y += h;
            if !ui.is_rect_visible(row) {
                continue;
            }
            if mouse.is_some_and(|m| row.contains(m) && m.x > r.min.x) {
                lane_at = Some(n);
            }
            if n % 2 == 1 {
                p.rect_filled(row, 0.0, t.c.text.gamma_multiply(0.022));
            }
            p.hline(row.x_range(), row.max.y - 0.5, Stroke::new(1.0, mix(t.c.panel, t.c.border, 0.6)));
            let ic = if l.icon.is_empty() { 0.0 } else { t.size.text * 1.5 };
            if ic > 0.0 {
                icons::paint(&p, pos2(row.min.x + 6.0 + ic * 0.4, row.center().y), &l.icon, t.size.text * 1.1, l.color.unwrap_or(t.c.text_2));
            }
            let g = line(ui, &l.title, t.font(), t.c.text, left - ic - 12.0);
            put(&p, Rect::from_min_max(pos2(row.min.x + 6.0 + ic, row.min.y), row.max), g, t.c.text);
            let c = p.with_clip_rect(Rect::from_min_max(pos2(r.min.x, row.min.y), row.max).intersect(p.clip_rect()));
            if l.curve.len() > 1 {
                let color = l.color.unwrap_or(t.c.accent);
                let line: Vec<_> = l.curve.iter().filter(|q| q.0 >= v0 - (v1 - v0) * 0.1 && q.0 <= v1 + (v1 - v0) * 0.1).map(|(a, v)| pos2(x(*a), row.max.y - 3.0 - v.clamp(0.0, 1.0) * (h - 6.0))).collect();
                c.add(Shape::line(line, Stroke::new(1.4, color)));
            }
            for s in l.spans.iter().filter(|s| s.to >= v0 && s.from <= v1) {
                let (a, b) = (x(s.from), x(s.to).max(x(s.from) + 2.0));
                let q = Rect::from_min_max(pos2(a, row.min.y + 2.5), pos2(b, row.max.y - 3.5));
                let here = mouse.is_some_and(|m| q.expand2(vec2(1.5, 1.0)).contains(m) && m.x > r.min.x);
                if here {
                    let m = mouse.unwrap();
                    let end = if self.edit && q.width() > 14.0 { if m.x < q.min.x + 4.0 { -1 } else if m.x > q.max.x - 4.0 { 1 } else { 0 } } else { 0 };
                    over = Some((n, s, end));
                }
                let round = (q.width() / 3.0).min(4.0);
                c.rect_filled(q, round, if s.faint { s.color.gamma_multiply(0.35) } else if here { mix(s.color, t.c.text_strong, 0.18) } else { s.color });
                if s.faint || self.chosen == Some(s.id) {
                    c.rect_stroke(q, round, Stroke::new(if self.chosen == Some(s.id) { 2.0 } else { 1.0 }, if self.chosen == Some(s.id) { t.c.text_strong } else { s.color }), StrokeKind::Inside);
                }
                if q.width() > 20.0 {
                    let ink = if s.faint { t.c.text } else if crate::theme::light(s.color) > 0.55 { Color32::from_gray(20) } else { Color32::WHITE };
                    // The text stays in sight as long as the span is.
                    let from = q.min.x.max(r.min.x) + 5.0;
                    let ic = if s.icon.is_empty() { 0.0 } else { t.size.small * 1.4 };
                    if q.max.x - from > 12.0 {
                        icons::paint(&c, pos2(from + ic * 0.4, q.center().y), &s.icon, t.size.small * 1.1, ink);
                        put(&c, Rect::from_min_max(pos2(from + ic, q.min.y), q.max), line(ui, &s.text, t.small(), ink, q.max.x - from - ic - 3.0), ink);
                    }
                }
            }
        }
        for (at, c) in [(self.now, t.c.danger), (self.head, t.c.accent)] {
            if let Some(at) = at.filter(|a| (v0..=v1).contains(a)) {
                let q = x(at);
                p.vline(q, r.y_range(), Stroke::new(1.5, c));
                p.add(Shape::convex_polygon(vec![pos2(q - 5.0, r.min.y), pos2(q + 5.0, r.min.y), pos2(q, r.min.y + 7.0)], c, Stroke::NONE));
            }
        }
        // What the mouse does.
        let key = Id::unique(("lanes", self.id));
        let mut held: Option<Held> = ui.data(|d| d.get_temp(key)).flatten();
        let mut did = None;
        let at = resp.interact_pointer_pos().or(mouse).map(|m| when(m.x));
        let on_ruler = |y: f32| y < r.min.y + ruler;
        if resp.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin());
            held = Some(match (over, from) {
                (_, Some(o)) if on_ruler(o.y) && self.head.is_some() => Held::Head,
                (Some((n, s, 0)), Some(o)) if self.edit => Held::Move(n, s.id, s.from, s.to, when(o.x)),
                (Some((n, s, e)), _) if self.edit => if e < 0 { Held::From(n, s.id, s.to) } else { Held::To(n, s.id, s.from) },
                (None, Some(o)) if self.edit && lane_at.is_some() && !on_ruler(o.y) && !ui.input(|i| i.modifiers.shift) => Held::New(lane_at.unwrap(), snap(when(o.x))),
                _ => Held::Pan,
            });
        }
        if let (Some(h), Some(at)) = (held, at) {
            let ghost = |from: f64, to: f64, lane: usize| {
                let top = all.min.y + ruler + highs[..lane.min(highs.len())].iter().sum::<f32>();
                let q = Rect::from_min_max(pos2(x(from.min(to)), top + 2.5), pos2(x(from.max(to)), top + highs.get(lane).copied().unwrap_or(20.0) - 3.5));
                p.rect(q, 4.0, t.c.accent.gamma_multiply(0.35), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
                p.text(q.center_top() - vec2(0.0, 2.0), egui::Align2::CENTER_BOTTOM, format!("{} – {}", super::graph::hour(from.min(to), false), super::graph::hour(from.max(to), false)), t.small(), t.c.text_strong);
            };
            let done = resp.drag_stopped();
            match h {
                Held::Pan => {
                    let d = resp.drag_delta().x as f64 / r.width() as f64 * (v1 - v0);
                    *self.view = (v0 - d, v1 - d);
                }
                Held::Head => did = Some(LaneDid::Ruler(at)),
                Held::Move(lane, id, a, b, o) => {
                    let a2 = snap(a + at - o);
                    ghost(a2, a2 + b - a, lane);
                    if done { did = Some(LaneDid::Changed { lane, id, from: a2, to: a2 + b - a }) }
                }
                Held::From(lane, id, b) => {
                    let a2 = snap(at).min(b - self.snap.max(1.0));
                    ghost(a2, b, lane);
                    if done { did = Some(LaneDid::Changed { lane, id, from: a2, to: b }) }
                }
                Held::To(lane, id, a) => {
                    let b2 = snap(at).max(a + self.snap.max(1.0));
                    ghost(a, b2, lane);
                    if done { did = Some(LaneDid::Changed { lane, id, from: a, to: b2 }) }
                }
                Held::New(lane, a) => {
                    let b = snap(at);
                    ghost(a, b, lane);
                    if done && a != b { did = Some(LaneDid::New { lane, from: a.min(b), to: a.max(b) }) }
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
        let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
        if alt || shift {
            let w = super::draw::wheel(ui, &resp) as f64;
            if let (true, Some(m)) = (w != 0.0, mouse) {
                if alt {
                    let k = 1.2f64.powf(-w);
                    let mid = when(m.x);
                    let long = ((v1 - v0) * k).clamp(1e4, (self.all.1 - self.all.0).max(1e6) * 1.2);
                    let part = (mid - v0) / (v1 - v0);
                    *self.view = (mid - long * part, mid + long * (1.0 - part));
                } else {
                    let d = (v1 - v0) * 0.12 * w;
                    *self.view = (v0 - d, v1 - d);
                }
            }
        }
        if let Some((n, s, end)) = over {
            if held.is_none() {
                ui.ctx().set_cursor_icon(if end != 0 { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::PointingHand });
                let mut rows = vec![(s.color, format!("{} – {}", moment(s.from), super::graph::hour(s.to, false)), duration(s.to - s.from))];
                if !s.about.is_empty() {
                    rows.push((Color32::TRANSPARENT, s.about.clone(), String::new()));
                }
                super::graph::tooltip(ui, &resp, if s.text.is_empty() { &self.lanes[n].title } else { &s.text }, rows);
            }
            if resp.double_clicked() {
                did = Some(LaneDid::Double { lane: n, id: s.id });
            } else if resp.clicked() {
                did = Some(LaneDid::Clicked { lane: n, id: s.id });
            } else if resp.secondary_clicked() {
                did = Some(LaneDid::Menu { lane: n, id: s.id });
            }
        } else if let (true, Some(m)) = (resp.clicked(), resp.interact_pointer_pos()) {
            if on_ruler(m.y) {
                did = Some(LaneDid::Ruler(when(m.x)));
            } else if let Some(lane) = lane_at {
                did = Some(LaneDid::Empty { lane, at: when(m.x) });
            }
        }
        (did, resp)
    }
}

/// "1 h 20 min", from microseconds.
pub fn duration(us: f64) -> String {
    let s = (us / 1e6).round() as i64;
    match s {
        ..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        3600..86400 => if s / 60 % 60 == 0 { format!("{} h", s / 3600) } else { format!("{} h {} min", s / 3600, s / 60 % 60) },
        _ => { let h = s / 3600; if h % 24 == 0 { format!("{} d", h / 24) } else { format!("{} d {} h", h / 24, h % 24) } }
    }
}
