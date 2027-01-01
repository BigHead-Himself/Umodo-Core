//! Keys and the mouse, from an app that catches them itself.

use egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, TouchPhase, pos2, vec2};
use umodo_sdk::{Held, Input};

const BUTTONS: [(&str, PointerButton); 3] = [("left", PointerButton::Primary), ("right", PointerButton::Secondary), ("middle", PointerButton::Middle)];

/// What egui calls it. `None`: a key that it doesn't know.
pub fn event(i: &Input) -> Option<Event> {
    let mods = |h: &Held| Modifiers { alt: h.alt, ctrl: h.ctrl, shift: h.shift, mac_cmd: false, command: h.ctrl };
    Some(match i {
        Input::Move([x, y]) => Event::PointerMoved(pos2(*x, *y)),
        Input::Button { at: [x, y], button, down, held } => Event::PointerButton { pos: pos2(*x, *y), button: BUTTONS.iter().find(|b| b.0 == button)?.1, pressed: *down, modifiers: mods(held) },
        Input::Key { key, down, held } => Event::Key { key: Key::from_name(key)?, physical_key: None, pressed: *down, repeat: false, modifiers: mods(held) },
        Input::Text(t) => Event::Text(t.clone()),
        Input::Wheel([x, y], held) => Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(*x, *y), phase: TouchPhase::Move, source: MouseWheelSource::Unknown, modifiers: mods(held) },
        Input::Gone => Event::PointerGone,
    })
}

/// The other way around.
pub fn input(e: &Event) -> Option<Input> {
    let held = |m: &Modifiers| Held { ctrl: m.ctrl || m.command, shift: m.shift, alt: m.alt };
    Some(match e {
        Event::PointerMoved(p) => Input::Move([p.x, p.y]),
        Event::PointerButton { pos, button, pressed, modifiers } => Input::Button { at: [pos.x, pos.y], button: BUTTONS.iter().find(|b| b.1 == *button)?.0.into(), down: *pressed, held: held(modifiers) },
        Event::Key { key, pressed, modifiers, .. } => Input::Key { key: key.name().into(), down: *pressed, held: held(modifiers) },
        Event::Text(t) => Input::Text(t.clone()),
        Event::MouseWheel { delta, modifiers, .. } => Input::Wheel([delta.x, delta.y], held(modifiers)),
        Event::PointerGone => Input::Gone,
        _ => return None,
    })
}
