//! Guests: boxes that a page or a canvas shows although they aren't part of it. An area that has jumped there is one, until
//! something is done with it: then it becomes a box like the others.

use crate::edit::Lend;
use egui::{CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use metalcore::*;
use umodo_formats::types::metal::Tiles;
use umodo_formats::types::work;

#[derive(Clone, Debug)]
pub struct Guest {
    /// "guest 3": no box of a page and no thing on a canvas is called like that.
    pub name: String,
    pub title: String,
    pub ui: Tiles<work::Ui>,
    /// Where it is on a canvas. Without a place, it gets one near the middle.
    pub at: Option<Pos2>,
    /// On a page, only its height counts.
    pub size: Vec2,
    /// On a page: the box that it is below. None: it is at the end.
    pub after: Option<u64>,
}

impl Guest {
    pub fn rect(&self) -> Rect {
        Rect::from_min_size(self.at.unwrap_or_default(), self.size)
    }
}

/// What is to be done with it.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// It becomes part of the page or canvas.
    Keep,
    Away,
    Dive,
    /// It is dragged, by so much on the screen.
    Move(Vec2),
}

pub const HEAD: f32 = 26.0;

/// Draws it, at `z` times its size.
pub fn show(ui: &mut Ui, lend: &mut dyn Lend, g: &Guest, r: Rect, z: f32, still: bool, taken: &mut bool) -> Option<Asked> {
    let t = th(ui);
    let id = Id::unique(("guest box", &g.name, ui.scope_id()));
    let mut asked = None;
    let whole = ui.interact(r.expand(3.0), id, Sense::click_and_drag());
    let hot = ui.rect_contains_pointer(r) && !still;
    *taken |= whole.hovered();
    let round = (t.round().nw as f32 * z).clamp(1.0, 14.0);
    ui.painter().rect(r, round, t.c.panel.gamma_multiply(0.62), Stroke::new(1.0, if hot { t.c.border_strong } else { t.c.border.gamma_multiply(0.7) }), StrokeKind::Inside);
    let head = Rect::from_min_size(r.min, vec2(r.width(), HEAD * z));
    let k = z.min(1.0);
    let mut x = r.max.x - 5.0 * z;
    if head.height() > 11.0 {
        for (icon, tip, what) in [("x", "Away with it", Asked::Away), ("pin", "Keep it here. Moving it or typing in it does the same", Asked::Keep), ("log-in", "Dive in (`+drag up)", Asked::Dive)] {
            let q = Rect::from_center_size(pos2(x - 10.0 * k, head.center().y), Vec2::splat(20.0 * k));
            x -= 21.0 * k;
            if x < r.min.x + r.width() * 0.4 {
                break;
            }
            let b = ui.interact(q, id.with(icon), Sense::click());
            if b.hovered() {
                ui.painter().rect_filled(q, t.round_small(), t.c.hover);
            }
            icons::paint_in(ui.painter(), q.shrink(3.5 * k), icon, if b.hovered() { t.c.text_strong } else { t.c.faint });
            if b.clicked() {
                asked = Some(what);
            }
            b.tip(tip);
        }
        let f = egui::FontId::new(t.small().size * z.clamp(0.5, 2.0), t.small().family);
        let l = metalcore::draw::line(ui, &g.title, f, t.c.faint, (x - r.min.x - 14.0 * z).max(10.0));
        ui.painter().galley(pos2(r.min.x + 9.0 * z, head.center().y - l.size().y / 2.0), l, t.c.faint);
    }
    let q = Rect::from_min_max(pos2(r.min.x + 5.0 * z, head.max.y), r.max - vec2(5.0, 5.0) * z);
    if q.is_positive() {
        ui.scope_builder(egui::UiBuilder::new().max_rect(q), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(q));
            *taken |= lend.parts(ui, &g.name, &g.ui, q, z, still);
        });
    }
    if whole.drag_started() || whole.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        asked = Some(Asked::Move(whole.drag_delta()));
    }
    if whole.drag_stopped() {
        asked = Some(Asked::Keep);
    }
    asked
}
