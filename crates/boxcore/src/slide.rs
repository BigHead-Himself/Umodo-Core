//! The way between a canvas and a page. The boxes that are in both move from their place in one to their place in the other,
//! and their text flows into the width in between. Both show the same text, so it is drawn only once on the way.

use crate::edit::{Editor, Lend};
use crate::page::{Boxed, Kind, Page};
use egui::epaint::{ClippedShape, RectShape, shape_transform::adjust_colors};
use egui::layers::ShapeIdx;
use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, lerp, pos2, vec2};
use metalcore::theme::th;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// How a box lies at one of the two ends. Distances in it are those of its real size.
#[derive(Clone, Debug)]
pub struct Pose {
    pub key: u64,
    /// On the screen, also where it can't be seen.
    pub r: Rect,
    pub z: f32,
    /// From its upper left corner to its title, from there to its lines, and the room beside those.
    pub title: Vec2,
    pub gap: f32,
    pub side: f32,
    /// Where its lines begin if it has no title.
    pub top: f32,
    /// How large its title is written.
    pub size: f32,
    /// Where the file is, on the screen, if there is nothing else in it.
    pub file: Option<Rect>,
    /// How far it is scrolled.
    pub down: f32,
    /// Its lines show: it isn't folded away.
    pub open: bool,
    /// It is there. Otherwise it waits in a branch that is folded away, and its place is that of the box it is in.
    pub there: bool,
    pub ground: Color32,
    pub edge: Color32,
    /// The ground of its title.
    pub head: Color32,
    pub round: f32,
    pub shadow: bool,
    pub shapes: Shapes,
}

/// Which shapes of a picture belong to a box.
#[derive(Clone, Debug, Default)]
pub struct Shapes {
    pub all: Range<usize>,
    /// What stands for it while it is too far away to be read.
    pub sign: Range<usize>,
    /// Its number, and what one takes hold of it with.
    pub more: [Range<usize>; 2],
}

impl Shapes {
    fn from(&mut self, n: usize) {
        for r in [&mut self.all, &mut self.sign].into_iter().chain(&mut self.more) {
            *r = r.start.saturating_sub(n)..r.end.saturating_sub(n);
        }
    }
}

/// How many shapes there are by now in the layer that this draws into.
pub fn drawn(ui: &Ui) -> usize {
    ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.next_idx().0))
}

fn put(ui: &Ui, clip: Rect, shape: Shape) {
    ui.ctx().graphics_mut(|g| {
        g.entry(ui.layer_id()).add(clip, shape);
    });
}

fn fade(s: &mut Shape, by: f32) {
    match s {
        Shape::Text(t) => t.opacity_factor *= by,
        Shape::Vec(l) => l.iter_mut().for_each(|s| fade(s, by)),
        Shape::Noop | Shape::Callback(_) => {}
        s => adjust_colors(s, move |c| {
            if *c != Color32::PLACEHOLDER {
                *c = c.gamma_multiply(by);
            }
        }),
    }
}

/// Moves a shape along with its box: as far as the part of the box moves that it is at.
fn follow(s: &mut Shape, from: Rect, to: Rect) {
    let place = |p: Pos2| to.min + (p - from.min) * to.size() / from.size().max(Vec2::splat(1.0));
    match s {
        Shape::Vec(l) => l.iter_mut().for_each(|s| follow(s, from, to)),
        Shape::Rect(r) => r.rect = Rect::from_min_max(place(r.rect.min), place(r.rect.max)),
        Shape::LineSegment { points, .. } => points.iter_mut().for_each(|p| *p = place(*p)),
        s => {
            let c = s.visual_bounding_rect().center();
            if c.is_finite() {
                s.translate(place(c) - c);
            }
        }
    }
}

/// What a canvas or a page looked like, and where its boxes lay.
#[derive(Default)]
pub struct Shot {
    shapes: Vec<ClippedShape>,
    /// Parts of other apps in it. They are painted by others, so they can't fade.
    parts: Vec<(usize, ClippedShape)>,
    pub poses: Vec<Pose>,
}

impl Shot {
    /// Everything that was drawn here since there were `from` shapes. `away`: none of it is shown now.
    pub fn take(ui: &Ui, from: usize, mut poses: Vec<Pose>, away: bool) -> Shot {
        let ground = th(ui).c.inset;
        let mut parts = vec![];
        let shapes: Vec<ClippedShape> = ui.ctx().graphics_mut(|g| {
            let l = g.entry(ui.layer_id());
            let mut all: Vec<ClippedShape> = l.all_entries().skip(from).cloned().collect();
            for (n, s) in all.iter_mut().enumerate() {
                if let Shape::Callback(c) = &s.shape {
                    let r = c.rect;
                    parts.push((n, s.clone()));
                    s.shape = RectShape::filled(r, 0.0, ground).into();
                }
                if away {
                    l.reset_shape(ShapeIdx(from + n));
                }
            }
            all
        });
        poses.iter_mut().for_each(|p| p.shapes.from(from));
        Shot { shapes, parts, poses }
    }

    pub fn pose(&self, key: u64) -> Option<&Pose> {
        self.poses.iter().find(|p| p.key == key)
    }

    /// Draws some of the shapes, so strongly. `go`: where their box was, and where it is now.
    fn some(&self, ui: &Ui, of: impl Iterator<Item = usize>, by: f32, go: Option<(Rect, Rect)>) {
        if by <= 0.0 {
            return;
        }
        let room = ui.clip_rect();
        for s in of.filter_map(|n| self.shapes.get(n)) {
            let clip = if go.is_some() { room } else { s.clip_rect.intersect(room) };
            if matches!(s.shape, Shape::Noop) || !clip.is_positive() {
                continue;
            }
            let mut x = s.shape.clone();
            if by < 1.0 {
                fade(&mut x, by);
            }
            if let Some((from, to)) = go {
                follow(&mut x, from, to);
            }
            put(ui, clip, x);
        }
    }

    /// All of it, as it was.
    pub fn all(&self, ui: &Ui) {
        self.some(ui, 0..self.shapes.len(), 1.0, None);
    }

    fn of(&self, l: &HashSet<u64>) -> Vec<bool> {
        let mut out = vec![false; self.shapes.len()];
        for n in self.poses.iter().filter(|p| l.contains(&p.key)).flat_map(|p| p.shapes.more.iter().cloned().flatten().chain(p.shapes.all.clone())) {
            if let Some(x) = out.get_mut(n) {
                *x = true;
            }
        }
        out
    }

    /// Parts of other apps only go on as long as they are shown. So they are, where nobody sees it: under all else.
    pub fn parts(&self, ui: &Ui, without: &HashSet<u64>) {
        let off = self.of(without);
        for (n, s) in self.parts.iter().filter(|(n, _)| !off[*n]) {
            debug_assert!(*n < self.shapes.len());
            put(ui, s.clip_rect.intersect(ui.clip_rect()), s.shape.clone());
        }
    }

    /// What doesn't belong to one of these boxes. `by`: how strongly it is drawn.
    fn rest(&self, ui: &Ui, without: &HashSet<u64>, by: f32) {
        let off = self.of(without);
        self.some(ui, (0..self.shapes.len()).filter(|n| !off[*n]), by, None);
    }
}

/// What lies on the way: how it is at both ends.
pub struct Way {
    pub canvas: Shot,
    pub page: Shot,
    /// How much higher a box is than what is in it: on the canvas, and on the page.
    spare: HashMap<u64, [f32; 2]>,
}

/// Starts slowly and ends slowly.
fn ease(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

fn part(x: f32, from: f32, to: f32) -> f32 {
    ((x - from) / (to - from)).clamp(0.0, 1.0)
}

impl Way {
    pub fn new(canvas: Shot, page: Shot) -> Way {
        Way { canvas, page, spare: HashMap::new() }
    }

    /// Draws all of it, so far from the canvas (0) to the page (1). `new`: what opens is the page, and not the canvas.
    pub fn show(&mut self, ui: &mut Ui, e: &mut Editor, p: &Page, far: f32, new: bool, lend: &mut dyn Lend) {
        let k = ease(far.clamp(0.0, 1.0));
        let t = th(ui);
        let room = ui.clip_rect();
        let both: HashSet<u64> = self.canvas.poses.iter().map(|c| c.key).filter(|k| self.page.pose(*k).is_some()).collect();
        if new { &self.page } else { &self.canvas }.parts(ui, &both);
        ui.painter().rect_filled(room, 0.0, t.c.main);
        self.canvas.rest(ui, &both, 1.0 - k);
        self.page.rest(ui, &both, k);
        let boxes = p.boxes();
        e.begin();
        e.moving = true;
        // As they lie on top of each other on the canvas.
        for n in 0..self.canvas.poses.len() {
            let c = &self.canvas.poses[n];
            if let (Some(g), Some(b)) = (self.page.pose(c.key), boxes.iter().find(|b| b.key == c.key)) {
                let r = Rect::from_min_max(c.r.min.lerp(g.r.min, k), c.r.max.lerp(g.r.max, k));
                if b.own.end <= p.blocks.len() && r.expand2(vec2(3.0, 40.0)).intersects(room) {
                    let (c, g) = (c.clone(), g.clone());
                    self.one(ui, e, p, b, &c, &g, k, lend);
                }
            }
        }
        e.moving = false;
        e.grown = None;
        e.begin();
    }

    /// The title and the lines, from `at` on. How high they are at their real size.
    #[allow(clippy::too_many_arguments)]
    fn lines(ui: &mut Ui, e: &mut Editor, p: &Page, b: &Boxed, l: &Lies, at: Pos2, wide: f32, lend: &mut dyn Lend) -> f32 {
        let z = l.z;
        let mut y = at.y + l.top * z;
        if !p.blocks[b.own.start].text.is_empty() {
            e.grown = Some((l.size, l.k));
            y = at.y + l.title.y * z;
            y += e.title(ui, p, b, pos2(at.x + l.title.x * z, y), (wide - l.title.x - l.side).max(20.0), z) + l.gap * z;
        }
        if l.open > 0.0 && b.own.len() > 1 {
            e.grown = Some((l.size, l.k));
            ui.scope(|ui| {
                ui.multiply_opacity(l.open);
                y += l.open * e.body(ui, p, b, pos2(at.x + l.side * z, y), (wide - 2.0 * l.side).max(60.0), z, lend, &mut false, &mut vec![]);
            });
        }
        e.grown = None;
        (y - at.y) / z
    }

    #[allow(clippy::too_many_arguments)]
    fn one(&mut self, ui: &mut Ui, e: &mut Editor, p: &Page, b: &Boxed, c: &Pose, g: &Pose, k: f32, lend: &mut dyn Lend) {
        let room = ui.clip_rect();
        let mid = |a: f32, b: f32| lerp(a..=b, k);
        // Only what is in sight at both ends flows. All else keeps the lines that it has where it can be seen.
        let wide = match (c.there && c.r.intersects(room), g.there && g.r.intersects(room)) {
            (true, true) => None,
            (true, false) => Some(c.r.width() / c.z),
            _ => Some(g.r.width() / g.z),
        };
        let spare = match self.spare.get(&c.key) {
            Some(s) => *s,
            None => {
                let far = pos2(-90000.0, -90000.0);
                let mut of = |o: &Pose, k: f32| {
                    let at = UiBuilder::new().max_rect(Rect::from_min_size(far, vec2(o.r.width() / o.z, 10.0))).invisible();
                    let h = ui.scope_builder(at, |ui| {
                        ui.set_clip_rect(Rect::NOTHING);
                        Way::lines(ui, e, p, b, &Lies::between(c, g, k).real(), far, wide.unwrap_or(o.r.width() / o.z), lend)
                    });
                    o.r.height() / o.z - h.inner
                };
                let s = [of(c, 0.0), of(g, 1.0)];
                self.spare.insert(c.key, s);
                s
            }
        };
        let l = Lies::between(c, g, k);
        let z = l.z;
        let r = Rect::from_min_max(c.r.min.lerp(g.r.min, k), c.r.max.lerp(g.r.max, k));
        // What comes out of a folded branch isn't there at first.
        let strong = mid(f32::from(c.there), f32::from(g.there));
        let words = if c.shapes.sign.is_empty() { 1.0 } else { part(k, 0.2, 0.6) };
        let round = mid(c.round, g.round);
        let wide = wide.unwrap_or(r.width() / z);
        ui.scope_builder(UiBuilder::new().id_salt(("on its way", c.key)).max_rect(r), |ui| {
            ui.multiply_opacity(strong);
            let painter = ui.painter().clone();
            let (shade, ground, head) = (painter.add(Shape::Noop), painter.add(Shape::Noop), painter.add(Shape::Noop));
            let (from, mut r) = (r.min - vec2(0.0, l.down * z), r);
            let extra = mid(spare[0] * c.z, spare[1] * g.z);
            if let (Some(a), Some(o)) = (c.file, g.file) {
                // A file that is alone in its box.
                let q = Rect::from_min_max(a.min.lerp(o.min, k), a.max.lerp(o.max, k));
                if let Some(x) = p.blocks[b.own.start + 1..b.own.end].iter().find(|x| matches!(x.kind, Kind::Embed | Kind::Metal)) {
                    ui.scope(|ui| {
                        ui.multiply_opacity(words * l.open);
                        ui.set_clip_rect(room.intersect(r));
                        lend.draw(ui, x, q, z, false);
                    });
                }
                ui.multiply_opacity(part(k, 0.5, 1.0));
                if !p.blocks[b.own.start].text.is_empty() {
                    e.grown = Some((l.size, l.k));
                    e.title(ui, p, b, r.min + g.title * z, (wide - g.title.x - g.side).max(20.0), z);
                    e.grown = None;
                }
            } else {
                ui.scope(|ui| {
                    ui.multiply_opacity(words);
                    let mut clip = r.expand(1.0);
                    if extra < -1.0 {
                        // There is more in it than it shows: how high it is now has to be known first.
                        let far = pos2(-90000.0, -90000.0);
                        let h = ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_size(far, vec2(wide, 10.0))).invisible(), |ui| {
                            ui.set_clip_rect(Rect::NOTHING);
                            Way::lines(ui, e, p, b, &l.real(), far, wide, lend)
                        });
                        clip.max.y = r.min.y + h.inner * z + extra;
                    } else {
                        clip.max.y = f32::INFINITY;
                    }
                    ui.set_clip_rect(room.intersect(clip));
                    let h = Way::lines(ui, e, p, b, &l, from, wide, lend);
                    r.max.y = r.min.y + (h * z + extra).max(4.0);
                });
            }
            if c.shadow {
                painter.set(shade, RectShape::filled(r.translate(vec2(0.0, 2.0 * z)).expand(1.0), round, Color32::from_black_alpha((60.0 * (1.0 - k)) as u8)));
            }
            // Boxes cross on their way, so they keep their ground until the end.
            painter.set(ground, RectShape::new(r.expand(1.0 - k), round, c.ground.lerp_to_gamma(g.ground, k * k * k), Stroke::new(1.0, c.edge.lerp_to_gamma(g.edge, k)), StrokeKind::Inside));
            let fill = c.head.lerp_to_gamma(g.head, k);
            if fill.a() > 0 && g.head.a() > 0 {
                // As high as on the page: the title, and a little more.
                let top = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + (l.title.y + e.headed) * z + 4.0 * z)).intersect(r).shrink(1.0);
                let n = round.round() as u8;
                painter.set(head, RectShape::filled(top, CornerRadius { nw: n, ne: n, sw: 0, se: 0 }, fill));
            }
            // What it is held with at either end goes at once, and comes at the very end.
            for (shot, o, by) in [(&self.canvas, c, 1.0 - part(k, 0.0, 0.1)), (&self.page, g, part(k, 0.9, 1.0))] {
                shot.some(ui, o.shapes.more.iter().cloned().flatten(), by * strong, Some((o.r, r)));
            }
            self.canvas.some(ui, c.shapes.sign.clone(), (1.0 - part(k, 0.0, 0.4)) * strong, Some((c.r, r)));
        });
    }
}

/// How what is in a box lies somewhere on its way.
#[derive(Clone, Copy)]
struct Lies {
    k: f32,
    z: f32,
    title: Vec2,
    gap: f32,
    side: f32,
    top: f32,
    size: f32,
    down: f32,
    open: f32,
}

impl Lies {
    fn between(c: &Pose, g: &Pose, k: f32) -> Lies {
        let mid = |a: f32, b: f32| lerp(a..=b, k);
        Lies {
            k,
            z: c.z.max(0.01).powf(1.0 - k) * g.z.max(0.01).powf(k),
            title: c.title + (g.title - c.title) * k,
            gap: mid(c.gap, g.gap),
            side: mid(c.side, g.side),
            top: mid(c.top, g.top),
            size: mid(c.size, g.size),
            down: mid(c.down, g.down),
            open: mid(f32::from(c.open), f32::from(g.open)),
        }
    }

    /// The same at its real size.
    fn real(self) -> Lies {
        Lies { z: 1.0, ..self }
    }
}
