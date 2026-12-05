//! Shapes for the tests: rounded rectangles (eight anchors, four straight sides: the user's button), ellipses,
//! smooth open curves and closed blobs (handles from neighbours, Catmull-Rom), stars.

use draw_core::shape::{Anchor, Look, Rgbai, Shape};

/// The handle length of a quarter circle of radius 1 drawn as one cubic.
pub const KAPPA: f64 = 0.552_284_749_8;

pub fn rgb(r: f32, g: f32, b: f32) -> Rgbai {
    Rgbai::rgba(r, g, b, 1.0)
}

/// A rounded rectangle: two anchors per corner (the ends of its arc), straight sides between, clockwise from
/// the top side's left end.
pub fn rounded_rect(id: u64, x: f64, y: f64, w: f64, h: f64, r: f64, look: Look) -> Shape {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = r * KAPPA;
    let a = |i: u64, px: f64, py: f64, hin: [f64; 2], hout: [f64; 2]| Anchor::new(id * 100 + i, px, py, 1.0).handles(hin, hout);
    let pts = vec![
        a(0, x + r, y, [-k, 0.0], [0.0, 0.0]),
        a(1, x + w - r, y, [0.0, 0.0], [k, 0.0]),
        a(2, x + w, y + r, [0.0, -k], [0.0, 0.0]),
        a(3, x + w, y + h - r, [0.0, 0.0], [0.0, k]),
        a(4, x + w - r, y + h, [k, 0.0], [0.0, 0.0]),
        a(5, x + r, y + h, [0.0, 0.0], [-k, 0.0]),
        a(6, x, y + h - r, [0.0, k], [0.0, 0.0]),
        a(7, x, y + r, [0.0, 0.0], [0.0, -k]),
    ];
    Shape::new(id, true, pts, look)
}

/// A rectangle with its own radius at each corner (top left, top right, bottom right, bottom left); a radius of
/// 0 leaves the corner's two anchors together. Eight anchors, four straight sides.
pub fn rrect4(id: u64, x: f64, y: f64, w: f64, h: f64, r: [f64; 4], look: Look) -> Shape {
    let lim = (w / 2.0).min(h / 2.0).max(0.0);
    let r = r.map(|v| v.clamp(0.0, lim));
    let k = r.map(|v| v * KAPPA);
    let a = |i: u64, px: f64, py: f64, hin: [f64; 2], hout: [f64; 2]| Anchor::new(id * 100 + i, px, py, 1.0).handles(hin, hout);
    let pts = vec![
        a(0, x + r[0], y, [-k[0], 0.0], [0.0, 0.0]),
        a(1, x + w - r[1], y, [0.0, 0.0], [k[1], 0.0]),
        a(2, x + w, y + r[1], [0.0, -k[1]], [0.0, 0.0]),
        a(3, x + w, y + h - r[2], [0.0, 0.0], [0.0, k[2]]),
        a(4, x + w - r[2], y + h, [k[2], 0.0], [0.0, 0.0]),
        a(5, x + r[3], y + h, [0.0, 0.0], [-k[3], 0.0]),
        a(6, x, y + h - r[3], [0.0, k[3]], [0.0, 0.0]),
        a(7, x, y + r[0], [0.0, 0.0], [0.0, -k[0]]),
    ];
    Shape::new(id, true, pts, look)
}

pub fn ellipse(id: u64, cx: f64, cy: f64, rx: f64, ry: f64, look: Look) -> Shape {
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let a = |i: u64, px: f64, py: f64, hin: [f64; 2], hout: [f64; 2]| Anchor::new(id * 100 + i, px, py, 1.0).handles(hin, hout);
    let pts = vec![
        a(0, cx, cy - ry, [-kx, 0.0], [kx, 0.0]),
        a(1, cx + rx, cy, [0.0, -ky], [0.0, ky]),
        a(2, cx, cy + ry, [kx, 0.0], [-kx, 0.0]),
        a(3, cx - rx, cy, [0.0, ky], [0.0, -ky]),
    ];
    Shape::new(id, true, pts, look)
}

/// Smooth anchors through the points (Catmull-Rom handles), open or closed.
pub fn smooth(id: u64, pts: &[[f64; 2]], closed: bool, w: f32, look: Look) -> Shape {
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if i > 0 { pts[i - 1] } else if closed { pts[n - 1] } else { pts[i] };
        let next = if i + 1 < n { pts[i + 1] } else if closed { pts[0] } else { pts[i] };
        let t = [(next[0] - prev[0]) / 6.0, (next[1] - prev[1]) / 6.0];
        let mut a = Anchor::new(id * 100 + i as u64, pts[i][0], pts[i][1], w);
        a.hin = [-t[0], -t[1]];
        a.hout = t;
        if !closed && i == 0 {
            a.hin = [0.0, 0.0];
        }
        if !closed && i + 1 == n {
            a.hout = [0.0, 0.0];
        }
        out.push(a);
    }
    Shape::new(id, closed, out, look)
}

/// A closed blob: `n` points round (cx, cy) at radii varying by `wobble`, smooth.
pub fn blob(id: u64, cx: f64, cy: f64, r: f64, wobble: f64, n: usize, look: Look) -> Shape {
    let pts: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let rr = r * (1.0 + wobble * ((i * 7 % 5) as f64 / 4.0 - 0.5));
            [cx + rr * a.cos(), cy + rr * a.sin()]
        })
        .collect();
    smooth(id, &pts, true, 1.0, look)
}

/// A star with `n` tips: sharp corners, straight sides (concave).
pub fn star(id: u64, cx: f64, cy: f64, r_out: f64, r_in: f64, n: usize, look: Look) -> Shape {
    let pts: Vec<Anchor> = (0..2 * n)
        .map(|i| {
            let a = i as f64 / (2 * n) as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { r_out } else { r_in };
            Anchor::new(id * 100 + i as u64, cx + r * a.cos(), cy + r * a.sin(), 1.0)
        })
        .collect();
    Shape::new(id, true, pts, look)
}

/// Every anchor's width.
pub fn widths(mut s: Shape, w: f32) -> Shape {
    for a in &mut s.anchors {
        a.w = w;
    }
    s
}
