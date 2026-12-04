//! Angle 5, the data side: can another app use drawdoos without Drawdoo
//! running? Reads every drawdoo file in O:\Mindoos\Drawdoos with the
//! drawdoo-core crate of this branch (the version the installed Drawdoo was
//! built from; since 2026-12-03 drawdoo-edit of Umodo-Drawdoo, on draw-core's
//! data), flattens each object with its geometry, and makes the raster
//! masks Curator would use (closed shapes filled, open ones as strokes).
//! Prints counts and timings only; nothing about the drawings' content.
//!
//! `ab-drawdoo [folder] [--mask-png file]`

use drawdoo_edit::geom;
use drawdoo_edit::model::{Doc, ObjectExt};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out);
        } else if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
            if n.starts_with("drawdoo-") && n.ends_with(".json") && !n.contains(".ops") {
                out.push(p);
            }
        }
    }
}

/// Fills a polygon into a mask (even-odd, scanline at pixel centres).
fn fill(mask: &mut [u8], w: usize, h: usize, poly: &[[f64; 2]]) -> usize {
    let mut n = 0;
    let mut xs = Vec::new();
    for y in 0..h {
        let cy = y as f64 + 0.5;
        xs.clear();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a[1] <= cy && b[1] > cy) || (b[1] <= cy && a[1] > cy) {
                xs.push(a[0] + (cy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for pair in xs.chunks_exact(2) {
            let x0 = (pair[0] - 0.5).ceil().max(0.0) as usize;
            let x1 = ((pair[1] - 0.5).floor() as isize).min(w as isize - 1);
            for x in x0 as isize..=x1 {
                mask[y * w + x as usize] = 255;
                n += 1;
            }
        }
    }
    n
}

/// A thick polyline, as circles along it (good enough for a mask).
fn stroke(mask: &mut [u8], w: usize, h: usize, pts: &[([f64; 2], f64)]) -> usize {
    let mut n = 0;
    for win in pts.windows(2) {
        let ((a, wa), (b, _)) = (win[0], win[1]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let steps = (len / 1.0).ceil().max(1.0) as usize;
        let r = (wa / 2.0).max(0.75);
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let (cx, cy) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
            let (x0, x1) = ((cx - r).floor().max(0.0) as usize, ((cx + r).ceil() as usize).min(w.saturating_sub(1)));
            let (y0, y1) = ((cy - r).floor().max(0.0) as usize, ((cy + r).ceil() as usize).min(h.saturating_sub(1)));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if (x as f64 + 0.5 - cx).powi(2) + (y as f64 + 0.5 - cy).powi(2) <= r * r && mask[y * w + x] == 0 {
                        mask[y * w + x] = 255;
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let png = opt("--mask-png");
    let dump = opt("--dump");
    let dir = opt("--dir").unwrap_or_else(|| r"O:\Mindoos\Drawdoos".into());
    let mut boxes: Vec<(String, usize, [f64; 4])> = Vec::new();
    let mut list = Vec::new();
    files(Path::new(&dir), &mut list);
    list.sort();
    let (mut ok, mut failed) = (0, Vec::new());
    let (mut objects, mut closed, mut samples, mut mask_px) = (0usize, 0usize, 0usize, 0usize);
    let (mut t_load, mut t_geom, mut t_mask) = (0.0f64, 0.0f64, 0.0f64);
    let mut biggest: Option<(usize, Vec<u8>, usize, usize)> = None;
    let mut with_round = 0;
    for f in &list {
        let text = std::fs::read_to_string(f).unwrap_or_default();
        if text.contains("\"round\"") {
            with_round += 1;
        }
        let t = Instant::now();
        let doc: Doc = match serde_json::from_str(&text) {
            Ok(d) => d,
            Err(e) => {
                failed.push(format!("{}: {e}", f.file_name().unwrap().to_string_lossy()));
                continue;
            }
        };
        t_load += t.elapsed().as_secs_f64();
        ok += 1;
        // Masks at half the screen's resolution, over the drawing's own bounds.
        let t = Instant::now();
        let mut shapes = Vec::new();
        let (mut minx, mut miny, mut maxx, mut maxy) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for o in &doc.objects {
            objects += 1;
            let s = geom::samples(&o.gpts(), o.is_closed_shape(), 0.5);
            samples += s.len();
            for p in &s {
                minx = minx.min(p.p.x);
                miny = miny.min(p.p.y);
                maxx = maxx.max(p.p.x);
                maxy = maxy.max(p.p.y);
            }
            if o.is_closed_shape() {
                closed += 1;
            }
            let b = geom::bounds(&s);
            boxes.push((f.file_name().unwrap().to_string_lossy().to_string(), shapes.len(), b));
            shapes.push((o.is_closed_shape(), s));
        }
        t_geom += t.elapsed().as_secs_f64();
        if shapes.is_empty() || minx > maxx {
            continue;
        }
        let t = Instant::now();
        let sc = 0.5;
        let (w, h) = ((((maxx - minx) * sc) as usize + 8).min(4096), (((maxy - miny) * sc) as usize + 8).min(4096));
        let mut mask = vec![0u8; w * h];
        for (is_closed, s) in &shapes {
            let pts: Vec<([f64; 2], f64)> = s.iter().map(|p| ([(p.p.x - minx) * sc + 4.0, (p.p.y - miny) * sc + 4.0], p.w * sc)).collect();
            if *is_closed {
                let poly: Vec<[f64; 2]> = pts.iter().map(|p| p.0).collect();
                mask_px += fill(&mut mask, w, h, &poly);
            } else {
                mask_px += stroke(&mut mask, w, h, &pts);
            }
        }
        t_mask += t.elapsed().as_secs_f64();
        if biggest.as_ref().is_none_or(|b| doc.objects.len() > b.0) {
            biggest = Some((doc.objects.len(), mask, w, h));
        }
    }
    println!("files: {} ({} with rounded corners, a field newer than the first files)", list.len(), with_round);
    println!("read by this drawdoo-core: {ok}; failed: {}", failed.len());
    for f in failed.iter().take(5) {
        println!("  failed: {f}");
    }
    println!("objects: {objects} ({closed} closed), samples after flattening: {samples}");
    println!("time: reading {:.1} ms, geometry {:.1} ms, masks {:.1} ms ({} mask pixels)", t_load * 1e3, t_geom * 1e3, t_mask * 1e3, mask_px);
    if let Some(d) = dump {
        let _ = std::fs::write(d, serde_json::to_string(&boxes).unwrap());
    }
    if let (Some(path), Some((_, mask, w, h))) = (png, biggest) {
        let rgba: Vec<u8> = mask.iter().flat_map(|&m| [m, m, m, 255]).collect();
        let _ = app_borrowing::raster::save_png(Path::new(&path), &rgba, w, h);
        println!("mask of the drawing with the most objects: {path} ({w}x{h})");
    }
}
