//! Research harness (2026-12-09): media inside draw-core shapes. See README.md.

pub mod flow;
pub mod gpu;
pub mod text;

use draw_core::curve::{self, P};
use draw_core::shape::Shape;
use std::time::Instant;

/// The shape's outline as a polyline (closed shapes), flattened to `tol` units.
pub fn outline(s: &Shape, tol: f64) -> Vec<P> {
    curve::flatten(s, tol, f64::INFINITY, &|_| false).points()
}

/// Median, 95th percentile and maximum of a list of milliseconds.
pub fn stats(v: &[f64]) -> (f64, f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |f: f64| s[((s.len() - 1) as f64 * f).round() as usize];
    (q(0.5), q(0.95), *s.last().unwrap())
}

/// Runs `f` `n` times, returns each run's milliseconds.
pub fn time_n(n: usize, mut f: impl FnMut()) -> Vec<f64> {
    (0..n)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect()
}

pub fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// A frame of a test video, made here (no copyrighted material): moving colour bands, a clock hand and the
/// frame number as a bar code, premultiplied RGBA.
pub fn video_frame(w: usize, h: usize, n: u32) -> Vec<u8> {
    let mut v = vec![0u8; w * h * 4];
    let t = n as f32 / 30.0;
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let band = ((fx + t * 0.1).fract() * 6.0) as usize;
            let c = match band {
                0 => [230.0, 60.0, 60.0],
                1 => [240.0, 170.0, 40.0],
                2 => [240.0, 230.0, 60.0],
                3 => [70.0, 190.0, 90.0],
                4 => [60.0, 120.0, 230.0],
                _ => [150.0, 80.0, 210.0],
            };
            let shade = 0.55 + 0.45 * (1.0 - fy);
            let i = (y * w + x) * 4;
            v[i] = (c[0] * shade) as u8;
            v[i + 1] = (c[1] * shade) as u8;
            v[i + 2] = (c[2] * shade) as u8;
            v[i + 3] = 255;
        }
    }
    // A clock hand from the centre.
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let a = t * 1.2;
    let r = h as f32 * 0.4;
    for k in 0..(r as usize) {
        let px = cx + a.cos() * k as f32;
        let py = cy + a.sin() * k as f32;
        for dy in -3i32..=3 {
            for dx in -3i32..=3 {
                let (xx, yy) = (px as i32 + dx, py as i32 + dy);
                if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                    let i = (yy as usize * w + xx as usize) * 4;
                    v[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
    }
    v
}
