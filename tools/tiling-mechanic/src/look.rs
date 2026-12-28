//! How the surfaces and their handles look. Content is only hinted at; what matters is where things are.
//! Three levels, three colors, on every surface: blue for boxes, mint for panes and app areas, purple for slots and inner
//! areas. Nothing is bright all around: borders light up near the cursor only, and the active pane's is a little lighter.

use crate::grips::{BULLET, Cut, Does, Focus, Grip, Hand, Handle, Held, Level, Near, divides_pane, level, pick};
use crate::tmec::{At, BAR, Groups, Holds, Kind, Line, Placed, Surface, Target, turned, with_span};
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
pub const BLUE: Color32 = rgb(56, 156, 255);
/// A border at its brightest, right at the cursor: the three colors with a value of 66 (HSV, 0 to 100).
pub const MINT_LINE: Color32 = rgb(0, 168, 118);
pub const PURPLE_LINE: Color32 = rgb(120, 96, 168);
pub const BLUE_LINE: Color32 = rgb(37, 103, 168);

/// How far from the cursor a border still lights up, in pixels of the screen.
pub const REACH: f32 = 30.0;
/// How sharply that falls off: 0 is even, and the larger, the darker it gets close to the cursor, with a longer tail.
/// 3 gives 50 % of the brightness at a fifth of the way, and 20 % at half of it.
pub const SHARP: f32 = 3.0;

/// How bright a border is at a distance from the cursor, from 0 to 1.
pub fn falloff(far: f32) -> f32 {
    let t = (far / REACH).clamp(0.0, 1.0);
    (1.0 - t) / (1.0 + SHARP * t)
}

/// The color of a level: bullets and cuts, and the borders next to the cursor.
pub fn color(level: Level) -> (Color32, Color32) {
    match level {
        Level::Box => (BLUE, BLUE_LINE),
        Level::Pane => (MINT, MINT_LINE),
        Level::Slot => (PURPLE, PURPLE_LINE),
    }
}

const RED: Color32 = rgb(255, 92, 92);
const SLOT: Color32 = rgb(27, 31, 40);
const LINE: Color32 = rgb(58, 64, 80);

/// The active pane's border is lighter than the others' by this much value (HSV, 0 to 1).
pub const ACTIVE: f32 = 0.15;

/// The value of a border that isn't active. Low on a page, where the slots blend into their box.
pub fn quiet(kind: Kind) -> f32 {
    match kind {
        Kind::Menu => 0.21,
        Kind::Page | Kind::IdexBox => 0.17,
        _ => 0.18,
    }
}

/// The neutral color of borders, at a value, as a color picker reads it (egui's own `Hsva` counts linear light).
pub fn neutral(value: f32) -> Color32 {
    let part = |of: f32| (value * of * 255.0).round() as u8;
    rgb(part(0.72), part(0.80), part(1.0))
}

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
    /// On whole pixels, so that thin lines are sharp.
    fn sharp(&self, r: Rect) -> egui::Rect {
        let r = self.r(r);
        egui::Rect::from_min_max(r.min.round(), r.max.round())
    }
    fn to(&self, (x, y): (f32, f32)) -> Pos2 {
        self.at + vec2(x, y) * self.k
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

/// The outline of a bullet: a square whose two corners on the round side are as round as can be, and the other two a
/// little. The flat side lies along the edge that it belongs to.
fn bullet_shape(r: egui::Rect, points: Edge) -> Vec<Pos2> {
    let half = r.width() / 2.0;
    let (large, small) = (half, r.width() * 0.07);
    let mut out = vec![];
    // Drawn pointing up, and then turned.
    for (x, y, radius, from) in [(half - large, -half + large, large, 270f32), (half - small, half - small, small, 0.0), (-half + small, half - small, small, 90.0), (-half + large, -half + large, large, 180.0)] {
        for n in 0..=10 {
            let a = (from + n as f32 * 9.0).to_radians();
            out.push(vec2(x + radius * a.cos(), y + radius * a.sin()));
        }
    }
    out.into_iter().map(|q| r.center() + match points {
        Edge::Top => q,
        Edge::Right => vec2(-q.y, q.x),
        Edge::Bottom => -q,
        Edge::Left => vec2(q.y, -q.x),
    }).collect()
}

/// The sign on a bullet: how long and wide its lines are, how large the dots of a ÷, and how far they are from its middle.
/// All of them even, so that the sign is the same to all sides of the middle, which lies between two pixels.
pub const SIGN: (f32, f32) = (10.0, 2.0);
pub const DOT: (f32, f32) = (2.0, 4.0);

/// A bullet, or a circle if that is what it is. On it a plus, or a ÷ if something gets smaller: at the left and right with
/// its line upright, as the edge there is.
fn bullet(p: &Painter, v: View, s: &Surface, h: &Handle, hot: bool) {
    let Grip::Bullet { of, side } = h.grip else { return };
    let (points, c) = ((!h.round).then_some(h.points), color(level(s.kind, of)).0);
    // On whole pixels of the screen, however many of them a point has.
    let dots = p.pixels_per_point();
    let even = |size: f32| 2.0 * (size * dots / 2.0).round().max(1.0) / dots;
    let (m, whole) = (v.r(h.rect).center(), |a: f32| (a * dots).round() / dots);
    let m = pos2(whole(m.x), whole(m.y));
    let part = |at: Pos2, w: f32, h: f32| egui::Rect::from_center_size(at, vec2(even(w), even(h)));
    let r = part(m, BULLET, BULLET);
    // A dark rim, so that it stands out from whatever it covers. The one under the mouse has a white one. None gets larger,
    // since others can be right beside it.
    for (r, c) in [(r.expand(1.0), if hot { Color32::WHITE } else { BACK.gamma_multiply(0.85) }), (r, c)] {
        match points {
            Some(points) => p.add(Shape::convex_polygon(bullet_shape(r, points), c, Stroke::NONE)),
            None => p.circle_filled(r.center(), r.width() / 2.0, c),
        };
    }
    // Filled, not drawn as lines: egui moves those by half a pixel, each to its own side.
    let (long, wide) = SIGN;
    let fill = |r: egui::Rect| { p.rect_filled(r, 0.0, BACK); };
    if side.is_side() || !h.squeezes {
        fill(part(m, wide, long));
    }
    if !side.is_side() || !h.squeezes {
        fill(part(m, long, wide));
    }
    if h.squeezes {
        let far = whole(DOT.1);
        for far in [-far, far] {
            fill(part(m + if side.is_side() { vec2(far, 0.0) } else { vec2(0.0, far) }, DOT.0, DOT.0));
        }
    }
}

/// The level of what an edge lies between.
fn edge_level(at: At, s: &Surface) -> Level {
    match at {
        At::Groups if s.kind.rules().groups == Groups::Boxes => Level::Box,
        At::Groups => Level::Pane,
        At::Group(_) if s.kind.rules().lines => Level::Pane,
        _ => Level::Slot,
    }
}

fn border(p: &Painter, r: egui::Rect, round: f32, value: f32) {
    p.rect_stroke(r, round, Stroke::new(1.0, neutral(value)), StrokeKind::Inside);
}

/// The part of a border next to the cursor, fading away with the distance. `inset` keeps two borders at the same place
/// apart.
fn glow(p: &Painter, r: egui::Rect, inset: f32, mouse: Pos2, c: Color32) {
    const WIDE: f32 = 2.0;
    let r = r.shrink(inset);
    let mut mesh = egui::Mesh::default();
    for side in Edge::ALL {
        let along_y = side.is_side();
        let (from, to, at) = if along_y { (r.min.y, r.max.y, mouse.y) } else { (r.min.x, r.max.x, mouse.x) };
        let mut n = (at - REACH).max(from).floor();
        let end = (at + REACH).min(to);
        while n < end {
            let next = (n + 1.0).min(to);
            // Across the line, from its outer side to its inner one.
            let (outer, inner) = match side {
                Edge::Left => (r.min.x, r.min.x + WIDE),
                Edge::Right => (r.max.x, r.max.x - WIDE),
                Edge::Top => (r.min.y, r.min.y + WIDE),
                Edge::Bottom => (r.max.y, r.max.y - WIDE),
            };
            let first = mesh.vertices.len() as u32;
            for (along, across) in [(n.max(from), outer), (n.max(from), inner), (next, inner), (next, outer)] {
                let q = if along_y { pos2(across, along) } else { pos2(along, across) };
                let middle = if along_y { pos2((outer + inner) / 2.0, along) } else { pos2(along, (outer + inner) / 2.0) };
                // Up to one pixel away it is right at the cursor.
                mesh.colored_vertex(q, c.gamma_multiply(falloff(middle.distance(mouse) - 1.0)));
            }
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first, first + 2, first + 3);
            n += 1.0;
        }
    }
    p.add(Shape::mesh(mesh));
}

/// The heading of a box: its number, which says its parent and its place under it, its title, and at the right its
/// place in the reading order and its level.
fn heading(p: &Painter, r: egui::Rect, number: &str, place: usize, title: &str, level: usize, hovered: bool) {
    let p = p.with_clip_rect(r.shrink2(vec2(6.0, 0.0)).intersect(p.clip_rect()));
    let size = [17.0, 15.0, 13.5, 12.5][(level - 1).min(3)];
    let mid = r.center().y + 1.0;
    let n = p.text(pos2(r.min.x + 10.0, mid), Align2::LEFT_CENTER, number, FontId::proportional(size), rgb(120, 170, 158));
    // The arrows that change the level take the place at the right.
    let says = if r.width() > 300.0 { format!("no. {place}, level {level}") } else if r.width() > 150.0 { format!("level {level}") } else { String::new() };
    let mut right = r.max.x - 10.0;
    if hovered {
        right -= 42.0;
    } else if !says.is_empty() {
        right = p.text(pos2(right, mid), Align2::RIGHT_CENTER, says, FontId::proportional(11.5), rgb(96, 103, 118)).min.x - 8.0;
    }
    let (text, c) = if title.is_empty() { ("New box", DIM.gamma_multiply(0.7)) } else { (title, TEXT) };
    let clip = egui::Rect::from_min_max(pos2(n.max.x + 8.0, r.min.y), pos2(right.max(n.max.x + 8.0), r.max.y));
    p.with_clip_rect(clip.intersect(p.clip_rect())).text(pos2(clip.min.x, mid), Align2::LEFT_CENTER, text, FontId::proportional(size), c);
}

/// The surface itself, with the border of the active pane or app area lighter than the others.
pub fn surface(p: &Painter, v: View, s: &Surface, placed: &Placed, near: Option<&Near>, active: Option<Focus>) {
    let pen = Pen { p, k: v.k };
    let rules = s.kind.rules();
    let round = if s.kind == Kind::Menu { 0.0 } else { 3.0 };
    let value = |active: bool| quiet(s.kind) + if active { ACTIVE } else { 0.0 };
    match rules.groups {
        Groups::Boxes => {
            let numbers = s.numbers();
            for (g, r) in &placed.groups {
                let group = &s.group[g];
                let r = v.sharp(*r);
                p.rect_filled(r, 6.0, rgb(20, 23, 30));
                border(p, r, 6.0, 0.24);
                let head = egui::Rect::from_min_size(r.min, vec2(r.width(), rules.bar * v.k));
                let n = numbers.iter().position(|n| n.0 == *g).unwrap();
                let hovered = near.is_some_and(|n| head.contains(v.to((n.x, n.y))));
                heading(p, head, &numbers[n].1, n + 1, &group.title, group.level, hovered);
            }
        }
        Groups::One => pen.fill(v.r(Rect::new(0.0, 0.0, s.w, s.h)), 0.0, if s.kind == Kind::Menu { rgb(11, 13, 18) } else { rgb(20, 23, 30) }),
        Groups::Apps => {
            pen.fill(v.r(Rect::new(0.0, 0.0, s.w, s.h)), 0.0, BACK);
            for (g, r) in &placed.groups {
                let b = v.r(Rect::new(r.x, r.y, r.w, BAR));
                pen.fill(b, 0.0, rgb(15, 58, 48));
                let title = &s.group[g].title;
                let t = egui::Rect::from_min_size(b.min + vec2(24.0, 3.0) * v.k, vec2(86.0, BAR - 3.0) * v.k);
                let n = crate::tmec::APPS.iter().position(|a| a == title).unwrap_or(0);
                pen.fill(t, 4.0, [rgb(116, 86, 50), rgb(92, 70, 140), rgb(52, 100, 130), rgb(60, 110, 70)][n]);
                pen.text(t.center(), Align2::CENTER_CENTER, 12.0, TEXT, title);
            }
        }
    }
    if s.kind == Kind::Menu {
        // The lines between the slots of a pane; between panes, the background shows.
        for (_, r) in &placed.panes {
            pen.fill(v.r(*r), 0.0, neutral(quiet(s.kind)));
        }
    }
    for (id, r) in &placed.slots {
        let r = v.r(*r);
        match &s.slot[id].holds {
            Holds::Nothing => pen.fill(r, round, SLOT),
            Holds::Content(c) => {
                // On a page, what is in a slot blends into its box.
                if rules.groups != Groups::Boxes {
                    pen.fill(r, round, rgb(24, 28, 36));
                }
                content(&Pen { p: &p.with_clip_rect(r.intersect(p.clip_rect())), k: v.k }, s.kind, r, c, s.slot[id].look as usize);
            }
        }
    }
    if rules.lines {
        for (_, r) in &placed.panes {
            border(p, v.sharp(*r), round, value(false));
        }
        // Last, so that no other border lies on it.
        if let Some((pane, r)) = active.and_then(|n| placed.panes.iter().find(|q| q.0 == n.pane)) {
            if s.kind != Kind::Menu {
                // Where its slots end, which nothing shows while they blend into their box.
                for l in placed.lines.iter().filter(|l| l.at == At::Line(*pane)) {
                    let (x, y) = l.rect.center();
                    let thin = if l.axis == Axis::Vertical { Rect::new(x, l.rect.y + 6.0, 1.0, l.rect.h - 12.0) } else { Rect::new(l.rect.x + 6.0, y, l.rect.w - 12.0, 1.0) };
                    p.rect_filled(v.sharp(thin), 0.0, neutral(quiet(s.kind) + ACTIVE / 2.0));
                }
            }
            border(p, v.sharp(*r), round, value(true));
        }
    } else {
        for (g, r) in &placed.groups {
            border(p, v.sharp(*r), 0.0, value(active.is_some_and(|n| n.group == *g)));
        }
    }
}

/// Where something is divided: a line from side to side.
fn cut_line(p: &Painter, new: egui::Rect, side: Edge, c: Color32) {
    let ends = match side {
        Edge::Left => [new.right_top(), new.right_bottom()],
        Edge::Right => [new.left_top(), new.left_bottom()],
        Edge::Top => [new.left_bottom(), new.right_bottom()],
        Edge::Bottom => [new.left_top(), new.right_top()],
    };
    p.line_segment(ends, Stroke::new(2.5, c));
}

/// The outer border that is being dragged. On a page, that of all boxes of the last row.
fn mark_border(p: &Painter, v: View, s: &Surface, placed: &Placed, sides: [Option<Edge>; 2]) {
    let boxes = s.kind.rules().groups == Groups::Boxes;
    let all: Vec<Rect> = if boxes { placed.groups.iter().map(|g| g.1).filter(|r| r.bottom() > s.h - 0.5).collect() } else { vec![Rect::new(0.0, 0.0, s.w, s.h)] };
    let c = if boxes { BLUE_LINE } else { MINT_LINE };
    for r in all {
        let r = v.sharp(r);
        for side in sides.into_iter().flatten() {
            p.line_segment(match side {
                Edge::Left => [r.left_top(), r.left_bottom()],
                Edge::Right => [r.right_top(), r.right_bottom()],
                Edge::Top => [r.left_top(), r.right_top()],
                Edge::Bottom => [r.left_bottom(), r.right_bottom()],
            }, Stroke::new(3.0, c));
        }
    }
}

/// The edge that is being dragged.
fn mark(p: &Painter, v: View, l: &Line, s: &Surface) {
    let c = color(edge_level(l.at, s)).1;
    let r = v.r(l.rect);
    let thin = |wide: f32| (3.0 - wide) / 2.0;
    let r = if l.axis == Axis::Vertical { r.expand2(vec2(thin(r.width()), 0.0)) } else { r.expand2(vec2(0.0, thin(r.height()))) };
    p.rect_filled(r, 1.0, c);
}

/// The bullets and handles that show, and what is being done.
pub fn doing(p: &Painter, v: View, s: &Surface, placed: &Placed, hand: &Hand, mouse: (f32, f32), ctrl: bool) {
    match &hand.held {
        Some(Held::Bullet { moved: true, .. } | Held::Cut { .. }) => {
            if let Some(cut) = hand.cut(s, placed, mouse.0, mouse.1, ctrl) {
                divide(p, v, s, placed, &cut, mouse);
            }
            if let Some(h) = hand.dragged(s, placed, mouse.0, mouse.1, ctrl) {
                bullet(p, v, s, &h, true);
            }
            return;
        }
        Some(Held::Border { sides, .. }) => return mark_border(p, v, s, placed, [sides.0, sides.1]),
        Some(Held::Line { line, .. }) => {
            if let Some(l) = placed.lines.iter().find(|l| l.at == line.at && l.path == line.path && l.index == line.index) {
                mark(p, v, l, s);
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
        if let Some((r, l)) = hot.and_then(|n| menu.entries[n].on) {
            p.rect_stroke(v.r(r), 2.0, Stroke::new(1.5, color(l).0), StrokeKind::Inside);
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
        if let Some((n, says)) = hot.and_then(|n| Some((n, menu.entries[n].says?))) {
            let r = v.r(menu.rect(n));
            // Beside the menu, so that no other entry is under it.
            let half = p.layout_no_wrap(says.into(), FontId::proportional(12.0), DIM).size().x / 2.0 + 14.0;
            let right = r.max.x + half;
            label(p, pos2(if right + half < p.clip_rect().max.x { right } else { r.min.x - half }, r.center().y), says);
        }
        return;
    }
    // The borders by the mouse, each if it is close enough: that of the box or app area, inside of it that of the pane,
    // and inside of that the one of the slot or inner area.
    if let Some(near) = hand.near.filter(|n| s.has(Target::Slot(n.on.slot)) && s.has(Target::Pane(n.on.pane)) && s.has(Target::Group(n.on.group))) {
        let rules = s.kind.rules();
        let at = v.to(mouse);
        let mut inset = 0.0;
        if rules.groups != Groups::One {
            glow(p, v.sharp(placed.group(near.on.group)), inset, at, color(level(s.kind, Target::Group(0))).1);
            inset += 2.0;
        }
        if rules.lines {
            glow(p, v.sharp(placed.pane(near.on.pane)), inset, at, MINT_LINE);
            inset += 2.0;
        }
        glow(p, v.sharp(placed.slot(near.on.slot)), inset.max(3.0), at, PURPLE_LINE);
    }
    let all = hand.shows(s, placed, v.k);
    let over = pick(&all, mouse.0, mouse.1);
    if let Some(n) = over {
        preview(p, v, s, placed, &all[n]);
    }
    // The one under the mouse last.
    for (n, h) in all.iter().enumerate().rev().filter(|x| over != Some(x.0)).chain(over.map(|n| (n, &all[n]))) {
        let r = v.r(h.rect);
        let hot = over == Some(n);
        match &h.grip {
            Grip::Bullet { .. } => bullet(p, v, s, h, hot),
            Grip::More { .. } => {
                for x in [-5.0, 0.0, 5.0] {
                    p.circle_filled(r.center() + vec2(x, 0.0), if hot { 2.0 } else { 1.5 }, if hot { TEXT } else { DIM });
                }
            }
            Grip::Offer { with, .. } => {
                p.rect(r, 4.0, if hot { rgb(70, 78, 100) } else { rgb(40, 46, 60) }, Stroke::new(1.0, LINE), StrokeKind::Inside);
                icon(p, r, with, TEXT);
            }
            Grip::Level { deeper, .. } => {
                let (c, d) = (r.center(), if *deeper { 2.5 } else { -2.5 });
                p.add(Shape::line(vec![c + vec2(-d, -5.5), c + vec2(d, 0.0), c + vec2(-d, 5.5)], Stroke::new(2.0, if hot { BLUE } else { DIM })));
            }
            Grip::Line(_) | Grip::Border { .. } => {}
        }
    }
}

/// The cut of a bullet that is dragged, or from the menu of an edge.
fn divide(p: &Painter, v: View, s: &Surface, placed: &Placed, cut: &Cut, mouse: (f32, f32)) {
    let r = v.r(cut.of.rect(placed));
    let Some((_, new)) = &cut.to else {
        p.rect_stroke(r, 2.0, Stroke::new(1.0, DIM.gamma_multiply(0.6)), StrokeKind::Inside);
        return label(p, v.to(mouse) + vec2(0.0, 32.0), "Too small to split");
    };
    cut_line(p, v.r(*new), cut.side, color(new_level(s, cut.of, cut.side)).0);
}

/// The level of what comes. Across its row or column, a slot takes its pane apart, so that is a pane.
pub fn new_level(s: &Surface, of: Target, side: Edge) -> Level {
    if divides_pane(s, of, side) { Level::Pane } else { level(s.kind, of) }
}

fn label(p: &Painter, at: Pos2, s: &str) {
    let g = p.layout_no_wrap(s.to_string(), FontId::proportional(12.0), BACK);
    let b = egui::Rect::from_center_size(at, g.size() + vec2(12.0, 4.0));
    // All of it in sight, from left to right.
    let room = p.clip_rect().shrink(4.0);
    let b = b.translate(vec2((room.min.x - b.min.x).max(0.0) - (b.max.x - room.max.x).max(0.0), 0.0));
    p.rect_filled(b, 4.0, rgb(255, 214, 120));
    p.galley(b.min + vec2(6.0, 2.0), g, BACK);
}

/// Where the new slot, pane or box will be, before the click: a line along all of the edge at which it comes. With vkc0
/// held it is as long as the side that the bullet is at, and otherwise as long as it can be.
fn preview(p: &Painter, v: View, s: &Surface, placed: &Placed, h: &Handle) {
    let under = v.r(h.rect).center_bottom() + vec2(0.0, 13.0);
    match &h.grip {
        Grip::Bullet { of, side } => {
            let r = with_span(of.rect(placed), turned(side.split_axis()), h.edge);
            let q = v.r(r);
            let bar = match side {
                Edge::Left => egui::Rect::from_min_max(q.min - vec2(1.5, 0.0), q.left_bottom() + vec2(1.5, 0.0)),
                Edge::Right => egui::Rect::from_min_max(q.right_top() - vec2(1.5, 0.0), q.max + vec2(1.5, 0.0)),
                Edge::Top => egui::Rect::from_min_max(q.min - vec2(0.0, 1.5), q.right_top() + vec2(0.0, 1.5)),
                Edge::Bottom => egui::Rect::from_min_max(q.left_bottom() - vec2(0.0, 1.5), q.max + vec2(0.0, 1.5)),
            };
            p.rect_filled(bar, 1.0, color(new_level(s, *of, *side)).0);
        }
        Grip::Offer { with, .. } => label(p, under, with),
        Grip::Level { group, deeper } => {
            let order = s.numbers();
            let n = order.iter().position(|g| g.0 == *group).unwrap();
            // Its next parent: the nearest box before it that is on its present level, or its parent's parent.
            let level = s.group[group].level;
            let new = if *deeper { order[..n].iter().rev().find(|g| s.group[&g.0].level == level).map(|g| &g.1) } else { s.parent(*group).and_then(|g| s.parent(g)).and_then(|g| order.iter().find(|o| o.0 == g)).map(|g| &g.1) };
            label(p, under, &new.map_or("to the top level".into(), |g| format!("under {g}")));
        }
        _ => {}
    }
}

pub fn arrow(p: &Painter, at: Pos2) {
    let q = |x: f32, y: f32| at + vec2(x, y);
    let line = vec![q(0.0, 0.0), q(0.0, 20.0), q(4.6, 15.5), q(7.8, 23.0), q(10.9, 21.7), q(7.7, 14.4), q(14.0, 14.4)];
    p.add(Shape::closed_line(line.clone(), Stroke::new(3.0, Color32::BLACK)));
    p.add(Shape::convex_polygon(vec![line[0], line[1], line[2], line[5], line[6]], Color32::WHITE, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![line[2], line[3], line[4], line[5]], Color32::WHITE, Stroke::NONE));
}
