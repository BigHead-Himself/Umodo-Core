//! Draws a menu with Skia on the processor and writes it to a file (T2).
//! What is tested is the build: Skia's ready-made library is C++ and was
//! linked by another compiler than the one that lowers the glibc floor.

use skia_safe::{Color, EncodedImageFormat, Font, FontMgr, FontStyle, Paint, RRect, Rect, surfaces};
use std::time::Instant;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "/tmp/skia-floor.png".into());
    let t = Instant::now();
    let fonts = FontMgr::new();
    let face = fonts.match_family_style("sans-serif", FontStyle::normal()).or_else(|| fonts.legacy_make_typeface(None, FontStyle::normal()));
    println!("{} font families, {:.1} ms, font: {:?}", fonts.count_families(), ms(t), face.as_ref().map(|f| f.family_name()));
    let mut times = Vec::new();
    let mut picture = None;
    for _ in 0..50 {
        let t = Instant::now();
        let mut surface = surfaces::raster_n32_premul((480, 320)).expect("no surface");
        let canvas = surface.canvas();
        canvas.clear(Color::TRANSPARENT);
        let mut p = Paint::default();
        p.set_anti_alias(true).set_color(Color::from_rgb(28, 26, 40));
        canvas.draw_rrect(RRect::new_rect_xy(Rect::from_xywh(4.0, 4.0, 472.0, 312.0), 14.0, 14.0), &p);
        for i in 0..8 {
            let y = 16.0 + 36.0 * i as f32;
            p.set_color(if i == 2 { Color::from_rgb(138, 99, 255) } else { Color::from_rgb(44, 41, 62) });
            canvas.draw_rrect(RRect::new_rect_xy(Rect::from_xywh(16.0, y, 448.0, 30.0), 7.0, 7.0), &p);
            if let Some(f) = &face {
                p.set_color(Color::from_rgb(236, 233, 245));
                canvas.draw_str(format!("Action {} · é ñ € Ü", i + 1), (28.0, y + 21.0), &Font::from_typeface(f, 16.0), &p);
            }
        }
        picture = Some(surface.image_snapshot());
        times.push(ms(t));
    }
    times.sort_by(f64::total_cmp);
    println!("a menu of 480x320: median {:.2} ms, max {:.2} ms", times[25], times[49]);
    let data = picture.unwrap().encode(None, EncodedImageFormat::PNG, None).expect("no PNG");
    std::fs::write(&out, data.as_bytes()).expect("could not write");
    println!("wrote {out}, {} bytes", data.len());
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
