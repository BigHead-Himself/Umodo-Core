//! The user's drawdoos (copies) drawn twice: by Drawdoo itself (Skia, `drawdoo --render-doc`, no window) and by
//! draw-core from the canonical shapes Drawdoo's converter made (`canon_check`), over the same mid grey; how many
//! pixels differ, and side-by-side pictures of a few (results/compare-*.png, results/compare.md).
//!
//! cd-compare <drawdoo.exe> <copies folder> <canonical folder> <results folder>

use core_drawing::raster::Image;
use draw_core::mesh::Tex;
use draw_core::shape::Drawing;
use draw_core::tess::{self, Options};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                files(&p, ext, out);
            } else if p.to_string_lossy().ends_with(ext) {
                out.push(p);
            }
        }
    }
}

fn read_png(p: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).ok()?));
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let ch = info.color_type.samples();
    let mut rgb = Vec::with_capacity(w * h * 3);
    for i in 0..w * h {
        rgb.extend_from_slice(&buf[i * ch..i * ch + 3]);
    }
    Some((w, h, rgb))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let exe = PathBuf::from(&a[1]);
    let copies = PathBuf::from(&a[2]);
    let canon = PathBuf::from(&a[3]);
    let res = PathBuf::from(&a[4]);
    std::fs::create_dir_all(&res).ok();
    let tmp = std::env::temp_dir().join("cd-compare");
    std::fs::create_dir_all(&tmp).ok();
    let mut originals = Vec::new();
    files(&copies, ".json", &mut originals);
    let mut cans = Vec::new();
    files(&canon, ".canon.json", &mut cans);
    cans.sort();
    let mut md = String::new();
    writeln!(md, "# Drawdoo's own drawing vs draw-core's, same drawdoos\n").ok();
    writeln!(md, "| Drawdoo | Shapes | Size | Pixels differing by more than 16 / 64 (of 255) | Mean difference |").ok();
    writeln!(md, "|---|---|---|---|---|").ok();
    let (mut tot_px, mut tot16, mut tot64) = (0usize, 0usize, 0usize);
    let mut shown = 0;
    for c in &cans {
        let stem = c.file_name().unwrap().to_string_lossy().trim_end_matches(".canon.json").to_string();
        let Some(orig) = originals.iter().find(|p| p.file_stem().is_some_and(|s| s.to_string_lossy() == stem)) else { continue };
        let d: Drawing = serde_json::from_slice(&std::fs::read(c).unwrap()).unwrap();
        if d.shapes.is_empty() {
            continue;
        }
        let o = Options::default();
        let outs: Vec<_> = d.shapes.iter().map(|s| tess::tessellate(s, &o)).collect();
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for t in &outs {
            if t.meshes.is_empty() {
                continue;
            }
            b[0] = b[0].min(t.bounds[0]);
            b[1] = b[1].min(t.bounds[1]);
            b[2] = b[2].max(t.bounds[2]);
            b[3] = b[3].max(t.bounds[3]);
        }
        if b[0] > b[2] {
            continue;
        }
        let pad = 8.0;
        let (x, y) = ((b[0] - pad).floor(), (b[1] - pad).floor());
        let (w, h) = (((b[2] - b[0]) + 2.0 * pad).ceil() as usize, ((b[3] - b[1]) + 2.0 * pad).ceil() as usize);
        let (w, h) = (w.min(4000), h.min(3000));
        let dd_png = tmp.join(format!("{stem}.dd.png"));
        let st = Command::new(&exe).args(["--render-doc", &orig.to_string_lossy(), &dd_png.to_string_lossy(), &x.to_string(), &y.to_string(), &w.to_string(), &h.to_string()]).status();
        if !st.map(|s| s.success()).unwrap_or(false) {
            writeln!(md, "| {stem} | Drawdoo could not draw it | | | |").ok();
            continue;
        }
        let g = 0x80 as f32 / 255.0;
        let mut im = Image::new(w, h, [g, g, g]);
        for t in &outs {
            for m in &t.meshes {
                if matches!(m.tex, Tex::Picture(_)) {
                    continue;
                }
                let tex = match m.tex {
                    Tex::Field(i) => t.fields.get(i as usize).map(core_drawing::raster::TexImg::of_field),
                    _ => None,
                };
                im.draw(m, tex.as_ref(), -x, -y, 1.0);
            }
        }
        let dc_png = tmp.join(format!("{stem}.dc.png"));
        im.save_png(&dc_png).unwrap();
        let (Some((w1, h1, p1)), Some((w2, h2, p2))) = (read_png(&dd_png), read_png(&dc_png)) else { continue };
        if (w1, h1) != (w2, h2) {
            continue;
        }
        let (mut n16, mut n64, mut sum) = (0usize, 0usize, 0f64);
        for i in 0..w1 * h1 {
            let mut dmax = 0i32;
            for ch in 0..3 {
                let dv = (p1[i * 3 + ch] as i32 - p2[i * 3 + ch] as i32).abs();
                dmax = dmax.max(dv);
                sum += dv as f64;
            }
            if dmax > 16 {
                n16 += 1;
            }
            if dmax > 64 {
                n64 += 1;
            }
        }
        tot_px += w1 * h1;
        tot16 += n16;
        tot64 += n64;
        let npx = (w1 * h1) as f64;
        writeln!(md, "| {stem} | {} | {w1}x{h1} | {:.2} % / {:.2} % | {:.2} |", d.shapes.len(), n16 as f64 / npx * 100.0, n64 as f64 / npx * 100.0, sum / (npx * 3.0)).ok();
        // Side by side for the first few with something to see.
        if shown < 4 && d.shapes.len() >= 5 && w1 <= 2400 {
            shown += 1;
            let k = if w1 > 1200 { 0.5 } else { 1.0 };
            let (sw, sh) = ((w1 as f32 * k) as usize, (h1 as f32 * k) as usize);
            let mut side = Image::new(sw * 2 + 12, sh + 22, [0.1, 0.1, 0.1]);
            for (col, p) in [(0usize, &p1), (1, &p2)] {
                for yy in 0..sh {
                    for xx in 0..sw {
                        let (sx, sy) = (((xx as f32) / k) as usize, ((yy as f32) / k) as usize);
                        let i = (sy.min(h1 - 1) * w1 + sx.min(w1 - 1)) * 3;
                        side.px[(yy + 20) * side.w + col * (sw + 12) + xx] = [p[i] as f32 / 255.0, p[i + 1] as f32 / 255.0, p[i + 2] as f32 / 255.0, 1.0];
                    }
                }
            }
            side.text("DRAWDOO (SKIA)", 4, 4, 2, [0.9, 0.9, 0.9]);
            side.text("DRAW-CORE (MESHES)", sw + 16, 4, 2, [0.9, 0.9, 0.9]);
            side.save_png(&res.join(format!("compare-{stem}.png"))).unwrap();
        }
    }
    writeln!(md, "\nAll: {:.2} % of pixels differ by more than 16, {:.2} % by more than 64.", tot16 as f64 / tot_px.max(1) as f64 * 100.0, tot64 as f64 / tot_px.max(1) as f64 * 100.0).ok();
    std::fs::write(res.join("compare.md"), &md).unwrap();
    print!("{md}");
}
