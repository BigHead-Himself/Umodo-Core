//! Small pictures of drawdoos, painted without a window: for lists of files.

use crate::form;
use crate::geom::{Sample, V};
use crate::model::{Doc, Object};
use crate::shape::{self, Geo};
use std::path::Path;
use tiny_skia::{Color, FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, PixmapRef, SpreadMode, Transform};

/// The board that drawdoos lie on. It is dark under every theme, since what is drawn starts out white.
pub const BOARD: [u8; 3] = [32, 34, 38];

/// An image: its width, its height, and red, green, blue and opacity of each pixel.
pub type Image = (u32, u32, Vec<u8>);

fn paint(c: [f64; 4]) -> Paint<'static> {
    let [r, g, b, a] = form::rgba(c);
    let mut p = Paint { anti_alias: true, ..Default::default() };
    p.set_color(Color::from_rgba8(r, g, b, a));
    p
}

fn outline(p: &mut PathBuilder, l: &[V]) {
    for (i, v) in l.iter().enumerate() {
        if i == 0 { p.move_to(v.x as f32, v.y as f32) } else { p.line_to(v.x as f32, v.y as f32) }
    }
    p.close();
}

/// The line, as one shape: its circles, and what lies between them.
fn line(l: &[Sample], closed: bool, thinnest: f64) -> Option<tiny_skia::Path> {
    let l: Vec<Sample> = l.iter().map(|s| Sample { w: s.w.max(thinnest), ..*s }).collect();
    let mut p = PathBuilder::new();
    for s in &l {
        p.push_circle(s.p.x as f32, s.p.y as f32, (s.w / 2.0) as f32);
    }
    for q in crate::geom::hull_quads(&l, closed) {
        // All go the same way around, so that none cuts a hole into another.
        let mut q = q.to_vec();
        if crate::geom::signed_area(&q) < 0.0 {
            q.reverse();
        }
        outline(&mut p, &q);
    }
    p.finish()
}

fn object(m: &mut Pixmap, o: &Object, g: &Geo, t: Transform, thinnest: f64, load: &dyn Fn(&str) -> Option<Image>) {
    let inside: Vec<V> = g.samples.iter().map(|s| s.p).collect();
    if let Some(pic) = &o.picture {
        if o.points.len() < 3 {
            return;
        }
        let q = |i: usize| (o.points[i].x as f32, o.points[i].y as f32);
        let (a, b, c) = match pic.frame {
            Some(f) => ((f[0][0] as f32, f[0][1] as f32), (f[1][0] as f32, f[1][1] as f32), (f[2][0] as f32, f[2][1] as f32)),
            None => { let (a, b, c) = (q(0), q(1), q(o.points.len() - 1)); (a, (b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1)) }
        };
        let mut p = PathBuilder::new();
        outline(&mut p, &inside);
        let (Some(p), Some((w, h, mut px))) = (p.finish(), load(&pic.file)) else { return };
        for x in px.chunks_exact_mut(4) {
            let k = x[3] as u16;
            x[..3].iter_mut().for_each(|c| *c = (*c as u16 * k / 255) as u8);
        }
        let Some(img) = PixmapRef::from_bytes(&px, w, h) else { return };
        let on = Transform::from_row(b.0 / w as f32, b.1 / w as f32, c.0 / h as f32, c.1 / h as f32, a.0, a.1);
        let paint = Paint { shader: Pattern::new(img, SpreadMode::Reflect, FilterQuality::Bilinear, (pic.opacity / 100.0) as f32, on), anti_alias: true, ..Default::default() };
        m.fill_path(&p, &paint, FillRule::Winding, t, None);
        return;
    }
    if let Some(f) = o.fill.filter(|f| f[3] > 0.0 && o.is_closed_shape()) {
        let mut p = PathBuilder::new();
        outline(&mut p, &inside);
        if let Some(p) = p.finish() {
            m.fill_path(&p, &paint(f), FillRule::EvenOdd, t, None);
        }
    }
    if let Some(p) = line(&g.shaft, o.is_closed_shape(), thinnest) {
        m.fill_path(&p, &paint(o.color), FillRule::Winding, t, None);
    }
    if let Some(h) = &g.head {
        let mut p = PathBuilder::new();
        p.move_to(h.tip.x as f32, h.tip.y as f32);
        p.line_to(h.right.x as f32, h.right.y as f32);
        p.quad_to(h.base.x as f32, h.base.y as f32, h.left.x as f32, h.left.y as f32);
        p.close();
        if let Some(p) = p.finish() {
            m.fill_path(&p, &paint(o.color), FillRule::Winding, t, None);
        }
    }
}

/// A drawdoo on its board, no larger than `size` in both directions. `load`: the image of a picture file, by its path as the
/// drawdoo has it.
pub fn picture(d: &Doc, size: u32, load: &dyn Fn(&str) -> Option<Image>) -> Option<Image> {
    let b = shape::bounds(d.objects.iter())?;
    let (w, h) = ((b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0));
    let edge = (w.max(h) * 0.06).max(12.0);
    let k = (size as f64 / (w.max(h) + 2.0 * edge)).min(2.0);
    let (pw, ph) = (((w + 2.0 * edge) * k).ceil() as u32, ((h + 2.0 * edge) * k).ceil() as u32);
    let mut m = Pixmap::new(pw.max(1), ph.max(1))?;
    m.fill(Color::from_rgba8(BOARD[0], BOARD[1], BOARD[2], 255));
    let t = Transform::from_row(k as f32, 0.0, 0.0, k as f32, ((edge - b[0]) * k) as f32, ((edge - b[1]) * k) as f32);
    for o in &d.objects {
        object(&mut m, o, &o.geo(1.0), t, 1.1 / k, load);
    }
    Some((m.width(), m.height(), m.take()))
}

/// The picture of a drawdoo file.
pub fn of_file(path: &Path, size: u32, load: &dyn Fn(&Path) -> Option<Image>) -> Option<Image> {
    let (_, d) = crate::file::Open::load(path).ok()?;
    let folder = crate::file::space_of(path).map_or_else(|| path.parent().unwrap_or(Path::new("")).to_path_buf(), |s| s.0);
    picture(&d, size, &|f| load(&folder.join(f)))
}
