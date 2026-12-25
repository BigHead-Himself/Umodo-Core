//! A key held and the mouse dragged, or the wheel turned: is it a gesture, or ordinary input? No system calls in here,
//! so that the Linux helper, a Windows hook and Umodo's own windows can share it, and so that it can be tested anywhere.
//!
//! Two keys start a gesture: the one left of 1, and Esc. Both are bound by their place on the keyboard (evdev codes and
//! scan codes are the same number for them: 41 and 1), not by what is printed on them.
//!
//! The key is held back until it is clear what it is for:
//! - a button goes down and the mouse moves `STILL` pixels: a gesture. Neither the key nor the button is passed on;
//! - the wheel turns while Esc is held: a gesture;
//! - another key goes down (fast typing): the key is typed before it;
//! - the button comes up again without a drag: an ordinary click, and the key is typed before it;
//! - the key is let go within `QUICK` seconds: it is typed then;
//! - it is let go later, with nothing done: nothing. The user has changed their mind.

pub const GRAVE: u16 = 41;
pub const ESC: u16 = 1;
/// Longer than people hold a key when typing.
pub const QUICK: f64 = 0.3;
/// The mouse may tremble this far during a click, in pixels.
pub const STILL: i32 = 4;

const CTRL: [u16; 2] = [29, 97];
const SHIFT: [u16; 2] = [42, 54];
const ALT: [u16; 2] = [56, 100];
const OS: [u16; 2] = [125, 126];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Other(u16),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum In {
    /// 1 down, 0 up, 2 repeated.
    Key(u16, i32),
    Button(Button, bool),
    Move(i32, i32),
    Wheel(i32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    /// Goes on to the desktop.
    Pass(In),
    /// `new`: Alt was held, for a new stak or a new idek folder.
    Drag { key: u16, button: Button, new: bool },
    /// How far, on one axis: right minus down. Below zero jumps, above zero dives.
    By(i32),
    /// The button was let go.
    End,
    /// Esc and the wheel: up slides to the page, down to the canvas.
    Slide(i32),
    /// Alt went on to the desktop, and alone it would open a menu bar when it is let go. A key that does nothing,
    /// pressed in between, prevents that.
    Mask,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold {
    Waiting,
    /// It was typed after all, and only its release is still to come.
    Typed,
    /// A gesture has used it.
    Used,
}

#[derive(Default)]
pub struct Holding {
    key: Option<(u16, f64, Hold)>,
    /// The button that is held back or drags, how far it has gone, and whether it is a drag yet.
    drag: Option<(Button, i32, i32, bool)>,
    mods: Vec<u16>,
    /// Buttons that are down on the desktop.
    passed: Vec<Button>,
}

impl Holding {
    fn is_mod(k: u16) -> bool {
        CTRL.contains(&k) || SHIFT.contains(&k) || ALT.contains(&k) || OS.contains(&k)
    }

    fn alt(&self) -> bool {
        self.mods.iter().any(|m| ALT.contains(m))
    }

    /// It was ordinary input after all: the key that was held back goes on, and so does a button that was held back
    /// with it. Both stay down until the user lets go.
    fn give(&mut self, out: &mut Vec<Out>) {
        if let Some((k, _, state @ Hold::Waiting)) = &mut self.key {
            *state = Hold::Typed;
            out.push(Out::Pass(In::Key(*k, 1)));
            if let Some((b, _, _, false)) = self.drag {
                self.drag = None;
                self.passed.push(b);
                out.push(Out::Pass(In::Button(b, true)));
            }
        }
    }

    /// A button went down so soon after the key that the desktop has already got it. It stays an ordinary button: no
    /// gesture, and the key isn't typed either.
    pub fn leaked(&mut self, b: Button) {
        if let Some(h) = &mut self.key
            && h.2 == Hold::Waiting
        {
            h.2 = Hold::Used;
        }
        self.passed.push(b);
    }

    /// Whether the mouse has to be kept from the desktop right now.
    pub fn holds_mouse(&self) -> bool {
        self.drag.is_some() || matches!(self.key, Some((_, _, Hold::Waiting | Hold::Used)))
    }

    /// `now` in seconds. What comes out is in the order in which it has to happen.
    pub fn step(&mut self, input: In, now: f64) -> Vec<Out> {
        let mut out = vec![];
        match input {
            In::Key(k, v) => {
                if Self::is_mod(k) {
                    self.mods.retain(|m| *m != k);
                    if v != 0 {
                        self.mods.push(k);
                    }
                    // Alt may come before or after the key. Any other modifier makes it a key again: Shift+` is ~.
                    if v == 1 && !ALT.contains(&k) {
                        self.give(&mut out);
                    }
                    out.push(Out::Pass(input));
                    return out;
                }
                if k == GRAVE || k == ESC {
                    let mine = self.key.is_some_and(|h| h.0 == k);
                    match v {
                        1 if self.key.is_none() && self.passed.is_empty() && self.mods.iter().all(|m| ALT.contains(m)) => {
                            self.key = Some((k, now, Hold::Waiting));
                            return out;
                        }
                        0 if mine => {
                            let (_, since, state) = self.key.take().unwrap();
                            match state {
                                Hold::Typed => out.push(Out::Pass(input)),
                                Hold::Waiting if now - since <= QUICK && self.drag.is_none() => {
                                    out.push(Out::Pass(In::Key(k, 1)));
                                    out.push(Out::Pass(input));
                                }
                                // Too late, or a drag is going on: that ends when the button comes up.
                                _ => {}
                            }
                            return out;
                        }
                        2 if mine && self.key.is_some_and(|h| h.2 != Hold::Typed) => return out,
                        _ => {}
                    }
                }
                if v == 1 {
                    self.give(&mut out);
                }
                out.push(Out::Pass(input));
            }
            In::Button(b, true) => {
                if matches!(self.key, Some((_, _, Hold::Waiting | Hold::Used))) && self.drag.is_none() && self.passed.is_empty() && matches!(b, Button::Left | Button::Right) {
                    self.drag = Some((b, 0, 0, false));
                } else if self.drag.is_none() {
                    self.give(&mut out);
                    self.passed.push(b);
                    out.push(Out::Pass(input));
                }
            }
            In::Button(b, false) => match self.drag {
                Some((held, _, _, dragging)) if held == b => {
                    self.drag = None;
                    if dragging {
                        out.push(Out::End);
                    } else if let Some((_, since, state @ (Hold::Waiting | Hold::Used))) = &mut self.key
                        && (*state == Hold::Used || now - *since > QUICK)
                    {
                        // Held on purpose, and then no drag came of it.
                        *state = Hold::Used;
                    } else {
                        // Only a click, right after the key: both are ordinary.
                        self.give(&mut out);
                        out.push(Out::Pass(In::Button(b, true)));
                        out.push(Out::Pass(input));
                    }
                }
                _ => {
                    if self.passed.contains(&b) {
                        self.passed.retain(|p| *p != b);
                        out.push(Out::Pass(input));
                    }
                }
            },
            In::Move(x, y) => {
                // The pointer moves on in any case.
                out.push(Out::Pass(input));
                if let Some((b, dx, dy, dragging)) = &mut self.drag {
                    *dx += x;
                    *dy += y;
                    let (b, dx, dy) = (*b, *dx, *dy);
                    if !*dragging && dx * dx + dy * dy > STILL * STILL {
                        *dragging = true;
                        let new = self.alt();
                        let key = self.key.as_mut().map_or(GRAVE, |h| {
                            h.2 = Hold::Used;
                            h.0
                        });
                        out.push(Out::Drag { key, button: b, new });
                        if new {
                            out.push(Out::Mask);
                        }
                    }
                    if self.drag.is_some_and(|d| d.3) {
                        out.push(Out::By(dx - dy));
                    }
                }
            }
            In::Wheel(n) => {
                match &mut self.key {
                    Some((ESC, _, state @ (Hold::Waiting | Hold::Used))) if self.drag.is_none() => {
                        *state = Hold::Used;
                        out.push(Out::Slide(n));
                    }
                    _ if self.drag.is_some() => {}
                    _ => out.push(Out::Pass(input)),
                };
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Button::{Left, Right};

    const A: u16 = 30;
    const LALT: u16 = 56;

    /// Runs steps, 40 ms apart unless a time is given, and gives back what comes out.
    fn run(steps: &[In]) -> Vec<Out> {
        let mut h = Holding::default();
        steps.iter().enumerate().flat_map(|(n, s)| h.step(*s, n as f64 * 0.04)).collect()
    }

    fn typed(out: &[Out]) -> Vec<(u16, i32)> {
        out.iter().filter_map(|o| if let Out::Pass(In::Key(k, v)) = o { Some((*k, *v)) } else { None }).collect()
    }

    #[test]
    fn all_eight_drags() {
        for key in [GRAVE, ESC] {
            for button in [Left, Right] {
                for alt in [None, Some(true), Some(false)] {
                    let mut steps = vec![In::Key(key, 1)];
                    match alt {
                        Some(true) => steps.insert(0, In::Key(LALT, 1)),
                        Some(false) => steps.push(In::Key(LALT, 1)),
                        None => {}
                    }
                    steps.extend([In::Button(button, true), In::Move(-3, 0), In::Move(-20, 2), In::Move(-30, 10), In::Button(button, false), In::Key(key, 0)]);
                    if alt.is_some() {
                        steps.push(In::Key(LALT, 0));
                    }
                    let out = run(&steps);
                    assert!(out.contains(&Out::Drag { key, button, new: alt.is_some() }), "{out:?}");
                    assert_eq!(out.iter().filter(|o| matches!(o, Out::By(_))).last(), Some(&Out::By(-53 - 12)));
                    assert_eq!(out.iter().filter(|o| **o == Out::End).count(), 1);
                    assert_eq!(out.contains(&Out::Mask), alt.is_some());
                    assert!(!out.iter().any(|o| matches!(o, Out::Pass(In::Button(..)))), "no button reaches the window below");
                    assert!(typed(&out).iter().all(|(k, _)| *k == LALT), "the key isn't typed: {out:?}");
                }
            }
        }
    }

    #[test]
    fn typed_when_let_go_soon_and_not_when_let_go_late() {
        for key in [GRAVE, ESC] {
            let mut h = Holding::default();
            assert_eq!(h.step(In::Key(key, 1), 0.0), []);
            assert_eq!(h.step(In::Key(key, 0), 0.12), [Out::Pass(In::Key(key, 1)), Out::Pass(In::Key(key, 0))]);
            assert_eq!(h.step(In::Key(key, 1), 1.0), []);
            assert_eq!(h.step(In::Key(key, 2), 1.5), []);
            assert_eq!(h.step(In::Key(key, 0), 1.6), []);
        }
    }

    #[test]
    fn fast_typing_keeps_its_order() {
        let out = run(&[In::Key(GRAVE, 1), In::Key(A, 1), In::Key(GRAVE, 0), In::Key(A, 0)]);
        assert_eq!(typed(&out), [(GRAVE, 1), (A, 1), (GRAVE, 0), (A, 0)]);
    }

    #[test]
    fn a_click_right_after_the_key_is_a_click() {
        let out = run(&[In::Key(GRAVE, 1), In::Button(Left, true), In::Move(1, 1), In::Button(Left, false), In::Key(GRAVE, 0)]);
        assert_eq!(out, [Out::Pass(In::Move(1, 1)), Out::Pass(In::Key(GRAVE, 1)), Out::Pass(In::Button(Left, true)), Out::Pass(In::Button(Left, false)), Out::Pass(In::Key(GRAVE, 0))]);
    }

    #[test]
    fn a_button_that_the_desktop_already_has_stays_ordinary() {
        let mut h = Holding::default();
        assert_eq!(h.step(In::Key(GRAVE, 1), 0.0), []);
        h.leaked(Left);
        assert_eq!(h.step(In::Move(50, 0), 0.1), [Out::Pass(In::Move(50, 0))]);
        assert_eq!(h.step(In::Button(Left, false), 0.2), [Out::Pass(In::Button(Left, false))]);
        // With the key still held, the next drag is a gesture again.
        assert!(h.holds_mouse());
        assert_eq!(h.step(In::Button(Left, true), 0.3), []);
        assert_eq!(h.step(In::Move(50, 0), 0.4)[1], Out::Drag { key: GRAVE, button: Left, new: false });
        assert_eq!(h.step(In::Key(GRAVE, 0), 0.5), []);
        assert_eq!(h.step(In::Button(Left, false), 0.6), [Out::End]);
        // And afterwards the key and a click right after it are ordinary, as ever.
        let out: Vec<Out> = [In::Key(GRAVE, 1), In::Button(Left, true), In::Button(Left, false), In::Key(GRAVE, 0)].into_iter().enumerate().flat_map(|(n, i)| h.step(i, 1.0 + n as f64 * 0.05)).collect();
        assert_eq!(out, [Out::Pass(In::Key(GRAVE, 1)), Out::Pass(In::Button(Left, true)), Out::Pass(In::Button(Left, false)), Out::Pass(In::Key(GRAVE, 0))]);
    }

    #[test]
    fn a_late_click_without_a_drag_does_nothing() {
        let mut h = Holding::default();
        let mut out = h.step(In::Key(ESC, 1), 0.0);
        out.extend(h.step(In::Button(Left, true), 0.6));
        out.extend(h.step(In::Button(Left, false), 0.7));
        out.extend(h.step(In::Key(ESC, 0), 0.8));
        assert_eq!(out, []);
    }

    #[test]
    fn shift_and_ctrl_with_the_key_are_as_ever() {
        for m in [42, 29, 125] {
            let out = run(&[In::Key(m, 1), In::Key(GRAVE, 1), In::Key(GRAVE, 0), In::Key(m, 0)]);
            assert_eq!(typed(&out), [(m, 1), (GRAVE, 1), (GRAVE, 0), (m, 0)]);
        }
    }

    #[test]
    fn alt_and_the_key_pressed_quickly_still_reach_the_desktop() {
        let out = run(&[In::Key(LALT, 1), In::Key(ESC, 1), In::Key(ESC, 0), In::Key(LALT, 0)]);
        assert_eq!(typed(&out), [(LALT, 1), (ESC, 1), (ESC, 0), (LALT, 0)]);
    }

    #[test]
    fn the_key_can_be_let_go_during_the_drag_and_several_drags_can_follow() {
        let mut h = Holding::default();
        let mut out = vec![];
        for (n, s) in [In::Key(GRAVE, 1), In::Button(Left, true), In::Move(9, 0), In::Button(Left, false), In::Button(Right, true), In::Move(0, 9), In::Key(GRAVE, 0), In::Move(0, 9), In::Button(Right, false), In::Button(Left, true), In::Button(Left, false)].into_iter().enumerate() {
            out.extend(h.step(s, n as f64 * 0.1));
        }
        assert_eq!(out.iter().filter(|o| matches!(o, Out::Drag { .. })).count(), 2);
        assert_eq!(out.iter().filter(|o| matches!(o, Out::By(_))).last(), Some(&Out::By(-18)));
        assert_eq!(out.iter().filter(|o| **o == Out::End).count(), 2);
        assert_eq!(typed(&out), []);
        assert_eq!(out[out.len() - 2..], [Out::Pass(In::Button(Left, true)), Out::Pass(In::Button(Left, false))], "the last click is ordinary again");
    }

    #[test]
    fn esc_and_the_wheel_slide() {
        let out = run(&[In::Key(ESC, 1), In::Wheel(1), In::Wheel(-1), In::Key(ESC, 0), In::Wheel(1)]);
        assert_eq!(out, [Out::Slide(1), Out::Slide(-1), Out::Pass(In::Wheel(1))]);
        // The other key isn't used with the wheel, which then scrolls as ever.
        let out = run(&[In::Key(GRAVE, 1), In::Wheel(1), In::Key(GRAVE, 0)]);
        assert_eq!(out, [Out::Pass(In::Wheel(1)), Out::Pass(In::Key(GRAVE, 1)), Out::Pass(In::Key(GRAVE, 0))]);
    }

    /// Whatever comes: what goes down on the desktop comes up again, in turn.
    #[test]
    fn random_input_leaves_nothing_pressed() {
        let mut seed = 12345u64;
        let mut next = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        let keys = [GRAVE, ESC, A, LALT, 42, 29];
        for _ in 0..2000 {
            let mut h = Holding::default();
            let (mut down, mut pressed): (Vec<u16>, Vec<Button>) = (vec![], vec![]);
            let (mut on_keys, mut on_buttons): (Vec<u16>, Vec<Button>) = (vec![], vec![]);
            let mut log = vec![];
            let mut now = 0.0;
            let mut feed = |h: &mut Holding, i: In, now: f64| {
                for o in h.step(i, now) {
                    match o {
                        Out::Pass(In::Key(k, 1)) => {
                            assert!(!on_keys.contains(&k), "{k} went down twice");
                            on_keys.push(k);
                        }
                        Out::Pass(In::Key(k, 0)) => {
                            assert!(on_keys.contains(&k), "{k} came up without going down");
                            on_keys.retain(|x| *x != k);
                        }
                        Out::Pass(In::Button(b, true)) => {
                            assert!(!on_buttons.contains(&b));
                            on_buttons.push(b);
                        }
                        Out::Pass(In::Button(b, false)) => {
                            assert!(on_buttons.contains(&b));
                            on_buttons.retain(|x| *x != b);
                        }
                        _ => {}
                    }
                }
                (on_keys.len(), on_buttons.len())
            };
            for _ in 0..40 {
                now += next(250) as f64 / 1000.0;
                let i = match next(6) {
                    0 | 1 => {
                        let k = keys[next(6) as usize];
                        if down.contains(&k) {
                            down.retain(|x| *x != k);
                            In::Key(k, 0)
                        } else {
                            down.push(k);
                            In::Key(k, 1)
                        }
                    }
                    2 | 3 => {
                        let b = if next(2) == 0 { Left } else { Right };
                        if pressed.contains(&b) {
                            pressed.retain(|x| *x != b);
                            In::Button(b, false)
                        } else {
                            pressed.push(b);
                            In::Button(b, true)
                        }
                    }
                    4 => In::Move(next(20) as i32 - 10, next(20) as i32 - 10),
                    _ => In::Wheel(1),
                };
                log.push(i);
                feed(&mut h, i, now);
            }
            for k in std::mem::take(&mut down) {
                now += 0.5;
                feed(&mut h, In::Key(k, 0), now);
            }
            let mut left = (0, 0);
            for b in [Left, Right] {
                now += 0.5;
                left = if pressed.contains(&b) { feed(&mut h, In::Button(b, false), now) } else { feed(&mut h, In::Move(0, 0), now) };
            }
            assert_eq!(left, (0, 0), "something stayed pressed: {log:?}");
        }
    }
}
