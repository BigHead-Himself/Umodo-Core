//! Menus behind one small interface: a list of items, each with what it does,
//! and a place to show it. The prototype answers with a plain pop-up that
//! works with the mouse and with the left hand on the keyboard. Umodo's menu
//! engine will replace this file without touching the callers.
//!
//! Keys while a menu is open: every item has a key of its own, shown at its
//! right; Tab and Shift+Tab (or the arrows) move the mark, Space (or Enter)
//! chooses the marked item, Esc closes the menu.

use crate::shell::Act;
use egui::{Align2, Color32, Key, Modifiers, Pos2, Sense, pos2, vec2};
use umodo_layout::{Leaf, WindowId};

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
    /// The key that chooses the item while the menu is open. Given by `Menu::new`.
    pub key: Option<Key>,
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

    fn choosable(&self) -> bool {
        self.enabled && !self.heading && self.act.is_some()
    }
}

/// The keys of the left hand that can choose a menu item.
const LEFT_HAND: [Key; 20] = [
    Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Q, Key::W, Key::E, Key::R, Key::T, Key::A, Key::S, Key::D, Key::F, Key::G, Key::Z, Key::X, Key::C, Key::V, Key::B,
];

/// Gives the items their keys: a letter of the item's own name where a
/// left-hand one is free, otherwise the next free key of the left hand.
pub fn assign_keys(items: &mut [MenuItem]) {
    let mut used: Vec<Key> = Vec::new();
    for item in items.iter_mut().filter(|i| i.choosable()) {
        let own = item.label.chars().filter_map(|c| Key::from_name(&c.to_ascii_uppercase().to_string())).find(|k| LEFT_HAND.contains(k) && !used.contains(k));
        item.key = own;
        used.extend(own);
    }
    for item in items.iter_mut().filter(|i| i.choosable() && i.key.is_none()) {
        item.key = LEFT_HAND.iter().copied().find(|k| !used.contains(k));
        used.extend(item.key);
    }
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub window: WindowId,
    pub pos: Pos2,
    pub items: Vec<MenuItem>,
    /// Set on the frame the menu opens, so the click that opened it does not close it.
    pub fresh: bool,
    /// The item marked for Space, moved with Tab.
    pub cursor: Option<usize>,
}

impl Menu {
    pub fn new(window: WindowId, pos: Pos2, mut items: Vec<MenuItem>) -> Self {
        assign_keys(&mut items);
        Menu { window, pos, items, fresh: true, cursor: None }
    }

    /// For a menu opened from the keyboard: the first item is marked.
    pub fn with_cursor(mut self) -> Self {
        self.step(1);
        self
    }

    /// The key that chooses the item with this name.
    pub fn key_of(&self, label: &str) -> Option<Key> {
        self.items.iter().find(|i| i.label == label && i.choosable()).and_then(|i| i.key)
    }

    fn step(&mut self, by: isize) {
        let n = self.items.len() as isize;
        let mut at = self.cursor.map(|c| c as isize).unwrap_or(if by > 0 { -1 } else { n });
        for _ in 0..n {
            at = (at + by).rem_euclid(n);
            if self.items[at as usize].choosable() {
                self.cursor = Some(at as usize);
                return;
            }
        }
    }
}

pub enum MenuResult {
    Open,
    Closed,
    Picked(Act),
}

/// Takes the keys meant for an open menu. Called before anything else reads
/// the keys of the frame, so that they reach nothing behind the menu.
pub fn keys(ctx: &egui::Context, menu: &mut Menu) -> MenuResult {
    let mut result = MenuResult::Open;
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            result = MenuResult::Closed;
            return;
        }
        // Without Shift the pattern also matches Shift+Tab, so that one is asked first.
        if i.consume_key(Modifiers::SHIFT, Key::Tab) || i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            menu.step(-1);
        } else if i.consume_key(Modifiers::NONE, Key::Tab) || i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            menu.step(1);
        }
        let chosen = i.consume_key(Modifiers::NONE, Key::Space) || i.consume_key(Modifiers::NONE, Key::Enter);
        if let (true, Some(item)) = (chosen, menu.cursor.and_then(|c| menu.items.get(c))) {
            if let (true, Some(act)) = (item.choosable(), &item.act) {
                result = MenuResult::Picked(act.clone());
                return;
            }
        }
        for item in menu.items.iter().filter(|item| item.choosable()) {
            if let (Some(key), Some(act)) = (item.key, &item.act) {
                if i.consume_key(Modifiers::NONE, key) {
                    result = MenuResult::Picked(act.clone());
                    return;
                }
            }
        }
    });
    result
}

/// Draws the menu and reports what the mouse did to it this frame.
pub fn show(ctx: &egui::Context, menu: &mut Menu) -> MenuResult {
    let mut picked = None;
    let mut hovered = None;
    let cursor = menu.cursor;
    let font = egui::TextStyle::Body.resolve(&ctx.global_style());
    let area = egui::Area::new(egui::Id::unique("umodo-menu")).order(egui::Order::Foreground).fixed_pos(menu.pos).constrain(true).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let text = ui.visuals().text_color();
            let weak = ui.visuals().weak_text_color();
            let width_of = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), text).size().x;
            let widest = menu.items.iter().map(|i| width_of(&i.label) + if i.swatch.is_some() { 16.0 } else { 0.0 }).fold(0.0, f32::max);
            let width = (widest + 56.0).max(190.0);
            for (n, item) in menu.items.iter().enumerate() {
                if item.separator && n > 0 {
                    ui.add_space(3.0);
                    let (line, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
                    ui.painter().rect_filled(line, 0.0, ui.visuals().widgets.noninteractive.bg_stroke.color);
                    ui.add_space(3.0);
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(width, 21.0), if item.choosable() { Sense::click() } else { Sense::hover() });
                if !item.heading {
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, item.choosable(), &item.label));
                }
                if item.heading {
                    ui.painter().text(pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER, &item.label, font.clone(), weak);
                    continue;
                }
                if item.choosable() && (resp.hovered() || cursor == Some(n)) {
                    ui.painter().rect_filled(rect, 3.0, ui.visuals().selection.bg_fill.gamma_multiply(if resp.hovered() { 0.9 } else { 0.6 }));
                }
                if resp.hovered() && item.choosable() {
                    hovered = Some(n);
                }
                let mut x = rect.left() + 8.0;
                if let Some(color) = item.swatch {
                    ui.painter().rect_filled(egui::Rect::from_center_size(pos2(x + 5.0, rect.center().y), vec2(10.0, 10.0)), 2.0, color);
                    x += 16.0;
                }
                let color = if item.choosable() { text } else { weak };
                ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, &item.label, font.clone(), color);
                if let (true, Some(key)) = (item.choosable(), item.key) {
                    ui.painter().text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, key.name(), font.clone(), weak);
                }
                if resp.clicked() {
                    picked = item.act.clone();
                }
            }
        });
    });
    if let Some(act) = picked {
        return MenuResult::Picked(act);
    }
    // The mark follows the mouse, so that the two never point at different items.
    if hovered.is_some() && ctx.input(|i| i.pointer.is_moving()) {
        menu.cursor = hovered;
    }
    let clicked_elsewhere = !menu.fresh && ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    menu.fresh = false;
    if clicked_elsewhere { MenuResult::Closed } else { MenuResult::Open }
}

/// A question with one line to type the answer in.
#[derive(Clone, Debug)]
pub struct Prompt {
    pub window: WindowId,
    pub pos: Pos2,
    pub ask: Ask,
    pub text: String,
    /// The value as it is now, shown faintly until something is typed.
    pub hint: String,
    pub fresh: bool,
}

/// What a prompt asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// The rows a tab bar may take before it scrolls.
    MaxRows(Leaf),
}

impl Ask {
    pub fn label(&self) -> &'static str {
        match self {
            Ask::MaxRows(_) => "Rows before the tab bar scrolls (1 to 8)",
        }
    }
}

pub enum PromptResult {
    Open,
    Closed,
    /// Enter was pressed; the text is in the prompt.
    Done,
}

pub fn prompt(ctx: &egui::Context, p: &mut Prompt) -> PromptResult {
    let mut done = false;
    let area = egui::Area::new(egui::Id::unique("umodo-prompt")).order(egui::Order::Foreground).fixed_pos(p.pos).constrain(true).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.label(p.ask.label());
            let resp = ui.add(egui::TextEdit::singleline(&mut p.text).hint_text(p.hint.as_str()).desired_width(80.0));
            if p.fresh {
                resp.request_focus();
            }
            done = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        });
    });
    if done {
        return PromptResult::Done;
    }
    let escape = ctx.input(|i| i.key_pressed(Key::Escape));
    let clicked_elsewhere = !p.fresh && ctx.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
    p.fresh = false;
    if escape || clicked_elsewhere { PromptResult::Closed } else { PromptResult::Open }
}
