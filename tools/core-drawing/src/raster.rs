//! A small processor rasterizer for the figures: draws `draw_core::mesh::Mesh`es as a graphics card without
//! multisampling would (pixel centres, the top-left rule so shared edges are drawn once), with premultiplied
//! colours interpolated in sRGB and blended "over" (as egui does), textures sampled bilinearly.

use draw_core::field::Field;
use draw_core::mesh::{Mesh, Tex};

pub struct Image {
    pub w: usize,
    pub h: usize,
    /// Premultiplied, 0 to 1.
    pub px: Vec<[f32; 4]>,
}

/// A texture for `Tex::Picture` or `Tex::Field`: premultiplied RGBA bytes.
pub struct TexImg<'a> {
    pub w: usize,
    pub h: usize,
    pub rgba: &'a [u8],
}

impl<'a> TexImg<'a> {
    pub fn of_field(f: &'a Field) -> TexImg<'a> {
        TexImg { w: f.w as usize, h: f.h as usize, rgba: &f.rgba }
    }
    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.clamp(0, self.w as i64 - 1) as usize;
        let y = y.clamp(0, self.h as i64 - 1) as usize;
        let i = (y * self.w + x) * 4;
        [self.rgba[i] as f32 / 255.0, self.rgba[i + 1] as f32 / 255.0, self.rgba[i + 2] as f32 / 255.0, self.rgba[i + 3] as f32 / 255.0]
    }
    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = u * self.w as f32 - 0.5;
        let y = v * self.h as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let a = self.texel(x0, y0);
        let b = self.texel(x0 + 1, y0);
        let c = self.texel(x0, y0 + 1);
        let d = self.texel(x0 + 1, y0 + 1);
        let mut o = [0.0; 4];
        for k in 0..4 {
            o[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
        }
        o
    }
}

impl Image {
    pub fn new(w: usize, h: usize, bg: [f32; 3]) -> Image {
        Image { w, h, px: vec![[bg[0], bg[1], bg[2], 1.0]; w * h] }
    }

    /// A checkerboard (to show see-through parts).
    pub fn checker(w: usize, h: usize, a: [f32; 3], b: [f32; 3], cell: usize) -> Image {
        let mut im = Image::new(w, h, a);
        for y in 0..h {
            for x in 0..w {
                if ((x / cell) + (y / cell)) % 2 == 1 {
                    im.px[y * w + x] = [b[0], b[1], b[2], 1.0];
                }
            }
        }
        im
    }

    /// Draws a mesh moved by (dx, dy) and scaled by `k` (positions only).
    pub fn draw(&mut self, m: &Mesh, tex: Option<&TexImg>, dx: f32, dy: f32, k: f32) {
        let v = &m.vertices;
        for t in m.indices.chunks_exact(3) {
            let (a, b, c) = (&v[t[0] as usize], &v[t[1] as usize], &v[t[2] as usize]);
            let p = |q: [f32; 2]| [q[0] * k + dx, q[1] * k + dy];
            let (pa, pb, pc) = (p(a.pos), p(b.pos), p(c.pos));
            let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
            if area.abs() < 1e-12 {
                continue;
            }
            // Orient counter-clockwise in a y-down frame for the edge functions.
            let (pb, pc, b, c) = if area < 0.0 { (pc, pb, c, b) } else { (pb, pc, b, c) };
            let area = area.abs();
            let minx = pa[0].min(pb[0]).min(pc[0]).floor().max(0.0) as i64;
            let maxx = pa[0].max(pb[0]).max(pc[0]).ceil().min(self.w as f32 - 1.0) as i64;
            let miny = pa[1].min(pb[1]).min(pc[1]).floor().max(0.0) as i64;
            let maxy = pa[1].max(pb[1]).max(pc[1]).ceil().min(self.h as f32 - 1.0) as i64;
            if minx > maxx || miny > maxy {
                continue;
            }
            // Edge function of the edge from q0 to q1 at point s; top-left edges include their zeroes.
            let ef = |q0: [f32; 2], q1: [f32; 2], s: [f32; 2]| (q1[0] - q0[0]) * (s[1] - q0[1]) - (q1[1] - q0[1]) * (s[0] - q0[0]);
            let topleft = |q0: [f32; 2], q1: [f32; 2]| {
                let (ex, ey) = (q1[0] - q0[0], q1[1] - q0[1]);
                // With this orientation (area > 0 in y-down coordinates), a "top" edge runs to the left (ex < 0, ey == 0)
                // and a "left" edge runs downward... flipped: choose a consistent rule.
                (ey == 0.0 && ex > 0.0) || ey < 0.0
            };
            let tl = [topleft(pb, pc), topleft(pc, pa), topleft(pa, pb)];
            let ca = col(a.color);
            let cb = col(b.color);
            let cc = col(c.color);
            for y in miny..=maxy {
                for x in minx..=maxx {
                    let s = [x as f32 + 0.5, y as f32 + 0.5];
                    let w0 = ef(pb, pc, s);
                    let w1 = ef(pc, pa, s);
                    let w2 = ef(pa, pb, s);
                    let ins = |w: f32, t: bool| w > 0.0 || (w == 0.0 && t);
                    if !(ins(w0, tl[0]) && ins(w1, tl[1]) && ins(w2, tl[2])) {
                        continue;
                    }
                    let (l0, l1, l2) = (w0 / area, w1 / area, w2 / area);
                    let mut src = [0f32; 4];
                    for ch in 0..4 {
                        src[ch] = ca[ch] * l0 + cb[ch] * l1 + cc[ch] * l2;
                    }
                    if let Some(tx) = tex {
                        let u = a.uv[0] * l0 + b.uv[0] * l1 + c.uv[0] * l2;
                        let vv = a.uv[1] * l0 + b.uv[1] * l1 + c.uv[1] * l2;
                        let tc = tx.sample(u, vv);
                        for ch in 0..4 {
                            src[ch] *= tc[ch];
                        }
                    }
                    let d = &mut self.px[y as usize * self.w + x as usize];
                    let k = 1.0 - src[3];
                    for ch in 0..4 {
                        d[ch] = src[ch] + d[ch] * k;
                    }
                }
            }
        }
    }

    /// Draws a tessellated shape's meshes, finding each mesh's texture.
    pub fn draw_out(&mut self, out: &draw_core::tess::Out, pictures: &[TexImg], dx: f32, dy: f32, k: f32) {
        for m in &out.meshes {
            let tex = match m.tex {
                Tex::None => None,
                Tex::Field(i) => out.fields.get(i as usize).map(TexImg::of_field),
                Tex::Picture(i) => pictures.get(i as usize).map(|t| TexImg { w: t.w, h: t.h, rgba: t.rgba }),
            };
            self.draw(m, tex.as_ref(), dx, dy, k);
        }
    }

    pub fn save_png(&self, path: &std::path::Path) -> std::io::Result<()> {
        let mut bytes = Vec::with_capacity(self.w * self.h * 3);
        for p in &self.px {
            // Over black: premultiplied values are the colour.
            for ch in 0..3 {
                bytes.push((p[ch].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let f = std::fs::File::create(path)?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(std::io::Error::other)?;
        wr.write_image_data(&bytes).map_err(std::io::Error::other)?;
        Ok(())
    }

    /// Draws simple 5x7 block letters (labels for the figures), `size` pixels per dot.
    pub fn text(&mut self, s: &str, x: usize, y: usize, size: usize, c: [f32; 3]) {
        let mut cx = x;
        for ch in s.chars() {
            let g = glyph(ch.to_ascii_uppercase());
            for (row, bits) in g.iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) != 0 {
                        for yy in 0..size {
                            for xx in 0..size {
                                let (px, py) = (cx + col * size + xx, y + row * size + yy);
                                if px < self.w && py < self.h {
                                    self.px[py * self.w + px] = [c[0], c[1], c[2], 1.0];
                                }
                            }
                        }
                    }
                }
            }
            cx += 6 * size;
        }
    }
}

fn col(c: [u8; 4]) -> [f32; 4] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
}

/// 5x7 glyphs for labels: digits, capitals and a few signs.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ',' => [0, 0, 0, 0, 0x0C, 0x04, 0x08],
        ':' => [0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '+' => [0, 0x04, 0x04, 0x1F, 0x04, 0x04, 0],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '=' => [0, 0, 0x1F, 0, 0x1F, 0, 0],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        _ => [0; 7],
    }
}
