//! What holds controls together: nesters with a header, segregators, tabs and dividers.

use super::draw::{flat, hole, line, look, put};
use super::tip::Tips;
use crate::theme::{Theme, mix};
use crate::{icons, th};
use egui::{Color32, CornerRadius, Frame, Id, Layout, Margin, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, UiKind, UiStackInfo, epaint::TextShape, pos2, vec2};

const TAG: &str = "nester";

/// How many nesters this is in.
pub fn depth(ui: &Ui) -> usize {
    ui.stack().iter().filter(|s| s.tags().contains(TAG)).count()
}

/// A block with a header, that can be folded away. Those inside of others look different, down to the third level.
pub struct Nest<'a> {
    icon: &'a str,
    title: &'a str,
    info: &'a str,
    says: &'a str,
    tip: &'a str,
    id: Option<Id>,
    open: bool,
    fixed: bool,
    mini: bool,
    drag: bool,
    dim: bool,
    tint: Option<f32>,
}

pub struct Nested<R> {
    pub open: bool,
    pub head: Response,
    /// Nothing while it is folded away.
    pub body: Option<R>,
    pub rect: Rect,
}

pub fn nest<'a>(icon: &'a str, title: &'a str) -> Nest<'a> {
    Nest { icon, title, info: "", says: "", tip: "", id: None, open: true, fixed: false, mini: false, drag: false, dim: false, tint: None }
}

impl<'a> Nest<'a> {
    /// Faint text at the right end of its header, as how many things are in it.
    pub fn info(mut self, s: &'a str) -> Self {
        self.info = s;
        self
    }
    /// The same, but only while it is folded away: what its controls are set to.
    pub fn says(mut self, s: &'a str) -> Self {
        self.says = s;
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }
    /// What its state is remembered by; without it, its title.
    pub fn id(mut self, id: impl egui::AsIdSalt) -> Self {
        self.id = Some(Id::unique(id));
        self
    }
    /// Folded away at first.
    pub fn closed(mut self) -> Self {
        self.open = false;
        self
    }
    /// It can't be folded away.
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }
    /// Its header is only a line with the arrow and the title on it.
    pub fn mini(mut self) -> Self {
        self.mini = true;
        self
    }
    /// It can be dragged by its header; the response of the header says how.
    pub fn drag(mut self) -> Self {
        self.drag = true;
        self
    }
    /// It is off, and dimmer.
    pub fn dim(mut self, d: bool) -> Self {
        self.dim = d;
        self
    }
    pub fn tint(mut self, hue: f32) -> Self {
        self.tint = Some(hue);
        self
    }

    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> Nested<R> {
        self.show_with(ui, |_| (), body)
    }

    /// `right`: what is at the right end of the header.
    pub fn show_with<R>(self, ui: &mut Ui, right: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui) -> R) -> Nested<R> {
        let t = th(ui);
        let id = ui.make_persistent_id(self.id.unwrap_or_else(|| Id::unique(("nester", self.title))));
        let mut open = self.fixed || ui.data_mut(|d| *d.get_persisted_mut_or(id, self.open));
        let level = depth(ui).min(2);
        let k = t.round_of("nest").nw;
        let said = |k: &str, c: Color32| t.said_color("nest", k).unwrap_or(c);
        let (fill, head, border) = match level {
            0 => (said("fill", t.c.raised), said("header", mix(said("fill", t.c.raised), t.c.text, 0.05)), said("border", t.c.border)),
            1 => (mix(t.c.raised, t.c.panel, 0.55), mix(t.c.raised, t.c.text, 0.025), mix(t.c.border, t.c.panel, 0.25)),
            _ => (Color32::TRANSPARENT, Color32::TRANSPARENT, mix(t.c.border, t.c.panel, 0.45)),
        };
        let (fill, head) = match self.tint {
            Some(h) if fill.a() > 0 => (mix(fill, t.tinted(fill, h), 0.5), t.tinted(head, h)),
            Some(h) => (fill, mix(fill, t.tinted(t.c.raised, h), 0.8)),
            None => (fill, head),
        };
        let wide = ui.available_width();
        let start = ui.available_rect_before_wrap().min;
        let back = ui.painter().add(egui::Shape::Noop);
        let bar = ui.painter().add(egui::Shape::Noop);
        let high = if self.mini { t.row() - 4.0 } else { t.row() + 2.0 };
        let hr = Rect::from_min_size(start, vec2(wide, high));
        let mut whole = ui.new_child(UiBuilder::new().id_salt(id).max_rect(Rect::from_min_size(start, vec2(wide, f32::INFINITY))).ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag(TAG)));
        if self.dim {
            whole.multiply_opacity(0.55);
        }
        // The header itself is under the controls at its right end.
        let sense = if self.drag { Sense::click_and_drag() } else { Sense::click() };
        let r = whole.interact(hr, id.with("head"), if self.fixed && !self.drag { Sense::hover() } else { sense });
        crate::fingers::held_first(&r);
        if r.clicked() && !self.fixed {
            open = !open;
            ui.data_mut(|d| d.insert_persisted(id, open));
        }
        let hot = r.hovered() && !self.fixed;
        let ink = if hot { t.c.text_strong } else { t.c.text };
        let mut x = hr.min.x + if self.fixed { 9.0 } else { 6.0 };
        let mid = hr.center().y;
        let mut row = whole.new_child(UiBuilder::new().id_salt("header").max_rect(hr.shrink2(vec2(5.0, 1.0))).layout(Layout::right_to_left(egui::Align::Center)));
        row.spacing_mut().item_spacing.x = 3.0;
        right(&mut row);
        let info = if open || self.says.is_empty() { self.info.to_string() } else {
            // The title keeps at least half of the header.
            let g = line(&row, self.says, t.small(), t.c.muted, (wide * 0.5).max(40.0));
            if g.elided { self.says.chars().take(g.text().chars().count().min((wide * 0.5 / (t.size.small * 0.55)) as usize)).chain(['…']).collect() } else { self.says.to_string() }
        };
        if !info.is_empty() {
            row.add_space(3.0);
            super::Metal::faint(&mut row, &info);
        }
        let end = row.min_rect().min.x.min(hr.max.x - 4.0);
        let p = whole.painter().clone();
        if self.mini {
            p.hline(hr.x_range(), mid.round() + 0.5, Stroke::new(1.0, t.c.border));
        }
        if !self.fixed {
            if self.mini {
                p.rect_filled(Rect::from_center_size(pos2(x + 7.0, mid), vec2(16.0, 14.0)), 0.0, if level == 0 { t.c.panel } else { t.c.raised });
            }
            icons::paint(&p, pos2(x + 7.0, mid), if open { "chevron-down" } else { "chevron-right" }, 14.0, if hot { t.c.accent_light } else { t.c.muted });
            x += 18.0;
        }
        if self.drag {
            icons::paint(&p, pos2(x + 5.0, mid), "grip-vertical", 13.0, t.c.faint);
            x += 14.0;
        }
        if !self.icon.is_empty() {
            icons::paint(&p, pos2(x + 8.0, mid), self.icon, 15.0, if self.mini { t.c.muted } else { t.c.accent_2_light });
            x += 21.0;
        }
        if !self.title.is_empty() {
            let font = if self.mini { t.small() } else { t.strong() };
            let g = line(&whole, self.title, font, if self.mini { t.c.muted } else { ink }, end - x - 4.0);
            let at = Rect::from_min_max(pos2(x, hr.min.y), pos2(end, hr.max.y));
            if self.mini {
                p.rect_filled(Rect::from_center_size(pos2(x + g.size().x / 2.0, mid), g.size() + vec2(6.0, 0.0)), 0.0, if level == 0 { t.c.panel } else { t.c.raised });
            }
            put(&p, at, g, ink);
        }
        whole.allocate_rect(hr, Sense::hover());
        super::draw::note(whole.ctx(), "nest", hr);
        let mut out = None;
        if open {
            let margin = if self.mini { Margin { left: 2, right: 2, top: 2, bottom: 2 } } else if level == 2 { Margin { left: 12, right: 2, top: 3, bottom: 3 } } else { Margin { left: 7, right: 7, top: 6, bottom: 7 } };
            out = Some(Frame::new().inner_margin(margin).show(&mut whole, |ui| {
                ui.set_width(ui.available_width());
                body(ui)
            }).inner);
        }
        let all = Rect::from_min_max(start, pos2(start.x + wide, whole.min_rect().max.y.max(hr.max.y)));
        ui.allocate_rect(all, Sense::hover());
        if !self.mini {
            let round = CornerRadius::same(k);
            if fill.a() > 0 || border.a() > 0 {
                ui.painter().set(back, egui::epaint::RectShape::new(all, round, fill, Stroke::new(t.shape.border, border), StrokeKind::Inside));
            }
            let low = if open { 0 } else { k };
            let hc = if hot { mix(head, t.c.text, 0.06) } else { head };
            if hc.a() > 0 {
                ui.painter().set(bar, egui::epaint::RectShape::filled(hr.shrink(t.shape.border), CornerRadius { nw: k, ne: k, sw: low, se: low }, hc));
            }
            if open && level < 2 {
                ui.painter().hline(all.min.x + 1.0..=all.max.x - 1.0, hr.max.y - 0.5, Stroke::new(1.0, mix(border, fill, 0.35)));
            }
        }
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, self.title));
        let r = if self.tip.is_empty() { r } else { r.tip(self.tip) };
        Nested { open, head: r, body: out, rect: all }
    }
}

/// Opens or folds away a nester from outside, by what [`Nest::id`] was given, in the `Ui` that it is in.
pub fn set_open(ui: &Ui, id: impl egui::AsIdSalt, open: bool) {
    let id = ui.make_persistent_id(Id::unique(id));
    ui.data_mut(|d| d.insert_persisted(id, open));
}

/// What is drawn below or around some slots. Each layer lies inside the one before it.
#[derive(Clone, Default)]
pub struct Seg<'a> {
    layers: Vec<Layer>,
    tint: Option<f32>,
    badge: Option<(&'a str, &'a str)>,
    beside: bool,
    lit: bool,
    pad: Option<f32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Raised,
    Sunken,
    Hole,
    Moat,
}

/// A segregator across the slots inside: raised, unless something else is said.
pub fn seg<'a>() -> Seg<'a> {
    Seg::default()
}

impl<'a> Seg<'a> {
    pub fn raised(mut self) -> Self {
        self.layers.push(Layer::Raised);
        self
    }
    /// Darker than what it lies on.
    pub fn sunken(mut self) -> Self {
        self.layers.push(Layer::Sunken);
        self
    }
    /// An edge with a shadow inwards.
    pub fn hole(mut self) -> Self {
        self.layers.push(Layer::Hole);
        self
    }
    /// A thicker border.
    pub fn moat(mut self) -> Self {
        self.layers.push(Layer::Moat);
        self
    }
    pub fn tint(mut self, hue: f32) -> Self {
        self.tint = Some(hue);
        self
    }
    /// A title at its top.
    pub fn badge(mut self, icon: &'a str, title: &'a str) -> Self {
        self.badge = Some((icon, title));
        self
    }
    /// The title is at its left instead, along all of its rows, and goes upwards.
    pub fn beside(mut self) -> Self {
        self.beside = true;
        self
    }
    pub fn pad(mut self, p: f32) -> Self {
        self.pad = Some(p);
        self
    }
    /// The one of several that the rest of the view is about.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    pub fn show<R>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        let t = th(ui);
        let layers = if self.layers.is_empty() { vec![Layer::Raised] } else { self.layers };
        let shapes: Vec<_> = (0..layers.len() + 1).map(|_| ui.painter().add(egui::Shape::Noop)).collect();
        let step = 3.0;
        let pad = self.pad.unwrap_or(6.0) + step * (layers.len() - 1) as f32;
        const BESIDE: f32 = 21.0;
        let side = self.badge.filter(|_| self.beside);
        let margin = Margin { left: (pad + if side.is_some() { BESIDE } else { 0.0 }) as i8, ..Margin::same(pad as i8) };
        let r = Frame::new().inner_margin(margin).show(ui, |ui| {
            if let Some((icon, title)) = self.badge.filter(|_| side.is_none()) {
                badge(ui, &t, icon, title);
            }
            f(ui)
        });
        let all = r.response.rect;
        for (i, l) in layers.iter().enumerate() {
            let r = all.shrink(step * i as f32);
            let last = i + 1 == layers.len();
            let hue = |c: Color32| self.tint.filter(|_| last).map_or(c, |h| t.tinted(c, h));
            let edge = |c: Color32| if self.lit && last { t.c.accent } else { c };
            match l {
                Layer::Raised => ui.painter().set(shapes[i], egui::epaint::RectShape::new(r, t.round(), hue(mix(t.c.raised, t.c.text, 0.035)), Stroke::new(t.shape.border, edge(t.c.border)), StrokeKind::Inside)),
                Layer::Sunken => ui.painter().set(shapes[i], egui::epaint::RectShape::new(r, t.round(), hue(t.c.inset), Stroke::new(t.shape.border, edge(mix(t.c.border, t.c.inset, 0.4))), StrokeKind::Inside)),
                Layer::Moat => ui.painter().set(shapes[i], egui::epaint::RectShape::stroke(r, t.round(), Stroke::new(2.5, edge(hue(t.c.border_strong))), StrokeKind::Inside)),
                Layer::Hole => hole(ui.painter(), &t, r, t.round()),
            }
        }
        if let Some((icon, title)) = side {
            // The icon is below the text, where reading begins.
            let x = all.min.x + pad / 2.0 + BESIDE / 2.0;
            let ic = if icon.is_empty() { 0.0 } else { 18.0 };
            let room = all.height() - pad - ic;
            let long = line(ui, title, t.small(), t.c.text_2, room).size().x;
            let low = all.center().y + (long + ic) / 2.0;
            icons::paint(ui.painter(), pos2(x, low - 7.0), icon, 13.0, t.c.accent_2_light);
            upwards(ui, pos2(x, low - ic - long / 2.0), title, t.small(), t.c.text_2, room);
            ui.painter().vline((all.min.x + pad / 2.0 + BESIDE).round() + 0.5, all.y_range().shrink(pad / 2.0 + 1.0), Stroke::new(1.0, t.c.border));
        }
        r.inner
    }
}

/// Three boxes, one inside the other, over the whole width: a border, a box that is darker than what it lies on, and in it a
/// lighter one with a color, which `part` of a theme can change. Gives the place in the innermost one.
pub fn moat(ui: &mut Ui, part: &str, high: f32) -> Rect {
    let t = th(ui);
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), high + 10.0), Sense::hover());
    let said = |k: &str, c: Color32| t.said_color(part, k).unwrap_or(c);
    super::draw::note(ui.ctx(), part, all);
    let k = t.shape.round;
    let round = |less: f32| CornerRadius::same((k + 2.0 - less).clamp(0.0, 40.0) as u8);
    let p = ui.painter();
    // In a light theme, what is sunken is no darker than the rest.
    let low = if t.dark { t.c.inset } else { mix(t.c.inset, t.c.text, 0.16) };
    p.rect(all, round(0.0), said("ground", low), Stroke::new(1.5, said("border", mix(t.c.border_strong, t.c.text, 0.12))), StrokeKind::Inside);
    let inner = all.shrink(4.5);
    p.rect_filled(inner, round(3.5), said("fill", blue(&t)));
    inner
}

/// What an address lies on.
fn blue(t: &Theme) -> Color32 {
    let c = crate::theme::hsv(214.0, if t.dark { 62.0 } else { 40.0 }, if t.dark { 46.0 } else { 96.0 });
    mix(t.c.raised_2, c, if t.dark { 0.62 } else { 0.75 })
}

/// A title above a group of slots. It isn't a header: nothing folds.
pub fn badge(ui: &mut Ui, t: &Theme, icon: &str, title: &str) {
    let g = line(ui, title, t.small(), t.c.text_2, ui.available_width());
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + if icon.is_empty() { 0.0 } else { 18.0 }, t.size.small * 1.5), Sense::hover());
    icons::paint(ui.painter(), pos2(r.min.x + 7.0, r.center().y), icon, 13.0, t.c.accent_2_light);
    put(ui.painter(), r.translate(vec2(if icon.is_empty() { 0.0 } else { 18.0 }, 0.0)), g, t.c.text_2);
}

/// Tabs inside of an area: they change what is shown below them.
pub struct Tabs<'a> {
    all: &'a [(&'a str, &'a str)],
    fill: bool,
    counts: &'a [usize],
}

impl<'a> Tabs<'a> {
    pub fn new(all: &'a [(&'a str, &'a str)]) -> Tabs<'a> {
        Tabs { all, fill: false, counts: &[] }
    }
    /// Together as wide as there is room.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
    /// How many things are behind each.
    pub fn counts(mut self, c: &'a [usize]) -> Self {
        self.counts = c;
        self
    }

    /// True if another one was chosen.
    pub fn show(self, ui: &mut Ui, n: &mut usize) -> bool {
        let t = th(ui);
        let mut changed = false;
        let h = t.row() + 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let room = ui.available_width();
            let start = ui.cursor().min;
            let each = (room - 2.0 * (self.all.len() as f32 - 1.0)) / self.all.len().max(1) as f32;
            for (i, (icon, title)) in self.all.iter().enumerate() {
                let on = *n == i;
                let count = self.counts.get(i).map(|c| c.to_string()).unwrap_or_default();
                let g = line(ui, title, if on { t.strong() } else { t.font() }, Color32::PLACEHOLDER, 220.0);
                let c = (!count.is_empty()).then(|| line(ui, &count, t.small(), t.c.muted, 60.0));
                let content = g.size().x + if icon.is_empty() { 0.0 } else if title.is_empty() { 16.0 } else { 21.0 } + c.as_ref().map_or(0.0, |c| c.size().x + 6.0);
                let w = if self.fill { each } else { content + 20.0 };
                let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
                let l = flat(&t, "tab", &resp, false);
                let k = t.round_of("tab").nw;
                let round = CornerRadius { nw: k, ne: k, sw: 0, se: 0 };
                let ink = if on { t.c.text_strong } else if resp.hovered() { t.c.text } else { t.c.text_2 };
                if on {
                    ui.painter().rect_filled(r, round, t.said_color("tab", "fill-on").unwrap_or(t.c.raised_2));
                    ui.painter().rect_filled(Rect::from_min_max(pos2(r.min.x, r.max.y - 2.0), r.max), 0.0, t.c.accent);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, round, l.fill);
                }
                let mut x = r.min.x + ((w - content) / 2.0).max(4.0);
                if !icon.is_empty() {
                    icons::paint(ui.painter(), pos2(x + 8.0, r.center().y), icon, 15.0, if on { t.c.accent_light } else { ink });
                    x += 21.0;
                }
                let gw = g.size().x;
                put(ui.painter(), Rect::from_min_max(pos2(x, r.min.y), r.max), g, ink);
                if let Some(c) = c {
                    put(ui.painter(), Rect::from_min_max(pos2(x + gw + 6.0, r.min.y), r.max), c, t.c.muted);
                }
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, *title));
                if resp.clicked() && !on {
                    *n = i;
                    changed = true;
                }
            }
            let line = Rect::from_min_max(pos2(start.x, start.y + h - 1.0), pos2(start.x + room, start.y + h));
            ui.painter().rect_filled(line, 0.0, t.c.border);
        });
        changed
    }
}

/// A thin line between slots: upright in a row, level in a column.
pub fn divider(ui: &mut Ui) -> Response {
    let t = th(ui);
    let c = Stroke::new(1.0, t.c.border_strong.gamma_multiply(0.7));
    if ui.layout().is_horizontal() {
        let (r, resp) = ui.allocate_exact_size(vec2(5.0, t.row()), Sense::hover());
        ui.painter().vline(r.center().x.floor() + 0.5, r.shrink2(vec2(0.0, 4.0)).y_range(), c);
        resp
    } else {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
        ui.painter().hline(r.x_range(), r.center().y.floor() + 0.5, c);
        resp
    }
}

/// Text that goes upwards, with its middle at `at`. Returns how long and high it is.
pub fn upwards(ui: &Ui, at: egui::Pos2, text: &str, font: egui::FontId, c: Color32, room: f32) -> egui::Vec2 {
    let g = line(ui, text, font, c, room);
    let s = g.size();
    let from = pos2((at.x - s.y / 2.0).round(), (at.y + s.x / 2.0).round());
    ui.painter().add(TextShape::new(from, g, c).with_angle(-std::f32::consts::FRAC_PI_2));
    s
}

/// The encasing of a control around something that has none.
pub fn region<R>(ui: &mut Ui, id: impl egui::AsIdSalt, on: bool, f: impl FnOnce(&mut Ui) -> R) -> (R, Response) {
    let t = th(ui);
    let shape = ui.painter().add(egui::Shape::Noop);
    let id = ui.scope_id().with(id);
    let r = Frame::new().inner_margin(Margin::same(6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui)
    });
    let resp = ui.interact(r.response.rect, id, Sense::click());
    let l = look(&t, "card", &resp, on);
    ui.painter().set(shape, egui::epaint::RectShape::new(r.response.rect, t.round(), l.fill, Stroke::new(t.shape.border, l.line), StrokeKind::Inside));
    (r.inner, resp)
}
