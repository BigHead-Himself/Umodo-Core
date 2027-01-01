//! How far along each goal is.

use egui::{Rect, Sense, Stroke, Ui, pos2, vec2};
use metalcore::widgets::{draw, show};
use metalcore::{Tips, th};

use umodo_sdk::kit::Goal;

/// Bars in as many columns as there is room for; circles where there is little. The answer is the goal that was clicked.
pub fn goal_bars(ui: &mut Ui, all: &[Goal]) -> Option<usize> {
    let t = th(ui);
    let mut hit = None;
    let room = ui.available_width();
    if room < 130.0 {
        ui.horizontal_wrapped(|ui| {
            for (n, g) in all.iter().enumerate() {
                let part = if g.whole() > 0.0 { (g.now / g.whole()) as f32 } else { 0.0 };
                if show::ring(ui, part, 34.0, &g.icon).tip(g.about()).interact(Sense::click()).clicked() {
                    hit = Some(n);
                }
            }
        });
        return hit;
    }
    let across = ((room / 190.0) as usize).max(1);
    let wide = (room - 8.0 * (across - 1) as f32) / across as f32;
    let high = t.row() + 11.0;
    for (r, l) in all.chunks(across).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (c, g) in l.iter().enumerate() {
                let (q, resp) = ui.allocate_exact_size(vec2(wide, high), Sense::click());
                let resp = resp.tip(g.about());
                let p = ui.painter();
                if g.on || resp.hovered() {
                    p.rect_filled(q, t.round_small(), if g.on { t.c.accent.gamma_multiply(0.22) } else { t.c.hover });
                }
                let q = q.shrink2(vec2(5.0, 2.0));
                let color = g.hue.map_or(t.c.accent, |h| t.hue(h));
                let mid = q.min.y + t.row() * 0.5;
                metalcore::icons::paint(p, pos2(q.min.x + 8.0, mid), &g.icon, t.size.text * 1.15, color);
                let say = draw::line(ui, &g.say(), t.small(), t.c.muted, wide * 0.6);
                let w = say.size().x;
                p.galley(pos2(q.max.x - w, mid - say.size().y * 0.5), say, t.c.muted);
                let name = draw::line(ui, &g.name, t.font(), t.c.text, q.width() - w - 26.0);
                p.galley(pos2(q.min.x + 21.0, mid - name.size().y * 0.5), name, t.c.text);
                let bar = Rect::from_min_max(pos2(q.min.x, q.max.y - 6.0), pos2(q.max.x, q.max.y - 1.0));
                p.rect_filled(bar, 2.5, t.c.inset);
                let whole = g.whole();
                if whole > 0.0 {
                    let part = (g.now / whole).max(0.0) as f32;
                    let to = |part: f32| Rect::from_min_max(bar.min, pos2(bar.min.x + bar.width() * part.clamp(0.0, 1.0), bar.max.y));
                    p.rect_filled(to(part), 2.5, color);
                    if part > 1.0 {
                        // It starts over in another color.
                        p.rect_filled(to(part - 1.0), 2.5, if g.most.is_some() { t.c.danger } else { t.c.done });
                    }
                    if let (Some(a), Some(b)) = (g.least, g.most) {
                        let x = bar.min.x + bar.width() * (a / b) as f32;
                        p.vline(x, bar.min.y - 1.5..=bar.max.y + 1.5, Stroke::new(1.5, t.c.text_strong));
                    }
                }
                if resp.clicked() {
                    hit = Some(r * across + c);
                }
            }
        });
    }
    hit
}
