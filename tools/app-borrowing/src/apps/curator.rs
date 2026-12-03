//! Curator: one engine (compositions with a playhead and two effects) and
//! three kinds of view over it: the video as it would look before encoding
//! (`curator.video`, embedded in Ideator's boxes), a timeline
//! (`curator.timeline`, lent as an internal area) and an effects section
//! (`curator.effects`, lent as a panel section). Which composition the
//! timeline and the effects show comes from a link (`composition` input).
//!
//! A frame of video is computed on the processor at the view's pixel size and
//! handed over as a texture: the case where the picture does not stay on the
//! graphics card.

use crate::proto::ViewId;
use crate::runner::{App, ViewCx};
use egui::{Color32, Rect, Sense, Stroke, pos2, vec2};
use std::collections::{BTreeMap, HashMap};

pub struct Curator {
    comps: BTreeMap<String, Comp>,
    videos: HashMap<ViewId, Video>,
    changed: bool,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Comp {
    frames: u32,
    playhead: u32,
    brightness: f32,
    hue: f32,
    clips: Vec<(u32, u32, f32)>,
}

struct Video {
    tex: Option<egui::TextureHandle>,
    key: (String, u32, u32, u32, usize, usize),
}

fn comp(id: &str) -> Comp {
    let base = if id == "B" { 0.55 } else { 0.08 };
    Comp { frames: 600, playhead: 0, brightness: 1.0, hue: base, clips: vec![(0, 220, base), (220, 180, base + 0.2), (400, 200, base + 0.4)] }
}

impl Curator {
    pub fn new() -> Curator {
        Curator { comps: BTreeMap::new(), videos: HashMap::new(), changed: false }
    }
}

fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r.clamp(0.0, 1.0) * 255.0) as u8, (g.clamp(0.0, 1.0) * 255.0) as u8, (b.clamp(0.0, 1.0) * 255.0) as u8]
}

/// One frame of the edited video, as the effects make it look.
fn render_frame(c: &Comp, w: usize, h: usize) -> Vec<u8> {
    let mut px = vec![0u8; w * h * 4];
    let clip_hue = c.clips.iter().find(|(s, l, _)| c.playhead >= *s && c.playhead < s + l).map(|x| x.2).unwrap_or(c.hue);
    let t = c.playhead as f32 / 60.0;
    // A row of colours per frame, then rows are copied with a moving offset: cheap but every frame differs.
    let mut row = vec![0u8; w * 4];
    for x in 0..w {
        let u = x as f32 / w.max(1) as f32;
        let rgb = hsv(clip_hue + u * 0.25, 0.65, (0.55 + 0.35 * (u * 6.0 + t).sin().abs()) * c.brightness.min(2.0) / 1.2);
        row[x * 4..x * 4 + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    let bar = ((c.playhead as usize * 7) % w.max(1), (w / 12).max(2));
    for y in 0..h {
        let line = &mut px[y * w * 4..(y + 1) * w * 4];
        let shift = ((y as f32 / h.max(1) as f32) * 40.0) as usize % w.max(1);
        line[..(w - shift) * 4].copy_from_slice(&row[shift * 4..]);
        line[(w - shift) * 4..].copy_from_slice(&row[..shift * 4]);
        for x in bar.0..(bar.0 + bar.1).min(w) {
            line[x * 4..x * 4 + 3].copy_from_slice(&[245, 245, 245]);
        }
    }
    // The frame number as 10 bits along the top, so a test can read what is shown.
    let cell = (w / 24).max(2);
    for bit in 0..10 {
        let on = (c.playhead >> bit) & 1 == 1;
        for y in 0..cell.min(h) {
            for x in bit * cell..((bit + 1) * cell).min(w) {
                let v = if on { 255 } else { 0 };
                px[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&[v, v, v]);
            }
        }
    }
    px
}

impl App for Curator {
    fn name(&self) -> String {
        "curator".into()
    }
    fn kinds(&self) -> Vec<String> {
        vec!["curator.video".into(), "curator.timeline".into(), "curator.effects".into()]
    }
    fn max_texture_side(&self) -> usize {
        8192
    }
    fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }
    fn gone(&mut self, id: ViewId) {
        self.videos.remove(&id);
    }

    fn view(&mut self, ui: &mut egui::Ui, cx: &mut ViewCx) {
        let rect = ui.max_rect();
        let Some(id) = cx.text("composition").map(|s| s.trim_start_matches("curator:composition/").to_string()) else {
            ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(30, 30, 34));
            ui.centered_and_justified(|ui| ui.label("Link a composition (pickwhip)"));
            cx.mark("composition", "");
            return;
        };
        if let Some(bytes) = cx.restore.take() {
            if let Ok((cid, c)) = postcard::from_bytes::<(String, Comp)>(&bytes) {
                self.comps.insert(cid, c);
                cx.mark("restored", "yes");
            }
        }
        let c = self.comps.entry(id.clone()).or_insert_with(|| comp(&id));
        match cx.kind {
            "curator.video" => {
                let w = ((cx.size[0] * cx.scale).round() as usize).clamp(1, 4096);
                let h = ((cx.size[1] * cx.scale).round() as usize).clamp(1, 4096);
                let key = (id.clone(), c.playhead, c.brightness.to_bits(), c.hue.to_bits(), w, h);
                let v = self.videos.entry(cx.id).or_insert(Video { tex: None, key: (String::new(), 0, 0, 0, 0, 0) });
                if v.key != key || v.tex.is_none() {
                    let image = egui::ColorImage::from_rgba_premultiplied([w, h], &render_frame(c, w, h));
                    match &mut v.tex {
                        Some(t) => t.set(image, egui::TextureOptions::LINEAR),
                        None => v.tex = Some(ui.ctx().load_texture("video", image, egui::TextureOptions::LINEAR)),
                    }
                    v.key = key;
                }
                if let Some(t) = &v.tex {
                    ui.painter().image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                cx.mark("composition", &id);
                cx.mark("frame", c.playhead);
                cx.mark("pixels", format!("{w}x{h}"));
            }
            "curator.timeline" => {
                ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(26, 28, 34));
                let lane = Rect::from_min_max(rect.min + vec2(10.0, 30.0), pos2(rect.right() - 10.0, rect.top() + 80.0));
                ui.painter().text(rect.min + vec2(10.0, 8.0), egui::Align2::LEFT_TOP, format!("Timeline of {id}  frame {}", c.playhead), egui::FontId::proportional(13.0), Color32::from_gray(210));
                let frames = c.frames;
                let x_of = |f: u32| lane.left() + lane.width() * f as f32 / frames as f32;
                for (s, l, hue) in &c.clips {
                    let r = Rect::from_min_max(pos2(x_of(*s) + 1.0, lane.top()), pos2(x_of(s + l) - 1.0, lane.bottom()));
                    let rgb = hsv(*hue, 0.5, 0.7);
                    ui.painter().rect_filled(r, 3.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                }
                let resp = ui.allocate_rect(lane.expand(6.0), Sense::click_and_drag());
                if resp.dragged() || resp.clicked() || resp.drag_started() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let f = (((p.x - lane.left()) / lane.width()).clamp(0.0, 1.0) * (c.frames - 1) as f32).round() as u32;
                        if f != c.playhead {
                            c.playhead = f;
                            self.changed = true;
                        }
                    }
                }
                let x = x_of(c.playhead);
                ui.painter().line_segment([pos2(x, lane.top() - 6.0), pos2(x, lane.bottom() + 6.0)], Stroke::new(2.0, Color32::from_rgb(255, 80, 80)));
                cx.mark("composition", &id);
                cx.mark("playhead", c.playhead);
                // The timeline keeps the composition's state with the borrower's layout.
                cx.state = postcard::to_stdvec(&(id.clone(), c.clone())).ok();
            }
            "curator.effects" => {
                ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(30, 30, 36));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.strong(format!("Effects of {id}"));
                });
                let (mut b, mut h) = (c.brightness, c.hue);
                ui.add(egui::Slider::new(&mut b, 0.0..=2.0).text("Brightness"));
                ui.add(egui::Slider::new(&mut h, 0.0..=1.0).text("Hue"));
                if b != c.brightness || h != c.hue {
                    c.brightness = b;
                    c.hue = h;
                    self.changed = true;
                }
                cx.mark("composition", &id);
                cx.mark("brightness", format!("{:.3}", c.brightness));
            }
            _ => {}
        }
    }
}
