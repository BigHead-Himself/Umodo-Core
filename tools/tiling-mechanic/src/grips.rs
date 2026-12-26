//! What one can take hold of on a surface, and what a hand does with it. The same for menus, boxes and windows.

use crate::tmec::{At, Groups, Holds, Id, Kind, Line, Op, Placed, Surface, Target, axis_of};
use umodo_layout::tiling::Node;
use umodo_layout::{Axis, Corner, Edge, Rect};

#[derive(Clone, PartialEq, Debug)]
pub enum Grip {
    /// Shares the slot's line with a new slot.
    SlotPlus { slot: Id, side: Edge },
    /// Adds a pane beyond the border of a menu, or of a box on a canvas, along the whole side.
    PanePlus { group: Id, side: Edge },
    /// Adds an app area beyond the window's edge.
    AppPlus { side: Edge },
    /// Adds an inner area beyond the window's edge, along the one app area that takes up that edge.
    AreaPlus { group: Id, side: Edge },
    /// Adds a box to a page: beside this one, or above or below the row it stands in.
    BoxPlus { by: Id, side: Edge },
    /// In the heading of a box: makes it a child of the one before it, or takes it out of its parent.
    Level { group: Id, deeper: bool },
    Offer { slot: Id, with: &'static str },
    /// Where a slot is too small for its offers, one button opens them as a menu.
    More { slot: Id },
    Corner { of: Target, corner: Corner },
    Line(Line),
}

impl Grip {
    /// Belongs to the inner level (slots, inner areas), and so shows while Ctrl is held. The mint ones of the outer
    /// level show while it isn't. The rest doesn't depend on it.
    pub fn purple(&self) -> Option<bool> {
        match self {
            Grip::SlotPlus { .. } | Grip::AreaPlus { .. } | Grip::Corner { of: Target::Slot(_), .. } => Some(true),
            Grip::PanePlus { .. } | Grip::AppPlus { .. } | Grip::BoxPlus { .. } | Grip::Corner { .. } => Some(false),
            _ => None,
        }
    }

    pub fn is_plus(&self) -> bool {
        matches!(self, Grip::SlotPlus { .. } | Grip::PanePlus { .. } | Grip::AppPlus { .. } | Grip::AreaPlus { .. } | Grip::BoxPlus { .. })
    }
}

#[derive(Clone, Debug)]
pub struct Handle {
    pub grip: Grip,
    pub rect: Rect,
    /// How much of it shows, from 0 to 1: it fades in as the mouse comes close.
    pub show: f32,
}

/// How far from the cursor a border still lights up, in pixels of the screen.
pub const REACH: f32 = 15.0;
/// From how far away the dot of a corner starts to show.
pub const CORNER_REACH: f32 = 26.0;
/// How close to an edge the plus button that adds something beyond it shows: from the inside, and from the outside, where
/// it has to stay while the mouse is on its way to it. A window's button is inside, and a window doesn't see the mouse
/// outside.
pub const EDGE_REACH: (f32, f32) = (14.0, 30.0);
pub const WINDOW_REACH: (f32, f32) = (26.0, 0.0);
/// How far beyond the page's outermost box the button at its side is.
pub const BESIDE: f32 = 17.0;

/// From 1 up to `full` pixels away to 0 at `none` pixels.
pub fn fade(far: f32, full: f32, none: f32) -> f32 {
    let t = ((none - far) / (none - full).max(0.01)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the mouse is, and what it is on. This decides which handles show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Near {
    pub x: f32,
    pub y: f32,
    pub ctrl: bool,
    /// How many pixels of the screen one of the surface is: handles keep their size on a surface that is shown smaller.
    pub k: f32,
    pub slot: Id,
    /// The active pane: that of the slot, or the one whose slots the edge under the mouse divides.
    pub pane: Id,
    pub group: Id,
}

pub fn offers(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Menu => &["item", "hotkey", "automenu", "category"],
        Kind::Page | Kind::IdexBox => &["text", "table", "picture", "file", "inner area", "app"],
        Kind::Window | Kind::FullWindow => &["Contents", "Page", "Canvas", "Viewer"],
    }
}

/// How far a point is from a rectangle; 0 inside.
fn distance(r: Rect, x: f32, y: f32) -> f32 {
    (r.x - x).max(x - r.right()).max(0.0).hypot((r.y - y).max(y - r.bottom()).max(0.0))
}

fn around(x: f32, y: f32, r: f32) -> Rect {
    Rect::new(x - r, y - r, 2.0 * r, 2.0 * r)
}

/// A point on a side of a rectangle, `at` of the way along it, `out` pixels beyond it.
fn on_side(r: Rect, side: Edge, at: f32, out: f32) -> (f32, f32) {
    match side {
        Edge::Left => (r.x - out, r.y + r.h * at),
        Edge::Right => (r.right() + out, r.y + r.h * at),
        Edge::Top => (r.x + r.w * at, r.y - out),
        Edge::Bottom => (r.x + r.w * at, r.bottom() + out),
    }
}

/// The radius of a plus button beside a slot of this height.
fn button(r: Rect) -> f32 {
    if r.h < 44.0 { 6.0 } else { 8.0 }
}

/// How much the mouse is at a side of a rectangle, anywhere along it.
fn at_side(near: &Near, r: Rect, side: Edge, slot: Rect, reach: (f32, f32)) -> f32 {
    let (at, from, to, deep) = if side.is_side() { (near.y, r.y, r.bottom(), slot.w) } else { (near.x, r.x, r.right(), slot.h) };
    let slack = 20.0 / near.k;
    if at < from - slack || at > to + slack {
        return 0.0;
    }
    let far = r.distance_to(side, near.x, near.y);
    // Never as far in as the middle of a slot, however small it is.
    let limit = if far >= 0.0 { (reach.0 / near.k).min(deep * 0.45) } else { reach.1 / near.k };
    if far.abs() >= limit { 0.0 } else { fade(far.abs(), limit * 0.6, limit) }
}

/// The part of the page beyond whose side a box goes that is added there.
pub fn beyond(s: &Surface, placed: &Placed, by: Id, side: Edge) -> Rect {
    let all: Vec<Rect> = s.beyond_boxes(by, side).into_iter().map(|g| placed.group(g)).collect();
    let (x, y) = (all.iter().map(|r| r.x).fold(f32::MAX, f32::min), all.iter().map(|r| r.y).fold(f32::MAX, f32::min));
    Rect::new(x, y, all.iter().map(Rect::right).fold(0.0, f32::max) - x, all.iter().map(Rect::bottom).fold(0.0, f32::max) - y)
}

/// The handles that show, or without `near` all that there can be. Edges are always there.
pub fn handles(s: &Surface, placed: &Placed, near: Option<&Near>) -> Vec<Handle> {
    let rules = s.kind.rules();
    let mut out: Vec<Handle> = vec![];
    let px = near.map_or(1.0, |n| 1.0 / n.k);
    let (mint, purple) = near.map_or((true, true), |n| (!n.ctrl, n.ctrl));
    let real = |id: &Id| !matches!(s.slot[id].holds, Holds::Panes(_));
    let here = near.map_or(Rect::ZERO, |n| placed.slot(n.slot));
    let add = |out: &mut Vec<Handle>, grip: Grip, (x, y): (f32, f32), r: f32, show: f32| {
        if show > 0.0 {
            out.push(Handle { grip, rect: around(x, y, r), show });
        }
    };
    if rules.lines && purple {
        for (p, pane) in s.pane.iter().filter(|(p, _)| near.is_none_or(|n| n.pane == **p)) {
            let row = pane.line.leaves();
            let axis = axis_of(&pane.line);
            for (n, slot) in row.iter().enumerate() {
                let r = placed.slot(*slot);
                for side in Edge::ALL {
                    if axis.is_some_and(|a| a != side.split_axis()) || (side.comes_first() && n > 0) {
                        continue; // between two slots there is one button, not two
                    }
                    let b = button(r) * px;
                    let between = axis.is_some() && !side.comes_first() && n + 1 < row.len();
                    // Inside the slot, unless it is so low that the buttons in its middle need the room.
                    let inside = if between { -s.gap(At::Line(*p)) / 2.0 } else if if side.is_side() { r.w } else { r.h } > 5.0 * b + 24.0 { b + 2.0 } else { 0.0 };
                    add(&mut out, Grip::SlotPlus { slot: *slot, side }, on_side(r, side, 0.5, -inside), b, 1.0);
                }
            }
        }
    }
    let all = Rect::new(0.0, 0.0, s.w, s.h);
    match rules.groups {
        Groups::One if mint => {
            let group = placed.groups[0].0;
            let b = button(all) * px;
            for side in rules.grows {
                let show = near.map_or(1.0, |n| at_side(n, all, *side, here, EDGE_REACH));
                add(&mut out, Grip::PanePlus { group, side: *side }, on_side(all, *side, 0.25, b + 2.0), b, show);
            }
        }
        Groups::Boxes if mint => {
            for (by, r) in placed.groups.iter().filter(|g| near.is_none_or(|n| n.group == g.0)) {
                for side in Edge::ALL {
                    let whole = beyond(s, placed, *by, side);
                    let show = near.map_or(1.0, |n| at_side(n, whole, side, here, EDGE_REACH));
                    // In the gap to its neighbor, or beyond the outermost box.
                    let away = if !s.at_edge(*r, side) { s.gap(At::Groups) / 2.0 } else if side.is_side() { BESIDE } else { 11.0 };
                    add(&mut out, Grip::BoxPlus { by: *by, side }, on_side(whole, side, 0.25, away), 8.0 * px, show);
                }
            }
        }
        Groups::Apps => {
            for side in rules.grows {
                if mint {
                    let show = near.map_or(1.0, |n| at_side(n, all, *side, here, WINDOW_REACH));
                    add(&mut out, Grip::AppPlus { side: *side }, on_side(all, *side, 0.25, -10.0 * px), 8.0 * px, show);
                }
                let there: Vec<Id> = placed.groups.iter().filter(|(_, r)| s.at_edge(*r, *side)).map(|g| g.0).collect();
                if let ([group], true) = (&there[..], purple && near.is_none_or(|n| there.contains(&n.group))) {
                    add(&mut out, Grip::AreaPlus { group: *group, side: *side }, on_side(all, *side, 0.75, -10.0 * px), 8.0 * px, 1.0);
                }
            }
        }
        _ => {}
    }
    keep_apart(&mut out);
    if rules.groups == Groups::Boxes {
        for (group, r) in &placed.groups {
            let head = Rect::new(r.x, r.y, r.w, rules.bar);
            if near.is_some_and(|n| !head.contains(n.x, n.y)) {
                continue;
            }
            for (deeper, x) in [(false, r.right() - 40.0), (true, r.right() - 22.0)] {
                if s.can_level(*group, deeper) {
                    add(&mut out, Grip::Level { group: *group, deeper }, (x, r.y + rules.bar / 2.0), 8.0, 1.0);
                }
            }
        }
    }
    for (slot, r) in placed.slots.iter().filter(|(slot, _)| real(slot) && near.is_none_or(|n| n.slot == *slot)) {
        if s.slot[slot].holds == Holds::Nothing {
            let list = offers(s.kind);
            let size = if r.h < 44.0 { 18.0 } else { 26.0 };
            let step = size + if r.h < 44.0 { 1.0 } else { 6.0 };
            let across = (((r.w - 34.0) / step).floor() as usize).min(list.len());
            let rows = if across > 0 { list.len().div_ceil(across) } else { 9 };
            let (cx, cy) = r.center();
            if across == 0 || (rows as f32) * step > r.h - 10.0 {
                add(&mut out, Grip::More { slot: *slot }, (cx, cy), (r.w.min(r.h) * 0.25).min(9.0), 1.0);
            } else {
                for (n, with) in list.iter().enumerate() {
                    let (row, col) = (n / across, n % across);
                    let in_row = (list.len() - row * across).min(across) as f32;
                    let x = cx + (col as f32 - (in_row - 1.0) / 2.0) * step;
                    let y = cy + (row as f32 - (rows as f32 - 1.0) / 2.0) * step;
                    add(&mut out, Grip::Offer { slot: *slot, with }, (x, y), size / 2.0, 1.0);
                }
            }
        }
    }
    let mut corners: Vec<Target> = vec![];
    if mint && rules.groups != Groups::One {
        corners.extend(placed.groups.iter().filter(|g| near.is_none_or(|n| n.group == g.0)).map(|g| Target::Group(g.0)));
    }
    if mint && rules.lines {
        corners.extend(placed.panes.iter().filter(|p| near.is_none_or(|n| n.pane == p.0)).map(|p| Target::Pane(p.0)));
    }
    if purple {
        corners.extend(placed.slots.iter().filter(|(slot, _)| real(slot) && near.is_none_or(|n| n.slot == *slot)).map(|s| Target::Slot(s.0)));
    }
    let point = |r: &Rect, corner: Corner| { let c = corner.rect_in(r, 0.0); (c.x, c.y) };
    for of in corners {
        let r = of.rect(placed);
        let size = (r.h.min(r.w) * 0.28).min(13.0 * px);
        for corner in Corner::ALL {
            let (x, y) = point(&r, corner);
            // Where a pane ends in the corner of its box, the corner is that of the box.
            if matches!(of, Target::Pane(_)) && rules.groups != Groups::One && placed.groups.iter().any(|g| { let c = point(&g.1, corner); (c.0 - x).hypot(c.1 - y) < 1.0 }) {
                continue;
            }
            let show = near.map_or(1.0, |n| fade((n.x - x).hypot(n.y - y), 6.0 * px, CORNER_REACH * px));
            if show > 0.0 {
                out.push(Handle { grip: Grip::Corner { of, corner }, rect: corner.rect_in(&r, size), show });
            }
        }
    }
    // Edges last: a button or a corner that lies on one goes first.
    for l in placed.lines.iter().rev() {
        out.push(Handle { rect: l.rect.expand(3.0 * px), grip: Grip::Line(l.clone()), show: 1.0 });
    }
    out
}

pub fn overlap(a: &Rect, b: &Rect) -> bool {
    let (ax, ay) = a.center();
    let (bx, by) = b.center();
    (ax - bx).hypot(ay - by) < (a.w + b.w) / 2.0
}

/// Where two plus buttons of a slot would lie on each other, one drifts to each side along its edge. Those of the outer
/// level can't be in the way: they show without Ctrl, these with it.
fn keep_apart(all: &mut [Handle]) {
    for _ in 0..40 {
        let mut moved = false;
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                let (Grip::SlotPlus { side: a, .. }, Grip::SlotPlus { side: b, .. }) = (&all[i].grip, &all[j].grip) else { continue };
                if !overlap(&all[i].rect, &all[j].rect) {
                    continue;
                }
                moved = true;
                for (n, side, by) in [(i, *a, -1.0), (j, *b, 1.0)] {
                    let r = &mut all[n].rect;
                    if side.is_side() { r.y += by } else { r.x += by }
                }
            }
        }
        if !moved {
            return;
        }
    }
}

// ----- the hand ---------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Mouse {
    pub x: f32,
    pub y: f32,
    pub left: bool,
    pub right: bool,
    pub ctrl: bool,
    /// How many pixels of the screen one of the surface is.
    pub k: f32,
    pub time: f64,
}

impl Default for Mouse {
    fn default() -> Mouse {
        Mouse { x: -999.0, y: -999.0, left: false, right: false, ctrl: false, k: 1.0, time: 0.0 }
    }
}

#[derive(Clone, Debug)]
pub enum Does {
    Op(Op),
    /// The mouse now carries a cut for what is on that level, and a click sets it.
    Cut(Axis, At),
    /// Greyed out.
    Nothing,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: &'static str,
    pub does: Does,
    /// What would go.
    pub goes: Option<Rect>,
}

#[derive(Clone, Debug)]
pub struct EdgeMenu {
    pub x: f32,
    pub y: f32,
    pub entries: Vec<Entry>,
}

pub const ENTRY: (f32, f32) = (150.0, 26.0);

impl EdgeMenu {
    pub fn rect(&self, n: usize) -> Rect {
        Rect::new(self.x, self.y + n as f32 * ENTRY.1, ENTRY.0, ENTRY.1)
    }
    pub fn over(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.entries.len()).find(|n| self.rect(*n).contains(x, y))
    }
}

/// The menu of an edge. "Join Right" as in Blender: what is at the left grows to the right, over what is there.
pub fn edge_menu(s: &Surface, placed: &Placed, l: &Line, x: f32, y: f32) -> EdgeMenu {
    let side_by_side = l.axis == Axis::Vertical;
    let tree = s.tree(l.at);
    let mut node = &tree.root;
    for i in &l.path {
        let Node::Split { children, .. } = node else { unreachable!() };
        node = &children[*i].node;
    }
    let Node::Split { children, .. } = node else { unreachable!() };
    let what = |n: usize| match children[n].node {
        Node::Leaf(id) => Some(match l.at {
            At::Groups => placed.group(id),
            At::Group(_) | At::Inside(_) => placed.pane(id),
            At::Line(_) => placed.slot(id),
        }),
        _ => None,
    };
    let join = |keep_before: bool| {
        let goes = what(if keep_before { l.index + 1 } else { l.index });
        let name = match (side_by_side, keep_before) {
            (true, true) => "Join Right",
            (true, false) => "Join Left",
            (false, true) => "Join Down",
            (false, false) => "Join Up",
        };
        Entry { name, does: goes.map_or(Does::Nothing, |_| Does::Op(Op::Join { at: l.at, path: l.path.clone(), index: l.index, keep_before })), goes }
    };
    // The slots of a row only divide into panes on top of each other, those of a column side by side.
    let slots = matches!(l.at, At::Line(_));
    let mut entries = vec![];
    for (name, axis) in [("Vertical Split", Axis::Vertical), ("Horizontal Split", Axis::Horizontal)] {
        if !slots || axis != l.axis {
            entries.push(Entry { name, does: Does::Cut(axis, l.at), goes: None });
        }
    }
    entries.extend(if side_by_side { [join(true), join(false)] } else { [join(false), join(true)] });
    entries.push(Entry { name: "Swap", does: Does::Op(Op::Swap { at: l.at, path: l.path.clone(), index: l.index }), goes: None });
    EdgeMenu { x, y, entries }
}

/// The one way in which a slot of a row or column can be divided.
pub fn only_way(s: &Surface, slot: Id) -> Option<Axis> {
    match s.pane_of(slot).and_then(|p| axis_of(&s.pane[&p].line))? {
        Axis::Vertical => Some(Axis::Horizontal),
        Axis::Horizontal => Some(Axis::Vertical),
    }
}

/// What dragging a corner to a point would do: the parts, and the new one.
pub fn corner_split(s: &Surface, placed: &Placed, of: Target, corner: Corner, x: f32, y: f32) -> (Op, Rect, Edge) {
    let zone = of.rect(placed).nearest_edge(x, y);
    // Near the top or bottom edge the cut is vertical, near the sides horizontal; a slot of a row or column has one way only.
    let free = if zone.is_side() { Axis::Horizontal } else { Axis::Vertical };
    let axis = if let Target::Slot(slot) = of { only_way(s, slot).unwrap_or(free) } else { free };
    let new_first = if axis == Axis::Vertical { corner.is_left() } else { corner.is_top() };
    let (op, new) = cut(s, placed, of, axis, new_first, x, y);
    (op, new, zone)
}

/// Something divided at a point, or in the middle where the kind wants it.
pub fn cut(s: &Surface, placed: &Placed, of: Target, axis: Axis, new_first: bool, x: f32, y: f32) -> (Op, Rect) {
    let r = of.rect(placed);
    let far = if axis == Axis::Vertical { (x - r.x) / r.w } else { (y - r.y) / r.h };
    let frac = if s.kind.rules().halves { 0.5 } else { (if new_first { far } else { 1.0 - far }).clamp(0.05, 0.95) };
    let new = match (axis, new_first) {
        (Axis::Vertical, true) => Rect::new(r.x, r.y, r.w * frac, r.h),
        (Axis::Vertical, false) => Rect::new(r.right() - r.w * frac, r.y, r.w * frac, r.h),
        (Axis::Horizontal, true) => Rect::new(r.x, r.y, r.w, r.h * frac),
        (Axis::Horizontal, false) => Rect::new(r.x, r.bottom() - r.h * frac, r.w, r.h * frac),
    };
    (Op::Split { of, axis, new_first, frac }, new)
}

#[derive(Clone, Debug)]
pub enum Held {
    Corner { of: Target, corner: Corner },
    Line { line: Line, x: f32, y: f32, was: Surface },
    /// The right button is down on an edge, and nothing is decided yet.
    Right { line: Line, x: f32, y: f32, since: f64, moved: bool },
    /// The button went down on something that acts when it is let go.
    Button { grip: Grip },
    /// From the menu of an edge: the next click divides what is under the mouse on the level of that edge, if it can be
    /// divided that way.
    Cut { axis: Axis, at: At },
}

/// A right click counts as quick and static up to this long and this far.
pub const QUICK: f64 = 0.25;
pub const STATIC: f32 = 4.0;

#[derive(Clone, Default)]
pub struct Hand {
    pub held: Option<Held>,
    pub menu: Option<EdgeMenu>,
    /// What the mouse is on.
    pub near: Option<Near>,
    was: Mouse,
}

impl Hand {
    /// What the mouse is on. It stays so on the way to a button beyond the border.
    fn find(&self, s: &Surface, placed: &Placed, m: &Mouse) -> Option<Near> {
        let (x, y) = (m.x, m.y);
        let old = self.near.filter(|n| s.slot.contains_key(&n.slot) && s.pane.contains_key(&n.pane) && s.group_of(n.slot) == Some(n.group)).map(|n| Near { x, y, ctrl: m.ctrl, k: m.k, ..n });
        let all = Rect::new(0.0, 0.0, s.w, s.h);
        if s.kind.rules().groups == Groups::Apps && !all.contains(x, y) {
            return None; // a window doesn't see the mouse outside of it
        }
        // A button may lie half on the next slot or box.
        if let Some(old) = old.filter(|old| handles(s, placed, Some(old)).iter().any(|h| !matches!(h.grip, Grip::Line(_)) && h.rect.contains(x, y))) {
            return Some(old);
        }
        let far = |g: Id| distance(placed.group(g), x, y);
        let group = placed.groups.iter().find(|g| g.1.contains(x, y)).map(|g| g.0).or_else(|| {
            let closest = placed.groups.iter().map(|g| g.0).min_by(|a, b| far(*a).total_cmp(&far(*b)));
            old.map(|n| n.group).into_iter().chain(closest).find(|g| far(*g) <= EDGE_REACH.1 / m.k)
        })?;
        let slot = placed.slots.iter().filter(|(id, _)| !matches!(s.slot[id].holds, Holds::Panes(_)) && s.group_of(*id) == Some(group)).min_by(|a, b| distance(a.1, x, y).total_cmp(&distance(b.1, x, y)))?.0;
        // An edge between two slots belongs to the pane that they are in, which may be around the one of the slot.
        let edge = placed.lines.iter().rev().find_map(|l| match l.at {
            At::Line(p) if l.rect.expand(3.0 / m.k).contains(x, y) => Some(p),
            _ => None,
        });
        Some(Near { x, y, ctrl: m.ctrl, k: m.k, slot, pane: edge.or(s.pane_of(slot))?, group })
    }

    /// The handle under the mouse.
    pub fn over(&mut self, s: &Surface, placed: &Placed, m: &Mouse) -> Option<Handle> {
        self.near = self.find(s, placed, m);
        handles(s, placed, Some(self.near.as_ref()?)).into_iter().find(|h| h.rect.contains(m.x, m.y))
    }

    /// The cut that the mouse carries, where what is under it can be divided that way.
    pub fn can_cut(&self, s: &Surface, placed: &Placed, axis: Axis, at: At, x: f32, y: f32) -> Option<(Op, Rect)> {
        let slot = placed.slot_at(x, y).filter(|slot| !matches!(s.slot[slot].holds, Holds::Panes(_)));
        let of = match at {
            At::Groups => Target::Group(placed.groups.iter().find(|g| g.1.contains(x, y))?.0),
            At::Group(_) | At::Inside(_) if s.kind.rules().lines => Target::Pane(s.pane_of(slot?)?),
            _ => Target::Slot(slot.filter(|slot| only_way(s, *slot).is_none_or(|a| a == axis))?),
        };
        Some(cut(s, placed, of, axis, false, x, y))
    }

    /// One step of the mouse. Gives what the user did, if anything; `Move` comes with every step of a drag.
    pub fn step(&mut self, s: &Surface, m: Mouse) -> Option<Op> {
        let was = std::mem::replace(&mut self.was, m);
        let placed = s.place();
        let (left_down, left_up) = (m.left && !was.left, !m.left && was.left);
        let (right_down, right_up) = (m.right && !was.right, !m.right && was.right);
        if left_down || right_down {
            if let Some(menu) = self.menu.take() {
                let does = menu.over(m.x, m.y).filter(|_| left_down).map(|n| menu.entries[n].does.clone());
                return match does {
                    Some(Does::Op(op)) => Some(op),
                    Some(Does::Cut(axis, at)) => {
                        self.held = Some(Held::Cut { axis, at });
                        None
                    }
                    _ => None,
                };
            }
        }
        if let Some(Held::Cut { axis, at }) = self.held {
            if left_down || right_down {
                self.held = None;
                self.was.left = false; // this press is used up
                return self.can_cut(s, &placed, axis, at, m.x, m.y).filter(|_| left_down).map(|(op, _)| op);
            }
            return None;
        }
        if left_down {
            self.held = self.over(s, &placed, &m).map(|h| match h.grip {
                Grip::Corner { of, corner } => Held::Corner { of, corner },
                Grip::Line(line) => Held::Line { line, x: m.x, y: m.y, was: s.clone() },
                grip => Held::Button { grip },
            });
            return None;
        }
        if right_down {
            // An edge, also under a plus button.
            if let Some(line) = placed.lines.iter().rev().find(|l| l.rect.expand(3.0 / m.k).contains(m.x, m.y)) {
                self.held = Some(Held::Right { line: line.clone(), x: m.x, y: m.y, since: m.time, moved: false });
            }
            return None;
        }
        if let Some(Held::Right { line, x, y, since, moved }) = &mut self.held {
            *moved |= (m.x - *x).hypot(m.y - *y) > STATIC;
            if *moved && s.kind == Kind::Menu {
                // In a menu, a drag with the right button moves the edge too, and never a plus button that lies on it.
                // Elsewhere it pans, and belongs to the page, the canvas or the area.
                let (line, x, y) = (line.clone(), *x, *y);
                let by = if line.axis == Axis::Vertical { m.x - x } else { m.y - y };
                let op = Op::Move { at: line.at, path: line.path.clone(), index: line.index, by };
                self.held = Some(Held::Line { line, x, y, was: s.clone() });
                return Some(op);
            }
            if right_up {
                if !*moved && m.time - *since <= QUICK {
                    self.menu = Some(edge_menu(s, &placed, line, m.x, m.y));
                }
                self.held = None;
            }
            return None;
        }
        if let (Some(Held::Line { line, x, y, .. }), true) = (&self.held, m.left || m.right) {
            let by = if line.axis == Axis::Vertical { m.x - x } else { m.y - y };
            return Some(Op::Move { at: line.at, path: line.path.clone(), index: line.index, by });
        }
        if right_up && matches!(self.held, Some(Held::Line { .. })) {
            self.held = None;
        }
        if left_up {
            return match self.held.take()? {
                Held::Corner { of, corner } => {
                    let r = of.rect(&placed);
                    let start = corner.rect_in(&r, 1.0);
                    ((m.x - start.x).hypot(m.y - start.y) > 14.0 / m.k && r.contains(m.x, m.y)).then(|| corner_split(s, &placed, of, corner, m.x, m.y).0)
                }
                Held::Button { grip } => {
                    let still = self.over(s, &placed, &m).is_some_and(|h| h.grip == grip);
                    if let (Grip::More { slot }, true) = (&grip, still) {
                        let entries = offers(s.kind).iter().map(|with| Entry { name: with, does: Does::Op(Op::Fill { slot: *slot, with: Some(with.to_string()) }), goes: None }).collect();
                        self.menu = Some(EdgeMenu { x: m.x, y: m.y, entries });
                        return None;
                    }
                    still.then(|| press(grip)).flatten()
                }
                _ => None,
            };
        }
        None
    }

    /// The surface as it was when the edge was taken hold of: each `Move` starts from there.
    pub fn before_drag(&self) -> Option<&Surface> {
        if let Some(Held::Line { was, .. }) = &self.held { Some(was) } else { None }
    }
}

/// What a button does.
pub fn press(grip: Grip) -> Option<Op> {
    Some(match grip {
        Grip::SlotPlus { slot, side } => Op::AddSlot { slot, side },
        Grip::PanePlus { group, side } | Grip::AreaPlus { group, side } => Op::AddPane { group, side },
        Grip::AppPlus { side } => Op::AddApp { side },
        Grip::BoxPlus { by, side } => Op::AddBox { by, side },
        Grip::Level { group, deeper } => Op::Level { group, deeper },
        Grip::Offer { slot, with } => Op::Fill { slot, with: Some(with.into()) },
        _ => return None,
    })
}
