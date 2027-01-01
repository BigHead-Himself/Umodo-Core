//! What the controls have in common: their encasing, and how it changes with the mouse.

use crate::theme::{Theme, mix};
use egui::{Color32, CornerRadius, FontId, Galley, Painter, Rect, Response, Stroke, StrokeKind, Ui, pos2, text::LayoutJob, text::TextWrapping};
use std::sync::Arc;

/// How a control looks right now.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub fill: Color32,
    pub line: Color32,
    pub text: Color32,
    pub icon: Color32,
    /// It is lit: it glows a little.
    pub lit: bool,
}

/// The kinds of controls that a theme can change one by one: name, title, icon.
pub const PARTS: &[(&str, &str, &str)] = &[
    ("button", "Buttons", "square-mouse-pointer"),
    ("main-button", "Main buttons", "square-check-big"),
    ("flat-button", "Buttons without a border", "square-dashed"),
    ("danger-button", "Buttons that delete", "trash-2"),
    ("round-button", "Round buttons", "circle-plus"),
    ("segment", "Choices side by side", "columns-3"),
    ("check", "Checkboxes, radio buttons and switches", "toggle-right"),
    ("field", "Fields for text", "text-cursor-input"),
    ("address", "Address bars", "folder-search"),
    ("number", "Boxes for numbers and times", "hash"),
    ("slider", "Sliders and dials", "sliders-horizontal"),
    ("dropdown", "Dropdowns", "square-chevron-down"),
    ("tab", "Tabs in areas", "panel-top"),
    ("nest", "Nests", "list-collapse"),
    ("card", "Cards and tiles", "gallery-vertical-end"),
    ("menu", "Menus and pop-ups", "square-menu"),
    ("tooltip", "Tooltips", "message-square"),
    ("tag", "Tags", "tag"),
    ("progress", "Progress bars", "loader"),
];

/// The states of a part that a theme can change, by what comes after "fill", "border", "text" and "icon".
pub const STATES: &[(&str, &str)] = &[("", "At rest"), ("over", "Cursor on it"), ("pressed", "Pressed"), ("on", "On"), ("dimmed", "Dimmed")];

/// What a theme says about a part in a state, on top of the usual look. What it only says of the state at rest follows in
/// the others.
pub fn own(t: &Theme, part: &str, state: &str, l: &mut Look) {
    let Some(m) = t.parts.get(part) else { return };
    let c = |k: &str| m.get(k).and_then(serde_json::Value::as_str).and_then(|s| t.color(s));
    for (key, to) in [("fill", &mut l.fill), ("border", &mut l.line), ("text", &mut l.text), ("icon", &mut l.icon)] {
        let new = match (state, c(key)) {
            ("", x) => x,
            (s, x) => c(&format!("{key}-{s}")).or(x.and_then(|x| match (key, s) {
                ("fill", "over") => Some(mix(x, t.c.text, 0.12)),
                ("fill", "pressed") => Some(mix(x, t.c.accent, 0.2)),
                ("fill" | "border", "dimmed") => Some(mix(x, t.c.panel, 0.5)),
                (_, "on" | "dimmed") => None,
                _ => Some(x),
            })),
        };
        if let Some(n) = new {
            *to = n;
        }
    }
}

/// For building themes: which part is where, while somebody has asked for it with [`watch`].
pub fn note(ctx: &egui::Context, part: &str, r: Rect) {
    let id = egui::Id::unique("which part is where");
    ctx.data_mut(|d| {
        if let Some(l) = d.get_temp_mut_or_default::<Option<Vec<(String, Rect)>>>(id) {
            l.push((part.into(), r));
        }
    });
}

/// Begins to note which part is where, or gives what was noted and ends.
pub fn watch(ctx: &egui::Context, begin: bool) -> Vec<(String, Rect)> {
    let id = egui::Id::unique("which part is where");
    ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<Option<Vec<(String, Rect)>>>(id), begin.then(Vec::new))).unwrap_or_default()
}

/// The state of a control, as themes call it.
pub fn state(r: &Response, on: bool) -> &'static str {
    if !r.enabled() { "dimmed" } else if r.is_pointer_button_down_on() { "pressed" } else if on { "on" } else if r.hovered() || r.has_focus() || r.highlighted() { "over" } else { "" }
}

/// The look of a control that can be pressed, and may be on.
pub fn look(t: &Theme, part: &str, r: &Response, on: bool) -> Look {
    note(&r.ctx, part, r.rect);
    let mut l = usual(t, r, on);
    if t.parts.contains_key(part) {
        own(t, part, state(r, on), &mut l);
    }
    l
}

/// How a part looks in a state, for those who build themes.
pub fn at(t: &Theme, part: &str, state: &str) -> Look {
    let c = &t.c;
    let mut l = plain(t, state == "over", state == "pressed", false, state == "on", state != "dimmed");
    match (part, state) {
        (_, "dimmed") => (),
        ("main-button", s) => (l.fill, l.line, l.text, l.icon) = (if s == "over" { mix(c.accent, c.text_strong, 0.2) } else { c.accent }, c.accent, c.on_accent, c.on_accent),
        ("danger-button", s) => (l.text, l.icon) = if s == "over" { (c.text_strong, c.text_strong) } else { (c.danger_text, c.danger_text) },
        ("flat-button", "") => (l.fill, l.line) = (Color32::TRANSPARENT, Color32::TRANSPARENT),
        ("field" | "number", "") => l.fill = c.inset,
        ("check", "") => (l.fill, l.line) = (c.inset, c.border_strong),
        ("check", "on") => l.fill = c.accent,
        ("nest" | "card", "") => l.fill = c.raised,
        ("menu", _) => (l.fill, l.line) = (c.raised, c.border_strong),
        ("tooltip", _) => (l.fill, l.line) = (c.tooltip, c.tooltip_border),
        ("tag", _) => l.text = c.chip_ink,
        ("progress", _) => l.fill = c.progress,
        _ => (),
    }
    own(t, part, state, &mut l);
    l
}

fn usual(t: &Theme, r: &Response, on: bool) -> Look {
    plain(t, r.hovered() || r.has_focus() || r.highlighted(), r.is_pointer_button_down_on(), r.has_focus(), on, r.enabled())
}

fn plain(t: &Theme, over: bool, down: bool, focus: bool, on: bool, enabled: bool) -> Look {
    let c = &t.c;
    let mut l = if on {
        let base = mix(c.raised_2, c.accent, if t.dark { 0.24 } else { 0.22 });
        Look { fill: if over { mix(base, c.accent, 0.12) } else { base }, line: mix(c.border, c.accent, 0.6), text: c.text_strong, icon: c.accent_light, lit: true }
    } else {
        Look { fill: if over { c.hover } else { c.raised_2 }, line: if over { c.border_strong } else { c.border }, text: if over { c.text_strong } else { c.text }, icon: if over { c.text_strong } else { c.text_2 }, lit: false }
    };
    if down {
        l.fill = mix(l.fill, c.accent, 0.18);
        l.line = c.accent;
    }
    if focus {
        l.line = c.accent;
    }
    if !enabled {
        l.fill = mix(l.fill, c.panel, 0.5);
        l.line = mix(l.line, c.panel, 0.5);
        l.text = c.faint;
        l.icon = c.faint;
        l.lit = false;
    }
    l
}

/// The same for what has no encasing of its own until the mouse is over it.
pub fn flat(t: &Theme, part: &str, r: &Response, on: bool) -> Look {
    note(&r.ctx, part, r.rect);
    let mut l = usual(t, r, on);
    if !on && !r.hovered() && !r.is_pointer_button_down_on() && !r.has_focus() {
        l.fill = Color32::TRANSPARENT;
        l.line = Color32::TRANSPARENT;
    }
    if t.parts.contains_key(part) {
        own(t, part, state(r, on), &mut l);
    }
    l
}

/// Draws the encasing of a control.
pub fn encase(p: &Painter, t: &Theme, r: Rect, round: CornerRadius, l: &Look) {
    if l.lit && t.shape.glow > 0.0 {
        glow(p, r, round, mix(t.c.glow_color, l.line, 0.3).gamma_multiply(t.shape.glow * 0.45), 7);
    }
    if l.fill == Color32::TRANSPARENT && l.line == Color32::TRANSPARENT {
        return;
    }
    p.rect(r, round, l.fill, Stroke::new(t.shape.border, l.line), StrokeKind::Inside);
    if t.shape.bevel > 0.0 && l.fill.a() == 255 {
        // A little light on the upper edge, as if it stood out.
        let far = round.nw.max(round.ne) as f32 * 0.8 + 1.0;
        let c = Color32::from_white_alpha((t.shape.bevel * if t.dark { 46.0 } else { 150.0 }) as u8);
        p.hline(r.min.x + far..=r.max.x - far, r.min.y + t.shape.border + 0.5, Stroke::new(1.0, c));
    }
}

/// Light around something.
pub fn glow(p: &Painter, r: Rect, round: CornerRadius, c: Color32, wide: u8) {
    p.add(egui::Shadow { offset: [0, 0], blur: wide, spread: 0, color: c }.as_shape(r, round));
}

/// A shadow inwards from the edges, as of a hole.
pub fn hole(p: &Painter, t: &Theme, r: Rect, round: CornerRadius) {
    let strong = (t.shape.shadow * if t.dark { 150.0 } else { 60.0 }) as u8;
    for i in 0..4 {
        let a = strong as f32 * (1.0 - i as f32 / 4.0).powi(2);
        p.rect_stroke(r.shrink(i as f32), round, Stroke::new(1.0, Color32::from_black_alpha(a as u8)), StrokeKind::Inside);
    }
}

/// One line of text, cut with "…" where there is no more room.
pub fn line(ui: &Ui, text: &str, font: FontId, c: Color32, room: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.replace('\n', " "), font, c);
    job.wrap = TextWrapping::truncate_at_width(room.max(1.0));
    ui.painter().layout_job(job)
}

/// Draws one line with its middle at the height of the middle of `r`, from its left edge, on whole pixels.
pub fn put(p: &Painter, r: Rect, g: Arc<Galley>, c: Color32) {
    let k = p.pixels_per_point();
    let y = r.center().y - g.size().y / 2.0;
    p.galley(pos2((r.min.x * k).round() / k, (y * k).round() / k), g, c);
}

/// Where the drag of this began, also in the picture in which it ends: egui forgets that together with the button.
pub fn began(ui: &Ui, r: &Response) -> Option<egui::Pos2> {
    let id = r.id.with("drag began");
    if r.drag_started() && let Some(p) = ui.input(|i| i.pointer.press_origin()) {
        ui.data_mut(|d| d.insert_temp(id, p));
    }
    if r.dragged() || r.drag_stopped() { ui.data(|d| d.get_temp(id)) } else { None }
}

/// Steps of the mouse wheel over a control, which nothing else gets then. Upwards is positive. A page that is being scrolled
/// doesn't change what comes under the mouse on its way: only what the mouse has been over for a moment.
pub fn wheel(ui: &Ui, r: &Response) -> f32 {
    let id = r.id.with("wheel");
    if !r.contains_pointer() || !r.enabled() || crate::pan::is_on(ui.ctx()) {
        ui.data_mut(|d| d.remove::<f64>(id));
        return 0.0;
    }
    let now = ui.input(|i| i.time);
    let since = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    if now - since < 0.3 {
        return 0.0;
    }
    ui.input_mut(|i| {
        let mut steps = 0.0;
        i.events.retain(|e| {
            let egui::Event::MouseWheel { unit, delta, .. } = e else { return true };
            steps += match unit {
                egui::MouseWheelUnit::Point => delta.y / 40.0,
                _ => delta.y,
            };
            false
        });
        i.smooth_scroll_delta = egui::Vec2::ZERO;
        steps
    })
}
