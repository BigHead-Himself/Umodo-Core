//! What is on the screen: bars and edge panels in the colours of the prototype shell (`config/theme.yaml`),
//! a folder of pictures (Explorer), a page (Stax) and a canvas (Idex). All of it is laid out again for every
//! picture, at any size and any scale `k`.

use egui::epaint::ClippedShape;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const WINDOW: Color32 = rgb(7, 9, 12);
const CONTENT: Color32 = rgb(23, 27, 34);
const BAR: Color32 = rgb(15, 58, 48);
const IBAR: Color32 = rgb(42, 31, 77);
const PANEL: Color32 = rgb(11, 42, 35);
const IPANEL: Color32 = rgb(31, 23, 56);
const TEXT: Color32 = rgb(231, 233, 238);
const DIM: Color32 = rgb(150, 156, 170);
const MINT: Color32 = rgb(0, 242, 170);
const PURPLE: Color32 = rgb(176, 139, 255);
const ORANGE: Color32 = rgb(255, 160, 60);
const FIELD: Color32 = rgb(38, 44, 56);

/// Collects shapes, so that they can be cut or pressed together before they are drawn.
pub struct Pen {
    p: Painter,
    pub clip: Rect,
    /// The scale: 1 on a page, the zoom on a canvas.
    pub k: f32,
    /// While a canvas moves, its letters are taken from a few sizes and scaled to the one needed.
    pub steps: bool,
    pub out: Vec<ClippedShape>,
}

/// The sizes letters are made in while they move: each 19 % larger than the one before.
const STEP: f32 = 1.189_207_1;

impl Pen {
    pub fn new(p: &Painter, clip: Rect, k: f32) -> Pen {
        Pen { p: p.clone(), clip, k, steps: false, out: Vec::new() }
    }

    pub fn add(&mut self, s: impl Into<Shape>) {
        if self.clip.is_positive() {
            self.out.push(ClippedShape::new(self.clip, s.into()));
        }
    }

    /// Draws with a narrower clip.
    pub fn within<R>(&mut self, r: Rect, f: impl FnOnce(&mut Pen) -> R) -> R {
        let was = self.clip;
        self.clip = was.intersect(r);
        let out = f(self);
        self.clip = was;
        out
    }

    pub fn rect(&mut self, r: Rect, round: f32, c: Color32) {
        self.add(Shape::rect_filled(r, round * self.k, c));
    }

    pub fn edge(&mut self, r: Rect, round: f32, w: f32, c: Color32, kind: StrokeKind) {
        self.add(Shape::rect_stroke(r, round * self.k, Stroke::new(w * self.k, c), kind));
    }

    pub fn dot(&mut self, at: Pos2, r: f32, c: Color32) {
        self.add(Shape::circle_filled(at, r * self.k, c));
    }

    /// The size letters are made in, and what is left to scale.
    fn made(&self, size: f32) -> (f32, f32) {
        if !self.steps {
            return (size, 1.0);
        }
        let made = STEP.powf(size.log(STEP).ceil());
        (made, size / made)
    }

    fn galley(&mut self, at: Pos2, g: std::sync::Arc<egui::Galley>, scale: f32, c: Color32) {
        let mut s = Shape::galley(if scale == 1.0 { at } else { Pos2::ZERO }, g, c);
        if scale != 1.0 {
            s.transform(egui::emath::TSTransform::new(at.to_vec2(), scale));
        }
        self.add(s);
    }

    pub fn text(&mut self, at: Pos2, a: Align2, size: f32, c: Color32, s: &str) -> Rect {
        let size = size * self.k;
        if size < 2.5 || !self.clip.is_positive() {
            return Rect::from_min_size(at, Vec2::ZERO);
        }
        let (made, scale) = self.made(size);
        let g = self.p.layout_no_wrap(s.to_string(), FontId::proportional(made), c);
        let r = a.anchor_size(at, g.size() * scale);
        self.galley(r.min, g, scale, c);
        r
    }

    /// A paragraph; gives its height.
    pub fn para(&mut self, at: Pos2, width: f32, size: f32, c: Color32, s: &str) -> f32 {
        let size = size * self.k;
        if size < 2.5 || width < 10.0 {
            return 0.0;
        }
        let (made, scale) = self.made(size);
        let mut job = egui::text::LayoutJob::simple(s.to_string(), FontId::proportional(made), c, width / scale);
        for part in &mut job.sections {
            part.format.line_height = Some(made * 1.5);
        }
        let g = self.p.layout_job(job);
        let h = g.size().y * scale;
        self.galley(at, g, scale, c);
        h
    }

    fn slider(&mut self, r: Rect, label: &str, value: f32, c: Color32) {
        let k = self.k;
        self.text(r.min, Align2::LEFT_TOP, 13.0, DIM, label);
        let y = r.min.y + 25.0 * k;
        self.rect(Rect::from_min_max(pos2(r.min.x, y), pos2(r.max.x, y + 5.0 * k)), 2.5, FIELD);
        let x = r.min.x + r.width() * value;
        self.rect(Rect::from_min_max(pos2(r.min.x, y), pos2(x, y + 5.0 * k)), 2.5, c);
        self.dot(pos2(x, y + 2.5 * k), 7.0, TEXT);
    }

    fn check(&mut self, at: Pos2, on: bool, label: &str, c: Color32) {
        let k = self.k;
        let b = Rect::from_min_size(at, vec2(15.0, 15.0) * k);
        self.rect(b, 3.0, if on { c } else { FIELD });
        if on {
            let q = |x: f32, y: f32| b.min + vec2(x, y) * k;
            self.add(Shape::line(vec![q(3.5, 7.5), q(6.5, 10.5), q(11.5, 4.5)], Stroke::new(1.8 * k, WINDOW)));
        }
        self.text(b.right_center() + vec2(8.0 * k, 0.0), Align2::LEFT_CENTER, 13.0, TEXT, label);
    }
}

// ----- the chrome: bars and edge panels ----------------------------------------------------------

#[derive(Clone, Copy)]
pub enum Row {
    Pick(&'static str, bool),
    Tick(&'static str, bool),
    Slide(&'static str, f32),
}

#[derive(Clone, Copy)]
pub struct Panel {
    pub w: f32,
    pub sections: &'static [(&'static str, &'static [Row])],
}

/// An app, as far as it can be seen: its tabs, its panel, and the panels of its inner area.
#[derive(Clone, Copy)]
pub struct App {
    pub name: &'static str,
    pub hue: f32,
    pub atabs: &'static [(&'static str, f32)],
    pub apnl: Panel,
    pub itab: &'static str,
    pub left: Option<Panel>,
    pub right: Option<Panel>,
}

use Row::*;

pub const EXPLORER: App = App {
    name: "Explorer",
    hue: 35.0,
    atabs: &[("Explorer", 35.0), ("Mosheets", 145.0)],
    apnl: Panel { w: 190.0, sections: &[("Places", &[Pick("Pictures", true), Pick("Notes", false), Pick("Recordings", false), Pick("Downloads", false)]), ("Tags", &[Tick("coast", true), Tick("mountains", false), Tick("family", false)])] },
    itab: "Contents",
    left: None,
    right: Some(Panel { w: 220.0, sections: &[("View", &[Slide("Size", 0.42), Slide("Space between", 0.3)]), ("Infos", &[Tick("Name", true), Tick("Date", true), Tick("Camera", false), Tick("Size on disk", false)])] }),
};

pub const STAX: App = App {
    name: "Stax",
    hue: 265.0,
    atabs: &[("Stax", 265.0)],
    apnl: Panel { w: 210.0, sections: &[("Staks", &[Pick("The coast", true), Pick("Recipes", false), Pick("Essay on rain", false), Pick("Shopping", false)]), ("Search", &[Tick("Titles only", true), Tick("Whole words", false)])] },
    itab: "Page",
    left: Some(Panel { w: 180.0, sections: &[("Outline", &[Pick("The coast", true), Pick("First day", false), Pick("What it cost", false), Pick("Next time", false)])] }),
    right: Some(Panel { w: 230.0, sections: &[("Text", &[Slide("Size", 0.5), Slide("Line height", 0.35), Tick("Justify", false)]), ("Box", &[Slide("Width", 0.8), Tick("Border", true), Tick("Pinned", false)])] }),
};

pub const IDEX: App = App {
    name: "Idex",
    hue: 205.0,
    atabs: &[("Idex", 205.0)],
    apnl: Panel { w: 210.0, sections: &[("Ideks", &[Pick("Holidays", true), Pick("House", false), Pick("Garden", false)]), ("Boxes", &[Pick("Pictures", false), Pick("Costs", false), Pick("Route", false)])] },
    itab: "Canvas",
    left: Some(Panel { w: 150.0, sections: &[("Tools", &[Pick("Select", true), Pick("Draw", false), Pick("Wire", false), Pick("Box", false)])] }),
    right: Some(Panel { w: 230.0, sections: &[("Canvas", &[Slide("Zoom", 0.45), Tick("Dots", true), Tick("Lock in Place", false)]), ("Wire", &[Slide("Width", 0.3), Tick("Arrow", true)])] }),
};

pub const ATBAR: f32 = 30.0;
pub const ITBAR: f32 = 28.0;

pub fn hue(h: f32, s: f32, v: f32) -> Color32 {
    egui::ecolor::Hsva::new(h / 360.0, s, v, 1.0).into()
}

fn cut_top(r: &mut Rect, h: f32) -> Rect {
    let out = Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + h));
    r.min.y += h;
    out
}

fn bar(pen: &mut Pen, r: Rect, inner: bool, tabs: &[(&str, f32)], letter: char) {
    let k = pen.k;
    let accent = if inner { PURPLE } else { MINT };
    pen.rect(r, 0.0, if inner { IBAR } else { BAR });
    let icon = Rect::from_center_size(pos2(r.min.x + 24.0 * k, r.center().y), vec2(17.0, 17.0) * k);
    pen.edge(icon, 4.0, 1.4, accent.gamma_multiply(0.6), StrokeKind::Inside);
    pen.text(icon.center(), Align2::CENTER_CENTER, 12.0, accent.gamma_multiply(0.8), &letter.to_string());
    let mut x = r.min.x + 44.0 * k;
    for (n, (name, h)) in tabs.iter().enumerate() {
        let tab = Rect::from_min_max(pos2(x, r.min.y + 3.0 * k), pos2(x + 118.0 * k, r.max.y));
        pen.rect(tab, 5.0, if n == 0 { hue(*h, 0.62, 0.17) } else { hue(*h, 0.6, 0.05) });
        pen.rect(Rect::from_center_size(pos2(tab.min.x + 12.0 * k, tab.center().y), vec2(8.0, 8.0) * k), 2.0, hue(*h, 0.55, 0.9));
        pen.text(pos2(tab.min.x + 23.0 * k, tab.center().y), Align2::LEFT_CENTER, 13.0, if n == 0 { TEXT } else { DIM }, name);
        x += 122.0 * k;
    }
    pen.text(pos2(x + 10.0 * k, r.center().y), Align2::CENTER_CENTER, 17.0, DIM, "+");
    let eye = pos2(r.max.x - 22.0 * k, r.center().y);
    pen.add(Shape::circle_stroke(eye, 7.5 * k, Stroke::new(1.4 * k, DIM)));
    pen.dot(eye, 2.4, DIM);
}

fn panel(pen: &mut Pen, r: Rect, inner: bool, p: &Panel, at_left: bool) {
    let k = pen.k;
    let accent = if inner { PURPLE } else { MINT };
    pen.rect(r, 0.0, if inner { IPANEL } else { PANEL });
    let content = Rect::from_min_max(r.min + vec2(9.0, 8.0) * k, r.max - vec2(9.0, 8.0) * k);
    pen.within(r, |pen| {
        let mut y = content.min.y;
        for (title, rows) in p.sections {
            let head = Rect::from_min_size(pos2(content.min.x, y), vec2(content.width(), 24.0 * k));
            pen.rect(head, 4.0, Color32::from_white_alpha(20));
            pen.text(head.left_center() + vec2(9.0 * k, 0.0), Align2::LEFT_CENTER, 13.0, TEXT, title);
            y += 34.0 * k;
            for row in *rows {
                let x = content.min.x + 8.0 * k;
                let wide = content.width() - 16.0 * k;
                match row {
                    Pick(s, on) => {
                        let b = Rect::from_min_size(pos2(content.min.x + 2.0 * k, y - 3.0 * k), vec2(content.width() - 4.0 * k, 24.0 * k));
                        if *on {
                            pen.rect(b, 4.0, accent.gamma_multiply(0.22));
                        }
                        pen.text(b.left_center() + vec2(9.0 * k, 0.0), Align2::LEFT_CENTER, 13.0, if *on { TEXT } else { DIM }, s);
                        y += 27.0 * k;
                    }
                    Tick(s, on) => {
                        pen.check(pos2(x, y), *on, s, accent);
                        y += 27.0 * k;
                    }
                    Slide(s, v) => {
                        pen.slider(Rect::from_min_size(pos2(x, y), vec2(wide, 30.0 * k)), s, *v, accent);
                        y += 45.0 * k;
                    }
                }
            }
            y += 10.0 * k;
        }
    });
    let x = if at_left { r.max.x } else { r.min.x };
    pen.rect(Rect::from_center_size(pos2(x, r.center().y), vec2(5.0, 96.0) * k), 2.5, accent.gamma_multiply(0.55));
}

/// The app's own bars and panel; gives what is left below the inner tab bar.
/// `wide` is how wide the panel is, as a share of its normal width.
pub fn outer(pen: &mut Pen, r: Rect, app: &App, itab: (&str, f32), wide: f32) -> Rect {
    let k = pen.k;
    let mut r = r;
    let b = cut_top(&mut r, ATBAR * k);
    bar(pen, b, false, app.atabs, app.name.chars().next().unwrap());
    let p = Rect::from_min_max(r.min, pos2(r.min.x + app.apnl.w * wide * k, r.max.y));
    panel(pen, p, false, &app.apnl, true);
    r.min.x = p.max.x;
    let b = cut_top(&mut r, ITBAR * k);
    bar(pen, b, true, &[itab], itab.0.chars().next().unwrap());
    r
}

/// The panels of an inner area; gives the inner main area.
pub fn inner(pen: &mut Pen, r: Rect, app: &App, wide: f32) -> Rect {
    let k = pen.k;
    let mut r = r;
    if let Some(p) = &app.left {
        let w = p.w * wide * k;
        panel(pen, Rect::from_min_max(r.min, pos2(r.min.x + w, r.max.y)), true, p, true);
        r.min.x += w;
    }
    if let Some(p) = &app.right {
        let w = p.w * wide * k;
        panel(pen, Rect::from_min_max(pos2(r.max.x - w, r.min.y), r.max), true, p, false);
        r.max.x -= w;
    }
    r
}

/// What `outer` and `inner` leave, without drawing: below the inner tab bar, and the inner main area.
pub fn room(r: Rect, app: &App, inside: &App) -> (Rect, Rect) {
    let below = Rect::from_min_max(pos2(r.min.x + app.apnl.w, r.min.y + ATBAR + ITBAR), r.max);
    let w = |p: Option<Panel>| p.map_or(0.0, |p| p.w);
    (below, Rect::from_min_max(pos2(below.min.x + w(inside.left), below.min.y), pos2(below.max.x - w(inside.right), below.max.y)))
}

// ----- Explorer: a folder of pictures ----------------------------------------------------------------

/// Where each picture of the folder was drawn last, relative to the folder's corner: they glide to a new place.
#[derive(Default, Clone)]
pub struct Places(Vec<Pos2>);

const NAMES: [&str; 12] = ["Bay at noon", "Old harbour", "Dunes", "Lighthouse", "Fog", "Two boats", "Low tide", "Cliffs", "Market", "Rain", "The long pier", "Last evening"];

fn thumb(pen: &mut Pen, r: Rect, n: usize) {
    let h = (n as f32 * 47.0 + 190.0) % 360.0;
    let k = pen.k;
    pen.within(r, |pen| {
        pen.rect(r, 6.0, hue(h, 0.42, 0.62));
        pen.dot(pos2(r.min.x + r.width() * (0.2 + 0.6 * ((n * 7 % 10) as f32 / 10.0)), r.min.y + r.height() * 0.3), 11.0, hue(h + 40.0, 0.25, 0.98));
        for (i, (a, b, v)) in [(0.0, 0.72, 0.42), (0.45, 0.6, 0.30)].into_iter().enumerate() {
            let shift = ((n * 13 + i * 5) % 9) as f32 / 30.0;
            let q = |x: f32, y: f32| pos2(r.min.x + r.width() * x, r.min.y + r.height() * y);
            pen.add(Shape::convex_polygon(vec![q(a - 0.25, 1.05), q(a + 0.22 + shift, b - shift * 0.5), q(a + 0.8, 1.05)], hue(h + 15.0, 0.5, v), Stroke::NONE));
        }
        pen.edge(r, 6.0, 1.0, Color32::from_black_alpha(90), StrokeKind::Inside);
    });
    let _ = k;
}

/// The folder. `ease` is how much of the way to its new place a picture glides in this step (1: all of it).
fn folder(pen: &mut Pen, r: Rect, places: &mut Places, ease: f32) {
    let k = pen.k;
    pen.rect(r, 0.0, CONTENT);
    pen.within(r, |pen| {
        let head = Rect::from_min_size(r.min + vec2(14.0, 10.0) * k, vec2(r.width() - 28.0 * k, 28.0 * k));
        pen.rect(head, 5.0, FIELD);
        pen.text(head.left_center() + vec2(10.0 * k, 0.0), Align2::LEFT_CENTER, 13.0, DIM, "Pictures  >  The coast");
        let area = Rect::from_min_max(pos2(r.min.x + 14.0 * k, head.max.y + 12.0 * k), r.max - vec2(14.0, 0.0) * k);
        let gap = 14.0 * k;
        let columns = ((area.width() + gap) / (168.0 * k + gap)).floor().max(1.0);
        let w = (area.width() - gap * (columns - 1.0)) / columns;
        let h = 0.68 * w;
        let step = h + 40.0 * k;
        places.0.resize(36, Pos2::ZERO);
        for n in 0..36 {
            let to = pos2((n as f32 % columns) * (w + gap), (n as f32 / columns).floor() * step) / k;
            let at = &mut places.0[n];
            *at = if ease >= 1.0 || (to - *at).length() < 0.4 { to } else { *at + (to - *at) * ease };
            let at = area.min + at.to_vec2() * k;
            if at.y > r.max.y || at.y + step < r.min.y {
                continue;
            }
            thumb(pen, Rect::from_min_size(at, vec2(w, h)), n);
            pen.text(at + vec2(2.0 * k, h + 6.0 * k), Align2::LEFT_TOP, 13.0, TEXT, NAMES[n % 12]);
            pen.text(at + vec2(w - 2.0 * k, h + 7.0 * k), Align2::RIGHT_TOP, 11.5, DIM, &format!("{} Aug", 3 + n % 9));
        }
    });
}

/// Explorer, as a whole app area or as one inner area. `grow` is how far it is from its box to its full size.
pub fn explorer(pen: &mut Pen, r: Rect, whole: bool, grow: f32, places: &mut Places, ease: f32) {
    let wide = 0.72 + 0.28 * grow;
    pen.within(r, |pen| {
        let below = if whole { outer(pen, r, &EXPLORER, (EXPLORER.itab, EXPLORER.hue), wide) } else { r };
        let main = inner(pen, below, &EXPLORER, wide);
        folder(pen, main, places, ease);
    });
}

// ----- Stax: a page ----------------------------------------------------------------------------------

/// The page. `hole` is the place of the box in it, `now` where the box's area is at the moment; what is above and
/// below keeps its distance to it.
pub fn page(pen: &mut Pen, content: Rect, hole: Rect, now: Rect, time: f32) {
    pen.rect(content, 0.0, CONTENT);
    let (x, w) = (hole.min.x, hole.width());
    let up = now.min.y - hole.min.y;
    let down = now.max.y - hole.max.y;
    let y = hole.min.y + up;
    pen.text(pos2(x, y - 178.0), Align2::LEFT_TOP, 34.0, TEXT, "The coast");
    pen.para(pos2(x, y - 122.0), w, 16.0, DIM, "We left on a Tuesday, with the tide going out and the market still open. The pictures are below, as they are in the folder: the box holds Explorer itself, so they can be sorted and opened right here.");
    let y = hole.max.y + down + 26.0;
    let h = pen.para(pos2(x, y), w, 16.0, DIM, "The long pier was closed, which is why there is only one picture of it. On the way back we counted what it had cost, and what it would cost to stay another week.");
    let y = y + h + 22.0;
    pen.text(pos2(x, y), Align2::LEFT_TOP, 24.0, TEXT, "What it cost");
    let b = Rect::from_min_size(pos2(x, y + 44.0), vec2(w, 190.0));
    pen.rect(b, 8.0, rgb(30, 35, 45));
    pen.edge(b, 8.0, 1.0, Color32::from_white_alpha(22), StrokeKind::Inside);
    pen.slider(Rect::from_min_size(b.min + vec2(24.0, 24.0), vec2(w * 0.34, 30.0)), "Days", 0.5 + 0.3 * (time * 0.9).sin(), MINT);
    pen.slider(Rect::from_min_size(b.min + vec2(24.0, 82.0), vec2(w * 0.34, 30.0)), "People", 0.4, PURPLE);
    chart(pen, Rect::from_min_max(pos2(x + w * 0.44, b.min.y + 24.0), b.max - vec2(24.0, 20.0)), 9, time);
}

fn chart(pen: &mut Pen, r: Rect, n: usize, time: f32) {
    let w = r.width() / n as f32;
    for i in 0..n {
        let f = 0.25 + 0.7 * (0.5 + 0.5 * (i as f32 * 0.9 + time * 0.9).sin());
        pen.rect(Rect::from_min_max(pos2(r.min.x + w * (i as f32 + 0.14), r.max.y - r.height() * f), pos2(r.min.x + w * (i as f32 + 0.86), r.max.y)), 3.0, if i % 3 == 1 { MINT } else { PURPLE });
    }
}

// ----- Idex: a canvas ----------------------------------------------------------------------------------

/// The canvas. The box is `full` large in canvas units, and is seen at `now`.
pub fn canvas(pen: &mut Pen, content: Rect, full: Vec2, now: Rect, time: f32) {
    pen.rect(content, 0.0, rgb(20, 18, 28));
    let z = now.width() / full.x;
    let k = pen.k;
    pen.k = z;
    let at = |x: f32, y: f32| pos2(now.min.x + x * z, now.min.y + y * z);
    let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w, h) * z);
    let step = 80.0 * z;
    let mut x = content.min.x + (now.min.x - content.min.x).rem_euclid(step);
    while x < content.max.x {
        let mut y = content.min.y + (now.min.y - content.min.y).rem_euclid(step);
        while y < content.max.y {
            pen.dot(pos2(x, y), 3.6, rgb(48, 44, 66));
            y += step;
        }
        x += step;
    }
    let (w, h) = (full.x, full.y);
    let wire = |pen: &mut Pen, a: Pos2, b: Pos2, c: Color32| {
        let d = ((b.x - a.x).abs() * 0.5).max(100.0 * z);
        let pts = [a, a + vec2(d, 0.0), b - vec2(d, 0.0), b];
        pen.add(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(6.0 * z, c)));
        pen.dot(a, 12.0, c);
        pen.dot(b, 12.0, c);
    };
    wire(pen, at(-240.0, 330.0), at(0.0, 420.0), MINT);
    wire(pen, at(w, 520.0), at(w + 260.0, 420.0), ORANGE);
    wire(pen, at(w, 700.0), at(w + 260.0, 1030.0), PURPLE);
    let card = |pen: &mut Pen, b: Rect, title: &str| {
        pen.rect(b, 20.0, rgb(32, 29, 45));
        let head = Rect::from_min_size(b.min, vec2(b.width(), 66.0 * z));
        pen.rect(head, 20.0, rgb(45, 40, 65));
        pen.edge(b, 20.0, 3.0, rgb(76, 68, 106), StrokeKind::Inside);
        pen.text(head.left_center() + vec2(26.0 * z, 0.0), Align2::LEFT_CENTER, 32.0, TEXT, title);
    };
    let b = r(-1040.0, 60.0, 800.0, 560.0);
    card(pen, b, "Route");
    pen.para(b.min + vec2(30.0, 96.0) * z, b.width() - 60.0 * z, 32.0, DIM, "Tuesday: along the dunes to the old harbour.\nWednesday: the lighthouse, if the fog lifts.\nThursday: by boat, and back before the rain.");
    let b = r(w + 260.0, 160.0, 900.0, 520.0);
    card(pen, b, "What it cost");
    chart(pen, Rect::from_min_max(b.min + vec2(50.0, 100.0) * z, b.max - vec2(50.0, 40.0) * z), 9, time);
    let b = r(w + 260.0, 840.0, 900.0, 420.0);
    card(pen, b, "Next time");
    pen.para(b.min + vec2(30.0, 96.0) * z, b.width() - 60.0 * z, 32.0, DIM, "Go in May, when the pier is open. Ask for the room with the window to the bay.");
    let b = r(120.0, h + 160.0, 1100.0, 430.0);
    card(pen, b, "Sound of the sea");
    for i in 0..60 {
        let v = 0.15 + 0.75 * ((i as f32 * 0.55 + time * 2.0).sin() * (i as f32 * 0.13).cos()).abs();
        let c = pos2(b.min.x + (50.0 + i as f32 * 17.0) * z, b.min.y + 250.0 * z);
        pen.rect(Rect::from_center_size(c, vec2(9.0, 260.0 * v) * z), 4.0, if i < 24 { MINT } else { rgb(80, 74, 108) });
    }
    let b = r(120.0, -560.0, 980.0, 400.0);
    card(pen, b, "Idea");
    pen.para(b.min + vec2(30.0, 96.0) * z, b.width() - 60.0 * z, 32.0, DIM, "One box for every day, and the folder of its pictures in it.");
    pen.k = k;
}

// ----- the area beside it, which never moves ------------------------------------------------------------

pub struct Info<'a> {
    pub how: usize,
    pub pair: usize,
    pub notes: &'a [String],
}

pub fn info(pen: &mut Pen, r: Rect, i: &Info) {
    let mut r = r;
    let b = cut_top(&mut r, ATBAR);
    bar(pen, b, false, &[("Dive and jump", 165.0)], 'D');
    pen.rect(r, 0.0, rgb(17, 21, 27));
    let x = r.min.x + 22.0;
    let mut y = r.min.y + 26.0;
    pen.text(pos2(x, y), Align2::LEFT_TOP, 13.0, DIM, "The bars and panels around it are");
    y += 28.0;
    for (n, (name, what)) in [("Covered", "They hold still under the moving area."), ("Pushed", "The moving area's edge pushes them out."), ("Squeezed", "They get thinner between the two edges.")].into_iter().enumerate() {
        let on = i.how == n;
        let b = Rect::from_min_size(pos2(x - 10.0, y), vec2(r.width() - 24.0, 56.0));
        pen.rect(b, 6.0, if on { MINT.gamma_multiply(0.2) } else { Color32::from_white_alpha(8) });
        pen.text(b.min + vec2(12.0, 8.0), Align2::LEFT_TOP, 18.0, if on { TEXT } else { DIM }, &format!("{}   {name}", n + 1));
        pen.text(b.min + vec2(37.0, 33.0), Align2::LEFT_TOP, 12.5, DIM, what);
        y += 63.0;
    }
    y += 16.0;
    pen.text(pos2(x, y), Align2::LEFT_TOP, 13.0, DIM, "Hold the key and drag");
    y += 28.0;
    for (n, (keys, what)) in [("Esc + left button", "app area and Stax's page"), ("Esc + right button", "app area and Idex's canvas"), ("vkC0 + left button", "inner area and page"), ("vkC0 + right button", "inner area and canvas")].into_iter().enumerate() {
        let on = i.pair == n;
        let b = Rect::from_min_size(pos2(x - 10.0, y), vec2(r.width() - 24.0, 50.0));
        pen.rect(b, 6.0, if on { PURPLE.gamma_multiply(0.24) } else { Color32::from_white_alpha(8) });
        pen.text(b.min + vec2(12.0, 6.0), Align2::LEFT_TOP, 15.0, if on { TEXT } else { DIM }, keys);
        pen.text(b.min + vec2(12.0, 28.0), Align2::LEFT_TOP, 12.5, DIM, what);
        y += 57.0;
    }
    y += 14.0;
    for n in i.notes {
        y += pen.para(pos2(x, y), r.width() - 44.0, 13.0, DIM, n) + 7.0;
    }
}

/// The bar of the whole window.
pub fn window_bar(pen: &mut Pen, r: Rect) {
    pen.rect(r, 0.0, rgb(13, 17, 22));
    pen.text(pos2(r.min.x + 14.0, r.center().y), Align2::LEFT_CENTER, 14.0, DIM, "Umodo");
    let tab = Rect::from_min_max(pos2(r.min.x + 78.0, r.min.y + 3.0), pos2(r.min.x + 210.0, r.max.y));
    pen.rect(tab, 5.0, rgb(36, 46, 58));
    pen.text(tab.center(), Align2::CENTER_CENTER, 13.0, TEXT, "Holidays");
}

/// The outline of the moving area, gone when it is in full, and its shadow, only there while it is on its way.
pub fn frame(pen: &mut Pen, r: Rect, t: f32, shadow: bool) {
    if t >= 1.0 {
        return;
    }
    if shadow {
        let a = (150.0 * (6.0 * t * (1.0 - t)).min(1.0)) as u8;
        pen.add(egui::epaint::Shadow { offset: [0, 8], blur: 34, spread: 2, color: Color32::from_black_alpha(a) }.as_shape(r, 4.0));
    }
    let a = ((1.0 - t) * 5.0).min(1.0);
    pen.edge(r, 2.0, 1.6, PURPLE.gamma_multiply(0.75 * a), StrokeKind::Outside);
}

/// The arrow of the mouse, and what is held, for the film.
pub fn pointer(pen: &mut Pen, at: Pos2, held: Option<&str>) {
    if let Some(s) = held {
        let g = pen.p.layout_no_wrap(s.to_string(), FontId::proportional(15.0), WINDOW);
        let b = Rect::from_min_size(at + vec2(22.0, 26.0), g.size() + vec2(18.0, 8.0));
        pen.rect(b, 6.0, Color32::from_rgb(255, 214, 120));
        pen.add(Shape::galley(b.min + vec2(9.0, 4.0), g, WINDOW));
    }
    let q = |x: f32, y: f32| at + vec2(x, y);
    let line = vec![q(0.0, 0.0), q(0.0, 25.0), q(5.8, 19.4), q(9.8, 28.8), q(13.6, 27.2), q(9.6, 18.0), q(17.6, 18.0)];
    pen.add(Shape::closed_line(line.clone(), Stroke::new(3.4, Color32::BLACK)));
    pen.add(Shape::convex_polygon(vec![line[0], line[1], line[2], line[5], line[6]], Color32::WHITE, Stroke::NONE));
    pen.add(Shape::convex_polygon(vec![line[2], line[3], line[4], line[5]], Color32::WHITE, Stroke::NONE));
}
