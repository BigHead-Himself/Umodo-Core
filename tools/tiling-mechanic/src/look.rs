//! How the surfaces and their handles look. Content is only hinted at; what matters is where things are.
//! Mint is the outer level (app areas, panes), purple the inner one (inner areas, slots), as in Umodo's windows.

use crate::grips::{Does, Grip, Hand, Handle, Held, corner_split, handles, only_way};
use crate::tmec::{At, BAR, Holds, Kind, Line, Placed, Surface};
use egui::{Align2, Color32, FontId, Painter, Pos2, Shape, Stroke, StrokeKind, pos2, vec2};
use umodo_layout::{Axis, Edge, Rect};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const BACK: Color32 = rgb(10, 12, 16);
pub const TEXT: Color32 = rgb(228, 231, 238);
pub const DIM: Color32 = rgb(142, 149, 164);
pub const MINT: Color32 = rgb(0, 242, 170);
pub const PURPLE: Color32 = rgb(182, 146, 255);
const RED: Color32 = rgb(255, 92, 92);
const SLOT: Color32 = rgb(27, 31, 40);
const LINE: Color32 = rgb(58, 64, 80);

/// From the pixels of a surface to those of the screen.
#[derive(Clone, Copy)]
pub struct View {
    pub at: Pos2,
    pub k: f32,
}

impl View {
    pub fn r(&self, r: Rect) -> egui::Rect {
        egui::Rect::from_min_size(self.at + vec2(r.x, r.y) * self.k, vec2(r.w, r.h) * self.k)
    }
    pub fn back(&self, p: Pos2) -> (f32, f32) {
        ((p.x - self.at.x) / self.k, (p.y - self.at.y) / self.k)
    }
}

struct Pen<'a> {
    p: &'a Painter,
    k: f32,
}

impl Pen<'_> {
    fn text(&self, at: Pos2, a: Align2, size: f32, c: Color32, s: &str) {
        self.p.text(at, a, s, FontId::proportional(size * self.k), c);
    }
    fn para(&self, r: egui::Rect, size: f32, c: Color32, s: &str) {
        let g = self.p.layout(s.to_string(), FontId::proportional(size * self.k), c, r.width());
        self.p.with_clip_rect(r.intersect(self.p.clip_rect())).galley(r.min, g, c);
    }
    fn fill(&self, r: egui::Rect, round: f32, c: Color32) {
        self.p.rect_filled(r, round * self.k, c);
    }
    fn hills(&self, r: egui::Rect, n: usize) {
        let hue = |h: f32, s: f32, v: f32| Color32::from(egui::ecolor::Hsva::new((h % 360.0) / 360.0, s, v, 1.0));
        let h = 200.0 + n as f32 * 47.0;
        let p = self.p.with_clip_rect(r.intersect(self.p.clip_rect()));
        p.rect_filled(r, 3.0 * self.k, hue(h, 0.45, 0.42));
        p.circle_filled(pos2(r.min.x + r.width() * (0.25 + 0.1 * (n % 5) as f32), r.min.y + r.height() * 0.3), r.height() * 0.1, hue(h + 40.0, 0.25, 0.95));
        for (a, top, v) in [(0.0, 0.7, 0.2), (0.45, 0.55, 0.12)] {
            let q = |x: f32, y: f32| pos2(r.min.x + r.width() * x, r.min.y + r.height() * y);
            p.add(Shape::convex_polygon(vec![q(a - 0.3, 1.02), q(a + 0.25, top), q(a + 0.85, 1.02)], hue(h + 15.0, 0.55, v), Stroke::NONE));
        }
    }
}

const LINES: [&str; 5] = [
    "We left on a Tuesday, with the tide going out and the market still open. The long pier was closed, so there is only one picture of it.",
    "On the way back we counted what it had cost, and what it would cost to stay another week.",
    "Tuesday: along the dunes to the old harbour. Wednesday: the lighthouse, if the fog lifts.",
    "Ask for the room with the window to the bay. In May the pier is open again.",
    "The bread needs two days, most of them waiting. Start in the evening.",
];

fn content(pen: &Pen, kind: Kind, r: egui::Rect, what: &str, n: usize) {
    let k = pen.k;
    let inner = r.shrink2(vec2(10.0, 9.0) * k);
    match (kind, what) {
        (Kind::Menu, _) => {
            let label = match what {
                "item" => ["Copy link", "Rename", "Send to", "Rotate", "Share"][n % 5],
                "hotkey" => ["Paste as text", "Pick a colour", "Take a note"][n % 3],
                "automenu" => "Recent files",
                _ => ["Pictures", "Text", "Window"][n % 3],
            };
            if what == "category" {
                pen.fill(egui::Rect::from_min_size(r.min, vec2(3.0 * k, r.height())), 0.0, rgb(255, 170, 70));
                pen.text(r.left_center() + vec2(12.0 * k, 0.0), Align2::LEFT_CENTER, 12.0, rgb(255, 190, 110), label);
                return;
            }
            let lines: &[&str] = if what == "automenu" { &["Bay at noon", "The coast", "Costs"] } else { std::slice::from_ref(&label) };
            let h = r.height() / lines.len() as f32;
            for (i, l) in lines.iter().enumerate() {
                let y = r.min.y + h * (i as f32 + 0.5);
                pen.fill(egui::Rect::from_center_size(pos2(r.min.x + 15.0 * k, y), vec2(11.0, 11.0) * k), 3.0, if what == "hotkey" { PURPLE.gamma_multiply(0.7) } else { MINT.gamma_multiply(0.55) });
                pen.text(pos2(r.min.x + 28.0 * k, y), Align2::LEFT_CENTER, 13.0, TEXT, l);
            }
        }
        (_, "text" | "Page") => pen.para(inner, 14.5, TEXT, LINES[n % 5]),
        (_, "caption") => pen.para(inner, 13.0, DIM, "The bay at noon."),
        (_, "table") => {
            let (rows, columns) = (4, 3);
            for y in 0..rows {
                for x in 0..columns {
                    let c = egui::Rect::from_min_size(inner.min + vec2(inner.width() / columns as f32 * x as f32, inner.height() / rows as f32 * y as f32), vec2(inner.width() / columns as f32, inner.height() / rows as f32)).shrink(1.0);
                    pen.fill(c, 2.0, if y == 0 { rgb(52, 60, 78) } else { rgb(36, 41, 53) });
                    let s = [["Day", "What", "Cost"], ["Tue", "Room", "84"], ["Wed", "Boat", "36"], ["Thu", "Bread", "4"]][y][x];
                    pen.text(c.left_center() + vec2(7.0 * k, 0.0), Align2::LEFT_CENTER, 12.5, if y == 0 { TEXT } else { DIM }, s);
                }
            }
        }
        (_, "picture" | "Viewer") => pen.hills(if what == "picture" { r.shrink(4.0 * k) } else { r }, n),
        (_, "file") => {
            let c = r.center();
            pen.fill(egui::Rect::from_center_size(c - vec2(0.0, 10.0 * k), vec2(30.0, 38.0) * k), 4.0, rgb(90, 150, 220));
            pen.text(c + vec2(0.0, 22.0 * k), Align2::CENTER_CENTER, 12.0, TEXT, "budget.xlsx");
        }
        (_, "inner area" | "app") => {
            let mut b = r.shrink(4.0 * k);
            pen.fill(b, 3.0, rgb(18, 21, 28));
            let bar = |b: &mut egui::Rect, c: Color32, tab: Color32, s: &str| {
                let h = 17.0 * k;
                let bar = egui::Rect::from_min_size(b.min, vec2(b.width(), h));
                pen.fill(bar, 2.0, c);
                let t = egui::Rect::from_min_size(b.min + vec2(18.0 * k, 2.0 * k), vec2(70.0 * k, h - 2.0 * k));
                pen.fill(t, 3.0, tab);
                pen.text(t.center(), Align2::CENTER_CENTER, 10.5, TEXT, s);
                b.min.y += h;
            };
            if what == "app" {
                bar(&mut b, rgb(15, 58, 48), rgb(120, 88, 50), "Explorer");
                pen.fill(egui::Rect::from_min_size(b.min, vec2(52.0 * k, b.height())), 0.0, rgb(11, 42, 35));
                b.min.x += 52.0 * k;
            }
            bar(&mut b, rgb(42, 31, 77), rgb(120, 88, 50), "Contents");
            pen.fill(egui::Rect::from_min_max(pos2(b.max.x - 46.0 * k, b.min.y), b.max), 0.0, rgb(31, 23, 56));
            b.max.x -= 46.0 * k;
            grid(pen, b, n);
        }
        (_, "Contents") => grid(pen, r, n),
        (_, "Canvas") => {
            let p = pen.p.with_clip_rect(r.intersect(pen.p.clip_rect()));
            let mut y = r.min.y + 10.0 * k;
            while y < r.max.y {
                let mut x = r.min.x + 10.0 * k;
                while x < r.max.x {
                    p.circle_filled(pos2(x, y), 1.0 * k, rgb(62, 58, 84));
                    x += 20.0 * k;
                }
                y += 20.0 * k;
            }
            let a = egui::Rect::from_min_size(r.min + vec2(r.width() * 0.12, r.height() * 0.2), vec2(r.width() * 0.32, r.height() * 0.26));
            let b = egui::Rect::from_min_size(r.min + vec2(r.width() * 0.56, r.height() * 0.5), vec2(r.width() * 0.32, r.height() * 0.3));
            p.line_segment([a.right_center(), b.left_center()], Stroke::new(2.0 * k, MINT));
            for c in [a, b] {
                p.rect(c, 5.0 * k, rgb(36, 33, 50), Stroke::new(1.0, rgb(84, 76, 116)), StrokeKind::Inside);
            }
        }
        _ => {}
    }
}

fn grid(pen: &Pen, r: egui::Rect, n: usize) {
    let k = pen.k;
    let r = r.shrink(7.0 * k);
    let step = vec2(66.0, 50.0) * k;
    let across = ((r.width() + 6.0 * k) / step.x).floor().max(1.0) as usize;
    let down = ((r.height() + 6.0 * k) / step.y).floor() as usize;
    for i in 0..(across * down).min(40) {
        let at = r.min + vec2((i % across) as f32 * step.x, (i / across) as f32 * step.y);
        pen.hills(egui::Rect::from_min_size(at, step - vec2(6.0, 6.0) * k), n + i);
    }
}

pub fn icon(p: &Painter, r: egui::Rect, what: &str, c: Color32) {
    let k = r.width() / 26.0;
    let q = |x: f32, y: f32| r.min + vec2(x, y) * k;
    let w = Stroke::new(1.6 * k.max(0.8), c);
    let line = |a: Pos2, b: Pos2| { p.line_segment([a, b], w); };
    match what {
        "text" | "Page" | "item" => {
            for (y, x) in [(8.0, 19.0), (13.0, 19.0), (18.0, 14.0)] {
                line(q(7.0, y), q(x, y));
            }
        }
        "table" => {
            p.rect_stroke(egui::Rect::from_min_max(q(6.0, 7.0), q(20.0, 19.0)), 1.0, w, StrokeKind::Middle);
            line(q(6.0, 11.5), q(20.0, 11.5));
            line(q(12.0, 7.0), q(12.0, 19.0));
        }
        "picture" | "Viewer" => {
            p.rect_stroke(egui::Rect::from_min_max(q(6.0, 7.0), q(20.0, 19.0)), 1.0, w, StrokeKind::Middle);
            p.add(Shape::line(vec![q(7.0, 18.0), q(11.0, 12.0), q(14.0, 16.0), q(16.0, 13.5), q(19.0, 18.0)], w));
        }
        "file" => {
            p.add(Shape::closed_line(vec![q(8.0, 6.0), q(15.0, 6.0), q(18.0, 9.5), q(18.0, 20.0), q(8.0, 20.0)], w));
        }
        "inner area" => {
            p.rect_stroke(egui::Rect::from_min_max(q(6.0, 7.0), q(20.0, 19.0)), 1.0, w, StrokeKind::Middle);
            p.rect_filled(egui::Rect::from_min_max(q(6.0, 7.0), q(20.0, 10.5)), 0.0, PURPLE);
        }
        "app" => {
            p.rect_stroke(egui::Rect::from_min_max(q(6.0, 6.0), q(20.0, 20.0)), 1.0, w, StrokeKind::Middle);
            p.rect_filled(egui::Rect::from_min_max(q(6.0, 6.0), q(20.0, 9.5)), 0.0, MINT);
            p.rect_filled(egui::Rect::from_min_max(q(10.0, 10.0), q(20.0, 12.5)), 0.0, PURPLE);
        }
        "hotkey" => {
            p.rect_stroke(egui::Rect::from_min_max(q(6.0, 8.0), q(20.0, 18.0)), 2.0, w, StrokeKind::Middle);
            line(q(10.0, 15.0), q(16.0, 15.0));
        }
        "automenu" => {
            for y in [8.0, 13.0, 18.0] {
                p.circle_filled(q(8.0, y), 1.5 * k, c);
                line(q(11.0, y), q(19.0, y));
            }
        }
        "category" => {
            p.rect_filled(egui::Rect::from_min_max(q(7.0, 7.0), q(9.5, 19.0)), 0.0, c);
            line(q(12.0, 13.0), q(19.0, 13.0));
        }
        "Contents" => {
            for (x, y) in [(7.0, 7.0), (14.0, 7.0), (7.0, 14.0), (14.0, 14.0)] {
                p.rect_filled(egui::Rect::from_min_max(q(x, y), q(x + 5.0, y + 5.0)), 1.0, c);
            }
        }
        _ => {
            p.rect_stroke(egui::Rect::from_min_max(q(6.0, 7.0), q(12.0, 12.0)), 1.0, w, StrokeKind::Middle);
            p.rect_stroke(egui::Rect::from_min_max(q(14.0, 14.0), q(20.0, 19.0)), 1.0, w, StrokeKind::Middle);
            line(q(12.0, 10.0), q(14.0, 16.0));
        }
    }
}

fn plus(p: &Painter, r: egui::Rect, c: Color32, hot: bool) {
    let r = if hot { r.expand(1.5) } else { r };
    p.circle(r.center(), r.width() / 2.0, if hot { c } else { rgb(20, 23, 30) }, Stroke::new(1.5, c));
    let d = r.width() * 0.24;
    let s = Stroke::new(1.7, if hot { BACK } else { c });
    p.line_segment([r.center() - vec2(d, 0.0), r.center() + vec2(d, 0.0)], s);
    p.line_segment([r.center() - vec2(0.0, d), r.center() + vec2(0.0, d)], s);
}

fn outer_level(at: At, s: &Surface) -> bool {
    if s.kind.rules().apps { at == At::Apps } else { !matches!(at, At::Line(_)) }
}

/// The surface itself.
pub fn surface(p: &Painter, v: View, s: &Surface, placed: &Placed) {
    let pen = Pen { p, k: v.k };
    let all = v.r(Rect::new(0.0, 0.0, s.w, s.h));
    let back = match s.kind {
        Kind::Menu => LINE,
        Kind::StaxBox | Kind::IdexBox => rgb(20, 23, 30),
        _ => BACK,
    };
    pen.fill(all, 0.0, back);
    if s.kind.rules().apps {
        for (a, r) in &placed.apps {
            let b = v.r(Rect::new(r.x, r.y, r.w, BAR));
            pen.fill(b, 0.0, rgb(15, 58, 48));
            let t = egui::Rect::from_min_size(b.min + vec2(24.0, 3.0) * v.k, vec2(86.0, BAR - 3.0) * v.k);
            pen.fill(t, 4.0, [rgb(116, 86, 50), rgb(92, 70, 140), rgb(52, 100, 130), rgb(60, 110, 70)][*a as usize % 4]);
            pen.text(t.center(), Align2::CENTER_CENTER, 12.0, TEXT, crate::file::app_name(*a));
        }
    }
    for (id, r) in &placed.slots {
        let r = v.r(*r);
        match &s.slot[id].holds {
            Holds::Panes(_) => {}
            Holds::Nothing => pen.fill(r, if s.kind == Kind::Menu { 0.0 } else { 3.0 }, SLOT),
            Holds::Content(c) => {
                pen.fill(r, if s.kind == Kind::Menu { 0.0 } else { 3.0 }, rgb(24, 28, 36));
                content(&Pen { p: &p.with_clip_rect(r.intersect(p.clip_rect())), k: v.k }, s.kind, r, c, *id as usize);
            }
        }
    }
}

fn zones(p: &Painter, r: egui::Rect, lit: &[Edge]) {
    let d = r.width().min(r.height()) / 2.0;
    let (a, b, c, e) = (r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom());
    let wide = r.width() >= r.height();
    // The four zones meet in a line (or a point) in the middle.
    let (m, n) = if wide { (pos2(r.min.x + d, r.center().y), pos2(r.max.x - d, r.center().y)) } else { (pos2(r.center().x, r.min.y + d), pos2(r.center().x, r.max.y - d)) };
    let zone = |side: Edge| match (side, wide) {
        (Edge::Top, true) => vec![a, b, n, m],
        (Edge::Bottom, true) => vec![e, m, n, c],
        (Edge::Left, true) => vec![a, m, e],
        (Edge::Right, true) => vec![b, c, n],
        (Edge::Top, false) => vec![a, b, m],
        (Edge::Bottom, false) => vec![e, n, c],
        (Edge::Left, false) => vec![a, m, n, e],
        (Edge::Right, false) => vec![b, c, n, m],
    };
    for side in Edge::ALL {
        if lit.contains(&side) {
            p.add(Shape::convex_polygon(zone(side), PURPLE.gamma_multiply(0.22), Stroke::NONE));
        }
        p.add(Shape::closed_line(zone(side), Stroke::new(1.0, PURPLE.gamma_multiply(0.35))));
    }
}

/// The new part, and the cut beside it.
fn cut_line(p: &Painter, n: egui::Rect, axis: Axis, new_first: bool) {
    p.rect_filled(n, 2.0, PURPLE.gamma_multiply(0.16));
    let cut = if axis == Axis::Vertical {
        let x = if new_first { n.max.x } else { n.min.x };
        [pos2(x, n.min.y), pos2(x, n.max.y)]
    } else {
        let y = if new_first { n.max.y } else { n.min.y };
        [pos2(n.min.x, y), pos2(n.max.x, y)]
    };
    p.line_segment(cut, Stroke::new(2.5, PURPLE));
}

fn mark(p: &Painter, v: View, l: &Line, s: &Surface, strong: bool) {
    let c = if outer_level(l.at, s) { MINT } else { PURPLE };
    let r = v.r(l.rect);
    let r = if l.axis == Axis::Vertical { r.expand2(vec2((3.0 - r.width()).max(0.0) / 2.0, 0.0)) } else { r.expand2(vec2(0.0, (3.0 - r.height()).max(0.0) / 2.0)) };
    p.rect_filled(r, 1.0, if strong { c } else { c.gamma_multiply(0.7) });
}

/// The handles around the mouse, and what is being done.
pub fn doing(p: &Painter, v: View, s: &Surface, placed: &Placed, hand: &Hand, mouse: (f32, f32)) {
    let over: Option<Handle> = hand.on.and_then(|on| handles(s, placed, Some(on)).into_iter().find(|h| h.rect.contains(mouse.0, mouse.1)));
    match &hand.held {
        Some(Held::Corner { slot, corner }) => {
            let r = placed.slot(*slot);
            if r.contains(mouse.0, mouse.1) {
                let (op, new, zone) = corner_split(s, placed, *slot, *corner, mouse.0, mouse.1);
                let crate::tmec::Op::Split { axis, .. } = op else { unreachable!() };
                let lit = if axis == Axis::Vertical { [Edge::Top, Edge::Bottom] } else { [Edge::Left, Edge::Right] };
                zones(p, v.r(r), if only_way(s, *slot).is_some() { &lit } else if zone == lit[0] { &lit[..1] } else { &lit[1..] });
                cut_line(p, v.r(new), axis, if axis == Axis::Vertical { corner.is_left() } else { corner.is_top() });
            }
            return;
        }
        Some(Held::Cut { axis }) => {
            if let Some((_, new)) = hand.can_cut(s, placed, *axis, mouse.0, mouse.1) {
                cut_line(p, v.r(new), *axis, false);
            }
            return;
        }
        Some(Held::Line { line, .. }) => {
            if let Some(l) = placed.lines.iter().find(|l| l.at == line.at && l.path == line.path && l.index == line.index) {
                mark(p, v, l, s, true);
            }
            return;
        }
        _ => {}
    }
    if let Some(menu) = &hand.menu {
        let hot = menu.over(mouse.0, mouse.1);
        if let Some(r) = hot.and_then(|n| menu.entries[n].goes) {
            p.rect_filled(v.r(r), 2.0, RED.gamma_multiply(0.25));
            p.rect_stroke(v.r(r), 2.0, Stroke::new(1.5, RED), StrokeKind::Inside);
        }
        let all = v.r(menu.rect(0)).union(v.r(menu.rect(menu.entries.len() - 1)));
        p.rect(all.expand(4.0), 5.0, rgb(32, 36, 47), Stroke::new(1.0, LINE), StrokeKind::Outside);
        for (n, e) in menu.entries.iter().enumerate() {
            let r = v.r(menu.rect(n));
            let works = !matches!(e.does, Does::Nothing);
            if hot == Some(n) && works {
                p.rect_filled(r, 3.0, PURPLE.gamma_multiply(0.35));
            }
            p.text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, e.name, FontId::proportional(13.5), if works { TEXT } else { DIM.gamma_multiply(0.5) });
        }
        return;
    }
    let Some(on) = hand.on.filter(|on| s.slot.contains_key(on)) else { return };
    // Edges light up only under the mouse.
    if let Some(Handle { grip: Grip::Line(l), .. }) = &over {
        mark(p, v, l, s, true);
    }
    p.rect_stroke(v.r(placed.slot(on)), 2.0, Stroke::new(1.2, PURPLE.gamma_multiply(0.6)), StrokeKind::Inside);
    for h in handles(s, placed, Some(on)).iter().rev() {
        let r = v.r(h.rect);
        let hot = over.as_ref().is_some_and(|o| o.grip == h.grip);
        match &h.grip {
            Grip::SlotPlus { .. } => plus(p, r, PURPLE, hot),
            Grip::PanePlus { .. } | Grip::AppPlus { .. } => plus(p, r, MINT, hot),
            Grip::AreaPlus { .. } => plus(p, r, PURPLE, hot),
            Grip::More { .. } => plus(p, r, TEXT, hot),
            Grip::Offer { with, .. } => {
                p.rect(r, 4.0, if hot { rgb(70, 78, 100) } else { rgb(40, 46, 60) }, Stroke::new(1.0, LINE), StrokeKind::Inside);
                icon(p, r, with, TEXT);
            }
            Grip::Corner { corner, .. } | Grip::AppCorner { corner, .. } => {
                let app = matches!(h.grip, Grip::AppCorner { .. });
                if app {
                    continue;
                }
                let at = pos2(if corner.is_left() { r.min.x + 4.0 } else { r.max.x - 4.0 }, if corner.is_top() { r.min.y + 4.0 } else { r.max.y - 4.0 });
                p.circle_filled(at, if hot { 5.5 } else { 2.6 }, PURPLE);
            }
            Grip::Line(_) => {}
        }
        if hot {
            preview(p, v, s, placed, h);
        }
    }
}

/// Where the new slot or pane will be, before the click.
fn preview(p: &Painter, v: View, s: &Surface, placed: &Placed, h: &Handle) {
    let rules = s.kind.rules();
    let (r, side, c, out) = match &h.grip {
        Grip::SlotPlus { slot, side } => (placed.slot(*slot), *side, PURPLE, 0.0),
        Grip::PanePlus { pane, side } => (placed.pane(*pane), *side, MINT, 1.0),
        Grip::AppPlus { side } => (Rect::new(0.0, 0.0, s.w, s.h), *side, MINT, 0.0),
        Grip::AreaPlus { pane, side } => (placed.pane(*pane), *side, PURPLE, 0.0),
        Grip::Offer { with, .. } => {
            let at = v.r(h.rect).center_bottom() + vec2(0.0, 13.0);
            let g = p.layout_no_wrap(with.to_string(), FontId::proportional(12.0), BACK);
            let b = egui::Rect::from_center_size(at, g.size() + vec2(12.0, 4.0));
            p.rect_filled(b, 4.0, rgb(255, 214, 120));
            p.galley(b.min + vec2(6.0, 2.0), g, BACK);
            return;
        }
        _ => return,
    };
    if out > 0.0 {
        let size = if side.is_side() { rules.new[0] } else { rules.new[1] };
        let ghost = match side {
            Edge::Left => Rect::new(r.x - size - 2.0, r.y, size, r.h),
            Edge::Right => Rect::new(r.right() + 2.0, r.y, size, r.h),
            Edge::Top => Rect::new(r.x, r.y - size - 2.0, r.w, size),
            Edge::Bottom => Rect::new(r.x, r.bottom() + 2.0, r.w, size),
        };
        p.rect(v.r(ghost), 3.0, c.gamma_multiply(0.10), Stroke::new(1.3, c.gamma_multiply(0.7)), StrokeKind::Inside);
        plus(p, v.r(h.rect), c, true);
    } else {
        let q = v.r(r);
        let bar = match side {
            Edge::Left => egui::Rect::from_min_max(q.min - vec2(1.5, 0.0), q.left_bottom() + vec2(1.5, 0.0)),
            Edge::Right => egui::Rect::from_min_max(q.right_top() - vec2(1.5, 0.0), q.max + vec2(1.5, 0.0)),
            Edge::Top => egui::Rect::from_min_max(q.min - vec2(0.0, 1.5), q.right_top() + vec2(0.0, 1.5)),
            Edge::Bottom => egui::Rect::from_min_max(q.left_bottom() - vec2(0.0, 1.5), q.max + vec2(0.0, 1.5)),
        };
        p.rect_filled(bar, 1.0, c);
        plus(p, v.r(h.rect), c, true);
    }
}

pub fn arrow(p: &Painter, at: Pos2) {
    let q = |x: f32, y: f32| at + vec2(x, y);
    let line = vec![q(0.0, 0.0), q(0.0, 20.0), q(4.6, 15.5), q(7.8, 23.0), q(10.9, 21.7), q(7.7, 14.4), q(14.0, 14.4)];
    p.add(Shape::closed_line(line.clone(), Stroke::new(3.0, Color32::BLACK)));
    p.add(Shape::convex_polygon(vec![line[0], line[1], line[2], line[5], line[6]], Color32::WHITE, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![line[2], line[3], line[4], line[5]], Color32::WHITE, Stroke::NONE));
}
