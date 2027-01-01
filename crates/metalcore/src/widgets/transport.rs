//! The strip under something that has a duration, such as a sound or a film.

use super::draw::{line, put, wheel};
use super::{Btn, Choice, Drop, Slide, flow, pop, row};
use crate::th;
use egui::{Response, Sense, Ui, vec2};
use std::cell::RefCell;

type Out = RefCell<Vec<Played>>;

/// What plays, for its [`strip`].
#[derive(Clone, Debug, PartialEq)]
pub struct Plays {
    /// It can be played. If not, the strip is there, but does nothing.
    pub ready: bool,
    pub playing: bool,
    /// Where it is and how long it is, in seconds.
    pub at: f64,
    pub long: f64,
    /// 1: as fast as it was recorded.
    pub speed: f64,
    /// It begins again when it is over.
    pub again: bool,
    /// From 0 to 1.
    pub loud: f64,
    /// Moments that stand out: they are notches on the slider.
    pub marks: Vec<f64>,
}

impl Default for Plays {
    fn default() -> Plays {
        Plays { ready: false, playing: false, at: 0.0, long: 0.0, speed: 1.0, again: false, loud: 1.0, marks: vec![] }
    }
}

impl Plays {
    /// How far a step goes, in seconds: less in what is short.
    pub fn step(&self) -> f64 {
        if self.long >= 60.0 || self.long <= 0.0 { 5.0 } else if self.long >= 10.0 { 2.0 } else { 0.5 }
    }

    /// One step back (-1) or forward (1).
    pub fn stepped(&self, by: f64) -> f64 {
        (self.at + self.step() * by).clamp(0.0, self.long.max(0.0))
    }
}

/// What somebody did on the strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Played {
    Play(bool),
    Go(f64),
    Speed(f64),
    Again(bool),
    Loud(f64),
}

pub const SPEEDS: [f64; 9] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0];

/// "3:45", or "1:03:45".
pub fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn time(ui: &mut Ui, p: &Plays) -> Response {
    let t = th(ui);
    let s = if p.ready { format!("{} of {}", clock(p.at), clock(p.long)) } else { "0:00 of 0:00".into() };
    // As wide as it will get, so that nothing beside it moves while it plays.
    let most = line(ui, &format!("{0} of {0}", clock(p.long).replace(|c: char| c.is_ascii_digit(), "0")), t.small(), t.c.text_2, f32::INFINITY).size().x;
    let g = line(ui, &s, t.small(), if p.ready { t.c.text_2 } else { t.c.faint }, f32::INFINITY);
    let w = most.max(g.size().x);
    let (r, resp) = ui.allocate_exact_size(vec2(w, t.row()), Sense::hover());
    let left = r.min.x + (w - g.size().x) / 2.0;
    put(ui.painter(), r.with_min_x(left), g, t.c.text_2);
    resp
}

fn back(ui: &mut Ui, p: &Plays, by: f64, out: &Out) {
    let n = p.step();
    let tip = format!("{n} second{} {}", if n == 1.0 { "" } else { "s" }, if by < 0.0 { "back" } else { "forward" });
    if ui.add(Btn::new("").icon(if by < 0.0 { "step-back" } else { "step-forward" }).tip(tip).hot(if by < 0.0 { "Left" } else { "Right" })).clicked() {
        out.borrow_mut().push(Played::Go(p.stepped(by)));
    }
}

fn play(ui: &mut Ui, p: &Plays, big: bool, out: &Out) {
    let b = Btn::new("").icon(if p.playing { "pause" } else { "play" }).tip(if p.playing { "Pause" } else { "Play" }).hot("Space");
    if ui.add(if big { b.big() } else { b }).clicked() {
        out.borrow_mut().push(Played::Play(!p.playing));
    }
}

fn speed(ui: &mut Ui, p: &Plays, out: &Out) {
    let mut v = p.speed;
    let names: Vec<String> = SPEEDS.iter().map(|s| format!("{s}x")).collect();
    if Drop::new(names.iter().map(|s| Choice::from(s.as_str()))).tip("How fast it plays").wide(62.0).of(ui, &mut v, &SPEEDS) {
        out.borrow_mut().push(Played::Speed(v));
    }
}

fn again(ui: &mut Ui, p: &Plays, out: &Out) {
    if ui.add(Btn::new("").icon("repeat").on(p.again).tip("Plays it over and over").hot("Ctrl+L")).clicked() {
        out.borrow_mut().push(Played::Again(!p.again));
    }
}

fn loud(ui: &mut Ui, p: &Plays, out: &Out) {
    let icon = if p.loud <= 0.0 { "volume-x" } else if p.loud < 0.5 { "volume-1" } else { "volume-2" };
    let b = ui.add(Btn::new("").icon(icon).tip("How loud it is"));
    let mut v = p.loud * 100.0;
    let steps = wheel(ui, &b);
    if steps != 0.0 {
        out.borrow_mut().push(Played::Loud(((p.loud + steps as f64 * 0.05).clamp(0.0, 1.0) * 100.0).round() / 100.0));
    }
    pop::panel(&b, |ui| {
        ui.vertical_centered(|ui| {
            ui.set_width(34.0);
            if ui.add(Slide::new(&mut v, 0.0, 100.0).step(1.0).upright().long(110.0).name("How loud it is")).changed() {
                out.borrow_mut().push(Played::Loud(v / 100.0));
            }
        });
    });
}

fn slider(ui: &mut Ui, p: &Plays, wide: f32, out: &Out) {
    let mut v = p.at.min(p.long);
    let r = ui.add(Slide::new(&mut v, 0.0, p.long.max(0.001)).long(wide).marks(p.marks.iter().copied()).name("The moment that plays"));
    if r.changed() {
        out.borrow_mut().push(Played::Go(v));
    }
}

/// Buttons to play something, the moment that plays, how fast and how loud. One row if there is room, otherwise two: the slider, and
/// below it the buttons, with a large one to play in the middle.
pub fn strip(ui: &mut Ui, p: &Plays) -> Vec<Played> {
    strip_with(ui, p, 0.0, |_| {})
}

/// The same with something more at its end, which is so wide.
pub fn strip_with(ui: &mut Ui, p: &Plays, more: f32, f: impl FnOnce(&mut Ui)) -> Vec<Played> {
    let out: Out = Default::default();
    ui.add_enabled_ui(p.ready, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let one = Btn::new("").icon("play").needs(ui);
        let all = ui.available_width();
        if all >= one * 5.0 + 62.0 + 90.0 + 170.0 + more {
            flow::fill_row(ui, |ui| {
                back(ui, p, -1.0, &out);
                play(ui, p, false, &out);
                back(ui, p, 1.0, &out);
                time(ui, p);
            }, |ui, w| slider(ui, p, w, &out), |ui| {
                speed(ui, p, &out);
                again(ui, p, &out);
                loud(ui, p, &out);
                f(ui);
            });
            return;
        }
        flow::fill_row(ui, |_| {}, |ui, w| slider(ui, p, w, &out), |ui| { time(ui, p); });
        let (left, right) = (62.0 + 4.0 + one, one * 3.0 + 8.0);
        let big = Btn::new("").icon("play").big().needs(ui);
        row(ui, |ui| {
            // The one to play is in the very middle.
            let side = left.max(right + more).min((all - big - 8.0) / 2.0);
            ui.add_space(((all - big) / 2.0 - 4.0 - side + (side - left).max(0.0)).max(0.0).floor());
            speed(ui, p, &out);
            back(ui, p, -1.0, &out);
            play(ui, p, true, &out);
            back(ui, p, 1.0, &out);
            again(ui, p, &out);
            loud(ui, p, &out);
            f(ui);
        });
    });
    out.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks_and_steps() {
        assert_eq!((clock(12.4), clock(225.0), clock(3825.9)), ("0:12".into(), "3:45".into(), "1:03:45".into()));
        let p = Plays { at: 3.0, long: 225.0, ..Default::default() };
        assert_eq!((p.stepped(-1.0), p.stepped(1.0)), (0.0, 8.0));
        assert_eq!(Plays { at: 5.8, long: 6.0, ..Default::default() }.stepped(1.0), 6.0);
    }
}
