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

/// The look of a control that can be pressed, and may be on.
pub fn look(t: &Theme, r: &Response, on: bool) -> Look {
    let c = &t.c;
    let (over, down) = (r.hovered() || r.has_focus() || r.highlighted(), r.is_pointer_button_down_on());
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
    if r.has_focus() {
        l.line = c.accent;
    }
    if !r.enabled() {
        l.fill = mix(l.fill, c.panel, 0.5);
        l.line = mix(l.line, c.panel, 0.5);
        l.text = c.faint;
        l.icon = c.faint;
        l.lit = false;
    }
    l
}

/// The same for what has no encasing of its own until the mouse is over it.
pub fn flat(t: &Theme, r: &Response, on: bool) -> Look {
    let mut l = look(t, r, on);
    if !on && !r.hovered() && !r.is_pointer_button_down_on() && !r.has_focus() {
        l.fill = Color32::TRANSPARENT;
        l.line = Color32::TRANSPARENT;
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

/// Steps of the mouse wheel over a control, which nothing else gets then. Upwards is positive. A page that is being scrolled
/// doesn't change what comes under the mouse on its way: only what the mouse has been over for a moment.
pub fn wheel(ui: &Ui, r: &Response) -> f32 {
    let id = r.id.with("wheel");
    if !r.contains_pointer() || !r.enabled() {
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
