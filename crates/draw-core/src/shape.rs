//! The canonical shape (research, 2026-12-04): what every app draws drawdoos with, and what UI themes are made
//! of. A shape is a list of anchors ON the curve, each with two handles (cubic Bezier edges between
//! neighbours), plus looks. Every look of a point is interpolated along the curve between it and its
//! neighbour, as the thickness is; a point that leaves a look out takes the shape's value.
//!
//! Roundness, curvature and Drawdoo's automatic handles are not here: they are ways an app moves anchors and
//! handles, kept by that app in `ext` under its own name.
//!
//! Colours: red, green, blue and alpha from 0 to 1 (sRGB, alpha not multiplied in), plus an intensity for
//! gradients (`Rgbai`). Lengths: units of the shape's space (Drawdoo: physical screen pixels; a theme: logical
//! pixels), never multiplied by the screen scale here.

use crate::model::Id;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A colour and an intensity: `[r, g, b, a, i]` in files. Between two colours along a curve or across a fill,
/// the one with the higher intensity takes more of the way: the halfway mix sits at `i_a / (i_a + i_b)` of the
/// way from a to b (equal intensities: in the middle, a straight blend). Intensity 0 against a positive one
/// gives no room at all.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "[f32; 5]", into = "[f32; 5]")]
pub struct Rgbai {
    pub c: [f32; 4],
    pub i: f32,
}

impl From<[f32; 5]> for Rgbai {
    fn from(a: [f32; 5]) -> Rgbai {
        Rgbai { c: [a[0], a[1], a[2], a[3]], i: a[4] }
    }
}
impl From<Rgbai> for [f32; 5] {
    fn from(c: Rgbai) -> [f32; 5] {
        [c.c[0], c.c[1], c.c[2], c.c[3], c.i]
    }
}

impl Rgbai {
    pub const fn new(r: f32, g: f32, b: f32, a: f32, i: f32) -> Rgbai {
        Rgbai { c: [r, g, b, a], i }
    }
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Rgbai {
        Rgbai { c: [r, g, b, a], i: 1.0 }
    }
    pub const NONE: Rgbai = Rgbai { c: [0.0, 0.0, 0.0, 0.0], i: 1.0 };
    pub const WHITE: Rgbai = Rgbai { c: [1.0, 1.0, 1.0, 1.0], i: 1.0 };
    pub fn with_i(mut self, i: f32) -> Rgbai {
        self.i = i;
        self
    }
    pub fn with_a(mut self, a: f32) -> Rgbai {
        self.c[3] = a;
        self
    }
    /// Premultiplied (sRGB).
    pub fn pm(&self) -> [f32; 4] {
        let a = self.c[3];
        [self.c[0] * a, self.c[1] * a, self.c[2] * a, a]
    }
}

/// Glow: a see-through band round the curve, its colour's alpha at the curve fading to nothing `size` units
/// further out (not a blur). Drawn under the fill and the curve; a closed shape gets it only outside.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Glow {
    pub size: f32,
    pub color: [f32; 4],
}

impl Glow {
    pub const NONE: Glow = Glow { size: 0.0, color: [0.0; 4] };
}

/// A bevel along a closed shape's edge, `size` units wide: lit where the edge faces the light, shaded where it
/// faces away. `depth` > 0 raises (highlight on the side toward the light: the top with light from above),
/// < 0 sinks (shadow there); its size is the strength (1: full white or black at the edge).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bevel {
    pub size: f32,
    pub depth: f32,
}

impl Bevel {
    pub const NONE: Bevel = Bevel { size: 0.0, depth: 0.0 };
}

/// Feathering of a closed shape's fill: the fill fades from its own alpha `inside` units in from the edge to
/// nothing `outside` units out from it (used by the separate fill model; see `tess::FillModel`).
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Feather {
    pub inside: f32,
    pub outside: f32,
}

/// Where the light comes from, for bevels and tubes: the direction it comes from on the screen (degrees,
/// -90 = from the top, 0 = from the right, as screen y grows downward), the colours of highlights and shadows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub from_deg: f32,
    pub highlight: [f32; 4],
    pub shadow: [f32; 4],
}

impl Default for Light {
    fn default() -> Light {
        Light { from_deg: -90.0, highlight: [1.0, 1.0, 1.0, 1.0], shadow: [0.0, 0.0, 0.0, 1.0] }
    }
}

/// What a point may override (None: the shape's value).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PointLook {
    /// The curve's colour here (curve gradients).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Rgbai>,
    /// The fill's colour at this point (fill gradients; with the unified fill model, also feathering).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Rgbai>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    /// Inside the edge (internal; the user's "raise bevel" with depth > 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bevel_in: Option<Bevel>,
    /// Outside the edge (external; the user's "sink bevel" with depth < 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bevel_out: Option<Bevel>,
    /// The curve as a tube: > 0 round like a pipe, < 0 a groove; 1 = full highlight and shadow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tube: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feather: Option<Feather>,
}

impl PointLook {
    pub fn is_empty(&self) -> bool {
        *self == PointLook::default()
    }
}

/// How an open curve's ends look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cap {
    #[default]
    Round,
    Butt,
}

/// A picture inside a closed shape (or a whole picture: four straight anchors). `tex` is the drawing's texture
/// (`Drawing::textures`). Where the picture lies: `frame` = its top left corner, then the vectors along its top
/// edge and down its left edge (in the shape's space), or, when the anchors carry `uv`, each anchor's place on
/// the picture (0 to 1) and the picture follows the anchors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureFill {
    pub tex: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<[[f64; 2]; 3]>,
    #[serde(default = "one")]
    pub opacity: f32,
}

fn one() -> f32 {
    1.0
}
fn is_one(v: &f32) -> bool {
    *v == 1.0
}

/// The shape's own looks: the defaults its points take, and what belongs to the whole shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// The curve's colour; alpha 0 or a width of 0 hides the curve.
    #[serde(default = "white")]
    pub stroke: Rgbai,
    /// The object's fill colour: a closed shape's fill. Its intensity weighs it against the points' fill
    /// colours (unified fill model).
    #[serde(default = "none_color")]
    pub fill: Rgbai,
    #[serde(default = "no_glow", skip_serializing_if = "is_no_glow")]
    pub glow: Glow,
    #[serde(default = "no_bevel", skip_serializing_if = "is_no_bevel")]
    pub bevel_in: Bevel,
    #[serde(default = "no_bevel", skip_serializing_if = "is_no_bevel")]
    pub bevel_out: Bevel,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tube: f32,
    #[serde(default, skip_serializing_if = "is_no_feather")]
    pub feather: Feather,
    #[serde(default)]
    pub light: Light,
    #[serde(default)]
    pub cap: Cap,
    /// The whole shape's opacity (0 to 1).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub opacity: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureFill>,
}

fn white() -> Rgbai {
    Rgbai::WHITE
}
fn none_color() -> Rgbai {
    Rgbai::NONE
}
fn no_glow() -> Glow {
    Glow::NONE
}
fn is_no_glow(g: &Glow) -> bool {
    g.size <= 0.0 || g.color[3] <= 0.0
}
fn no_bevel() -> Bevel {
    Bevel::NONE
}
fn is_no_bevel(b: &Bevel) -> bool {
    b.size <= 0.0 || b.depth == 0.0
}
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}
fn is_no_feather(f: &Feather) -> bool {
    f.inside <= 0.0 && f.outside <= 0.0
}

impl Default for Look {
    fn default() -> Look {
        Look {
            stroke: Rgbai::WHITE,
            fill: Rgbai::NONE,
            glow: Glow::NONE,
            bevel_in: Bevel::NONE,
            bevel_out: Bevel::NONE,
            tube: 0.0,
            feather: Feather::default(),
            light: Light::default(),
            cap: Cap::Round,
            opacity: 1.0,
            picture: None,
        }
    }
}

/// An anchor: a point on the curve and its two handles, relative to it ([0, 0]: no handle on that side).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub id: Id,
    pub p: [f64; 2],
    #[serde(default, skip_serializing_if = "is_origin")]
    pub hin: [f64; 2],
    #[serde(default, skip_serializing_if = "is_origin")]
    pub hout: [f64; 2],
    /// The curve's width here.
    #[serde(default = "one")]
    pub w: f32,
    #[serde(default, skip_serializing_if = "PointLook::is_empty")]
    pub look: PointLook,
    /// Where this anchor lies on the shape's picture (0 to 1), when the picture follows the anchors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uv: Option<[f32; 2]>,
    /// What apps keep about this anchor, by app name (Drawdoo: its curvature, roundness, pinned handles).
    /// Never read by draw-core.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ext: BTreeMap<String, Value>,
}

fn is_origin(h: &[f64; 2]) -> bool {
    h[0] == 0.0 && h[1] == 0.0
}

impl Anchor {
    pub fn new(id: Id, x: f64, y: f64, w: f32) -> Anchor {
        Anchor { id, p: [x, y], hin: [0.0; 2], hout: [0.0; 2], w, look: PointLook::default(), uv: None, ext: BTreeMap::new() }
    }
    pub fn handles(mut self, hin: [f64; 2], hout: [f64; 2]) -> Anchor {
        self.hin = hin;
        self.hout = hout;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: Id,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub anchors: Vec<Anchor>,
    #[serde(default)]
    pub look: Look,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ext: BTreeMap<String, Value>,
}

impl Shape {
    pub fn new(id: Id, closed: bool, anchors: Vec<Anchor>, look: Look) -> Shape {
        Shape { id, name: String::new(), closed, anchors, look, ext: BTreeMap::new() }
    }

    /// Closed with at least 3 anchors, or with 2 whose handles make an area (else drawn open).
    pub fn is_closed(&self) -> bool {
        self.closed && (self.anchors.len() >= 3 || (self.anchors.len() == 2 && self.anchors.iter().any(|a| !is_origin(&a.hin) || !is_origin(&a.hout))))
    }

    /// The anchors' bounds with their handles (left, top, right, bottom).
    pub fn control_bounds(&self) -> [f64; 4] {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for a in &self.anchors {
            for q in [a.p, [a.p[0] + a.hin[0], a.p[1] + a.hin[1]], [a.p[0] + a.hout[0], a.p[1] + a.hout[1]]] {
                b[0] = b[0].min(q[0]);
                b[1] = b[1].min(q[1]);
                b[2] = b[2].max(q[0]);
                b[3] = b[3].max(q[1]);
            }
        }
        b
    }

    /// Moves every anchor (handles are relative and follow).
    pub fn translate(&mut self, dx: f64, dy: f64) {
        for a in &mut self.anchors {
            a.p[0] += dx;
            a.p[1] += dy;
        }
    }
}

/// What the core refuses: a shape a buggy or hostile app sends must not hang or crash it.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_anchors: usize,
    /// Largest coordinate (absolute) and largest width, glow, bevel or feather.
    pub max_coord: f64,
    pub max_size: f32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { max_anchors: 20_000, max_coord: 1.0e6, max_size: 4096.0 }
    }
}

/// Why a shape was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum Invalid {
    TooManyAnchors(usize),
    NotFinite(&'static str),
    TooLarge(&'static str),
    Negative(&'static str),
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Invalid::TooManyAnchors(n) => write!(f, "{n} anchors is too many"),
            Invalid::NotFinite(w) => write!(f, "{w} is not a finite number"),
            Invalid::TooLarge(w) => write!(f, "{w} is too large"),
            Invalid::Negative(w) => write!(f, "{w} is negative"),
        }
    }
}

fn check_size(v: f32, what: &'static str, lim: &Limits) -> Result<(), Invalid> {
    if !v.is_finite() {
        return Err(Invalid::NotFinite(what));
    }
    if v < 0.0 {
        return Err(Invalid::Negative(what));
    }
    if v > lim.max_size {
        return Err(Invalid::TooLarge(what));
    }
    Ok(())
}

fn check_color(c: &[f32; 4], what: &'static str) -> Result<(), Invalid> {
    if c.iter().any(|v| !v.is_finite()) {
        return Err(Invalid::NotFinite(what));
    }
    Ok(())
}

fn check_rgbai(c: &Rgbai, what: &'static str) -> Result<(), Invalid> {
    check_color(&c.c, what)?;
    if !c.i.is_finite() {
        return Err(Invalid::NotFinite(what));
    }
    if c.i < 0.0 {
        return Err(Invalid::Negative(what));
    }
    Ok(())
}

fn check_look_fields(l: &PointLook, lim: &Limits) -> Result<(), Invalid> {
    if let Some(c) = &l.stroke {
        check_rgbai(c, "stroke colour")?;
    }
    if let Some(c) = &l.fill {
        check_rgbai(c, "fill colour")?;
    }
    if let Some(g) = &l.glow {
        check_size(g.size, "glow size", lim)?;
        check_color(&g.color, "glow colour")?;
    }
    for b in [&l.bevel_in, &l.bevel_out].into_iter().flatten() {
        check_size(b.size, "bevel size", lim)?;
        if !b.depth.is_finite() {
            return Err(Invalid::NotFinite("bevel depth"));
        }
    }
    if let Some(t) = l.tube
        && !t.is_finite()
    {
        return Err(Invalid::NotFinite("tube"));
    }
    if let Some(f) = &l.feather {
        check_size(f.inside, "feather", lim)?;
        check_size(f.outside, "feather", lim)?;
    }
    Ok(())
}

/// Checks a shape before the core takes it: finite numbers, sizes within the limits.
pub fn validate(s: &Shape, lim: &Limits) -> Result<(), Invalid> {
    if s.anchors.len() > lim.max_anchors {
        return Err(Invalid::TooManyAnchors(s.anchors.len()));
    }
    for a in &s.anchors {
        for v in [a.p[0], a.p[1], a.hin[0], a.hin[1], a.hout[0], a.hout[1]] {
            if !v.is_finite() {
                return Err(Invalid::NotFinite("a point or handle"));
            }
            if v.abs() > lim.max_coord {
                return Err(Invalid::TooLarge("a point or handle"));
            }
        }
        check_size(a.w, "width", lim)?;
        check_look_fields(&a.look, lim)?;
        if let Some(uv) = a.uv
            && uv.iter().any(|v| !v.is_finite())
        {
            return Err(Invalid::NotFinite("uv"));
        }
    }
    let l = &s.look;
    let as_point = PointLook { stroke: Some(l.stroke), fill: Some(l.fill), glow: Some(l.glow), bevel_in: Some(l.bevel_in), bevel_out: Some(l.bevel_out), tube: Some(l.tube), feather: Some(l.feather) };
    check_look_fields(&as_point, lim)?;
    if !l.opacity.is_finite() || !l.light.from_deg.is_finite() {
        return Err(Invalid::NotFinite("opacity or light"));
    }
    if let Some(p) = &l.picture
        && let Some(f) = p.frame
        && f.iter().flatten().any(|v| !v.is_finite())
    {
        return Err(Invalid::NotFinite("picture frame"));
    }
    Ok(())
}

/// Everything a point's looks resolve to, at a place along the curve (the anchors' values interpolated).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub w: f32,
    /// Premultiplied colours.
    pub stroke: [f32; 4],
    pub fill: [f32; 4],
    pub fill_i: f32,
    pub glow: Glow,
    pub bevel_in: Bevel,
    pub bevel_out: Bevel,
    pub tube: f32,
    pub feather: Feather,
}

/// The weight of b's value at `s` (0 to 1 of the way from a to b), with intensities `ia` and `ib`: the halfway
/// mix at `ia / (ia + ib)` (a power curve through it; equal intensities: s itself).
pub fn bias(s: f32, ia: f32, ib: f32) -> f32 {
    let s = s.clamp(0.0, 1.0);
    let sum = ia + ib;
    if !(sum > 0.0) || (ia - ib).abs() <= 1e-6 * sum {
        return s;
    }
    let m = (ia / sum).clamp(0.001, 0.999);
    let k = 0.5f32.ln() / m.ln();
    s.powf(k)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t), lerp(a[3], b[3], t)]
}

/// One anchor's looks with the shape's defaults filled in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    pub w: f32,
    pub stroke: Rgbai,
    pub fill: Rgbai,
    pub glow: Glow,
    pub bevel_in: Bevel,
    pub bevel_out: Bevel,
    pub tube: f32,
    pub feather: Feather,
}

pub fn resolve(a: &Anchor, l: &Look) -> Resolved {
    let p = &a.look;
    Resolved {
        w: a.w,
        stroke: p.stroke.unwrap_or(l.stroke),
        fill: p.fill.unwrap_or(l.fill),
        glow: p.glow.unwrap_or(l.glow),
        bevel_in: p.bevel_in.unwrap_or(l.bevel_in),
        bevel_out: p.bevel_out.unwrap_or(l.bevel_out),
        tube: p.tube.unwrap_or(l.tube),
        feather: p.feather.unwrap_or(l.feather),
    }
}

/// The looks `s` of the way (by length) from anchor a to anchor b: sizes straight, colours by intensity.
pub fn interpolate(a: &Resolved, b: &Resolved, s: f32) -> At {
    let ws = bias(s, a.stroke.i, b.stroke.i);
    let wf = bias(s, a.fill.i, b.fill.i);
    let g = Glow { size: lerp(a.glow.size, b.glow.size, s), color: lerp4(pm4(a.glow.color), pm4(b.glow.color), s) };
    At {
        w: lerp(a.w, b.w, s),
        stroke: lerp4(a.stroke.pm(), b.stroke.pm(), ws),
        fill: lerp4(a.fill.pm(), b.fill.pm(), wf),
        fill_i: lerp(a.fill.i, b.fill.i, s),
        glow: g,
        bevel_in: Bevel { size: lerp(a.bevel_in.size, b.bevel_in.size, s), depth: lerp(a.bevel_in.depth, b.bevel_in.depth, s) },
        bevel_out: Bevel { size: lerp(a.bevel_out.size, b.bevel_out.size, s), depth: lerp(a.bevel_out.depth, b.bevel_out.depth, s) },
        tube: lerp(a.tube, b.tube, s),
        feather: Feather { inside: lerp(a.feather.inside, b.feather.inside, s), outside: lerp(a.feather.outside, b.feather.outside, s) },
    }
}

/// Premultiplies a straight-alpha colour.
pub fn pm4(c: [f32; 4]) -> [f32; 4] {
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

/// A drawing: shapes bottom first, and the pictures they use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub shapes: Vec<Shape>,
    /// Picture files, by index (`PictureFill::tex`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<String>,
}
