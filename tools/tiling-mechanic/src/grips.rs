//! What one can take hold of on a surface, and what a hand does with it. The same for menus, boxes and windows.

use crate::tmec::{At, BAR, Holds, Id, Kind, Line, Op, Placed, Surface, axis_of, leaves};
use umodo_layout::tiling::Node;
use umodo_layout::{Axis, Corner, Edge, Rect};

#[derive(Clone, PartialEq, Debug)]
pub enum Grip {
    /// Shares the slot's line with a new slot.
    SlotPlus { slot: Id, side: Edge },
    /// Adds a pane beyond the border.
    PanePlus { pane: Id, side: Edge },
    /// Adds an app area beyond the window's edge.
    AppPlus { side: Edge },
    /// Adds an inner area beyond the window's edge, along one app area.
    AreaPlus { pane: Id, side: Edge },
    Offer { slot: Id, with: &'static str },
    /// Where a slot is too small for its offers, one button opens them as a menu.
    More { slot: Id },
    Corner { slot: Id, corner: Corner },
    AppCorner { app: Id, corner: Corner },
    Line(Line),
}

#[derive(Clone, Debug)]
pub struct Handle {
    pub grip: Grip,
    pub rect: Rect,
}

pub fn offers(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Menu => &["item", "hotkey", "automenu", "category"],
        Kind::StaxBox | Kind::IdexBox => &["text", "table", "picture", "file", "inner area", "app"],
        Kind::Window | Kind::FullWindow => &["Contents", "Page", "Canvas", "Viewer"],
    }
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

/// All the handles of a surface, or only those of one slot and of the slots around it. Edges are always there.
pub fn handles(s: &Surface, placed: &Placed, only: Option<Id>) -> Vec<Handle> {
    let rules = s.kind.rules();
    let mut out: Vec<Handle> = vec![];
    let real = |id: &Id| !matches!(s.slot[id].holds, Holds::Panes(_));
    let near: Option<Vec<Id>> = only.map(|slot| s.around(slot));
    let shown = |slot: &Id| near.as_ref().is_none_or(|near| near.contains(slot));
    if rules.lines {
        for (p, pane) in &s.pane {
            let row = pane.line.leaves();
            let axis = axis_of(&pane.line);
            for (n, slot) in row.iter().enumerate() {
                // The button between two slots belongs to both.
                if !shown(slot) && !row.get(n + 1).is_some_and(shown) {
                    continue;
                }
                let r = placed.slot(*slot);
                for side in Edge::ALL {
                    if axis.is_some_and(|a| a != side.split_axis()) || (side.comes_first() && (n > 0 || !shown(slot))) {
                        continue; // between two slots there is one button, not two
                    }
                    let b = button(r);
                    let between = axis.is_some() && !side.comes_first() && n + 1 < row.len();
                    // Inside the slot, unless it is so low that the buttons in its middle need the room.
                    let inside = if between { -s.gap(At::Line(*p)) / 2.0 } else if if side.is_side() { r.w } else { r.h } > 5.0 * b + 24.0 { b + 2.0 } else { 0.0 };
                    let (x, y) = on_side(r, side, 0.5, -inside);
                    out.push(Handle { grip: Grip::SlotPlus { slot: *slot, side }, rect: around(x, y, b) });
                }
            }
        }
    }
    for side in rules.grows {
        if rules.apps {
            let all = Rect::new(0.0, 0.0, s.w, s.h);
            let (x, y) = on_side(all, *side, 0.25, -10.0);
            out.push(Handle { grip: Grip::AppPlus { side: *side }, rect: around(x, y, 8.0) });
            let there: Vec<&(Id, Rect)> = placed.apps.iter().filter(|(_, r)| match side {
                Edge::Left => r.x < 0.5,
                Edge::Right => r.right() > s.w - 0.5,
                Edge::Top => r.y < 0.5,
                Edge::Bottom => r.bottom() > s.h - 0.5,
            }).collect();
            if let [(app, _)] = there[..] {
                let pane = *leaves(&s.app[app].root).iter().find(|p| s.at_edge(placed.pane(**p), *side)).expect("a pane is there");
                let (x, y) = on_side(all, *side, 0.75, -10.0);
                out.push(Handle { grip: Grip::AreaPlus { pane, side: *side }, rect: around(x, y, 8.0) });
            }
        } else {
            for (p, r) in &placed.panes {
                if s.at_edge(*r, *side) && s.pane[p].line.leaves().iter().any(shown) {
                    let b = button(*r);
                    let (x, y) = on_side(*r, *side, 0.25, b + 2.0);
                    out.push(Handle { grip: Grip::PanePlus { pane: *p, side: *side }, rect: around(x, y, b) });
                }
            }
        }
    }
    keep_apart(&mut out);
    for (slot, r) in placed.slots.iter().filter(|(s, _)| real(s) && shown(s)) {
        if s.slot[slot].holds == Holds::Nothing {
            let list = offers(s.kind);
            let size = if r.h < 44.0 { 18.0 } else { 26.0 };
            let step = size + if r.h < 44.0 { 1.0 } else { 6.0 };
            let across = (((r.w - 34.0) / step).floor() as usize).min(list.len());
            let rows = if across > 0 { list.len().div_ceil(across) } else { 9 };
            if across == 0 || (rows as f32) * step > r.h - 10.0 {
                let (cx, cy) = r.center();
                out.push(Handle { grip: Grip::More { slot: *slot }, rect: around(cx, cy, (r.w.min(r.h) * 0.25).min(9.0)) });
            } else {
                let (cx, cy) = r.center();
                for (n, with) in list.iter().enumerate() {
                    let (row, col) = (n / across, n % across);
                    let in_row = (list.len() - row * across).min(across) as f32;
                    let x = cx + (col as f32 - (in_row - 1.0) / 2.0) * step;
                    let y = cy + (row as f32 - (rows as f32 - 1.0) / 2.0) * step;
                    out.push(Handle { grip: Grip::Offer { slot: *slot, with }, rect: around(x, y, size / 2.0) });
                }
            }
        }
        let size = (r.h.min(r.w) * 0.28).min(12.0);
        for corner in Corner::ALL {
            out.push(Handle { grip: Grip::Corner { slot: *slot, corner }, rect: corner.rect_in(r, size) });
        }
    }
    if rules.apps {
        for (app, r) in &placed.apps {
            for corner in [Corner::TopLeft, Corner::TopRight] {
                out.push(Handle { grip: Grip::AppCorner { app: *app, corner }, rect: corner.rect_in(r, BAR) });
            }
        }
    }
    // Edges last: a button or a corner that lies on one goes first.
    for l in placed.lines.iter().rev() {
        out.push(Handle { rect: l.rect.expand(3.0), grip: Grip::Line(l.clone()) });
    }
    out
}

pub fn overlap(a: &Rect, b: &Rect) -> bool {
    let (ax, ay) = a.center();
    let (bx, by) = b.center();
    (ax - bx).hypot(ay - by) < (a.w + b.w) / 2.0
}

/// Where two plus buttons would lie on each other, one drifts to each side along the edge they share, and the one
/// that adds beyond the border drifts outwards.
fn keep_apart(all: &mut [Handle]) {
    for _ in 0..40 {
        let mut moved = false;
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                if !overlap(&all[i].rect, &all[j].rect) {
                    continue;
                }
                moved = true;
                let (a, b) = (all[i].grip.clone(), all[j].grip.clone());
                let mut push = |n: usize, side: Edge, along: f32, out: f32| {
                    let r = &mut all[n].rect;
                    match side {
                        Edge::Left => { r.x -= out; r.y += along }
                        Edge::Right => { r.x += out; r.y += along }
                        Edge::Top => { r.y -= out; r.x += along }
                        Edge::Bottom => { r.y += out; r.x += along }
                    }
                };
                match (a, b) {
                    (Grip::SlotPlus { side: x, .. }, Grip::SlotPlus { side: y, .. }) => {
                        push(i, x, -1.0, 0.0);
                        push(j, y, 1.0, 0.0);
                    }
                    (Grip::PanePlus { side, .. }, _) => push(i, side, 0.0, 1.0),
                    (_, Grip::PanePlus { side, .. }) => push(j, side, 0.0, 1.0),
                    _ => return,
                }
            }
        }
        if !moved {
            return;
        }
    }
}

// ----- the hand ---------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Default, Debug)]
pub struct Mouse {
    pub x: f32,
    pub y: f32,
    pub left: bool,
    pub right: bool,
    pub ctrl: bool,
    pub time: f64,
}

#[derive(Clone, Debug)]
pub enum Does {
    Op(Op),
    /// The mouse now carries a cut, and a click sets it.
    Cut(Axis),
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
            At::Apps => placed.app(id),
            At::App(_) | At::Inside(_) => placed.pane(id),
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
            entries.push(Entry { name, does: Does::Cut(axis), goes: None });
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

/// What dragging a corner of a slot to a point would do: the parts, and the new one.
pub fn corner_split(s: &Surface, placed: &Placed, slot: Id, corner: Corner, x: f32, y: f32) -> (Op, Rect, Edge) {
    let zone = placed.slot(slot).nearest_edge(x, y);
    // Near the top or bottom edge the cut is vertical, near the sides horizontal; a slot of a row or column has one way only.
    let axis = only_way(s, slot).unwrap_or(if zone.is_side() { Axis::Horizontal } else { Axis::Vertical });
    let new_first = if axis == Axis::Vertical { corner.is_left() } else { corner.is_top() };
    let (op, new) = cut(s, placed, slot, axis, new_first, x, y);
    (op, new, zone)
}

/// A slot divided at a point, or in the middle where the kind wants it.
pub fn cut(s: &Surface, placed: &Placed, slot: Id, axis: Axis, new_first: bool, x: f32, y: f32) -> (Op, Rect) {
    let r = placed.slot(slot);
    let far = if axis == Axis::Vertical { (x - r.x) / r.w } else { (y - r.y) / r.h };
    let frac = if s.kind.rules().halves { 0.5 } else { (if new_first { far } else { 1.0 - far }).clamp(0.05, 0.95) };
    let new = match (axis, new_first) {
        (Axis::Vertical, true) => Rect::new(r.x, r.y, r.w * frac, r.h),
        (Axis::Vertical, false) => Rect::new(r.right() - r.w * frac, r.y, r.w * frac, r.h),
        (Axis::Horizontal, true) => Rect::new(r.x, r.y, r.w, r.h * frac),
        (Axis::Horizontal, false) => Rect::new(r.x, r.bottom() - r.h * frac, r.w, r.h * frac),
    };
    (Op::Split { slot, axis, new_first, frac }, new)
}

#[derive(Clone, Debug)]
pub enum Held {
    Corner { slot: Id, corner: Corner },
    AppCorner { app: Id, corner: Corner },
    Line { line: Line, x: f32, y: f32, was: Surface },
    /// The right button is down on an edge, and nothing is decided yet.
    Right { line: Line, x: f32, y: f32, since: f64, moved: bool },
    /// The button went down on something that acts when it is let go.
    Button { grip: Grip },
    /// From the menu of an edge: the next click divides the slot under the mouse, if it can be divided that way.
    Cut { axis: Axis },
}

/// A right click counts as quick and static up to this long and this far.
pub const QUICK: f64 = 0.25;
pub const STATIC: f32 = 4.0;

#[derive(Clone, Default)]
pub struct Hand {
    pub held: Option<Held>,
    pub menu: Option<EdgeMenu>,
    /// The slot whose handles show.
    pub on: Option<Id>,
    was: Mouse,
}

impl Hand {
    /// What is under the mouse. Only the handles of the slot it is on are there, so that a box isn't full of them; the
    /// slot stays chosen on the way to a button beyond the border.
    pub fn over(&mut self, s: &Surface, placed: &Placed, x: f32, y: f32) -> Option<Handle> {
        if let Some(slot) = placed.slot_at(x, y) {
            let keeps = self.on.filter(|on| s.slot.contains_key(on)).is_some_and(|on| {
                // A button of the slot it was on may lie half on the next one.
                handles(s, placed, Some(on)).iter().any(|h| !matches!(h.grip, Grip::Line(_)) && h.rect.contains(x, y))
            });
            if !keeps {
                self.on = Some(slot);
            }
        }
        self.on = self.on.filter(|on| s.slot.contains_key(on));
        handles(s, placed, self.on.or(Some(0))).into_iter().find(|h| h.rect.contains(x, y))
    }

    /// The cut that the mouse carries, where the slot under it can be divided that way.
    pub fn can_cut(&self, s: &Surface, placed: &Placed, axis: Axis, x: f32, y: f32) -> Option<(Op, Rect)> {
        let slot = placed.slot_at(x, y).filter(|slot| only_way(s, *slot).is_none_or(|a| a == axis))?;
        Some(cut(s, placed, slot, axis, false, x, y))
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
                    Some(Does::Cut(axis)) => {
                        self.held = Some(Held::Cut { axis });
                        None
                    }
                    _ => None,
                };
            }
        }
        if let Some(Held::Cut { axis }) = self.held {
            if left_down || right_down {
                self.held = None;
                self.was.left = false; // this press is used up
                return self.can_cut(s, &placed, axis, m.x, m.y).filter(|_| left_down).map(|(op, _)| op);
            }
            return None;
        }
        if left_down {
            self.held = self.over(s, &placed, m.x, m.y).map(|h| match h.grip {
                Grip::Corner { slot, corner } => Held::Corner { slot, corner },
                Grip::AppCorner { app, corner } => Held::AppCorner { app, corner },
                Grip::Line(line) => Held::Line { line, x: m.x, y: m.y, was: s.clone() },
                grip => Held::Button { grip },
            });
            return None;
        }
        if right_down {
            if let Some(Handle { grip: Grip::Line(line), .. }) = handles(s, &placed, Some(0)).into_iter().find(|h| matches!(h.grip, Grip::Line(_)) && h.rect.contains(m.x, m.y)) {
                self.held = Some(Held::Right { line, x: m.x, y: m.y, since: m.time, moved: false });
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
                Held::Corner { slot, corner } => {
                    let r = placed.slot(slot);
                    let start = corner.rect_in(&r, 1.0);
                    ((m.x - start.x).hypot(m.y - start.y) > 14.0 && r.contains(m.x, m.y)).then(|| corner_split(s, &placed, slot, corner, m.x, m.y).0)
                }
                Held::AppCorner { app, corner } => {
                    let r = placed.app(app);
                    let zone = r.nearest_edge(m.x, m.y);
                    let axis = if zone.is_side() { Axis::Horizontal } else { Axis::Vertical };
                    let new_first = if axis == Axis::Vertical { corner.is_left() } else { corner.is_top() };
                    let far = if axis == Axis::Vertical { (m.x - r.x) / r.w } else { (m.y - r.y) / r.h };
                    (far > 0.05 && far < 0.95).then_some(Op::SplitApp { app, axis, new_first, frac: if new_first { far } else { 1.0 - far } })
                }
                Held::Button { grip } => {
                    let still = self.over(s, &placed, m.x, m.y).is_some_and(|h| h.grip == grip);
                    if let (Grip::More { slot }, true) = (&grip, still) {
                        let entries = offers(s.kind).iter().map(|with| Entry { name: with, does: Does::Op(Op::Fill { slot: *slot, with: Some(with.to_string()) }), goes: None }).collect();
                        self.menu = Some(EdgeMenu { x: m.x, y: m.y, entries });
                        return None;
                    }
                    still.then(|| press(grip, m.ctrl)).flatten()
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
pub fn press(grip: Grip, ctrl: bool) -> Option<Op> {
    Some(match grip {
        Grip::SlotPlus { slot, side } => Op::AddSlot { slot, side },
        Grip::PanePlus { pane, side } => Op::AddPane { pane, side, whole: ctrl },
        Grip::AppPlus { side } => Op::AddApp { side },
        Grip::AreaPlus { pane, side } => Op::AddPane { pane, side, whole: true },
        Grip::Offer { slot, with } => Op::Fill { slot, with: Some(with.into()) },
        _ => return None,
    })
}
