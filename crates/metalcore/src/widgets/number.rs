//! Numbers: boxes to type or drag them in, and sliders.

use super::draw::{encase, line, look, put, wheel};
use super::field::Field;
use super::tip::Tips;
use crate::theme::mix;
use crate::{icons, th};
use egui::emath::Numeric;
use egui::{Color32, CornerRadius, CursorIcon, Id, Key, Rect, Response, Sense, Stroke, Ui, Widget, WidgetInfo, pos2, vec2};

type GetSet<'a> = Box<dyn FnMut(Option<f64>) -> f64 + 'a>;

fn get_set<'a, T: Numeric>(v: &'a mut T) -> GetSet<'a> {
    Box::new(move |new| {
        if let Some(n) = new {
            *v = T::from_f64(n);
        }
        v.to_f64()
    })
}

pub use umodo_formats::words::{digits, number as write};

/// What someone typed as a number; a comma may stand for the point, and simple sums are worked out.
pub fn read(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let s = s.trim_end_matches(|c: char| c.is_alphabetic() || c == '%' || c == '°').trim();
    if let Ok(v) = s.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    // a+b, a-b, a*b, a/b, from left to right with * and / first.
    let mut terms: Vec<f64> = vec![];
    let (mut op, mut num) = ('+', String::new());
    for c in s.chars().chain(['+']) {
        if c.is_ascii_digit() || c == '.' || (c == '-' && num.is_empty() && (op == '*' || op == '/' || terms.is_empty())) {
            num.push(c);
        } else if c == ' ' {
        } else if "+-*/".contains(c) {
            let v: f64 = num.parse().ok()?;
            match op {
                '+' => terms.push(v),
                '-' => terms.push(-v),
                '*' => *terms.last_mut()? *= v,
                _ => *terms.last_mut()? /= v,
            }
            op = c;
            num.clear();
        } else {
            return None;
        }
    }
    let v: f64 = terms.iter().sum();
    v.is_finite().then_some(v)
}

/// A box for a number. A click types one, dragging sideways and the wheel change it by steps.
pub struct Num<'a> {
    value: GetSet<'a>,
    step: f64,
    min: f64,
    max: f64,
    unit: &'a str,
    tip: &'a str,
    wide: f32,
    arrows: bool,
    endless: bool,
    mixed: bool,
    typing: bool,
    bare: bool,
    name: &'a str,
}

impl<'a> Num<'a> {
    pub fn new<T: Numeric>(v: &'a mut T) -> Num<'a> {
        Num {
            value: get_set(v),
            step: if T::INTEGRAL { 1.0 } else { 0.1 },
            min: T::MIN.to_f64(),
            max: T::MAX.to_f64(),
            unit: "",
            tip: "",
            wide: 64.0,
            arrows: false,
            endless: false,
            mixed: false,
            typing: false,
            bare: false,
            name: "",
        }
    }
    /// From a function that sets the value if it is given one, and says it.
    pub fn with(f: impl FnMut(Option<f64>) -> f64 + 'a) -> Num<'a> {
        let mut zero = 0.0f64;
        let n = Num::new(&mut zero);
        let (step, wide) = (n.step, n.wide);
        Num { value: Box::new(f), step, min: f64::MIN, max: f64::MAX, unit: "", tip: "", wide, arrows: false, endless: false, mixed: false, typing: false, bare: false, name: "" }
    }
    pub fn step(mut self, s: f64) -> Self {
        self.step = s;
        self
    }
    pub fn range(mut self, min: f64, max: f64) -> Self {
        (self.min, self.max) = (min, max);
        self
    }
    pub fn unit(mut self, u: &'a str) -> Self {
        self.unit = u;
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }
    pub fn name(mut self, s: &'a str) -> Self {
        self.name = s;
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.wide = w;
        self
    }
    /// Arrows up and down at its right.
    pub fn arrows(mut self) -> Self {
        self.arrows = true;
        self
    }
    /// Below the lowest value there is "∞", which is kept as 0.
    pub fn endless(mut self) -> Self {
        self.endless = true;
        self
    }
    /// Its value is typed from now on, as after a click.
    pub fn typing(mut self, now: bool) -> Self {
        self.typing = now;
        self
    }
    /// Several items with different values: a dash instead of a number.
    pub fn mixed(mut self, m: bool) -> Self {
        self.mixed = m;
        self
    }
    /// Without an encasing, as in a table.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    fn fit(&self, v: f64) -> f64 {
        if self.endless && v < self.min {
            return 0.0;
        }
        let v = if self.step > 0.0 { (v / self.step).round() * self.step } else { v };
        // 0.30000000000000004 isn't what anyone set.
        let k = 10f64.powi(digits(self.step) as i32 + 2);
        ((v * k).round() / k).clamp(self.min, self.max)
    }
}

impl Widget for Num<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let t = th(ui);
        let id = ui.next_auto_id().with("number");
        ui.skip_ahead_auto_ids(1);
        let now = (self.value)(None);
        let mut new = None;
        let typing: Option<String> = ui.data(|d| d.get_temp(id));
        let arrows = if self.arrows { 14.0 * t.size.zoom } else { 0.0 };
        let mut resp;
        if let Some(mut s) = typing {
            let first = ui.data(|d| d.get_temp::<bool>(id.with("first"))).unwrap_or(false);
            let wrong = read(&s).is_none() && !s.trim().is_empty();
            let f = Field::new(&mut s).id(id.with("field")).wide(self.wide).focus(first).wrong(wrong).show(ui);
            if first {
                select_all(ui, id.with("field"), s.chars().count());
                ui.data_mut(|d| d.insert_temp(id.with("first"), false));
            }
            let stop = ui.input(|i| i.key_pressed(Key::Escape));
            if f.done && !first {
                if !stop {
                    new = read(&s);
                }
                ui.data_mut(|d| d.remove::<String>(id));
            } else {
                ui.data_mut(|d| d.insert_temp(id, s));
            }
            resp = f.response;
        } else {
            let (r, re) = ui.allocate_exact_size(vec2(self.wide, t.row()), Sense::click_and_drag());
            resp = re;
            let inner = Rect::from_min_max(r.min, pos2(r.max.x - arrows, r.max.y));
            if resp.dragged() {
                let d: f32 = ui.data(|d| d.get_temp(id.with("drag"))).unwrap_or(0.0) + resp.drag_delta().x - resp.drag_delta().y * 0.0;
                let steps = (d / 7.0).trunc();
                ui.data_mut(|m| m.insert_temp(id.with("drag"), d - steps * 7.0));
                if steps != 0.0 {
                    let fast = if ui.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
                    new = Some(now + steps as f64 * self.step * fast);
                }
            } else {
                let w = wheel(ui, &resp);
                let id = id.with("wheel sum");
                if w != 0.0 {
                    let sum = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0) + w;
                    let steps = sum.trunc();
                    ui.data_mut(|d| d.insert_temp(id, sum - steps));
                    if steps != 0.0 {
                        new = Some(now + steps as f64 * self.step);
                    }
                }
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            let at = resp.interact_pointer_pos();
            if self.typing || resp.clicked() && at.is_none_or(|p| inner.contains(p)) || resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let s = if self.mixed { String::new() } else { write(now, self.step) };
                ui.data_mut(|d| {
                    d.insert_temp(id, s);
                    d.insert_temp(id.with("first"), true);
                });
                ui.ctx().request_repaint();
            }
            if ui.is_rect_visible(r) {
                let mut l = look(&t, "number", &resp, false);
                if !resp.hovered() && !resp.dragged() {
                    l.fill = t.said_color("number", "fill").unwrap_or(t.c.inset);
                }
                if !self.bare || resp.hovered() || resp.dragged() {
                    encase(ui.painter(), &t, r, t.round_of("number"), &l);
                }
                let s = if self.mixed {
                    "–".to_string()
                } else if self.endless && now < self.min {
                    "∞".to_string()
                } else {
                    let mut s = write(now, self.step);
                    if !self.unit.is_empty() {
                        s.push_str(if self.unit == "%" || self.unit == "°" { "" } else { " " });
                        s.push_str(self.unit);
                    }
                    s
                };
                let g = line(ui, &s, t.font(), l.text, inner.width() - 8.0);
                let x = if self.bare { inner.min.x + 4.0 } else { inner.center().x - g.size().x / 2.0 };
                put(ui.painter(), Rect::from_min_max(pos2(x, r.min.y), r.max), g, l.text);
            }
            if self.arrows {
                let half = r.height() / 2.0;
                for (i, (icon, d)) in [("chevron-up", 1.0), ("chevron-down", -1.0)].into_iter().enumerate() {
                    let b = Rect::from_min_size(pos2(r.max.x - arrows - 1.0, r.min.y + half * i as f32), vec2(arrows, half));
                    let e = ui.interact(b, id.with(icon), Sense::click());
                    if e.clicked() {
                        new = Some(if self.endless && now < self.min && d > 0.0 { self.min } else { now + d * self.step });
                    }
                    let c = if e.hovered() { t.c.accent_light } else { t.c.muted };
                    icons::paint(ui.painter(), b.center(), icon, 11.0 * t.size.zoom, c);
                }
            }
            if resp.has_focus() {
                let d = ui.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, Key::ArrowUp) as f64 - i.count_and_consume_key(egui::Modifiers::NONE, Key::ArrowDown) as f64);
                if d != 0.0 {
                    new = Some(now + d * self.step);
                }
            }
        }
        if let Some(v) = new {
            let v = self.fit(v);
            if v != now || self.mixed {
                (self.value)(Some(v));
                resp.mark_changed();
            }
        }
        let v = (self.value)(None);
        resp.widget_info(|| WidgetInfo::drag_value(ui.is_enabled(), v));
        if !self.name.is_empty() {
            resp = resp.accessible_name(self.name);
        }
        if self.tip.is_empty() { resp } else { resp.tip(self.tip) }
    }
}

/// Selects all of a field's text.
pub fn select_all(ui: &Ui, id: Id, chars: usize) {
    use egui::text::{CCursor, CCursorRange};
    if let Some(mut s) = egui::TextEdit::load_state(ui.ctx(), id) {
        s.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(chars))));
        egui::TextEdit::store_state(ui.ctx(), id, s);
    }
}

/// A slider, over a groove that fills up to its handle.
pub struct Slide<'a> {
    value: GetSet<'a>,
    high: Option<GetSet<'a>>,
    from: f64,
    to: f64,
    step: f64,
    log: bool,
    upright: bool,
    long: Option<f32>,
    colors: Option<Vec<Color32>>,
    marks: Vec<f64>,
    tip: &'a str,
    name: &'a str,
}

/// A slider over names, in `wide`. Its place says how much of something there is, and the name is at its right. Its length only
/// depends on the room, not on the name that is there.
pub fn steps(ui: &mut Ui, n: &mut usize, names: &[&str], wide: f32, tip: &str, title: &str) -> Response {
    let last = names.len().saturating_sub(1);
    let name = 58.0f32.min(wide * 0.45);
    let high = th(ui).row();
    let mut r = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let r = ui.add_sized(vec2(wide - name - 6.0, high), Slide::new(n, 0.0, last.max(1) as f64).marks((0..=last).map(|x| x as f64)).tip(tip).name(title));
        let t = th(ui);
        let at = ui.allocate_exact_size(vec2(name, high), Sense::hover()).0;
        put(ui.painter(), at, line(ui, names.get(*n).copied().unwrap_or(""), t.font(), t.c.text_strong, name), t.c.text_strong);
        r
    });
    *n = (*n).min(last);
    r.inner.rect = r.inner.rect.union(r.response.rect);
    r.inner
}

impl<'a> Slide<'a> {
    pub fn new<T: Numeric>(v: &'a mut T, from: f64, to: f64) -> Slide<'a> {
        Slide { value: get_set(v), high: None, from, to, step: if T::INTEGRAL { 1.0 } else { 0.0 }, log: false, upright: false, long: None, colors: None, marks: vec![], tip: "", name: "" }
    }
    /// Two handles, for a lowest and a highest value.
    pub fn range<T: Numeric>(low: &'a mut T, high: &'a mut T, from: f64, to: f64) -> Slide<'a> {
        Slide { high: Some(get_set(high)), ..Slide::new(low, from, to) }
    }
    /// From a function that sets the value if it is given one, and says it.
    pub fn with(f: impl FnMut(Option<f64>) -> f64 + 'a, from: f64, to: f64) -> Slide<'a> {
        Slide { value: Box::new(f), high: None, from, to, step: 0.0, log: false, upright: false, long: None, colors: None, marks: vec![], tip: "", name: "" }
    }
    pub fn step(mut self, s: f64) -> Self {
        self.step = s;
        self
    }
    /// Each part of the way multiplies the value.
    pub fn log(mut self) -> Self {
        self.log = true;
        self
    }
    pub fn upright(mut self) -> Self {
        self.upright = true;
        self
    }
    pub fn long(mut self, l: f32) -> Self {
        self.long = Some(l);
        self
    }
    /// The groove shows these colors, as for a hue.
    pub fn colors(mut self, c: Vec<Color32>) -> Self {
        self.colors = Some(c);
        self
    }
    /// Notches at these values.
    pub fn marks(mut self, m: impl IntoIterator<Item = f64>) -> Self {
        self.marks = m.into_iter().collect();
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }
    pub fn name(mut self, s: &'a str) -> Self {
        self.name = s;
        self
    }

    fn part(&self, v: f64) -> f32 {
        let f = if self.log { (v.max(1e-12) / self.from.max(1e-12)).ln() / (self.to / self.from.max(1e-12)).ln() } else { (v - self.from) / (self.to - self.from) };
        if f.is_finite() { f.clamp(0.0, 1.0) as f32 } else { 0.0 }
    }

    fn value_at(&self, p: f32) -> f64 {
        let p = p.clamp(0.0, 1.0) as f64;
        let v = if self.log { self.from.max(1e-12) * (self.to / self.from.max(1e-12)).powf(p) } else { self.from + (self.to - self.from) * p };
        self.snap(v)
    }

    fn snap(&self, v: f64) -> f64 {
        let v = if self.step > 0.0 { self.from + ((v - self.from) / self.step).round() * self.step } else { v };
        let k = if self.step > 0.0 { 10f64.powi(digits(self.step) as i32 + 2) } else { 1e9 };
        ((v * k).round() / k).clamp(self.from.min(self.to), self.to.max(self.from))
    }
}

impl Widget for Slide<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let t = th(ui);
        let long = self.long.unwrap_or(if self.upright { 110.0 } else { ui.available_width() }).max(30.0);
        let size = if self.upright { vec2(t.row(), long) } else { vec2(long, t.row()) };
        let (r, mut resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let k = t.size.zoom;
        let knob = 6.5 * k;
        let (a, b) = if self.upright { (r.max.y - knob, r.min.y + knob) } else { (r.min.x + knob, r.max.x - knob) };
        let along = |p: egui::Pos2| if self.upright { p.y } else { p.x };
        let to_part = |p: egui::Pos2| (along(p) - a) / (b - a);
        let low = (self.value)(None);
        let high = self.high.as_mut().map(|h| h(None));
        let (pl, ph) = (self.part(low), high.map(|h| self.part(h)));
        let id = resp.id.with("which");
        // 0: the low one, 1: the high one, 2: what is between them.
        if resp.drag_started() || resp.clicked() {
            // Where it was pressed: a drag only starts a little later, when the mouse isn't on the knob any more.
            let at = if resp.drag_started() { ui.input(|i| i.pointer.press_origin()) } else { None }.or(resp.interact_pointer_pos());
            let which = match (at, ph) {
                (Some(p), Some(ph)) => {
                    let p = to_part(p);
                    let near = knob / (b - a).abs();
                    if p > pl + near && p < ph - near && resp.drag_started() { 2 } else if (p - pl).abs() <= (p - ph).abs() && p <= ph { 0 } else { 1 }
                }
                _ => 0,
            };
            ui.data_mut(|d| d.insert_temp(id, which));
        }
        let which: i32 = ui.data(|d| d.get_temp(id)).unwrap_or(0);
        let (mut low_new, mut high_new) = (low, high);
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
            match which {
                0 => low_new = self.value_at(to_part(p)),
                1 => high_new = Some(self.value_at(to_part(p))),
                _ => {
                    let d = if self.upright { resp.drag_delta().y } else { resp.drag_delta().x } / (b - a);
                    let span = high.unwrap_or(low) - low;
                    let l = (low + d as f64 * (self.to - self.from)).clamp(self.from, self.to - span);
                    // Between steps it moves on without being shown.
                    let id = id.with("rest");
                    let rest: f64 = ui.data(|m| m.get_temp(id)).unwrap_or(0.0) + (l - low);
                    let s = self.snap(low + rest);
                    ui.data_mut(|m| m.insert_temp(id, rest - (s - low)));
                    low_new = s;
                    high_new = Some(s + span);
                }
            }
        }
        let step = if self.step > 0.0 { self.step } else { (self.to - self.from) / 100.0 };
        let w = wheel(ui, &resp) as f64;
        let keys = if resp.has_focus() {
            ui.input_mut(|i| {
                let mut n = |k| i.count_and_consume_key(egui::Modifiers::NONE, k) as f64;
                n(Key::ArrowRight) + n(Key::ArrowUp) - n(Key::ArrowLeft) - n(Key::ArrowDown)
            })
        } else {
            0.0
        };
        if w + keys != 0.0 {
            if self.log { low_new = self.snap(low * (self.to / self.from.max(1e-12)).powf((w + keys) / 50.0)) } else { low_new = self.snap(low + (w + keys) * step) }
        }
        if let Some(h) = &mut high_new {
            if low_new > *h {
                if which == 1 { *h = low_new } else { low_new = *h }
            }
        }
        if low_new != low {
            (self.value)(Some(low_new));
            resp.mark_changed();
        }
        if high_new != high {
            if let (Some(set), Some(h)) = (&mut self.high, high_new) {
                set(Some(h));
                resp.mark_changed();
            }
        }
        if ui.is_rect_visible(r) {
            let (pl, ph) = (self.part(low_new), high_new.map(|h| self.part(h)));
            let place = |p: f32| egui::lerp(a..=b, p);
            let mid = if self.upright { r.center().x } else { r.center().y };
            let bar = |from: f32, to: f32, thick: f32| {
                let (x, y) = (from.min(to), from.max(to));
                if self.upright { Rect::from_min_max(pos2(mid - thick / 2.0, x), pos2(mid + thick / 2.0, y)) } else { Rect::from_min_max(pos2(x, mid - thick / 2.0), pos2(y, mid + thick / 2.0)) }
            };
            let p = ui.painter();
            let l = look(&t, "slider", &resp, false);
            let ends = if self.upright { (r.max.y, r.min.y) } else { (r.min.x, r.max.x) };
            let on = if resp.enabled() { t.c.accent } else { t.c.faint };
            if let Some(c) = &self.colors {
                gradient(p, bar(ends.0, ends.1, 9.0), c, self.upright);
            } else {
                p.rect(bar(ends.0, ends.1, 6.0 * k), 3.0 * k, t.c.inset, Stroke::new(1.0, t.c.border), egui::StrokeKind::Inside);
                let from = if ph.is_some() { place(pl) } else { ends.0 };
                let fill = if resp.hovered() || resp.dragged() { on } else { mix(on, t.c.raised_2, 0.22) };
                p.rect_filled(bar(from, place(ph.unwrap_or(pl)), 6.0 * k), 3.0 * k, fill);
            }
            for m in &self.marks {
                let m = place(self.part(*m));
                let q = if self.upright { [pos2(mid - 6.0, m), pos2(mid + 6.0, m)] } else { [pos2(m, mid - 6.0), pos2(m, mid + 6.0)] };
                p.line_segment(q, Stroke::new(1.0, t.c.muted));
            }
            for v in [Some(pl), ph].into_iter().flatten() {
                let at = if self.upright { pos2(mid, place(v)) } else { pos2(place(v), mid) };
                p.circle(at, knob, if resp.hovered() || resp.dragged() { t.c.text_strong } else { t.c.switch_knob }, Stroke::new(1.5, if resp.dragged() || resp.has_focus() { t.c.accent } else { mix(l.line, t.c.bg, 0.4) }));
            }
        }
        resp.widget_info(|| WidgetInfo::slider(ui.is_enabled(), low_new, self.name));
        if self.tip.is_empty() { resp } else { resp.tip(self.tip) }
    }
}

/// A bar that goes through some colors.
pub fn gradient(p: &egui::Painter, r: Rect, c: &[Color32], upright: bool) {
    let mut m = egui::Mesh::default();
    let n = (c.len() - 1).max(1) as f32;
    for (i, c) in c.iter().enumerate() {
        let f = i as f32 / n;
        let q = if upright { [pos2(r.min.x, egui::lerp(r.max.y..=r.min.y, f)), pos2(r.max.x, egui::lerp(r.max.y..=r.min.y, f))] } else { [pos2(egui::lerp(r.x_range(), f), r.min.y), pos2(egui::lerp(r.x_range(), f), r.max.y)] };
        q.into_iter().for_each(|q| m.colored_vertex(q, *c));
        if i > 0 {
            let k = i as u32 * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// A knob that is turned by dragging up and down, or with the wheel.
pub fn dial<T: Numeric>(ui: &mut Ui, v: &mut T, from: f64, to: f64, step: f64, size: f32, tip: &str) -> Response {
    let t = th(ui);
    let (r, mut resp) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let now = v.to_f64();
    let rest = resp.id.with("rest");
    let mut d: f64 = ui.data(|d| d.get_temp(rest)).unwrap_or(0.0);
    if resp.dragged() {
        d += (resp.drag_delta().x - resp.drag_delta().y) as f64 / 150.0 * (to - from);
    }
    d += wheel(ui, &resp) as f64 * step;
    let new = (((now + d - from) / step).round() * step + from).clamp(from, to);
    if new != now {
        *v = T::from_f64(new);
        d -= new - now;
        resp.mark_changed();
    }
    ui.data_mut(|m| m.insert_temp(rest, if resp.dragged() || d.abs() < step { d } else { 0.0 }));
    let f = ((new - from) / (to - from)) as f32;
    let (a0, a1) = (std::f32::consts::PI * 0.75, std::f32::consts::PI * 2.25);
    let c = r.center();
    let arc = |from: f32, to: f32, rad: f32| (0..=32).map(|i| { let a = egui::lerp(from..=to, i as f32 / 32.0); c + vec2(a.cos(), a.sin()) * rad }).collect::<Vec<_>>();
    let l = look(&t, "slider", &resp, false);
    let rad = size / 2.0 - 2.0;
    let p = ui.painter();
    p.add(egui::Shape::line(arc(a0, a1, rad), Stroke::new(3.0, t.c.inset)));
    p.add(egui::Shape::line(arc(a0, egui::lerp(a0..=a1, f), rad), Stroke::new(3.0, t.c.accent)));
    p.circle(c, rad - 4.0, l.fill, Stroke::new(1.0, l.line));
    let a = egui::lerp(a0..=a1, f);
    p.line_segment([c + vec2(a.cos(), a.sin()) * (rad * 0.25), c + vec2(a.cos(), a.sin()) * (rad - 6.0)], Stroke::new(2.0, t.c.text_strong));
    let _ = CornerRadius::ZERO;
    let s = write(new, step);
    resp.widget_info(|| WidgetInfo::slider(ui.is_enabled(), new, ""));
    resp.tip(if tip.is_empty() { s } else { format!("{tip}: {s}") })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Stage;
    use egui::PointerButton;

    #[test]
    fn a_slider_over_names_stays_as_long_as_it_is() {
        let all = ["low", "medium", "high", "xhigh", "max"];
        for wide in [150.0, 200.0, 260.0, 340.0, 520.0] {
            let mut s = Stage::new(wide, 60.0);
            let (mut n, mut at) = (0, Rect::NOTHING);
            let mut frame = |s: &mut Stage, n: &mut usize| {
                s.run(0.02, |ui| {
                    let w = ui.available_width();
                    at = steps(ui, n, &all, w, "How long it thinks", "Effort").rect;
                });
                at
            };
            let first = frame(&mut s, &mut n);
            assert!(first.width() > 60.0 && first.max.x <= wide + 0.5, "{first:?} in {wide}");
            let track = first.with_max_x(first.max.x - 58.0f32.min(first.width() * 0.45) - 6.0);
            s.mouse(track.min.x + 8.0, track.center().y);
            frame(&mut s, &mut n);
            s.button(track.min.x + 8.0, track.center().y, PointerButton::Primary, true);
            let mut seen = vec![];
            for i in 0..=40 {
                s.mouse(track.min.x + track.width() * i as f32 / 40.0, track.center().y);
                assert_eq!(frame(&mut s, &mut n), first, "at {} in {wide}", all[n]);
                seen.push(n);
            }
            seen.dedup();
            assert_eq!(seen, [0, 1, 2, 3, 4]);
        }
    }

    #[test]
    fn numbers() {
        assert_eq!(write(0.30000000000000004, 0.1), "0.3");
        assert_eq!(write(2.0, 0.25), "2");
        assert_eq!(write(1500.0, 1.0), "1500");
        assert_eq!(read("1,5"), Some(1.5));
        assert_eq!(read("12 px"), Some(12.0));
        assert_eq!(read("2+3*4"), Some(14.0));
        assert_eq!(read("-3 - 2"), Some(-5.0));
        assert_eq!(read("10/4"), Some(2.5));
        assert_eq!(read("abc"), None);
        assert_eq!(read("1/0"), None);
    }
}
