//! What is on or off, and what is one of a few.

use super::Btn;
use super::draw::{glow, line, look, put};
use crate::theme::mix;
use crate::{icons, th};
use egui::{CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, Role, pos2, vec2};

/// A small graphic with a text at its right. `draw` gets the place of the graphic.
fn labeled(ui: &mut Ui, wide: f32, text: &str, on: bool, kind: Role, draw: impl FnOnce(&Ui, Rect, &Response)) -> Response {
    let t = th(ui);
    let gap = 7.0 * t.size.zoom;
    let wide = wide * t.size.zoom;
    let g = (!text.is_empty()).then(|| line(ui, text, t.font(), t.c.text, ui.available_width() - wide - gap));
    // What comes next is not to be taken for its box.
    let w = wide + g.as_ref().map_or(0.0, |g| g.size().x + gap + if ui.layout().is_horizontal() { 9.0 } else { 0.0 });
    let (r, resp) = ui.allocate_exact_size(vec2(w, t.row()), Sense::click());
    if ui.is_rect_visible(r) {
        draw(ui, Rect::from_min_size(r.min, vec2(wide, r.height())), &resp);
        if let Some(g) = g {
            let c = look(&t, "check", &resp, false).text;
            put(ui.painter(), Rect::from_min_max(pos2(r.min.x + wide + gap, r.min.y), r.max), super::draw::line(ui, text, t.font(), c, g.size().x + 1.0), c);
        }
    }
    resp.widget_info(|| WidgetInfo::selected(kind, resp.enabled(), on, text));
    resp
}

/// A box with a checkmark in it while it is on.
pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let mut of = Some(*on);
    let r = check_all(ui, &mut of, text);
    *on = of.unwrap_or(*on);
    r
}

/// The same for several things at once. None: it is on for some of them.
pub fn check_all(ui: &mut Ui, on: &mut Option<bool>, text: &str) -> Response {
    let is = *on != Some(false);
    let mark = if on.is_none() { "minus" } else { "check" };
    let mut r = labeled(ui, 16.0, text, is, Role::CheckBox, |ui, r, resp| {
        let t = th(ui);
        let k = t.size.zoom;
        let b = Rect::from_center_size(r.center(), vec2(16.0, 16.0) * k);
        let mut l = look(&t, "check", resp, is);
        if is && resp.enabled() {
            l.fill = t.said_color("check", "fill-on").unwrap_or(t.c.accent);
        } else if !resp.hovered() {
            l.fill = t.said_color("check", "fill").unwrap_or(t.c.inset);
            l.line = t.said_color("check", "border").unwrap_or(t.c.border_strong);
        }
        ui.painter().rect(b, t.round_small(), l.fill, Stroke::new(1.0, l.line), StrokeKind::Inside);
        if is {
            icons::paint(ui.painter(), b.center(), mark, 13.0 * k, if resp.enabled() { t.c.on_accent } else { t.c.muted });
        }
    });
    if r.clicked() {
        *on = Some(*on != Some(true));
        r.mark_changed();
    }
    r
}

/// A knob in a pill, that goes to the right and gets bright while it is on.
pub fn switch(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let is = *on;
    let mut r = labeled(ui, 30.0, text, is, Role::CheckBox, |ui, r, resp| {
        let t = th(ui);
        let at = ui.ctx().animate_bool(resp.id, is);
        let k = t.size.zoom;
        let b = Rect::from_center_size(r.center(), vec2(30.0, 16.0) * k);
        let off = if resp.hovered() { mix(t.c.switch_track, t.c.text, 0.15) } else { t.c.switch_track };
        let fill = mix(off, t.c.accent, at);
        let fill = if resp.enabled() { fill } else { mix(fill, t.c.panel, 0.6) };
        if is && t.shape.glow > 0.0 && resp.enabled() {
            glow(ui.painter(), b, CornerRadius::same(8), t.c.glow_color.gamma_multiply(t.shape.glow * 0.45), 7);
        }
        ui.painter().rect_filled(b, 8.0 * k, fill);
        let knob = mix(t.c.switch_knob, if t.dark { t.c.bg } else { egui::Color32::WHITE }, at);
        ui.painter().circle_filled(pos2(egui::lerp(b.min.x + 8.0 * k..=b.max.x - 8.0 * k, at), b.center().y), 5.8 * k, knob);
    });
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r
}

/// One of a few, each with a circle that is filled while it is the chosen one.
pub fn radio(ui: &mut Ui, on: bool, text: &str) -> Response {
    labeled(ui, 16.0, text, on, Role::RadioButton, |ui, r, resp| {
        let t = th(ui);
        let k = t.size.zoom;
        let l = look(&t, "check", resp, on);
        ui.painter().circle(r.center(), 7.5 * k, if on || resp.hovered() { l.fill } else { t.c.inset }, Stroke::new(1.0, if on { t.c.accent } else { t.c.border_strong }));
        if on {
            ui.painter().circle_filled(r.center(), 4.0 * k, t.c.accent);
        }
    })
}

/// One of a few, as radio buttons below or beside each other. True if it changed.
pub fn radios<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, all: &[(T, &str)]) -> bool {
    let mut changed = false;
    for (v, text) in all {
        if radio(ui, value == v, text).clicked() && value != v {
            *value = v.clone();
            changed = true;
        }
    }
    changed
}

/// Stars, lit up to the one that was clicked. Clicking the last lit one puts them all out.
pub fn rate(ui: &mut Ui, stars: &mut u32, of: u32) -> Response {
    let t = th(ui);
    let size = 16.0;
    let (r, mut resp) = ui.allocate_exact_size(vec2(size * of as f32 + 2.0, t.row()), Sense::click());
    let at = |p: egui::Pos2| (((p.x - r.min.x) / size).floor().max(0.0) as u32 + 1).min(of);
    let over = resp.hover_pos().filter(|_| resp.enabled()).map(at);
    if let Some(n) = resp.interact_pointer_pos().filter(|_| resp.clicked()).map(at) {
        *stars = if *stars == n { 0 } else { n };
        resp.mark_changed();
    }
    for i in 0..of {
        let lit = i < *stars;
        let c = if lit { t.c.star } else { t.c.star_off };
        let c = if over.is_some_and(|n| i < n) { mix(c, t.c.star, 0.45) } else { c };
        star(ui, pos2(r.min.x + size * (i as f32 + 0.5) + 1.0, r.center().y), 7.0, c);
    }
    let n = *stars;
    resp.widget_info(|| WidgetInfo::slider(resp.enabled(), n as f64, format!("Rating, {n} of {of}")));
    resp
}

/// A filled star.
pub fn star(ui: &Ui, at: egui::Pos2, size: f32, c: egui::Color32) {
    let point = |i: usize| {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        at + vec2(a.cos(), a.sin()) * if i % 2 == 0 { size } else { size * 0.45 }
    };
    let mut m = egui::Mesh::default();
    m.colored_vertex(at, c);
    (0..10).for_each(|i| m.colored_vertex(point(i), c));
    (0..10).for_each(|i| m.add_triangle(0, 1 + i, 1 + (i + 1) % 10));
    ui.painter().add(egui::Shape::mesh(m));
    let line: Vec<_> = (0..10).map(point).collect();
    ui.painter().add(egui::Shape::closed_line(line, Stroke::new(0.8, c)));
}

/// A button that goes on to the next of a few with each click. Good for three.
pub fn cycle(ui: &mut Ui, n: &mut usize, all: &[(&str, &str, &str)]) -> Response {
    let (icon, text, tip) = all.get(*n).copied().unwrap_or(("circle-question-mark", "", ""));
    let mut r = ui.add(Btn::new(text).icon(icon).tip(tip));
    if r.clicked() && !all.is_empty() {
        *n = (*n + 1) % all.len();
        r.mark_changed();
    }
    r
}

/// Buttons in one encasing, of which one is lit: the button form of [`radios`]. True if it changed.
pub fn segments<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, all: &[(T, &str, &str, &str)]) -> bool {
    encased(ui, value, all, None)
}

/// The same, as wide as one says, in equal parts.
pub fn segments_wide<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, all: &[(T, &str, &str, &str)], wide: f32) -> bool {
    encased(ui, value, all, Some((wide + all.len().saturating_sub(1) as f32) / all.len().max(1) as f32))
}

fn encased<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, all: &[(T, &str, &str, &str)], wide: Option<f32>) -> bool {
    let t = th(ui);
    let mut changed = false;
    let last = all.len().saturating_sub(1);
    let row = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| if ui.layout().is_horizontal() { ui.scope(|ui| f(ui)).response } else { ui.horizontal(|ui| f(ui)).response };
    row(ui, &mut |ui| {
        ui.spacing_mut().item_spacing.x = -1.0;
        for (i, (v, icon, text, tip)) in all.iter().enumerate() {
            let k = t.round_of("segment").nw;
            let c = CornerRadius { nw: if i == 0 { k } else { 0 }, sw: if i == 0 { k } else { 0 }, ne: if i == last { k } else { 0 }, se: if i == last { k } else { 0 } };
            let b = Btn::new(*text).icon(*icon).tip(*tip).on(value == v).corners(c);
            if ui.add(match wide { Some(w) => b.wide(w), None => b }).clicked() && value != v {
                *value = v.clone();
                changed = true;
            }
        }
    });
    changed
}
