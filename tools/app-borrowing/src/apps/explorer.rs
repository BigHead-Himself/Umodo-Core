//! Explorer's Contents area, lent to other apps. The borrower configures it
//! (address, filter, which settings are locked or hidden); Explorer owns the
//! selection and the scroll, and publishes the selection on a port.

use crate::proto::{Value, ViewId};
use crate::runner::{App, ViewCx};
use std::collections::HashMap;

#[derive(Default)]
pub struct Explorer {
    lists: HashMap<ViewId, List>,
}

#[derive(Default)]
struct List {
    address: String,
    filter: String,
    entries: Vec<String>,
    selected: Option<usize>,
    scroll: f32,
    set_scroll: Option<f32>,
    saved_once: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    selected: Option<String>,
    scroll: f32,
}

fn read_dir(address: &str, filter: &str) -> Vec<String> {
    let filter = filter.to_lowercase();
    let mut v: Vec<String> = std::fs::read_dir(address)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| filter.is_empty() || n.to_lowercase().ends_with(&filter))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

fn path(address: &str, name: &str) -> String {
    std::path::Path::new(address).join(name).to_string_lossy().to_string()
}

impl App for Explorer {
    fn name(&self) -> String {
        "explorer".into()
    }
    fn kinds(&self) -> Vec<String> {
        vec!["explorer.contents".into()]
    }
    fn gone(&mut self, id: ViewId) {
        self.lists.remove(&id);
    }

    fn view(&mut self, ui: &mut egui::Ui, cx: &mut ViewCx) {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, egui::Color32::from_rgb(30, 33, 38));
        let address = cx.text("address").unwrap_or_else(|| ".".into());
        let filter = cx.text("filter").unwrap_or_default();
        let locked = cx.items("locked");
        let hidden = cx.items("hidden");
        let l = self.lists.entry(cx.id).or_default();
        if l.address != address || l.filter != filter {
            l.address = address.clone();
            l.filter = filter.clone();
            l.entries = read_dir(&address, &filter);
            l.selected = None;
        }
        if let Some(bytes) = cx.restore.take() {
            if let Ok(s) = postcard::from_bytes::<Saved>(&bytes) {
                l.selected = s.selected.and_then(|n| l.entries.iter().position(|e| *e == n));
                l.set_scroll = Some(s.scroll);
                cx.mark("restored", "yes");
            }
        }
        let before = (l.selected, l.scroll);
        ui.add_space(4.0);
        if !hidden.iter().any(|h| h == "address") {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                if locked.iter().any(|h| h == "address") {
                    ui.label(egui::RichText::new("locked").small().color(egui::Color32::from_rgb(230, 180, 90)));
                }
                ui.monospace(&address);
            });
            ui.separator();
        }
        if !hidden.iter().any(|h| h == "view") {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                let _ = ui.selectable_label(true, "List");
                let _ = ui.selectable_label(false, "Tiles");
            });
        }
        let n = l.entries.len();
        if cx.focused && n > 0 {
            let (down, up, enter) = ui.input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::Enter)));
            if down {
                l.selected = Some(l.selected.map_or(0, |s| (s + 1).min(n - 1)));
            }
            if up {
                l.selected = Some(l.selected.map_or(0, |s| s.saturating_sub(1)));
            }
            if enter {
                if let Some(s) = l.selected {
                    cx.output("activated", Value::Item(path(&l.address, &l.entries[s])));
                }
            }
        }
        // The keys Explorer handles here; every other key goes to the borrower at once.
        cx.keys = vec!["ArrowUp".into(), "ArrowDown".into(), "Enter".into()];
        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
        let mut area = egui::ScrollArea::vertical().auto_shrink(false);
        if let Some(s) = l.set_scroll.take() {
            area = area.vertical_scroll_offset(s);
        }
        let mut clicked = None;
        let mut activated = None;
        let selected = l.selected;
        let entries = &l.entries;
        let shown = area.show_rows(ui, row_h, n, |ui, range| {
            for i in range {
                let r = ui.selectable_label(selected == Some(i), &entries[i]);
                if r.clicked() {
                    clicked = Some(i);
                }
                if r.double_clicked() {
                    activated = Some(i);
                }
            }
        });
        l.scroll = shown.state.clamped_offset().y;
        if let Some(i) = clicked {
            l.selected = Some(i);
        }
        if let Some(i) = activated {
            cx.output("activated", Value::Item(path(&l.address, &l.entries[i])));
        }
        if let Some(s) = l.selected {
            cx.output("selection", Value::Item(path(&l.address, &l.entries[s])));
            cx.mark("selection", &l.entries[s]);
        }
        cx.mark("count", n);
        cx.mark("address", &l.address);
        if (l.selected, l.scroll) != before || !l.saved_once {
            l.saved_once = true;
            let s = Saved { selected: l.selected.map(|s| l.entries[s].clone()), scroll: l.scroll };
            cx.state = postcard::to_stdvec(&s).ok();
        }
    }
}
