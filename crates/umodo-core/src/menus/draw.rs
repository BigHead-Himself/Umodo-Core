//! Draws menus of all four types: in their own windows, and in the preview of the app Menus.

use egui::epaint::{PathShape, TextShape};
use egui::{Color32, Pos2, Rect, Sense, Shape as Drawing, Stroke, Ui, Vec2, pos2, vec2};
use metalcore::files::{self, Behind, part_of};
use metalcore::widgets::Tips;
use metalcore::{Theme, icons, th, theme};
use serde_json::{Map, Value};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use umodo_formats::types::menu::{Align, Band, Menu, MenuType};
use umodo_formats::types::metal::{Control, Part, Sizes};

/// The outline of a slot in a radial menu.
#[derive(Clone, Debug)]
pub enum Shape {
    Circle { c: Pos2, r: f32 },
    /// Between two circles and two angles; 0 is at the right, clockwise.
    Sector { c: Pos2, r: [f32; 2], a: [f32; 2] },
    /// Along a direction from the center, and so far to the side of it.
    Strip { c: Pos2, a: f32, r: [f32; 2], side: [f32; 2] },
    /// Straight, but its inner edge goes around the center.
    Step { r: Rect, inner: [f32; 2], left: bool },
}

pub fn polar(c: Pos2, r: f32, a: f32) -> Pos2 {
    c + vec2(a.cos(), a.sin()) * r
}

impl Shape {
    pub fn has(&self, p: Pos2) -> bool {
        match self {
            Shape::Circle { c, r } => c.distance(p) <= *r,
            Shape::Sector { c, r, a } => {
                let d = p - *c;
                let x = (d.y.atan2(d.x) - a[0]).rem_euclid(TAU);
                (r[0]..=r[1]).contains(&d.length()) && x <= a[1] - a[0]
            }
            Shape::Strip { c, a, r, side } => {
                let d = p - *c;
                let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
                (r[0]..=r[1]).contains(&d.dot(u)) && (side[0]..=side[1]).contains(&d.dot(v))
            }
            Shape::Step { r, .. } => r.contains(p),
        }
    }

    /// Whether something lies in its direction, however far out.
    pub fn points_to(&self, p: Pos2) -> bool {
        match self {
            Shape::Circle { .. } => false,
            Shape::Sector { c, r, a } => Shape::Sector { c: *c, r: [r[0], f32::MAX], a: *a }.has(p),
            Shape::Strip { c, a, r, side } => Shape::Strip { c: *c, a: *a, r: [r[0], f32::MAX], side: *side }.has(p),
            Shape::Step { r, left, .. } => r.y_range().contains(p.y) && if *left { p.x <= r.max.x } else { p.x >= r.min.x },
        }
    }

    pub fn outline(&self, inset: f32) -> Vec<Pos2> {
        match self {
            Shape::Circle { c, r } => (0..48).map(|i| polar(*c, r - inset, i as f32 / 48.0 * TAU)).collect(),
            Shape::Sector { c, r, a } => {
                let (ri, ro) = (r[0] + inset, r[1] - inset);
                let n = (((a[1] - a[0]) * ro / 6.0).ceil() as usize).clamp(3, 120);
                // The straight edges stay parallel to their neighbours'.
                let at = |r: f32, t: f32| { let k = (inset / r).min((a[1] - a[0]) / 2.0); polar(*c, r, a[0] + k + (a[1] - a[0] - 2.0 * k) * t) };
                (0..=n).map(|i| at(ro, i as f32 / n as f32)).chain((0..=n).rev().map(|i| at(ri, i as f32 / n as f32))).collect()
            }
            Shape::Strip { c, a, r, side } => {
                let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
                [(r[0] + inset, side[0] + inset), (r[1] - inset, side[0] + inset), (r[1] - inset, side[1] - inset), (r[0] + inset, side[1] - inset)].map(|(x, y)| *c + u * x + v * y).to_vec()
            }
            Shape::Step { r, inner, left } => {
                let q = r.shrink(inset);
                let cut = |k: f32| if *left { r.max.x - k - inset } else { r.min.x + k + inset };
                if *left { vec![q.left_top(), pos2(cut(inner[0]), q.min.y), pos2(cut(inner[1]), q.max.y), q.left_bottom()] } else { vec![pos2(cut(inner[0]), q.min.y), q.right_top(), q.right_bottom(), pos2(cut(inner[1]), q.max.y)] }
            }
        }
    }

    /// Its middle, the room for what is in it, and how far that is turned.
    pub fn room(&self, upright: bool) -> (Pos2, Vec2, f32) {
        match self {
            Shape::Circle { c, r } => (*c, Vec2::splat(r * 1.35), 0.0),
            Shape::Sector { c, r, a } => {
                let m = (r[0] + r[1]) / 2.0;
                let mid = (a[0] + a[1]) / 2.0;
                // What fits between its edges, level.
                let (w, h) = ((a[1] - a[0]).min(PI * 0.9) * m, r[1] - r[0]);
                let k = mid.sin().abs();
                (polar(*c, m, mid), vec2(w * k + h * (1.0 - k), h * k + w * (1.0 - k)).max(vec2(20.0, 16.0)), 0.0)
            }
            Shape::Strip { c, a, r, side } => {
                let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
                let turn = if upright { 0.0 } else if a.cos() < -0.001 { a - PI } else { *a };
                (*c + u * (r[0] + r[1]) / 2.0 + v * (side[0] + side[1]) / 2.0, vec2(r[1] - r[0] - 10.0, side[1] - side[0] - 4.0), turn)
            }
            Shape::Step { r, inner, left } => {
                let cut = inner[0].max(inner[1]);
                let q = if *left { r.with_max_x(r.max.x - cut) } else { r.with_min_x(r.min.x + cut) };
                (q.center(), q.size() - vec2(10.0, 4.0), 0.0)
            }
        }
    }

    fn bounds(&self) -> Rect {
        Rect::from_points(&self.outline(0.0))
    }
}

#[derive(Clone, Debug)]
pub struct Slot {
    pub path: String,
    pub part: Part,
    pub with: Map<String, Value>,
    pub shape: Shape,
    /// The outermost of its band.
    pub last: bool,
}

/// A radial menu that is laid out around its center.
#[derive(Clone, Debug, Default)]
pub struct Radial {
    pub slots: Vec<Slot>,
    pub center: f32,
    pub reach: Rect2,
}

/// How far it reaches from its center: left, top, right, bottom.
pub type Rect2 = [f32; 4];

/// What is in a band, with the words of an automenu put in.
type Filled = Vec<(String, Part, Map<String, Value>)>;

fn is_auto(p: &Part) -> Option<&str> {
    p.text(Control::Auto)
}

fn fill(b: &mut dyn Behind, name: &str, path: &str) -> Filled {
    let (form, does) = b.auto_slot(name);
    b.things(name).iter().enumerate().filter(|x| !files::is_empty(x.1)).map(|(i, t)| {
        let (p, w) = part_of(form.as_ref(), does.as_ref(), t);
        (format!("{path}/auto/{i}"), p, w)
    }).collect()
}

fn text_of(p: &Part) -> &str {
    p.what.as_ref().and_then(|w| w.1.as_str()).filter(|_| !matches!(p.what.as_ref().map(|w| w.0), Some(Control::Checkbox | Control::Switch | Control::Slider | Control::Number))).or(p.more.title.as_deref()).unwrap_or("")
}

fn wide(ui: &Ui, t: &Theme, p: &Part) -> f32 {
    let w = metalcore::widgets::draw::line(ui, text_of(p), t.font(), t.c.text, 260.0).size().x;
    let i = if p.more.icon.is_some() { t.size.text * 1.35 + if w > 0.0 { 6.0 } else { 0.0 } } else { 0.0 };
    (w + i).max(t.row()) + 18.0
}

fn thick(t: &Theme, p: &Part) -> f32 {
    let lines = text_of(p).lines().count().max(1) as f32;
    t.row() + 4.0 + (lines - 1.0) * t.size.text * 1.3 + if p.more.big { 10.0 } else { 0.0 }
}

/// The lengths of the slots of a band that is as long as `all`.
fn shares(ui: &Ui, t: &Theme, l: &Filled, widths: &[f64], fit: bool, all: f32) -> Vec<f32> {
    let n = l.len().max(1);
    let sum: f64 = widths.iter().sum();
    if widths.len() == n && sum > 0.0 {
        return widths.iter().map(|w| all * (w / sum) as f32).collect();
    }
    if fit {
        let w: Vec<f32> = l.iter().map(|p| wide(ui, t, &p.1)).collect();
        let s: f32 = w.iter().sum();
        return w.iter().map(|w| w / s.max(1.0) * all).collect();
    }
    vec![all / n as f32; n]
}

/// Lays out a radial menu around (0, 0).
pub fn lay(ui: &Ui, m: &Menu, b: &mut dyn Behind) -> Radial {
    let t = th(ui);
    let kind = m.r#type.unwrap_or(MenuType::Standard);
    let mut out = Radial::default();
    let has_center = m.center.is_some();
    let rc = m.center_size.map_or(if has_center { 26.0 } else { 20.0 }, |s| s as f32 / 2.0);
    let c = Pos2::ZERO;
    let gap = 4.0;
    out.center = rc;
    if let Some(p) = &m.center {
        out.slots.push(Slot { path: "/center".into(), part: p.clone(), with: Map::new(), shape: Shape::Circle { c, r: rc }, last: true });
    }
    let turn = m.turn.unwrap_or(0.0).to_radians() as f32;
    match kind {
        MenuType::Standard => {}
        MenuType::Wings => {
            for (left, faces, key) in [(true, &m.left, "left"), (false, &m.right, "right")] {
                // Bands of each face: path, slots, widths, whether they fit.
                type Bands = Vec<(Filled, Vec<f64>, bool)>;
                let mut side: Vec<(Bands, Align, Option<f64>)> = vec![];
                for (fi, f) in faces.iter().enumerate() {
                    let mut l: Bands = vec![];
                    for (si, s) in f.steps.iter().enumerate() {
                        let path = format!("/{key}/{fi}/steps/{si}");
                        let (slots, w, fit): (Vec<Part>, Vec<f64>, bool) = match s { Band::Slot(p) => (vec![(**p).clone()], vec![], false), Band::Row(r) => (r.row.clone(), r.widths.clone(), r.sizes == Some(Sizes::Fit)) };
                        if let Some(a) = slots.iter().find_map(is_auto) {
                            let most = f.most.map_or(9, |m| m as usize).max(1);
                            for x in fill(b, a, &path).into_iter().take(most) {
                                l.push((vec![x], vec![], false));
                            }
                        } else {
                            let many = slots.len() > 1 || matches!(s, Band::Row(_));
                            l.push((slots.into_iter().enumerate().map(|(i, p)| (if many { format!("{path}/row/{i}") } else { path.clone() }, p, Map::new())).collect(), w, fit));
                        }
                    }
                    side.push((l, f.align.unwrap_or(Align::Center), f.share));
                }
                let high = |b: &(Filled, Vec<f64>, bool)| b.0.iter().map(|p| thick(&t, &p.1)).fold(t.row() + 4.0, f32::max);
                let face_gap = 10.0;
                let own: Vec<f32> = side.iter().map(|f| f.0.iter().map(high).sum::<f32>()).collect();
                // Each face has its share of the side, and all have the same if none is said.
                let n = side.len().max(1);
                let given: f64 = side.iter().filter_map(|f| f.2).sum();
                let share = |i: usize| if given > 0.0 && side.iter().all(|f| f.2.is_some()) { (side[i].2.unwrap() / given) as f32 } else { 1.0 / n as f32 };
                let room = (0..side.len()).map(|i| own[i] / share(i).max(0.02)).fold(0.0, f32::max);
                let tall: Vec<f32> = (0..side.len()).map(|i| room * share(i)).collect();
                let h: f32 = room + face_gap * (n - 1) as f32;
                let half = (h / 2.0).max(rc + 6.0) + 4.0;
                let hug = |y: f32| (rc + gap + 4.0) * (1.0 - (y / half).powi(2)).max(0.0).sqrt() + 3.0;
                // All steps of a side end at the same line.
                let long = side.iter().flat_map(|f| &f.0).map(|b| { let l = b.0.iter().map(|p| wide(ui, &t, &p.1)); if b.2 { l.sum::<f32>() } else { l.fold(0.0, f32::max) * b.0.len() as f32 } }).fold(90.0, f32::max) + rc + gap;
                let mut y = -h / 2.0;
                for (i, (bands, align, _)) in side.iter().enumerate() {
                    let top = y;
                    y += (tall[i] - own[i]) * match align { Align::Top => 0.0, Align::Center => 0.5, Align::Bottom => 1.0 };
                    for bnd in bands {
                        let th = high(bnd);
                        let (a, e) = (hug(y), hug(y + th));
                        let near = a.min(e);
                        let all = long - a.max(e);
                        let mut x = a.max(e);
                        let n = bnd.0.len();
                        for (i, ((path, p, with), w)) in bnd.0.iter().zip(shares(ui, &t, &bnd.0, &bnd.1, bnd.2, all)).enumerate() {
                            let x0 = if i == 0 { near } else { x };
                            let r = if left { Rect::from_min_max(pos2(-x - w, y), pos2(-x0, y + th)) } else { Rect::from_min_max(pos2(x0, y), pos2(x + w, y + th)) };
                            let inner = if i == 0 { [a - near, e - near] } else { [0.0; 2] };
                            out.slots.push(Slot { path: path.clone(), part: p.clone(), with: with.clone(), shape: Shape::Step { r, inner, left }, last: i + 1 == n });
                            x += w;
                        }
                        y += th;
                    }
                    y = top + tall[i] + face_gap;
                }
            }
        }
        MenuType::Shine => {
            let n = m.pies.len().max(1) as f32;
            // Heads at the sides are read level too, so they are as thick as they are wide. All of a round are alike.
            let level = |p: &Part, a: f32| { let k = a.cos().abs().powi(2); (wide(ui, &t, p) - 6.0) * k + thick(&t, p) * (1.0 - k) };
            let most_heads = m.pies.iter().map(|p| p.heads.len()).max().unwrap_or(0);
            let rounds: Vec<f32> = (0..most_heads).map(|h| m.pies.iter().enumerate().filter_map(|(pi, p)| { let a = -FRAC_PI_2 + turn + pi as f32 * TAU / n; let l: Vec<&Part> = match p.heads.get(h)? { Band::Slot(p) => vec![p], Band::Row(r) => r.row.iter().collect() }; l.iter().filter(|p| is_auto(p).is_none()).map(|p| level(p, a)).max_by(f32::total_cmp) }).fold(t.row(), f32::max)).collect();
            for (pi, pie) in m.pies.iter().enumerate() {
                let mid = -FRAC_PI_2 + turn + (pi as f32) * TAU / n;
                let half = PI / n;
                let mut r = rc + gap;
                for (hi, h) in pie.heads.iter().enumerate() {
                    let path = format!("/pies/{pi}/heads/{hi}");
                    let (l, w, fit) = band(h, &path, b, pie.most.unwrap_or(4) as usize);
                    for (l, w) in l.into_iter().map(|l| (l, w.clone())) {
                        let th = l.iter().map(|p| level(&p.1, mid)).fold(rounds.get(hi).copied().unwrap_or(0.0), f32::max);
                        // Wide enough for what is in it.
                        let need: f32 = l.iter().map(|p| wide(ui, &t, &p.1).min(90.0)).sum();
                        r = r.max((need / (2.0 * half.min(PI * 0.98)) - th / 2.0).min(140.0));
                        let mut a = mid - half;
                        let k = l.len();
                        for (i, ((path, p, with), s)) in l.iter().zip(shares(ui, &t, &l, &w, fit, 2.0 * half)).enumerate() {
                            out.slots.push(Slot { path: path.clone(), part: p.clone(), with: with.clone(), shape: Shape::Sector { c, r: [r, r + th], a: [a, a + s] }, last: i + 1 == k && pie.rays.is_empty() && hi + 1 == pie.heads.len() });
                            a += s;
                        }
                        r += th;
                    }
                }
                let mut rays: Vec<(Filled, Vec<f64>, bool)> = vec![];
                for (ri, ray) in pie.rays.iter().enumerate() {
                    let (l, w, fit) = band(ray, &format!("/pies/{pi}/rays/{ri}"), b, pie.most.unwrap_or(1) as usize);
                    rays.extend(l.into_iter().map(|l| (l, w.clone(), fit)));
                }
                let th: Vec<f32> = rays.iter().map(|l| l.0.iter().map(|p| thick(&t, &p.1)).fold(t.row(), f32::max)).collect();
                let all: f32 = th.iter().sum();
                // The corners stay within the pie.
                let r0 = if m.pies.len() > 1 { r.max((all / 2.0 + 2.0) / half.min(FRAC_PI_2 * 0.98).tan()) } else { r } + gap;
                let mut s = -all / 2.0;
                for ((l, w, fit), th) in rays.iter().zip(th) {
                    let long = if *fit { l.iter().map(|p| wide(ui, &t, &p.1)).sum::<f32>() } else { l.iter().map(|p| wide(ui, &t, &p.1)).fold(0.0, f32::max) * l.len() as f32 }.max(70.0);
                    let near = r0.max((r * r - s.abs().min((s + th).abs()).powi(2)).max(0.0).sqrt());
                    let mut x = near;
                    let k = l.len();
                    for (i, ((path, p, with), q)) in l.iter().zip(shares(ui, &t, l, w, *fit, long)).enumerate() {
                        out.slots.push(Slot { path: path.clone(), part: p.clone(), with: with.clone(), shape: Shape::Strip { c, a: mid, r: [x, x + q], side: [s, s + th] }, last: i + 1 == k });
                        x += q;
                    }
                    s += th;
                }
            }
        }
        MenuType::Rings => {
            let mut r = rc + gap;
            let last = m.rings.len();
            for (ri, ring) in m.rings.iter().enumerate() {
                let n = ring.curves.len().max(1) as f64;
                let mut next = r;
                for (ci, cur) in ring.curves.iter().enumerate() {
                    let path = format!("/rings/{ri}/curves/{ci}");
                    let (slots, arc, high, widths, fit): (Vec<Part>, _, _, Vec<f64>, bool) = match cur { Band::Slot(p) => (vec![(**p).clone()], None, None, vec![], false), Band::Row(k) => (k.row.clone(), k.arc, k.height, k.widths.clone(), k.sizes == Some(Sizes::Fit)) };
                    let [a0, a1] = arc.unwrap_or([ci as f64 / n, (ci + 1) as f64 / n]);
                    let ang = |x: f64| x as f32 * TAU - FRAC_PI_2 + turn;
                    let (a0, a1) = (ang(a0), ang(a1));
                    let mut rows: Vec<Filled> = vec![];
                    if let Some(a) = slots.iter().find_map(is_auto) {
                        // As many beside each other as there is room for, then another ring.
                        let most = m.slices.iter().find(|s| ang(s.arc[0]) <= a0 + 0.01 && ang(s.arc[1]) >= a1 - 0.01).and_then(|s| s.most).unwrap_or(3) as usize;
                        let mut l = fill(b, a, &path);
                        let mut at = r;
                        while !l.is_empty() && rows.len() < most {
                            let k = (((a1 - a0) * (at + 30.0) / 74.0).floor() as usize).clamp(1, l.len());
                            rows.push(l.drain(..k).collect());
                            at += 62.0;
                        }
                    } else {
                        let many = slots.len() > 1 || matches!(cur, Band::Row(_));
                        rows.push(slots.into_iter().enumerate().map(|(i, p)| (if many { format!("{path}/row/{i}") } else { path.clone() }, p, Map::new())).collect());
                    }
                    let mut at = r;
                    for l in rows {
                        let th = high.or(ring.height).map_or_else(|| l.iter().map(|p| { let both = p.1.more.icon.is_some() && !text_of(&p.1).is_empty(); if both { 58.0 } else { 40.0 } }).fold(40.0, f32::max), |h| h as f32);
                        let k = l.len();
                        let mut a = a0;
                        for (i, ((path, p, with), s)) in l.iter().zip(shares(ui, &t, &l, &widths, fit, a1 - a0)).enumerate() {
                            let _ = (i, k);
                            out.slots.push(Slot { path: path.clone(), part: p.clone(), with: with.clone(), shape: Shape::Sector { c, r: [at, at + th], a: [a, a + s] }, last: ri + 1 == last });
                            a += s;
                        }
                        at += th;
                    }
                    next = next.max(at);
                }
                r = next;
            }
        }
    }
    let mut q = Rect::from_center_size(c, Vec2::splat(rc * 2.0));
    for s in &out.slots {
        q = q.union(s.shape.bounds());
    }
    out.reach = [-q.min.x + 4.0, -q.min.y + 4.0, q.max.x + 4.0, q.max.y + 4.0];
    out
}

/// The bands that a band becomes: itself, or as many as an automenu fills.
fn band(b: &Band<umodo_formats::types::menu::Slots>, path: &str, behind: &mut dyn Behind, most: usize) -> (Vec<Filled>, Vec<f64>, bool) {
    let (slots, w, fit): (Vec<Part>, Vec<f64>, bool) = match b { Band::Slot(p) => (vec![(**p).clone()], vec![], false), Band::Row(r) => (r.row.clone(), r.widths.clone(), r.sizes == Some(Sizes::Fit)) };
    if let Some(a) = slots.iter().find_map(is_auto) {
        let l = fill(behind, a, path);
        return (l.chunks(most.max(1)).map(|c| c.to_vec()).collect(), vec![], false);
    }
    let many = slots.len() > 1 || matches!(b, Band::Row(_));
    (vec![slots.into_iter().enumerate().map(|(i, p)| (if many { format!("{path}/row/{i}") } else { path.to_string() }, p, Map::new())).collect()], w, fit)
}

/// Draws a radial menu with its center at `c`. `far`: slots that point somewhere are hit however far out.
pub fn radial(ui: &mut Ui, l: &Radial, c: Pos2, turned: bool, b: &mut dyn Behind) {
    let t = th(ui);
    let d = c.to_vec2();
    let moved = |s: &Shape| match s.clone() {
        Shape::Circle { c, r } => Shape::Circle { c: c + d, r },
        Shape::Sector { c, r, a } => Shape::Sector { c: c + d, r, a },
        Shape::Strip { c, a, r, side } => Shape::Strip { c: c + d, a, r, side },
        Shape::Step { r, inner, left } => Shape::Step { r: r.translate(d), inner, left },
    };
    let mouse = ui.input(|i| i.pointer.latest_pos());
    let shapes: Vec<Shape> = l.slots.iter().map(|s| moved(&s.shape)).collect();
    let mut hit = mouse.and_then(|p| shapes.iter().position(|s| s.has(p)));
    if hit.is_none() && let Some(p) = mouse {
        hit = l.slots.iter().zip(&shapes).position(|(s, h)| s.last && s.part.more.far && h.points_to(p));
    }
    for (i, (s, h)) in l.slots.iter().zip(&shapes).enumerate() {
        let (mid, room, turn) = h.room(turned);
        let what = s.part.what.as_ref().map(|w| w.0);
        // Other controls are as they are elsewhere, level and in the middle of their slot.
        let plain = matches!(what, None | Some(Control::Button | Control::MenuButton | Control::Plus | Control::Delete | Control::AskAi | Control::Label | Control::Category | Control::Checkbox | Control::Switch | Control::Toggle));
        let id = ui.scope_id().with(("radial", &s.path));
        let at = h.bounds();
        let r = ui.interact(at, id, Sense::hover());
        let over = hit == Some(i);
        let marked = b.marked(&s.path);
        let hue = s.part.more.tint.as_ref().and_then(|c| theme::parse(&c.0));
        let value = b.value(s.part.more.name.as_deref().unwrap_or(&s.path));
        let on = matches!(what, Some(Control::Checkbox | Control::Switch | Control::Toggle)) && value.as_ref().or(s.part.what.as_ref().map(|w| &w.1)).and_then(Value::as_bool).unwrap_or(false);
        let press = over && ui.input(|i| i.pointer.primary_down());
        let usable = !matches!(what, None | Some(Control::Label | Control::Category));
        let base = if what == Some(Control::Category) { theme::mix(t.c.raised, hue.unwrap_or(t.c.accent_2_light), 0.16) } else if on { theme::mix(t.c.raised, t.c.accent, 0.35) } else if let Some(h) = hue { theme::mix(t.c.raised, h, 0.22) } else if what.is_none() { t.c.inset } else { t.c.raised };
        let fill = if usable && press { theme::mix(base, t.c.accent, 0.3) } else if usable && (over || marked) { theme::mix(base, if theme::light(base) > 0.4 { Color32::BLACK } else { Color32::WHITE }, 0.1) } else { base };
        let edge = if marked { t.c.accent } else if over && usable { t.c.border_strong } else { t.c.border };
        solid(ui, h, fill, Stroke::new(if marked { 1.6 } else { 1.0 }, edge));
        if plain {
            let c = if on { t.c.accent_light } else { hue.filter(|_| what == Some(Control::Category)).unwrap_or(if what == Some(Control::Category) { t.c.accent_2_light } else { t.c.text }) };
            inside(ui, &t, &s.part, mid, room, turn, matches!(h, Shape::Sector { .. } | Shape::Circle { .. }), c, b);
        } else {
            let q = Rect::from_center_size(mid, room.min(vec2(180.0, 200.0)));
            ui.scope_builder(egui::UiBuilder::new().id_salt(("radial-ui", &s.path)).max_rect(q).layout(egui::Layout::top_down(egui::Align::Center)), |ui| files::slot(ui, &s.part, &s.path, b, &s.with));
        }
        if over && let Some(tip) = s.part.more.tip.as_deref().filter(|t| !t.is_empty()) {
            r.clone().tip(tip);
        }
        if over {
            b.over(&s.path);
        }
        b.slot(&s.path, &s.part, &s.with, &r);
        if over && usable && plain && ui.input(|i| i.pointer.primary_released()) {
            let mut with = s.with.clone();
            with.extend(s.part.more.with.clone());
            if matches!(what, Some(Control::Checkbox | Control::Switch | Control::Toggle)) {
                let name = s.part.more.name.clone().unwrap_or(s.path.clone());
                b.set(&name, Value::Bool(!on));
                with.insert("value".into(), Value::Bool(!on));
            }
            if let Some(m) = &s.part.more.menu {
                b.menu(m, at);
            } else if let Some(d) = &s.part.more.does {
                b.run(d, with, at);
            }
        }
    }
}

/// A filled shape that needn't be convex.
fn solid(ui: &Ui, h: &Shape, fill: Color32, edge: Stroke) {
    let p = ui.painter();
    match h {
        Shape::Sector { c, r, a } => {
            // Pieces that are convex, and the outline over them.
            let n = (((a[1] - a[0]) / 0.09).ceil() as usize).max(1);
            let mut m = egui::Mesh::default();
            for i in 0..=n {
                let x = a[0] + (a[1] - a[0]) * i as f32 / n as f32;
                m.colored_vertex(polar(*c, r[0] + 1.5, x), fill);
                m.colored_vertex(polar(*c, r[1] - 1.5, x), fill);
                if i > 0 {
                    let k = (i * 2) as u32;
                    m.add_triangle(k - 2, k - 1, k);
                    m.add_triangle(k - 1, k, k + 1);
                }
            }
            p.add(m);
            let mut o = h.outline(1.5);
            o.push(o[0]);
            p.add(Drawing::line(o, edge));
        }
        h => {
            p.add(Drawing::Path(PathShape { points: h.outline(1.5), closed: true, fill, stroke: edge.into() }));
        }
    }
}

/// The icon and the text of a slot, turned with it.
#[allow(clippy::too_many_arguments)]
fn inside(ui: &mut Ui, t: &Theme, p: &Part, mid: Pos2, room: Vec2, turn: f32, over_each_other: bool, c: Color32, b: &mut dyn Behind) {
    let text = text_of(p);
    let icon = p.more.icon.as_deref().unwrap_or("");
    let big = over_each_other && !text.is_empty() && !icon.is_empty() && room.y > 34.0;
    let size = if big || text.is_empty() { t.size.text * 1.6 } else { t.size.text * 1.25 };
    let left = if icon.is_empty() || big { 0.0 } else { size + if text.is_empty() { 0.0 } else { 6.0 } };
    let g = if over_each_other {
        // Two short lines at most.
        let mut j = egui::text::LayoutJob::simple(text.to_string(), if big { t.small() } else { t.font() }, c, (room.x + 6.0).max(30.0));
        j.halign = egui::Align::Center;
        j.wrap.max_rows = 2;
        ui.ctx().fonts_mut(|f| f.layout_job(j))
    } else {
        metalcore::widgets::draw::line(ui, text, t.font(), c, (room.x - left).max(10.0))
    };
    let (u, v) = (vec2(turn.cos(), turn.sin()), vec2(-turn.sin(), turn.cos()));
    let mut pic = |ui: &Ui, at: Pos2| {
        if icon.contains(['/', '\\', '.']) && let Some(tx) = b.picture(ui.ctx(), icon, size) {
            let s = tx.size_vec2();
            let q = s * (size * 1.1 / s.x.max(s.y));
            ui.painter().image(tx.id(), Rect::from_center_size(at, q), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        } else if !icon.is_empty() {
            icons::paint(ui.painter(), at, icon, size, c);
        }
    };
    if big {
        let h = size + 3.0 + g.size().y;
        pic(ui, mid - vec2(0.0, h / 2.0 - size / 2.0));
        ui.painter().galley(pos2(mid.x, mid.y - h / 2.0 + size + 3.0), g, c);
        return;
    }
    if over_each_other {
        if text.is_empty() { pic(ui, mid) } else { ui.painter().galley(pos2(mid.x, mid.y - g.size().y / 2.0), g, c); }
        return;
    }
    let w = left + g.size().x;
    if !icon.is_empty() {
        pic(ui, mid + u * (-w / 2.0 + size / 2.0));
    }
    let mut s = TextShape::new(mid + u * (-w / 2.0 + left) - v * g.size().y / 2.0, g, c);
    s.angle = turn;
    ui.painter().add(s);
}

/// Draws a standard menu, as wide as `wide` says or as there is room.
pub fn standard(ui: &mut Ui, m: &Menu, b: &mut dyn Behind) {
    ui.spacing_mut().item_spacing.y = 4.0;
    match &m.layout {
        Some(l) => files::tiles(ui, l, "/layout", b),
        None => { ui.allocate_space(vec2(ui.available_width(), th(ui).row() * 2.0)); }
    }
}

/// How wide a part would like to be in a standard menu.
pub fn natural(ui: &Ui, p: &Part) -> f32 {
    match p.what.as_ref().map(|w| w.0) {
        Some(Control::Auto | Control::Doo | Control::List) => 210.0,
        Some(Control::Slider | Control::Field | Control::Number | Control::Dropdown) => 190.0,
        _ => wide(ui, &th(ui), p) + 8.0,
    }
}

/// How wide a standard menu is: what its file says, or what is in it.
pub fn width(ui: &Ui, m: &Menu) -> f32 {
    if let Some(w) = m.width {
        return w as f32;
    }
    fn of(ui: &Ui, t: &Theme, l: &umodo_formats::types::metal::Tiles<Part>) -> f32 {
        use umodo_formats::types::metal::Tiles;
        match l {
            Tiles::Slot(p) => natural(ui, p),
            Tiles::Row(r) => r.row.iter().map(|p| of(ui, t, &Tiles::Slot(p.clone())).min(150.0) * 0.9 + 3.0).sum(),
            Tiles::Column(c) => c.column.iter().map(|p| of(ui, t, &Tiles::Slot(p.clone()))).fold(0.0, f32::max),
            Tiles::Stacked(s) => s.stacked.iter().map(|s| of(ui, t, s)).fold(0.0, f32::max),
            Tiles::Beside(s) => s.beside.iter().map(|s| of(ui, t, s) + 6.0).sum(),
        }
    }
    let t = th(ui);
    m.layout.as_ref().map_or(180.0, |l| of(ui, &t, l)).clamp(150.0, m.max_width.map_or(720.0, |m| m as f32))
}
