//! Menus behind one small interface: a list of items, each with what it does,
//! and a place to show it. The prototype answers with an ordinary egui
//! pop-up. Umodo's menu engine will replace `show` without touching callers.

use crate::shell::Act;
use egui::{Color32, Pos2};
use umodo_layout::WindowId;

#[derive(Clone, Debug, Default)]
pub struct MenuItem {
    pub label: String,
    pub act: Option<Act>,
    pub enabled: bool,
    /// A line above the item.
    pub separator: bool,
    /// A small coloured square before the label.
    pub swatch: Option<Color32>,
    /// A heading groups the items that follow it and cannot be chosen.
    pub heading: bool,
}

impl MenuItem {
    pub fn new(label: impl Into<String>, act: Act) -> Self {
        MenuItem { label: label.into(), act: Some(act), enabled: true, ..Default::default() }
    }

    pub fn heading(label: impl Into<String>) -> Self {
        MenuItem { label: label.into(), heading: true, separator: true, ..Default::default() }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn separated(mut self) -> Self {
        self.separator = true;
        self
    }

    pub fn swatch(mut self, color: Color32) -> Self {
        self.swatch = Some(color);
        self
    }
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub window: WindowId,
    pub pos: Pos2,
    pub items: Vec<MenuItem>,
    /// Set on the frame the menu opens, so the click that opened it does not close it.
    pub fresh: bool,
}

pub enum MenuResult {
    Open,
    Closed,
    Picked(Act),
}

/// Shows the menu and reports what happened to it this frame.
pub fn show(ctx: &egui::Context, menu: &mut Menu) -> MenuResult {
    let mut picked = None;
    let area = egui::Area::new(egui::Id::unique("umodo-menu")).order(egui::Order::Foreground).fixed_pos(menu.pos).constrain(true).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_min_width(170.0);
            for (i, item) in menu.items.iter().enumerate() {
                if item.separator && i > 0 {
                    ui.separator();
                }
                if item.heading {
                    ui.weak(&item.label);
                    continue;
                }
                let clicked = ui
                    .add_enabled_ui(item.enabled, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(color) = item.swatch {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                                ui.painter().rect_filled(rect, 2.0, color);
                            }
                            ui.add(egui::Button::new(&item.label).frame(false)).clicked()
                        })
                        .inner
                    })
                    .inner;
                if clicked {
                    picked = item.act.clone();
                }
            }
        });
    });
    if let Some(act) = picked {
        return MenuResult::Picked(act);
    }
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let clicked_elsewhere = !menu.fresh && ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    menu.fresh = false;
    if escape || clicked_elsewhere { MenuResult::Closed } else { MenuResult::Open }
}
