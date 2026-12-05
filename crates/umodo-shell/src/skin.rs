//! Research (2026-12-04): the shell's chrome drawn by draw-core from a theme made of drawdoos (a drawing whose
//! shapes are named after the parts they draw: `tab.rest`, `tab.active`, `bar.rest`, `panel.rest`,
//! `ptab.rest`, `ptab.active`, `handle.rest`). Each part is stretched to its rectangle, tinted to the app's
//! hue where the shell gives one, tessellated once per size, state, hue and screen scale, and kept: a frame
//! only copies cached triangles.

use draw_core::mesh::Tex;
use draw_core::shape::Drawing;
use draw_core::tess::{self, Options};
use draw_core::theme::Theme;
use egui::epaint;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default)]
pub struct SkinStats {
    pub hits: u64,
    pub misses: u64,
    /// Time spent making looks (cache misses), in microseconds.
    pub make_us: f64,
    /// Triangles painted.
    pub tris: u64,
    pub cached_bytes: usize,
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct Key {
    part: &'static str,
    state: &'static str,
    w: u32,
    h: u32,
    ppp: u32,
    hue: i32,
}

struct Entry {
    meshes: Vec<epaint::Mesh>,
    _textures: Vec<egui::TextureHandle>,
}

pub struct Skin {
    theme: Theme,
    cache: RefCell<HashMap<Key, Entry>>,
    pub stats: RefCell<SkinStats>,
}

impl Skin {
    pub fn from_drawing(d: &Drawing) -> Skin {
        let (theme, _) = Theme::from_drawing(d);
        Skin { theme, cache: RefCell::new(HashMap::new()), stats: RefCell::new(SkinStats::default()) }
    }

    pub fn load(path: &std::path::Path) -> Option<Skin> {
        let d: Drawing = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        Some(Skin::from_drawing(&d))
    }

    /// Whether the theme draws this part.
    pub fn has(&self, part: &str) -> bool {
        self.theme.parts.contains_key(&format!("{part}.rest"))
    }

    /// Forgets every look (a theme or scale change).
    pub fn clear(&self) {
        self.cache.borrow_mut().clear();
    }

    /// Paints a part in a state over `rect`; false if the theme has no such part (the caller draws its own).
    pub fn paint(&self, ui: &egui::Ui, part: &'static str, state: &'static str, rect: egui::Rect, hue: Option<f32>) -> bool {
        if !self.has(part) || rect.width() < 1.0 || rect.height() < 1.0 {
            return false;
        }
        let ppp = ui.ctx().pixels_per_point();
        let key = Key { part, state, w: (rect.width() * 4.0).round() as u32, h: (rect.height() * 4.0).round() as u32, ppp: (ppp * 100.0).round() as u32, hue: hue.map(|h| h.round() as i32).unwrap_or(-1) };
        let mut cache = self.cache.borrow_mut();
        let mut st = self.stats.borrow_mut();
        if !cache.contains_key(&key) {
            let t = std::time::Instant::now();
            let (w, h) = (key.w as f64 / 4.0, key.h as f64 / 4.0);
            let Some(shape) = self.theme.shape(part, state, [0.0, 0.0, w, h], hue) else { return false };
            let out = tess::tessellate(&shape, &Options { scale: ppp, ..Options::default() });
            let textures: Vec<egui::TextureHandle> = out
                .fields
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let img = egui::ColorImage::from_rgba_premultiplied([f.w as usize, f.h as usize], &f.rgba);
                    ui.ctx().load_texture(format!("skin-{part}-{state}-{}-{}-{i}", key.w, key.h), img, egui::TextureOptions::LINEAR)
                })
                .collect();
            let mut meshes = Vec::with_capacity(out.meshes.len());
            for m in &out.meshes {
                let texture_id = match m.tex {
                    Tex::None => egui::TextureId::default(),
                    Tex::Field(i) => match textures.get(i as usize) {
                        Some(t) => t.id(),
                        None => continue,
                    },
                    Tex::Picture(_) => continue,
                };
                let vertices = m.vertices.iter().map(|v| epaint::Vertex { pos: egui::pos2(v.pos[0], v.pos[1]), uv: egui::pos2(v.uv[0], v.uv[1]), color: egui::Color32::from_rgba_premultiplied(v.color[0], v.color[1], v.color[2], v.color[3]) }).collect();
                st.cached_bytes += m.bytes();
                meshes.push(epaint::Mesh { indices: m.indices.clone(), vertices, texture_id });
            }
            st.misses += 1;
            st.make_us += t.elapsed().as_secs_f64() * 1e6;
            cache.insert(key.clone(), Entry { meshes, _textures: textures });
        } else {
            st.hits += 1;
        }
        let e = &cache[&key];
        let painter = ui.painter();
        for m in &e.meshes {
            let mut m = m.clone();
            m.translate(rect.min.to_vec2());
            st.tris += (m.indices.len() / 3) as u64;
            painter.add(egui::Shape::mesh(m));
        }
        true
    }
}
