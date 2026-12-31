//! The files of a made-up person: Robin Vale makes a short film, an illustrated book about plants, and the web shop of a
//! pottery. All pictures and sounds are worked out here, from numbers that look like chance.

use crate::{Chance, DAY, HOUR, MINUTE};
use std::path::Path;
use std::time::{Duration, SystemTime};
use umodo_core::pictures;

type Rgb = [f32; 3];

fn hex(s: &str) -> Rgb {
    let v = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    [v(0), v(2), v(4)]
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k.clamp(0.0, 1.0))
}

/// A picture that shapes are painted on. Everything is given in parts of its height.
struct Sheet {
    w: usize,
    h: usize,
    px: Vec<Rgb>,
}

impl Sheet {
    fn new(w: usize, h: usize, f: impl Fn(f32, f32) -> Rgb) -> Sheet {
        let px = (0..w * h).map(|i| f((i % w) as f32 / h as f32, (i / w) as f32 / h as f32)).collect();
        Sheet { w, h, px }
    }

    fn wide(&self) -> f32 {
        self.w as f32 / self.h as f32
    }

    /// Paints where `inside` is below 0, over an edge of `soft`.
    fn fill(&mut self, bounds: [f32; 4], c: Rgb, alpha: f32, soft: f32, inside: impl Fn(f32, f32) -> f32) {
        let h = self.h as f32;
        let soft = soft.max(1.0 / h);
        let of = |v: f32, most: usize| ((v * h).max(0.0) as usize).min(most);
        let (x0, x1, y0, y1) = (of(bounds[0] - soft, self.w), of(bounds[2] + soft + 2.0 / h, self.w), of(bounds[1] - soft, self.h), of(bounds[3] + soft + 2.0 / h, self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let d = inside(x as f32 / h, y as f32 / h);
                let k = (0.5 - d / soft).clamp(0.0, 1.0) * alpha;
                if k > 0.0 {
                    let p = &mut self.px[y * self.w + x];
                    *p = mix(*p, c, k);
                }
            }
        }
    }

    fn oval(&mut self, x: f32, y: f32, rx: f32, ry: f32, turn: f32, c: Rgb, alpha: f32, soft: f32) {
        let (s, k) = turn.sin_cos();
        // A soft edge reaches further out where the oval is long.
        let r = rx.max(ry) * (1.0 + soft / rx.min(ry));
        self.fill([x - r, y - r, x + r, y + r], c, alpha, soft, |px, py| {
            let (dx, dy) = (px - x, py - y);
            let (u, v) = ((dx * k + dy * s) / rx, (dy * k - dx * s) / ry);
            ((u * u + v * v).sqrt() - 1.0) * rx.min(ry)
        });
    }

    fn glow(&mut self, x: f32, y: f32, r: f32, c: Rgb, alpha: f32) {
        let h = self.h as f32;
        for py in ((y - r) * h).max(0.0) as usize..(((y + r) * h).max(0.0) as usize).min(self.h) {
            for px in ((x - r) * h).max(0.0) as usize..(((x + r) * h).max(0.0) as usize).min(self.w) {
                let d = ((px as f32 / h - x).powi(2) + (py as f32 / h - y).powi(2)).sqrt() / r;
                if d < 1.0 {
                    let p = &mut self.px[py * self.w + px];
                    let k = (1.0 - d) * (1.0 - d) * alpha;
                    *p = std::array::from_fn(|i| (p[i] + c[i] * k).min(1.0));
                }
            }
        }
    }

    /// A shape with corners.
    fn shape(&mut self, l: &[(f32, f32)], c: Rgb, alpha: f32) {
        let b = l.iter().fold([9.0f32, 9.0, -9.0, -9.0], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
        let l = l.to_vec();
        self.fill(b, c, alpha, 0.0, move |x, y| {
            let (mut inside, mut near) = (false, f32::MAX);
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
                    inside = !inside;
                }
                near = near.min(apart(x, y, a, b));
            }
            if inside { -near } else { near }
        });
    }

    fn stroke(&mut self, l: &[(f32, f32)], thick: impl Fn(f32) -> f32, c: Rgb) {
        for (n, w) in l.windows(2).enumerate() {
            let r = thick(n as f32 / (l.len() - 1) as f32) / 2.0;
            let (a, b) = (w[0], w[1]);
            self.fill([a.0.min(b.0) - r, a.1.min(b.1) - r, a.0.max(b.0) + r, a.1.max(b.1) + r], c, 1.0, 0.0, |x, y| apart(x, y, a, b) - r);
        }
    }

    /// Paper, or the noise of a camera.
    fn grain(&mut self, c: &mut Chance, k: f32) {
        for p in &mut self.px {
            let n = (c.next() as f32 - 0.5) * k;
            *p = p.map(|v| (v + n).clamp(0.0, 1.0));
        }
    }

    fn save(&self, to: &Path) -> Result<(), String> {
        let px: Vec<u8> = self.px.iter().flat_map(|p| [(p[0] * 255.0) as u8, (p[1] * 255.0) as u8, (p[2] * 255.0) as u8, 255]).collect();
        pictures::write_rgba(to, [self.w, self.h], &px)
    }
}

/// How far a point is from a line between two others.
fn apart(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let k = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
    ((x - a.0 - dx * k).powi(2) + (y - a.1 - dy * k).powi(2)).sqrt()
}

/// A harbor at some hour: its sky, a lighthouse, boats, lamps on the quay.
fn harbor(seed: u64, sky: [&str; 3], sea: &str, night: f32) -> Sheet {
    let mut c = Chance::new(seed);
    let sky = sky.map(hex);
    let sea = hex(sea);
    let line = 0.56 + c.between(-0.05, 0.05) as f32;
    let mut s = Sheet::new(480, 270, |_, y| if y < line { let k = y / line; if k < 0.5 { mix(sky[0], sky[1], k * 2.0) } else { mix(sky[1], sky[2], k * 2.0 - 1.0) } } else { mix(mix(sky[2], sea, 0.55), sea, (y - line) / (1.0 - line) * 1.5) });
    let w = s.wide();
    let sun = c.between(0.2, 1.5) as f32;
    s.glow(sun, line - 0.06, 0.5, hex(if night > 0.5 { "9fb4d8" } else { "ffb070" }), 0.5);
    s.oval(sun, line - 0.05, 0.035, 0.035, 0.0, hex(if night > 0.5 { "eef3ff" } else { "ffe6bf" }), 1.0, 0.0);
    // Its light on the water, in short strokes.
    for _ in 0..46 {
        let y = c.between(line as f64 + 0.01, 0.97) as f32;
        let r = c.between(0.01, 0.07) as f32 * (1.0 + (y - line) * 2.0);
        let x = sun + c.between(-0.12, 0.12) as f32 * (1.0 + (y - line) * 2.0);
        s.oval(x, y, r, 0.0035, 0.0, hex(if night > 0.5 { "c8d6f2" } else { "ffd9a8" }), 0.5, 0.004);
    }
    for _ in 0..90 {
        let y = c.between(line as f64 + 0.01, 1.0) as f32;
        s.oval(c.between(0.0, w as f64) as f32, y, c.between(0.02, 0.09) as f32, 0.002, 0.0, mix(sea, [0.0; 3], 0.35), 0.5, 0.004);
    }
    // Hills far away.
    for k in 0..2 {
        let (a, b) = (c.between(0.0, 6.0) as f32, c.between(4.0, 9.0) as f32);
        let mut l: Vec<(f32, f32)> = (0..=40).map(|i| { let x = w * i as f32 / 40.0; (x, line - 0.03 - 0.03 * k as f32 - 0.03 * (x * b + a).sin() * (x * 2.3 + a).cos()) }).rev().collect();
        l.extend([(0.0, line), (w, line)]);
        s.shape(&l, mix(sky[2], sea, 0.45 + 0.2 * (1 - k) as f32), 0.9);
    }
    // The lighthouse on its rock.
    let x = c.between(0.25, 1.45) as f32;
    let dark = mix(sea, [0.02, 0.03, 0.06], 0.6);
    s.oval(x, line + 0.01, 0.16, 0.035, 0.0, dark, 1.0, 0.0);
    s.shape(&[(x - 0.024, line - 0.27), (x + 0.024, line - 0.27), (x + 0.036, line), (x - 0.036, line)], mix(hex("f1ece2"), dark, night * 0.55), 1.0);
    for k in 0..2 {
        let y = line - 0.19 + 0.1 * k as f32;
        s.shape(&[(x - 0.029, y), (x + 0.029, y), (x + 0.031, y + 0.04), (x - 0.031, y + 0.04)], mix(hex("b5483a"), dark, night * 0.5), 1.0);
    }
    s.shape(&[(x - 0.02, line - 0.31), (x + 0.02, line - 0.31), (x + 0.02, line - 0.27), (x - 0.02, line - 0.27)], hex("ffe9a8"), 1.0);
    s.shape(&[(x - 0.028, line - 0.31), (x + 0.028, line - 0.31), (x, line - 0.345)], dark, 1.0);
    if night > 0.3 {
        let side = if x > w / 2.0 { -1.0 } else { 1.0 };
        s.shape(&[(x, line - 0.292), (x + side * 2.0, line - 0.49), (x + side * 2.0, line - 0.15)], hex("fff0b8"), 0.13 * night + 0.04);
    }
    s.glow(x, line - 0.29, 0.12, hex("ffdf90"), 0.5 + 0.4 * night);
    for _ in 0..c.whole(1, 3) {
        let (x, y, k) = (c.between(0.1, 1.6) as f32, c.between(line as f64 + 0.06, 0.85) as f32, c.between(0.6, 1.3) as f32);
        s.shape(&[(x - 0.08 * k, y), (x + 0.08 * k, y), (x + 0.055 * k, y + 0.03 * k), (x - 0.06 * k, y + 0.03 * k)], dark, 1.0);
        s.shape(&[(x, y - 0.16 * k), (x, y - 0.01), (x + 0.07 * k, y - 0.01)], mix(hex("f4eee0"), dark, night * 0.6), 0.95);
        s.shape(&[(x - 0.008, y - 0.14 * k), (x - 0.008, y - 0.01), (x - 0.045 * k, y - 0.01)], mix(hex("d9d2c2"), dark, night * 0.6), 0.95);
        s.oval(x, y + 0.05 * k, 0.08 * k, 0.01, 0.0, dark, 0.45, 0.02);
    }
    for i in 0..(night * 7.0) as usize {
        let x = 0.08 + i as f32 * 0.26;
        s.glow(x, 0.93, 0.09, hex("ffc56e"), 0.8);
        s.oval(x, 0.93, 0.008, 0.008, 0.0, hex("fff4d8"), 1.0, 0.0);
    }
    s.grain(&mut c, 0.03);
    s
}

/// A plate of a plant on old paper.
fn plant(seed: u64, leaf: &str, flower: Option<&str>, form: usize) -> Sheet {
    let mut c = Chance::new(seed);
    let paper = hex("f3ead6");
    let mut s = Sheet::new(300, 400, |x, y| mix(paper, hex("e2d3b4"), ((x - 0.375).powi(2) + (y - 0.5).powi(2)) * 0.9));
    let green = hex(leaf);
    let bend = c.between(-0.09, 0.09) as f32;
    let stem: Vec<(f32, f32)> = (0..=24).map(|i| { let k = i as f32 / 24.0; (0.375 + bend * (k * 3.0).sin() * k, 0.93 - 0.78 * k) }).collect();
    s.stroke(&stem, |k| 0.013 * (1.0 - k * 0.75), mix(green, [0.25, 0.2, 0.1], 0.35));
    let shade = |c: &mut Chance| mix(green, if c.next() < 0.5 { [0.1, 0.2, 0.08] } else { [0.8, 0.85, 0.45] }, c.between(0.0, 0.22) as f32);
    match form {
        // A fern: feathers of leaves that get shorter towards the top.
        0 => for i in 2..24 {
            let (x, y) = stem[i];
            let k = i as f32 / 24.0;
            let long = 0.27 * (1.0 - k).powf(0.7) * (k * 6.0).min(1.0) + 0.015;
            for side in [-1.0f32, 1.0] {
                let turn = side * (0.35 + k * 0.4);
                let n = (long / 0.017) as usize;
                let at = |j: f32| (x + side * j * turn.cos().abs(), y - j * turn.sin().abs() * 0.75);
                s.stroke(&[(x, y), at(long)], |_| 0.003, green);
                for j in 1..=n {
                    let r = 0.016 * (1.0 - j as f32 / (n + 2) as f32) + 0.004;
                    let (px, py) = at(long * j as f32 / n as f32);
                    let col = shade(&mut c);
                    s.oval(px, py - r * 0.6, r * 0.45, r, side * 0.5, col, 1.0, 0.0);
                    s.oval(px, py + r * 0.7, r * 0.45, r, -side * 0.5, col, 1.0, 0.0);
                }
            }
        },
        // Wide leaves in pairs.
        1 => for i in (2..20).step_by(4) {
            let (x, y) = stem[i];
            let r = 0.13 * (1.0 - i as f32 / 30.0);
            for side in [-1.0f32, 1.0] {
                let turn = side * -0.5;
                let (cx, cy) = (x + side * r * 0.95, y - r * 0.55);
                let col = shade(&mut c);
                s.oval(cx, cy, r, r * 0.42, turn, col, 1.0, 0.0);
                s.stroke(&[(x, y), (cx + side * r * 0.85, cy - r * 0.48)], |k| 0.005 * (1.0 - k * 0.6), mix(col, [1.0, 1.0, 0.8], 0.35));
                for v in 1..5 {
                    let k = v as f32 / 5.5;
                    let (a, b) = (x + side * r * 1.8 * k, y - r * 1.03 * k);
                    s.stroke(&[(a, b), (a + side * r * 0.28, b - r * 0.02)], |_| 0.0022, mix(col, [1.0, 1.0, 0.8], 0.28));
                    s.stroke(&[(a, b), (a + side * r * 0.05, b - r * 0.3)], |_| 0.0022, mix(col, [1.0, 1.0, 0.8], 0.28));
                }
            }
        },
        // Long grass-like leaves from the ground.
        _ => for k in 0..11 {
            let to = (k as f32 - 5.0) / 5.0;
            let high = c.between(0.4, 0.75) as f32;
            let l: Vec<(f32, f32)> = (0..=16).map(|i| { let k = i as f32 / 16.0; (0.375 + to * 0.3 * k * k + to * 0.02, 0.93 - high * k * (1.0 - 0.35 * to.abs() * k)) }).collect();
            let col = shade(&mut c);
            s.stroke(&l, |k| 0.02 * (1.0 - k).powf(0.6) + 0.002, col);
        },
    }
    if let Some(f) = flower {
        let f = hex(f);
        let (top, n) = (stem[24], if form == 1 { 6 } else { 1 });
        for b in 0..n {
            let (x, y, r) = if n == 1 { (top.0, top.1, 0.075) } else { let i = 24 - b; (stem[i].0 + if b % 2 == 0 { 0.03 } else { -0.03 }, stem[i].1, 0.032) };
            for p in 0..7 {
                let a = p as f32 / 7.0 * std::f32::consts::TAU + b as f32;
                s.oval(x + a.cos() * r * 0.62, y + a.sin() * r * 0.62, r * 0.55, r * 0.3, a, mix(f, [1.0; 3], c.between(0.0, 0.3) as f32), 1.0, 0.0);
            }
            s.oval(x, y, r * 0.26, r * 0.26, 0.0, hex("e9b63f"), 1.0, 0.0);
        }
    }
    s.stroke(&[(0.03, 0.03), (0.72, 0.03), (0.72, 0.97), (0.03, 0.97), (0.03, 0.03)], |_| 0.0025, hex("b9a57e"));
    s.grain(&mut c, 0.035);
    s
}

/// Pottery on a table: how wide it is at each height, from its foot to its rim.
fn pot(seed: u64, glaze: &str, wall: &str, form: &[f32]) -> Sheet {
    let mut c = Chance::new(seed);
    let (wall, glaze) = (hex(wall), hex(glaze));
    let table = mix(wall, hex("5b4636"), 0.55);
    let mut s = Sheet::new(400, 400, |x, y| if y < 0.72 { mix(mix(wall, [1.0; 3], 0.3), wall, ((x - 0.35).powi(2) + (y - 0.3).powi(2)).sqrt() * 1.4) } else { mix(table, [0.0; 3], (y - 0.72) * 0.7) });
    let high = 0.075 * form.len() as f32;
    let foot = 0.82;
    let at = |k: f32| { let p = k.clamp(0.0, 0.9999) * (form.len() - 1) as f32; let i = p as usize; let u = p - i as f32; let u = u * u * (3.0 - 2.0 * u); form[i] + (form[i + 1] - form[i]) * u };
    s.oval(0.56, foot, form[0] * 1.9 + 0.08, 0.045, 0.0, [0.0; 3], 0.35, 0.09);
    let clay = hex("a8724e");
    let drip: Vec<f32> = (0..40).map(|_| c.between(0.0, 0.06) as f32).collect();
    let widest = form.iter().copied().fold(0.0, f32::max);
    for row in ((foot - high) * 400.0).ceil() as usize..=(foot * 400.0) as usize {
        let k = (foot - row as f32 / 400.0) / high;
        let r = at(k);
        for xi in ((0.5 - r) * 400.0) as usize..=((0.5 + r) * 400.0) as usize {
            let u = (xi as f32 / 400.0 - 0.5) / r;
            // Light from the left, and a bright line where the glaze shines.
            let light = (1.0 - (u + 0.35).powi(2) * 0.62).max(0.22);
            let edge = 0.13 + drip[(((u + 1.0) / 2.0 * 39.0) as usize).min(39)];
            let speck = if c.next() < 0.03 { 0.75 } else { 1.0 };
            let base = if k < edge { clay } else { mix(glaze, clay, (0.25 - (k - edge)).max(0.0)) };
            let shine = (1.0 - ((u + 0.42) / 0.1).powi(2)).max(0.0) * if k > edge { 0.35 } else { 0.0 };
            s.px[row * 400 + xi.min(399)] = std::array::from_fn(|i| (base[i] * light * speck + shine).clamp(0.0, 1.0));
        }
    }
    let rim = at(1.0);
    s.oval(0.5, foot - high, rim, rim * 0.2 + 0.004, 0.0, mix(glaze, [1.0; 3], 0.18), 1.0, 0.0);
    s.oval(0.5, foot - high + 0.004, rim * 0.93, rim * 0.16, 0.0, mix(glaze, [0.0; 3], 0.5), 1.0, 0.0);
    let _ = widest;
    s.grain(&mut c, 0.02);
    s
}

/// A sound file: notes on strings that fade, waves, or steps.
struct Sound<'a> {
    seconds: f32,
    kind: &'a str,
    seed: u64,
    title: &'a str,
    artist: &'a str,
    album: &'a str,
    genre: &'a str,
    year: &'a str,
    track: &'a str,
}

fn wav(s: &Sound) -> Vec<u8> {
    const RATE: usize = 4000;
    let n = (s.seconds * RATE as f32) as usize;
    let mut c = Chance::new(s.seed);
    let mut l = vec![0f32; n];
    let mut note = |at: f32, hz: f32, long: f32, loud: f32| {
        let from = (at * RATE as f32) as usize;
        for i in 0..((long * RATE as f32) as usize).min(n.saturating_sub(from)) {
            let t = i as f32 / RATE as f32;
            let w = (t * hz * std::f32::consts::TAU).sin() + 0.4 * (t * hz * 2.0 * std::f32::consts::TAU).sin();
            l[from + i] += w * loud * (-t * 3.2 / long).exp() * (t * 60.0).min(1.0);
        }
    };
    match s.kind {
        "song" => {
            let base = 110.0 * 2f32.powf(c.whole(0, 11) as f32 / 12.0);
            let scale = [0, 3, 5, 7, 10, 12, 15];
            let beat = c.between(0.32, 0.5) as f32;
            let chords = [0, 5, 3, 7];
            for b in 0..(s.seconds / beat) as usize {
                let root = chords[b / 8 % 4];
                if b % 4 == 0 {
                    note(b as f32 * beat, base * 2f32.powf(root as f32 / 12.0) / 2.0, beat * 4.0, 0.3);
                }
                if c.next() < 0.62 {
                    note(b as f32 * beat, base * 2.0 * 2f32.powf((root + *c.of(&scale)) as f32 / 12.0), beat * 2.6, 0.2);
                }
            }
        }
        "horn" => for k in 0..(s.seconds / 5.0).ceil() as usize { note(k as f32 * 5.0, 92.0, 3.4, 0.5); note(k as f32 * 5.0, 138.0, 3.4, 0.25) },
        "steps" => for k in 0..(s.seconds / 0.55) as usize { note(k as f32 * 0.55, 150.0 + 30.0 * (k % 2) as f32, 0.07, 0.6) },
        _ => {
            let mut low = 0.0f32;
            for (i, v) in l.iter_mut().enumerate() {
                low += (c.next() as f32 * 2.0 - 1.0 - low) * 0.12;
                *v = low * (0.8 + 0.6 * (i as f32 / RATE as f32 * 0.9).sin());
            }
        }
    }
    let data: Vec<u8> = l.iter().map(|v| (v.clamp(-1.0, 1.0) * 110.0 + 128.0) as u8).collect();
    let mut info = b"INFO".to_vec();
    for (k, v) in [("INAM", s.title), ("IART", s.artist), ("IPRD", s.album), ("IGNR", s.genre), ("ICRD", s.year), ("ITRK", s.track)] {
        if !v.is_empty() {
            let mut t = v.as_bytes().to_vec();
            t.push(0);
            info.extend(k.as_bytes());
            info.extend((t.len() as u32).to_le_bytes());
            if t.len() % 2 == 1 { t.push(0) }
            info.extend(t);
        }
    }
    let mut out = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32).to_le_bytes());
    out.extend([1, 0, 8, 0]);
    out.extend(b"LIST");
    out.extend((info.len() as u32).to_le_bytes());
    out.extend(info);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    let size = (out.len() as u32 - 8).to_le_bytes();
    out[4..8].copy_from_slice(&size);
    out
}

/// A film that says how long and how large it is, but has no pictures in it.
fn film(seconds: f64, w: u32, h: u32, room: usize) -> Vec<u8> {
    fn part(name: &[u8; 4], body: Vec<u8>) -> Vec<u8> {
        let mut o = (body.len() as u32 + 8).to_be_bytes().to_vec();
        o.extend(name);
        o.extend(body);
        o
    }
    let matrix: Vec<u8> = [0x10000u32, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000].iter().flat_map(|v| v.to_be_bytes()).collect();
    let long = (seconds * 1000.0) as u32;
    let mut mvhd = vec![0; 12];
    mvhd.extend(1000u32.to_be_bytes());
    mvhd.extend(long.to_be_bytes());
    mvhd.extend([0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    mvhd.extend(&matrix);
    mvhd.extend([0; 24]);
    mvhd.extend(2u32.to_be_bytes());
    let mut tkhd = vec![0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
    tkhd.extend(long.to_be_bytes());
    tkhd.extend([0; 16]);
    tkhd.extend(&matrix);
    tkhd.extend((w << 16).to_be_bytes());
    tkhd.extend((h << 16).to_be_bytes());
    let mut hdlr = vec![0; 8];
    hdlr.extend(b"vide");
    hdlr.extend([0; 13]);
    // One kind of picture: how large they are is written there.
    let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 86];
    stsd.extend(b"avc1");
    stsd.extend([0, 0, 0, 0, 0, 0, 0, 1]);
    stsd.extend([0; 16]);
    stsd.extend((w as u16).to_be_bytes());
    stsd.extend((h as u16).to_be_bytes());
    stsd.extend([0; 50]);
    let mdia = [part(b"hdlr", hdlr), part(b"minf", part(b"stbl", part(b"stsd", stsd)))].concat();
    let trak = [part(b"tkhd", tkhd), part(b"mdia", mdia)].concat();
    let moov = [part(b"mvhd", mvhd), part(b"trak", trak)].concat();
    [part(b"ftyp", b"isom\0\0\x02\0isommp42".to_vec()), part(b"moov", moov), part(b"mdat", vec![0; room])].concat()
}

/// A page that every reader opens.
fn pdf(title: &str, lines: &[&str]) -> Vec<u8> {
    let clean = |s: &str| s.replace('\\', "").replace('(', "\\(").replace(')', "\\)");
    let mut text = format!("BT /F1 22 Tf 60 770 Td ({}) Tj ET\n", clean(title));
    for (n, l) in lines.iter().enumerate() {
        text += &format!("BT /F1 12 Tf 60 {} Td ({}) Tj ET\n", 725 - n as i32 * 20, clean(l));
    }
    let parts = ["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(), "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(), format!("<< /Length {} >>\nstream\n{text}endstream", text.len()), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()];
    let mut out = "%PDF-1.4\n".to_string();
    let mut at = vec![];
    for (n, p) in parts.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{p}\nendobj\n", n + 1);
    }
    let start = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
    at.iter().for_each(|a| out += &format!("{a:010} 00000 n \n"));
    out += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", parts.len() + 1);
    out.into_bytes()
}

/// Stars, tags and other infos of a file.
pub struct Said {
    pub path: &'static str,
    pub stars: u32,
    pub tags: &'static [&'static str],
}

pub const SAID: &[Said] = &[
    Said { path: "Harbor Lights/Stills/still-03.png", stars: 5, tags: &["film/harbor", "poster"] },
    Said { path: "Harbor Lights/Stills/still-07.png", stars: 4, tags: &["film/harbor"] },
    Said { path: "Harbor Lights/Stills/still-09.png", stars: 5, tags: &["film/harbor", "poster"] },
    Said { path: "Harbor Lights/Stills/still-01.png", stars: 3, tags: &["film/harbor"] },
    Said { path: "Harbor Lights/Footage/A004 lighthouse.mp4", stars: 5, tags: &["film/harbor", "keep"] },
    Said { path: "Harbor Lights/Footage/A002 boats leave.mp4", stars: 4, tags: &["film/harbor", "keep"] },
    Said { path: "Harbor Lights/Footage/B001 rain.mp4", stars: 2, tags: &["film/harbor"] },
    Said { path: "Harbor Lights/Script/harbor-lights draft 4.md", stars: 4, tags: &["film/harbor", "writing"] },
    Said { path: "Field Guide/Plates/fern.png", stars: 5, tags: &["book/plates"] },
    Said { path: "Field Guide/Plates/foxglove.png", stars: 4, tags: &["book/plates"] },
    Said { path: "Field Guide/Plates/oxeye daisy.png", stars: 4, tags: &["book/plates", "poster"] },
    Said { path: "Field Guide/Plates/sweet flag.png", stars: 3, tags: &["book/plates", "again"] },
    Said { path: "Field Guide/Text/1 Ferns.md", stars: 4, tags: &["writing", "book/text"] },
    Said { path: "Field Guide/Text/3 Meadow.md", stars: 0, tags: &["writing", "book/text", "again"] },
    Said { path: "Kiln & Co/Photos/ash bowl.png", stars: 5, tags: &["shop"] },
    Said { path: "Kiln & Co/Photos/blue jug.png", stars: 4, tags: &["shop"] },
    Said { path: "Kiln & Co/Photos/iron vase.png", stars: 3, tags: &["shop", "again"] },
    Said { path: "Music/The Paper Boats/Low Tide/03 Rope and Salt.wav", stars: 5, tags: &["for the film"] },
    Said { path: "Music/The Paper Boats/Low Tide/01 Low Tide.wav", stars: 4, tags: &[] },
    Said { path: "Music/Ida Fenn/Night Garden/02 Moth.wav", stars: 5, tags: &["for the film", "calm"] },
    Said { path: "Music/Ida Fenn/Night Garden/01 Seedlings.wav", stars: 4, tags: &["calm"] },
];

const SCRIPT: &str = "# Harbor Lights\n\nA short film, about nine minutes.\n\n## 1. The quay, before dawn\n\nFog. A row of lamps goes out, one after the other, towards us. MARA (60) carries the last lamp oil of the season.\n\n> **MARA:** They said the new light needs nobody.\n\n## 2. The lighthouse\n\nOTTO polishes the glass although it is clean.\n\n> **OTTO:** Then who will tell it when the fog is only in our heads?\n\n## 3. The boats leave\n\nNo words. The horn, twice. The beam goes over the water and finds the last boat.\n\n---\n\n- [x] Shorten the talk on the stairs\n- [ ] A better last line for Mara\n- [ ] Ask about the horn: can it be heard from the hill?\n";
const FERNS: &str = "---\ntags: [ferns, chapter]\nplates: 6\nstatus: final\n---\n\n# Ferns\n\nFerns are older than flowers. They have no seeds: look for brown dots under the leaves in late summer.\n\n## Where to look\n\nShade, wet stone, the north side of old walls.\n\n## Three to begin with\n\n| Name | Height | When |\n| --- | --- | --- |\n| Lady fern | up to 1 m | May to October |\n| Hart's tongue | 40 cm | all year |\n| Wall rue | 8 cm | all year |\n";
const MEADOW: &str = "---\ntags: [meadow, chapter]\nplates: 4\nstatus: draft\n---\n\n# Meadow\n\nA meadow is made by whoever cuts it, and when.\n\n## Flowers by month\n\nCowslip in April, oxeye daisy in June, knapweed until the first frost.\n\n> Still missing: a map of the three meadows by the river.\n";
const WOOD: &str = "---\ntags: [wood, chapter]\nplates: 5\nstatus: final\n---\n\n# Under the trees\n\nFoxglove likes a gap in the wood, two years after a tree has fallen.\n\n**All parts are poisonous.** Say so on the plate, not only in the text.\n";
const HTML: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <title>Kiln &amp; Co</title>\n  <link rel=\"stylesheet\" href=\"shop.css\">\n</head>\n<body>\n  <header><h1>Kiln &amp; Co</h1><a href=\"#cart\" class=\"cart\">Cart <span id=\"count\">0</span></a></header>\n  <main id=\"shelf\"></main>\n  <script type=\"module\" src=\"cart.js\"></script>\n</body>\n</html>\n";
const CSS: &str = ":root { --clay: #a8724e; --ash: #d9d2c2; --ink: #2b2622; }\nbody { font: 17px/1.5 system-ui; color: var(--ink); background: #faf7f2; margin: 0 auto; max-width: 70rem; }\nheader { display: flex; justify-content: space-between; align-items: baseline; padding: 2rem; }\n#shelf { display: grid; grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr)); gap: 1.5rem; padding: 0 2rem; }\n.card img { width: 100%; border-radius: 6px; }\n.card .price { color: var(--clay); }\n";
const JS: &str = "// The cart lives in this browser only.\nconst cart = new Map(JSON.parse(localStorage.cart ?? \"[]\"));\nconst shelf = document.querySelector(\"#shelf\");\n\nconst save = () => {\n  localStorage.cart = JSON.stringify([...cart]);\n  document.querySelector(\"#count\").textContent = [...cart.values()].reduce((a, b) => a + b, 0);\n};\n\nfor (const p of await (await fetch(\"products.json\")).json()) {\n  const card = document.createElement(\"article\");\n  card.className = \"card\";\n  card.innerHTML = `<img src=\"../Photos/${p.photo}\" alt=\"\"><h2>${p.title}</h2><p class=\"price\">${p.price} €</p>`;\n  card.onclick = () => { cart.set(p.id, (cart.get(p.id) ?? 0) + 1); save(); };\n  shelf.append(card);\n}\nsave();\n";
const PRODUCTS: &str = "[\n  { \"id\": \"ash-bowl\", \"title\": \"Ash bowl\", \"price\": 34, \"photo\": \"ash bowl.png\", \"left\": 7 },\n  { \"id\": \"blue-jug\", \"title\": \"Blue jug\", \"price\": 58, \"photo\": \"blue jug.png\", \"left\": 3 },\n  { \"id\": \"iron-vase\", \"title\": \"Iron vase\", \"price\": 72, \"photo\": \"iron vase.png\", \"left\": 0 },\n  { \"id\": \"moss-cup\", \"title\": \"Moss cup\", \"price\": 19, \"photo\": \"moss cup.png\", \"left\": 24 }\n]\n";

/// Writes all files below `to`, each as old as it says.
pub fn make(to: &Path, now: i64) -> Result<(), String> {
    type Make = Box<dyn FnOnce(&Path) -> Result<(), String> + Send>;
    let mut l: Vec<(String, i64, Make)> = vec![];
    let bytes = |b: Vec<u8>| -> Make { Box::new(move |p| std::fs::write(p, b).map_err(|e| e.to_string())) };
    let text = |s: &str| bytes(s.as_bytes().to_vec());
    let day = |d: i64, h: i64, m: i64| now - now.rem_euclid(DAY) - d * DAY + h * HOUR + m * MINUTE;
    // The film.
    let skies: [([&str; 3], &str, f32); 6] = [
        (["1c2b52", "7a5a86", "f0a070"], "24405f", 0.35),
        (["6fa3cf", "a9cbe0", "f2e4c8"], "2f6b86", 0.0),
        (["0b1230", "1d2c5a", "44507e"], "101d3c", 1.0),
        (["3b3f63", "b0646a", "f6b565"], "2c3f5e", 0.3),
        (["8d9aa5", "b3bcc2", "cfd3d2"], "51646e", 0.1),
        (["141a38", "4a3566", "c46a58"], "1b2747", 0.7),
    ];
    for n in 0..12usize {
        let (sky, sea, night) = skies[n % 6];
        l.push((format!("Harbor Lights/Stills/still-{:02}.png", n + 1), day(26 - 2 * n as i64, 10 + n as i64 % 8, 7 * n as i64 % 60), Box::new(move |p| harbor(40 + n as u64, sky, sea, night).save(p))));
    }
    for (n, (name, s, d)) in [("A001 quay at dawn", 48.2, 21), ("A002 boats leave", 131.5, 21), ("A003 rope close", 17.8, 20), ("A004 lighthouse", 64.0, 20), ("A005 stairs", 92.4, 14), ("B001 rain", 210.7, 9), ("B002 fog over water", 175.3, 9), ("C001 the last lamp", 39.9, 2)].into_iter().enumerate() {
        l.push((format!("Harbor Lights/Footage/{name}.mp4"), day(d, 7 + n as i64, 12), bytes(film(s, if n == 5 { 1920 } else { 3840 }, if n == 5 { 1080 } else { 2160 }, 40_000 + (s * 4_000.0) as usize))));
    }
    l.push(("Harbor Lights/Harbor Lights rough cut.mp4".into(), day(1, 17, 41), bytes(film(548.0, 1920, 1080, 2_600_000))));
    for (n, d) in [(2, 40), (3, 19), (4, 0)] {
        let s = if n == 4 { SCRIPT.to_string() } else { SCRIPT.replace("twice", "once").lines().take(9 + 3 * n).collect::<Vec<_>>().join("\n") + "\n" };
        l.push((format!("Harbor Lights/Script/harbor-lights draft {n}.md"), day(d, 11, 52), bytes(s.into_bytes())));
    }
    l.push(("Harbor Lights/Script/shot list.csv".into(), day(3, 9, 20), text("shot,scene,lens,minutes,done\nA001,1,35,0.8,yes\nA002,3,85,2.2,yes\nA003,3,100,0.3,yes\nA004,2,24,1.1,yes\nA005,2,35,1.5,yes\nB001,1,50,3.5,no\nB002,1,24,2.9,yes\nC001,3,50,0.7,yes\n")));
    let plain = |seconds, kind, seed, title| Sound { seconds, kind, seed, title, artist: "Robin Vale", album: "Harbor Lights", genre: "Field recording", year: "2026", track: "" };
    for (name, s, d) in [("waves", plain(74.0, "waves", 3, "Waves at the quay"), 21), ("horn", plain(15.0, "horn", 4, "Fog horn"), 20), ("steps", plain(12.0, "steps", 5, "Steps on the stairs"), 14), ("harbor mix 2", plain(180.0, "song", 6, "Harbor mix 2"), 0)] {
        l.push((format!("Harbor Lights/Sound/{name}.wav"), day(d, 13, 5), bytes(wav(&s))));
    }
    // The book.
    for (n, (name, leaf, flower, form, d)) in [
        ("fern", "4c7a3a", None, 0, 33), ("lady fern", "6c9440", None, 0, 33), ("foxglove", "5a7c46", Some("b66aa8"), 1, 27), ("oxeye daisy", "5d8c4c", Some("f7f3ea"), 1, 24),
        ("sweet flag", "7f9b3c", None, 2, 17), ("poppy", "6a8a4a", Some("d2452f"), 1, 12), ("wall rue", "3f6b45", None, 0, 6), ("iris", "56794c", Some("6a62b8"), 2, 1),
    ].into_iter().enumerate() {
        l.push((format!("Field Guide/Plates/{name}.png"), day(d, 15, 9 + n as i64), Box::new(move |p| plant(90 + n as u64, leaf, flower, form).save(p))));
    }
    for (name, s, d) in [("1 Ferns", FERNS, 8), ("2 Under the trees", WOOD, 5), ("3 Meadow", MEADOW, 0)] {
        l.push((format!("Field Guide/Text/{name}.md"), day(d, 10, 33), text(s)));
    }
    l.push(("Field Guide/plants.csv".into(), day(8, 16, 2), text("plant,latin,plate,chapter,month\nLady fern,Athyrium filix-femina,yes,1,5\nFoxglove,Digitalis purpurea,yes,2,6\nOxeye daisy,Leucanthemum vulgare,yes,3,6\nSweet flag,Acorus calamus,again,3,6\nPoppy,Papaver rhoeas,yes,3,5\nWall rue,Asplenium ruta-muraria,yes,1,1\nYellow iris,Iris pseudacorus,draft,3,5\n")));
    l.push(("Field Guide/field guide proof.pdf".into(), day(4, 18, 15), bytes(pdf("Field Guide: proof 3", &["24 pages, 8 plates.", "Plate 5 (sweet flag) has to be drawn again.", "The margins are right now."]))));
    // The shop.
    let ash: &'static [f32] = &[0.09, 0.13, 0.2, 0.25];
    for (n, (name, glaze, wall, form, d)) in [
        ("ash bowl", "cfc6b2", "b9c2b8", ash, 30), ("blue jug", "3f6f9e", "d8cdbb", &[0.11, 0.15, 0.17, 0.15, 0.1, 0.085, 0.1][..], 29),
        ("iron vase", "6e4632", "c6c9c4", &[0.08, 0.12, 0.16, 0.14, 0.08, 0.05, 0.05, 0.075][..], 29), ("moss cup", "7c8c4a", "e0d6c4", &[0.08, 0.1, 0.11, 0.115][..], 13), ("white plate", "e9e4da", "8fa0a3", &[0.1, 0.27][..], 7),
    ].into_iter().enumerate() {
        l.push((format!("Kiln & Co/Photos/{name}.png"), day(d, 12, 11 * n as i64), Box::new(move |p| pot(7 + n as u64, glaze, wall, form).save(p))));
    }
    for (name, s, d) in [("index.html", HTML, 11), ("shop.css", CSS, 2), ("cart.js", JS, 0), ("products.json", PRODUCTS, 2)] {
        l.push((format!("Kiln & Co/Shop/{name}"), day(d, 9, 48), text(s)));
    }
    for (n, d) in [(1180, 31), (1181, 24), (1182, 10), (1183, 6), (1184, 1)] {
        l.push((format!("Kiln & Co/Invoices/invoice {n}.pdf"), day(d, 8, 5), bytes(pdf(&format!("Invoice {n}"), &["Kiln & Co, Harbor Street 4", "3 x Ash bowl      102.00", "1 x Blue jug       58.00", "Total            160.00"]))));
    }
    l.push(("Kiln & Co/glazes.csv".into(), day(9, 14, 0), text("glaze,ash,clay,iron,cone\nAsh,60,38,2,10\nBlue,30,62,1.5,9\nIron,40,48,12,10\nMoss,55,40,5,9\n")));
    // Music.
    for (artist, album, genre, year, d, songs) in [
        ("The Paper Boats", "Low Tide", "Folk", "2023", 200, &[("Low Tide", 141.0), ("Harbor Wall", 118.0), ("Rope and Salt", 163.0), ("Home by Lamplight", 97.0)][..]),
        ("Ida Fenn", "Night Garden", "Ambient", "2025", 96, &[("Seedlings", 122.0), ("Moth", 184.0), ("Glasshouse", 109.0)][..]),
        ("Copper Kettle Trio", "Third Shelf", "Jazz", "2021", 300, &[("Kiln Song", 134.0), ("Third Shelf", 152.0)][..]),
    ] {
        for (n, (song, s)) in songs.iter().enumerate() {
            let x = Sound { seconds: *s, kind: "song", seed: song.len() as u64 * 31 + n as u64, title: song, artist, album, genre, year, track: &(n + 1).to_string() };
            l.push((format!("Music/{artist}/{album}/{:02} {song}.wav", n + 1), day(d, 20, n as i64), bytes(wav(&x))));
        }
    }
    // What came lately.
    for (name, d, h, m, make) in [
        ("invoice 1184.pdf", 1, 8, 4, bytes(pdf("Invoice 1184", &["Kiln & Co"]))), ("printer paper samples.pdf", 0, 9, 12, bytes(pdf("Paper samples", &["115 g, 150 g, 170 g"]))),
        ("fonts to try.txt", 3, 21, 30, text("Something with old-style figures for the plates.\nA narrow one for the tables.\n")), ("map of the meadows.png", 0, 13, 55, Box::new(|p: &Path| harbor(77, ["9cc3b0", "bcd8b4", "e6e8c4"], "6fae8a", 0.0).save(p)) as Make),
        ("robin-backup.zip", 5, 23, 0, bytes([b"PK\x05\x06".to_vec(), vec![0; 18]].concat())),
    ] {
        l.push((format!("Downloads/{name}"), day(d, h, m), make));
    }
    l.push(("Notes/ideas.md".into(), day(0, 14, 2), text("# Ideas\n\n- A poster for the film from a plate of the book? [[iris.png]], with the light of [[still-03.png]]\n- Sound of the kiln door for [the horn](../Harbor%20Lights/Sound/horn.wav). Try it slowed down.\n- Shop: show how many are left only below 5.\n\n#ideas\n")));
    l.push(("Notes/to do this week.md".into(), day(0, 8, 40), text("# To do this week\n\n- [x] Send invoice 1184\n- [ ] Draw the sweet flag again, for [[3 Meadow]]\n- [ ] Rough cut: 30 seconds shorter, as in [[harbor-lights draft 4]]\n- [ ] Glaze test: moss at cone 8\n")));
    // The space of the film has pictures of its own.
    let space = "../your-stuff/Base/Spaces/Harbor Lights";
    for (name, seed, sky, sea, night, d) in [
        ("Production plan/first light.png", 44, ["6d8296", "b0a7a4", "f0cfa4"], "3d5a6c", 0.15, 26), ("Production plan/last lamp.png", 45, ["0a1024", "162348", "3a3f70"], "0d1832", 1.0, 26),
        ("Posters/town.png", 46, ["203a6b", "c0687a", "ffb765"], "23395c", 0.5, 6), ("Posters/festival.png", 47, ["05070f", "10183a", "2b2c5c"], "080f22", 1.0, 6),
        ("The old quay.png", 48, ["7fa7c4", "c3d5da", "f3e6cc"], "3f7386", 0.0, 31), ("References/fog.png", 49, ["98a3aa", "b9c0c3", "d3d5d4"], "5f7078", 0.05, 30), ("References/blue hour.png", 50, ["12204a", "38457c", "8a6f92"], "182a4e", 0.8, 30),
    ] {
        l.push((format!("{space}/{name}"), day(d, 11, 20), Box::new(move |p| harbor(seed, sky, sea, night).save(p))));
    }
    for (name, s) in [("Waves at the quay", plain(74.0, "waves", 3, "Waves at the quay")), ("Horn", plain(15.0, "horn", 4, "Fog horn"))] {
        l.push((format!("{space}/Sound archive/{name}.wav"), day(20, 13, 5), bytes(wav(&s))));
    }
    for (name, ..) in &l {
        std::fs::create_dir_all(to.join(name).parent().unwrap()).map_err(|e| e.to_string())?;
    }
    // Painting takes a moment, so everybody helps.
    let work = std::sync::Mutex::new(l.into_iter());
    let wrong = std::sync::Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).min(8) {
            s.spawn(|| loop {
                let Some((name, at, make)) = work.lock().unwrap().next() else { return };
                let p = to.join(&name);
                let r = make(&p).and_then(|_| {
                    let f = std::fs::File::options().write(true).open(&p).map_err(|e| e.to_string())?;
                    date(&f, at.min(now - MINUTE), at.min(now - MINUTE))
                });
                if let Err(e) = r {
                    *wrong.lock().unwrap() = Some(format!("{name}: {e}"));
                }
            });
        }
    });
    wrong.into_inner().unwrap().map_or(Ok(()), Err)
}

/// When something was made, and changed last.
fn date(f: &std::fs::File, made: i64, changed: i64) -> Result<(), String> {
    let at = |t: i64| SystemTime::UNIX_EPOCH + Duration::from_micros(t as u64);
    let times = std::fs::FileTimes::new().set_modified(at(changed));
    #[cfg(windows)]
    let times = std::os::windows::fs::FileTimesExt::set_created(times, at(made));
    #[cfg(not(windows))]
    let _ = made;
    f.set_times(times).map_err(|e| e.to_string())
}

/// Gives a time in the weeks before `now` to what was written a moment ago. A folder is as old as the oldest thing in it,
/// and has changed with the last one.
pub fn age(at: &Path, now: i64) -> Result<(i64, i64), String> {
    let say = |e: std::io::Error| format!("{}: {e}", at.display());
    let (mut first, mut last) = (i64::MAX, 0);
    for e in std::fs::read_dir(at).map_err(say)?.flatten() {
        let (m, p) = (e.metadata().map_err(say)?, e.path());
        let (a, b) = if m.is_dir() {
            age(&p, now)?
        } else {
            let t = m.modified().map_err(say)?.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64);
            let name = p.to_string_lossy().replace('\\', "/");
            let name = name.split_once("/your-stuff/").map_or(name.as_str(), |x| x.1);
            // The logs are written to all the time, the rest was made at some hour of the day.
            let t = if t <= now {
                t
            } else if name.starts_with("tracks/") || name.starts_with("umodex/") {
                now - MINUTE
            } else {
                let mut c = Chance::new(name.bytes().fold(5381, |h: u64, b| h.wrapping_mul(33) ^ b as u64));
                now - now.rem_euclid(DAY) - c.whole(3, 70) * DAY + c.whole(9 * 60, 19 * 60) * MINUTE
            };
            date(&std::fs::File::options().write(true).open(&p).map_err(say)?, t, t).map(|_| (t, t))?
        };
        (first, last) = (first.min(a), last.max(b));
    }
    if last == 0 {
        (first, last) = (now - 40 * DAY, now - 40 * DAY);
    }
    let mut o = std::fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Writing its infos, and opening it although it is a folder.
        o.access_mode(0x100).custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    o.read(true);
    date(&o.open(at).map_err(say)?, first, last)?;
    Ok((first, last))
}
