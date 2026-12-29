//! Pictures from disk, and the icons that the system has for files and programs.

use crate::sys::Sys;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

/// Reads a file as a picture that isn't larger than the number says on its longer side.
pub type Reads = fn(&Path, u32) -> Option<ColorImage>;

/// Files that aren't pictures by themselves but can be shown as one, such as drawings, by the endings of their names.
/// Whoever can read them says so once, at the start.
static MORE: std::sync::OnceLock<(&'static [&'static str], Reads)> = std::sync::OnceLock::new();

pub fn also(endings: &'static [&'static str], read: Reads) {
    let _ = MORE.set((endings, read));
}

fn more(p: &Path) -> Option<Reads> {
    let (l, read) = MORE.get()?;
    let e = p.extension()?.to_str()?;
    l.iter().any(|x| x.eq_ignore_ascii_case(e)).then_some(*read)
}

pub fn read(p: &Path) -> Option<ColorImage> {
    if let Some(f) = more(p) {
        return f(p, 2048);
    }
    let i = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok()?.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))
}

/// Not larger than `most` on its longer side.
pub fn thumb(p: &Path, most: u32) -> Option<ColorImage> {
    if let Some(f) = more(p) {
        return f(p, most);
    }
    let i = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let i = if i.width().max(i.height()) > most { i.thumbnail(most, most) } else { i }.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i))
}

/// Writes a picture as a PNG, with the folders it needs.
pub fn write(p: &Path, i: &ColorImage) -> Result<(), String> {
    if let Some(f) = p.parent() {
        std::fs::create_dir_all(f).map_err(|e| e.to_string())?;
    }
    let l: Vec<u8> = i.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    write_rgba(p, i.size, &l)
}

pub fn write_rgba(p: &Path, [w, h]: [usize; 2], l: &[u8]) -> Result<(), String> {
    image::save_buffer(p, l, w as u32, h as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())
}

/// How large a picture is, without reading all of it.
pub fn size(p: &Path) -> Option<[f32; 2]> {
    if let Some(f) = more(p) {
        return f(p, 1024).map(|i| [i.width() as f32, i.height() as f32]);
    }
    image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.into_dimensions().ok().map(|(w, h)| [w as f32, h as f32])
}

pub fn is_picture(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "webp", "gif", "bmp", "ico"].contains(&e.to_ascii_lowercase().as_str())) || more(p).is_some()
}

type Key = (String, u32);
type Loaded = Arc<Mutex<Vec<(Key, Option<ColorImage>)>>>;

/// What was read from disk already, for all menus and windows.
static KNOWN: LazyLock<Mutex<HashMap<Key, Option<Arc<ColorImage>>>>> = LazyLock::new(Default::default);

/// Textures by path: what a picture shows, or the icon that the system has for a file. They are read by another thread,
/// so that nothing waits for them.
#[derive(Default)]
pub struct Icons {
    all: HashMap<Key, Option<TextureHandle>>,
    asked: HashSet<Key>,
    new: Loaded,
    n: usize,
}

impl Icons {
    /// None while it isn't there yet.
    pub fn get(&mut self, ctx: &Context, sys: &Arc<dyn Sys>, path: &str, size: f32) -> Option<TextureHandle> {
        let px = ((size * ctx.pixels_per_point()).ceil() as u32).next_multiple_of(16).max(16);
        let key = (path.to_string(), px);
        if let Some(t) = self.all.get(&key) {
            return t.clone();
        }
        let known = KNOWN.lock().unwrap().get(&key).cloned();
        if let Some(k) = known {
            let t = k.map(|i| ctx.load_texture(path, i, TextureOptions::LINEAR));
            self.all.insert(key, t.clone());
            return t;
        }
        for (k, i) in std::mem::take(&mut *self.new.lock().unwrap()) {
            let i = i.map(Arc::new);
            KNOWN.lock().unwrap().insert(k.clone(), i.clone());
            self.asked.remove(&k);
            self.all.insert(k.clone(), i.map(|i| ctx.load_texture(&k.0, i, TextureOptions::LINEAR)));
        }
        if let Some(t) = self.all.get(&key) {
            return t.clone();
        }
        if self.asked.insert(key.clone()) {
            self.n += 1;
            let (sys, to, ctx) = (sys.clone(), self.new.clone(), ctx.clone());
            std::thread::spawn(move || {
                let p = Path::new(&key.0);
                let i = if is_picture(p) { thumb(p, px) } else { sys.icon(p, px) };
                to.lock().unwrap().push((key, i));
                ctx.request_repaint();
            });
        }
        None
    }

    pub fn waits(&self) -> bool {
        !self.asked.is_empty()
    }
}
