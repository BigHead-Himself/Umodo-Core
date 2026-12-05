//! Speed of draw-core's tessellation: per kind of shape and per look, what it costs and what it weighs
//! (results/bench-tess.md).

use core_drawing::shapes::*;
use draw_core::shape::{Bevel, Feather, Glow, Look, PictureFill, Rgbai, Shape};
use draw_core::tess::{self, FillModel, Options};
use std::fmt::Write as _;
use std::time::Instant;

fn time_us(f: &mut dyn FnMut()) -> (f64, f64) {
    for _ in 0..20 {
        f();
    }
    let mut v = Vec::with_capacity(400);
    let start = Instant::now();
    while v.len() < 400 && (v.len() < 30 || start.elapsed().as_secs_f64() < 1.5) {
        let t = Instant::now();
        f();
        v.push(t.elapsed().as_secs_f64() * 1e6);
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[v.len() / 2], v[(v.len() * 95) / 100])
}

fn button(look: Look, w: f64, h: f64) -> Shape {
    widths(rounded_rect(1, 10.0, 10.0, w, h, 8.0, look), 1.0)
}

fn freehand(n: usize, len: f64) -> Shape {
    let pts: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            [20.0 + t * len, 300.0 + 120.0 * (t * 9.0).sin() + 40.0 * (t * 23.0).cos()]
        })
        .collect();
    let mut l = Look::default();
    l.stroke = Rgbai::rgba(1.0, 0.3, 0.3, 1.0);
    smooth(1, &pts, false, 3.0, l)
}

fn main() {
    let out_path = std::env::args().nth(1).unwrap_or_else(|| "tools/core-drawing/results/bench-tess.md".into());
    let mut rows: Vec<(String, Shape, Options)> = Vec::new();
    let base = Options::default();
    let plain = || {
        let mut l = Look::default();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::rgba(0.3, 0.4, 0.6, 1.0);
        l
    };
    // Theme-sized: a 200 x 40 button.
    rows.push(("button 200x40: fill".into(), button(plain(), 200.0, 40.0), base));
    rows.push(("button: fill, no anti-aliasing".into(), button(plain(), 200.0, 40.0), Options { aa: false, ..base }));
    {
        let mut l = plain();
        l.stroke = Rgbai::rgba(0.8, 0.9, 1.0, 1.0);
        rows.push(("button: fill + 1 px curve".into(), button(l, 200.0, 40.0), base));
    }
    {
        let mut l = plain();
        l.bevel_in = Bevel { size: 5.0, depth: 0.8 };
        rows.push(("button: fill + raise bevel".into(), button(l, 200.0, 40.0), base));
    }
    {
        let mut l = plain();
        l.bevel_out = Bevel { size: 5.0, depth: -0.8 };
        rows.push(("button: fill + sink bevel".into(), button(l, 200.0, 40.0), base));
    }
    {
        let mut l = plain();
        l.glow = Glow { size: 12.0, color: [0.3, 0.6, 1.0, 0.8] };
        rows.push(("button: fill + glow 12".into(), button(l, 200.0, 40.0), base));
    }
    let gradient = |mut s: Shape| -> Shape {
        for (i, a) in s.anchors.iter_mut().enumerate() {
            let top = matches!(i, 0 | 1 | 2 | 7);
            a.look.fill = Some(if top { Rgbai::new(0.5, 0.7, 1.0, 1.0, 1.0) } else { Rgbai::new(0.1, 0.2, 0.5, 1.0, 1.0) });
        }
        s
    };
    rows.push(("button: fill gradient (colours at the corners)".into(), gradient(button(plain(), 200.0, 40.0)), base));
    rows.push(("button: fill gradient (computed texture)".into(), gradient(button(plain(), 200.0, 40.0)), Options { vertex_gradients: false, ..base }));
    {
        let mut l = plain();
        l.stroke = Rgbai::rgba(0.8, 0.9, 1.0, 1.0);
        l.bevel_in = Bevel { size: 5.0, depth: 0.8 };
        l.glow = Glow { size: 12.0, color: [0.3, 0.6, 1.0, 0.8] };
        rows.push(("button: everything".into(), gradient(button(l, 200.0, 40.0)), base));
    }
    {
        let mut l = plain();
        l.stroke = Rgbai::rgba(0.8, 0.9, 1.0, 1.0);
        l.tube = 1.0;
        let mut s = button(l, 200.0, 40.0);
        for a in &mut s.anchors {
            a.w = 6.0;
        }
        rows.push(("button: 6 px tube curve".into(), s, base));
    }
    // Drawdoo-sized.
    rows.push(("free-hand line, 30 anchors, 1200 px".into(), freehand(30, 1200.0), base));
    rows.push(("free-hand line, 120 anchors, 1600 px".into(), freehand(120, 1600.0), base));
    {
        let mut s = freehand(30, 1200.0);
        s.look.glow = Glow { size: 2.0, color: [0.0, 0.0, 0.0, 0.8] };
        rows.push(("free-hand line + 2 px dark edge (glow)".into(), s, base));
    }
    {
        let mut l = Look::default();
        l.stroke = Rgbai::rgba(0.2, 0.8, 0.4, 1.0);
        l.fill = Rgbai::rgba(0.2, 0.8, 0.4, 0.3);
        rows.push(("blob 12 anchors, 600 px, stroke + fill".into(), widths(blob(1, 400.0, 400.0, 300.0, 0.3, 12, l), 4.0), base));
    }
    {
        let mut l = Look::default();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::rgba(1.0, 1.0, 1.0, 1.0);
        l.feather = Feather { inside: 20.0, outside: 20.0 };
        rows.push(("mask: ellipse 800x600, feather 20+20".into(), widths(ellipse(1, 500.0, 400.0, 400.0, 300.0, l), 0.0), base));
    }
    {
        let mut l = Look::default();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(1.0, 1.0, 1.0, 1.0, 1.0);
        let mut s = widths(ellipse(1, 500.0, 400.0, 400.0, 300.0, l), 0.0);
        for a in &mut s.anchors {
            a.look.fill = Some(Rgbai::new(1.0, 1.0, 1.0, 0.0, 0.1));
        }
        rows.push(("mask: same, unified soft edge (field 128)".into(), s.clone(), Options { fill_model: FillModel::Unified, ..base }));
        rows.push(("mask: same, unified, field 256".into(), s, Options { fill_model: FillModel::Unified, field_max: 256, ..base }));
    }
    {
        let mut l = Look::default();
        l.stroke = Rgbai::rgba(1.0, 1.0, 1.0, 1.0);
        l.picture = Some(PictureFill { tex: 0, frame: Some([[100.0, 100.0], [600.0, 0.0], [0.0, 400.0]]), opacity: 1.0 });
        rows.push(("picture in a blob, 600 px".into(), widths(blob(1, 400.0, 300.0, 280.0, 0.3, 8, l), 2.0), base));
    }
    {
        let mut l = Look::default();
        l.stroke = Rgbai::rgba(1.0, 1.0, 1.0, 1.0);
        rows.push(("same blob at zoom 4 (tolerance in screen px)".into(), widths(blob(1, 400.0, 300.0, 280.0, 0.3, 8, l), 2.0), Options { scale: 4.0, ..base }));
    }

    let mut md = String::new();
    writeln!(md, "# Tessellation speed (release build, one thread, {})\n", std::env::consts::ARCH).ok();
    writeln!(md, "| Shape and looks | Median us | p95 us | Samples | Corners (vertices) | Triangles | Bytes (meshes + fields) | Shape as JSON (bytes) |").ok();
    writeln!(md, "|---|---|---|---|---|---|---|---|").ok();
    for (name, s, o) in &rows {
        let out = tess::tessellate(s, o);
        let (med, p95) = time_us(&mut || {
            std::hint::black_box(tess::tessellate(std::hint::black_box(s), o));
        });
        let fields: usize = out.fields.iter().map(|f| (f.w * f.h) as usize).sum();
        let fld = if fields > 0 { format!(" ({} texels)", fields) } else { String::new() };
        let json = serde_json::to_vec(s).map(|v| v.len()).unwrap_or(0);
        writeln!(md, "| {} | {:.1} | {:.1} | {} | {} | {} | {}{} | {} |", name, med, p95, out.samples, out.vertices(), out.tris(), out.bytes(), fld, json).ok();
    }
    // A theme's screen: 200 buttons of 40 sizes, everything on, first frame (nothing cached) vs cached.
    {
        let mut l = Look::default();
        l.stroke = Rgbai::rgba(0.8, 0.9, 1.0, 1.0);
        l.fill = Rgbai::rgba(0.3, 0.4, 0.6, 1.0);
        l.bevel_in = Bevel { size: 4.0, depth: 0.8 };
        let shapes: Vec<Shape> = (0..200).map(|i| button(l.clone(), 60.0 + (i % 40) as f64 * 6.0, 28.0)).collect();
        let t = Instant::now();
        let mut bytes = 0usize;
        for s in &shapes {
            bytes += tess::tessellate(s, &base).bytes();
        }
        let ms = t.elapsed().as_secs_f64() * 1e3;
        writeln!(md, "\n200 themed buttons (40 sizes; fill, 1 px curve, raise bevel), none cached: {:.2} ms, {} kB of meshes.", ms, bytes / 1024).ok();
    }
    std::fs::write(&out_path, &md).expect("write");
    print!("{md}");
}
