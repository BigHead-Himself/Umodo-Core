//! What is on the screen: Umodo's prototype shell with a picture in one of its
//! tiles, two canvases and a stak, all drawn live around the picture.

use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextureId, Vec2, pos2, vec2};

pub const W: f32 = 1920.0;
pub const H: f32 = 1080.0;
/// How much smaller the picture is when the zoom ends: in a canvas, and in a stak's column.
pub const CANVAS: f32 = 0.42;
pub const STAK: f32 = 1000.0 / W;

const INK: Color32 = Color32::from_rgb(232, 228, 243);
const DIM: Color32 = Color32::from_rgb(150, 144, 172);
const VIOLET: Color32 = Color32::from_rgb(138, 99, 255);
const GREEN: Color32 = Color32::from_rgb(70, 217, 180);
pub const ORANGE: Color32 = Color32::from_rgb(255, 160, 60);

/// From the canvas to the screen. The picture is (0, 0, W, H) in the canvas, so at zoom 1 it is the screen.
#[derive(Clone, Copy)]
pub struct View {
    pub z: f32,
    at: Vec2,
}

impl View {
    /// Zoomed by `z` with the point `p` of the screen staying where it is, as with the wheel.
    pub fn about(p: Pos2, z: f32) -> View {
        View { z, at: p.to_vec2() * (1.0 - z) }
    }
    pub fn p(&self, x: f32, y: f32) -> Pos2 {
        pos2(x * self.z + self.at.x, y * self.z + self.at.y)
    }
    fn r(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_max(self.p(x, y), self.p(x + w, y + h))
    }
}

fn text(p: &Painter, v: View, x: f32, y: f32, size: f32, color: Color32, s: &str) {
    if size * v.z > 3.0 {
        p.text(v.p(x, y), Align2::LEFT_TOP, s, FontId::proportional(size * v.z), color);
    }
}

pub fn picture(p: &Painter, pic: Option<TextureId>, r: Rect) {
    match pic {
        Some(id) => p.image(id, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE),
        None => p.rect_filled(r, 0.0, Color32::from_rgb(18, 16, 26)),
    };
}

/// The outline of the box around the picture: outside of it, so that nothing covers the first frame.
fn outline(p: &Painter, r: Rect, z: f32) {
    p.rect_stroke(r, 0.0, Stroke::new(6.0 * z, VIOLET), StrokeKind::Outside);
}

fn dots(p: &Painter, v: View) {
    let step = 60.0 * v.z;
    let (mut x, x1, y1) = (v.at.x.rem_euclid(step), W, H);
    while x < x1 {
        let mut y = v.at.y.rem_euclid(step);
        while y < y1 {
            p.circle_filled(pos2(x, y), 3.2 * v.z, Color32::from_rgb(48, 44, 66));
            y += step;
        }
        x += step;
    }
}

fn frame(p: &Painter, v: View, x: f32, y: f32, w: f32, h: f32, title: &str) {
    let k = v.z;
    p.rect_filled(v.r(x, y, w, h), 22.0 * k, Color32::from_rgb(32, 29, 45));
    p.rect_filled(v.r(x, y, w, 74.0), egui::CornerRadius { nw: (22.0 * k) as u8, ne: (22.0 * k) as u8, sw: 0, se: 0 }, Color32::from_rgb(45, 40, 65));
    p.rect_stroke(v.r(x, y, w, h), 22.0 * k, Stroke::new(3.0 * k, Color32::from_rgb(76, 68, 106)), StrokeKind::Inside);
    text(p, v, x + 28.0, y + 17.0, 36.0, INK, title);
}

fn slider(p: &Painter, v: View, x: f32, y: f32, w: f32, label: &str, value: f32, color: Color32) {
    text(p, v, x, y, 34.0, DIM, label);
    let y = y + 66.0;
    p.rect_filled(v.r(x, y, w, 12.0), 6.0 * v.z, Color32::from_rgb(62, 56, 86));
    p.rect_filled(v.r(x, y, w * value, 12.0), 6.0 * v.z, color);
    p.circle_filled(v.p(x + w * value, y + 6.0), 19.0 * v.z, INK);
}

fn chart(p: &Painter, v: View, x: f32, y: f32, w: f32, h: f32, t: f32) {
    for i in 0..9 {
        let f = 0.25 + 0.7 * (0.5 + 0.5 * (i as f32 * 0.9 + t * 1.7).sin());
        let bw = w / 9.0;
        p.rect_filled(v.r(x + bw * i as f32 + bw * 0.14, y + h * (1.0 - f), bw * 0.72, h * f), 8.0 * v.z, if i % 3 == 1 { GREEN } else { VIOLET });
    }
}

fn wire(p: &Painter, v: View, a: Pos2, b: Pos2, color: Color32) {
    let d = ((b.x - a.x).abs() * 0.5).max(120.0);
    let pts = [v.p(a.x, a.y), v.p(a.x + d, a.y), v.p(b.x - d, b.y), v.p(b.x, b.y)];
    p.add(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(7.0 * v.z, color)));
    for q in [pts[0], pts[3]] {
        p.circle_filled(q, 13.0 * v.z, color);
    }
}

fn lines(p: &Painter, v: View, x: f32, y: f32, size: f32, gap: f32, color: Color32, list: &[&str]) {
    for (i, l) in list.iter().enumerate() {
        text(p, v, x, y + i as f32 * gap, size, color, l);
    }
}

/// The tab bar and the corner icons of the area around a canvas or a stak. They are not there at zoom 1
/// (the first picture has to be the old screen), and come in with the zoom.
fn chrome(p: &Painter, r: Rect, a: f32, name: &str) {
    let c = |c: Color32| c.gamma_multiply(a);
    let bar = Rect::from_min_size(r.min, vec2(r.width(), 34.0));
    p.rect_filled(bar, 0.0, c(Color32::from_rgb(38, 34, 54)));
    let tab = Rect::from_min_size(bar.min + vec2(44.0, 4.0), vec2(190.0, 30.0));
    p.rect_filled(tab, 6.0, c(Color32::from_rgb(68, 58, 104)));
    p.text(tab.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, name, FontId::proportional(15.0), c(INK));
    for x in [bar.left() + 22.0, bar.right() - 22.0] {
        p.circle_stroke(pos2(x, bar.center().y), 8.0, Stroke::new(1.8, c(DIM)));
        p.circle_filled(pos2(x, bar.center().y), 2.6, c(DIM));
    }
}

/// The part of the zoom in which the chrome comes in.
fn there(v: View, end: f32) -> f32 {
    ((1.0 - v.z) / (1.0 - end) * 1.6 - 0.3).clamp(0.0, 1.0)
}

pub fn canvas(p: &Painter, r: Rect, v: View, t: f32, pic: Option<TextureId>, second: bool) {
    p.rect_filled(r, 0.0, Color32::from_rgb(20, 18, 28));
    dots(p, v);
    let s = |a: f32| 0.5 + 0.42 * (t * 1.3 + a).sin();
    if second {
        wire(p, v, pos2(-300.0, 760.0), pos2(0.0, 560.0), GREEN);
        frame(p, v, -1010.0, 420.0, 710.0, 620.0, "Sound");
        slider(p, v, -950.0, 540.0, 590.0, "Volume", s(0.0), GREEN);
        slider(p, v, -950.0, 690.0, 590.0, "Bass", s(1.6), VIOLET);
        slider(p, v, -950.0, 840.0, 590.0, "Treble", s(3.1), VIOLET);
        frame(p, v, -1010.0, 1160.0, 1500.0, 640.0, "Levels");
        chart(p, v, -950.0, 1290.0, 1380.0, 450.0, t);
        frame(p, v, 700.0, 1200.0, 900.0, 420.0, "Text");
        lines(p, v, 750.0, 1310.0, 44.0, 66.0, INK, &["Every step begins live.", "Then it is a picture in a box,", "and the box is in something live."]);
    } else {
        wire(p, v, pos2(-420.0, 420.0), pos2(0.0, 300.0), GREEN);
        wire(p, v, pos2(1920.0, 620.0), pos2(2180.0, 560.0), ORANGE);
        frame(p, v, -1330.0, 40.0, 910.0, 760.0, "Picture");
        slider(p, v, -1270.0, 170.0, 790.0, "Brightness", s(0.4), GREEN);
        slider(p, v, -1270.0, 320.0, 790.0, "Contrast", s(2.0), VIOLET);
        slider(p, v, -1270.0, 470.0, 790.0, "Blur", s(3.6), VIOLET);
        slider(p, v, -1270.0, 620.0, 790.0, "Hue", s(5.0), ORANGE);
        frame(p, v, -1330.0, 920.0, 910.0, 560.0, "utext");
        lines(p, v, -1270.0, 1040.0, 48.0, 72.0, INK, &["# Zooming out", "The screen of a moment ago", "is a box in this canvas.", "", "The rest goes on moving."]);
        frame(p, v, 2180.0, 180.0, 980.0, 760.0, "Chart");
        chart(p, v, 2240.0, 330.0, 860.0, 550.0, t);
        frame(p, v, 380.0, 1220.0, 1160.0, 470.0, "Row of slots");
        for i in 0..4 {
            p.rect_filled(v.r(430.0 + i as f32 * 268.0, 1340.0, 246.0, 300.0), 14.0 * v.z, if i == (t * 1.2) as i32 % 4 { VIOLET } else { Color32::from_rgb(55, 49, 78) });
        }
    }
    let q = v.r(0.0, 0.0, W, H);
    picture(p, pic, q);
    outline(p, q, v.z);
    chrome(p, r, there(v, CANVAS), if second { "Idex: Sound" } else { "Idex: Loop" });
}

/// A page: a column of text with the picture as an embed. Sizes are in the picture's pixels: the column is W wide.
pub fn stak(p: &Painter, r: Rect, v: View, t: f32, pic: Option<TextureId>) {
    p.rect_filled(r, 0.0, Color32::from_rgb(27, 25, 37));
    let k = 1.0 / STAK;
    text(p, v, 0.0, -258.0 * k, 46.0 * k, INK, "The infinite loop");
    lines(p, v, 0.0, -180.0 * k, 21.0 * k, 32.0 * k, DIM, &["Umodo is on the screen, live. A step back, and the screen is a picture in this stak.", "The stak is live too: write in it, turn a knob, scroll. Then another step back.", "", "Nothing tells the viewer where the picture ends and the program begins."]);
    let q = v.r(0.0, 0.0, W, H);
    picture(p, pic, q);
    outline(p, q, v.z);
    let y = H + 26.0 * k;
    lines(p, v, 0.0, y, 21.0 * k, 32.0 * k, DIM, &["The knob below belongs to the text, and moves the marks beside it:"]);
    slider(p, v, 0.0, y + 40.0 * k, 420.0 * k, "", 0.5 + 0.42 * (t * 1.5).sin(), GREEN);
    for i in 0..22 {
        let on = (i as f32 / 22.0) < 0.5 + 0.42 * (t * 1.5).sin();
        p.rect_filled(v.r((460.0 + i as f32 * 25.0) * k, y + 62.0 * k, 17.0 * k, 26.0 * k), 4.0 * k * v.z, if on { GREEN } else { Color32::from_rgb(55, 49, 78) });
    }
    chrome(p, r, there(v, STAK), "Stax: The infinite loop");
}

pub fn desktop(p: &Painter) {
    let mut m = egui::Mesh::default();
    for (x, y, c) in [(0.0, 0.0, [24, 60, 88]), (W, 0.0, [94, 58, 120]), (0.0, H, [16, 30, 60]), (W, H, [214, 110, 92])] {
        m.colored_vertex(pos2(x, y), Color32::from_rgb(c[0], c[1], c[2]));
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(Shape::mesh(m));
    for i in 0..5 {
        let r = Rect::from_min_size(pos2(W - 110.0, 40.0 + i as f32 * 118.0), vec2(64.0, 64.0));
        p.rect_filled(r, 14.0, Color32::from_white_alpha(46));
        p.rect_filled(Rect::from_min_size(r.min + vec2(4.0, 76.0), vec2(56.0, 7.0)), 3.0, Color32::from_white_alpha(70));
    }
}

/// The hand-drawn line that leaves the window, `u` from 0 to 1, in pixels of the screen.
pub fn stroke_point(u: f32) -> Pos2 {
    let a = u * std::f32::consts::TAU * 1.55 + 2.2;
    let r = 150.0 * (1.0 - 0.25 * u);
    pos2(820.0 + 760.0 * u + r * a.cos(), 640.0 - 190.0 * u + r * 0.9 * a.sin())
}

/// A line through points, with round ends, so that two lines that meet look like one.
pub fn draw_stroke(p: &Painter, pts: &[Pos2], width: f32, color: Color32) {
    if pts.len() > 1 {
        p.add(Shape::line(pts.to_vec(), Stroke::new(width, color)));
    }
    for q in [pts.first(), pts.last()].into_iter().flatten() {
        p.circle_filled(*q, width / 2.0, color);
    }
}
