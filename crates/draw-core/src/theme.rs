//! Themes made of drawdoos (research, 2026-12-04): each part of the interface (a tab at rest, hovered, active; a
//! panel; a handle) is a shape drawn once at any size; the core stretches it to every rectangle it fills,
//! keeping the corners as drawn and stretching the straight sides between them (a "9-slice" for curves).
//!
//! - `template`: each anchor keeps its distance to the nearer side of the drawn shape's bounds (anchors in
//!   the middle third keep their share of the width or height instead); handles keep their length.
//! - `recognize_button`: the user's rule: a closed shape with exactly 8 anchors and 4 straight sides is a
//!   button; its straight sides are made exactly level or upright (a hand-drawn shape is a little off).
//! - `tint`: the same part in each app's hue (hue replaced, saturation and value kept).
//! - States: a theme may draw `tab.hover` and `tab.active`; a missing state is made from `rest` by rules.

use crate::curve;
use crate::shape::{Anchor, Drawing, Rgbai, Shape};
use std::collections::HashMap;

/// Where an anchor stays when the shape is stretched, along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pin {
    /// This far from the start (left or top).
    Start(f64),
    /// This far from the end (right or bottom).
    End(f64),
    /// This share of the way.
    Ratio(f64),
}

#[derive(Clone, Debug)]
pub struct Template {
    pub shape: Shape,
    /// The drawn shape's curve bounds: left, top, right, bottom.
    pub bounds: [f64; 4],
    pub pins: Vec<[Pin; 2]>,
}

/// Where an anchor stays along one axis: near a side (within a third), with that side; in the middle third,
/// with the side its handles bend toward (the end of a pill's straight side belongs to the corner its arc
/// leads to), or at its share of the way when its handles do not lean either way.
fn pin(v: f64, lo: f64, hi: f64, lean: f64) -> Pin {
    let w = (hi - lo).max(1e-9);
    if v - lo <= w / 3.0 && v - lo < hi - v {
        Pin::Start(v - lo)
    } else if hi - v <= w / 3.0 && hi - v < v - lo {
        Pin::End(hi - v)
    } else if lean < -1e-6 {
        Pin::Start(v - lo)
    } else if lean > 1e-6 {
        Pin::End(hi - v)
    } else {
        Pin::Ratio((v - lo) / w)
    }
}

/// Makes a stretchable template from a drawn shape.
pub fn template(s: &Shape) -> Template {
    let f = curve::flatten(s, 0.1, 0.0, &|_| false);
    let b = if f.samples.is_empty() { s.control_bounds() } else { f.bounds() };
    let pins = s
        .anchors
        .iter()
        .map(|a| {
            let lean = [a.hin[0] + a.hout[0], a.hin[1] + a.hout[1]];
            [pin(a.p[0], b[0], b[2], lean[0]), pin(a.p[1], b[1], b[3], lean[1])]
        })
        .collect();
    Template { shape: s.clone(), bounds: b, pins }
}

/// The template stretched to a rectangle (left, top, width, height). Corners keep their size unless the
/// rectangle is too small for them, when they shrink together.
pub fn fit(t: &Template, x: f64, y: f64, w: f64, h: f64) -> Shape {
    // How much the corners need along each axis; shrink them if the rectangle is smaller.
    let (mut sx, mut ex, mut sy, mut ey) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for p in &t.pins {
        match p[0] {
            Pin::Start(d) => sx = sx.max(d),
            Pin::End(d) => ex = ex.max(d),
            _ => {}
        }
        match p[1] {
            Pin::Start(d) => sy = sy.max(d),
            Pin::End(d) => ey = ey.max(d),
            _ => {}
        }
    }
    let kx = if sx + ex > w && sx + ex > 0.0 { w / (sx + ex) } else { 1.0 };
    let ky = if sy + ey > h && sy + ey > 0.0 { h / (sy + ey) } else { 1.0 };
    let k = kx.min(ky);
    let mut s = t.shape.clone();
    for (a, p) in s.anchors.iter_mut().zip(&t.pins) {
        a.p[0] = match p[0] {
            Pin::Start(d) => x + d * k,
            Pin::End(d) => x + w - d * k,
            Pin::Ratio(r) => x + w * r,
        };
        a.p[1] = match p[1] {
            Pin::Start(d) => y + d * k,
            Pin::End(d) => y + h - d * k,
            Pin::Ratio(r) => y + h * r,
        };
        for hnd in [&mut a.hin, &mut a.hout] {
            hnd[0] *= k;
            hnd[1] *= k;
        }
    }
    s
}

/// What `recognize_button` found and corrected.
#[derive(Clone, Debug)]
pub struct Snapped {
    pub shape: Shape,
    /// The largest distance an anchor was moved.
    pub moved: f64,
}

fn is_straight(s: &Shape, e: usize) -> bool {
    let c = curve::edge_cubic(s, e);
    let d = curve::sub(c[3], c[0]);
    let l = curve::len(d);
    if l < 1e-9 {
        return true;
    }
    // Handles on the chord's line (or none) make a straight edge.
    let off = |q: [f64; 2]| curve::cross(d, curve::sub(q, c[0])).abs() / l;
    off(c[1]) < 0.5 && off(c[2]) < 0.5
}

/// The user's rule: a closed shape with exactly 8 anchors and 4 straight sides, every other edge, is a button.
/// The straight sides are made exactly level or upright (their two anchors share a y or an x), and their
/// handles along them dropped.
pub fn recognize_button(s: &Shape) -> Option<Snapped> {
    if !s.closed || s.anchors.len() != 8 {
        return None;
    }
    let n = 8;
    let start = (0..2).find(|&o| (0..4).all(|k| is_straight(s, o + 2 * k)))?;
    let mut out = s.clone();
    let mut moved: f64 = 0.0;
    for k in 0..4 {
        let e = start + 2 * k;
        let (i, j) = (e % n, (e + 1) % n);
        let (a, b) = (s.anchors[i].p, s.anchors[j].p);
        let level = (b[0] - a[0]).abs() >= (b[1] - a[1]).abs();
        let axis = if level { 1 } else { 0 };
        let m = (a[axis] + b[axis]) / 2.0;
        for ix in [i, j] {
            moved = moved.max((out.anchors[ix].p[axis] - m).abs());
            out.anchors[ix].p[axis] = m;
        }
        // The straight side has no handles along it.
        out.anchors[i].hout = [0.0, 0.0];
        out.anchors[j].hin = [0.0, 0.0];
    }
    Some(Snapped { shape: out, moved })
}

fn rgb_to_hsv(c: [f32; 3]) -> [f32; 3] {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let d = mx - mn;
    let h = if d <= 1e-6 {
        0.0
    } else if mx == c[0] {
        60.0 * (((c[1] - c[2]) / d).rem_euclid(6.0))
    } else if mx == c[1] {
        60.0 * ((c[2] - c[0]) / d + 2.0)
    } else {
        60.0 * ((c[0] - c[1]) / d + 4.0)
    };
    [h, if mx > 0.0 { d / mx } else { 0.0 }, mx]
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

fn hue_of(c: [f32; 4], hue: f32) -> [f32; 4] {
    let [_, s, v] = rgb_to_hsv([c[0], c[1], c[2]]);
    let [r, g, b] = hsv_to_rgb(hue, s, v);
    [r, g, b, c[3]]
}

fn value_of(c: [f32; 4], k: f32) -> [f32; 4] {
    let [h, s, v] = rgb_to_hsv([c[0], c[1], c[2]]);
    let [r, g, b] = hsv_to_rgb(h, s, (v * k).clamp(0.0, 1.0));
    [r, g, b, c[3]]
}

fn map_colors(s: &mut Shape, f: &dyn Fn([f32; 4]) -> [f32; 4]) {
    let rc = |c: &mut Rgbai| c.c = f(c.c);
    rc(&mut s.look.stroke);
    rc(&mut s.look.fill);
    s.look.glow.color = f(s.look.glow.color);
    for a in &mut s.anchors {
        if let Some(c) = a.look.stroke.as_mut() {
            c.c = f(c.c);
        }
        if let Some(c) = a.look.fill.as_mut() {
            c.c = f(c.c);
        }
        if let Some(g) = a.look.glow.as_mut() {
            g.color = f(g.color);
        }
    }
}

/// The same shape in another hue (saturation and value kept; greys stay grey).
pub fn tint(s: &mut Shape, hue: f32) {
    map_colors(s, &|c| hue_of(c, hue));
}

/// A state made from the rest state when the theme draws none: hover lighter with a little more glow; active
/// lighter still; pressed darker with its bevels turned over (raised becomes sunk).
pub fn derive_state(rest: &Shape, state: &str) -> Shape {
    let mut s = rest.clone();
    match state {
        "hover" => {
            map_colors(&mut s, &|c| value_of(c, 1.18));
            s.look.glow.size *= 1.5;
        }
        "active" => {
            map_colors(&mut s, &|c| value_of(c, 1.35));
            s.look.glow.size *= 1.8;
        }
        "pressed" => {
            map_colors(&mut s, &|c| value_of(c, 0.85));
            s.look.bevel_in.depth = -s.look.bevel_in.depth;
            s.look.bevel_out.depth = -s.look.bevel_out.depth;
            for a in &mut s.anchors {
                if let Some(b) = a.look.bevel_in.as_mut() {
                    b.depth = -b.depth;
                }
            }
        }
        _ => {}
    }
    s
}

/// A theme: its parts by name (`tab.rest`, `tab.hover`, `panel.rest`...).
#[derive(Clone, Debug, Default)]
pub struct Theme {
    pub parts: HashMap<String, Template>,
}

impl Theme {
    /// From a drawing whose shapes are named after the parts they draw; an 8-anchor button is straightened.
    pub fn from_drawing(d: &Drawing) -> (Theme, Vec<(String, f64)>) {
        let mut t = Theme::default();
        let mut fixes = Vec::new();
        for s in &d.shapes {
            if s.name.is_empty() {
                continue;
            }
            let shape = match recognize_button(s) {
                Some(sn) => {
                    if sn.moved > 0.0 {
                        fixes.push((s.name.clone(), sn.moved));
                    }
                    sn.shape
                }
                None => s.clone(),
            };
            t.parts.insert(s.name.clone(), template(&shape));
        }
        (t, fixes)
    }

    /// The part in a state at a rectangle (a missing state is derived from `rest`), tinted to `hue` if given.
    pub fn shape(&self, part: &str, state: &str, rect: [f64; 4], hue: Option<f32>) -> Option<Shape> {
        let key = format!("{part}.{state}");
        let mut s = match self.parts.get(&key) {
            Some(t) => fit(t, rect[0], rect[1], rect[2], rect[3]),
            None => {
                let t = self.parts.get(&format!("{part}.rest"))?;
                derive_state(&fit(t, rect[0], rect[1], rect[2], rect[3]), state)
            }
        };
        if let Some(h) = hue {
            tint(&mut s, h);
        }
        Some(s)
    }
}

/// Helper: an anchor at a corner arc's end.
pub fn anchor(id: u64, x: f64, y: f64, hin: [f64; 2], hout: [f64; 2]) -> Anchor {
    Anchor::new(id, x, y, 1.0).handles(hin, hout)
}
