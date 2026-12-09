//! Ideator boxes as draw-core shapes: what it costs to make the meshes of a canvas full of boxes (rounded
//! rectangles, eight anchors, four straight sides), and to make them again when the zoom changes (the
//! anti-aliased fringe is one physical pixel wide, so a mesh belongs to one scale). Plus the same for boxes drawn
//! by hand (blobs) and for boxes with a raised bevel and a glow (a themed look).
//!
//! ms-boxes <results folder>

use core_drawing::shapes::{blob, rgb, rounded_rect, widths};
use draw_core::shape::{Bevel, Glow, Look, Rgbai, Shape};
use draw_core::tess::{Options, tessellate};
use media_shapes::{ms, stats};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

fn build_all(shapes: &[Shape], scale: f32, threads: usize) -> (f64, usize, usize) {
    let t = Instant::now();
    let chunks: Vec<&[Shape]> = shapes.chunks(shapes.len().div_ceil(threads)).collect();
    let res: Vec<(usize, usize)> = std::thread::scope(|sc| {
        let hs: Vec<_> = chunks
            .iter()
            .map(|c| {
                sc.spawn(move || {
                    let o = Options { scale, ..Default::default() };
                    c.iter().fold((0, 0), |acc, s| {
                        let out = tessellate(s, &o);
                        (acc.0 + out.tris(), acc.1 + out.bytes())
                    })
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (tris, bytes) = res.iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    (ms(t), tris, bytes)
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "tools/media-shapes/results".into()));
    let mut md = String::new();
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    writeln!(md, "# Ideator boxes as draw-core shapes (ms-boxes)\n\nOne canvas of boxes 240 x 150 (radius 12, a 2-unit outline, white fill). Making every box's meshes for one zoom, on one thread and on {cores} threads. Medians of 9 runs.\n").unwrap();
    writeln!(md, "| Boxes | Look | Zoom | One thread | {cores} threads | Triangles | Mesh bytes |\n|---|---|---|---|---|---|---|").unwrap();
    let plain = Look { stroke: rgb(0.3, 0.35, 0.5), fill: Rgbai::WHITE, ..Default::default() };
    let themed = Look { stroke: rgb(0.3, 0.35, 0.5), fill: Rgbai::WHITE, bevel_in: Bevel { size: 4.0, depth: 0.6 }, glow: Glow { size: 10.0, color: [0.3, 0.5, 1.0, 0.35] }, ..Default::default() };
    for &n in &[1000usize, 5000] {
        for (lname, look) in [("plain", plain.clone()), ("bevel + glow", themed.clone()), ("hand-drawn blob", plain.clone())] {
            let shapes: Vec<Shape> = (0..n)
                .map(|i| {
                    let (x, y) = ((i % 100) as f64 * 260.0, (i / 100) as f64 * 170.0);
                    if lname.starts_with("hand") {
                        widths(blob(i as u64, x + 120.0, y + 75.0, 80.0, 0.3, 8, look.clone()), 2.0)
                    } else {
                        widths(rounded_rect(i as u64, x, y, 240.0, 150.0, 12.0, look.clone()), 2.0)
                    }
                })
                .collect();
            for &zoom in &[0.25f32, 1.0, 4.0] {
                if n == 5000 && zoom != 1.0 {
                    continue;
                }
                let one: Vec<f64> = (0..9).map(|_| build_all(&shapes, zoom, 1).0).collect();
                let many: Vec<f64> = (0..9).map(|_| build_all(&shapes, zoom, cores).0).collect();
                let (_, tris, bytes) = build_all(&shapes, zoom, 1);
                writeln!(md, "| {n} | {lname} | {zoom} | {:.1} ms | {:.1} ms | {tris} | {:.1} MB |", stats(&one).0, stats(&many).0, bytes as f64 / 1e6).unwrap();
            }
        }
    }
    // How wrong a mesh made for one zoom looks at another: the fringe's width on screen.
    writeln!(md, "\nA mesh kept from zoom 1 and only scaled: its anti-aliased fringe is 1 physical pixel at zoom 1, 4 pixels at zoom 4 (edges visibly soft), 0.25 at zoom 0.25 (edges stair-stepped). Making meshes again at each doubling or halving of the zoom (Chromium does the same with its raster scale during a pinch), the fringe stays between 0.71 and 1.41 pixels.").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("boxes.md"), &md).unwrap();
    print!("{md}");
}
