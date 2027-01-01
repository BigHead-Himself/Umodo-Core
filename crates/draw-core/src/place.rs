//! Where a drawdoo lies on something that shows it.

use crate::geom::{V, v};

/// The place `at` of a drawdoo is at `to` of what shows it, and all of it is `zoom` times as large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: V,
    pub to: V,
    pub zoom: f64,
}

impl Place {
    pub fn pos(&self, p: V) -> V {
        self.to + (p - self.at) * self.zoom
    }
    pub fn back(&self, p: V) -> V {
        self.at + (p - self.to) * (1.0 / self.zoom)
    }
    /// Left, top, right, bottom.
    pub fn rect(&self, b: [f64; 4]) -> [f64; 4] {
        let (a, z) = (self.pos(v(b[0], b[1])), self.pos(v(b[2], b[3])));
        [a.x, a.y, z.x, z.y]
    }
    /// All of `b` in the middle of `room`, not enlarged beyond `most`.
    pub fn fit(b: [f64; 4], room: [f64; 4], most: f64) -> Place {
        let (w, h) = ((b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0));
        let zoom = ((room[2] - room[0]) / w).min((room[3] - room[1]) / h).min(most);
        Place { at: v((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0), to: v((room[0] + room[2]) / 2.0, (room[1] + room[3]) / 2.0), zoom }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let p = Place::fit([0.0, 0.0, 400.0, 100.0], [10.0, 20.0, 210.0, 320.0], 2.0);
        assert_eq!((p.zoom, p.to), (0.5, v(110.0, 170.0)));
        assert_eq!(p.rect([0.0, 0.0, 400.0, 100.0]), [10.0, 145.0, 210.0, 195.0]);
        assert!(p.back(p.pos(v(33.0, 44.0))).dist(v(33.0, 44.0)) < 1e-9);
        assert_eq!(Place::fit([0.0, 0.0, 4.0, 1.0], [0.0, 0.0, 200.0, 300.0], 2.0).zoom, 2.0);
    }
}
