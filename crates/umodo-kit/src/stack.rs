//! Blocks one below the other, tried or done from top to bottom: rules, steps. Each one says in words what it is set to.

use egui::{Id, Ui, pos2};
use metalcore::{Btn, Metal, nest, pop, th, toggle};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

/// What a block says while it is closed.
#[derive(Default)]
pub struct Head {
    pub icon: String,
    pub title: String,
    /// At its end.
    pub right: String,
    pub hue: Option<f32>,
}

/// `what`: how one of them is called, "rule". `on`: whether it counts. `body`: its values, one per row; true if one has
/// changed. The answer: something has changed.
pub fn stack<T: Clone + Serialize + DeserializeOwned>(ui: &mut Ui, id: &str, l: &mut Vec<T>, what: &str, on: impl Fn(&mut T) -> &mut bool, head: impl Fn(&T) -> Head, mut body: impl FnMut(&mut Ui, usize, &mut T) -> bool, new: impl Fn() -> T) -> bool {
    enum Do {
        Gone(usize),
        Twice(usize),
        To(usize, usize),
        Copy(usize),
    }
    let key = Id::unique(("stack", id));
    let mut change = None;
    let mut changed = false;
    let mut held: Option<usize> = ui.data(|d| d.get_temp(key));
    let mut rects = vec![];
    let many = l.len();
    for (n, x) in l.iter_mut().enumerate() {
        let h = head(x);
        let mut is = *on(x);
        let mut b = nest(&h.icon, &h.title).id((id, n)).closed().drag().dim(!is).tip("Drag it to change the order");
        if let Some(hue) = h.hue {
            b = b.tint(hue);
        }
        let done = b.show_with(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            if ui.add(Btn::new("").icon("x").small().flat().tip(format!("Take this {what} out"))).clicked() {
                change = Some(Do::Gone(n));
            }
            let more = ui.add(Btn::new("").icon("ellipsis").small().flat().tip("More"));
            pop::menu(&more, |ui| {
                if pop::menu_item(ui, "copy-plus", "Duplicate", "").clicked() { change = Some(Do::Twice(n)) }
                if n > 0 && pop::menu_item(ui, "arrow-up", "Move up", "").clicked() { change = Some(Do::To(n, n - 1)) }
                if n + 1 < many && pop::menu_item(ui, "arrow-down", "Move down", "").clicked() { change = Some(Do::To(n, n + 1)) }
                if pop::menu_item(ui, "copy", "Copy", "").clicked() { change = Some(Do::Copy(n)) }
            });
            if toggle::switch(ui, &mut is, "").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                changed = true;
            }
            if !h.right.is_empty() {
                ui.faint(&h.right);
            }
        }, |ui| body(ui, n, x));
        *on(x) = is;
        changed |= done.body == Some(true);
        if done.head.drag_started() {
            held = Some(n);
        }
        rects.push(done.rect);
    }
    // Dragging: a line shows where it would go.
    if let Some(from) = held {
        let at = ui.input(|i| i.pointer.latest_pos());
        let to = at.map_or(from, |p| rects.iter().filter(|r| r.center().y < p.y).count());
        if let (Some(first), Some(last)) = (rects.first(), rects.last()) {
            let y = if to < rects.len() { rects[to].min.y - 2.0 } else { last.max.y + 2.0 };
            ui.painter().line_segment([pos2(first.min.x, y), pos2(first.max.x, y)], egui::Stroke::new(2.0, th(ui).c.accent));
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if !ui.input(|i| i.pointer.primary_down()) {
            held = None;
            let to = if to > from { to - 1 } else { to };
            if to != from {
                change = Some(Do::To(from, to));
            }
        }
    }
    ui.data_mut(|d| match held {
        Some(h) => { d.insert_temp(key, h); }
        None => { d.remove::<usize>(key); }
    });
    let copied = Id::unique(("stack-copied", what));
    match change {
        Some(Do::Gone(n)) => { l.remove(n); }
        Some(Do::Twice(n)) => l.insert(n + 1, l[n].clone()),
        Some(Do::To(a, b)) => { let x = l.remove(a); l.insert(b.min(l.len()), x); }
        Some(Do::Copy(n)) => {
            let v = serde_json::to_value(&l[n]).unwrap_or_default();
            ui.data_mut(|d| d.insert_temp(copied, v.to_string()));
            return changed;
        }
        None => {}
    }
    changed |= change.is_some();
    let paste: Option<T> = ui.data(|d| d.get_temp::<String>(copied)).and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| serde_json::from_value(v).ok());
    metalcore::row(ui, |ui| {
        if ui.btn("plus", &format!("Add a {what}"), &format!("A new {what} at the end")).clicked() {
            l.push(new());
            metalcore::widgets::nest::set_open(ui, (id, l.len() - 1), true);
            changed = true;
        }
        if let Some(x) = paste && ui.btn("clipboard-paste", "Paste", &format!("The {what} that was copied")).clicked() {
            l.push(x);
            changed = true;
        }
    });
    changed
}
