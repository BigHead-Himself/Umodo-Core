//! One picture of the motion: the host (Stax, Idex, or the app itself with a page or a canvas in it), what is
//! around the box, and the moving area over or between them.

use crate::look::{self, App, EXPLORER, IDEX, Info, Pen, Places, STAX};
use crate::motion::{Give, Press, between};
use egui::epaint::ClippedShape;
use egui::{Painter, Rect, Shape, Vec2, pos2, vec2};

/// What the bars and panels around the moving area do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    Cover,
    Push,
    Squeeze,
}

pub const HOWS: [How; 3] = [How::Cover, How::Push, How::Squeeze];

/// What moves (the whole app area, or one inner area) and where its box is (on a page, or on a canvas).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pair {
    pub whole: bool,
    pub canvas: bool,
}

pub const PAIRS: [Pair; 4] = [Pair { whole: true, canvas: false }, Pair { whole: true, canvas: true }, Pair { whole: false, canvas: false }, Pair { whole: false, canvas: true }];

impl Pair {
    pub fn keys(self) -> &'static str {
        match (self.whole, self.canvas) {
            (true, false) => "Esc + left button",
            (true, true) => "Esc + right button",
            (false, false) => "vkC0 + left button",
            (false, true) => "vkC0 + right button",
        }
    }
    fn index(self) -> usize {
        PAIRS.iter().position(|p| *p == self).unwrap()
    }
}

/// The two ends of the motion, and the place between which the host's panels are.
pub struct Ends {
    /// What the moving area fills in full.
    pub full: Rect,
    /// Its box.
    pub hole: Rect,
    /// The inner main area of the page or canvas.
    pub content: Rect,
    /// How large the box is in canvas units (on a canvas).
    pub size: Vec2,
}

pub struct Show {
    pub how: How,
    pub pair: Pair,
    /// 0: in the box, 1: in full.
    pub t: f32,
    pub time: f32,
    pub places: Places,
    /// The box's shape on a canvas, as a share of the area's: (1, 1) right after a jump, anything after someone changed it.
    pub shape: Vec2,
    /// For an app that needs time for every new size: the size it was last drawn for. `None`: it keeps up.
    pub drawn_for: Option<Vec2>,
    pub steps: bool,
    /// How far the page is scrolled: a box can be partly out of sight.
    pub scroll: f32,
}

type Drawn = (Vec<ClippedShape>, Option<Press>);

pub fn split(win: Rect) -> (Rect, Rect, Rect) {
    let bar = Rect::from_min_max(win.min, pos2(win.max.x, win.min.y + 30.0));
    let info = Rect::from_min_max(pos2(win.min.x, bar.max.y), pos2(win.min.x + 320.0, win.max.y));
    (bar, info, Rect::from_min_max(pos2(info.max.x + 5.0, bar.max.y), win.max))
}

impl Show {
    pub fn new() -> Show {
        Show { how: How::Push, pair: PAIRS[0], t: 1.0, time: 0.0, places: Places::default(), shape: vec2(1.0, 1.0), drawn_for: None, steps: true, scroll: 0.0 }
    }

    fn host(&self) -> &'static App {
        if self.pair.canvas { &IDEX } else { &STAX }
    }

    /// The app whose bars and app panel are around it: with an inner area, they stay Explorer's own.
    fn owner(&self) -> &'static App {
        if self.pair.whole { self.host() } else { &EXPLORER }
    }

    pub fn ends(&self, area: Rect) -> Ends {
        let (below, content) = look::room(area, self.owner(), self.host());
        let full = if self.pair.whole { area } else { below };
        let size = full.size() * self.shape;
        let hole = if self.pair.canvas {
            let z = 0.46f32.min((content.width() * 0.62) / full.width());
            Rect::from_center_size(content.center() + vec2(-10.0, -20.0), size * z)
        } else {
            let w = (content.width() - 90.0).min(980.0);
            let x = content.center().x - w / 2.0;
            let y = content.min.y + 214.0 - self.scroll.round();
            Rect::from_min_size(pos2(x, y), vec2(w, (content.height() * 0.5).min(w * 0.62)))
        };
        let hole = Rect::from_min_max(pos2(hole.min.x.round(), hole.min.y.round()), pos2(hole.max.x.round(), hole.max.y.round()));
        Ends { full, hole, content, size }
    }

    /// The picture. `ease`: how far the folder's pictures glide to new places in this step.
    pub fn layers(&mut self, p: &Painter, win: Rect, notes: &[String], ease: f32) -> Vec<Drawn> {
        let (bar, side, area) = split(win);
        let mut out: Vec<Drawn> = Vec::new();
        let mut still = Pen::new(p, win, 1.0);
        still.rect(win, 0.0, look::WINDOW);
        look::window_bar(&mut still, bar);
        still.within(side, |pen| look::info(pen, side, &Info { how: self.how as usize, pair: self.pair.index(), notes }));

        let ends = self.ends(area);
        let now = between(ends.hole, ends.full, self.t);
        // What can be seen of it: at first only what the page shows of the box, at the end all of it.
        // This edge does the pushing, so nothing jumps when the box was cut off by the edge of the page.
        let seen = between(ends.hole.intersect(ends.content), ends.full, self.t);
        // In canvas units the box goes from its own size to the area's, while the camera comes closer.
        let units = ends.size + (ends.full.size() - ends.size) * self.t;
        let (host, owner) = (self.host(), self.owner());
        let tab = if self.pair.whole || self.t < 0.5 { (host.itab, host.hue) } else { (EXPLORER.itab, EXPLORER.hue) };
        // Around an inner area, the app's own bars and panel don't move.
        if !self.pair.whole {
            still.within(area, |pen| look::outer(pen, area, owner, tab, 1.0));
        }
        out.push((still.out, None));

        // At rest, letters are made in exactly their size.
        let steps = self.pair.canvas && self.steps && self.t > 0.0 && self.t < 1.0;
        let place = ends.full;
        if self.t < 1.0 {
            let (lay, at) = if self.how == How::Cover { (place, ends.hole) } else { (Give::of(ends.content, seen).grown(place), now) };
            let squeeze = self.how == How::Squeeze && lay != place;
            let mut chrome = Pen::new(p, if squeeze { lay } else { place }, 1.0);
            let below = if self.pair.whole { look::outer(&mut chrome, lay, owner, tab, 1.0) } else { lay };
            let content = look::inner(&mut chrome, below, host, 1.0);
            let mut around = Pen::new(p, content.intersect(place), 1.0);
            around.steps = steps;
            if self.pair.canvas {
                look::canvas(&mut around, content, if self.how == How::Cover { ends.size } else { units }, at, self.time);
            } else {
                look::page(&mut around, content, ends.hole, at, self.time);
            }
            out.push((around.out, None));
            out.push((chrome.out, squeeze.then_some(Press { lay, place, content: Some(content) })));
        }
        let k = if self.pair.canvas { now.width() / units.x } else { 1.0 };
        // The outline and the shadow lie outside the area, except where it is cut off.
        let out_by = |a: f32, b: f32| if (a - b).abs() < 0.5 { 60.0 } else { 0.0 };
        let around = Rect::from_min_max(
            seen.min - vec2(out_by(seen.min.x, now.min.x), out_by(seen.min.y, now.min.y)),
            seen.max + vec2(out_by(seen.max.x, now.max.x), out_by(seen.max.y, now.max.y)),
        );
        let mut edge = Pen::new(p, place.intersect(around), 1.0);
        look::frame(&mut edge, now, self.t, self.how == How::Cover);
        out.push((edge.out, None));
        // An app that is late is shown as it was drawn last, stretched to where the edge is now.
        let drawn = self.drawn_for.map(|d| Rect::from_min_size(now.min, d * k)).filter(|d| d.size() != now.size());
        let lay = drawn.unwrap_or(now);
        let mut moving = Pen::new(p, if drawn.is_some() { lay } else { seen }, k);
        moving.steps = steps;
        look::explorer(&mut moving, lay, self.pair.whole, if self.pair.canvas { 1.0 } else { self.t }, &mut self.places, ease);
        out.push((moving.out, drawn.map(|lay| Press { lay, place: now, content: None })));
        out
    }

    /// Only the app, as it is without any of this.
    pub fn alone(&mut self, p: &Painter, win: Rect, notes: &[String]) -> Vec<Drawn> {
        let (bar, side, area) = split(win);
        let mut pen = Pen::new(p, win, 1.0);
        pen.rect(win, 0.0, look::WINDOW);
        look::window_bar(&mut pen, bar);
        pen.within(side, |pen| look::info(pen, side, &Info { how: self.how as usize, pair: self.pair.index(), notes }));
        look::explorer(&mut pen, area, true, 1.0, &mut self.places, 1.0);
        vec![(pen.out, None)]
    }
}

/// Paints the layers. What is squeezed is made into triangles first, and their corners are moved.
/// All text has been laid out before, so the letters' texture no longer changes.
pub fn paint(p: &Painter, layers: Vec<Drawn>) {
    let scale = p.ctx().pixels_per_point();
    for (shapes, press) in layers {
        match press {
            None => {
                for s in shapes {
                    p.with_clip_rect(s.clip_rect).add(s.shape);
                }
            }
            Some(press) => {
                for part in p.ctx().tessellate(shapes, scale) {
                    if let egui::epaint::Primitive::Mesh(mut m) = part.primitive {
                        for v in &mut m.vertices {
                            v.pos = press.at(v.pos);
                        }
                        let clip = Rect::from_min_max(press.at(part.clip_rect.min), press.at(part.clip_rect.max));
                        p.with_clip_rect(clip.intersect(press.place)).add(Shape::mesh(m));
                    }
                }
            }
        }
    }
}
