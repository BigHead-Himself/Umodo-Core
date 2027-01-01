//! Drawdoos drawn with egui: in Drawdoo's board, on Idex's canvas, as small pictures of files. Every app draws them the
//! same with it.

use crate::geom::{Sample, V, v};
use crate::look::Art;
use crate::model::{Doc, Object, PicMode, Picture};
pub use crate::place::Place;
use crate::shape::{Geo, triangles};
use crate::{form, glitch, scribble};
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, Painter, Pos2, Rect, Shape, TextureId, Vec2, pos2, vec2};

fn pos(to: &Place, p: V) -> Pos2 {
    let q = to.pos(p);
    pos2(q.x as f32, q.y as f32)
}

/// Where this part of a drawdoo is.
pub fn rect(to: &Place, b: [f64; 4]) -> Rect {
    let [l, t, r, b] = to.rect(b).map(|x| x as f32);
    Rect::from_min_max(pos2(l, t), pos2(r, b))
}

pub fn color(c: [f64; 4]) -> Color32 {
    let [r, g, b, a] = form::rgba(c);
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// How wide the soft edge of a line is, in points.
const SOFT: f32 = 0.9;

/// A line of changing width with round ends and a soft edge.
pub fn line(m: &mut Mesh, pts: &[(Pos2, f32)], closed: bool, c: Color32) {
    let Some(first) = pts.first() else { return };
    if pts.len() < 2 {
        return dot(m, first.0, first.1 / 2.0, c);
    }
    // Points on each other have no direction.
    let mut l: Vec<(Pos2, f32)> = Vec::with_capacity(pts.len() + 1);
    for p in pts {
        if l.last().is_none_or(|q| q.0.distance(p.0) > 0.05) {
            l.push(*p);
        }
    }
    if closed && l.len() > 2 && l[0].0.distance(l[l.len() - 1].0) <= 0.05 {
        l.pop();
    }
    if l.len() < 2 {
        return dot(m, first.0, first.1 / 2.0, c);
    }
    let n = l.len();
    let way = |i: usize| (l[(i + 1) % n].0 - l[i % n].0).normalized();
    let ends = if closed { n + 1 } else { n };
    let mut last: Option<u32> = None;
    for i in 0..ends {
        let (p, w) = l[i % n];
        let into = if i > 0 { way(i - 1) } else if closed { way(n - 1) } else { way(0) };
        let out = if i + 1 < ends { way(i) } else if closed { way(0) } else { way(n - 2) };
        let r = (w / 2.0).max(0.35);
        // Thinner than a point, it is fainter instead.
        let k = if w < 0.7 { c.gamma_multiply(w / 0.7) } else { c };
        let turn = into.dot(out);
        if turn > 0.3 {
            // Both sides go on around the corner.
            let mid = (into + out).normalized();
            let side = vec2(-mid.y, mid.x) / ((1.0 + turn) / 2.0).sqrt();
            let v = rib(m, p, side, r, k);
            if let Some(b) = last {
                strip(m, b, v);
            }
            last = Some(v);
        } else {
            // A sharp corner: one piece ends, the next one begins, and a round joint covers both.
            let a = rib(m, p, vec2(-into.y, into.x), r, k);
            if let Some(b) = last {
                strip(m, b, a);
            }
            dot(m, p, r, k);
            last = (i + 1 < ends).then(|| rib(m, p, vec2(-out.y, out.x), r, k));
        }
    }
    if !closed {
        let (a, b) = (way(0), way(n - 2));
        cap(m, l[0].0, -a, (l[0].1 / 2.0).max(0.35), c);
        cap(m, l[n - 1].0, b, (l[n - 1].1 / 2.0).max(0.35), c);
    }
}

fn put(m: &mut Mesh, p: Pos2, c: Color32) -> u32 {
    m.vertices.push(Vertex { pos: p, uv: WHITE_UV, color: c });
    m.vertices.len() as u32 - 1
}

/// Four points across a line: soft, full, full, soft.
fn rib(m: &mut Mesh, p: Pos2, side: Vec2, r: f32, c: Color32) -> u32 {
    let (i, o) = ((r - SOFT / 2.0).max(0.0), r + SOFT / 2.0);
    let v = put(m, p + side * o, Color32::TRANSPARENT);
    put(m, p + side * i, c);
    put(m, p - side * i, c);
    put(m, p - side * o, Color32::TRANSPARENT);
    v
}

fn strip(m: &mut Mesh, a: u32, b: u32) {
    for k in 0..3 {
        m.add_triangle(a + k, a + k + 1, b + k);
        m.add_triangle(a + k + 1, b + k + 1, b + k);
    }
}

fn steps(r: f32) -> usize {
    ((r * 2.2).sqrt() * 4.0).clamp(6.0, 48.0) as usize
}

fn cap(m: &mut Mesh, p: Pos2, way: Vec2, r: f32, c: Color32) {
    arc(m, p, r, c, way.angle() - std::f32::consts::FRAC_PI_2, std::f32::consts::PI, steps(r) / 2 + 1);
}

/// A round dot with a soft edge.
pub fn dot(m: &mut Mesh, p: Pos2, r: f32, c: Color32) {
    arc(m, p, r, c, 0.0, std::f32::consts::TAU, steps(r));
}

fn arc(m: &mut Mesh, p: Pos2, r: f32, c: Color32, from: f32, by: f32, n: usize) {
    let (i, o) = ((r - SOFT / 2.0).max(0.0), r + SOFT / 2.0);
    let mid = put(m, p, c);
    for k in 0..=n {
        let d = Vec2::angled(from + by * k as f32 / n as f32);
        let a = put(m, p + d * i, c);
        put(m, p + d * o, Color32::TRANSPARENT);
        if k > 0 {
            m.add_triangle(mid, a - 2, a);
            m.add_triangle(a - 2, a - 1, a);
            m.add_triangle(a - 1, a + 1, a);
        }
    }
}

/// The inside of an outline.
pub fn fill(m: &mut Mesh, poly: &[V], to: &Place, c: Color32) {
    let from = m.vertices.len() as u32;
    let t = triangles(poly);
    for p in poly {
        put(m, pos(to, *p), c);
    }
    for [a, b, d] in t {
        m.add_triangle(from + a as u32, from + b as u32, from + d as u32);
    }
}

fn on(to: &Place, l: &[Sample]) -> Vec<(Pos2, f32)> {
    l.iter().map(|s| (pos(to, s.p), (s.w * to.zoom) as f32)).collect()
}

/// The line of an object, `grow` points wider on each side: under it, that is its outline.
pub fn stroke(m: &mut Mesh, to: &Place, o: &Object, g: &Geo, grow: f32, c: Color32) {
    let mut l = on(to, &g.shaft);
    l.iter_mut().for_each(|p| p.1 += 2.0 * grow);
    line(m, &l, o.is_closed_shape(), c);
    if let Some(h) = &g.head {
        // Its base curves in towards the tip.
        let base = (0..=8).map(|k| {
            let t = k as f64 / 8.0;
            h.right.lerp(h.base, t).lerp(h.base.lerp(h.left, t), t)
        });
        let poly: Vec<V> = std::iter::once(h.tip).chain(base).collect();
        fill(m, &poly, to, c);
        let edge: Vec<(Pos2, f32)> = poly.iter().map(|p| (pos(to, *p), 0.8 + 2.0 * grow)).collect();
        line(m, &edge, true, c);
    }
}

/// An object as it is without any special look. `picture`: its image, if it is one and it is there already.
pub fn object(p: &Painter, to: &Place, o: &Object, g: &Geo, picture: Option<TextureId>) {
    if !p.clip_rect().intersects(rect(to, g.bbox).expand(4.0)) {
        return;
    }
    if o.picture.is_some() {
        return image(p, to, o, g, picture);
    }
    let mut m = Mesh::default();
    if let Some(f) = o.fill.filter(|f| f[3] > 0.0 && o.is_closed_shape()) {
        let poly: Vec<V> = g.samples.iter().map(|s| s.p).collect();
        fill(&mut m, &poly, to, color(f));
    }
    stroke(&mut m, to, o, g, 0.0, color(o.color));
    p.add(Shape::mesh(m));
}

/// An object in a look: as it is, as pixels with glitches, or drawn with a pencil. Pictures stay as they are.
pub fn object_in(p: &Painter, to: &Place, o: &Object, g: &Geo, art: Art, picture: Option<TextureId>) {
    if art == Art::None || o.picture.is_some() || !p.clip_rect().intersects(rect(to, g.bbox).expand(90.0 * to.zoom as f32)) {
        return object(p, to, o, g, picture);
    }
    let mut m = Mesh::default();
    if let Some(f) = o.fill.filter(|f| f[3] > 0.0 && o.is_closed_shape()) {
        let poly: Vec<V> = g.samples.iter().map(|s| s.p).collect();
        fill(&mut m, &poly, to, color(f));
    }
    if art == Art::Glitch {
        for x in glitch::pixels(o, g, 1.0) {
            quad(&mut m, pos(to, v(x.x, x.y)), (x.w * to.zoom) as f32, (x.h * to.zoom) as f32, x.angle as f32, color(x.color));
        }
    } else {
        for s in scribble::strokes(o, g, 1.0) {
            let l: Vec<(Pos2, f32)> = s.pts.iter().zip(&s.w).map(|(p, w)| (pos(to, *p), (w * to.zoom) as f32)).collect();
            line(&mut m, &l, false, color([o.color[0], o.color[1], o.color[2], o.color[3] * s.alpha]));
        }
    }
    p.add(Shape::mesh(m));
}

fn quad(m: &mut Mesh, at: Pos2, w: f32, h: f32, turn: f32, c: Color32) {
    let (x, y) = (Vec2::angled(turn) * w / 2.0, Vec2::angled(turn + std::f32::consts::FRAC_PI_2) * h / 2.0);
    let n = m.vertices.len() as u32;
    m.vertices.extend([at - x - y, at + x - y, at + x + y, at - x + y].map(|pos| Vertex { pos, uv: WHITE_UV, color: c }));
    m.add_triangle(n, n + 1, n + 2);
    m.add_triangle(n, n + 2, n + 3);
}

/// Dots on the ground that a drawdoo is drawn on, as far from each other as can be seen well, however near it is.
pub fn dots(p: &Painter, r: Rect, to: &Place, c: Color32) {
    let z = to.zoom.clamp(1e-6, 1e6);
    let mut step = 24.0;
    while step * z < 15.0 {
        step *= 2.0;
    }
    while step * z > 60.0 {
        step /= 2.0;
    }
    let of = |p: Pos2| to.back(v(p.x as f64, p.y as f64));
    let (a, b) = (of(r.min), of(r.max));
    let mut m = Mesh::default();
    let mut y = (a.y / step).ceil() * step;
    while y < b.y {
        let mut x = (a.x / step).ceil() * step;
        while x < b.x {
            m.add_colored_rect(Rect::from_center_size(pos(to, v(x, y)), vec2(1.6, 1.6)), c);
            x += step;
        }
        y += step;
    }
    p.add(Shape::mesh(m));
}

/// Where a place of the drawdoo is on a picture's image, as parts of its width and height.
fn on_image(o: &Object, pic: &Picture) -> impl Fn(V) -> Pos2 {
    let q: Vec<V> = o.points.iter().map(|p| v(p.x, p.y)).collect();
    let n = q.len();
    let whole = [[q[0].x, q[0].y], [q[1].x - q[0].x, q[1].y - q[0].y], [q[n - 1].x - q[0].x, q[n - 1].y - q[0].y]];
    let f = pic.frame.unwrap_or(whole);
    let (a, x, y) = (v(f[0][0], f[0][1]), v(f[1][0], f[1][1]), v(f[2][0], f[2][1]));
    let d = x.cross(y);
    move |p| {
        let r = p - a;
        if d.abs() < 1e-9 { Pos2::ZERO } else { pos2((r.cross(y) / d) as f32, (x.cross(r) / d) as f32) }
    }
}

fn image(p: &Painter, to: &Place, o: &Object, g: &Geo, id: Option<TextureId>) {
    let Some(pic) = &o.picture else { return };
    let n = o.points.len();
    if n < 3 || g.samples.len() < 3 {
        return;
    }
    let poly: Vec<V> = g.samples.iter().map(|s| s.p).collect();
    let Some(id) = id else {
        let mut m = Mesh::default();
        fill(&mut m, &poly, to, Color32::from_rgba_unmultiplied(115, 115, 120, 90));
        p.add(Shape::mesh(m));
        return;
    };
    let c = Color32::from_white_alpha((pic.opacity / 100.0 * 255.0).clamp(0.0, 255.0) as u8);
    let mut m = Mesh::with_texture(id);
    if pic.mode == PicMode::Clip && pic.tex.len() == n {
        // The image goes with the points: triangles from the middle to each side.
        let mid = o.points.iter().fold(v(0.0, 0.0), |a, x| a + v(x.x, x.y)) * (1.0 / n as f64);
        let uv = |t: [f64; 2]| pos2((t[0] / pic.w.max(1) as f64) as f32, (t[1] / pic.h.max(1) as f64) as f32);
        let t = pic.tex.iter().fold([0.0, 0.0], |a, t| [a[0] + t[0] / n as f64, a[1] + t[1] / n as f64]);
        m.vertices.push(Vertex { pos: pos(to, mid), uv: uv(t), color: c });
        for (k, x) in o.points.iter().enumerate() {
            m.vertices.push(Vertex { pos: pos(to, v(x.x, x.y)), uv: uv(pic.tex[k]), color: c });
            m.add_triangle(0, k as u32 + 1, (k as u32 + 1) % n as u32 + 1);
        }
    } else {
        let at = on_image(o, pic);
        m.vertices.extend(poly.iter().map(|q| Vertex { pos: pos(to, *q), uv: at(*q), color: c }));
        for [a, b, d] in triangles(&poly) {
            m.add_triangle(a as u32, b as u32, d as u32);
        }
    }
    p.add(Shape::mesh(m));
}

/// All of a drawdoo. `picture` gives the images of its pictures.
pub fn doc(p: &Painter, to: &Place, d: &Doc, picture: &mut dyn FnMut(&Object) -> Option<TextureId>) {
    for o in &d.objects {
        object(p, to, o, &o.geo(1.0), if o.picture.is_some() { picture(o) } else { None });
    }
}

/// An image with its colors shifted as a picture says: hue 0 to 1 (0.5 unchanged), saturation and value 0 to 2 (1
/// unchanged).
pub fn shifted(mut i: egui::ColorImage, [h, s, v]: [f64; 3]) -> egui::ColorImage {
    if (h - 0.5).abs() < 1e-6 && (s - 1.0).abs() < 1e-6 && (v - 1.0).abs() < 1e-6 {
        return i;
    }
    for p in &mut i.pixels {
        let [r, g, b, a] = p.to_srgba_unmultiplied();
        let mut c = form::hsva([r, g, b, 255]);
        c[0] = (c[0] + (h - 0.5) * 360.0).rem_euclid(360.0);
        c[1] = (c[1] * s).clamp(0.0, 100.0);
        c[2] = (c[2] * v).clamp(0.0, 100.0);
        let [r, g, b, _] = form::rgba(c);
        *p = Color32::from_rgba_unmultiplied(r, g, b, a);
    }
    i
}
