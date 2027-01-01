//! Value setters: one value, and all it takes to set it, across the whole slot.

use super::draw::line;
use super::number::{Num, Slide};
use super::tip::Tips;
use super::{Btn, button};
use crate::{icons, th};
use egui::emath::Numeric;
use egui::{Rect, Response, Sense, Ui, pos2, vec2};

pub struct Setv<'a> {
    icon: &'a str,
    title: &'a str,
    tip: &'a str,
    mixed: bool,
    copy: bool,
    locked: Option<&'a mut bool>,
    resets: bool,
    /// What the button says that brings the usual value back.
    back: &'a str,
    /// The share of the room that the title gets. A longer one gets more, as long as the control has `needs`.
    share: f32,
    needs: f32,
}

/// What came of a value setter.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Did {
    pub changed: bool,
    /// The value of the active item is to go to the other selected ones.
    pub copied: bool,
    pub rect: Option<Rect>,
}

impl<'a> Setv<'a> {
    pub fn new(icon: &'a str, title: &'a str) -> Setv<'a> {
        Setv { icon, title, tip: "", mixed: false, copy: false, locked: None, resets: false, back: "Back to default", share: 0.4, needs: 86.0 }
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }
    /// Several items are selected, and their values differ.
    pub fn mixed(mut self, m: bool) -> Self {
        self.mixed = m;
        self
    }
    /// It has a button that gives the active item's value to the others.
    pub fn copy(mut self, c: bool) -> Self {
        self.copy = c;
        self
    }
    /// It has a padlock that keeps the value from being changed.
    pub fn lock(mut self, l: &'a mut bool) -> Self {
        self.locked = Some(l);
        self
    }
    /// Its value has a default. The button that brings it back keeps its room while there is nothing to bring back, so that
    /// nothing in the row moves when the value changes, least of all a slider that is being dragged.
    pub fn resets(mut self, r: bool) -> Self {
        self.resets = r;
        self
    }
    pub fn back(mut self, s: &'a str) -> Self {
        self.back = s;
        self
    }
    pub fn share(mut self, s: f32) -> Self {
        self.share = s;
        self
    }

    /// The row, with whatever sets the value. `f` gets the room for it and says whether the value changed; `reset` is None
    /// while the value is the default one, and otherwise brings it back.
    pub fn show(self, ui: &mut Ui, reset: Option<&mut dyn FnMut()>, f: impl FnOnce(&mut Ui, f32) -> bool) -> Did {
        let t = th(ui);
        let mut did = Did::default();
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let all = ui.available_width();
            let small = all < 150.0;
            let b = t.row() + 4.0;
            let extra = [self.resets || reset.is_some(), self.copy, self.locked.is_some()].iter().filter(|x| **x).count() as f32 * b;
            let before = if self.icon.is_empty() { 2.0 } else { 23.0 };
            let share = (all * self.share).min(190.0);
            let long = before + line(ui, self.title, t.font(), t.c.text, 400.0).size().x + 4.0;
            let wide = if small && !self.icon.is_empty() { 20.0 } else { share.max(long.min(all - self.needs - extra - 4.0)) };
            let (r, title) = ui.allocate_exact_size(vec2(wide, t.row()), Sense::hover());
            let mut x = r.min.x + 2.0;
            if !self.icon.is_empty() {
                icons::paint(ui.painter(), pos2(x + 8.0, r.center().y), self.icon, 15.0, t.c.text_2);
                x += 21.0;
            }
            let mut cut = small;
            if !(small && !self.icon.is_empty()) {
                let g = line(ui, self.title, t.font(), t.c.text, r.max.x - x);
                cut = g.elided;
                super::draw::put(ui.painter(), Rect::from_min_max(pos2(x, r.min.y), r.max), g, t.c.text);
            }
            if !self.tip.is_empty() {
                title.tip(if cut { format!("{}: {}", self.title, self.tip) } else { self.tip.to_string() });
            } else if cut {
                title.tip(self.title);
            }
            let room = (ui.available_width() - extra).max(24.0);
            let free = self.locked.as_deref().is_none_or(|l| !*l);
            did.changed = ui.add_enabled_ui(free, |ui| f(ui, room)).inner;
            if self.copy && ui.add(Btn::new("").icon("copy").flat().tip("Copy from the active one")).clicked() {
                did.copied = true;
            }
            if let Some(l) = self.locked {
                button::padlock(ui, l, "Keep it from being changed");
            }
            if let Some(reset) = reset {
                if ui.add(Btn::new("").icon("undo-2").flat().tip(self.back)).clicked() {
                    reset();
                    did.changed = true;
                }
            }
        });
        did.rect = Some(row.response.rect);
        did
    }

    /// A slider with a box for its number.
    pub fn slide<T: Numeric>(self, ui: &mut Ui, v: &mut T, from: f64, to: f64, step: f64, unit: &str, usual: T) -> Did {
        let was = *v;
        let mut back = usual;
        let mut reset = || back = usual;
        let mixed = self.mixed;
        let mut new = *v;
        let changed = was != usual;
        let mut did_reset = false;
        let mut undo = || {
            reset();
            did_reset = true;
        };
        let did = self.resets(true).show(ui, changed.then_some(&mut undo as &mut dyn FnMut()), |ui, room| {
            let mut changed = false;
            let boxed = 58.0f32.min(room);
            if room > 110.0 {
                changed |= ui.add(Slide::new(&mut new, from, to).step(step).long(room - boxed - 4.0)).changed();
            }
            changed | ui.add(Num::new(&mut new).range(from, to).step(step).unit(unit).mixed(mixed).wide(boxed)).changed()
        });
        *v = if did_reset { back } else { new };
        did
    }

    /// A box for a number, without a slider. True: it was changed.
    pub fn number<T: Numeric>(self, ui: &mut Ui, v: &mut T, range: std::ops::RangeInclusive<f64>, step: f64, unit: &str) -> bool {
        let mixed = self.mixed;
        self.show(ui, None, |ui, room| ui.add(Num::new(v).range(*range.start(), *range.end()).step(step).unit(unit).mixed(mixed).wide(room.min(110.0))).changed()).changed
    }

    pub fn switch(self, ui: &mut Ui, v: &mut bool, usual: bool) -> Did {
        let mut new = *v;
        let mut undone = false;
        let mut undo = || undone = true;
        let did = Setv { needs: 40.0, resets: true, ..self }.show(ui, (*v != usual).then_some(&mut undo as &mut dyn FnMut()), |ui, _| super::toggle::switch(ui, &mut new, "").changed());
        *v = if undone { usual } else { new };
        did
    }

    pub fn color(self, ui: &mut Ui, v: &mut egui::Color32, usual: Option<egui::Color32>) -> Did {
        let mut new = *v;
        let mut undone = false;
        let mut undo = || undone = true;
        let differs = usual.is_some_and(|u| u != *v);
        let did = self.resets(usual.is_some()).show(ui, differs.then_some(&mut undo as &mut dyn FnMut()), |ui, _| super::color_button(ui, &mut new, false, "").changed());
        *v = if undone { usual.unwrap() } else { new };
        did
    }

    pub fn choose<T: PartialEq + Clone>(self, ui: &mut Ui, v: &mut T, all: &[(T, &str)], usual: Option<T>) -> Did {
        let mut new = v.clone();
        let mut undone = false;
        let mut undo = || undone = true;
        let differs = usual.as_ref().is_some_and(|u| u != v);
        let values: Vec<T> = all.iter().map(|a| a.0.clone()).collect();
        let did = self.resets(usual.is_some()).show(ui, differs.then_some(&mut undo as &mut dyn FnMut()), |ui, room| super::Drop::new(all.iter().map(|a| a.1)).wide(room.min(220.0)).of(ui, &mut new, &values));
        *v = if undone { usual.unwrap() } else { new };
        did
    }

    pub fn text(self, ui: &mut Ui, v: &mut String, faint: &str) -> Response {
        let mut out = None;
        self.show(ui, None, |ui, room| {
            let r = super::Field::new(v).faint(faint).wide(room).show(ui).response;
            let c = r.changed();
            out = Some(r);
            c
        });
        out.unwrap()
    }
}
