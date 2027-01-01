//! What only shows something: text with an icon, progress, small graphs, sound.

use super::draw::{line, put};
use super::tip::Tips;
use crate::theme::mix;
use crate::{icons, th};
use egui::{Align, Align2, Color32, FontId, Layout, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

/// The logo of Umodo.
pub fn logo(ui: &Ui, center: egui::Pos2, size: f32) {
    let px = (size * ui.ctx().pixels_per_point()).round().max(1.0) as u32;
    let key = egui::Id::unique(("logo", px));
    let t: egui::TextureHandle = match ui.data(|d| d.get_temp(key)) {
        Some(t) => t,
        None => {
            let t = ui.ctx().load_texture("logo", crate::render::logo(px), egui::TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(key, t.clone()));
            t
        }
    };
    ui.painter().image(t.id(), Rect::from_center_size(center, vec2(size, size)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// Text with or without an icon, on one line.
pub fn entry(ui: &mut Ui, icon: &str, text: &str, font: FontId, c: Color32) -> Response {
    let t = th(ui);
    let k = font.size;
    let ic = if icon.is_empty() { 0.0 } else { k * 1.2 + if text.is_empty() { 0.0 } else { 5.0 } };
    let g = line(ui, text, font, c, ui.available_width() - ic);
    let high = if ui.layout().is_horizontal() { t.row().max(g.size().y) } else { g.size().y.max(k * 1.3) };
    let (r, resp) = ui.allocate_exact_size(vec2(ic + g.size().x, high), Sense::hover());
    if ui.is_rect_visible(r) {
        icons::paint(ui.painter(), pos2(r.min.x + k * 0.6, r.center().y), icon, k * 1.2, mix(c, t.c.accent_2_light, 0.25));
        let cut = g.elided;
        put(ui.painter(), Rect::from_min_max(pos2(r.min.x + ic, r.min.y), r.max), g, c);
        if cut {
            return resp.tip(text);
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    resp
}

/// A line of a list: what something is, and what is said of it. It can be clicked as a whole.
#[derive(Clone, Default)]
pub struct Line<'a> {
    /// A point in this color at its beginning.
    pub dot: Option<Color32>,
    /// Small, in a column of its own before the name, as a time.
    pub lead: &'a str,
    pub icon: &'a str,
    /// The color of its icon.
    pub ink: Option<Color32>,
    pub text: &'a str,
    /// Small, behind its name.
    pub says: &'a str,
    /// Small, at its end.
    pub right: &'a str,
    /// How much there is of it, as a bar behind it.
    pub part: Option<f32>,
    /// It is the selected one.
    pub on: bool,
    /// It isn't in force: hidden, or over.
    pub dim: bool,
    /// On a ground of its own, as something that can be carried away.
    pub card: bool,
    /// Small, below its name, in as many lines as it takes.
    pub more: &'a str,
    /// Small and gray, in one line below that. What stands at its end goes there too.
    pub foot: &'a str,
    pub drag: bool,
    /// 0: all there is.
    pub wide: f32,
    pub high: f32,
}

impl Line<'_> {
    pub fn show(self, ui: &mut Ui) -> Response {
        self.show_with(ui, |_| ())
    }
    /// With something at its right.
    pub fn show_with(self, ui: &mut Ui, right: impl FnOnce(&mut Ui)) -> Response {
        let t = th(ui);
        let wide = if self.wide > 0.0 { self.wide } else { ui.available_width() };
        let row = if self.high > 0.0 { self.high } else { t.row() };
        let more = (!self.more.is_empty()).then(|| ui.painter().layout(self.more.into(), t.small(), t.c.text_2, (wide - 14.0).max(20.0)));
        let foot = if self.foot.is_empty() { 0.0 } else { t.size.small * 1.5 };
        let tall = more.is_some() || foot > 0.0;
        let size = vec2(wide, row + more.as_ref().map_or(0.0, |g| g.size().y) + foot + if tall { 7.0 } else { 0.0 });
        let (r, resp) = ui.allocate_exact_size(size, if self.drag { Sense::click_and_drag() } else { Sense::click() });
        if self.drag {
            crate::fingers::held_first(&resp);
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, resp.enabled(), self.on, self.text));
        if !ui.is_rect_visible(r) {
            return resp;
        }
        let p = ui.painter().clone();
        let back = match (self.on, resp.contains_pointer(), self.card) {
            (true, ..) | (_, true, true) => t.c.raised_2,
            (_, _, true) => t.c.raised,
            (_, true, _) => t.c.row_hover,
            _ => Color32::TRANSPARENT,
        };
        p.rect_filled(r, t.round_small(), back);
        if let Some(k) = self.part.filter(|k| *k > 0.0) {
            let c = self.dot.or(self.ink).unwrap_or(t.c.accent);
            p.rect_filled(r.with_max_x(r.min.x + r.width() * k.min(1.0)), t.round_small(), c.gamma_multiply(0.2));
        }
        let (r, low) = (Rect::from_min_size(r.min, vec2(r.width(), row)), r);
        // What is at its right comes first: the name gets what it leaves.
        let mut u = ui.new_child(UiBuilder::new().id_salt(resp.id).max_rect(r.shrink2(vec2(3.0, 0.0))).layout(Layout::right_to_left(Align::Center)));
        right(&mut u);
        let mut end = u.min_rect().min.x.min(r.max.x - 3.0);
        let dim = |c: Color32| if self.dim { mix(c, t.c.panel, 0.55) } else { c };
        let y = r.center().y;
        if foot > 0.0 {
            let q = Rect::from_min_max(pos2(low.min.x + 7.0, low.max.y - foot - 4.0), pos2(low.max.x - 6.0, low.max.y - 4.0));
            let g = line(ui, self.right, t.small(), dim(t.c.text_2), q.width() * 0.5);
            let w = g.size().x;
            put(&p, q.with_min_x(q.max.x - w), g, t.c.text_2);
            let room = q.width() - if w > 0.0 { w + 6.0 } else { 0.0 };
            put(&p, q, line(ui, self.foot, t.small(), dim(t.c.muted), room), t.c.muted);
        } else if !self.right.is_empty() {
            let g = line(ui, self.right, t.small(), dim(t.c.text_2), r.width() * 0.5);
            end -= g.size().x + 3.0;
            put(&p, Rect::from_min_max(pos2(end, r.min.y), r.max), g, t.c.text_2);
            end -= 4.0;
        }
        let mut x = r.min.x + 5.0;
        if let Some(c) = self.dot {
            p.circle_filled(pos2(x + 4.5, y), 4.0, dim(c));
            x += 15.0;
        }
        if !self.lead.is_empty() {
            let g = line(ui, self.lead, t.small(), dim(t.c.text_2), 90.0);
            let w = g.size().x.max(t.size.small * 3.4);
            put(&p, Rect::from_min_max(pos2(x, r.min.y), pos2(x + w, r.max.y)), g, t.c.text_2);
            x += w + 5.0;
        }
        if !self.icon.is_empty() {
            icons::paint(&p, pos2(x + t.size.text * 0.55, y), self.icon, t.size.text * 1.1, dim(self.ink.unwrap_or(t.c.text_2)));
            x += t.size.text * 1.1 + 6.0;
        }
        if let Some(g) = more {
            p.galley(pos2(low.min.x + 7.0, r.max.y), g, dim(t.c.text_2));
        }
        let ink = dim(if self.on || tall { t.c.text_strong } else { t.c.text });
        let g = line(ui, self.text, if tall { t.strong() } else { t.font() }, ink, end - x);
        let (w, cut) = (g.size().x, g.elided);
        put(&p, Rect::from_min_max(pos2(x, r.min.y), pos2(end, r.max.y)), g, ink);
        x += w + 7.0;
        if !self.says.is_empty() && end - x > 24.0 {
            let c = dim(t.c.muted);
            put(&p, Rect::from_min_max(pos2(x, r.min.y), pos2(end, r.max.y)), line(ui, self.says, t.small(), c, end - x), c);
        }
        if cut { resp.tip(self.text) } else { resp }
    }
}

/// A time that goes on by itself: how much has passed, or how much is left. With a ring around it, if it has a size.
#[derive(Clone, Default)]
pub struct Clock<'a> {
    /// Milliseconds. Below 0: it has been over for so long.
    pub ms: i64,
    /// It runs down.
    pub down: bool,
    /// It stands still.
    pub still: bool,
    /// How long all of it takes, for the ring.
    pub of: i64,
    /// How large the ring is. 0: only the time.
    pub size: f32,
    /// In place of the time.
    pub text: &'a str,
    /// Below the time, and what is there once it is over.
    pub says: &'a str,
    pub over: &'a str,
    pub color: Color32,
    /// Another color for the last of it: for so many milliseconds.
    pub soon: Option<(i64, Color32)>,
    /// What the time is written with if there is no ring.
    pub font: Option<FontId>,
}

impl Clock<'_> {
    pub fn show(self, ui: &mut Ui) -> Response {
        let t = th(ui);
        let over = self.down && !self.still && self.ms <= 0;
        let color = match self.soon {
            _ if over => t.c.danger,
            Some((k, c)) if self.down && !self.still && self.ms < k => c,
            _ => self.color,
        };
        let s = if self.down { self.ms + 999 } else { self.ms }.div_euclid(1000);
        let time = if self.text.is_empty() { umodo_formats::words::watch(s) } else { self.text.into() };
        // Until another second is there, or the ring is a bit longer.
        if !self.still {
            let next = if self.down { self.ms.rem_euclid(1000) + 1 } else { 1000 - self.ms.rem_euclid(1000) };
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(if self.size > 0.0 { next.min(100) } else { next } as u64));
        }
        if self.size <= 0.0 {
            let g = ui.painter().layout_no_wrap(time, self.font.unwrap_or(t.font()), color);
            let high = if ui.layout().is_horizontal() { t.row().max(g.size().y) } else { g.size().y };
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x, high), Sense::hover());
            put(ui.painter(), r, g, color);
            return resp;
        }
        let (r, resp) = ui.allocate_exact_size(vec2(self.size, self.size), Sense::hover());
        let (c, o) = (r.center(), self.size / 2.0);
        let part = if self.of <= 0 { 0.0 } else { (self.ms as f32 / self.of as f32).clamp(0.0, 1.0) };
        let part = if self.down && self.of > 0 { 1.0 - part } else { part };
        slice(ui, c, o * 0.86, o, 0.0, 1.0, t.c.raised);
        if part > 0.002 {
            slice(ui, c, o * 0.86, o, -0.25, part - 0.25, color);
        }
        ui.painter().text(c, Align2::CENTER_CENTER, &time, FontId::new(self.size * 0.21, t.strong().family), t.c.text_strong);
        let below = if over && !self.over.is_empty() { self.over } else { self.says };
        ui.painter().text(c + vec2(0.0, self.size * 0.17), Align2::CENTER_CENTER, below, t.small(), t.c.text_2);
        resp
    }
}

/// A point with a word, as in a legend.
pub fn point(ui: &mut Ui, c: Color32, text: &str) -> Response {
    let t = th(ui);
    let g = line(ui, text, t.small(), t.c.text_2, 220.0);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + if text.is_empty() { 12.0 } else { 15.0 }, if ui.layout().is_horizontal() { t.row() } else { t.size.small * 1.5 }), Sense::hover());
    ui.painter().circle_filled(pos2(r.min.x + 5.0, r.center().y), 4.5, c);
    if !text.is_empty() {
        ui.painter().text(pos2(r.max.x, r.center().y), Align2::RIGHT_CENTER, text, t.small(), t.c.text_2);
    }
    resp
}

/// A bar that fills up. Past the end it starts over in another color. `mark`: a notch where it starts to count.
pub fn progress(ui: &mut Ui, part: f32, wide: f32, text: &str, mark: Option<f32>) -> Response {
    let t = th(ui);
    let high = if text.is_empty() { 7.0 } else { t.row() * 0.72 };
    let (r, resp) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
    let p = ui.painter();
    let round = (high / 2.0).min(t.shape.round);
    p.rect(r, round, t.c.inset, Stroke::new(1.0, t.c.border), StrokeKind::Inside);
    let bar = |f: f32, c: Color32| {
        let b = Rect::from_min_max(r.min, pos2(r.min.x + r.width() * f.clamp(0.0, 1.0), r.max.y));
        if f > 0.0 {
            p.with_clip_rect(b.intersect(p.clip_rect())).rect_filled(r.shrink(1.0), round, c);
        }
    };
    super::draw::note(ui.ctx(), "progress", r);
    let own = |k: &str, c: Color32| t.said_color("progress", k).unwrap_or(c);
    let done = own("done", t.c.done);
    if part < 1.0 {
        bar(part, own("fill", t.c.progress));
    } else {
        bar(1.0, done);
        bar(part - 1.0, own("over", t.c.star));
    }
    if let Some(m) = mark.filter(|m| *m > 0.0 && *m < 1.0) {
        let x = r.min.x + r.width() * m;
        p.vline(x, r.y_range(), Stroke::new(1.5, t.c.text_strong));
    }
    if !text.is_empty() {
        let g = line(ui, text, t.small(), t.c.text_strong, wide - 6.0);
        let at = r.center() - g.size() / 2.0;
        p.galley(at + vec2(0.0, 1.0), p.layout_no_wrap(g.text().into(), t.small(), Color32::from_black_alpha(if t.dark { 190 } else { 0 })), t.c.text);
        p.galley(at, g, t.c.text_strong);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{:.0} %", part * 100.0)));
    resp
}

/// The same as a ring, with an icon in it.
pub fn ring(ui: &mut Ui, part: f32, size: f32, icon: &str) -> Response {
    let t = th(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let (c, rad) = (r.center(), size / 2.0 - 2.5);
    let arc = |to: f32| (0..=48).map(|i| { let a = (i as f32 / 48.0 * to.clamp(0.0, 1.0) - 0.25) * std::f32::consts::TAU; c + vec2(a.cos(), a.sin()) * rad }).collect::<Vec<_>>();
    let p = ui.painter();
    p.circle_stroke(c, rad, Stroke::new(4.0, t.c.inset));
    if part > 0.0 {
        p.add(Shape::line(arc(part.min(1.0)), Stroke::new(4.0, if part >= 1.0 { t.c.done } else { t.c.progress })));
    }
    if part > 1.0 {
        p.add(Shape::line(arc(part - 1.0), Stroke::new(4.0, t.c.star)));
    }
    icons::paint(p, c, icon, size * 0.42, t.c.text_2);
    resp
}

/// Something goes on, and nobody knows how long.
pub fn waits(ui: &mut Ui, size: f32) -> Response {
    let t = th(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let (c, rad) = (r.center(), size / 2.0 - 2.5);
    let from = (ui.input(|i| i.time) * 0.9).fract() as f32;
    let arc: Vec<_> = (0..=20).map(|i| { let a = (from + i as f32 / 20.0 * 0.3) * std::f32::consts::TAU; c + vec2(a.cos(), a.sin()) * rad }).collect();
    ui.painter().circle_stroke(c, rad, Stroke::new(3.0, t.c.inset));
    ui.painter().add(Shape::line(arc, Stroke::new(3.0, t.c.accent_light)));
    ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    resp
}

/// A small line of values.
pub fn spark(ui: &mut Ui, v: &[f64], size: egui::Vec2, c: Color32) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::hover());
    let (lo, hi) = (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
    if v.len() < 2 || !lo.is_finite() {
        return resp;
    }
    let q = r.shrink(2.0);
    let at = |i: usize| pos2(egui::lerp(q.x_range(), i as f32 / (v.len() - 1) as f32), egui::lerp(q.max.y..=q.min.y, if hi > lo { ((v[i] - lo) / (hi - lo)) as f32 } else { 0.5 }));
    let line: Vec<_> = (0..v.len()).map(at).collect();
    let mut m = egui::Mesh::default();
    for (i, a) in line.iter().enumerate() {
        m.colored_vertex(*a, c.gamma_multiply(0.28));
        m.colored_vertex(pos2(a.x, q.max.y), c.gamma_multiply(0.02));
        if i > 0 {
            let k = i as u32 * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    ui.painter().add(Shape::mesh(m));
    ui.painter().circle_filled(*line.last().unwrap(), 2.2, c);
    ui.painter().add(Shape::line(line, Stroke::new(1.5, c)));
    resp
}

/// Small bars of values.
pub fn bars(ui: &mut Ui, v: &[f64], size: egui::Vec2, c: Color32) -> Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::hover());
    let hi = v.iter().copied().fold(0.0, f64::max);
    if hi <= 0.0 {
        return resp;
    }
    let w = r.width() / v.len() as f32;
    for (i, x) in v.iter().enumerate() {
        let h = ((x / hi) as f32 * r.height()).max(1.0);
        let b = Rect::from_min_max(pos2(r.min.x + w * i as f32, r.max.y - h), pos2(r.min.x + w * (i + 1) as f32 - (w * 0.2).min(1.5), r.max.y));
        ui.painter().rect_filled(b, 1.0, c);
    }
    resp
}

/// A small pie of shares, each with its color.
pub fn pie(ui: &mut Ui, v: &[(f64, Color32)], size: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    slices(ui, r.center(), 0.0, size / 2.0 - 1.0, v);
    resp
}

/// The slices of a ring between two distances from its middle.
pub fn slices(ui: &Ui, c: egui::Pos2, inner: f32, outer: f32, v: &[(f64, Color32)]) {
    let sum: f64 = v.iter().map(|x| x.0).sum();
    if sum <= 0.0 {
        return;
    }
    let mut from = -0.25f32;
    for (x, color) in v {
        let to = from + (x / sum) as f32;
        slice(ui, c, inner, outer, from, to, *color);
        from = to;
    }
}

/// One slice, from and to a part of the whole turn, starting at the right.
pub fn slice(ui: &Ui, c: egui::Pos2, inner: f32, outer: f32, from: f32, to: f32, color: Color32) {
    let n = (((to - from).abs() * 96.0).ceil() as usize).max(1);
    let mut m = egui::Mesh::default();
    let dir = |f: f32| { let a = f * std::f32::consts::TAU; vec2(a.cos(), a.sin()) };
    for i in 0..=n {
        let d = dir(egui::lerp(from..=to, i as f32 / n as f32));
        m.colored_vertex(c + d * inner, color);
        m.colored_vertex(c + d * outer, color);
        if i > 0 {
            let k = i as u32 * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    ui.painter().add(Shape::mesh(m));
    // The edges of a mesh are rough; a thin line over them smooths them.
    let arc = |r: f32| (0..=n).map(|i| c + dir(egui::lerp(from..=to, i as f32 / n as f32)) * r).collect::<Vec<_>>();
    ui.painter().add(Shape::line(arc(outer), Stroke::new(1.0, color)));
    if inner > 0.0 {
        ui.painter().add(Shape::line(arc(inner), Stroke::new(1.0, color)));
    }
}

/// How loud something is, now and just before, around a middle.
pub fn sound(ui: &mut Ui, levels: &[f32], size: f32, c: Color32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let n = levels.len().max(1);
    for (i, l) in levels.iter().enumerate() {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        let from = size * 0.2;
        ui.painter().line_segment([r.center() + d * from, r.center() + d * (from + (size * 0.28) * l.clamp(0.04, 1.0))], Stroke::new(2.0, c));
    }
    resp
}

/// A short word on a tinted ground, as for a tag.
pub fn chip(ui: &mut Ui, icon: &str, text: &str, hue: Option<f32>) -> Response {
    let t = th(ui);
    let k = t.size.small;
    let ic = if icon.is_empty() { 0.0 } else { k * 1.35 };
    let g = line(ui, text, t.small(), t.c.chip_ink, 220.0);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + ic + 10.0, (k * 1.55).round()), Sense::click());
    super::draw::note(ui.ctx(), "tag", r);
    let fill = hue.map_or(t.said_color("tag", "fill").unwrap_or(t.c.raised_2), |h| mix(t.c.raised_2, t.hue(h), 0.45));
    let fill = if resp.hovered() { mix(fill, t.c.text, 0.12) } else { fill };
    ui.painter().rect_filled(r, if t.said("tag", "round").is_some() { t.round_of("tag") } else { t.round_small() }, fill);
    icons::paint(ui.painter(), pos2(r.min.x + 5.0 + k * 0.55, r.center().y), icon, k * 1.1, t.c.chip_ink);
    put(ui.painter(), Rect::from_min_max(pos2(r.min.x + 5.0 + ic, r.min.y), r.max), g, t.c.chip_ink);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    resp
}

/// Something that isn't there yet, in the middle of the place it would take: what it is, and what to do about it.
pub fn nothing(ui: &mut Ui, icon: &str, title: &str, text: &str) {
    let t = th(ui);
    let r = ui.available_rect_before_wrap();
    let c = pos2(r.center().x, r.min.y + (r.height() * 0.4).clamp(50.0, 260.0));
    icons::paint(ui.painter(), c - vec2(0.0, 30.0), icon, 38.0, t.c.faint);
    let g = line(ui, title, t.title(), t.c.text_2, r.width() - 20.0);
    ui.painter().galley(c - vec2(g.size().x / 2.0, 2.0), g, t.c.text_2);
    let mut job = egui::text::LayoutJob::simple(text.into(), t.font(), t.c.muted, (r.width() - 40.0).clamp(60.0, 420.0));
    job.halign = egui::Align::Center;
    let g = ui.painter().layout_job(job);
    let high = g.size().y;
    ui.painter().galley(c + vec2(0.0, 26.0), g, t.c.muted);
    ui.allocate_space(vec2(r.width(), (c.y - r.min.y + (high + 38.0).max(70.0)).max(0.0)));
}
