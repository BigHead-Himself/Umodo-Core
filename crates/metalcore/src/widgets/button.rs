//! Buttons of all kinds.

use super::draw::{self, encase, flat, line, look, put};
use super::tip::{Tips, badge};
use crate::theme::mix;
use crate::{icons, th};
use egui::{Color32, CornerRadius, Rect, Response, Sense, Stroke, Ui, Vec2, Widget, WidgetInfo, Role, pos2, vec2};
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Usual,
    Flat,
    Main,
    Danger,
}

/// A button. What it says and does is put together from the parts it is given.
#[derive(Clone)]
pub struct Btn<'a> {
    text: Cow<'a, str>,
    icon: Cow<'a, str>,
    tip: Cow<'a, str>,
    hot: Cow<'a, str>,
    badge: Cow<'a, str>,
    letters: Cow<'a, str>,
    on: Option<bool>,
    kind: Kind,
    big: bool,
    small: bool,
    left: bool,
    arrow: bool,
    fill: bool,
    wide: f32,
    high: f32,
    most: f32,
    tint: Option<Color32>,
    ink: Option<Color32>,
    sense: Sense,
    corners: Option<CornerRadius>,
}

impl<'a> Btn<'a> {
    pub fn new(text: impl Into<Cow<'a, str>>) -> Btn<'a> {
        Btn {
            text: text.into(),
            icon: "".into(),
            tip: "".into(),
            hot: "".into(),
            badge: "".into(),
            letters: "".into(),
            on: None,
            kind: Kind::Usual,
            big: false,
            small: false,
            left: false,
            arrow: false,
            fill: false,
            wide: 0.0,
            high: 0.0,
            most: f32::INFINITY,
            tint: None,
            ink: None,
            sense: Sense::click(),
            corners: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<Cow<'a, str>>) -> Self {
        self.icon = icon.into();
        self
    }
    pub fn tip(mut self, tip: impl Into<Cow<'a, str>>) -> Self {
        self.tip = tip.into();
        self
    }
    /// The hotkey that does the same: in the tooltip, and faint at the right of the button in programs that are used with many
    /// hotkeys (see [`show_keys`]).
    pub fn hot(mut self, keys: impl Into<Cow<'a, str>>) -> Self {
        self.hot = keys.into();
        self
    }
    /// A number or a short word at its upper right corner, or at the right if it is a row.
    pub fn badge(mut self, text: impl Into<Cow<'a, str>>) -> Self {
        self.badge = text.into();
        self
    }
    /// A round one with letters instead of an icon. Several stand between two arcs.
    pub fn letters(mut self, s: impl Into<Cow<'a, str>>) -> Self {
        self.letters = s.into();
        self.big |= !self.letters.is_empty();
        self
    }
    /// Lit, or not.
    pub fn on(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }
    /// No encasing until the mouse is over it.
    pub fn flat(mut self) -> Self {
        self.kind = Kind::Flat;
        self
    }
    /// The one that most will want, of several.
    pub fn main(mut self) -> Self {
        self.kind = Kind::Main;
        self
    }
    /// It destroys something.
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }
    /// A circle, larger than the rest. Text goes outside of it.
    pub fn big(mut self) -> Self {
        self.big = true;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    pub fn small_if(mut self, small: bool) -> Self {
        self.small = small;
        self
    }
    /// Its content at the left instead of in the middle.
    pub fn left(mut self) -> Self {
        self.left = true;
        self
    }
    /// It opens something below it.
    pub fn arrow(mut self) -> Self {
        self.arrow = true;
        self
    }
    /// As wide as there is room.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.wide = w;
        self
    }
    pub fn high(mut self, h: f32) -> Self {
        self.high = h;
        self
    }
    /// Not wider than this; the text is cut then.
    pub fn most(mut self, w: f32) -> Self {
        self.most = w;
        self
    }
    pub fn tint(mut self, c: Color32) -> Self {
        self.tint = Some(c);
        self
    }
    /// The color of its icon.
    pub fn ink(mut self, c: Color32) -> Self {
        self.ink = Some(c);
        self
    }
    /// It can be dragged as well.
    pub fn drag(mut self) -> Self {
        self.sense = Sense::click_and_drag();
        self
    }
    pub fn corners(mut self, c: CornerRadius) -> Self {
        self.corners = Some(c);
        self
    }

    /// How wide it is if nothing of it is cut.
    pub fn needs(&self, ui: &Ui) -> f32 {
        let t = th(ui);
        let wide = |s: &str, f: egui::FontId| ui.painter().layout_no_wrap(s.to_string(), f, Color32::PLACEHOLDER).size().x;
        if self.big {
            return if self.high > 0.0 { self.high } else { Self::around(&t) } + if self.text.is_empty() { 0.0 } else { wide(&self.text, t.font()) + 10.0 };
        }
        let size = if self.small { t.size.small } else { t.size.text };
        let high = if self.high > 0.0 { self.high } else if self.small { (t.row() * 0.82).round() } else { t.row() };
        let icon = (size * 1.22).round();
        let mut w = if self.text.is_empty() { high - icon } else { 14.0 };
        if !self.icon.is_empty() {
            w += icon + if self.text.is_empty() { 0.0 } else { 5.0 };
        }
        if self.arrow {
            w += size + 2.0;
        }
        if !self.text.is_empty() {
            w += wide(&self.text, egui::FontId::new(size, if self.kind == Kind::Main { crate::fonts::strong() } else { egui::FontFamily::Proportional }));
            if !self.hot.is_empty() && shows_keys(ui.ctx()) {
                w += wide(&self.hot, t.small()) + 16.0;
            }
        }
        w.ceil().max(self.wide).max(high)
    }

    /// How large a round one is: a little larger than the others in its row.
    pub fn around(t: &crate::Theme) -> f32 {
        (t.row() * 1.2).round()
    }

    fn round_one(self, ui: &mut Ui) -> Response {
        let t = th(ui);
        let d = if self.high > 0.0 { self.high } else { Self::around(&t) };
        let text = (!self.text.is_empty()).then(|| line(ui, &self.text, t.font(), t.c.text, 300.0));
        let wide = d + text.as_ref().map_or(0.0, |g| g.size().x + 10.0);
        let (all, _) = ui.allocate_exact_size(vec2(wide, d), Sense::hover());
        let slot = Rect::from_center_size(all.center(), vec2(wide, t.row().min(d)));
        let circle = Rect::from_min_size(all.min, Vec2::splat(d));
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        let r = ui.interact(all, id, self.sense);
        if self.sense.senses_drag() {
            crate::fingers::held_first(&r);
        }
        let l = look(&t, "round-button", &r, self.on.unwrap_or(false));
        let p = ui.painter();
        if let Some(g) = text {
            let b = Rect::from_min_max(pos2(circle.center().x, slot.min.y), pos2(all.max.x, slot.max.y));
            encase(p, &t, b, t.round(), &l);
            put(p, Rect::from_min_max(pos2(circle.max.x + 3.0, b.min.y), b.max), g, l.text);
        }
        let ring = if self.on == Some(true) || r.hovered() { t.c.accent } else { mix(t.c.border_strong, t.c.accent, 0.35) };
        let fill = self.tint.unwrap_or(mix(t.c.raised_2, t.c.accent_2, 0.25));
        let fill = if r.hovered() { mix(fill, t.c.text, 0.12) } else { fill };
        if t.shape.glow > 0.0 && r.hovered() {
            draw::glow(p, circle, CornerRadius::same((d / 2.0) as u8), t.c.glow_color.gamma_multiply(t.shape.glow * 0.5), 8);
        }
        p.circle(circle.center(), d / 2.0 - 0.5, fill, Stroke::new(1.2, ring));
        let ink = if r.enabled() { self.ink.unwrap_or(t.c.text_strong) } else { t.c.faint };
        if self.letters.is_empty() {
            icons::paint(p, circle.center(), &self.icon, d * 0.56, ink);
        } else {
            let several = self.letters.chars().count() > 1;
            let font = |size: f32| egui::FontId::new(size, crate::fonts::strong());
            let all = |size: f32| p.layout_no_wrap(self.letters.to_string(), font(size), ink);
            let first = d * if several { 0.32 } else { 0.5 };
            let g = all(first);
            // They reach from one side of the circle to the other, and no further.
            let g = if g.size().x > d * 0.74 { all(first * d * 0.74 / g.size().x) } else { g };
            // By the letters themselves, not by the room that a line has for those that go below it.
            let middle = g.mesh_bounds.center();
            p.galley(circle.center() - middle.to_vec2(), g, ink);
            if several {
                for up in [-1.0, 1.0f32] {
                    let arc: Vec<egui::Pos2> = (0..=14).map(|i| (i as f32 / 14.0 - 0.5) * 1.9).map(|a| circle.center() + vec2(a.sin(), up * a.cos()) * d * 0.355).collect();
                    p.line(arc, Stroke::new(1.4, mix(ink, fill, 0.15)));
                }
            }
        }
        if !self.badge.is_empty() {
            badge(ui, circle.right_top() + vec2(-2.0, 4.0), &self.badge, t.c.accent, t.c.on_accent);
        }
        r
    }
}

impl Widget for Btn<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let name = if self.text.is_empty() { self.tip.lines().next().unwrap_or("").to_string() } else { self.text.to_string() };
        let mut tip = self.tip.to_string();
        let on = self.on;
        let hot = (!self.hot.is_empty()).then(|| format!("{}  `{}`", if tip.is_empty() { &self.text } else { &self.tip }, self.hot));
        let mut left_out = self.text.is_empty() || !shows_keys(ui.ctx());
        let r = if self.big { self.round_one(ui) } else { self.usual(ui, &mut left_out) };
        if let Some(h) = hot.filter(|_| left_out) {
            tip = h;
        }
        r.widget_info(|| match on {
            Some(on) => WidgetInfo::selected(Role::Button, r.enabled(), on, &name),
            None => WidgetInfo::labeled(Role::Button, r.enabled(), &name),
        });
        r.tip(tip)
    }
}

impl Btn<'_> {
    /// `left_out`: there is no room for the hotkey beside the name.
    fn usual(self, ui: &mut Ui, left_out: &mut bool) -> Response {
        let t = th(ui);
        let size = if self.small { t.size.small } else { t.size.text };
        let high = if self.high > 0.0 { self.high } else if self.small { (t.row() * 0.82).round() } else { t.row() };
        let icon = (size * 1.22).round();
        let pad = if self.text.is_empty() { (high - icon) / 2.0 } else { 7.0 * t.size.zoom };
        let room = if self.fill { ui.available_width() } else { self.most.min(ui.available_width().max(high)) };
        let mut hot = (!self.hot.is_empty() && !self.text.is_empty() && shows_keys(ui.ctx())).then(|| line(ui, &self.hot, t.small(), if self.kind == Kind::Main { mix(t.c.on_accent, t.c.accent, 0.25) } else { t.c.muted }, room * 0.5));
        let mut used = pad * 2.0;
        if !self.icon.is_empty() {
            used += icon + if self.text.is_empty() { 0.0 } else { 5.0 };
        }
        if self.arrow {
            used += size + 2.0;
        }
        let font = egui::FontId::new(size, if self.kind == Kind::Main { crate::fonts::strong() } else { egui::FontFamily::Proportional });
        if let Some(h) = &hot {
            let all = ui.painter().layout_no_wrap(self.text.to_string(), font.clone(), Color32::PLACEHOLDER).size().x;
            let more = h.size().x + 16.0;
            if used + all + more > room {
                (hot, *left_out) = (None, true);
            } else {
                used += more;
            }
        }
        // Its color is only known once it is known whether the mouse is over it.
        let text = (!self.text.is_empty()).then(|| line(ui, &self.text, font, Color32::PLACEHOLDER, room - used));
        let cut = text.as_ref().is_some_and(|g| g.elided);
        let content = used + text.as_ref().map_or(0.0, |g| g.size().x);
        let wide = if self.fill { room } else { content.ceil().max(self.wide).max(high) };
        let (rect, r) = ui.allocate_exact_size(vec2(wide, high), self.sense);
        if self.sense.senses_drag() {
            crate::fingers::held_first(&r);
        }
        if !ui.is_rect_visible(rect) {
            return r;
        }
        let on = self.on.unwrap_or(false);
        let part = match self.kind { Kind::Flat => "flat-button", Kind::Main => "main-button", Kind::Danger => "danger-button", _ if self.corners.is_some() => "segment", _ => "button" };
        let mut l = if self.kind == Kind::Flat { flat(&t, part, &r, on) } else { look(&t, part, &r, on) };
        if r.enabled() {
            match self.kind {
                Kind::Main => {
                    l.fill = if r.hovered() { mix(t.c.accent, t.c.text_strong, 0.2) } else { t.c.accent };
                    l.line = l.fill;
                    l.text = t.c.on_accent;
                    l.icon = t.c.on_accent;
                }
                Kind::Danger => {
                    l.text = if r.hovered() { t.c.text_strong } else { t.c.danger_text };
                    l.icon = l.text;
                    if r.hovered() {
                        l.fill = mix(t.c.raised_2, t.c.danger, 0.5);
                        l.line = t.c.danger;
                    }
                }
                _ => {}
            }
            if matches!(self.kind, Kind::Main | Kind::Danger) {
                super::draw::own(&t, part, super::draw::state(&r, on), &mut l);
            }
            if let Some(c) = self.tint {
                if l.fill != Color32::TRANSPARENT || self.kind != Kind::Flat {
                    l.fill = mix(l.fill, c, 0.5);
                }
            }
            if let Some(c) = self.ink {
                l.icon = c;
            }
        }
        let p = ui.painter();
        encase(p, &t, rect, self.corners.unwrap_or(t.round_of(part)), &l);
        let mut x = if self.left || self.fill && hot.is_some() { rect.min.x + pad } else { rect.min.x + pad + ((wide - content) / 2.0).max(0.0) };
        if !self.icon.is_empty() {
            icons::paint(p, pos2(x + icon / 2.0, rect.center().y), &self.icon, icon, l.icon);
            x += icon + 5.0;
        }
        if let Some(g) = text {
            let w = g.size().x;
            put(p, Rect::from_min_max(pos2(x, rect.min.y), rect.max), g, l.text);
            x += w;
        }
        if self.arrow {
            let at = if self.left || self.fill { rect.max.x - pad - size / 2.0 } else { x + 2.0 + size / 2.0 };
            icons::paint(p, pos2(at, rect.center().y), "chevron-down", size, l.icon);
        }
        if let Some(h) = hot {
            let w = h.size().x;
            put(p, Rect::from_min_max(pos2(rect.max.x - pad - w, rect.min.y), rect.max), h, if self.kind == Kind::Main { mix(l.text, l.fill, 0.3) } else { t.c.muted });
        }
        if !self.badge.is_empty() {
            let at = if self.fill { pos2(rect.max.x - 14.0, rect.center().y) } else { rect.right_top() + vec2(-3.0, 3.0) };
            badge(ui, at, &self.badge, if self.fill { t.c.hover } else { t.c.accent }, if self.fill { t.c.text_2 } else { t.c.on_accent });
        }
        if cut && self.tip.is_empty() {
            return r.tip(&self.text);
        }
        r
    }
}

/// Whether buttons show the hotkeys that do the same. It helps where nearly everything is done with keys; elsewhere it is in the
/// way.
pub fn show_keys(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("umodo keys in buttons"), on));
}

pub fn shows_keys(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::unique("umodo keys in buttons"))).unwrap_or(false)
}

/// An arrow that points down while something is open, and to the right while it is closed.
pub fn arrow(ui: &mut Ui, open: &mut bool) -> Response {
    let mut r = ui.add(Btn::new("").icon(if *open { "chevron-down" } else { "chevron-right" }).flat().small());
    if r.clicked() {
        *open = !*open;
        r.mark_changed();
    }
    r
}

/// A padlock: closed and gray, or open and bright.
pub fn padlock(ui: &mut Ui, locked: &mut bool, tip: &str) -> Response {
    two(ui, locked, ("lock", "lock-open"), tip)
}

/// An eye: open and bright, or closed and gray.
pub fn eye(ui: &mut Ui, seen: &mut bool, tip: &str) -> Response {
    let mut closed = !*seen;
    let r = two(ui, &mut closed, ("eye-off", "eye"), tip);
    *seen = !closed;
    r
}

fn two(ui: &mut Ui, gray: &mut bool, icon: (&str, &str), tip: &str) -> Response {
    let t = th(ui);
    let (icon, c) = if *gray { (icon.0, t.c.muted) } else { (icon.1, t.c.accent_light) };
    let mut r = ui.add(Btn::new("").icon(icon).ink(c).flat().tip(tip));
    if r.clicked() {
        *gray = !*gray;
        r.mark_changed();
    }
    r
}

/// The button that asks AI. What it is asked is up to the caller.
pub fn ask_ai(ui: &mut Ui) -> Response {
    let c = th(ui).c.accent_2_light;
    ui.add(Btn::new("").icon("bot").ink(c).tip("Ask AI"))
}

/// A large button: an icon in its color, and its name below. `pic` paints the icon. `dot`: a mark between the two, for what is
/// running.
pub fn tile(ui: &mut Ui, text: &str, color: Color32, dot: bool, size: Vec2, pic: impl FnOnce(&mut Ui, Rect, Color32)) -> Response {
    let t = th(ui);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    crate::fingers::held_first(&resp);
    let (over, down) = (resp.hovered(), resp.is_pointer_button_down_on());
    if over || down {
        ui.painter().rect_filled(r, t.round(), if down { t.c.inset } else { t.c.hover });
    }
    let large = size.y > 100.0;
    let s = if large { size.y * 0.5 } else { (size.y * 0.5).min(44.0) };
    let at = Rect::from_center_size(pos2(r.center().x, r.min.y + size.y * 0.1 + s / 2.0), Vec2::splat(s));
    ui.painter().rect_filled(at, s * 0.26, crate::theme::mix(t.c.raised_2, color, if over { 0.34 } else { 0.24 }));
    pic(ui, Rect::from_center_size(at.center(), Vec2::splat(s * 0.56)), crate::theme::mix(color, t.c.text_strong, 0.35));
    if dot {
        ui.painter().circle_filled(pos2(r.center().x, at.max.y + 4.0), 1.8, t.c.accent);
    }
    let font = egui::FontId::proportional(t.size.text * (size.y / 95.0).clamp(1.0, 1.2));
    let mut j = egui::text::LayoutJob::simple(text.into(), font, t.c.text, r.width() - 4.0);
    j.halign = egui::Align::Center;
    j.wrap.max_rows = 2;
    let g = ui.ctx().fonts_mut(|f| f.layout_job(j));
    ui.painter().galley(pos2(r.center().x, at.max.y + 7.0), g, t.c.text);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    resp
}
