//! The motion, without any drawing: how far the drag is, where the moving area is,
//! and what the panels and bars around it do meanwhile.

use egui::{Pos2, Rect, pos2};

/// The gesture as one number: how far the mouse went right, minus how far it went down.
/// Right and up dive, left and down jump, and turning around passes through every value in between.
pub fn number(from: Pos2, to: Pos2) -> f32 {
    (to.x - from.x) - (to.y - from.y)
}

/// The moving area at `t`: 0 in its box, 1 in full.
pub fn between(small: Rect, full: Rect, t: f32) -> Rect {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Rect::from_min_max(pos2(mix(small.min.x, full.min.x), mix(small.min.y, full.min.y)), pos2(mix(small.max.x, full.max.x), mix(small.max.y, full.max.y)))
}

/// How far the moving area has pushed into what is at each side of the content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Give {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl Give {
    pub fn of(content: Rect, now: Rect) -> Give {
        Give { l: (content.min.x - now.min.x).max(0.0), t: (content.min.y - now.min.y).max(0.0), r: (now.max.x - content.max.x).max(0.0), b: (now.max.y - content.max.y).max(0.0) }
    }

    /// `place`, made larger by what was pushed: laid out in this rectangle and cut at `place`, everything around the
    /// content has moved out by exactly the pushed distance, and the content ends where the moving area begins.
    pub fn grown(self, place: Rect) -> Rect {
        Rect::from_min_max(pos2(place.min.x - self.l, place.min.y - self.t), pos2(place.max.x + self.r, place.max.y + self.b))
    }
}

/// Presses what was laid out in `lay` together into `place`, and leaves what is inside `content` alone.
/// Without a `content`, everything is stretched evenly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    pub lay: Rect,
    pub place: Rect,
    pub content: Option<Rect>,
}

impl Press {
    pub fn at(&self, p: Pos2) -> Pos2 {
        let Some(c) = self.content else {
            return self.place.min + (p - self.lay.min) * self.place.size() / self.lay.size();
        };
        let one = |v: f32, lay: (f32, f32), place: (f32, f32), content: (f32, f32)| {
            if v < content.0 && content.0 > lay.0 {
                place.0 + (v - lay.0) * (content.0 - place.0) / (content.0 - lay.0)
            } else if v > content.1 && content.1 < lay.1 {
                place.1 - (lay.1 - v) * (place.1 - content.1) / (lay.1 - content.1)
            } else {
                v
            }
        };
        let (l, p2) = (self.lay, self.place);
        pos2(one(p.x, (l.min.x, l.max.x), (p2.min.x, p2.max.x), (c.min.x, c.max.x)), one(p.y, (l.min.y, l.max.y), (p2.min.y, p2.max.y), (c.min.y, c.max.y)))
    }
}

/// What happens after the button is let go: back or on, and how fast.
#[derive(Clone, Copy, Debug)]
pub struct Settle {
    pub from: f32,
    pub to: f32,
}

impl Settle {
    /// `began` is where the gesture started (0 or 1), `t` where it was let go, `speed` in shares of the whole way per second.
    pub fn new(began: f32, t: f32, speed: f32) -> Settle {
        let gone = (t - began).abs();
        let onward = (speed * (0.5 - began)).max(0.0) * 2.0;
        let to = if gone > 0.5 || (gone > 0.08 && onward > 1.2) || (gone > 0.25 && speed.abs() < 0.3) { 1.0 - began } else { began };
        Settle { from: t, to }
    }

    /// Where it is after `s` seconds: 0.18 s for a whole way, slowing down at the end.
    pub fn at(&self, s: f32, slow: f32) -> f32 {
        let need = 0.18 * slow * (0.4 + 0.6 * (self.to - self.from).abs());
        let x = (s / need).min(1.0);
        self.from + (self.to - self.from) * (1.0 - (1.0 - x).powi(3))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(pos2(x, y), pos2(x1, y1))
    }

    #[test]
    fn the_panels_end_where_the_moving_area_begins() {
        let place = r(300.0, 30.0, 1900.0, 1060.0);
        let content = r(700.0, 90.0, 1680.0, 1060.0);
        let small = r(760.0, 300.0, 1620.0, 800.0);
        for i in 0..=100 {
            let now = between(small, place, i as f32 / 100.0);
            let give = Give::of(content, now);
            let lay = give.grown(place);
            // The content of the same layout in the larger rectangle.
            let left = lay.min.x + (content.min.x - place.min.x);
            let top = lay.min.y + (content.min.y - place.min.y);
            assert!((left - content.min.x.min(now.min.x)).abs() < 1e-3);
            assert!((top - content.min.y.min(now.min.y)).abs() < 1e-3);
            // Pressed together, the same picture fills exactly the strip between the edge and the moving area.
            let press = Press { lay, place, content: Some(r(left, top, lay.max.x - (place.max.x - content.max.x), lay.max.y)) };
            assert!((press.at(lay.min).x - place.min.x).abs() < 1e-3);
            assert!((press.at(pos2(left, top)).x - left).abs() < 1e-3);
            assert!((press.at(lay.max).x - place.max.x).abs() < 1e-3);
        }
        assert_eq!(Give::of(content, small), Give::default());
        let even = Press { lay: r(10.0, 10.0, 110.0, 60.0), place: r(10.0, 10.0, 210.0, 70.0), content: None };
        assert_eq!(even.at(pos2(60.0, 35.0)), pos2(110.0, 40.0));
        assert_eq!(between(small, place, 1.0), place);
    }

    #[test]
    fn one_number_turns_around_without_a_jump() {
        let from = pos2(500.0, 500.0);
        let mut last = 0.0;
        // Right, then down: from a dive over the start into a jump.
        for i in 0..400 {
            let at = if i < 100 { pos2(500.0 + i as f32, 500.0) } else { pos2(600.0, 500.0 + (i - 100) as f32) };
            let n = number(from, at);
            assert!((n - last).abs() <= 2.0);
            last = n;
        }
        assert!(last < 0.0);
    }

    #[test]
    fn letting_go_goes_on_or_back() {
        assert_eq!(Settle::new(1.0, 0.95, 0.0).to, 1.0);
        assert_eq!(Settle::new(1.0, 0.4, 0.0).to, 0.0);
        assert_eq!(Settle::new(1.0, 0.7, 0.0).to, 0.0); // held still past a quarter
        assert_eq!(Settle::new(1.0, 0.7, 1.0).to, 1.0); // on its way back
        assert_eq!(Settle::new(1.0, 0.88, -3.0).to, 0.0); // a flick
        assert_eq!(Settle::new(0.0, 0.12, 3.0).to, 1.0);
        let s = Settle::new(0.0, 0.6, 0.0);
        assert_eq!((s.at(0.0, 1.0), s.at(1.0, 1.0)), (0.6, 1.0));
    }
}
