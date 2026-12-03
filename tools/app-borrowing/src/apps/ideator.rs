//! Ideator's canvas. Its boxes embed views of other apps (a rendered note, a
//! Curator video); a see-through Drawdoo layer can lie over all of them.
//! Ideator draws each box's frame, then the embed, then the selection
//! outline, so the outline lies above the other app's picture.
//!
//! Without the lending app, Ideator draws a fallback: the note's first lines
//! as plain text, a grey poster for a video, the drawdoo strokes read from
//! their file (the data outlives the app).

use crate::proto::{Params, Value, ViewId};
use crate::runner::{App, EmbedMark, ViewCx, embed};
use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use std::collections::HashMap;

#[derive(Default)]
pub struct Ideator {
    canvases: HashMap<ViewId, Canvas>,
    fallback_text: HashMap<String, (Option<std::time::SystemTime>, String)>,
}

#[derive(Default)]
struct Canvas {
    scene: String,
    boxes: Vec<BoxSpec>,
    active: Option<usize>,
    entered: Option<usize>,
}

struct BoxSpec {
    key: String,
    kind: String,
    params: Params,
    item: String,
    title: String,
    /// x, y, width, height in canvas units.
    rect: [f32; 4],
}

fn scene(name: &str, files: &[String], note: Option<String>) -> Vec<BoxSpec> {
    let mut v = Vec::new();
    let notes_box = |i: usize, path: &str, rect: [f32; 4]| BoxSpec {
        key: format!("note-{i}"),
        kind: "notes.render".into(),
        params: vec![("path".into(), Value::Text(path.to_string()))],
        item: path.to_string(),
        title: std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        rect,
    };
    if let Some(n) = name.strip_prefix("notes:") {
        let n: usize = n.parse().unwrap_or(1);
        let cols = (n as f32).sqrt().ceil() as usize;
        for i in 0..n {
            let (cx, cy) = ((i % cols) as f32, (i / cols) as f32);
            let path = files.get(i % files.len().max(1)).cloned().unwrap_or_default();
            v.push(notes_box(i, &path, [40.0 + cx * 360.0, 40.0 + cy * 280.0, 320.0, 240.0]));
        }
    } else if name == "drawdoo" {
        for (i, f) in files.iter().take(2).enumerate() {
            v.push(notes_box(i, f, [40.0 + i as f32 * 520.0, 60.0, 480.0, 320.0]));
        }
    } else if name == "video" {
        for (comp, x) in [("A", 40.0), ("B", 560.0)] {
            v.push(BoxSpec {
                key: format!("video-{comp}"),
                kind: "curator.video".into(),
                params: vec![("composition".into(), Value::Text(comp.into()))],
                item: format!("curator:composition/{comp}"),
                title: format!("Edit {comp} (not encoded)"),
                rect: [x, 40.0, 480.0, 296.0],
            });
        }
        if let Some(p) = note {
            v.push(notes_box(0, &p, [40.0, 380.0, 480.0, 300.0]));
        }
    }
    v
}

impl App for Ideator {
    fn name(&self) -> String {
        "ideator".into()
    }
    fn kinds(&self) -> Vec<String> {
        vec!["ideator.canvas".into()]
    }
    fn gone(&mut self, id: ViewId) {
        self.canvases.remove(&id);
    }

    fn view(&mut self, ui: &mut egui::Ui, cx: &mut ViewCx) {
        let rect = ui.max_rect();
        let zoom = cx.num("zoom").unwrap_or(1.0) as f32;
        let pan = [cx.num("pan_x").unwrap_or(0.0) as f32, cx.num("pan_y").unwrap_or(0.0) as f32];
        let scene_name = cx.text("scene").unwrap_or_default();
        let files = cx.items("files");
        let note = cx.text("note");
        let c = self.canvases.entry(cx.id).or_default();
        if c.scene != scene_name {
            c.scene = scene_name.clone();
            c.boxes = scene(&scene_name, &files, note);
            c.active = None;
            c.entered = None;
        }
        let to_screen = |r: [f32; 4]| Rect::from_min_size(pos2(rect.left() + (r[0] - pan[0]) * zoom, rect.top() + (r[1] - pan[1]) * zoom), vec2(r[2] * zoom, r[3] * zoom));
        let resp = ui.allocate_rect(rect, Sense::click());
        // Input first, so that this very drawing shows its effect (an entered box takes input at once).
        if resp.clicked() || resp.double_clicked() {
            let hit = resp.interact_pointer_pos().and_then(|p| c.boxes.iter().rposition(|b| to_screen(b.rect).contains(p)));
            if resp.double_clicked() {
                c.entered = hit;
            } else if hit != c.entered || hit.is_none() {
                c.entered = None;
            }
            c.active = hit;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            c.entered = None;
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(22, 24, 28));
        // Dots of the grid, every 40 canvas units (fewer when zoomed out).
        let step = 40.0 * zoom * if zoom < 0.5 { 4.0 } else { 1.0 };
        let (ox, oy) = ((-pan[0] * zoom).rem_euclid(step), (-pan[1] * zoom).rem_euclid(step));
        let mut y = rect.top() + oy;
        while y < rect.bottom() {
            let mut x = rect.left() + ox;
            while x < rect.right() {
                painter.circle_filled(pos2(x, y), 1.1, Color32::from_gray(60));
                x += step;
            }
            y += step;
        }
        let mut fallbacks = Vec::new();
        for (i, b) in c.boxes.iter().enumerate() {
            let r = to_screen(b.rect);
            if !r.intersects(rect) {
                continue;
            }
            painter.rect_filled(r, 6.0 * zoom, Color32::from_rgb(44, 46, 54));
            let fs = (12.0 * zoom).clamp(4.0, 64.0);
            painter.text(r.min + vec2(8.0, 4.0) * zoom, egui::Align2::LEFT_TOP, &b.title, FontId::proportional(fs), Color32::from_gray(200));
            let content = Rect::from_min_max(r.min + vec2(4.0, 22.0) * zoom, r.max - vec2(4.0, 4.0) * zoom);
            if !cx.embed_live(&b.key) {
                fallbacks.push(b.key.clone());
                let p = painter.with_clip_rect(content.intersect(rect));
                p.rect_filled(content, 0.0, Color32::from_rgb(52, 52, 58));
                match b.kind.as_str() {
                    "notes.render" => {
                        // Ideator's own plain rendering: the first lines, no styling.
                        let mtime = std::fs::metadata(&b.item).and_then(|m| m.modified()).ok();
                        let entry = self.fallback_text.entry(b.item.clone()).or_insert((None, String::new()));
                        if entry.0 != mtime || entry.1.is_empty() {
                            *entry = (mtime, std::fs::read_to_string(&b.item).unwrap_or_default().lines().filter(|l| !l.trim().is_empty() && !l.starts_with("---")).take(40).collect::<Vec<_>>().join("\n"));
                        }
                        p.text(content.min + vec2(6.0, 6.0) * zoom, egui::Align2::LEFT_TOP, entry.1.as_str(), FontId::monospace((10.0 * zoom).clamp(3.0, 40.0)), Color32::from_gray(150));
                    }
                    _ => {
                        p.text(content.center(), egui::Align2::CENTER_CENTER, format!("{}\n(app not running)", b.title), FontId::proportional(fs), Color32::from_gray(140));
                    }
                }
            }
            embed(&painter.with_clip_rect(content.intersect(rect)), content, EmbedMark { key: b.key.clone(), kind: b.kind.clone(), params: b.params.clone(), zoom, live: c.entered == Some(i) });
            if c.active == Some(i) {
                let color = if c.entered == Some(i) { Color32::from_rgb(120, 220, 160) } else { Color32::from_rgb(240, 160, 60) };
                painter.rect_stroke(r.expand(2.0), 7.0 * zoom, Stroke::new(2.0, color), StrokeKind::Outside);
            }
        }
        // The Drawdoo layer lies over every box.
        if scene_name == "drawdoo" {
            let live = cx.param("drawing") == Some(&Value::Bool(true));
            let params = vec![("zoom".into(), Value::Num(zoom as f64)), ("pan_x".into(), Value::Num(pan[0] as f64)), ("pan_y".into(), Value::Num(pan[1] as f64)), ("file".into(), cx.param("drawdoo_file").cloned().unwrap_or(Value::None))];
            if !cx.embed_live("drawdoo") {
                fallbacks.push("drawdoo".into());
                if let Some(file) = cx.text("drawdoo_file") {
                    for stroke in crate::apps::drawdoo::read_strokes(&file) {
                        let pts: Vec<Pos2> = stroke.iter().map(|p| pos2(rect.left() + (p[0] - pan[0]) * zoom, rect.top() + (p[1] - pan[1]) * zoom)).collect();
                        painter.add(egui::Shape::line(pts, Stroke::new(3.0, Color32::from_rgb(255, 120, 120))));
                    }
                }
            }
            embed(&painter, rect, EmbedMark { key: "drawdoo".into(), kind: "drawdoo.layer".into(), params, zoom: 1.0, live });
        }
        cx.keys = vec!["Escape".into()];
        match c.active {
            Some(i) => cx.output("active", Value::Item(c.boxes[i].item.clone())),
            None => cx.output("active", Value::None),
        }
        cx.mark("active", c.active.map(|i| c.boxes[i].key.clone()).unwrap_or_default());
        cx.mark("entered", c.entered.map(|i| c.boxes[i].key.clone()).unwrap_or_default());
        cx.mark("fallbacks", fallbacks.join(","));
        cx.mark("zoom", zoom);
    }
}
