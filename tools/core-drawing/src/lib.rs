//! Research harness (2026-12-04) for draw-core as a core service. See README.md.

pub mod raster;
pub mod shapes;

/// A picture for the tests: colour bars and rings, premultiplied RGBA.
pub fn test_picture(w: usize, h: usize) -> Vec<u8> {
    let mut v = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let band = (fx * 6.0) as usize;
            let mut c = match band {
                0 => [230, 60, 60],
                1 => [240, 170, 40],
                2 => [240, 230, 60],
                3 => [70, 190, 90],
                4 => [60, 120, 230],
                _ => [150, 80, 210],
            };
            let (dx, dy) = (fx - 0.5, (fy - 0.5) * h as f32 / w as f32);
            let r = (dx * dx + dy * dy).sqrt();
            if (r * 24.0) as i32 % 2 == 0 {
                c = [c[0] / 2 + 100, c[1] / 2 + 100, c[2] / 2 + 100];
            }
            let shade = 0.6 + 0.4 * (1.0 - fy);
            let i = (y * w + x) * 4;
            v[i] = (c[0] as f32 * shade) as u8;
            v[i + 1] = (c[1] as f32 * shade) as u8;
            v[i + 2] = (c[2] as f32 * shade) as u8;
            v[i + 3] = 255;
        }
    }
    v
}

pub fn now_ms() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}
