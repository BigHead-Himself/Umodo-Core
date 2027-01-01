//! A place whose input goes to the app as it comes, and drawdoos.

use crate::draw::{Draw, color};
use draw_core::form::{Names, read_object};
use draw_core::geom::{Sample, v};
use draw_core::look::Art;
use draw_core::model::{Ids, Object};
use draw_core::paint::{self, Place};
use draw_core::shape::Geo;
use egui::{Event, Id, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2, vec2};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;
use umodo_host::input::{button, held};
use umodo_sdk::node::{self, Node, What, Words, finite};
use umodo_sdk::{Held, Input};

/// A board as it was drawn last. What is done before the next picture is meant for it as it was there.
pub(crate) struct OnBoard {
    pub id: u64,
    place: Id,
    rect: Rect,
    is: node::Board,
    /// What the app knows to be held there.
    keys: BTreeSet<String>,
    buttons: Vec<PointerButton>,
    held: Held,
    over: bool,
}

/// Whether one of the keys of a board is this one, with exactly what is held.
fn wants(keys: &str, name: &str, m: &Modifiers) -> bool {
    let h = held(m);
    keys.split(' ').any(|k| {
        let mut parts = k.rsplit('+');
        let key = parts.next().unwrap_or("");
        if k == "*" {
            return true;
        }
        let mut is = Held::default();
        for p in parts {
            match p {
                "Ctrl" => is.ctrl = true,
                "Shift" => is.shift = true,
                "Alt" => is.alt = true,
                _ => return false,
            }
        }
        key == name && is == h
    })
}

impl OnBoard {
    /// What was done there since the last picture. What the board takes is gone for everything else. `focus`: the keys are for its part.
    pub fn input(&mut self, ui: &Ui, focus: bool) -> Vec<Input> {
        let ctx = ui.ctx();
        let over = ctx.read_response(self.place).is_some_and(|r| r.contains_pointer());
        let at = |p: Pos2| <[f32; 2]>::from(p - self.rect.min).map(finite);
        let events = ctx.input(|i| i.events.clone());
        let pressed = over && events.iter().any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        if pressed {
            // Whatever was being typed elsewhere is done.
            ctx.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
        }
        let keys = focus && !metalcore::is_writing(ctx);
        let (mut out, mut took) = (vec![], vec![]);
        if over && !self.over && !events.iter().any(|e| matches!(e, Event::PointerMoved(_))) {
            out.extend(ctx.input(|i| i.pointer.latest_pos()).map(|p| Input::Move(at(p))));
        }
        for (n, e) in events.iter().enumerate() {
            match e {
                Event::PointerMoved(p) if over || self.is.grabs || !self.buttons.is_empty() => out.push(Input::Move(at(*p))),
                Event::PointerButton { pos, button: b, pressed, modifiers } => {
                    if *pressed && over {
                        self.buttons.push(*b);
                    } else if !*pressed && self.buttons.contains(b) {
                        self.buttons.retain(|x| x != b);
                    } else {
                        continue;
                    }
                    out.push(Input::Button { at: at(*pos), button: button(*b).into(), down: *pressed, held: held(modifiers) });
                }
                Event::MouseWheel { unit, delta, modifiers, .. } if over && !self.is.lets => {
                    let k = match unit {
                        MouseWheelUnit::Line => 40.0,
                        MouseWheelUnit::Page => 400.0,
                        MouseWheelUnit::Point => 1.0,
                    };
                    out.push(Input::Wheel([finite(delta.x * k), finite(delta.y * k)], held(modifiers)));
                }
                Event::Key { key, pressed, modifiers, .. } if keys => {
                    let name = key.name();
                    if if *pressed { wants(&self.is.keys, name, modifiers) } else { self.keys.contains(name) } {
                        if *pressed { self.keys.insert(name.into()) } else { self.keys.remove(name) };
                        out.push(Input::Key { key: name.into(), down: *pressed, held: held(modifiers) });
                        took.push(n);
                    }
                }
                Event::Text(t) if keys && self.is.text => {
                    out.push(Input::Text(t.clone()));
                    took.push(n);
                }
                Event::Copy | Event::Cut | Event::Paste(_) if keys => {
                    let (key, is) = match e {
                        Event::Copy => ("C", Input::Copy),
                        Event::Cut => ("X", Input::Cut),
                        Event::Paste(s) => ("V", Input::Paste(s.clone())),
                        _ => unreachable!(),
                    };
                    if wants(&self.is.keys, key, &Modifiers::COMMAND) {
                        out.push(is);
                        took.push(n);
                    }
                }
                _ => (),
            }
        }
        if !keys {
            // The keys are for something else now: whatever is held is let go.
            out.extend(std::mem::take(&mut self.keys).into_iter().map(|key| Input::Key { key, down: false, held: Held::default() }));
        }
        let now = if keys { held(&ctx.input(|i| i.modifiers)) } else { Held::default() };
        if now != self.held {
            self.held = now;
            out.push(Input::Held(now));
        }
        if over && !self.is.lets {
            // The wheel belongs to the board.
            let pinch = ctx.input_mut(|i| {
                i.smooth_scroll_delta = Vec2::ZERO;
                if i.modifiers.command { 1.0 } else { i.zoom_delta() }
            });
            if pinch != 1.0 {
                out.push(Input::Pinch(finite(pinch)));
            }
        }
        if !over && self.over && self.buttons.is_empty() {
            out.push(Input::Gone);
        }
        self.over = over || !self.buttons.is_empty() && self.over;
        if !took.is_empty() {
            ctx.input_mut(|i| {
                let mut n = 0;
                i.events.retain(|_| {
                    n += 1;
                    !took.contains(&(n - 1))
                });
            });
        }
        out
    }
}

/// An object that is ready to be drawn.
struct Ready {
    is: Words,
    line: Vec<[f32; 3]>,
    made: Rc<(Object, Geo)>,
    /// The picture that it was drawn in last.
    seen: u64,
}

/// The objects of drawdoos that are in sight.
#[derive(Default)]
pub(crate) struct Drawn(HashMap<u64, Ready>);

impl Drawn {
    fn of(&mut self, id: u64, o: &node::Object, pass: u64) -> Option<Rc<(Object, Geo)>> {
        if let Some(r) = self.0.get_mut(&id).filter(|r| r.is == o.is && r.line == o.line) {
            r.seen = pass;
            return Some(r.made.clone());
        }
        let is = serde_json::from_str(&o.is.0).ok()?;
        let mut is = read_object(&is, "", &mut Names::default(), &mut Ids::default(), 0);
        is.id = o.seed;
        let g = if o.line.is_empty() {
            is.geo(1.0)
        } else {
            let samples: Vec<Sample> = o.line.iter().map(|[x, y, w]| Sample { p: v(*x as f64, *y as f64), w: *w as f64, edge: 0 }).collect();
            Geo { shaft: samples.clone(), head: None, bbox: draw_core::geom::bounds(&samples), samples }
        };
        let made = Rc::new((is, g));
        self.0.insert(id, Ready { is: o.is.clone(), line: o.line.clone(), made: made.clone(), seen: pass });
        Some(made)
    }

    /// What wasn't drawn for a while goes.
    fn tidy(&mut self, pass: u64) {
        if self.0.values().any(|r| r.seen + 600 < pass) {
            self.0.retain(|_, r| r.seen + 300 >= pass);
        }
    }
}

impl Draw<'_> {
    pub(crate) fn board(&mut self, ui: &mut Ui, n: &Node, x: &node::Board) -> Response {
        let r = ui.available_rect_before_wrap();
        let place = ui.interact(r, Id::unique(("board", n.id)), Sense::click_and_drag());
        if !x.lets {
            // It moves by itself, if it does.
            metalcore::pan::mine(ui, r);
        } else if place.contains_pointer() {
            metalcore::pan::leave(ui);
        }
        let same = self.k.before.take().filter(|b| b.id == n.id);
        let new = || OnBoard { id: n.id, place: place.id, rect: r, is: x.clone(), keys: BTreeSet::new(), buttons: vec![], held: Held::default(), over: false };
        let mut b = same.unwrap_or_else(new);
        (b.place, b.rect) = (place.id, r);
        b.is.clone_from(x);
        self.k.board = Some(b);
        let resp = ui.allocate_rect(r, Sense::hover());
        for (i, c) in n.inside.iter().enumerate() {
            let mut ui = ui.new_child(UiBuilder::new().id_salt((n.id, i)).max_rect(r));
            ui.shrink_clip_rect(r);
            self.node(&mut ui, c);
        }
        resp
    }

    pub(crate) fn drawing(&mut self, ui: &mut Ui, n: &Node, x: &node::Drawing) -> Response {
        let all = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(all, Sense::hover());
        let r = x.at.map_or(all, |[a, b, c, d]| Rect::from_min_max(all.min + vec2(a, b), all.min + vec2(c, d)));
        let fine = |x: f64| if x.is_finite() { x } else { 0.0 };
        let c = r.center();
        let zoom = if x.zoom.is_finite() && x.zoom > 0.0 { x.zoom.clamp(1e-4, 1e4) } else { 1.0 };
        let to = Place { at: v(fine(x.middle[0]), fine(x.middle[1])), to: v(c.x as f64, c.y as f64), zoom };
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        if let Some(c) = color(&self.t, &x.ground) {
            p.rect_filled(r, 0.0, c);
        }
        if let Some(c) = color(&self.t, &x.dots) {
            paint::dots(&p, r, &to, c);
        }
        let art = Art::from_word(&x.look);
        let pass = ui.ctx().cumulative_pass_nr();
        for o in &n.inside {
            let What::Object(is) = &o.what else { continue };
            let Some(made) = self.k.objects.of(o.id, is, pass) else { continue };
            let (o, g) = &*made;
            let picture = o.picture.as_ref().and_then(|i| {
                let at = paint::rect(&to, g.bbox);
                if !p.clip_rect().intersects(at) {
                    return None;
                }
                let file = Path::new(&x.folder).join(&i.file).to_string_lossy().to_string();
                self.finds.pictures.borrow_mut().shifted(ui.ctx(), &file, i.hsv, at.width().max(at.height()))
            });
            paint::object_in(&p, &to, o, g, art, picture.map(|t| t.id()));
        }
        self.k.objects.tidy(pass);
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_keys_that_a_board_wants() {
        let (none, ctrl, both) = (Modifiers::NONE, Modifiers { ctrl: true, command: true, ..Default::default() }, Modifiers { ctrl: true, command: true, shift: true, ..Default::default() });
        let keys = "Escape A Ctrl+Z Ctrl+Shift+V";
        assert!(wants(keys, "Escape", &none) && wants(keys, "A", &none) && wants(keys, "Z", &ctrl) && wants(keys, "V", &both));
        assert!(!wants(keys, "A", &ctrl) && !wants(keys, "Z", &none) && !wants(keys, "V", &ctrl) && !wants(keys, "B", &none) && !wants("", "A", &none));
        assert!(wants("*", "B", &both));
    }
}
