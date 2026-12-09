//! Markdown flowed into drawdoo shapes (speech bubbles and the like): how long shaping, line breaking into a
//! shape, vertical centring and fitting the font size take, against plain wrapping in a rectangle; a figure.
//!
//! ms-text <results folder>

use core_drawing::raster::Image;
use core_drawing::shapes::{ellipse, rgb, rounded_rect, smooth, star};
use draw_core::shape::{Anchor, Look, Rgbai, Shape};
use draw_core::tess::{Options, tessellate};
use media_shapes::flow::{FlowOptions, Split, flow};
use media_shapes::text::{build, draw_layout, markdown};
use media_shapes::{outline, stats, time_n};
use parley::{Alignment, FontContext, LayoutContext};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

const BUBBLE: &str = "**Wait!** You *moved* the bubble, and the words followed its edge.";
const HEART: &str = "**Concave shapes** split some bands in two. Which side a line takes decides whether the text still *reads in order*: below the notch the lines use the whole width again, until the heart narrows to its tip.";
const MEDIUM: &str = "# Drawdoo objects hold text\n\nMarkdown typed inside a closed drawdoo object **flows** inside its outline: each line is as wide as the shape is at that height, so *speech bubbles*, clouds and blobs fill naturally.\n\n- Lines break again when the shape is edited\n- Headings, emphasis and `code` keep their styles\n- Too much text: the font shrinks to fit, or the rest is cut";

fn long_text() -> String {
    let p = "Ideator places boxes on an infinite canvas and Drawdoo draws curves above and below them. When both use the same shapes, a box is a drawdoo object whose outline is held to a rounded rectangle, and a note inside it is laid out by the same text engine that lays out a speech bubble. ";
    let mut s = String::from("# A long note\n\n");
    while s.split_whitespace().count() < 2000 {
        s.push_str(p);
        s.push_str("\n\n");
    }
    s
}

/// A speech bubble: an ellipse with a sharp tail at the lower left.
fn bubble(id: u64, cx: f64, cy: f64, rx: f64, ry: f64, look: Look) -> Shape {
    let n = 16;
    let mut pts = Vec::new();
    for i in 0..n {
        let a = i as f64 / n as f64 * std::f64::consts::TAU;
        pts.push([cx + rx * a.cos(), cy + ry * a.sin()]);
    }
    // Replace the point at 120 degrees (lower left) by the tail's tip.
    let mut s = smooth(id, &pts, true, 3.0, look);
    let tail = 5; // 112.5 degrees
    let tip = [cx - rx * 0.55, cy + ry * 1.55];
    s.anchors[tail] = Anchor::new(id * 100 + 99, tip[0], tip[1], 3.0);
    s
}

fn heart(id: u64, cx: f64, cy: f64, r: f64, look: Look) -> Shape {
    let pts: Vec<[f64; 2]> = (0..40)
        .map(|i| {
            let t = i as f64 / 40.0 * std::f64::consts::TAU;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            [cx + x * r / 16.0, cy - y * r / 16.0]
        })
        .collect();
    smooth(id, &pts, true, 3.0, look)
}

fn scaled(pts: &[[f64; 2]], k: f64) -> Vec<[f64; 2]> {
    pts.iter().map(|p| [p[0] * k, p[1] * k]).collect()
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "tools/media-shapes/results".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut fcx = FontContext::new();
    let mut lcx = LayoutContext::new();
    let ink = [20, 20, 30, 255];
    let fam = "Segoe UI";
    let mut md = String::new();
    writeln!(md, "# Markdown flowed into shapes (ms-text)\n").unwrap();
    writeln!(md, "Parley 0.14 (shaping with HarfRust, line breaking with a width and x per line), outlines from draw-core, one thread, release build. Times: median / p95 of 200 runs, ms.\n").unwrap();

    let look = Look { stroke: rgb(0.1, 0.1, 0.12), fill: Rgbai::rgba(1.0, 1.0, 1.0, 1.0), ..Default::default() };
    let bub = bubble(1, 220.0, 190.0, 180.0, 115.0, look.clone());
    let blob = smooth(2, &[[560.0, 60.0], [800.0, 40.0], [930.0, 170.0], [900.0, 360.0], [760.0, 470.0], [600.0, 430.0], [520.0, 300.0], [500.0, 150.0]], true, 3.0, look.clone());
    let hrt = heart(3, 1180.0, 250.0, 200.0, look.clone());
    let hrt2 = heart(11, 2900.0, 250.0, 200.0, look.clone());
    let hrt3 = heart(12, 3360.0, 250.0, 200.0, look.clone());
    let ell = ellipse(4, 1600.0, 250.0, 170.0, 200.0, look.clone());
    let ell_flow = ellipse(5, 1960.0, 250.0, 170.0, 200.0, look.clone());
    let star5 = star(6, 2360.0, 260.0, 230.0, 120.0, 5, look.clone());

    // ---------------------------------------------------------------- timings
    let texts: [(&str, String, f32); 3] = [("bubble, 12 words", BUBBLE.to_string(), 22.0), ("note, 80 words", MEDIUM.to_string(), 17.0), ("long note, 2,000 words", long_text(), 15.0)];
    writeln!(md, "| Text | Shaping (build) | Wrap in a rectangle | Flow into a shape | Lines | Flow, centred vertically |").unwrap();
    writeln!(md, "|---|---|---|---|---|---|").unwrap();
    for (name, src, base) in &texts {
        eprintln!("timing {name}");
        let st = markdown(src, *base);
        let build_t = time_n(50, || {
            let _ = build(&mut fcx, &mut lcx, &st, *base, fam, ink);
        });
        let mut layout = build(&mut fcx, &mut lcx, &st, *base, fam, ink);
        // The shape the text goes in: the bubble for the short text, the blob for the note, a tall blob for the long one.
        let shape_pts = match *name {
            n if n.starts_with("bubble") => outline(&bub, 0.5),
            n if n.starts_with("note") => outline(&blob, 0.5),
            _ => scaled(&outline(&blob, 0.5), 4.0),
        };
        let bounds_w = {
            let xs: Vec<f64> = shape_pts.iter().map(|p| p[0]).collect();
            xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - xs.iter().cloned().fold(f64::INFINITY, f64::min)
        };
        let wrap = time_n(200, || layout.break_all_lines(Some(bounds_w as f32 * 0.7)));
        let o = FlowOptions { pad: 14.0, min_width: (*base * 3.0) as f64, step: 2.0, align: Alignment::Center, center_v: false, split: Split::Continue };
        let mut fl = Default::default();
        let flow_t = time_n(200, || fl = flow(&mut layout, &shape_pts, &o));
        let oc = FlowOptions { center_v: true, ..o };
        let flowc = time_n(200, || {
            let _ = flow(&mut layout, &shape_pts, &oc);
        });
        let (b, w, f, c) = (stats(&build_t), stats(&wrap), stats(&flow_t), stats(&flowc));
        let fl: media_shapes::flow::Flowed = fl;
        writeln!(md, "| {name} | {:.3} / {:.3} | {:.3} / {:.3} | {:.3} / {:.3} | {}{} | {:.3} / {:.3} |", b.0, b.1, w.0, w.1, f.0, f.1, fl.lines, if fl.overflow { " (overflow)" } else { "" }, c.0, c.1).unwrap();
    }

    // Fitting the font size to the bubble: the text laid out once at a reference size, the shape scaled instead
    // (text at size s in shape S = text at s0 in S * s0 / s), a binary search on the scale. No reshaping.
    {
        let st = markdown(BUBBLE, 20.0);
        let mut layout = build(&mut fcx, &mut lcx, &st, 20.0, fam, ink);
        let pts = outline(&bub, 0.5);
        let o = FlowOptions { pad: 14.0, min_width: 60.0, step: 2.0, align: Alignment::Center, center_v: false, split: Split::Continue };
        let mut best = 0.0;
        let t = time_n(100, || {
            let (mut lo, mut hi) = (0.25f64, 4.0f64);
            for _ in 0..12 {
                let s = (lo + hi) / 2.0; // font scale: the shape shrinks by 1/s
                let r = flow(&mut layout, &scaled(&pts, 1.0 / s), &FlowOptions { pad: o.pad / s, min_width: o.min_width / s, step: o.step / s, ..o });
                if r.overflow { hi = s } else { lo = s }
            }
            best = lo;
        });
        let (m, p, _) = stats(&t);
        writeln!(md, "\nFitting the font size to the bubble (12 tries of a binary search, no reshaping: the shape is scaled instead of the text): {m:.3} / {p:.3} ms; the largest size that fits is {:.1} px.", 20.0 * best).unwrap();
        // The same by rebuilding the layout at each size (reshaping every try).
        let t2 = time_n(50, || {
            let (mut lo, mut hi) = (5.0f32, 80.0f32);
            for _ in 0..12 {
                let s = (lo + hi) / 2.0;
                let st = markdown(BUBBLE, s);
                let mut l = build(&mut fcx, &mut lcx, &st, s, fam, ink);
                let r = flow(&mut l, &pts, &o);
                if r.overflow { hi = s } else { lo = s }
            }
        });
        let (m2, p2, _) = stats(&t2);
        writeln!(md, "The same search rebuilding (reshaping) the text at each size: {m2:.3} / {p2:.3} ms.").unwrap();
    }

    // A bubble dragged: the shape changes every frame and the text is flowed again (no reshaping).
    {
        let st = markdown(MEDIUM, 16.0);
        let mut layout = build(&mut fcx, &mut lcx, &st, 16.0, fam, ink);
        let o = FlowOptions { pad: 14.0, min_width: 48.0, step: 2.0, align: Alignment::Center, center_v: true, split: Split::Continue };
        let mut v = Vec::new();
        for f in 0..240 {
            let k = 1.0 + 0.4 * (f as f64 / 30.0).sin();
            let s = bubble(9, 400.0, 300.0, 260.0 * k, 190.0 / k.sqrt(), look.clone());
            let t = Instant::now();
            let pts = outline(&s, 0.5);
            let _ = flow(&mut layout, &pts, &o);
            v.push(media_shapes::ms(t));
        }
        let (m, p, x) = stats(&v);
        writeln!(md, "\nThe note (80 words) in a bubble resized every frame for 240 frames, outline flattened and text flowed again, centred: {m:.3} / {p:.3} ms, at most {x:.3} ms.").unwrap();
    }

    // How much text fits: an ellipse with a rectangle inscribed (what whiteboard apps do for text in ellipses)
    // against the ellipse itself.
    {
        let st = markdown(&long_text(), 15.0);
        let mut l1 = build(&mut fcx, &mut lcx, &st, 15.0, fam, ink);
        let pts = outline(&ell, 0.5);
        let o = FlowOptions { pad: 10.0, min_width: 45.0, step: 2.0, align: Alignment::Center, center_v: false, split: Split::Continue };
        let _ = flow(&mut l1, &pts, &o);
        let in_shape: usize = l1.lines().map(|l| l.text_range().len()).sum();
        let (rx, ry) = (170.0, 200.0);
        let rect = rounded_rect(7, 1600.0 - rx / 2f64.sqrt(), 250.0 - ry / 2f64.sqrt(), rx * 2f64.sqrt(), ry * 2f64.sqrt(), 0.0, Look::default());
        let mut l2 = build(&mut fcx, &mut lcx, &st, 15.0, fam, ink);
        let _ = flow(&mut l2, &outline(&rect, 0.5), &o);
        let in_rect: usize = l2.lines().map(|l| l.text_range().len()).sum();
        writeln!(md, "\nText that fits in an ellipse 340 x 400 at 15 px: {in_shape} characters flowed into the ellipse, {in_rect} in the inscribed rectangle ({:.0} % more in the ellipse).", (in_shape as f64 / in_rect as f64 - 1.0) * 100.0).unwrap();
    }

    // ---------------------------------------------------------------- figure
    let mut im = Image::new(3600, 520, [0.93, 0.94, 0.96]);
    let to = Options::default();
    let put = |im: &mut Image, s: &Shape| {
        let out = tessellate(s, &to);
        im.draw_out(&out, &[], 0.0, 0.0, 1.0);
    };
    // The bubble's text goes in its body (the ellipse without the tail): drawn as one shape, the tail would be
    // a second path of the shape, left out of the text's outline.
    let body = ellipse(10, 220.0, 190.0, 180.0, 115.0, look.clone());
    put(&mut im, &bub);
    let pieces: Vec<(Shape, String, f32, bool)> = vec![
        (body.clone(), BUBBLE.to_string(), 0.0, true),
        (blob.clone(), MEDIUM.to_string(), 16.0, false),
        (hrt.clone(), HEART.to_string(), 17.0, false),
        (hrt2.clone(), HEART.to_string(), 17.0, false),
        (hrt3.clone(), HEART.to_string(), 17.0, false),
        (ell_flow.clone(), long_text().chars().take(900).collect(), 15.0, false),
        (star5.clone(), "Stars have **narrow arms**: lines skip a band that is too narrow for three letters and go on below.".to_string(), 18.0, true),
    ];
    for (s, src, size, center) in &pieces {
        if s.id != 10 {
            put(&mut im, s);
        }
        let pts = outline(s, 0.5);
        let split = match s.id { 3 => Split::Widest, 12 => Split::All, _ => Split::Continue };
        let o = FlowOptions { pad: 14.0, min_width: 50.0, step: 2.0, align: Alignment::Center, center_v: *center, split };
        let size = if *size == 0.0 {
            // Fit: binary search with the scaled shape.
            let st = markdown(src, 20.0);
            let mut l = build(&mut fcx, &mut lcx, &st, 20.0, fam, ink);
            let (mut lo, mut hi) = (0.25f64, 4.0f64);
            for _ in 0..12 {
                let k = (lo + hi) / 2.0;
                let r = flow(&mut l, &scaled(&pts, 1.0 / k), &FlowOptions { pad: o.pad / k, min_width: o.min_width / k, step: o.step / k, ..o });
                if r.overflow { hi = k } else { lo = k }
            }
            (20.0 * lo * 0.97) as f32
        } else {
            *size
        };
        let st = markdown(src, size);
        let mut l = build(&mut fcx, &mut lcx, &st, size, fam, ink);
        let _ = flow(&mut l, &pts, &o);
        draw_layout(&mut im, &l, 0.0, 0.0, 1.0);
    }
    // The inscribed-rectangle comparison, drawn in the plain ellipse.
    {
        put(&mut im, &ell);
        let (rx, ry) = (170.0, 200.0);
        let rect = rounded_rect(8, 1600.0 - rx / 2f64.sqrt(), 250.0 - ry / 2f64.sqrt(), rx * 2f64.sqrt(), ry * 2f64.sqrt(), 0.0, Look { stroke: Rgbai::rgba(0.8, 0.3, 0.2, 0.8), fill: Rgbai::NONE, ..Default::default() });
        let rect = core_drawing::shapes::widths(rect, 1.5);
        put(&mut im, &rect);
        let st = markdown(&long_text().chars().take(900).collect::<String>(), 15.0);
        let mut l = build(&mut fcx, &mut lcx, &st, 15.0, fam, ink);
        let _ = flow(&mut l, &outline(&rect, 0.5), &FlowOptions { pad: 4.0, min_width: 45.0, step: 2.0, align: Alignment::Center, center_v: false, split: Split::Continue });
        draw_layout(&mut im, &l, 0.0, 0.0, 1.0);
    }
    im.save_png(&dir.join("text-in-shapes.png")).unwrap();
    std::fs::write(dir.join("text.md"), &md).unwrap();
    print!("{md}");
}
