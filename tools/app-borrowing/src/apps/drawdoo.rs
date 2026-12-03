//! Drawdoo as an optional provider: a see-through layer over a host's canvas
//! (`drawdoo.layer`). Strokes are kept in canvas units, so they follow the
//! host's zoom and pan (given as parameters). Each finished stroke goes out
//! on the `stroke` port (a recorder subscribes to it) and into a plain JSON
//! file that any app can read without Drawdoo running.

use crate::proto::Value;
use crate::runner::{App, ViewCx};
use egui::{Color32, Pos2, Sense, Stroke, pos2};

#[derive(Default)]
pub struct Drawdoo {
    strokes: Vec<Vec<[f32; 2]>>,
    current: Option<Vec<[f32; 2]>>,
    loaded: bool,
}

pub fn read_strokes(path: &str) -> Vec<Vec<[f32; 2]>> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

impl App for Drawdoo {
    fn name(&self) -> String {
        "drawdoo".into()
    }
    fn kinds(&self) -> Vec<String> {
        vec!["drawdoo.layer".into()]
    }

    fn view(&mut self, ui: &mut egui::Ui, cx: &mut ViewCx) {
        let rect = ui.max_rect();
        let zoom = cx.num("zoom").unwrap_or(1.0) as f32;
        let pan = [cx.num("pan_x").unwrap_or(0.0) as f32, cx.num("pan_y").unwrap_or(0.0) as f32];
        let file = cx.text("file");
        if !self.loaded {
            self.loaded = true;
            if let Some(f) = &file {
                self.strokes = read_strokes(f);
            }
        }
        let to_screen = |p: [f32; 2]| pos2(rect.left() + (p[0] - pan[0]) * zoom, rect.top() + (p[1] - pan[1]) * zoom);
        let to_canvas = |p: Pos2| [(p.x - rect.left()) / zoom + pan[0], (p.y - rect.top()) / zoom + pan[1]];
        if cx.live {
            // Only while drawing does the layer take the pointer; otherwise input goes to the canvas below.
            let resp = ui.allocate_rect(rect, Sense::drag());
            if resp.drag_started() {
                self.current = Some(Vec::new());
            }
            if let (Some(cur), Some(p)) = (&mut self.current, resp.interact_pointer_pos()) {
                if resp.dragged() || resp.drag_started() {
                    cur.push(to_canvas(p));
                }
            }
            if resp.drag_stopped() {
                if let Some(s) = self.current.take() {
                    if s.len() > 1 {
                        self.strokes.push(s);
                        cx.output("stroke", Value::Num(self.strokes.len() as f64));
                        if let Some(f) = &file {
                            let _ = std::fs::write(f, serde_json::to_string(&self.strokes).unwrap_or_default());
                        }
                    }
                }
            }
        }
        let painter = ui.painter_at(rect);
        for s in self.strokes.iter().chain(self.current.iter()) {
            let pts: Vec<Pos2> = s.iter().map(|p| to_screen(*p)).collect();
            painter.add(egui::Shape::line(pts, Stroke::new(3.0, Color32::from_rgb(255, 90, 90))));
        }
        cx.mark("strokes", self.strokes.len());
        cx.mark("pid", std::process::id());
    }
}
