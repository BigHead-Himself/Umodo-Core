//! How tiling looks: the bullets, the edges that light up by the cursor, the line where something is divided, and the menu
//! of an edge. What is tiled draws itself; this goes on top of it. Blue is for boxes, mint for panes and app areas, purple
//! for slots and inner areas. Nothing is bright all around: borders light up near the cursor only.

use crate::theme::{Theme, mix};
use crate::{icons, pop};
use egui::{Vec2, Align2, Color32, Painter, Pos2, Shape, Stroke, StrokeKind, pos2, vec2};
use tmec::grips::{BULLET, Cut, Does, Grip, Hand, Handle, Held, Level, divides_pane, level, pick};
use tmec::{At, Axis, Edge, Groups, Line, Placed, Rect, Surface, Target, turned, with_span};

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

/// The color of a level, for bullets and cuts, and a darker one for borders.
pub fn color(t: &Theme, level: Level) -> (Color32, Color32) {
    match level {
        Level::Box => (t.c.block, t.c.block_line),
        Level::Pane => (t.c.app, t.c.app_line),
        Level::Slot => (t.c.inner, t.c.inner_line),
    }
}

/// The active one's border is lighter than the others' by this much value (HSV, 0 to 1).
pub const ACTIVE: f32 = 0.15;

/// The neutral color of borders, at a value from 0 to 1.
pub fn neutral(t: &Theme, value: f32) -> Color32 {
    if !t.dark {
        // On light grounds, the same distance from them.
        return mix(t.c.bg, t.c.text, value * 0.9);
    }
    let part = |of: f32| (value * of * 255.0).round() as u8;
    Color32::from_rgb(part(0.72), part(0.80), part(1.0))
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

/// A bullet at any angle, for what is tiled around a circle: a circle for slots, and with a flat side along the edge that
/// it belongs to for the others, which points to `out`.
pub fn turned_bullet(p: &Painter, t: &Theme, at: Pos2, l: Level, out: Option<Vec2>, hot: bool) {
    let c = color(t, l).0;
    let dots = p.pixels_per_point();
    let whole = |a: f32| (a * dots).round() / dots;
    let at = pos2(whole(at.x), whole(at.y));
    for (grow, c) in [(1.0, if hot { Color32::WHITE } else { t.c.bg.gamma_multiply(0.85) }), (0.0, c)] {
        let r = egui::Rect::from_center_size(at, Vec2::splat(BULLET + grow * 2.0));
        match out {
            Some(o) => {
                let a = o.angle() + std::f32::consts::FRAC_PI_2;
                let turn = egui::emath::Rot2::from_angle(a);
                p.add(Shape::convex_polygon(bullet_shape(r, Edge::Top).into_iter().map(|q| at + turn * (q - at)).collect(), c, Stroke::NONE));
            }
            None => { p.circle_filled(at, r.width() / 2.0, c); }
        }
    }
    let (long, wide) = SIGN;
    let even = |size: f32| 2.0 * (size * dots / 2.0).round().max(1.0) / dots;
    for (w, h) in [(long, wide), (wide, long)] {
        p.rect_filled(egui::Rect::from_center_size(at, vec2(even(w), even(h))), 0.0, t.c.ink);
    }
}

/// The sign on a bullet: how long and wide its lines are, how large the dots of a ÷, and how far they are from its middle.
/// All of them even, so that the sign is the same to all sides of the middle, which lies between two pixels.
pub const SIGN: (f32, f32) = (10.0, 2.0);
pub const DOT: (f32, f32) = (2.0, 4.0);

/// A bullet, or a circle if that is what it is. On it a plus, or a ÷ if something gets smaller: at the left and right with
/// its line upright, as the edge there is.
pub fn bullet(p: &Painter, t: &Theme, v: View, s: &Surface, h: &Handle, hot: bool) {
    let Grip::Bullet { of, side } = h.grip else { return };
    let (points, c) = ((!h.round).then_some(h.points), color(t, level(s.kind, of)).0);
    // On whole pixels of the screen, however many of them a point has.
    let dots = p.pixels_per_point();
    let even = |size: f32| 2.0 * (size * dots / 2.0).round().max(1.0) / dots;
    let (m, whole) = (v.r(h.rect).center(), |a: f32| (a * dots).round() / dots);
    let m = pos2(whole(m.x), whole(m.y));
    let part = |at: Pos2, w: f32, h: f32| egui::Rect::from_center_size(at, vec2(even(w), even(h)));
    let r = part(m, BULLET, BULLET);
    // A dark rim, so that it stands out from whatever it covers. The one under the mouse has a white one. None gets larger,
    // since others can be right beside it.
    for (r, c) in [(r.expand(1.0), if hot { Color32::WHITE } else { t.c.bg.gamma_multiply(0.85) }), (r, c)] {
        match points {
            Some(points) => p.add(Shape::convex_polygon(bullet_shape(r, points), c, Stroke::NONE)),
            None => p.circle_filled(r.center(), r.width() / 2.0, c),
        };
    }
    // Filled, not drawn as lines: egui moves those by half a pixel, each to its own side.
    let (long, wide) = SIGN;
    let fill = |r: egui::Rect| { p.rect_filled(r, 0.0, t.c.ink); };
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

/// The part of a border next to the cursor, fading away with the distance. `inset` keeps two borders at the same place
/// apart.
pub fn glow(p: &Painter, r: egui::Rect, inset: f32, mouse: Pos2, c: Color32) {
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

/// Where something is divided: a line from side to side.
pub fn cut_line(p: &Painter, new: egui::Rect, side: Edge, c: Color32) {
    let ends = match side {
        Edge::Left => [new.right_top(), new.right_bottom()],
        Edge::Right => [new.left_top(), new.left_bottom()],
        Edge::Top => [new.left_bottom(), new.right_bottom()],
        Edge::Bottom => [new.left_top(), new.right_top()],
    };
    p.line_segment(ends, Stroke::new(2.5, c));
}

/// The outer border that is being dragged. On a page, that of all boxes of the last row.
fn mark_border(p: &Painter, t: &Theme, v: View, s: &Surface, placed: &Placed, sides: [Option<Edge>; 2]) {
    let boxes = s.kind.rules().groups == Groups::Boxes;
    let all: Vec<Rect> = if boxes { placed.groups.iter().map(|g| g.1).filter(|r| r.bottom() > s.h - 0.5).collect() } else { vec![Rect::new(0.0, 0.0, s.w, s.h)] };
    let c = if boxes { t.c.block_line } else { t.c.app_line };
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
fn mark(p: &Painter, t: &Theme, v: View, l: &Line, s: &Surface) {
    let c = color(t, edge_level(l.at, s)).1;
    let r = v.r(l.rect);
    let thin = |wide: f32| (3.0 - wide) / 2.0;
    let r = if l.axis == Axis::Vertical { r.expand2(vec2(thin(r.width()), 0.0)) } else { r.expand2(vec2(0.0, thin(r.height()))) };
    p.rect_filled(r, 1.0, c);
}

/// The bullets and handles that show, and what is being done.
pub fn doing(p: &Painter, t: &Theme, v: View, s: &Surface, placed: &Placed, hand: &Hand, mouse: (f32, f32), ctrl: bool) {
    match &hand.held {
        Some(Held::Bullet { moved: true, .. } | Held::Cut { .. }) => {
            if let Some(cut) = hand.cut(s, placed, mouse.0, mouse.1, ctrl) {
                divide(p, t, v, s, placed, &cut, mouse);
            }
            if let Some(h) = hand.dragged(s, placed, mouse.0, mouse.1, ctrl) {
                bullet(p, t, v, s, &h, true);
            }
            return;
        }
        Some(Held::Border { sides, .. }) => return mark_border(p, t, v, s, placed, [sides.0, sides.1]),
        Some(Held::Line { line, .. }) => {
            if let Some(l) = placed.lines.iter().find(|l| l.at == line.at && l.path == line.path && l.index == line.index) {
                mark(p, t, v, l, s);
            }
            return;
        }
        _ => {}
    }
    if let Some(menu) = &hand.menu {
        let hot = menu.over(mouse.0, mouse.1);
        if let Some(r) = hot.and_then(|n| menu.entries[n].goes) {
            p.rect_filled(v.r(r), 2.0, t.c.danger.gamma_multiply(0.25));
            p.rect_stroke(v.r(r), 2.0, Stroke::new(1.5, t.c.danger), StrokeKind::Inside);
        }
        if let Some((r, l)) = hot.and_then(|n| menu.entries[n].on) {
            p.rect_stroke(v.r(r), 2.0, Stroke::new(1.5, color(t, l).0), StrokeKind::Inside);
        }
        let all = v.r(menu.rect(0)).union(v.r(menu.rect(menu.entries.len() - 1)));
        p.add(pop::frame(t).paint(all.expand(1.0)));
        for (n, e) in menu.entries.iter().enumerate() {
            let r = v.r(menu.rect(n));
            let works = !matches!(e.does, Does::Nothing);
            if hot == Some(n) && works {
                p.rect_filled(r, 3.0, t.c.inner.gamma_multiply(0.35));
            }
            p.text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, e.name, t.font(), if works { t.c.text } else { t.c.muted.gamma_multiply(0.5) });
        }
        if let Some((n, says)) = hot.and_then(|n| Some((n, menu.entries[n].says?))) {
            let r = v.r(menu.rect(n));
            // Beside the menu, so that no other entry is under it.
            let half = p.layout_no_wrap(says.into(), t.font(), t.c.muted).size().x / 2.0 + 14.0;
            let right = r.max.x + half;
            label(p, t, pos2(if right + half < p.clip_rect().max.x { right } else { r.min.x - half }, r.center().y), says);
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
            glow(p, v.sharp(placed.group(near.on.group)), inset, at, color(t, level(s.kind, Target::Group(0))).1);
            inset += 2.0;
        }
        if rules.lines {
            glow(p, v.sharp(placed.pane(near.on.pane)), inset, at, t.c.app_line);
            inset += 2.0;
        }
        glow(p, v.sharp(placed.slot(near.on.slot)), inset.max(3.0), at, t.c.inner_line);
    }
    let all = hand.shows(s, placed, v.k);
    let over = pick(&all, mouse.0, mouse.1);
    if let Some(n) = over {
        preview(p, t, v, s, placed, &all[n]);
    }
    // The one under the mouse last.
    for (n, h) in all.iter().enumerate().rev().filter(|x| over != Some(x.0)).chain(over.map(|n| (n, &all[n]))) {
        let r = v.r(h.rect);
        let hot = over == Some(n);
        match &h.grip {
            Grip::Bullet { .. } => bullet(p, t, v, s, h, hot),
            Grip::More { .. } => {
                for x in [-5.0, 0.0, 5.0] {
                    p.circle_filled(r.center() + vec2(x, 0.0), if hot { 2.0 } else { 1.5 }, if hot { t.c.text } else { t.c.muted });
                }
            }
            Grip::Offer { with, .. } => {
                p.rect(r, t.round(), if hot { t.c.hover } else { t.c.raised_2 }, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
                icons::paint(p, r.center(), offer_icon(with), 15.0, t.c.text);
            }
            Grip::Level { deeper, .. } => {
                let (c, d) = (r.center(), if *deeper { 2.5 } else { -2.5 });
                p.add(Shape::line(vec![c + vec2(-d, -5.5), c + vec2(d, 0.0), c + vec2(-d, 5.5)], Stroke::new(2.0, if hot { t.c.block } else { t.c.muted })));
            }
            Grip::Line(_) | Grip::Border { .. } => {}
        }
    }
}

/// The cut of a bullet that is dragged, or from the menu of an edge.
fn divide(p: &Painter, t: &Theme, v: View, s: &Surface, placed: &Placed, cut: &Cut, mouse: (f32, f32)) {
    let r = v.r(cut.of.rect(placed));
    let Some((_, new)) = &cut.to else {
        p.rect_stroke(r, 2.0, Stroke::new(1.0, t.c.muted.gamma_multiply(0.6)), StrokeKind::Inside);
        return label(p, t, v.to(mouse) + vec2(0.0, 32.0), "Too small to split");
    };
    cut_line(p, v.r(*new), cut.side, color(t, new_level(s, cut.of, cut.side)).0);
}

/// The level of what comes. Across its row or column, a slot takes its pane apart, so that is a pane.
pub fn new_level(s: &Surface, of: Target, side: Edge) -> Level {
    if divides_pane(s, of, side) { Level::Pane } else { level(s.kind, of) }
}

pub fn label(p: &Painter, t: &Theme, at: Pos2, s: &str) {
    let g = p.layout_no_wrap(s.to_string(), t.font(), t.c.ink);
    let b = egui::Rect::from_center_size(at, g.size() + vec2(12.0, 4.0));
    // All of it in sight, from left to right.
    let room = p.clip_rect().shrink(4.0);
    let b = b.translate(vec2((room.min.x - b.min.x).max(0.0) - (b.max.x - room.max.x).max(0.0), 0.0));
    p.rect_filled(b, 4.0, t.c.star);
    p.galley(b.min + vec2(6.0, 2.0), g, t.c.ink);
}

/// Where the new slot, pane or box will be, before the click: a line along all of the edge at which it comes. With vkc0
/// held it is as long as the side that the bullet is at, and otherwise as long as it can be.
fn preview(p: &Painter, t: &Theme, v: View, s: &Surface, placed: &Placed, h: &Handle) {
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
            p.rect_filled(bar, 1.0, color(t, new_level(s, *of, *side)).0);
        }
        Grip::Offer { with, .. } => label(p, t, under, with),
        Grip::Level { group, deeper } => {
            let order = s.numbers();
            let n = order.iter().position(|g| g.0 == *group).unwrap();
            // Its next parent: the nearest box before it that is on its present level, or its parent's parent.
            let level = s.group[group].level;
            let new = if *deeper { order[..n].iter().rev().find(|g| s.group[&g.0].level == level).map(|g| &g.1) } else { s.parent(*group).and_then(|g| s.parent(g)).and_then(|g| order.iter().find(|o| o.0 == g)).map(|g| &g.1) };
            label(p, t, under, &new.map_or("to the top level".into(), |g| format!("under {g}")));
        }
        _ => {}
    }
}

/// The icon of something that an empty slot can be filled with.
pub fn offer_icon(what: &str) -> &'static str {
    match what {
        "text" => "text",
        "table" => "table",
        "picture" | "Viewer" => "image",
        "file" => "file",
        "drawing" => "pencil",
        "code" => "code",
        "inner area" => "panels-top-left",
        "app" => "app-window",
        "hotkey" => "keyboard",
        "automenu" => "list",
        "category" => "bookmark",
        "Contents" => "layout-grid",
        "Page" => "file-text",
        "Canvas" => "waypoints",
        _ => "plus",
    }
}
