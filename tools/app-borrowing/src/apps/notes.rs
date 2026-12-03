//! Notes: an editor view (`notes.document`) and a read-only rendering
//! (`notes.render`) that other apps embed. Both follow the file on disk: the
//! engine looks at the files in use every 10 ms and draws again when one
//! changed. Notes never writes to disk here (Ctrl+S only counts).

use crate::proto::ViewId;
use crate::runner::{App, ViewCx};
use std::collections::HashMap;
use std::time::{Duration, SystemTime};

pub struct Notes {
    shared: bool,
    docs: HashMap<String, Doc>,
    editors: HashMap<ViewId, (String, String)>,
    saves: u32,
    version: u64,
}

struct Doc {
    text: String,
    mtime: Option<SystemTime>,
    version: u64,
}

impl Notes {
    pub fn new(shared: bool) -> Notes {
        Notes { shared, docs: HashMap::new(), editors: HashMap::new(), saves: 0, version: 0 }
    }

    fn doc(&mut self, path: &str) -> &Doc {
        if !self.docs.contains_key(path) {
            self.version += 1;
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| format!("(could not read {path}: {e})"));
            let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            self.docs.insert(path.to_string(), Doc { text, mtime, version: self.version });
        }
        &self.docs[path]
    }
}

/// Draws Markdown read-only, stopping at the bottom of the view (a box shows what fits).
pub fn render_markdown(ui: &mut egui::Ui, text: &str) -> usize {
    let bottom = ui.max_rect().bottom();
    let mut lines = text.lines().peekable();
    // Front matter is not shown.
    if lines.peek().is_some_and(|l| l.trim() == "---") {
        lines.next();
        for l in lines.by_ref() {
            if l.trim() == "---" {
                break;
            }
        }
    }
    let mut shown = 0;
    let mut code = false;
    for line in lines {
        if ui.cursor().top() > bottom {
            break;
        }
        shown += 1;
        let t = line.trim_end();
        if t.starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            ui.monospace(t);
        } else if let Some(h) = t.strip_prefix("### ") {
            ui.label(egui::RichText::new(h).size(15.0).strong());
        } else if let Some(h) = t.strip_prefix("## ") {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(h).size(18.0).strong().color(egui::Color32::from_rgb(190, 170, 255)));
        } else if let Some(h) = t.strip_prefix("# ") {
            ui.label(egui::RichText::new(h).size(23.0).strong().color(egui::Color32::from_rgb(220, 205, 255)));
        } else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            ui.horizontal_wrapped(|ui| {
                ui.label("  •");
                ui.label(b);
            });
        } else if t.is_empty() {
            ui.add_space(5.0);
        } else if t == "---" {
            ui.separator();
        } else if t.starts_with('|') {
            ui.monospace(t);
        } else {
            ui.label(t);
        }
    }
    shown
}

impl App for Notes {
    fn name(&self) -> String {
        if self.shared { "notes-shared".into() } else { "notes".into() }
    }
    fn kinds(&self) -> Vec<String> {
        vec!["notes.document".into(), "notes.render".into()]
    }
    fn shared_context(&self) -> bool {
        self.shared
    }
    fn tick_every(&self) -> Option<Duration> {
        Some(Duration::from_millis(10))
    }
    fn tick(&mut self) -> bool {
        let mut changed = false;
        for (path, d) in self.docs.iter_mut() {
            let m = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            if m != d.mtime {
                if let Ok(t) = std::fs::read_to_string(path) {
                    self.version += 1;
                    d.text = t;
                    d.mtime = m;
                    d.version = self.version;
                    changed = true;
                }
            }
        }
        changed
    }
    fn gone(&mut self, id: ViewId) {
        self.editors.remove(&id);
    }

    fn view(&mut self, ui: &mut egui::Ui, cx: &mut ViewCx) {
        let rect = ui.max_rect();
        match cx.kind {
            "notes.render" => {
                ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(36, 32, 46));
                let Some(path) = cx.text("path").or_else(|| cx.text("document")) else {
                    ui.label("No note");
                    return;
                };
                let (text, version) = {
                    let d = self.doc(&path);
                    (d.text.clone(), d.version)
                };
                let inner = rect.shrink(8.0);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                child.set_clip_rect(rect);
                let shown = render_markdown(&mut child, &text);
                cx.mark("doc", std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
                cx.mark("version", version);
                cx.mark("lines", shown);
                cx.mark("first", text.lines().find(|l| l.starts_with("# ") || l.starts_with("## ")).unwrap_or("").trim_start_matches('#').trim());
            }
            _ => {
                // The editor: shows the note given by the `document` input (a link) or parameter.
                ui.painter().rect_filled(rect, 0.0, egui::Color32::from_rgb(27, 27, 32));
                let saves = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::S, pressed: true, modifiers, .. } if modifiers.ctrl)));
                if saves {
                    self.saves += 1;
                }
                cx.mark("saves", self.saves);
                let Some(path) = cx.text("document").or_else(|| cx.text("path")) else {
                    ui.centered_and_justified(|ui| ui.label("Pick a note"));
                    return;
                };
                let text = self.doc(&path).text.clone();
                let ed = self.editors.entry(cx.id).or_default();
                if ed.0 != path {
                    *ed = (path.clone(), text);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.strong(std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.add_sized(ui.available_size(), egui::TextEdit::multiline(&mut ed.1).frame(egui::Frame::NONE));
                });
                cx.mark("doc", std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
            }
        }
    }
}
