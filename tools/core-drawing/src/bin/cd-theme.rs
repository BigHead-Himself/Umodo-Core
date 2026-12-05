//! A theme made of drawdoos (results/theme.json, results/theme-*.png, results/theme.md): each part drawn once,
//! stretched to any size by draw-core's templates, its states made by rules where not drawn, tinted to each
//! app's hue; a hand-drawn button (anchors a little off) straightened by the 8-anchor rule.

use core_drawing::raster::{Image, TexImg};
use core_drawing::shapes::*;
use draw_core::shape::{Bevel, Drawing, Glow, Look, Rgbai, Shape};
use draw_core::tess::{self, Options};
use draw_core::theme::{self, Theme};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn named(mut s: Shape, name: &str) -> Shape {
    s.name = name.into();
    s
}

/// Top and bottom anchors of an 8-anchor rectangle get these fill colours (a vertical gradient).
fn vgrad(mut s: Shape, top: Rgbai, bottom: Rgbai) -> Shape {
    for (i, a) in s.anchors.iter_mut().enumerate() {
        a.look.fill = Some(if matches!(i, 0 | 1 | 2 | 7) { top } else { bottom });
    }
    s
}

pub fn theme_drawing() -> Drawing {
    let mut d = Drawing::default();
    // The tab bar behind the tabs.
    let mut l = Look::default();
    l.stroke = Rgbai::NONE;
    l.fill = Rgbai::rgba(0.05, 0.16, 0.14, 1.0);
    l.bevel_in = Bevel { size: 2.0, depth: -0.35 };
    d.shapes.push(named(widths(rrect4(1, 0.0, 0.0, 200.0, 30.0, [0.0; 4], l), 0.0), "bar.rest"));
    // A tab: round top corners, square bottom ones; a gradient, a raise bevel, a faint edge.
    let mut l = Look::default();
    l.stroke = Rgbai::rgba(0.75, 1.0, 0.92, 0.22);
    l.fill = Rgbai::rgba(0.2, 0.4, 0.35, 1.0);
    l.bevel_in = Bevel { size: 3.0, depth: 0.45 };
    let tab = widths(rrect4(2, 0.0, 0.0, 120.0, 26.0, [7.0, 7.0, 0.0, 0.0], l), 1.0);
    d.shapes.push(named(vgrad(tab, Rgbai::rgba(0.25, 0.5, 0.43, 1.0), Rgbai::rgba(0.13, 0.3, 0.26, 1.0)), "tab.rest"));
    // The active tab, drawn: brighter, a glow in its own hue.
    let mut l = Look::default();
    l.stroke = Rgbai::rgba(0.85, 1.0, 0.95, 0.5);
    l.fill = Rgbai::rgba(0.3, 0.6, 0.52, 1.0);
    l.bevel_in = Bevel { size: 3.0, depth: 0.6 };
    l.glow = Glow { size: 7.0, color: [0.2, 0.95, 0.75, 0.55] };
    let tab = widths(rrect4(3, 0.0, 0.0, 120.0, 26.0, [7.0, 7.0, 0.0, 0.0], l), 1.0);
    d.shapes.push(named(vgrad(tab, Rgbai::rgba(0.4, 0.78, 0.67, 1.0), Rgbai::rgba(0.22, 0.48, 0.41, 1.0)), "tab.active"));
    // Panel tabs: pills, a sink bevel when active.
    let mut l = Look::default();
    l.stroke = Rgbai::NONE;
    l.fill = Rgbai::rgba(0.3, 0.9, 0.75, 0.16);
    d.shapes.push(named(widths(rrect4(4, 0.0, 0.0, 80.0, 24.0, [12.0; 4], l.clone()), 0.0), "ptab.rest"));
    l.fill = Rgbai::rgba(0.3, 0.9, 0.75, 0.34);
    l.bevel_in = Bevel { size: 3.0, depth: -0.55 };
    d.shapes.push(named(widths(rrect4(5, 0.0, 0.0, 80.0, 24.0, [12.0; 4], l), 0.0), "ptab.active"));
    // A panel's handle: a raised pill.
    let mut l = Look::default();
    l.stroke = Rgbai::NONE;
    l.fill = Rgbai::rgba(0.0, 0.95, 0.67, 1.0);
    l.bevel_in = Bevel { size: 2.5, depth: 0.7 };
    d.shapes.push(named(widths(rrect4(6, 0.0, 0.0, 10.0, 60.0, [5.0; 4], l), 0.0), "handle.rest"));
    // A panel: flat, its edges shaded inward (sunk into the window).
    let mut l = Look::default();
    l.stroke = Rgbai::NONE;
    l.fill = Rgbai::rgba(0.04, 0.17, 0.14, 1.0);
    l.bevel_in = Bevel { size: 6.0, depth: -0.4 };
    d.shapes.push(named(widths(rrect4(7, 0.0, 0.0, 200.0, 300.0, [0.0; 4], l), 0.0), "panel.rest"));
    // A button as if drawn by hand in Drawdoo: eight anchors, four straight sides, each a little off level.
    let mut l = Look::default();
    l.stroke = Rgbai::rgba(0.8, 0.95, 1.0, 0.6);
    l.fill = Rgbai::rgba(0.2, 0.35, 0.6, 1.0);
    l.bevel_in = Bevel { size: 4.0, depth: 0.7 };
    l.glow = Glow { size: 8.0, color: [0.3, 0.6, 1.0, 0.5] };
    let mut b = widths(rrect4(8, 0.0, 0.0, 140.0, 40.0, [10.0; 4], l), 1.2);
    let jitter = [[0.0, -1.6], [0.0, 1.4], [1.2, 0.0], [-1.5, 0.0], [0.0, 1.8], [0.0, -1.2], [-1.1, 0.0], [1.7, 0.0]];
    for (a, j) in b.anchors.iter_mut().zip(jitter) {
        a.p[0] += j[0];
        a.p[1] += j[1];
    }
    d.shapes.push(named(vgrad(b, Rgbai::rgba(0.3, 0.5, 0.85, 1.0), Rgbai::rgba(0.12, 0.22, 0.45, 1.0)), "button.rest"));
    d
}

fn draw(im: &mut Image, s: &Shape, x: f32, y: f32) -> f64 {
    let t = Instant::now();
    let out = tess::tessellate(s, &Options::default());
    let us = t.elapsed().as_secs_f64() * 1e6;
    let none: Vec<TexImg> = Vec::new();
    im.draw_out(&out, &none, x, y, 1.0);
    us
}

fn main() {
    let res = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "tools/core-drawing/results".into()));
    let d = theme_drawing();
    std::fs::write(res.join("theme.json"), serde_json::to_vec_pretty(&d).unwrap()).unwrap();
    let (th, fixes) = Theme::from_drawing(&d);
    let mut md = String::new();
    writeln!(md, "# A theme made of drawdoos\n").ok();
    writeln!(md, "- Parts: {}.", { let mut k: Vec<_> = th.parts.keys().cloned().collect(); k.sort(); k.join(", ") }).ok();
    for (name, moved) in &fixes {
        writeln!(md, "- `{name}` was recognized as a button (8 anchors, 4 straight sides) and straightened: anchors moved by at most {moved:.2} px.").ok();
    }

    // ------------------------------------------------------------------ stretching and states
    let mut im = Image::checker(1180, 700, [0.03, 0.04, 0.05], [0.05, 0.06, 0.07], 12);
    im.text("TABS: ONE DRAWING STRETCHED (CORNERS KEPT), STATES (HOVER DERIVED), HUES", 10, 8, 1, [0.85, 0.87, 0.9]);
    let mut y = 30.0;
    for (state, label) in [("rest", "REST"), ("hover", "HOVER (RULE)"), ("active", "ACTIVE (DRAWN)"), ("pressed", "PRESSED (RULE)")] {
        let mut x = 130.0;
        im.text(label, 10, y as usize + 10, 1, [0.7, 0.72, 0.75]);
        for w in [48.0, 90.0, 160.0, 260.0] {
            let s = th.shape("tab", state, [0.0, 0.0, w, 26.0], None).unwrap();
            draw(&mut im, &s, x, y);
            x += w as f32 + 24.0;
        }
        y += 44.0;
    }
    im.text("THE SAME TAB IN EACH APP'S HUE", 10, y as usize + 4, 1, [0.85, 0.87, 0.9]);
    y += 20.0;
    let mut x = 130.0;
    for hue in [20.0, 60.0, 160.0, 200.0, 260.0, 320.0] {
        for state in ["rest", "active"] {
            let s = th.shape("tab", state, [0.0, 0.0, 70.0, 26.0], Some(hue)).unwrap();
            draw(&mut im, &s, x, y);
            x += 80.0;
        }
        x += 6.0;
    }
    y += 50.0;
    im.text("PANEL TABS, HANDLE, PANEL, BAR", 10, y as usize, 1, [0.85, 0.87, 0.9]);
    y += 16.0;
    let mut x = 20.0;
    for (part, state, w, h) in [("ptab", "rest", 70.0, 24.0), ("ptab", "active", 70.0, 24.0), ("ptab", "rest", 130.0, 24.0), ("ptab", "active", 130.0, 24.0)] {
        draw(&mut im, &th.shape(part, state, [0.0, 0.0, w, h], None).unwrap(), x, y);
        x += w as f32 + 16.0;
    }
    draw(&mut im, &th.shape("handle", "rest", [0.0, 0.0, 10.0, 90.0], None).unwrap(), x + 10.0, y);
    draw(&mut im, &th.shape("handle", "hover", [0.0, 0.0, 10.0, 40.0], None).unwrap(), x + 40.0, y);
    draw(&mut im, &th.shape("panel", "rest", [0.0, 0.0, 220.0, 120.0], None).unwrap(), x + 80.0, y);
    draw(&mut im, &th.shape("bar", "rest", [0.0, 0.0, 300.0, 30.0], None).unwrap(), x + 330.0, y);
    y += 140.0;
    im.text("A BUTTON DRAWN BY HAND (LEFT, ANCHORS UP TO 1.8 PX OFF), STRAIGHTENED AND STRETCHED, ITS STATES", 10, y as usize, 1, [0.85, 0.87, 0.9]);
    y += 22.0;
    let raw = d.shapes.iter().find(|s| s.name == "button.rest").unwrap().clone();
    let mut big = raw.clone();
    for a in &mut big.anchors {
        a.p[0] *= 2.0;
        a.p[1] *= 2.0;
        a.hin = [a.hin[0] * 2.0, a.hin[1] * 2.0];
        a.hout = [a.hout[0] * 2.0, a.hout[1] * 2.0];
    }
    draw(&mut im, &big, 20.0, y);
    im.text("AS DRAWN (2X)", 20, y as usize + 90, 1, [0.7, 0.72, 0.75]);
    let fixed = theme::recognize_button(&raw).unwrap().shape;
    let mut bigf = fixed.clone();
    for a in &mut bigf.anchors {
        a.p[0] *= 2.0;
        a.p[1] *= 2.0;
        a.hin = [a.hin[0] * 2.0, a.hin[1] * 2.0];
        a.hout = [a.hout[0] * 2.0, a.hout[1] * 2.0];
    }
    draw(&mut im, &bigf, 330.0, y);
    im.text("STRAIGHTENED (2X)", 330, y as usize + 90, 1, [0.7, 0.72, 0.75]);
    let mut x = 640.0;
    for (state, w) in [("rest", 90.0), ("hover", 90.0), ("pressed", 90.0), ("rest", 200.0)] {
        draw(&mut im, &th.shape("button", state, [0.0, 0.0, w, 34.0], None).unwrap(), x, y + 14.0);
        im.text(&state.to_uppercase(), x as usize, y as usize + 56, 1, [0.7, 0.72, 0.75]);
        x += w as f32 + 22.0;
    }
    im.save_png(&res.join("theme-parts.png")).unwrap();

    // ------------------------------------------------------------------ cost
    let t = Instant::now();
    let mut n = 0;
    for w in (40..400).step_by(4) {
        for state in ["rest", "hover", "active"] {
            let s = th.shape("tab", state, [0.0, 0.0, w as f64, 26.0], Some(160.0)).unwrap();
            let _ = tess::tessellate(&s, &Options::default());
            n += 1;
        }
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    writeln!(md, "- {} tab looks (90 widths x 3 states, tinted, with gradient fills): {:.1} ms in all, {:.3} ms each, nothing cached.", n, ms, ms / n as f64).ok();
    std::fs::write(res.join("theme.md"), &md).unwrap();
    print!("{md}");
    let _ = Path::new("");
}
