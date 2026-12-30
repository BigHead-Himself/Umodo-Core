//! The curve of an object, as drawing and hit testing need it.

use crate::geom::{self, GPt, Head, Sample, V, v};
use crate::model::{Object, Point};

/// An object's curve, worked out once and kept until the object changes.
#[derive(Clone, Debug)]
pub struct Geo {
    /// The whole curve (hit testing).
    pub samples: Vec<Sample>,
    /// The curve to draw: cut short under an arrow's head.
    pub shaft: Vec<Sample>,
    pub head: Option<Head>,
    /// Left, top, right, bottom, with the stroke's width.
    pub bbox: [f64; 4],
}

impl Point {
    /// The point as the geometry sees it.
    pub fn gpt(&self) -> GPt {
        GPt { p: v(self.x, self.y), thick: self.thickness, curv: self.curvature, even: self.even, handles: self.handles, round: self.round }
    }
}

impl Object {
    pub fn gpts(&self) -> Vec<GPt> {
        self.points.iter().map(Point::gpt).collect()
    }

    /// `scale`: pixels per full-HD pixel where it was drawn, for the head of an arrow.
    pub fn geo(&self, scale: f64) -> Geo {
        let samples = geom::samples(&self.gpts(), self.closed, 0.2);
        let mut shaft = samples.clone();
        let arrow = self.arrow && !self.is_closed_shape() && samples.len() > 2;
        let head = if arrow { geom::arrow_head(&mut shaft, self.points.last().map_or(2.0, |p| p.thickness), scale) } else { None };
        let mut bbox = if samples.is_empty() { [0.0; 4] } else { geom::bounds(&samples) };
        for p in head.iter().flat_map(|h| [h.tip, h.left, h.right]) {
            bbox = [bbox[0].min(p.x), bbox[1].min(p.y), bbox[2].max(p.x), bbox[3].max(p.y)];
        }
        Geo { samples, shaft, head, bbox }
    }
}

/// What holds all of these objects: left, top, right, bottom.
pub fn bounds<'a>(objects: impl Iterator<Item = &'a Object>) -> Option<[f64; 4]> {
    objects.map(|o| o.geo(1.0).bbox).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
}

/// The triangles that fill an outline that doesn't cross itself, by its corners' numbers.
pub fn triangles(poly: &[V]) -> Vec<[usize; 3]> {
    let area: f64 = geom::signed_area(poly);
    let mut left: Vec<usize> = (0..poly.len()).collect();
    if area < 0.0 {
        left.reverse();
    }
    // Corners in a straight line, or on each other, only cost time.
    left.dedup_by(|a, b| poly[*a].dist(poly[*b]) < 1e-9);
    let mut out = Vec::with_capacity(left.len());
    let side = |a: V, b: V, c: V| (b - a).cross(c - a);
    let mut at = 0;
    let mut tried = 0;
    while left.len() > 3 {
        let n = left.len();
        let (a, b, c) = (left[(at + n - 1) % n], left[at % n], left[(at + 1) % n]);
        let (pa, pb, pc) = (poly[a], poly[b], poly[c]);
        let turn = side(pa, pb, pc);
        // An ear: it turns the way of the outline, and no other corner lies in it.
        let ear = turn > 0.0 && !left.iter().any(|i| {
            let p = poly[*i];
            ![a, b, c].contains(i) && side(pa, pb, p) > 0.0 && side(pb, pc, p) > 0.0 && side(pc, pa, p) > 0.0
        });
        if ear || turn.abs() < 1e-12 || tried >= n {
            if turn.abs() >= 1e-12 {
                out.push([a, b, c]);
            }
            left.remove(at % n);
            // The next one but one, so that no thin fans come out.
            at = if left.is_empty() { 0 } else { (at + 1) % left.len() };
            tried = 0;
        } else {
            at = (at + 1) % n;
            tried += 1;
        }
    }
    if let [a, b, c] = left[..] {
        out.push([a, b, c]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hollow_shape_is_filled_without_what_is_outside_of_it() {
        // An L: 3 squares of 1.
        let l = [v(0.0, 0.0), v(2.0, 0.0), v(2.0, 1.0), v(1.0, 1.0), v(1.0, 2.0), v(0.0, 2.0)];
        for turned in [false, true] {
            let mut l = l.to_vec();
            if turned {
                l.reverse();
            }
            let t = triangles(&l);
            let area: f64 = t.iter().map(|t| ((l[t[1]] - l[t[0]]).cross(l[t[2]] - l[t[0]]) / 2.0).abs()).sum();
            assert_eq!((t.len(), area), (4, 3.0));
        }
        assert!(triangles(&[v(0.0, 0.0), v(1.0, 0.0)]).is_empty());
    }
}
