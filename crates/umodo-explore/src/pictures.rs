//! Small pictures of files, read by threads in the background and kept as textures.

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

enum State {
    Waiting,
    None,
    Here(TextureHandle, u64),
}

type Job = (String, u32);
type Done = (String, u32, Option<ColorImage>, Option<f32>);

/// Only the shape of a picture is asked for.
const SHAPE: u32 = 0;

/// Reads pictures. One for each app is enough.
pub struct Pictures {
    all: HashMap<Job, State>,
    /// How many times as wide as high pictures are, as far as that is known.
    shapes: HashMap<String, Option<f32>>,
    ask: Sender<Job>,
    done: Receiver<Done>,
    frame: u64,
}

impl Default for Pictures {
    fn default() -> Self {
        let (ask, jobs) = channel::<Job>();
        let (say, done) = channel::<Done>();
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..2 {
            let (jobs, say) = (jobs.clone(), say.clone());
            std::thread::spawn(move || {
                loop {
                    let job = { let l = jobs.lock().unwrap(); l.recv() };
                    let Ok((path, size)) = job else { return };
                    let said = if size == SHAPE { let s = shape(&path); (path, size, None, s) } else { let p = read(&path, size); (path, size, p, None) };
                    if say.send(said).is_err() {
                        return;
                    }
                }
            });
        }
        Pictures { all: HashMap::new(), shapes: HashMap::new(), ask, done, frame: 0 }
    }
}

/// Between a file and how its colors are shifted.
const SHIFT: char = '\u{1}';

/// A picture file, a drawdoo or a film, made no larger than `size` in both directions.
pub fn read(path: &str, size: u32) -> Option<ColorImage> {
    if is_film(path) {
        let (f, _) = mediacore::still(path.as_ref(), size)?;
        return Some(ColorImage::from_rgba_premultiplied([f.wide, f.high], &f.rgba));
    }
    if let Some((path, by)) = path.split_once(SHIFT) {
        let mut by = by.split(',').map(|x| x.parse().unwrap_or(1.0));
        let by = std::array::from_fn(|_| by.next().unwrap_or(1.0));
        return read(path, size).map(|i| draw_core::paint::shifted(i, by));
    }
    if path.ends_with(draw_core::file::ENDING) {
        let (w, h, p) = draw_core::raster::of_file(path.as_ref(), size, &|f| load(f, size).map(|i| (i.width(), i.height(), i.into_raw())))?;
        return Some(ColorImage::from_rgba_premultiplied([w as usize, h as usize], &p));
    }
    let img = load(path.as_ref(), size)?;
    Some(ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img))
}

/// How many times as wide as high a picture is, without reading all of it.
fn shape(path: &str) -> Option<f32> {
    let (w, h) = if is_film(path) {
        let (_, (w, h)) = mediacore::still(path.as_ref(), 64)?;
        (w as f32, h as f32)
    } else if path.ends_with(draw_core::file::ENDING) {
        let (w, h, _) = draw_core::raster::of_file(path.as_ref(), 64, &|f| load(f, 64).map(|i| (i.width(), i.height(), i.into_raw())))?;
        (w as f32, h as f32)
    } else {
        let (w, h) = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?;
        (w as f32, h as f32)
    };
    (w > 0.0 && h > 0.0).then(|| w / h)
}

fn load(path: &std::path::Path, size: u32) -> Option<image::RgbaImage> {
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    Some(if img.width().max(img.height()) > size { img.thumbnail(size, size) } else { img }.to_rgba8())
}

/// The endings of files that have a picture of their own.
pub const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "draw"];

fn ending(path: &str) -> String {
    path.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
}

/// Files that have a picture of their own.
pub fn has(path: &str) -> bool {
    PICTURES.contains(&&*ending(path))
}

/// Films that can be played here. Opening one takes longer than a picture, so they only get one where somebody chose them.
pub fn is_film(path: &str) -> bool {
    mediacore::can() && umodo_formats::query::words::kind_of_ext(&ending(path)) == Some("video")
}

impl Pictures {
    /// What the threads have read since the last time.
    fn hear(&mut self, ctx: &Context) {
        while let Ok((p, s, img, shape)) = self.done.try_recv() {
            if s == SHAPE {
                self.shapes.insert(p, shape);
                continue;
            }
            let n = self.frame;
            let state = img.map_or(State::None, |i| State::Here(ctx.load_texture(p.clone(), i, TextureOptions::LINEAR), n));
            self.all.insert((p, s), state);
        }
    }

    /// How many times as wide as high a picture is, as soon as that is known.
    pub fn shape(&mut self, ctx: &Context, path: &str) -> Option<f32> {
        self.hear(ctx);
        match self.shapes.get(path) {
            Some(s) => return *s,
            None => {
                let _ = self.ask.send((path.to_string(), SHAPE));
                self.shapes.insert(path.to_string(), None);
            }
        }
        ctx.request_repaint_after_secs(0.05);
        None
    }

    /// The texture of a picture file, as soon as it is there. `size`: 64, 256, 1024…
    pub fn get(&mut self, ctx: &Context, path: &str, size: f32) -> Option<TextureHandle> {
        let want = [64u32, 160, 320, 800, 2000, 4096].into_iter().find(|s| *s as f32 >= size * ctx.pixels_per_point()).unwrap_or(4096);
        self.hear(ctx);
        self.frame += 1;
        let n = self.frame;
        if self.all.len() > 600 {
            // What hasn't been seen for long goes.
            self.all.retain(|_, s| !matches!(s, State::Here(_, at) if n - *at > 4000));
        }
        let key = (path.to_string(), want);
        match self.all.get_mut(&key) {
            Some(State::Here(t, at)) => {
                *at = n;
                return Some(t.clone());
            }
            Some(State::None) => return None,
            Some(State::Waiting) => {}
            None => {
                let _ = self.ask.send(key.clone());
                self.all.insert(key, State::Waiting);
            }
        }
        ctx.request_repaint_after_secs(0.05);
        // A smaller one will do until then.
        self.all.iter().find_map(|((p, _), s)| if let (true, State::Here(t, _)) = (p == path, s) { Some(t.clone()) } else { None })
    }

    /// One with its colors shifted, as drawdoos have them: hue 0 to 1 (0.5 as it is), saturation and value 0 to 2 (1 as it is).
    pub fn shifted(&mut self, ctx: &Context, path: &str, [h, s, v]: [f64; 3], size: f32) -> Option<TextureHandle> {
        if [h, s, v] == [0.5, 1.0, 1.0] { self.get(ctx, path, size) } else { self.get(ctx, &format!("{path}{SHIFT}{h:.3},{s:.3},{v:.3}"), size) }
    }

    /// The file was changed.
    pub fn forget(&mut self, path: &str) {
        self.all.retain(|k, _| k.0.split(SHIFT).next() != Some(path));
        self.shapes.remove(path);
    }

    /// Whether it can't be shown.
    pub fn is_none(&self, path: &str) -> bool {
        self.all.iter().any(|((p, _), s)| p == path && matches!(s, State::None))
    }
}
