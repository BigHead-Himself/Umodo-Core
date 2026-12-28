//! Pictures from disk, and the icons that the system has for files and programs.

use crate::sys::Sys;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::Path;

pub fn read(p: &Path) -> Option<ColorImage> {
    let i = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok()?.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))
}

/// Not larger than `most` on its longer side.
pub fn thumb(p: &Path, most: u32) -> Option<ColorImage> {
    let i = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let i = if i.width().max(i.height()) > most { i.thumbnail(most, most) } else { i }.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))
}

pub fn is_picture(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico"].contains(&e.to_ascii_lowercase().as_str()))
}

/// Textures by path; what a file looks like, or its icon.
#[derive(Default)]
pub struct Icons {
    all: HashMap<(String, u32), Option<TextureHandle>>,
}

impl Icons {
    pub fn get(&mut self, ctx: &Context, sys: &dyn Sys, path: &str, size: f32) -> Option<TextureHandle> {
        let px = ((size * ctx.pixels_per_point()).ceil() as u32).next_multiple_of(16).max(16);
        self.all
            .entry((path.to_string(), px))
            .or_insert_with(|| {
                let p = Path::new(path);
                let i = if is_picture(p) { thumb(p, px) } else { sys.icon(p, px) }?;
                Some(ctx.load_texture(path, i, TextureOptions::LINEAR))
            })
            .clone()
    }
}
