//! Mock apps: enough behaviour to show that an app can draw and take input
//! through the hand-over, and that it can fail without taking the shell along.

use umodo_sdk::{App, AppLink, ViewInfo};

/// Runs the mock app with the given id until the shell ends it.
pub fn run(app: &str, link: AppLink) {
    umodo_sdk::run(Mock::new(app), app, link);
}

struct Mock {
    app: String,
    text: String,
    count: u32,
    wrap: bool,
    zoom: f32,
    notes: Vec<String>,
    started: std::time::Instant,
}

impl Mock {
    fn new(app: &str) -> Self {
        Mock {
            app: app.to_string(),
            text: "# Notes\nThis text is edited inside the app.\n\n## Hand-over\nThe app draws; the shell shows it.\n\n## Next\nSeparate process.\n".to_string(),
            count: 0,
            wrap: true,
            zoom: 1.0,
            notes: Vec::new(),
            started: std::time::Instant::now(),
        }
    }

    fn fail_buttons(&mut self, ui: &mut egui::Ui) {
        if ui.button("Fail").on_hover_text("The app panics, to show that the shell survives").clicked() {
            panic!("the {} app was asked to fail", self.app);
        }
        if ui.button("Hang 5 s").on_hover_text("The app stops answering for five seconds").clicked() {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    }

    fn document(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("Count: {}", self.count)).clicked() {
                self.count += 1;
                self.notes.push(format!("count={}", self.count));
            }
            ui.checkbox(&mut self.wrap, "Wrap");
            ui.add(egui::Slider::new(&mut self.zoom, 0.5..=2.0).text("Size"));
            self.fail_buttons(ui);
        });
        ui.separator();
        let size = ui.text_style_height(&egui::TextStyle::Body) * self.zoom;
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let edit = egui::TextEdit::multiline(&mut self.text).font(egui::FontId::proportional(size)).frame(egui::Frame::NONE);
            let edit = if self.wrap { edit.desired_width(f32::INFINITY) } else { edit.code_editor() };
            ui.add_sized(ui.available_size(), edit);
        });
    }

    fn outline(&mut self, ui: &mut egui::Ui) {
        ui.weak("Headings of the document");
        for line in self.text.lines().filter(|l| l.starts_with('#')) {
            let level = line.chars().take_while(|c| *c == '#').count();
            ui.horizontal(|ui| {
                ui.add_space(12.0 * (level as f32 - 1.0));
                let _ = ui.selectable_label(false, line.trim_start_matches('#').trim());
            });
        }
    }

    fn timeline(&mut self, ui: &mut egui::Ui) {
        let t = self.started.elapsed().as_secs_f32();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Process {}, running {:.0} s", std::process::id(), t));
            self.fail_buttons(ui);
        });
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        let rows = ["Umodo", "Browser", "Editor", "Terminal", "Away"];
        let row_h = (rect.height() / rows.len() as f32).min(34.0);
        for (r, name) in rows.iter().enumerate() {
            let y = rect.top() + r as f32 * row_h;
            painter.text(egui::pos2(rect.left(), y + row_h / 2.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(12.0), ui.visuals().weak_text_color());
            // Bars that stand in for tracked time; they drift so that the app is seen to be alive.
            for k in 0..6 {
                let phase = (r * 7 + k * 13) as f32;
                let x = rect.left() + 70.0 + ((phase * 37.0 + t * 12.0) % (rect.width() - 70.0).max(1.0));
                let w = 18.0 + (phase * 5.0) % 40.0;
                let bar = egui::Rect::from_min_size(egui::pos2(x, y + 5.0), egui::vec2(w, row_h - 10.0));
                painter.rect_filled(bar, 3.0, egui::ecolor::Hsva::new((0.9 + r as f32 * 0.07) % 1.0, 0.55, 0.75, 1.0));
            }
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
}

impl App for Mock {
    fn view(&mut self, ui: &mut egui::Ui, view: &ViewInfo) {
        if view.section {
            for n in 1..=3 {
                let _ = ui.selectable_label(false, format!("{} {n}", view.title));
            }
            return;
        }
        match view.kind.as_str() {
            "document" => self.document(ui),
            "outline" => self.outline(ui),
            "timeline" => self.timeline(ui),
            other => {
                ui.label(format!("{}: {other}", self.app));
            }
        }
    }

    fn notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }
}
