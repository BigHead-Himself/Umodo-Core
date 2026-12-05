//! A closed shape's fill colour where it varies across the inside, worked out per texel of a small texture
//! that the fill's triangles are mapped onto (the GPU smooths between texels).
//!
//! - The points' fill colours are interpolated along the edge (by intensity, `shape::bias`) and carried inside
//!   with mean value coordinates (smooth, and equal to the edge's colour at the edge), each weighed by its
//!   intensity: `B`.
//! - Unified model: the object's colour fills the deep inside, `B` holds at the edge, and between them a ramp
//!   over the depth (distance to the edge over the deepest distance, 0 to 1) whose halfway point sits at
//!   `i_edge / (i_edge + i_object)`: a soft edge when the points' alpha is 0.
//! - Separate model: `B` alone (gradients between points); feathering is drawn as a band (`tess`).

use crate::curve::{self, P};
use crate::tess::FillModel;

/// A computed texture: `origin` and `size` (in the shape's space) are what it covers.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub origin: [f32; 2],
    pub size: [f32; 2],
    pub w: u32,
    pub h: u32,
    /// Premultiplied sRGB, 4 bytes a texel, rows from the top.
    pub rgba: Vec<u8>,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    if b <= a {
        return if x >= b { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The object's share at depth `u` (0 at the edge, 1 deepest) when the edge's intensity is `ie` and the
/// object's `io`: half at `ie / (ie + io)`, the ramp spanning twice that from the nearer end.
pub fn ramp(u: f32, ie: f32, io: f32) -> f32 {
    let sum = ie + io;
    let m = if sum > 0.0 { (ie / sum).clamp(0.001, 0.999) } else { 0.5 };
    if m <= 0.5 { smoothstep(0.0, 2.0 * m, u) } else { smoothstep(2.0 * m - 1.0, 1.0, u) }
}

/// The fill field of the closed outline `poly` (the flattened curve), with each sample's fill colour
/// (premultiplied) and intensity in `vals`, the object's colour and intensity in `obj`. Texels reach `margin`
/// past the outline (they take the nearest edge colour there, for bands drawn outside); each texel is at
/// least `cell` units, at most `max` along the longer side.
pub fn fill_field(poly: &[P], vals: &[([f32; 4], f32)], obj: ([f32; 4], f32), model: FillModel, margin: f64, cell: f64, max: u32) -> Field {
    // A long outline is thinned for the per-texel distances (at most 256 pieces): the cost stays bounded.
    let thin: Vec<P>;
    let thin_vals: Vec<([f32; 4], f32)>;
    let (poly, vals) = if poly.len() > 256 {
        let k = poly.len().div_ceil(256);
        thin = poly.iter().step_by(k).copied().collect();
        thin_vals = vals.iter().step_by(k).copied().collect();
        (&thin[..], &thin_vals[..])
    } else {
        (poly, vals)
    };
    let m = poly.len();
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for q in poly {
        b[0] = b[0].min(q[0]);
        b[1] = b[1].min(q[1]);
        b[2] = b[2].max(q[0]);
        b[3] = b[3].max(q[1]);
    }
    let longer = (b[2] - b[0]).max(b[3] - b[1]).max(1e-6) + 2.0 * margin;
    let c = cell.max(longer / max.max(2) as f64).max(1e-6);
    let pad = margin + c;
    let (x0, y0) = (b[0] - pad, b[1] - pad);
    let w = (((b[2] - b[0]) + 2.0 * pad) / c).ceil().max(2.0) as usize;
    let h = (((b[3] - b[1]) + 2.0 * pad) / c).ceil().max(2.0) as usize;
    let mut rgba = vec![0u8; w * h * 4];
    if m < 3 {
        return Field { origin: [x0 as f32, y0 as f32], size: [(w as f64 * c) as f32, (h as f64 * c) as f32], w: w as u32, h: h as u32, rgba };
    }
    // A lighter outline for the mean value coordinates: the colours vary smoothly along it.
    let step = m.div_ceil(96).max(1);
    let mut sp: Vec<P> = Vec::with_capacity(m / step + 1);
    let mut sv: Vec<([f32; 4], f32)> = Vec::with_capacity(m / step + 1);
    let mut k = 0;
    while k < m {
        sp.push(poly[k]);
        sv.push(vals[k]);
        k += step;
    }
    let mut depth = vec![-1.0f32; w * h];
    let mut edge = vec![([0f32; 4], 0f32); w * h];
    let mut deepest = 0.0f32;
    for j in 0..h {
        for i in 0..w {
            let q = [x0 + (i as f64 + 0.5) * c, y0 + (j as f64 + 0.5) * c];
            let (d, piece, t) = curve::nearest(poly, true, q);
            let (a, bb) = (vals[piece], vals[(piece + 1) % m]);
            let t = t as f32;
            let mut col = [0f32; 4];
            for ch in 0..4 {
                col[ch] = a.0[ch] + (bb.0[ch] - a.0[ch]) * t;
            }
            edge[j * w + i] = (col, a.1 + (bb.1 - a.1) * t);
            if curve::inside(poly, q) {
                depth[j * w + i] = d as f32;
                deepest = deepest.max(d as f32);
            } else if d > margin + c {
                edge[j * w + i].0 = [0.0; 4];
            }
        }
    }
    let mut wts = Vec::with_capacity(sp.len());
    for j in 0..h {
        for i in 0..w {
            let ix = j * w + i;
            let out = if depth[ix] < 0.0 {
                edge[ix].0
            } else {
                let q = [x0 + (i as f64 + 0.5) * c, y0 + (j as f64 + 0.5) * c];
                curve::mvc(&sp, q, &mut wts);
                let (mut acc, mut wsum, mut isum, mut wplain) = ([0f64; 4], 0f64, 0f64, 0f64);
                for (k, wk) in wts.iter().enumerate() {
                    let (cc, ii) = sv[k];
                    let wi = wk * ii.max(1e-4) as f64;
                    for ch in 0..4 {
                        acc[ch] += wi * cc[ch] as f64;
                    }
                    wsum += wi;
                    isum += wk * ii as f64;
                    wplain += wk;
                }
                let mut bcol = [0f32; 4];
                if wsum.abs() > 1e-12 {
                    for ch in 0..4 {
                        bcol[ch] = (acc[ch] / wsum) as f32;
                    }
                } else {
                    bcol = edge[ix].0;
                }
                let ie = if wplain.abs() > 1e-12 { (isum / wplain) as f32 } else { edge[ix].1 };
                match model {
                    FillModel::Separate => bcol,
                    FillModel::Unified => {
                        let u = if deepest > 0.0 { depth[ix] / deepest } else { 1.0 };
                        let k = ramp(u, ie.max(0.0), obj.1.max(0.0));
                        let mut o = [0f32; 4];
                        for ch in 0..4 {
                            o[ch] = bcol[ch] + (obj.0[ch] - bcol[ch]) * k;
                        }
                        o
                    }
                }
            };
            let a = out[3].clamp(0.0, 1.0);
            let px = [out[0].clamp(0.0, a), out[1].clamp(0.0, a), out[2].clamp(0.0, a), a];
            let o8 = crate::mesh::rgba8(px);
            rgba[ix * 4..ix * 4 + 4].copy_from_slice(&o8);
        }
    }
    Field { origin: [x0 as f32, y0 as f32], size: [(w as f64 * c) as f32, (h as f64 * c) as f32], w: w as u32, h: h as u32, rgba }
}
