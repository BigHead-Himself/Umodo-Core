//! Blocks one below the other, tried or done from top to bottom: rules, steps. Each one says in words what it is set to.

use egui::{Id, Ui, pos2};
use metalcore::{Btn, Metal, nest, pop, th, toggle};
use umodo_sdk::node::Block;
use umodo_sdk::parts::kit::StackDid;

/// `what`: how one of them is called, "rule". `paste`: one has been copied. `open`: whether a block shows what is in it, which
/// `body` draws.
pub fn stack(ui: &mut Ui, id: u64, what: &str, all: &[Block], paste: bool, open: impl Fn(usize) -> bool, mut body: impl FnMut(&mut Ui, usize)) -> Vec<StackDid> {
    let key = Id::unique(("stack", id));
    let mut did = vec![];
    let mut held: Option<usize> = ui.data(|d| d.get_temp(key));
    let mut rects = vec![];
    for (n, h) in all.iter().enumerate() {
        metalcore::widgets::nest::set_open(ui, (id, n), open(n));
        let mut b = nest(&h.icon, &h.title).id((id, n)).closed().drag().dim(!h.on).tip("Drag it to change the order");
        if let Some(hue) = h.hue {
            b = b.tint(hue);
        }
        let done = b.show_with(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            if ui.add(Btn::new("").icon("x").small().flat().tip(format!("Take this {what} out"))).clicked() {
                did.push(StackDid::Gone(n));
            }
            let more = ui.add(Btn::new("").icon("ellipsis").small().flat().tip("More"));
            pop::menu(&more, |ui| {
                if pop::menu_item(ui, "copy-plus", "Duplicate", "").clicked() { did.push(StackDid::Twice(n)) }
                if n > 0 && pop::menu_item(ui, "arrow-up", "Move up", "").clicked() { did.push(StackDid::To(n, n - 1)) }
                if n + 1 < all.len() && pop::menu_item(ui, "arrow-down", "Move down", "").clicked() { did.push(StackDid::To(n, n + 1)) }
                if pop::menu_item(ui, "copy", "Copy", "").clicked() { did.push(StackDid::Copy(n)) }
            });
            let mut is = h.on;
            if toggle::switch(ui, &mut is, "").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                did.push(StackDid::On(n, is));
            }
            if !h.right.is_empty() {
                ui.faint(&h.right);
            }
        }, |ui| body(ui, n));
        if done.open != open(n) {
            did.push(StackDid::Open(n, done.open));
        }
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
                did.push(StackDid::To(from, to));
            }
        }
    }
    ui.data_mut(|d| match held {
        Some(h) => { d.insert_temp(key, h); }
        None => { d.remove::<usize>(key); }
    });
    metalcore::row(ui, |ui| {
        if ui.btn("plus", &format!("Add a {what}"), &format!("A new {what} at the end")).clicked() {
            did.push(StackDid::Add);
        }
        if paste && ui.btn("clipboard-paste", "Paste", &format!("The {what} that was copied")).clicked() {
            did.push(StackDid::Paste);
        }
    });
    did
}
