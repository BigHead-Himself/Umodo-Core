//! A small processor rasterizer for pictures of what the headless shell put
//! together: textured triangles with premultiplied vertex colours, clipped,
//! blended over the background. Only for the figures of the research note.

use crate::shell::{Composed, Shell, Tex};

fn sample(t: &Tex, u: f32, v: f32) -> [f32; 4] {
    let (w, h) = (t.size[0] as f32, t.size[1] as f32);
    let px = |x: i32, y: i32| -> [f32; 4] {
        let x = x.clamp(0, t.size[0] as i32 - 1) as usize;
        let y = y.clamp(0, t.size[1] as i32 - 1) as usize;
        let i = (y * t.size[0] + x) * 4;
        [t.rgba[i] as f32 / 255.0, t.rgba[i + 1] as f32 / 255.0, t.rgba[i + 2] as f32 / 255.0, t.rgba[i + 3] as f32 / 255.0]
    };
    let (x, y) = (u * w - 0.5, v * h - 0.5);
    if !t.linear {
        return px((u * w) as i32, (v * h) as i32);
    }
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (x0, y0) = (x0 as i32, y0 as i32);
    let a = px(x0, y0);
    let b = px(x0 + 1, y0);
    let c = px(x0, y0 + 1);
    let d = px(x0 + 1, y0 + 1);
    let mut o = [0.0; 4];
    for k in 0..4 {
        o[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
    }
    o
}

/// Draws the composed picture into an RGBA image of `w` by `h` pixels (one pixel per point).
pub fn render(shell: &Shell, c: &Composed, w: usize, h: usize, bg: [u8; 3]) -> Vec<u8> {
    let mut img = vec![0f32; w * h * 4];
    for p in img.chunks_exact_mut(4) {
        p.copy_from_slice(&[bg[0] as f32 / 255.0, bg[1] as f32 / 255.0, bg[2] as f32 / 255.0, 1.0]);
    }
    for prim in &c.prims {
        let tex = shell.textures.get(&(prim.app, prim.texture));
        let cx0 = prim.clip[0].max(0.0).floor() as i32;
        let cy0 = prim.clip[1].max(0.0).floor() as i32;
        let cx1 = ((prim.clip[0] + prim.clip[2]).min(w as f32)).ceil() as i32;
        let cy1 = ((prim.clip[1] + prim.clip[3]).min(h as f32)).ceil() as i32;
        for tri in prim.indices.chunks_exact(3) {
            let (Some(a), Some(b), Some(cc)) = (prim.vertices.get(tri[0] as usize), prim.vertices.get(tri[1] as usize), prim.vertices.get(tri[2] as usize)) else { continue };
            let area = (b.pos.x - a.pos.x) * (cc.pos.y - a.pos.y) - (b.pos.y - a.pos.y) * (cc.pos.x - a.pos.x);
            if area.abs() < 1e-9 {
                continue;
            }
            let minx = (a.pos.x.min(b.pos.x).min(cc.pos.x).floor() as i32).max(cx0);
            let maxx = (a.pos.x.max(b.pos.x).max(cc.pos.x).ceil() as i32).min(cx1);
            let miny = (a.pos.y.min(b.pos.y).min(cc.pos.y).floor() as i32).max(cy0);
            let maxy = (a.pos.y.max(b.pos.y).max(cc.pos.y).ceil() as i32).min(cy1);
            for y in miny..maxy {
                for x in minx..maxx {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((b.pos.x - px) * (cc.pos.y - py) - (b.pos.y - py) * (cc.pos.x - px)) / area;
                    let w1 = ((cc.pos.x - px) * (a.pos.y - py) - (cc.pos.y - py) * (a.pos.x - px)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let col = |k: usize| (a.color.to_array()[k] as f32 * w0 + b.color.to_array()[k] as f32 * w1 + cc.color.to_array()[k] as f32 * w2) / 255.0;
                    let mut src = [col(0), col(1), col(2), col(3)];
                    if let Some(t) = tex {
                        let u = a.uv.x * w0 + b.uv.x * w1 + cc.uv.x * w2;
                        let v = a.uv.y * w0 + b.uv.y * w1 + cc.uv.y * w2;
                        let s = sample(t, u, v);
                        for k in 0..4 {
                            src[k] *= s[k];
                        }
                    }
                    let i = (y as usize * w + x as usize) * 4;
                    for k in 0..4 {
                        img[i + k] = src[k] + img[i + k] * (1.0 - src[3]);
                    }
                }
            }
        }
    }
    img.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect()
}

pub fn save_png(path: &std::path::Path, rgba: &[u8], w: usize, h: usize) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().map_err(std::io::Error::other)?;
    wr.write_image_data(rgba).map_err(std::io::Error::other)?;
    Ok(())
}
