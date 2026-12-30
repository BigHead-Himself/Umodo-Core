//! Draws what egui makes into a picture in memory, without a GPU: for menus above other programs, for pictures of the
//! interface in tests, and for machines without one. It does what the GPU does, down to a rounding error.

use egui::{ClippedPrimitive, Color32, ColorImage, Context, Event, RawInput, Rect, TextureId, TexturesDelta, Ui, Vec2, epaint, pos2, vec2};
use epaint::{Primitive, Vertex, textures::TextureFilter, textures::TextureWrapMode};
use std::collections::HashMap;

struct Texture {
    w: usize,
    h: usize,
    pixels: Vec<Color32>,
    linear: bool,
    repeat: bool,
}

/// The textures, as the GPU would hold them.
#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, Texture>,
}

/// `a * b / 255`, rounded.
#[inline]
fn mul(a: u8, b: u32) -> u32 {
    let v = a as u32 * b + 128;
    (v + (v >> 8)) >> 8
}

#[inline]
fn blend(to: &mut Color32, c: Color32) {
    if c.a() == 255 {
        *to = c;
    } else if c != Color32::TRANSPARENT {
        let left = 255 - c.a() as u32;
        let f = |d: u8, s: u8| (mul(d, left) + s as u32).min(255) as u8;
        *to = Color32::from_rgba_premultiplied(f(to.r(), c.r()), f(to.g(), c.g()), f(to.b(), c.b()), f(to.a(), c.a()));
    }
}

#[inline]
fn times(a: Color32, b: Color32) -> Color32 {
    let f = |a: u8, b: u8| mul(a, b as u32) as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

impl Texture {
    #[inline]
    fn at(&self, x: i64, y: i64) -> Color32 {
        let (w, h) = (self.w as i64, self.h as i64);
        let (x, y) = if self.repeat { (x.rem_euclid(w), y.rem_euclid(h)) } else { (x.clamp(0, w - 1), y.clamp(0, h - 1)) };
        self.pixels[(y * w + x) as usize]
    }

    #[inline]
    fn sample(&self, u: f32, v: f32) -> Color32 {
        let (x, y) = (u * self.w as f32, v * self.h as f32);
        if !self.linear {
            return self.at(x.floor() as i64, y.floor() as i64);
        }
        let (x, y) = (x - 0.5, y - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        // Text lies on whole pixels, where one texel is all there is to it.
        if fx < 0.004 && fy < 0.004 {
            return self.at(x0, y0);
        }
        let [a, b, c, d] = [self.at(x0, y0), self.at(x0 + 1, y0), self.at(x0, y0 + 1), self.at(x0 + 1, y0 + 1)];
        if a == b && b == c && c == d {
            return a;
        }
        let f = |a: u8, b: u8, c: u8, d: u8| {
            let top = a as f32 + (b as f32 - a as f32) * fx;
            let low = c as f32 + (d as f32 - c as f32) * fx;
            (top + (low - top) * fy).round() as u8
        };
        Color32::from_rgba_premultiplied(f(a.r(), b.r(), c.r(), d.r()), f(a.g(), b.g(), c.g(), d.g()), f(a.b(), b.b(), c.b(), d.b()), f(a.a(), b.a(), c.a(), d.a()))
    }
}

/// Part of the picture: some of its rows.
struct Band<'a> {
    pixels: &'a mut [Color32],
    w: i32,
    top: i32,
    low: i32,
}

#[derive(Clone, Copy)]
struct Clip {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Raster {
    /// Takes the textures that changed. Those that are to be freed go after painting: see [`Raster::free`].
    pub fn update(&mut self, d: &TexturesDelta) {
        for (id, all) in &d.set {
            for d in all {
                let epaint::ImageData::Color(img) = &d.image;
                let [w, h] = img.size;
                match (d.pos, self.textures.get_mut(id)) {
                    (Some([x, y]), Some(t)) => {
                        for row in 0..h {
                            let to = (y + row) * t.w + x;
                            if to + w <= t.pixels.len() {
                                t.pixels[to..to + w].copy_from_slice(&img.pixels[row * w..(row + 1) * w]);
                            }
                        }
                    }
                    _ => {
                        let t = Texture { w, h, pixels: img.pixels.clone(), linear: d.options.magnification == TextureFilter::Linear, repeat: d.options.wrap_mode == TextureWrapMode::Repeat };
                        self.textures.insert(*id, t);
                    }
                }
            }
        }
    }

    pub fn free(&mut self, d: &TexturesDelta) {
        for id in &d.free {
            self.textures.remove(id);
        }
    }

    /// Paints onto a new picture of `size` pixels.
    pub fn paint(&self, size: [usize; 2], ppp: f32, back: Color32, what: &[ClippedPrimitive]) -> ColorImage {
        let mut img = ColorImage::filled(size, back);
        self.paint_on(&mut img.pixels, size, ppp, what);
        img
    }

    /// Paints onto what is there already.
    pub fn paint_on(&self, pixels: &mut [Color32], size: [usize; 2], ppp: f32, what: &[ClippedPrimitive]) {
        let [w, h] = size;
        if w == 0 || h == 0 {
            return;
        }
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        let bands = if w * h < 120_000 { 1 } else { cores.min(h / 32).max(1) };
        let rows = h.div_ceil(bands);
        std::thread::scope(|s| {
            for (i, part) in pixels.chunks_mut(rows * w).enumerate() {
                let top = (i * rows) as i32;
                let mut band = Band { low: top + (part.len() / w) as i32, pixels: part, w: w as i32, top };
                let mut work = move || what.iter().for_each(|p| self.primitive(&mut band, ppp, p));
                if bands == 1 {
                    work();
                } else {
                    s.spawn(work);
                }
            }
        });
    }

    fn primitive(&self, band: &mut Band, ppp: f32, p: &ClippedPrimitive) {
        let Primitive::Mesh(m) = &p.primitive else { return };
        let Some(t) = self.textures.get(&m.texture_id) else { return };
        let r = p.clip_rect;
        let clip = Clip {
            x0: ((r.min.x * ppp).round() as i32).max(0),
            y0: ((r.min.y * ppp).round() as i32).max(band.top),
            x1: ((r.max.x * ppp).round() as i32).min(band.w),
            y1: ((r.max.y * ppp).round() as i32).min(band.low),
        };
        if clip.x0 >= clip.x1 || clip.y0 >= clip.y1 {
            return;
        }
        let v = |i: usize| m.vertices.get(m.indices[i] as usize);
        let mut i = 0;
        while i + 3 <= m.indices.len() {
            let (Some(a), Some(b), Some(c)) = (v(i), v(i + 1), v(i + 2)) else { return };
            // Two triangles that make an upright rectangle in one color, as letters and most boxes are.
            if i + 6 <= m.indices.len() {
                if let (Some(d), Some(e), Some(f)) = (v(i + 3), v(i + 4), v(i + 5)) {
                    if let Some((p, q)) = upright([a, b, c, d, e, f]) {
                        rectangle(band, t, ppp, clip, p, q);
                        i += 6;
                        continue;
                    }
                }
            }
            triangle(band, t, ppp, clip, [a, b, c]);
            i += 3;
        }
    }
}

/// The upper left and the lower right corner of the rectangle that two triangles make, if they do.
fn upright<'a>(v: [&'a Vertex; 6]) -> Option<(&'a Vertex, &'a Vertex)> {
    let c = v[0].color;
    if v.iter().any(|x| x.color != c) {
        return None;
    }
    let min = v.iter().fold(v[0].pos, |m, x| m.min(x.pos));
    let max = v.iter().fold(v[0].pos, |m, x| m.max(x.pos));
    let corner = |x: &Vertex| (x.pos.x == min.x || x.pos.x == max.x) && (x.pos.y == min.y || x.pos.y == max.y);
    if min.x == max.x || min.y == max.y || !v.iter().all(|x| corner(x)) {
        return None;
    }
    let find = |x: f32, y: f32| v.iter().copied().find(|q| q.pos.x == x && q.pos.y == y);
    let (a, b, c, d) = (find(min.x, min.y)?, find(max.x, min.y)?, find(max.x, max.y)?, find(min.x, max.y)?);
    // Each triangle has three different corners, and they share a diagonal.
    let area = |p: &Vertex, q: &Vertex, r: &Vertex| ((q.pos - p.pos).x * (r.pos - p.pos).y - (q.pos - p.pos).y * (r.pos - p.pos).x).abs();
    let whole = (max.x - min.x) * (max.y - min.y);
    if (area(v[0], v[1], v[2]) - whole).abs() > 1e-3 * whole || (area(v[3], v[4], v[5]) - whole).abs() > 1e-3 * whole {
        return None;
    }
    let missing = |t: [&Vertex; 3]| [a, b, c, d].iter().position(|q| !t.iter().any(|x| x.pos == q.pos));
    if (missing([v[0], v[1], v[2]])? + 2) % 4 != missing([v[3], v[4], v[5]])? {
        return None;
    }
    let near = |x: f32, y: f32| (x - y).abs() < 1e-6;
    let straight = near(a.uv.x, d.uv.x) && near(b.uv.x, c.uv.x) && near(a.uv.y, b.uv.y) && near(d.uv.y, c.uv.y);
    straight.then_some((a, c))
}

fn rectangle(band: &mut Band, t: &Texture, ppp: f32, clip: Clip, a: &Vertex, c: &Vertex) {
    let (ax, ay, cx, cy) = (a.pos.x * ppp, a.pos.y * ppp, c.pos.x * ppp, c.pos.y * ppp);
    // Pixels whose middle is inside.
    let first = |v: f32| (v - 0.5).ceil() as i32;
    let (x0, x1) = (first(ax).max(clip.x0), first(cx).min(clip.x1));
    let (y0, y1) = (first(ay).max(clip.y0), first(cy).min(clip.y1));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let flat = (a.uv == c.uv).then(|| times(t.sample(a.uv.x, a.uv.y), a.color));
    let (du, dv) = ((c.uv.x - a.uv.x) / (cx - ax), (c.uv.y - a.uv.y) / (cy - ay));
    for y in y0..y1 {
        let row = ((y - band.top) * band.w) as usize;
        let line = &mut band.pixels[row + x0 as usize..row + x1 as usize];
        if let Some(c) = flat {
            if c.a() == 255 {
                line.fill(c);
            } else {
                line.iter_mut().for_each(|p| blend(p, c));
            }
            continue;
        }
        let v = a.uv.y + (y as f32 + 0.5 - ay) * dv;
        for (i, p) in line.iter_mut().enumerate() {
            let s = t.sample(a.uv.x + ((x0 + i as i32) as f32 + 0.5 - ax) * du, v);
            if s != Color32::TRANSPARENT {
                blend(p, times(s, a.color));
            }
        }
    }
}

fn triangle(band: &mut Band, t: &Texture, ppp: f32, clip: Clip, v: [&Vertex; 3]) {
    let p = v.map(|x| (x.pos.x * ppp, x.pos.y * ppp));
    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
    if area == 0.0 || !area.is_finite() {
        return;
    }
    // Always the same way around.
    let (v, p, area) = if area < 0.0 { ([v[0], v[2], v[1]], [p[0], p[2], p[1]], -area) } else { (v, p, area) };
    let min = |f: fn(&(f32, f32)) -> f32| p.iter().map(f).fold(f32::MAX, f32::min);
    let max = |f: fn(&(f32, f32)) -> f32| p.iter().map(f).fold(f32::MIN, f32::max);
    let (x0, x1) = (((min(|q| q.0) - 0.5).ceil() as i32).max(clip.x0), ((max(|q| q.0) - 0.5).floor() as i32 + 1).min(clip.x1));
    let (y0, y1) = (((min(|q| q.1) - 0.5).ceil() as i32).max(clip.y0), ((max(|q| q.1) - 0.5).floor() as i32 + 1).min(clip.y1));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    // For each side: how the distance to it grows to the right and downwards, and whether pixels right on it belong to it.
    let side = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let owns = dy < 0.0 || (dy == 0.0 && dx > 0.0);
        (-dy, dx, a.1 * dx * -1.0 + a.0 * dy, owns)
    };
    let s = [side(p[1], p[2]), side(p[2], p[0]), side(p[0], p[1])];
    let flat = v[0].color == v[1].color && v[1].color == v[2].color && v[0].uv == v[1].uv && v[1].uv == v[2].uv;
    let one = flat.then(|| times(t.sample(v[0].uv.x, v[0].uv.y), v[0].color));
    let same_uv = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
    let texel = same_uv.then(|| t.sample(v[0].uv.x, v[0].uv.y));
    let col = v.map(|x| [x.color.r() as f32, x.color.g() as f32, x.color.b() as f32, x.color.a() as f32]);
    for y in y0..y1 {
        let fy = y as f32 + 0.5;
        let row = ((y - band.top) * band.w) as usize;
        let mut inside = false;
        for x in x0..x1 {
            let fx = x as f32 + 0.5;
            let w = s.map(|(a, b, c, _)| a * fx + b * fy + c);
            if (0..3).any(|i| w[i] < 0.0 || (w[i] == 0.0 && !s[i].3)) {
                if inside {
                    break;
                }
                continue;
            }
            inside = true;
            let to = &mut band.pixels[row + x as usize];
            if let Some(c) = one {
                blend(to, c);
                continue;
            }
            let w = w.map(|w| w / area);
            let of = |k: usize| (col[0][k] * w[0] + col[1][k] * w[1] + col[2][k] * w[2]).round().clamp(0.0, 255.0) as u8;
            let c = Color32::from_rgba_premultiplied(of(0), of(1), of(2), of(3));
            let q = texel.unwrap_or_else(|| {
                let uv = v[0].uv.to_vec2() * w[0] + v[1].uv.to_vec2() * w[1] + v[2].uv.to_vec2() * w[2];
                t.sample(uv.x, uv.y)
            });
            blend(to, times(q, c));
        }
    }
}

/// A picture as a PNG file.
pub fn png(img: &ColorImage) -> Vec<u8> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, img.size[0] as u32, img.size[1] as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    e.write_header().and_then(|mut w| w.write_image_data(&bytes)).expect("writing to memory");
    out
}

/// The logo of Umodo, as large as it is wanted.
pub fn logo(px: u32) -> ColorImage {
    static LOGO: std::sync::LazyLock<ColorImage> = std::sync::LazyLock::new(|| {
        let mut r = png::Decoder::new(std::io::Cursor::new(&include_bytes!("data/logo.png")[..])).read_info().expect("the logo");
        let mut b = vec![0; r.output_buffer_size().unwrap_or(1 << 22)];
        let i = r.next_frame(&mut b).expect("the logo");
        ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &b[..i.buffer_size()])
    });
    let px = px.max(1) as usize;
    let [w, h] = LOGO.size;
    // Each pixel is the mean of what it stands for.
    let k = w as f32 / px as f32;
    let at = |x: usize, y: usize| -> Color32 {
        let (x0, x1) = ((x as f32 * k) as usize, (((x + 1) as f32 * k).ceil() as usize).min(w));
        let (y0, y1) = ((y as f32 * k) as usize, (((y + 1) as f32 * k).ceil() as usize).min(h));
        let mut s = [0u32; 4];
        let mut n = 0;
        for y in y0..y1.max(y0 + 1) {
            for x in x0..x1.max(x0 + 1) {
                let p = LOGO.pixels[y.min(h - 1) * w + x.min(w - 1)].to_array();
                (0..4).for_each(|i| s[i] += p[i] as u32);
                n += 1;
            }
        }
        let [r, g, b, a] = s.map(|v| (v / n) as u8);
        Color32::from_rgba_premultiplied(r, g, b, a)
    };
    ColorImage::new([px, px], (0..px * px).map(|i| at(i % px, i / px)).collect())
}

/// A window that nobody sees: runs an interface with made-up input and draws it. For tests, and for the pictures of the
/// documentation.
pub struct Stage {
    pub ctx: Context,
    pub size: Vec2,
    pub ppp: f32,
    pub time: f64,
    pub raster: Raster,
    /// How the last frame looked.
    pub image: ColorImage,
    pub output: egui::PlatformOutput,
    /// How long after the last frame the next one is wanted, in seconds.
    pub next: f64,
    pub modifiers: egui::Modifiers,
    pub back: Color32,
    /// Every text of the last frame that could be seen, and where.
    pub texts: Vec<(String, Rect)>,
    events: Vec<Event>,
}

/// Where the texts of some shapes are, as far as they can be seen.
pub fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, Rect)> {
    fn go(s: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
        match s {
            egui::Shape::Text(t) => {
                let r = t.visual_bounding_rect().intersect(clip);
                if r.is_positive() {
                    out.push((t.galley.text().into(), r));
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| go(s, clip, out)),
            _ => (),
        }
    }
    let mut out = vec![];
    shapes.iter().for_each(|s| go(&s.shape, s.clip_rect, &mut out));
    out
}

impl Stage {
    pub fn new(w: f32, h: f32) -> Stage {
        let s = Stage {
            ctx: Context::default(),
            size: vec2(w, h),
            ppp: 1.0,
            time: 0.0,
            raster: Raster::default(),
            image: ColorImage::default(),
            output: Default::default(),
            next: 0.0,
            modifiers: Default::default(),
            back: Color32::BLACK,
            texts: vec![],
            events: vec![],
        };
        s.with_theme(crate::Theme::dark())
    }

    pub fn with_theme(self, t: crate::Theme) -> Stage {
        std::sync::Arc::new(t).apply(&self.ctx);
        self
    }

    pub fn hold(&mut self, m: egui::Modifiers) -> &mut Stage {
        use egui::Key::*;
        let was = std::mem::replace(&mut self.modifiers, m);
        self.event(Event::ModifiersChanged(m));
        // The keys themselves come too, on Windows after what they change.
        for (before, now, key) in [(was.shift, m.shift, ShiftLeft), (was.ctrl, m.ctrl, ControlLeft), (was.alt, m.alt, AltLeft)] {
            if before != now {
                self.key(key, now);
            }
        }
        self
    }

    pub fn event(&mut self, e: Event) -> &mut Stage {
        self.events.push(e);
        self
    }

    pub fn mouse(&mut self, x: f32, y: f32) -> &mut Stage {
        self.event(Event::PointerMoved(pos2(x, y)))
    }

    pub fn button(&mut self, x: f32, y: f32, button: egui::PointerButton, pressed: bool) -> &mut Stage {
        let modifiers = self.modifiers;
        self.event(Event::PointerButton { pos: pos2(x, y), button, pressed, modifiers })
    }

    pub fn key(&mut self, key: egui::Key, pressed: bool) -> &mut Stage {
        let modifiers = self.modifiers;
        self.event(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers })
    }

    pub fn text(&mut self, s: &str) -> &mut Stage {
        self.event(Event::Text(s.into()))
    }

    /// One frame, `after` seconds after the last one, without drawing it.
    pub fn run(&mut self, after: f64, ui: impl FnMut(&mut Ui)) -> Vec<ClippedPrimitive> {
        self.time += after;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)),
            time: Some(self.time),
            predicted_dt: 1.0 / 60.0,
            events: std::mem::take(&mut self.events),
            focused: true,
            max_texture_side: Some(8192),
            ..Default::default()
        };
        input.viewports.entry(input.viewport_id).or_default().native_pixels_per_point = Some(self.ppp);
        let mut out = self.ctx.run_ui(input, ui);
        self.raster.update(&out.textures_delta);
        self.texts = texts(&out.shapes);
        let what = self.ctx.tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        self.next = out.viewport_output.values().map(|v| v.repaint_delay.as_secs_f64()).fold(f64::MAX, f64::min);
        self.output = std::mem::take(&mut out.platform_output);
        self.raster.free(&out.textures_delta);
        out.textures_delta.clear();
        what
    }

    /// Whether a text could be seen in the last frame.
    pub fn says(&self, what: &str) -> bool {
        self.texts.iter().any(|t| t.0.contains(what))
    }

    /// Where a text is: one that is just this rather than one that has it in it, and the topmost of those.
    pub fn find(&self, what: &str) -> Option<Rect> {
        let same = self.texts.iter().rev().find(|t| t.0 == what);
        same.or_else(|| self.texts.iter().rev().find(|t| t.0.contains(what))).map(|t| t.1)
    }

    /// One frame, drawn.
    pub fn frame(&mut self, after: f64, ui: impl FnMut(&mut Ui)) -> &ColorImage {
        let what = self.run(after, ui);
        let size = [(self.size.x * self.ppp).round() as usize, (self.size.y * self.ppp).round() as usize];
        self.image = self.raster.paint(size, self.ppp, self.back, &what);
        &self.image
    }

    /// Frames until nothing moves any more, the last one drawn.
    pub fn settle(&mut self, mut ui: impl FnMut(&mut Ui)) -> &ColorImage {
        for _ in 0..40 {
            self.run(1.0 / 60.0, &mut ui);
            if self.next > 0.2 {
                break;
            }
        }
        self.frame(1.0 / 60.0, ui)
    }

    pub fn save(&self, path: impl AsRef<std::path::Path>) {
        let path = path.as_ref();
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        std::fs::write(path, png(&self.image)).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Shape, Stroke};

    #[test]
    fn shapes() {
        let mut s = Stage::new(40.0, 40.0);
        s.frame(0.0, |ui| {
            let p = ui.painter();
            p.rect_filled(Rect::from_min_max(pos2(4.0, 4.0), pos2(20.0, 12.0)), 0.0, Color32::RED);
            p.rect_filled(Rect::from_min_max(pos2(10.0, 8.0), pos2(30.0, 20.0)), 0.0, Color32::from_rgba_unmultiplied(0, 0, 255, 128));
            p.add(Shape::convex_polygon(vec![pos2(20.0, 22.0), pos2(38.0, 22.0), pos2(38.0, 38.0)], Color32::GREEN, Stroke::NONE));
        });
        let at = |x: usize, y: usize| s.image.pixels[y * 40 + x];
        assert_eq!(at(5, 5), Color32::RED);
        assert_eq!(at(3, 5), Color32::BLACK);
        assert_eq!(at(19, 11).r(), 127);
        assert!((at(19, 11).b() as i32 - 128).abs() <= 1);
        assert_eq!(at(36, 24), Color32::GREEN);
        assert_eq!(at(22, 36), Color32::BLACK);
    }

    #[test]
    fn as_fast_as_menus_need() {
        let mut s = Stage::new(900.0, 700.0).with_theme(crate::Theme::dark());
        let ui = |ui: &mut Ui| {
            for y in 0..30 {
                ui.horizontal(|ui| {
                    for x in 0..8 {
                        let _ = ui.button(format!("Button {x} in row {y}"));
                    }
                });
            }
        };
        s.settle(ui);
        let what = s.run(0.1, ui);
        // The fastest one: the computer can be busy with something else.
        let ms = (0..10).map(|_| {
            let start = std::time::Instant::now();
            std::hint::black_box(s.raster.paint([900, 700], 1.0, Color32::BLACK, &what));
            start.elapsed().as_secs_f64() * 1000.0
        }).fold(f64::MAX, f64::min);
        println!("{ms:.2} ms for 900 x 700");
        assert!(ms < 120.0, "{ms} ms");
    }
}
