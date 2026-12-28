//! Small geometry types, in logical pixels at 100% scaling.
//! The crate has its own so that it does not depend on any drawing library.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const ZERO: Rect = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// True if `other` lies inside this rectangle (with a small tolerance).
    pub fn contains_rect(&self, other: &Rect) -> bool {
        const T: f32 = 0.01;
        other.x >= self.x - T
            && other.y >= self.y - T
            && other.right() <= self.right() + T
            && other.bottom() <= self.bottom() + T
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.right() && other.x < self.right() && self.y < other.bottom() && other.y < self.bottom()
    }

    pub fn shrink(&self, d: f32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }

    pub fn expand(&self, d: f32) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }

    /// Removes a strip of `size` from the given edge and returns it.
    pub fn cut(&mut self, edge: Edge, size: f32) -> Rect {
        match edge {
            Edge::Left => {
                let s = size.clamp(0.0, self.w);
                let cut = Rect::new(self.x, self.y, s, self.h);
                self.x += s;
                self.w -= s;
                cut
            }
            Edge::Right => {
                let s = size.clamp(0.0, self.w);
                self.w -= s;
                Rect::new(self.right(), self.y, s, self.h)
            }
            Edge::Top => {
                let s = size.clamp(0.0, self.h);
                let cut = Rect::new(self.x, self.y, self.w, s);
                self.y += s;
                self.h -= s;
                cut
            }
            Edge::Bottom => {
                let s = size.clamp(0.0, self.h);
                self.h -= s;
                Rect::new(self.x, self.bottom(), self.w, s)
            }
        }
    }

    /// A strip of `size` along the given edge, without changing this rectangle.
    pub fn strip(&self, edge: Edge, size: f32) -> Rect {
        let mut r = *self;
        r.cut(edge, size)
    }

    /// The edge nearest to a point. This is the zone rule of the Flexible UI:
    /// the four zones are bounded by the 45° lines from the corners.
    pub fn nearest_edge(&self, x: f32, y: f32) -> Edge {
        let left = x - self.x;
        let right = self.right() - x;
        let top = y - self.y;
        let bottom = self.bottom() - y;
        let mut best = (Edge::Left, left);
        for cand in [(Edge::Right, right), (Edge::Top, top), (Edge::Bottom, bottom)] {
            if cand.1 < best.1 {
                best = cand;
            }
        }
        best.0
    }

    /// Distance from a point to the given edge.
    pub fn distance_to(&self, edge: Edge, x: f32, y: f32) -> f32 {
        match edge {
            Edge::Left => x - self.x,
            Edge::Right => self.right() - x,
            Edge::Top => y - self.y,
            Edge::Bottom => self.bottom() - y,
        }
    }
}

/// How an area is divided. Named by the result, as agreed for Umodo:
/// a vertical split gives left and right, a horizontal split gives top and bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    /// Left and right, separated by a vertical line.
    Vertical,
    /// Top and bottom, separated by a horizontal line.
    Horizontal,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];

    pub fn opposite(self) -> Edge {
        match self {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }

    /// Left and right are the "side" edges; panels and bars there are vertical.
    pub fn is_side(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }

    /// The split that puts something on this edge of an area.
    pub fn split_axis(self) -> Axis {
        if self.is_side() { Axis::Vertical } else { Axis::Horizontal }
    }

    /// Whether a new area on this edge comes first in its split.
    pub fn comes_first(self) -> bool {
        matches!(self, Edge::Left | Edge::Top)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    pub fn edge(self) -> Edge {
        match self {
            Dir::Left => Edge::Left,
            Dir::Right => Edge::Right,
            Dir::Up => Edge::Top,
            Dir::Down => Edge::Bottom,
        }
    }
}

/// The four corners of a rectangle, in the order used everywhere in the crate.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];

    pub fn is_left(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::BottomLeft)
    }

    pub fn is_top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }

    /// A square of `size` in this corner of `rect`.
    pub fn rect_in(self, rect: &Rect, size: f32) -> Rect {
        let x = if self.is_left() { rect.x } else { rect.right() - size };
        let y = if self.is_top() { rect.y } else { rect.bottom() - size };
        Rect::new(x, y, size, size)
    }
}
