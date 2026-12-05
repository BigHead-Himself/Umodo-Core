//! A shape's curve as a polyline: each edge (a cubic between two anchors and their handles) cut into straight
//! pieces within a tolerance, every sample knowing its edge and how far along it is, so the anchors' looks can
//! be interpolated at it. Plus the geometry the looks need: normals, distances, inside or not, and mean value
//! coordinates (smooth weights of the edge's samples at a place inside).

use crate::shape::Shape;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub p: [f64; 2],
    /// The edge it lies on: from anchor `edge` to the next one.
    pub edge: u32,
    /// How far along that edge, by length (0 at its first anchor, 1 at the next).
    pub s: f32,
    /// A sharp turn here: the curve leaves the anchor in another direction than it came in.
    pub corner: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub samples: Vec<Sample>,
    /// A closed polyline: the last sample joins the first.
    pub closed: bool,
}

pub type P = [f64; 2];

#[inline]
pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
#[inline]
pub fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
#[inline]
pub fn mul(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}
#[inline]
pub fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
#[inline]
pub fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
#[inline]
pub fn len(a: P) -> f64 {
    dot(a, a).sqrt()
}
#[inline]
pub fn norm(a: P) -> P {
    let l = len(a);
    if l < 1e-12 { [0.0, 0.0] } else { [a[0] / l, a[1] / l] }
}
#[inline]
pub fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// The four control points of edge i (from anchor i to the next).
pub fn edge_cubic(s: &Shape, i: usize) -> [P; 4] {
    let n = s.anchors.len();
    let a = &s.anchors[i];
    let b = &s.anchors[(i + 1) % n];
    [a.p, add(a.p, a.hout), add(b.p, b.hin), b.p]
}

fn is_line(c: &[P; 4]) -> bool {
    (c[1] == c[0] && c[2] == c[3]) || {
        // Handles lying on the chord, inside it, make a straight edge too.
        let d = sub(c[3], c[0]);
        let l = len(d);
        l > 0.0 && {
            let on = |q: P| {
                let v = sub(q, c[0]);
                cross(d, v).abs() / l < 1e-9 && dot(d, v) >= 0.0 && dot(d, v) <= l * l
            };
            on(c[1]) && on(c[2])
        }
    }
}

fn split(c: &[P; 4]) -> ([P; 4], [P; 4]) {
    let ab = lerp(c[0], c[1], 0.5);
    let bc = lerp(c[1], c[2], 0.5);
    let cd = lerp(c[2], c[3], 0.5);
    let abc = lerp(ab, bc, 0.5);
    let bcd = lerp(bc, cd, 0.5);
    let m = lerp(abc, bcd, 0.5);
    ([c[0], ab, abc, m], [m, bcd, cd, c[3]])
}

fn dist_to_line(q: P, a: P, b: P) -> f64 {
    let d = sub(b, a);
    let l = len(d);
    if l < 1e-12 {
        return len(sub(q, a));
    }
    cross(d, sub(q, a)).abs() / l
}

/// Appends the points after c[0] down to c[3], each piece within `tol` of the curve.
fn flatten_cubic(c: &[P; 4], tol: f64, depth: u32, out: &mut Vec<P>) {
    let flat = dist_to_line(c[1], c[0], c[3]).max(dist_to_line(c[2], c[0], c[3]));
    // The control polygon also bounds how far the curve can run past its ends along the chord.
    let d = sub(c[3], c[0]);
    let dl = dot(d, d);
    let past = |q: P| {
        if dl < 1e-18 {
            return len(sub(q, c[0]));
        }
        let t = dot(sub(q, c[0]), d) / dl;
        if t < 0.0 { -t * dl.sqrt() } else if t > 1.0 { (t - 1.0) * dl.sqrt() } else { 0.0 }
    };
    let over = past(c[1]).max(past(c[2]));
    if depth >= 16 || (flat <= tol && over <= tol) {
        out.push(c[3]);
        return;
    }
    let (l, r) = split(c);
    flatten_cubic(&l, tol, depth + 1, out);
    flatten_cubic(&r, tol, depth + 1, out);
}

/// Cuts the curve into samples within `tol` of it. `max_step` (0: none) cuts the pieces of edges whose
/// anchors' looks differ so a gradient is sampled finely enough (`step_for` says which edges).
pub fn flatten(s: &Shape, tol: f64, max_step: f64, step_for: &dyn Fn(usize) -> bool) -> Flat {
    let n = s.anchors.len();
    let closed = s.is_closed();
    let mut out = Flat { samples: Vec::new(), closed };
    if n == 0 {
        return out;
    }
    if n == 1 {
        out.samples.push(Sample { p: s.anchors[0].p, edge: 0, s: 0.0, corner: false });
        return out;
    }
    let edges = if closed { n } else { n - 1 };
    let mut pts: Vec<P> = Vec::with_capacity(64);
    for e in 0..edges {
        let c = edge_cubic(s, e);
        pts.clear();
        pts.push(c[0]);
        if is_line(&c) {
            pts.push(c[3]);
        } else {
            flatten_cubic(&c, tol.max(1e-4), 0, &mut pts);
        }
        if max_step > 0.0 && step_for(e) {
            let mut fine = Vec::with_capacity(pts.len() * 2);
            fine.push(pts[0]);
            for w in pts.windows(2) {
                let l = len(sub(w[1], w[0]));
                let k = (l / max_step).ceil().max(1.0) as usize;
                for j in 1..=k {
                    fine.push(lerp(w[0], w[1], j as f64 / k as f64));
                }
            }
            std::mem::swap(&mut pts, &mut fine);
        }
        // Lengths along the edge, for `s`.
        let mut acc = vec![0.0f64; pts.len()];
        for j in 1..pts.len() {
            acc[j] = acc[j - 1] + len(sub(pts[j], pts[j - 1]));
        }
        let total = *acc.last().unwrap_or(&0.0);
        let first = if e == 0 { 0 } else { 1 };
        let last = if closed && e + 1 == edges { pts.len() - 1 } else { pts.len() };
        for j in first..last {
            let fr = if total > 1e-12 { (acc[j] / total) as f32 } else { j as f32 / (pts.len() - 1).max(1) as f32 };
            // The end of an edge is the start of the next (s = 0 there), except the open curve's last anchor.
            if j + 1 == pts.len() && e + 1 < edges {
                continue;
            }
            out.samples.push(Sample { p: pts[j], edge: e as u32, s: fr, corner: false });
        }
        if e + 1 < edges || (!closed && e + 1 == edges) {
            // The next anchor starts the next edge (pushed at the top of the next pass) or ends the curve.
        }
        if e + 1 < edges {
            let nb = s.anchors[e + 1].p;
            out.samples.push(Sample { p: nb, edge: (e + 1) as u32, s: 0.0, corner: false });
        }
    }
    // Drop repeated points (zero-length pieces).
    out.samples.dedup_by(|b, a| a.p == b.p);
    if closed && out.samples.len() > 1 && out.samples.first().map(|f| f.p) == out.samples.last().map(|l| l.p) {
        out.samples.pop();
    }
    // Sharp turns at anchors.
    let m = out.samples.len();
    if m >= 3 {
        for k in 0..m {
            if !closed && (k == 0 || k + 1 == m) {
                continue;
            }
            let a = out.samples[(k + m - 1) % m].p;
            let b = out.samples[k].p;
            let c = out.samples[(k + 1) % m].p;
            let (d1, d2) = (norm(sub(b, a)), norm(sub(c, b)));
            if dot(d1, d2) < (3.0f64).to_radians().cos() {
                out.samples[k].corner = true;
            }
        }
    }
    out
}

impl Flat {
    pub fn points(&self) -> Vec<P> {
        self.samples.iter().map(|s| s.p).collect()
    }
    /// The number of straight pieces.
    pub fn pieces(&self) -> usize {
        let m = self.samples.len();
        if self.closed { m } else { m.saturating_sub(1) }
    }
    pub fn length(&self) -> f64 {
        let m = self.samples.len();
        (0..self.pieces()).map(|k| len(sub(self.samples[(k + 1) % m].p, self.samples[k].p))).sum()
    }
    pub fn bounds(&self) -> [f64; 4] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for s in &self.samples {
            b[0] = b[0].min(s.p[0]);
            b[1] = b[1].min(s.p[1]);
            b[2] = b[2].max(s.p[0]);
            b[3] = b[3].max(s.p[1]);
        }
        b
    }
    /// Twice the signed area (> 0: the points go clockwise on the screen, y down).
    pub fn area2(&self) -> f64 {
        let m = self.samples.len();
        (0..m).map(|k| cross(self.samples[k].p, self.samples[(k + 1) % m].p)).sum()
    }
}

/// The distance from q to the polyline, the piece it is nearest and how far along that piece (0 to 1).
pub fn nearest(pts: &[P], closed: bool, q: P) -> (f64, usize, f64) {
    let m = pts.len();
    if m == 1 {
        return (len(sub(q, pts[0])), 0, 0.0);
    }
    let pieces = if closed { m } else { m - 1 };
    let mut best = (f64::MAX, 0, 0.0);
    for k in 0..pieces {
        let (a, b) = (pts[k], pts[(k + 1) % m]);
        let d = sub(b, a);
        let l2 = dot(d, d);
        let t = if l2 > 0.0 { (dot(sub(q, a), d) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let dist = len(sub(q, lerp(a, b, t)));
        if dist < best.0 {
            best = (dist, k, t);
        }
    }
    best
}

/// Non-zero winding: inside a closed polyline.
pub fn inside(pts: &[P], q: P) -> bool {
    let m = pts.len();
    let mut wn = 0i32;
    for k in 0..m {
        let (a, b) = (pts[k], pts[(k + 1) % m]);
        if a[1] <= q[1] {
            if b[1] > q[1] && cross(sub(b, a), sub(q, a)) > 0.0 {
                wn += 1;
            }
        } else if b[1] <= q[1] && cross(sub(b, a), sub(q, a)) < 0.0 {
            wn -= 1;
        }
    }
    wn != 0
}

/// Mean value coordinates of q inside the closed polygon `pts` (Floater 2003): weights that sum to 1, smooth
/// inside, linear along each edge. Written into `w`. Near an edge (within `eps`) the edge's two ends share it.
pub fn mvc(pts: &[P], q: P, w: &mut Vec<f64>) {
    let m = pts.len();
    w.clear();
    w.resize(m, 0.0);
    if m == 0 {
        return;
    }
    let eps = 1e-7;
    let mut r = Vec::with_capacity(m);
    let mut dir = Vec::with_capacity(m);
    for p in pts {
        let d = sub(*p, q);
        let l = len(d);
        if l < eps {
            for x in w.iter_mut() {
                *x = 0.0;
            }
            let i = r.len();
            w[i] = 1.0;
            return;
        }
        r.push(l);
        dir.push(d);
    }
    // tan(alpha_k / 2) for the angle at q between vertex k and k+1.
    let mut tanh = vec![0.0f64; m];
    for k in 0..m {
        let j = (k + 1) % m;
        let c = dot(dir[k], dir[j]) / (r[k] * r[j]);
        let s = cross(dir[k], dir[j]) / (r[k] * r[j]);
        if s.abs() < 1e-12 && c < 0.0 {
            // q on the edge k..j: linear between its ends.
            let t = r[k] / (r[k] + r[j]);
            for x in w.iter_mut() {
                *x = 0.0;
            }
            w[k] = 1.0 - t;
            w[j] = t;
            return;
        }
        // tan(a/2) = (1 - cos a) / sin a = sin a / (1 + cos a), signed by the turn.
        tanh[k] = s / (1.0 + c);
    }
    let mut sum = 0.0;
    for k in 0..m {
        let prev = (k + m - 1) % m;
        let wk = (tanh[prev] + tanh[k]) / r[k];
        w[k] = wk;
        sum += wk;
    }
    if sum.abs() > 1e-300 {
        for x in w.iter_mut() {
            *x /= sum;
        }
    }
}
