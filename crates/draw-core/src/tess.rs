//! A shape's looks turned into triangles (`mesh::Mesh`), bottom first: glow, outer bevel, fill (a colour, a
//! picture or a computed field), the fill's soft or anti-aliased edge, inner bevel, curve (with its gradient
//! and tube shading) and its round caps. Bands along the curve (glow, bevels, feathering, the curve itself)
//! are strips of triangles whose corners carry the colours, so they stay sharp at any zoom and cost what the
//! curve's length costs; only a fill whose colour varies across its inside (a gradient between points, or the
//! unified model's soft edge) needs a texture (`field`).

use crate::curve::{self, Flat, P};
use crate::field::{self, Field};
use crate::mesh::{Mesh, Tex, fade, over, rgba8};
use crate::shape::{self, At, Light, Resolved, Shape, interpolate, resolve};
use std::f64::consts::PI;

/// How a closed shape's fill colour is worked out from the object's colour and its points' colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillModel {
    /// The user's construct: the object's colour (RGBA + intensity) fills the inside; the points' colours hold
    /// at the edge and reach in as far as their intensity against the object's allows (a ramp from the edge to
    /// the deepest point; points at alpha 0 make a soft edge). Feathering is not a separate look.
    Unified,
    /// Fill gradients between the points' colours (the object's colour only where no point has its own), and
    /// feathering as its own look: a width per point, inside and outside the edge.
    Separate,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Physical pixels per unit of the shape's space (Drawdoo: 1; a theme at 150 %: 1.5; a zoomed canvas: more).
    pub scale: f32,
    /// How far the straight pieces may stray from the curve, in physical pixels.
    pub tol: f32,
    /// Anti-aliased edges: a fringe one physical pixel wide, half inside and half outside every edge.
    pub aa: bool,
    pub fill_model: FillModel,
    /// Computed fields: at most this many texels along the longer side, each at least `field_cell` physical
    /// pixels.
    pub field_max: u32,
    pub field_cell: f32,
    /// On edges whose anchors' looks differ, a sample at least every `attr_step` physical pixels (gradients).
    pub attr_step: f32,
    /// Corners of the light in tubes: how high it stands (degrees above the screen).
    pub light_elevation: f32,
    /// Work budget per shape (a shape from a buggy or hostile app must not stall the core): at most this many
    /// samples (the tolerance is loosened until it fits) and about this many triangles (looks are simplified,
    /// then left out, until it fits).
    pub max_samples: usize,
    pub max_tris: usize,
    /// Gradients between points' colours on convex shapes as colours at the fill's corners (no texture).
    pub vertex_gradients: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { scale: 1.0, tol: 0.25, aa: true, fill_model: FillModel::Separate, field_max: 128, field_cell: 2.0, attr_step: 6.0, light_elevation: 45.0, max_samples: 50_000, max_tris: 400_000, vertex_gradients: true }
    }
}

/// What a shape became.
#[derive(Clone, Debug, Default)]
pub struct Out {
    pub meshes: Vec<Mesh>,
    /// Textures computed for the meshes (`Tex::Field(i)`).
    pub fields: Vec<Field>,
    /// Left, top, right, bottom of everything drawn.
    pub bounds: [f32; 4],
    /// Samples of the flattened curve.
    pub samples: usize,
    /// 0: as asked; 1: tolerance loosened (too many samples); 2: rounder corners cut to fewer triangles;
    /// 3: glow, bevels and feathering left out; 4: only the fill and a plain curve (the budget, `Options`).
    pub degraded: u8,
}

impl Out {
    pub fn tris(&self) -> usize {
        self.meshes.iter().map(|m| m.tris()).sum()
    }
    pub fn vertices(&self) -> usize {
        self.meshes.iter().map(|m| m.vertices.len()).sum()
    }
    /// Bytes on the hand-over contract: meshes, plus the fields' pixels.
    pub fn bytes(&self) -> usize {
        self.meshes.iter().map(|m| m.bytes()).sum::<usize>() + self.fields.iter().map(|f| f.rgba.len()).sum::<usize>()
    }
}

/// The flattened curve with what the strips need.
struct Geo {
    pts: Vec<P>,
    closed: bool,
    corner: Vec<bool>,
    /// Per piece (from sample k to k+1): its direction and its normal (outward for a closed shape).
    dir: Vec<P>,
    nrm: Vec<P>,
    plen: Vec<f64>,
    /// The angle of one step of a round join (smaller: rounder, more triangles).
    fan: f64,
}

impl Geo {
    fn new(flat: &Flat) -> Geo {
        let pts = flat.points();
        let m = pts.len();
        let closed = flat.closed && m >= 3;
        let pieces = if closed { m } else { m.saturating_sub(1) };
        // Outward: for a closed curve going clockwise on the screen (y down) the outside is on the left.
        let sign = if closed && flat.area2() < 0.0 { -1.0 } else { 1.0 };
        let mut dir = Vec::with_capacity(pieces);
        let mut nrm = Vec::with_capacity(pieces);
        let mut plen = Vec::with_capacity(pieces);
        for k in 0..pieces {
            let d = curve::sub(pts[(k + 1) % m], pts[k]);
            let l = curve::len(d);
            let u = if l > 1e-12 { [d[0] / l, d[1] / l] } else { [1.0, 0.0] };
            dir.push(u);
            nrm.push([u[1] * sign, -u[0] * sign]);
            plen.push(l);
        }
        Geo { corner: flat.samples.iter().map(|s| s.corner).collect(), pts, closed, dir, nrm, plen, fan: PI / 10.0 }
    }
    fn m(&self) -> usize {
        self.pts.len()
    }
}

fn rot(n: P, a: f64) -> P {
    let (s, c) = a.sin_cos();
    [n[0] * c - n[1] * s, n[0] * s + n[1] * c]
}

/// A column of the strip: one sample's row corners. `n` is the normal used for that column (rotating
/// through a corner's fan), `k` the sample.
struct Col {
    k: usize,
    n: P,
    /// Per row: the corner's position.
    pos: Vec<P>,
}

/// Builds the columns of a strip whose rows lie `d(k, j)` along the normal (signed: + outward / left).
/// At a sharp turn, rows on its outer side sweep round the corner (a round join), rows on its inner side meet
/// at the mitre point (cut back so they never pass the neighbouring samples).
fn columns(g: &Geo, rows: usize, d: &dyn Fn(usize, usize) -> f64) -> Vec<Col> {
    let m = g.m();
    let mut cols = Vec::with_capacity(m + 8);
    if m < 2 {
        return cols;
    }
    let pieces = g.dir.len();
    for k in 0..m {
        let p = g.pts[k];
        let first_open = !g.closed && k == 0;
        let last_open = !g.closed && k + 1 == m;
        if first_open || last_open {
            let n = if first_open { g.nrm[0] } else { g.nrm[pieces - 1] };
            cols.push(Col { k, n, pos: (0..rows).map(|j| curve::add(p, curve::mul(n, d(k, j)))).collect() });
            continue;
        }
        let kin = (k + pieces - 1) % pieces;
        let (nin, nout) = (g.nrm[kin], g.nrm[k]);
        let sum = curve::add(nin, nout);
        let mid = curve::norm(sum);
        let cosh = curve::dot(mid, nin);
        if !g.corner[k] {
            let mit = if cosh > 0.5 { 1.0 / cosh } else { 2.0 };
            let n = mid;
            cols.push(Col { k, n, pos: (0..rows).map(|j| curve::add(p, curve::mul(n, d(k, j) * mit))).collect() });
            continue;
        }
        let turn = curve::cross(g.dir[kin], g.dir[k]);
        let ang = curve::dot(nin, nout).clamp(-1.0, 1.0).acos();
        let steps = ((ang / g.fan).ceil() as usize).clamp(1, 16);
        let signed = if turn >= 0.0 { ang } else { -ang };
        // The inner side's mitre, cut back to the shorter neighbouring piece.
        let lim = g.plen[kin].min(g.plen[k]);
        let inner = |dd: f64| -> P {
            if curve::len(sum) < 1e-6 {
                return p;
            }
            let mit = if cosh > 1e-3 { 1.0 / cosh } else { 1e3 };
            let reach = (dd.abs() * mit).min(lim.max(dd.abs()));
            curve::add(p, curve::mul(mid, reach * dd.signum()))
        };
        for st in 0..=steps {
            let n = rot(nin, signed * st as f64 / steps as f64);
            let pos = (0..rows)
                .map(|j| {
                    let dd = d(k, j);
                    if dd * turn > 0.0 || dd == 0.0 { curve::add(p, curve::mul(n, dd)) } else { inner(dd) }
                })
                .collect();
            cols.push(Col { k, n, pos });
        }
    }
    cols
}

/// Triangles between consecutive columns, row by row; colours from `color(k, j, n)`.
fn strip(g: &Geo, cols: &[Col], rows: usize, color: &dyn Fn(usize, usize, P) -> [f32; 4], uv: Option<&dyn Fn(usize, P) -> [f32; 2]>, mesh: &mut Mesh) {
    if cols.len() < 2 || rows < 2 {
        return;
    }
    let mut idx: Vec<u32> = Vec::with_capacity(cols.len() * rows);
    for c in cols {
        for j in 0..rows {
            let q = c.pos[j];
            let col = rgba8(color(c.k, j, c.n));
            let i = match uv {
                Some(f) => mesh.vt([q[0] as f32, q[1] as f32], f(c.k, q), col),
                None => mesh.v([q[0] as f32, q[1] as f32], col),
            };
            idx.push(i);
        }
    }
    let nc = cols.len();
    let pairs = if g.closed { nc } else { nc - 1 };
    for a in 0..pairs {
        let b = (a + 1) % nc;
        for j in 0..rows - 1 {
            let (a0, a1) = (idx[a * rows + j], idx[a * rows + j + 1]);
            let (b0, b1) = (idx[b * rows + j], idx[b * rows + j + 1]);
            mesh.quad(a0, a1, b0, b1);
        }
    }
}

/// A round cap at an open end: rings at the radii `r(i)` from the end, sweeping half a turn from the normal
/// through the outward tangent to the other side.
fn cap(center: P, n: P, outward: P, rings: usize, r: &dyn Fn(usize) -> f64, color: &dyn Fn(usize, P) -> [f32; 4], steps: usize, mesh: &mut Mesh) {
    // Which way to turn from n to reach the tangent first.
    let sgn = if curve::cross(n, outward) >= 0.0 { 1.0 } else { -1.0 };
    let mut prev: Option<Vec<u32>> = None;
    for st in 0..=steps {
        let dirn = rot(n, sgn * PI * st as f64 / steps as f64);
        let ring: Vec<u32> = (0..rings)
            .map(|i| {
                let q = curve::add(center, curve::mul(dirn, r(i)));
                mesh.v([q[0] as f32, q[1] as f32], rgba8(color(i, dirn)))
            })
            .collect();
        if let Some(p) = &prev {
            for i in 0..rings - 1 {
                mesh.quad(p[i], p[i + 1], ring[i], ring[i + 1]);
            }
        }
        prev = Some(ring);
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn light_dir(l: &Light) -> P {
    let a = (l.from_deg as f64).to_radians();
    [a.cos(), a.sin()]
}

/// A highlight or shadow over nothing: `shade` > 0 lights, < 0 darkens (premultiplied).
fn shade_col(l: &Light, shade: f32) -> [f32; 4] {
    if shade >= 0.0 { fade(shape::pm4(l.highlight), shade.min(1.0)) } else { fade(shape::pm4(l.shadow), (-shade).min(1.0)) }
}

/// The curve's colour at `f` across its width (-1 to 1, on the side of normal `n`), with tube shading.
fn stroke_color(at: &At, l: &Light, ld: P, elev: f64, f: f32, n: P) -> [f32; 4] {
    let base = at.stroke;
    if at.tube == 0.0 {
        return base;
    }
    let f = f.clamp(-1.0, 1.0) as f64;
    let t = at.tube.signum() as f64;
    // The tube's surface normal: tilted across the curve (toward n for f > 0), up out of the screen at f = 0.
    let up = (1.0 - f * f).max(0.0).sqrt();
    let n3 = [n[0] * f * t, n[1] * f * t, up];
    let (ce, se) = (elev.cos(), elev.sin());
    let l3 = [ld[0] * ce, ld[1] * ce, se];
    let lit = n3[0] * l3[0] + n3[1] * l3[1] + n3[2] * l3[2];
    let s = if lit >= se { (lit - se) / (1.0 - se) } else { -(se - lit) / (1.0 + se) };
    let k = (at.tube.abs() as f64 * s) as f32;
    over(shade_col(l, k), base)
}

/// Turns a shape into meshes.
pub fn tessellate(s: &Shape, o: &Options) -> Out {
    let mut out = Out::default();
    let n = s.anchors.len();
    if n == 0 {
        return out;
    }
    let scale = o.scale.max(1e-3) as f64;
    let aa = if o.aa { 1.0 / scale } else { 0.0 };
    let res: Vec<Resolved> = s.anchors.iter().map(|a| resolve(a, &s.look)).collect();
    let closed = s.is_closed();
    let differs = |e: usize| {
        let (a, b) = (&res[e], &res[(e + 1) % n]);
        a.stroke != b.stroke || a.fill != b.fill || a.glow != b.glow || a.bevel_in != b.bevel_in || a.bevel_out != b.bevel_out || a.tube != b.tube || a.feather != b.feather
    };
    let (mut tol, mut step) = (o.tol as f64 / scale, o.attr_step as f64 / scale);
    let mut flat = curve::flatten(s, tol, step, &differs);
    let mut tries = 0;
    while flat.samples.len() > o.max_samples.max(16) && tries < 8 {
        tol *= 4.0;
        step *= 4.0;
        flat = curve::flatten(s, tol, step, &differs);
        tries += 1;
        out.degraded = 1;
    }
    out.samples = flat.samples.len();
    let at: Vec<At> = flat.samples.iter().map(|sm| interpolate(&res[sm.edge as usize], &res[(sm.edge as usize + 1) % n], sm.s)).collect();
    let mut g = Geo::new(&flat);
    let m = g.m();
    // The budget: about how many triangles the looks would make; simplify until it fits.
    let corners = g.corner.iter().filter(|c| **c).count();
    let glow_on = at.iter().any(|a| a.glow.size > 0.0 && a.glow.color[3] > 0.0);
    let bev_on = at.iter().any(|a| a.bevel_in.size > 0.0 || a.bevel_out.size > 0.0);
    let tube_on = at.iter().any(|a| a.tube != 0.0);
    let est = |fan_steps: usize, extras: bool| -> usize {
        let rows = 4 + if tube_on { 7 } else { 0 } + 5 + if extras { (if glow_on { 10 } else { 0 }) + (if bev_on { 10 } else { 0 }) } else { 0 };
        (m + corners * fan_steps) * rows * 2
    };
    let mut extras = true;
    if est(10, true) > o.max_tris {
        g.fan = PI / 2.0;
        out.degraded = out.degraded.max(2);
        if est(2, true) > o.max_tris {
            extras = false;
            out.degraded = 3;
            if est(2, false) > o.max_tris {
                out.degraded = 4;
            }
        }
    }
    let opacity = s.look.opacity.clamp(0.0, 1.0);
    let light = s.look.light;
    let ld = light_dir(&light);
    let elev = (o.light_elevation as f64).to_radians();
    let mut plain = Mesh::new(Tex::None);

    // A lone point: a dot as wide as its width.
    if m == 1 {
        let a = at[0];
        let r = (a.w as f64 / 2.0).max(0.5 / scale);
        let p = g.pts[0];
        let c = fade(a.stroke, opacity);
        let rings = if o.aa { 3 } else { 2 };
        let rr = move |i: usize| match i {
            0 => 0.0,
            1 => if o.aa { (r - aa / 2.0).max(0.0) } else { r },
            _ => r + aa / 2.0,
        };
        let col = move |i: usize, _n: P| if i < 2 || !o.aa { c } else { [0.0; 4] };
        cap(p, [0.0, -1.0], [1.0, 0.0], rings, &rr, &col, 16, &mut plain);
        cap(p, [0.0, 1.0], [-1.0, 0.0], rings, &rr, &col, 16, &mut plain);
        finish(&mut out, plain);
        return out;
    }

    // ---------------------------------------------------------------- glow (under everything)
    let has_glow = extras && glow_on;
    if has_glow {
        // f: 0 at the curve's edge (its half width), 1 at the glow's end; alpha (1 - f)^2.
        let fr = [0.0f64, 0.25, 0.5, 0.75, 1.0];
        let glow_a = |a: &At, f: f64| fade(a.glow.color, (((1.0 - f) * (1.0 - f)) as f32) * opacity);
        if closed {
            let rows = 1 + fr.len();
            let d = |k: usize, j: usize| -> f64 {
                let a = &at[k];
                if j == 0 { 0.0 } else { a.w as f64 / 2.0 + a.glow.size as f64 * fr[j - 1] }
            };
            let cols = columns(&g, rows, &d);
            let col = |k: usize, j: usize, _n: P| glow_a(&at[k], if j == 0 { 0.0 } else { fr[j - 1] });
            strip(&g, &cols, rows, &col, None, &mut plain);
        } else {
            // Both sides, mirrored (the band under the curve itself at full strength), then round caps.
            let rowsv: Vec<(f64, f64)> = fr.iter().rev().map(|f| (-1.0, *f)).chain(fr.iter().map(|f| (1.0, *f))).collect();
            let rows = rowsv.len();
            let d = |k: usize, j: usize| -> f64 {
                let a = &at[k];
                let (sg, f) = rowsv[j];
                sg * (a.w as f64 / 2.0 + a.glow.size as f64 * f)
            };
            let cols = columns(&g, rows, &d);
            let col = |k: usize, j: usize, _n: P| glow_a(&at[k], rowsv[j].1);
            strip(&g, &cols, rows, &col, None, &mut plain);
            for (k, outward) in [(0usize, curve::mul(g.dir[0], -1.0)), (m - 1, g.dir[g.dir.len() - 1])] {
                let a = at[k];
                let r = move |i: usize| if i == 0 { 0.0 } else { a.w as f64 / 2.0 + a.glow.size as f64 * fr[i - 1] };
                let c = move |i: usize, _n: P| if i == 0 { fade(a.glow.color, opacity) } else { fade(a.glow.color, (((1.0 - fr[i - 1]).powi(2)) as f32) * opacity) };
                let nn = if k == 0 { g.nrm[0] } else { g.nrm[g.nrm.len() - 1] };
                cap(g.pts[k], nn, outward, 1 + fr.len(), &r, &c, 12, &mut plain);
            }
        }
    }

    // ---------------------------------------------------------------- outer bevel
    let bevel_rows = |inner: bool, k: usize, j: usize| -> f64 {
        // j = 0: half a pixel on the far side of the edge (nothing), j = 1: the edge (full), 2..=4: across.
        let b = if inner { at[k].bevel_in } else { at[k].bevel_out };
        let sgn = if inner { -1.0 } else { 1.0 };
        match j {
            0 => -sgn * aa / 2.0,
            1 => sgn * aa / 2.0,
            _ => sgn * (aa / 2.0).max(b.size as f64 * (j - 1) as f64 / 3.0),
        }
    };
    let bevel_col = |inner: bool, k: usize, j: usize, nn: P| -> [f32; 4] {
        let b = if inner { at[k].bevel_in } else { at[k].bevel_out };
        if j == 0 || b.size <= 0.0 {
            return [0.0; 4];
        }
        let f = ((j as f32 - 1.0) / 3.0).clamp(0.0, 1.0);
        let facing = curve::dot(nn, ld) as f32;
        let k2 = b.depth * facing * (1.0 - f).powf(1.5);
        fade(shade_col(&light, k2), opacity)
    };
    if extras && closed && at.iter().any(|a| a.bevel_out.size > 0.0 && a.bevel_out.depth != 0.0) {
        let d = |k: usize, j: usize| bevel_rows(false, k, j);
        let cols = columns(&g, 5, &d);
        let col = |k: usize, j: usize, nn: P| bevel_col(false, k, j, nn);
        strip(&g, &cols, 5, &col, None, &mut plain);
    }

    // ---------------------------------------------------------------- fill
    if closed {
        let fill_varies = at.iter().any(|a| a.fill != at[0].fill) || {
            let objc = s.look.fill.pm();
            o.fill_model == FillModel::Unified && at.iter().any(|a| a.fill != objc)
        };
        let feather = extras && o.fill_model == FillModel::Separate && at.iter().any(|a| a.feather.inside > 0.0 || a.feather.outside > 0.0);
        let picture = s.look.picture.as_ref();
        let visible = picture.is_some() || at.iter().any(|a| a.fill[3] > 0.0) || s.look.fill.c[3] > 0.0;
        if visible {
            let inside = |k: usize| -> f64 { if feather { at[k].feather.inside as f64 + aa / 2.0 } else { aa / 2.0 } };
            let outside = |k: usize| -> f64 { if feather { at[k].feather.outside as f64 + aa / 2.0 } else { aa / 2.0 } };
            // The fill itself: the curve pulled in by the inner half of the soft edge.
            let (inner_pts, inner_k): (Vec<P>, Vec<usize>) = if aa > 0.0 || feather {
                let cols = columns(&g, 1, &|k, _| -inside(k));
                (cols.iter().map(|c| c.pos[0]).collect(), cols.iter().map(|c| c.k).collect())
            } else {
                (g.pts.clone(), (0..m).collect())
            };
            // What the fill is textured with, and its colour per corner.
            // A gradient between the points' colours on a convex shape: colours at the fill's corners (all on
            // the outline) are enough, the GPU blends them (exact for a gradient along one direction on a
            // rectangle), so no texture is computed.
            let convex = {
                let mut pos = false;
                let mut neg = false;
                for k in 0..g.dir.len() {
                    let c = curve::cross(g.dir[k], g.dir[(k + 1) % g.dir.len()]);
                    pos |= c > 1e-9;
                    neg |= c < -1e-9;
                }
                !(pos && neg)
            };
            let vertex_grad = fill_varies && o.fill_model == FillModel::Separate && convex && picture.is_none() && o.vertex_gradients;
            let (tex, field_ix) = if let Some(pic) = picture {
                (Tex::Picture(pic.tex), None)
            } else if fill_varies && !vertex_grad {
                let objc = s.look.fill;
                let vals: Vec<([f32; 4], f32)> = at.iter().map(|a| (a.fill, a.fill_i)).collect();
                let margin = if feather { (0..m).map(|k| outside(k)).fold(0.0, f64::max) } else { aa };
                let fld = field::fill_field(&g.pts, &vals, (objc.pm(), objc.i), o.fill_model, margin, o.field_cell as f64 / scale, o.field_max);
                out.fields.push(fld);
                (Tex::Field((out.fields.len() - 1) as u32), Some(out.fields.len() - 1))
            } else {
                (Tex::None, None)
            };
            let solid = fade(at[0].fill, opacity);
            let white = [opacity, opacity, opacity, opacity];
            let pic_uv = picture.map(|p| picture_mapper(s, p, &flat));
            let field_rect = field_ix.map(|ix| (out.fields[ix].origin, out.fields[ix].size));
            let uv_of = |k: usize, q: P| -> [f32; 2] {
                if let Some((o, sz)) = field_rect {
                    [(q[0] as f32 - o[0]) / sz[0], (q[1] as f32 - o[1]) / sz[1]]
                } else if let Some(f) = &pic_uv {
                    f(k, q)
                } else {
                    [0.0, 0.0]
                }
            };
            let mut fm = Mesh::new(tex);
            let base_col = if tex == Tex::None { solid } else { white };
            // Triangulate the (pulled-in) fill. Its corners are the outline's (lyon keeps their positions), plus
            // any where the outline crosses itself; each knows the curve sample it belongs to.
            if let Some((verts, idx)) = fill_triangles(&inner_pts) {
                let c8 = rgba8(base_col);
                let mut by_pos = std::collections::HashMap::with_capacity(inner_pts.len());
                for (i, q) in inner_pts.iter().enumerate() {
                    by_pos.insert(((q[0] as f32).to_bits(), (q[1] as f32).to_bits()), inner_k[i]);
                }
                for q in &verts {
                    let kq = || by_pos.get(&((q[0] as f32).to_bits(), (q[1] as f32).to_bits())).copied().unwrap_or_else(|| nearest_sample(&g.pts, *q));
                    if vertex_grad {
                        fm.vt([q[0] as f32, q[1] as f32], [0.0, 0.0], rgba8(fade(at[kq()].fill, opacity)));
                        continue;
                    }
                    let uv = if tex == Tex::None { [0.0, 0.0] } else { uv_of(kq(), *q) };
                    fm.vt([q[0] as f32, q[1] as f32], uv, c8);
                }
                for t in idx.chunks_exact(3) {
                    fm.tri(t[0], t[1], t[2]);
                }
            }
            // The soft edge: from the fill's own alpha inside to nothing outside.
            let fr = if feather { vec![0.0f64, 0.25, 0.5, 0.75, 1.0] } else { vec![0.0, 1.0] };
            let rows = fr.len();
            let d = |k: usize, j: usize| -inside(k) + (inside(k) + outside(k)) * fr[j];
            let cols = columns(&g, rows, &d);
            let col = |k: usize, j: usize, _n: P| {
                let a = 1.0 - smooth(fr[j] as f32);
                if tex == Tex::None { fade(at[k].fill, a * opacity) } else { fade(white, a) }
            };
            if tex == Tex::None {
                strip(&g, &cols, rows, &col, None, &mut fm);
            } else {
                strip(&g, &cols, rows, &col, Some(&uv_of), &mut fm);
            }
            if tex == Tex::None {
                plain.append(&fm);
            } else {
                finish(&mut out, std::mem::replace(&mut plain, Mesh::new(Tex::None)));
                out.meshes.push(fm);
            }
        }
    }

    // ---------------------------------------------------------------- inner bevel
    if extras && closed && at.iter().any(|a| a.bevel_in.size > 0.0 && a.bevel_in.depth != 0.0) {
        let d = |k: usize, j: usize| bevel_rows(true, k, j);
        let cols = columns(&g, 5, &d);
        let col = |k: usize, j: usize, nn: P| bevel_col(true, k, j, nn);
        strip(&g, &cols, 5, &col, None, &mut plain);
    }

    // ---------------------------------------------------------------- the curve
    if at.iter().any(|a| a.w > 0.0 && a.stroke[3] > 0.0) {
        let tube = out.degraded < 4 && tube_on;
        // Across the width, from one edge (-1) to the other (1); the outer rows are the anti-aliasing fringe.
        let fr: Vec<f32> = if tube { vec![-1.0, -2.0 / 3.0, -1.0 / 3.0, 0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] } else { vec![-1.0, 1.0] };
        let nfr = fr.len();
        let rows = nfr + if o.aa { 2 } else { 0 };
        let width = |k: usize| -> (f64, f32) {
            // Half width of the solid part, and the alpha left for lines thinner than a pixel.
            let w = at[k].w as f64;
            if aa > 0.0 && w < aa { (0.0, (w / aa) as f32) } else { ((w - aa) / 2.0, 1.0) }
        };
        let d = |k: usize, j: usize| -> f64 {
            let (h, _) = width(k);
            if !o.aa {
                return h * fr[j] as f64;
            }
            if j == 0 {
                -(h + aa)
            } else if j == rows - 1 {
                h + aa
            } else {
                h * fr[j - 1] as f64
            }
        };
        let cols = columns(&g, rows, &d);
        let col = |k: usize, j: usize, nn: P| -> [f32; 4] {
            let (_, thin) = width(k);
            if o.aa && (j == 0 || j == rows - 1) {
                return [0.0; 4];
            }
            let f = if o.aa { fr[j - 1] } else { fr[j] };
            fade(stroke_color(&at[k], &light, ld, elev, f, nn), thin * opacity)
        };
        strip(&g, &cols, rows, &col, None, &mut plain);
        if !closed && s.look.cap == shape::Cap::Round {
            for (k, outward, nn) in [(0usize, curve::mul(g.dir[0], -1.0), g.nrm[0]), (m - 1, g.dir[g.dir.len() - 1], g.nrm[g.nrm.len() - 1])] {
                let a = at[k];
                let (h, thin) = width(k);
                let fr2: Vec<f32> = if tube { vec![0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] } else { vec![0.0, 1.0] };
                let rings = fr2.len() + if o.aa { 1 } else { 0 };
                let r = |i: usize| if i < fr2.len() { h * fr2[i] as f64 } else { h + aa };
                let c = |i: usize, dirn: P| if i < fr2.len() { fade(stroke_color(&a, &light, ld, elev, fr2[i], dirn), thin * opacity) } else { [0.0; 4] };
                cap(g.pts[k], nn, outward, rings, &r, &c, 12, &mut plain);
            }
        }
    }
    finish(&mut out, plain);
    out
}



/// Adds a mesh if it holds anything, and grows the bounds.
fn finish(out: &mut Out, mesh: Mesh) {
    if mesh.is_empty() {
        return;
    }
    let mut b = if out.meshes.is_empty() { [f32::MAX, f32::MAX, f32::MIN, f32::MIN] } else { out.bounds };
    for v in &mesh.vertices {
        b[0] = b[0].min(v.pos[0]);
        b[1] = b[1].min(v.pos[1]);
        b[2] = b[2].max(v.pos[0]);
        b[3] = b[3].max(v.pos[1]);
    }
    out.bounds = b;
    out.meshes.push(mesh);
}


fn nearest_sample(pts: &[P], q: P) -> usize {
    let mut best = (f64::MAX, 0);
    for (i, p) in pts.iter().enumerate() {
        let d = curve::len(curve::sub(*p, q));
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1
}

/// Where each place lies on the shape's picture: through `frame`, or the anchors' `uv` interpolated along
/// the edges.
fn picture_mapper<'a>(s: &'a Shape, p: &'a shape::PictureFill, flat: &'a Flat) -> Box<dyn Fn(usize, P) -> [f32; 2] + 'a> {
    if let Some(f) = p.frame {
        let (o, ax, ay) = (f[0], f[1], f[2]);
        let det = ax[0] * ay[1] - ax[1] * ay[0];
        return Box::new(move |_k, q| {
            let d = [q[0] - o[0], q[1] - o[1]];
            if det.abs() < 1e-12 {
                return [0.0, 0.0];
            }
            let u = (d[0] * ay[1] - d[1] * ay[0]) / det;
            let v = (ax[0] * d[1] - ax[1] * d[0]) / det;
            [u as f32, v as f32]
        });
    }
    let n = s.anchors.len();
    Box::new(move |k, _q| {
        let sm = flat.samples.get(k).copied().unwrap_or(flat.samples[0]);
        let a = s.anchors[sm.edge as usize].uv.unwrap_or([0.0, 0.0]);
        let b = s.anchors[(sm.edge as usize + 1) % n].uv.unwrap_or([0.0, 0.0]);
        [a[0] + (b[0] - a[0]) * sm.s, a[1] + (b[1] - a[1]) * sm.s]
    })
}

/// Fills a closed outline (non-zero rule: a curve that crosses itself is filled where it winds), as corners
/// and triangles. None if the tessellator gives up (the shape is then drawn without its fill).
pub fn fill_triangles(pts: &[P]) -> Option<(Vec<P>, Vec<u32>)> {
    use lyon_tessellation::math::point;
    use lyon_tessellation::path::Path;
    use lyon_tessellation::{BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers};
    if pts.len() < 3 {
        return None;
    }
    let mut b = Path::builder();
    b.begin(point(pts[0][0] as f32, pts[0][1] as f32));
    for q in &pts[1..] {
        b.line_to(point(q[0] as f32, q[1] as f32));
    }
    b.end(true);
    let path = b.build();
    let mut buf: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let mut t = FillTessellator::new();
    let r = t.tessellate_path(&path, &FillOptions::non_zero().with_tolerance(0.05), &mut BuffersBuilder::new(&mut buf, |v: FillVertex| v.position().to_array()));
    if r.is_err() || buf.indices.is_empty() {
        return None;
    }
    Some((buf.vertices.iter().map(|v| [v[0] as f64, v[1] as f64]).collect(), buf.indices))
}
