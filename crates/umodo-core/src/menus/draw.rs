//! Draws menus of all four types: in their own windows, and in the preview of the app Menus.

use egui::epaint::{PathShape, TextShape};
use egui::{Color32, Id, Pos2, Rect, Sense, Shape as Drawing, Stroke, Ui, Vec2, pos2, vec2};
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

    /// So much larger, seen from (0, 0).
    fn times(&mut self, k: f32) {
        let two = |l: &mut [f32; 2]| *l = l.map(|x| x * k);
        let at = |p: &mut Pos2| *p = (p.to_vec2() * k).to_pos2();
        match self {
            Shape::Circle { c, r } => { at(c); *r *= k; }
            Shape::Sector { c, r, .. } => { at(c); two(r); }
            Shape::Strip { c, r, side, .. } => { at(c); two(r); two(side); }
            Shape::Step { r, inner, .. } => { at(&mut r.min); at(&mut r.max); two(inner); }
        }
    }

    /// Where an icon with a text below it fits best near a point, if it can be moved in and out a little: their middle, and how
    /// wide the text can be there. `above`: how much of its height is not text, `icon`: how wide that is.
    fn best(&self, at: Pos2, out: Vec2, above: f32, icon: f32, text: Vec2) -> (Pos2, f32) {
        let l = self.outline(3.5);
        // From where to where it is free at some heights, around `x`.
        let clear = |x: f32, from: f32, to: f32| {
            (0..5).map(|i| from + (to - from) * i as f32 / 4.0).fold([f32::MIN, f32::MAX], |s, y| {
                let mut w: Vec<f32> = (0..l.len()).filter_map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); ((a.y > y) != (b.y > y)).then(|| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)) }).collect();
                w.sort_by(f32::total_cmp);
                let off = |c: &[f32]| (c[0] - x).max(x - c[1]).max(0.0);
                match w.chunks_exact(2).min_by(|a, b| off(a).total_cmp(&off(b))) { Some(c) => [s[0].max(c[0]), s[1].min(c[1])], None => [x, x] }
            })
        };
        let all = above + text.y;
        (-6i32..=6).map(|i| {
            let c = at + out * i as f32 * 2.5;
            let top = c.y - all / 2.0;
            let [a, b] = clear(c.x, top + above, top + all);
            let (mut x, mut lost) = ((a + b) / 2.0, 0.0);
            if above > 0.0 {
                let [p, q] = clear(c.x, top + 1.0, top + icon - 1.0);
                x = if q - p > icon { x.clamp(p + icon / 2.0, q - icon / 2.0) } else { (p + q) / 2.0 };
                lost = (icon - (q - p)).max(0.0);
            }
            // It stays in the middle if there is room.
            let half = text.x / 2.0;
            if b - a > text.x {
                x = if above > 0.0 { x } else { c.x }.clamp(a + half, b - half);
            }
            let wide = (2.0 * (x - a).min(b - x)).max(0.0);
            (wide.min(text.x) - lost * 2.0 - i.abs() as f32 * 0.6 - (x - c.x).abs() * 0.05, pos2(x, c.y), wide)
        }).max_by(|a, b| a.0.total_cmp(&b.0)).map_or((at, text.x), |x| (x.1, x.2))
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
    /// The automenus that have more than there is room for.
    pub scrolls: Vec<Scroll>,
}

/// How far it reaches from its center: left, top, right, bottom.
pub type Rect2 = [f32; 4];

/// One slot before it has its place: its path, what it holds, and what the thing that it was made of says about itself.
type One = (String, Part, Map<String, Value>);

/// What is in a band, with the words of an automenu put in.
type Filled = Vec<One>;

/// The slot of the file that a slot of an open menu belongs to: an automenu makes many out of one.
pub fn slot_of(path: &str) -> &str {
    let at = ["/auto/", "/category/"].iter().filter_map(|w| path.find(w)).min();
    at.map_or(path, |n| &path[..n])
}

/// What an automenu puts into its band, or into all of its group.
struct Grown {
    path: String,
    /// The slot that says what the others are. It stays where it is while they are scrolled.
    head: Option<One>,
    all: Filled,
    /// When a band is full, it goes on in another one.
    on: bool,
    /// At most so many of them.
    most: Option<usize>,
}

fn grown(b: &mut dyn Behind, slots: &Filled) -> Option<Grown> {
    let (path, p, _) = slots.iter().find(|s| s.1.is(Control::Auto).is_some())?;
    let auto = p.text(Control::Auto)?;
    let (form, does) = b.auto_slot(auto);
    let mut l = b.things(auto);
    files::of_categories(&mut l, &p.more.shows);
    if let Some(n) = p.more.max {
        l.truncate(n as usize);
    }
    let said = |n: usize, p: Part| (format!("{path}/category/{n}"), p, Map::new());
    let mut names: Vec<Option<String>> = l.iter().map(|t| t.category.clone()).collect();
    names.dedup();
    // Of several categories, each one has a slot before its things.
    let each = p.more.category_first && names.len() > 1;
    let head = (p.more.category_first && !each).then(|| said(0, match names.pop().flatten().or(p.more.shows.first().cloned()) { Some(n) => b.category(auto, &n), None => b.head(auto) }));
    let mut all = vec![];
    let mut now = None;
    for (n, t) in l.iter().enumerate() {
        if each && t.category != now {
            now = t.category.clone();
            all.extend(now.as_ref().map(|c| said(n, b.category(auto, c))));
        }
        if files::is_empty(t) {
            continue;
        }
        let (mut p, w) = part_of(form.as_ref(), does.as_ref(), t);
        if t.off {
            p.what = p.what.map(|w| (Control::Label, w.1));
            (p.more.does, p.more.menu) = (None, None);
        }
        all.push((format!("{path}/auto/{n}"), p, w));
    }
    if all.is_empty() {
        let of = p.more.shows.first().map(|s| ("category".to_string(), Value::from(s.as_str()))).into_iter().collect();
        all.push((format!("{path}/auto/0"), Part::new(Control::Label, p.more.faint.as_deref().unwrap_or("Nothing here")), of));
    }
    Some(Grown { path: path.clone(), head, all, on: p.more.grows.is_some(), most: p.more.lines.map(|n| n.max(1) as usize) })
}

/// An automenu that has found more than there is room for.
#[derive(Clone, Debug)]
pub struct Scroll {
    /// Its slot in the file.
    pub path: String,
    id: Id,
    /// The first of its things that is in sight, how many are, and how many there are.
    pub first: usize,
    pub shown: usize,
    pub all: usize,
    /// The slots just out of sight, by their paths.
    pub before: Option<String>,
    pub after: Option<String>,
    /// So many at once: those of a whole ray.
    step: usize,
    /// Where its bar goes.
    bar: Vec<Pos2>,
}

/// How far an automenu is scrolled, and what is left of the last turn of the wheel.
#[derive(Clone, Copy, Default)]
struct Rolled(usize, f32);

/// So far the wheel turns for the next slot.
const NOTCH: f32 = 40.0;

/// Menus that open anew begin with the first of everything.
pub fn unrolled(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_by_type::<Rolled>());
}

impl Scroll {
    fn most(&self) -> usize {
        self.all.saturating_sub(self.shown).div_ceil(self.step) * self.step
    }

    /// The wheel was turned over it.
    pub fn wheel(&self, ctx: &egui::Context, by: f32) {
        ctx.data_mut(|d| {
            let r: &mut Rolled = d.get_temp_mut_or_default(self.id);
            r.1 -= by;
            // A turn comes in many small steps, which don't add up to all of it.
            let n = ((r.1 + 1f32.copysign(r.1)) / NOTCH).trunc();
            r.1 -= n * NOTCH;
            r.0 = (r.0 as i64 + n as i64 * self.step as i64).clamp(0, self.most() as i64) as usize;
        });
        ctx.request_repaint();
    }
}

impl Radial {
    /// The same so much larger, for a theme whose texts are larger by as much.
    pub fn times(mut self, k: f32) -> Radial {
        self.slots.iter_mut().for_each(|s| s.shape.times(k));
        self.scrolls.iter_mut().flat_map(|s| &mut s.bar).for_each(|p| *p = (p.to_vec2() * k).to_pos2());
        self.center *= k;
        self.reach = self.reach.map(|x| x * k);
        self
    }

    /// The first thing of an automenu that is in sight, if there is room for so many of those that begin at `from`. What the
    /// keys are on stays in sight.
    #[allow(clippy::too_many_arguments)]
    fn roll(&mut self, ui: &Ui, b: &dyn Behind, m: &Menu, g: &Grown, from: usize, shown: usize, step: usize) -> usize {
        let l = &g.all[from..];
        if l.len() <= shown {
            return from;
        }
        let id = Id::unique(("umenu", &m.head.title, &g.path));
        let was: Rolled = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let mut s = Scroll { path: g.path.clone(), id, first: 0, shown, all: l.len(), before: None, after: None, step, bar: vec![] };
        s.first = was.0.min(s.most());
        if let Some(n) = l.iter().position(|x| b.marked(&x.0)) {
            while s.first > n { s.first -= step; }
            while n >= s.first + shown { s.first += step; }
        }
        if s.first != was.0 {
            ui.data_mut(|d| d.insert_temp(id, Rolled(s.first, 0.0)));
        }
        let at = |n: usize| l.get(n).map(|x| x.0.clone());
        (s.before, s.after) = (s.first.checked_sub(1).and_then(at), at(s.first + shown));
        let first = from + s.first;
        self.scrolls.push(s);
        first
    }

    /// Where the bars of what is scrolled go: along the outer edge of its last band, or across all of its bands.
    fn bars(&mut self) {
        for s in &mut self.scrolls {
            let l: Vec<&Shape> = self.slots.iter().filter(|x| x.path.contains("/auto/") && slot_of(&x.path) == s.path).map(|x| &x.shape).collect();
            let far = |f: &dyn Fn(&Shape) -> f32| l.iter().map(|x| f(x)).fold(f32::MIN, f32::max);
            let near = |f: &dyn Fn(&Shape) -> f32| l.iter().map(|x| f(x)).fold(f32::MAX, f32::min);
            s.bar = match l.last() {
                Some(Shape::Sector { c, r, a }) => {
                    let (r, end) = (r[1], a[1]);
                    let from = l.iter().filter_map(|x| match x { Shape::Sector { r: q, a, .. } if (q[1] - r).abs() < 0.5 => Some(a[0]), _ => None }).fold(end, f32::min);
                    let (r, k) = (r - 4.0, 9.0 / r.max(20.0));
                    (0..=40).map(|i| polar(*c, r, from + k + (end - from - 2.0 * k) * i as f32 / 40.0)).collect()
                }
                Some(Shape::Strip { c, a, .. }) => {
                    let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
                    let of = |x: &Shape, n: usize| match x { Shape::Strip { r, side, .. } => [r[0], r[1], side[0], side[1]][n], _ => 0.0 };
                    let (r0, r1, s0, s1) = (near(&|x| of(x, 0)), far(&|x| of(x, 1)), near(&|x| of(x, 2)), far(&|x| of(x, 3)));
                    let one = l.iter().all(|x| of(x, 2) == s0);
                    if one { vec![*c + u * (r0 + 8.0) + v * (s1 - 3.5), *c + u * (r1 - 8.0) + v * (s1 - 3.5)] } else { vec![*c + u * (r1 + 5.0) + v * (s0 + 5.0), *c + u * (r1 + 5.0) + v * (s1 - 5.0)] }
                }
                Some(Shape::Step { left, .. }) => {
                    let of = |x: &Shape, n: usize| match x { Shape::Step { r, .. } => [r.min.x, r.max.x, r.min.y, r.max.y][n], _ => 0.0 };
                    let (x0, x1, y0, y1) = (near(&|x| of(x, 0)), far(&|x| of(x, 1)), near(&|x| of(x, 2)), far(&|x| of(x, 3)));
                    let one = l.iter().all(|x| of(x, 2) == y0);
                    let x = if *left { x0 - 5.0 } else { x1 + 5.0 };
                    let (from, to) = if *left { (x1 - 12.0, x0 + 12.0) } else { (x0 + 12.0, x1 - 12.0) };
                    if one { vec![pos2(from, y1 - 3.5), pos2(to, y1 - 3.5)] } else { vec![pos2(x, y0 + 4.0), pos2(x, y1 - 4.0)] }
                }
                _ => vec![],
            };
        }
    }
}

/// How many go into each band, so that all are about as full. `rooms`: how many each of them holds.
fn spread(n: usize, rooms: &[usize]) -> Vec<usize> {
    let sum = rooms.iter().sum::<usize>().max(1);
    let mut l: Vec<usize> = rooms.iter().map(|r| (n * r / sum).clamp(1, (*r).max(1))).collect();
    // What is left over goes where most is free, rather further out.
    while let left = n.saturating_sub(l.iter().sum()) && left > 0 {
        let free = |i: &usize| 1.0 - l[*i] as f32 / rooms[*i].max(1) as f32;
        let Some(i) = (0..l.len()).max_by(|a, b| free(a).total_cmp(&free(b))) else { break };
        l[i] += 1;
    }
    while l.iter().sum::<usize>() > n && let Some(i) = (0..l.len()).filter(|i| l[*i] > 1).max_by_key(|i| l[*i]) {
        l[i] -= 1;
    }
    l
}

/// How many of them fit beside each other, wherever they are scrolled to.
fn fits(w: &[f32], long: f32, fit: bool) -> usize {
    if fit {
        (2..=w.len()).rev().find(|k| w.windows(*k).all(|l| l.iter().sum::<f32>() <= long)).unwrap_or(1)
    } else {
        ((long / w.iter().copied().fold(1.0, f32::max)) as usize).clamp(1, w.len().max(1))
    }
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

/// A straight band that is ready to be placed.
struct Strap {
    slots: Filled,
    widths: Vec<f64>,
    fit: bool,
    /// How long and how thick it wants to be.
    long: f32,
    thick: f32,
}

impl Strap {
    fn new(ui: &Ui, t: &Theme, slots: Filled, widths: Vec<f64>, fit: bool) -> Strap {
        let w = slots.iter().map(|p| wide(ui, t, &p.1));
        let long = if fit { w.sum::<f32>() } else { w.fold(0.0, f32::max) * slots.len() as f32 };
        let thick = slots.iter().map(|p| thick(t, &p.1)).fold(0.0, f32::max);
        Strap { slots, widths, fit, long, thick }
    }
}

/// So long a single band gets by itself before an automenu in it is scrolled.
const LONG: f32 = 420.0;
/// Of the longest titles, only so much is there then: at least three are beside each other.
const TITLE: f32 = LONG / 3.0;

/// An automenu in a straight band of its own, scrolled if it is longer than that.
fn one_strap(ui: &Ui, t: &Theme, b: &dyn Behind, m: &Menu, out: &mut Radial, g: &Grown, fit: bool) -> Strap {
    let short = g.all.len() + g.head.iter().len() < 3;
    let of = |x: &One| { let w = wide(ui, t, &x.1); if short { w } else { w.min(TITLE) } };
    let w: Vec<f32> = g.all.iter().map(of).collect();
    let most = w.iter().copied().chain(g.head.as_ref().map(of)).fold(0.0, f32::max);
    let k = fits(&w, LONG + 0.5 - g.head.as_ref().map_or(0.0, |h| if fit { of(h) } else { most }), fit);
    let first = out.roll(ui, b, m, g, 0, k, 1);
    let mut s = Strap::new(ui, t, g.head.iter().chain(&g.all[first..first + k]).cloned().collect(), vec![], fit);
    s.long = if !fit { most * s.slots.len() as f32 } else if k < w.len() { LONG } else { s.slots.iter().map(of).sum() };
    // As thick for all that it can be scrolled to.
    if k < w.len() {
        s.thick = g.all.iter().map(|x| thick(t, &x.1)).fold(s.thick, f32::max);
    }
    s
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
                let mut side: Vec<(Vec<Strap>, Align, Option<f64>)> = vec![];
                for (fi, f) in faces.iter().enumerate() {
                    let mut l: Vec<Strap> = vec![];
                    for (si, s) in f.steps.iter().enumerate() {
                        let (slots, w, fit) = band(s, &format!("/{key}/{fi}/steps/{si}"));
                        match grown(b, &slots) {
                            // One step below the other, as many as the face takes.
                            Some(g) if g.on => {
                                let most = g.most.or(f.most.map(|m| m as usize)).unwrap_or(9).saturating_sub(g.head.is_some() as usize).max(1);
                                let first = out.roll(ui, b, m, &g, 0, most, 1);
                                let long = g.all.iter().map(|x| wide(ui, &t, &x.1)).fold(0.0, f32::max);
                                let th = if g.all.len() > most { g.all.iter().map(|x| thick(&t, &x.1)).fold(0.0, f32::max) } else { 0.0 };
                                for x in g.head.iter().chain(g.all.iter().skip(first).take(most)) {
                                    let mut s = Strap::new(ui, &t, vec![x.clone()], vec![], false);
                                    (s.long, s.thick) = (s.long.max(long), s.thick.max(th));
                                    l.push(s);
                                }
                            }
                            Some(g) => l.push(one_strap(ui, &t, b, m, &mut out, &g, fit)),
                            None => l.push(Strap::new(ui, &t, slots, w, fit)),
                        }
                    }
                    side.push((l, f.align.unwrap_or(Align::Center), f.share));
                }
                let high = |s: &Strap| s.thick.max(t.row() + 4.0);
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
                let long = side.iter().flat_map(|f| &f.0).map(|s| s.long).fold(90.0, f32::max) + rc + gap;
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
                        let n = bnd.slots.len();
                        for (i, ((path, p, with), w)) in bnd.slots.iter().zip(shares(ui, &t, &bnd.slots, &bnd.widths, bnd.fit, all)).enumerate() {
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
            let rounds: Vec<f32> = (0..most_heads).map(|h| m.pies.iter().enumerate().filter_map(|(pi, p)| { let a = -FRAC_PI_2 + turn + pi as f32 * TAU / n; let l: Vec<&Part> = match p.heads.get(h)? { Band::Slot(p) => vec![p], Band::Row(r) => r.row.iter().collect() }; l.iter().filter(|p| p.is(Control::Auto).is_none()).map(|p| level(p, a)).max_by(f32::total_cmp) }).fold(t.row(), f32::max)).collect();
            let half = PI / n;
            // What is in each head, their widths, whether each is as long as what is in it, and how thick it is.
            type Head = (Filled, Vec<f64>, bool, f32);
            let mut pies: Vec<(Vec<Head>, Vec<Strap>)> = vec![];
            for (pi, pie) in m.pies.iter().enumerate() {
                let mid = -FRAC_PI_2 + turn + (pi as f32) * TAU / n;
                let mut heads: Vec<Head> = vec![];
                // Titles of an automenu can go on in a second line, and what is at the edges of a pie is read level as well.
                let tall = |l: &Filled, n: usize| {
                    let n = n.max(1);
                    let at = |i: usize| (mid - half + (i as f32 + 0.5) * 2.0 * half / n as f32).cos().abs().powi(2);
                    let k = (0..n).map(at).fold((0.0f32, 1.0f32), |a, k| (a.0.max(k), a.1.min(k)));
                    l.iter().flat_map(|x| {
                        let text = metalcore::widgets::draw::line(ui, text_of(&x.1), t.small(), t.c.text, 96.0).size().x + 14.0;
                        let both = x.1.more.icon.is_some() && !text_of(&x.1).is_empty();
                        let high = if both { 58.0 } else { thick(&t, &x.1) };
                        [k.0, k.1].map(|k| text.max(t.row() + 8.0) * k + high * (1.0 - k))
                    }).fold(t.row(), f32::max)
                };
                for (hi, h) in pie.heads.iter().enumerate() {
                    let (slots, w, fit) = band(h, &format!("/pies/{pi}/heads/{hi}"));
                    let Some(g) = grown(b, &slots) else {
                        let th = slots.iter().map(|p| level(&p.1, mid)).fold(rounds.get(hi).copied().unwrap_or(0.0), f32::max);
                        heads.push((slots, w, fit, th));
                        continue;
                    };
                    let wides: Vec<f32> = g.all.iter().map(|x| wide(ui, &t, &x.1).min(90.0)).collect();
                    // As many as its arc holds, a little way out.
                    let arc = 2.0 * half.min(PI * 0.98) * 185.0;
                    if g.on {
                        // The one that says what the others are is a head of its own.
                        heads.extend(g.head.iter().map(|h| { let l = vec![h.clone()]; let th = tall(&l, 1); (l, vec![], false, th) }));
                        let per = pie.most.map_or(4, |m| m as usize).clamp(1, fits(&wides, arc, false).max(1));
                        let most = g.most.unwrap_or(4);
                        let first = out.roll(ui, b, m, &g, 0, most * per, per);
                        let th = tall(&g.all, per);
                        let n = g.all.len();
                        let mut l = g.all[first..].iter().cloned();
                        for k in if n > most * per { vec![per; most] } else { spread(n, &vec![per; n.div_ceil(per)]) } {
                            heads.push((l.by_ref().take(k).collect(), vec![], fit, th));
                        }
                    } else {
                        let k = fits(&wides, arc - g.head.as_ref().map_or(0.0, |h| wide(ui, &t, &h.1).min(90.0)), fit);
                        let first = out.roll(ui, b, m, &g, 0, k, 1);
                        let th = tall(&g.head.iter().chain(&g.all).cloned().collect(), k + g.head.iter().len());
                        heads.push((g.head.iter().chain(&g.all[first..first + k]).cloned().collect(), vec![], fit, th));
                    }
                }
                let mut rays: Vec<Strap> = vec![];
                for (ri, ray) in pie.rays.iter().enumerate() {
                    let (slots, w, fit) = band(ray, &format!("/pies/{pi}/rays/{ri}"));
                    match grown(b, &slots) {
                        // One ray beside the other, as long as they stay near the middle.
                        Some(g) if g.on => {
                            heads.extend(g.head.iter().map(|h| { let l = vec![h.clone()]; let th = tall(&l, 1); (l, vec![], false, th) }));
                            let per = pie.most.map_or(1, |m| m as usize).max(1);
                            let th = g.all.iter().map(|x| thick(&t, &x.1)).fold(t.row(), f32::max);
                            let room = if m.pies.len() > 1 { (360.0 * half.min(FRAC_PI_2 * 0.98).tan()).min(440.0) } else { 440.0 };
                            let most = ((room / th) as usize).min(g.most.unwrap_or(usize::MAX)).max(1);
                            let first = out.roll(ui, b, m, &g, 0, most * per, per);
                            let long = g.all.iter().map(|x| wide(ui, &t, &x.1)).fold(0.0, f32::max) * per.min(g.all.len()) as f32;
                            for l in g.all[first..].chunks(per).take(most) {
                                let mut s = Strap::new(ui, &t, l.to_vec(), vec![], fit);
                                if l.len() == per {
                                    s.long = s.long.max(long);
                                }
                                s.thick = th;
                                rays.push(s);
                            }
                        }
                        Some(g) => rays.push(one_strap(ui, &t, b, m, &mut out, &g, fit)),
                        None => rays.push(Strap::new(ui, &t, slots, w, fit)),
                    }
                }
                pies.push((heads, rays));
            }
            for (pi, (heads, rays)) in pies.iter().enumerate() {
                let mid = -FRAC_PI_2 + turn + (pi as f32) * TAU / n;
                let mut r = rc + gap;
                let count = heads.len();
                for (hi, (l, w, fit, _)) in heads.iter().enumerate() {
                    // All of a round are alike.
                    let th = pies.iter().filter_map(|p| p.0.get(hi)).map(|h| h.3).fold(0.0, f32::max);
                    // Wide enough for what is in it.
                    let need: f32 = l.iter().map(|p| wide(ui, &t, &p.1).min(90.0)).sum();
                    r = r.max((need / (2.0 * half.min(PI * 0.98)) - th / 2.0).min(140.0));
                    let mut a = mid - half;
                    let k = l.len();
                    for (i, ((path, p, with), s)) in l.iter().zip(shares(ui, &t, l, w, *fit, 2.0 * half)).enumerate() {
                        out.slots.push(Slot { path: path.clone(), part: p.clone(), with: with.clone(), shape: Shape::Sector { c, r: [r, r + th], a: [a, a + s] }, last: i + 1 == k && rays.is_empty() && hi + 1 == count });
                        a += s;
                    }
                    r += th;
                }
                let th: Vec<f32> = rays.iter().map(|l| l.thick.max(t.row())).collect();
                let all: f32 = th.iter().sum();
                // The corners stay within the pie.
                let r0 = if m.pies.len() > 1 { r.max((all / 2.0 + 2.0) / half.min(FRAC_PI_2 * 0.98).tan()) } else { r } + gap;
                let mut s = -all / 2.0;
                for (ray, th) in rays.iter().zip(th) {
                    let long = ray.long.max(70.0);
                    let near = r0.max((r * r - s.abs().min((s + th).abs()).powi(2)).max(0.0).sqrt());
                    let mut x = near;
                    let k = ray.slots.len();
                    for (i, ((path, p, with), q)) in ray.slots.iter().zip(shares(ui, &t, &ray.slots, &ray.widths, ray.fit, long)).enumerate() {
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
                    let (slots, arc, high, widths, fit): (Filled, _, _, Vec<f64>, bool) = match cur { Band::Slot(p) => (vec![(path, (**p).clone(), Map::new())], None, None, vec![], false), Band::Row(k) => (in_row(&k.row, &path), k.arc, k.height, k.widths.clone(), k.sizes == Some(Sizes::Fit)) };
                    let [a0, a1] = arc.unwrap_or([ci as f64 / n, (ci + 1) as f64 / n]);
                    let ang = |x: f64| x as f32 * TAU - FRAC_PI_2 + turn;
                    let (a0, a1) = (ang(a0), ang(a1));
                    let thick = |l: &Filled| high.or(ring.height).map_or_else(|| l.iter().map(|p| { let both = p.1.more.icon.is_some() && !text_of(&p.1).is_empty(); if both { 58.0 } else { 40.0 } }).fold(40.0, f32::max), |h| h as f32);
                    let mut rows: Vec<(Filled, f32)> = vec![];
                    if let Some(g) = grown(b, &slots) {
                        // As many beside each other as there is room for, then another ring. The last one is scrolled.
                        let slice = || m.slices.iter().find(|s| ang(s.arc[0]) <= a0 + 0.01 && ang(s.arc[1]) >= a1 - 0.01).and_then(|s| s.most).map(|m| m.max(1) as usize);
                        let most = if g.on { g.most.or_else(slice).unwrap_or(3) } else { 1 };
                        let th = g.head.iter().map(|h| thick(&vec![h.clone()])).fold(thick(&g.all), f32::max);
                        let head = g.head.iter().len();
                        let n = head + g.all.len();
                        // Where only one has room, that is the one that says what the others are.
                        let room = |i: usize| (((a1 - a0) * (r + th * (i as f32 + 0.5)) / 74.0) as usize).max(if most == 1 { head + 1 } else { 1 });
                        let rooms: Vec<usize> = (0..most).map(room).scan(0, |s, k| (*s < n).then(|| { *s += k; k })).collect();
                        let more = n > rooms.iter().sum();
                        let mut at = 0;
                        for (i, k) in (if more { rooms.clone() } else { spread(n, &rooms) }).into_iter().enumerate() {
                            let k = if i == 0 { k - head } else { k };
                            let first = if more && i + 1 == rooms.len() { out.roll(ui, b, m, &g, at, k, 1) } else { at };
                            rows.push((g.head.iter().filter(|_| i == 0).chain(&g.all[first..first + k]).cloned().collect(), th));
                            at += k;
                        }
                    } else {
                        let th = thick(&slots);
                        rows.push((slots, th));
                    }
                    let mut at = r;
                    let count = rows.len();
                    for (row, (l, th)) in rows.into_iter().enumerate() {
                        let mut a = a0;
                        for ((path, p, with), s) in l.iter().zip(shares(ui, &t, &l, &widths, fit, a1 - a0)) {
                            out.slots.push(Slot { path: path.clone(), part: p.clone(), with: with.clone(), shape: Shape::Sector { c, r: [at, at + th], a: [a, a + s] }, last: ri + 1 == last && row + 1 == count });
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
    out.bars();
    let mut q = Rect::from_center_size(c, Vec2::splat(rc * 2.0));
    for s in &out.slots {
        q = q.union(s.shape.bounds());
    }
    for p in out.scrolls.iter().flat_map(|s| &s.bar) {
        q.extend_with(*p);
    }
    out.reach = [-q.min.x + 4.0, -q.min.y + 4.0, q.max.x + 4.0, q.max.y + 4.0];
    out
}

fn in_row(l: &[Part], path: &str) -> Filled {
    l.iter().enumerate().map(|(i, p)| (format!("{path}/row/{i}"), p.clone(), Map::new())).collect()
}

/// The slots of a band, their widths, and whether each is as long as what is in it.
fn band(b: &Band<umodo_formats::types::menu::Slots>, path: &str) -> (Filled, Vec<f64>, bool) {
    match b {
        Band::Slot(p) => (vec![(path.into(), (**p).clone(), Map::new())], vec![], false),
        Band::Row(r) => (in_row(&r.row, path), r.widths.clone(), r.sizes == Some(Sizes::Fit)),
    }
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
    // Not what lies over it, or beside its part of a window.
    let mouse = ui.input(|i| i.pointer.latest_pos()).filter(|_| ui.rect_contains_pointer(ui.clip_rect()));
    let shapes: Vec<Shape> = l.slots.iter().map(|s| moved(&s.shape)).collect();
    let mut hit = mouse.and_then(|p| shapes.iter().position(|s| s.has(p)));
    if hit.is_none() && let Some(p) = mouse {
        hit = l.slots.iter().zip(&shapes).position(|(s, h)| s.last && s.part.more.far && h.points_to(p));
    }
    let rolls = |i: usize| l.scrolls.iter().find(|s| s.path == slot_of(&l.slots[i].path));
    if let Some(s) = hit.and_then(rolls) {
        let by = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta));
        if by != Vec2::ZERO {
            s.wheel(ui.ctx(), by.x + by.y);
        }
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
            let around = matches!(h, Shape::Sector { .. } | Shape::Circle { .. });
            // The icon has the color that the thing says it has, or that of a slot which only shows it.
            let own = s.with.get("hue").and_then(Value::as_f64).map(|h| t.hue(h as f32)).or(hue.filter(|_| what == Some(Control::Label)));
            let (mid, q) = inside(ui, &t, &s.part, h, (mid, room, turn), (c, own.map_or(c, |o| theme::mix(o, t.c.text_strong, 0.35))), b);
            if s.with.get("running") == Some(&Value::Bool(true)) {
                ui.painter().circle_filled(if around { mid + vec2(0.0, q.y / 2.0 + 4.0) } else { mid - vec2(turn.cos(), turn.sin()) * (q.x / 2.0 + 6.0) }, 1.8, t.c.accent);
            }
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
    // How far each of them is scrolled, along the edge.
    for s in l.scrolls.iter().filter(|s| s.bar.len() > 1) {
        let on = hit.and_then(rolls).is_some_and(|x| x.path == s.path);
        let n = (s.bar.len() - 1) as f32;
        let at = |f: f32| { let x = (f * n).clamp(0.0, n); let i = (x as usize).min(s.bar.len() - 2); s.bar[i].lerp(s.bar[i + 1], x - i as f32) + d };
        let part = |a: f32, b: f32| { let m = ((b - a) * n).ceil().max(1.0) as usize; (0..=m).map(|i| at(a + (b - a) * i as f32 / m as f32)).collect::<Vec<Pos2>>() };
        let (from, to) = (s.first as f32 / s.all as f32, (s.first + s.shown).min(s.all) as f32 / s.all as f32);
        ui.painter().line(part(0.0, 1.0), Stroke::new(2.5, t.c.border.gamma_multiply(0.7)));
        ui.painter().line(part(from, to), Stroke::new(2.5, if on { t.c.accent } else { t.c.border_strong }));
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

/// The icon and the text of a slot, turned with it. Returns their middle, and how much room they take.
fn inside(ui: &mut Ui, t: &Theme, p: &Part, h: &Shape, (mut mid, room, turn): (Pos2, Vec2, f32), (c, ink): (Color32, Color32), b: &mut dyn Behind) -> (Pos2, Vec2) {
    let over_each_other = matches!(h, Shape::Sector { .. } | Shape::Circle { .. });
    let text = text_of(p);
    let icon = p.more.icon.as_deref().unwrap_or("");
    let big = over_each_other && !text.is_empty() && !icon.is_empty() && room.y > t.size.text * 2.6;
    let size = if big { t.size.text * 1.6 } else if text.is_empty() { (t.size.text * 1.6).max(if over_each_other { room.min_elem().min(90.0) * 0.55 } else { 0.0 }) } else { t.size.text * 1.25 };
    let left = if icon.is_empty() || big { 0.0 } else { size + if text.is_empty() { 0.0 } else { 6.0 } };
    let g = if over_each_other {
        // Two short lines at most.
        let font = if big { t.small() } else { t.font() };
        let word = ui.painter().layout_no_wrap(text.split_whitespace().next().unwrap_or("").into(), font.clone(), c).size().x;
        let set = |wide: f32| {
            let mut j = egui::text::LayoutJob::simple(text.to_string(), font.clone(), c, wide.max(30.0));
            j.halign = egui::Align::Center;
            // The first word doesn't go on in the next line.
            j.wrap.max_rows = if word > wide + 0.5 { 1 } else { 2 };
            j.wrap.break_anywhere = word > wide + 0.5;
            ui.ctx().fonts_mut(|f| f.layout_job(j))
        };
        let mut g = set(room.x + 6.0);
        if let (Shape::Sector { c, .. }, false) = (h, text.is_empty()) {
            let at = mid;
            for _ in 0..2 {
                let wide;
                (mid, wide) = h.best(at, (at - *c).normalized(), if big { size + 3.0 } else { 0.0 }, size, g.size());
                if g.size().x <= wide + 0.5 {
                    break;
                }
                g = set(wide);
            }
        }
        g
    } else {
        metalcore::widgets::draw::line(ui, text, t.font(), c, (room.x - left).max(10.0))
    };
    let (u, v) = (vec2(turn.cos(), turn.sin()), vec2(-turn.sin(), turn.cos()));
    let mut pic = |ui: &Ui, at: Pos2| {
        if icon == "umodo" {
            metalcore::widgets::show::logo(ui, at, size * 1.25);
        } else if icon.contains(['/', '\\', '.']) && let Some(tx) = b.picture(ui.ctx(), icon, size) {
            let s = tx.size_vec2();
            let q = s * (size * 1.1 / s.x.max(s.y));
            ui.painter().image(tx.id(), Rect::from_center_size(at, q), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        } else if !icon.is_empty() {
            icons::paint(ui.painter(), at, icon, size, ink);
        }
    };
    if big {
        let h = size + 3.0 + g.size().y;
        pic(ui, mid - vec2(0.0, h / 2.0 - size / 2.0));
        let wide = g.size().x.max(size);
        ui.painter().galley(pos2(mid.x, mid.y - h / 2.0 + size + 3.0), g, c);
        return (mid, vec2(wide, h));
    }
    if over_each_other {
        if text.is_empty() {
            pic(ui, mid);
            return (mid, Vec2::splat(size));
        }
        let s = g.size();
        ui.painter().galley(pos2(mid.x, mid.y - s.y / 2.0), g, c);
        return (mid, s);
    }
    let w = left + g.size().x;
    if !icon.is_empty() {
        pic(ui, mid + u * (-w / 2.0 + size / 2.0));
    }
    let high = g.size().y.max(size);
    let mut s = TextShape::new(mid + u * (-w / 2.0 + left) - v * g.size().y / 2.0, g, c);
    s.angle = turn;
    ui.painter().add(s);
    (mid, vec2(w, high))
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

#[cfg(test)]
mod tests {
    use super::spread;

    #[test]
    fn bands_are_about_as_full() {
        assert_eq!(spread(15, &[5, 9, 14]), [3, 5, 7]);
        assert_eq!(spread(4, &[3, 3]), [2, 2]);
        assert_eq!(spread(5, &[3, 3]), [2, 3]);
        for (a, b, c) in (1..8).flat_map(|a| (1..12).flat_map(move |b| (1..24).map(move |c| (a, b, c)))) {
            for n in a + b + 1..=a + b + c {
                let l = spread(n, &[a, b, c]);
                assert!(l.iter().sum::<usize>() == n && l.iter().zip([a, b, c]).all(|(k, r)| (1..=r).contains(k)), "{n} in {a}, {b}, {c}: {l:?}");
            }
        }
    }
}
