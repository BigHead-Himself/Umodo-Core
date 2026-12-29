//! What one can take hold of on a surface, and what a hand does with it. The same for menus, boxes and windows.
//!
//! Plus bullets add and divide. They only show after a tap on Shift, and belong to what is active. A click on one adds
//! something on its side, and dragging it inwards divides what it belongs to. A circle instead of a bullet says that what
//! comes stays in the row or column that is there.
//! What is added goes along the longest edge that this side is a part of. With vkc0 held (the key left of 1), only along
//! the side itself, in the room of the one whose bullet it is. A line shows that edge while the mouse is on the bullet.
//! The sign on it says who makes room: with a plus nobody does, the surface grows; with a ÷ something that is there gets
//! smaller. The same goes for a drag inwards: where there is no room for two on top of each other, what is there keeps its
//! size and the new part comes on top of that, and so the bullet that is dragged has a plus.
//!
//! In menus and boxes, a click with the right button opens a menu while bullets show: it copies or cuts the slot, pane or
//! box that is active, and puts what was copied in the place of another one.

use crate::surface::{At, Clip, Groups, Holds, Id, Kind, Line, Op, Placed, Surface, Target, axis_of, span};
use std::sync::Arc;
use crate::geom::{Axis, Edge, Rect};

/// How large a bullet is, in pixels of the screen.
pub const BULLET: f32 = 20.0;
/// How large the place is where it can be clicked.
pub const HIT: f32 = 26.0;
/// How far bullets stay from each other. Each is half of that away from its edge, so also across the edge.
pub const GAP: f32 = 4.0;
/// A tap on Shift takes at most this many seconds, wherever the mouse goes meanwhile.
pub const TAP: f64 = 0.35;
/// A click with the right button counts as quick up to this many seconds, and as static up to this many pixels. With the
/// left button on a bullet, more than that is a drag.
pub const QUICK: f64 = 0.25;
pub const STATIC: f32 = 4.0;
/// How far around a surface it is still the one that the mouse is at.
pub const AROUND: f32 = 30.0;
/// While bullets show, how far the mouse can leave a pane before another one is active: those of a pane are outside of it.
pub const SLACK: f32 = GAP / 2.0 + BULLET + (HIT - BULLET) / 2.0;

/// How far from an outer border it can be taken hold of, to either side.
pub const BORDER: f32 = 5.0;

/// Whose bullets show at once: those of the active pane (in a window: the active app area), or those of every pane of the
/// active box. Those of the box itself always do, and of the slots only those of the active one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scope {
    #[default]
    Pane,
    Box,
}

/// The three levels, each with a color of its own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    /// Mint: a pane, or an app area.
    Pane,
    /// Blue: a box. A menu and a window are one box each and never get another, so they have no blue.
    Box,
    /// Purple: a slot, or an inner area.
    Slot,
}

/// Whether a slot is divided across the row or column that it is in, so that its pane becomes two or three.
pub fn divides_pane(s: &Surface, of: Target, side: Edge) -> bool {
    let Target::Slot(slot) = of else { return false };
    s.pane_of(slot).and_then(|p| axis_of(&s.pane[&p].line)).is_some_and(|a| a != side.split_axis())
}

/// Whether what comes stays in the row or column that the slot is in.
fn stays_in_line(s: &Surface, of: Target, side: Edge) -> bool {
    let Target::Slot(slot) = of else { return false };
    s.pane_of(slot).and_then(|p| axis_of(&s.pane[&p].line)) == Some(side.split_axis())
}

pub fn level(kind: Kind, of: Target) -> Level {
    match of {
        Target::Slot(_) => Level::Slot,
        Target::Group(_) if kind.rules().groups == Groups::Boxes => Level::Box,
        _ => Level::Pane,
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Grip {
    /// A plus bullet at one side of a box or app area, a pane, a slot or inner area.
    Bullet { of: Target, side: Edge },
    /// In the heading of a box: makes it a child of the one before it, or takes it out of its parent.
    Level { group: Id, deeper: bool },
    Offer { slot: Id, with: &'static str },
    /// Where a slot is too small for its offers, one button opens them as a menu.
    More { slot: Id },
    Line(Line),
    /// The outer border of a menu, a window or a box on a canvas: a side, or a corner where two meet. On a page, the lower
    /// border of the last boxes.
    Border { x: Option<Edge>, y: Option<Edge> },
}

#[derive(Clone, Debug)]
pub struct Handle {
    pub grip: Grip,
    /// Where it shows.
    pub rect: Rect,
    /// Where it can be clicked.
    pub hit: Rect,
    /// Where the round side of a bullet points.
    pub points: Edge,
    /// A circle instead of a bullet.
    pub round: bool,
    /// A click only goes along its own side, since vkc0 is held and the edge is longer.
    pub short: bool,
    /// From where to where the edge goes at which a click adds something.
    pub edge: (f32, f32),
    /// A click makes something smaller that is there: a ÷ instead of a plus.
    pub squeezes: bool,
}

impl Handle {
    fn new(grip: Grip, rect: Rect) -> Handle {
        Handle { grip, rect, hit: rect, points: Edge::Top, round: false, short: false, edge: (0.0, 0.0), squeezes: false }
    }
    pub fn is_bullet(&self) -> bool {
        matches!(self.grip, Grip::Bullet { .. })
    }
    /// What a click on a bullet does.
    pub fn click(&self) -> Option<Op> {
        let Grip::Bullet { of: by, side } = self.grip else { return None };
        Some(if self.short { Op::AddShort { by, side } } else { Op::Add { by, side } })
    }
}

/// What is active: the slot under the mouse and what it is in, or the last one if the mouse is on none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Focus {
    pub slot: Id,
    pub pane: Id,
    pub group: Id,
}

impl Focus {
    pub fn on(s: &Surface, slot: Id) -> Option<Focus> {
        let pane = s.pane_of(slot)?;
        Some(Focus { slot, pane, group: s.home(pane)? })
    }
    fn there(&self, s: &Surface) -> bool {
        s.slot.contains_key(&self.slot) && Focus::on(s, self.slot) == Some(*self)
    }
}

/// Where the mouse is, and what it is on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Near {
    pub x: f32,
    pub y: f32,
    /// How many pixels of the screen one of the surface is: handles keep their size on a surface that is shown smaller.
    pub k: f32,
    pub on: Focus,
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

fn square((x, y): (f32, f32), size: f32) -> Rect {
    Rect::new(x - size / 2.0, y - size / 2.0, size, size)
}

/// The middle of a side of a rectangle, `out` pixels beyond it.
pub fn on_side(r: Rect, side: Edge, out: f32) -> (f32, f32) {
    let (x, y) = r.center();
    match side {
        Edge::Left => (r.x - out, y),
        Edge::Right => (r.right() + out, y),
        Edge::Top => (x, r.y - out),
        Edge::Bottom => (x, r.bottom() + out),
    }
}

/// The slot beside this one in its row or column, on that side.
fn next_in_line(s: &Surface, slot: Id, side: Edge) -> Option<Id> {
    let line = &s.pane[&s.pane_of(slot)?].line;
    if axis_of(line) != Some(side.split_axis()) {
        return None;
    }
    let all = line.leaves();
    let n = all.iter().position(|s| *s == slot)?;
    if side.comes_first() { n.checked_sub(1).map(|n| all[n]) } else { all.get(n + 1).copied() }
}

/// The bullets that show while something is active. Only those that would do something when they are clicked. With `short`
/// (vkc0 held), what they add goes along their own side only.
pub fn bullets(s: &Surface, placed: &Placed, on: &Focus, scope: Scope, short: bool, k: f32) -> Vec<Handle> {
    let rules = s.kind.rules();
    let px = 1.0 / k;
    let size = BULLET * px;
    // From its edge to the middle of a bullet.
    let away = (BULLET + GAP) / 2.0 * px;
    let mut of: Vec<Target> = vec![];
    if rules.lines {
        let panes = if scope == Scope::Pane { vec![on.pane] } else { s.group[&on.group].panes.leaves() };
        if rules.groups == Groups::Boxes {
            of.push(Target::Group(on.group));
        }
        of.extend(panes.iter().map(|p| Target::Pane(*p)));
    } else {
        let apps = if scope == Scope::Pane { vec![on.group] } else { s.groups.leaves() };
        of.extend(apps.iter().map(|g| Target::Group(*g)));
    }
    of.push(Target::Slot(on.slot));
    let mut out = vec![];
    for of in of {
        let r = of.rect(placed);
        for side in Edge::ALL {
            let mut points = side;
            let at = if let Target::Slot(slot) = of {
                points = side.opposite();
                match next_in_line(s, slot, side) {
                    // Right between the two.
                    Some(next) => on_side(r, side, gap_to(r, placed.slot(next), side) / 2.0),
                    None => on_side(r, side, -away),
                }
            } else if s.kind == Kind::FullWindow {
                // A maximized window has no room outside of it, and between two app areas it is the same, to look alike.
                points = side.opposite();
                on_side(r, side, -away)
            } else {
                on_side(r, side, away)
            };
            if let Some((op, next, edge)) = s.click(of, side, short) {
                let (short, squeezes) = (matches!(op, Op::AddShort { .. }), s.squeezed_in(placed, &next));
                out.push(Handle { grip: Grip::Bullet { of, side }, rect: square(at, size), hit: square(at, HIT * px), points, round: stays_in_line(s, of, side), short, edge, squeezes });
            }
        }
    }
    spread(s.kind, placed, out, GAP * px)
}

/// The gap between one and the next one on that side.
fn gap_to(a: Rect, b: Rect, side: Edge) -> f32 {
    match side {
        Edge::Left => a.x - b.right(),
        Edge::Right => b.x - a.right(),
        Edge::Top => a.y - b.bottom(),
        Edge::Bottom => b.y - a.bottom(),
    }
}

pub fn overlap(a: &Rect, b: &Rect) -> bool {
    a.right().min(b.right()) - a.x.max(b.x) > 0.01 && a.bottom().min(b.bottom()) - a.y.max(b.y) > 0.01
}

/// Whether two are closer than that.
pub fn close(a: &Rect, b: &Rect, gap: f32) -> bool {
    overlap(&a.expand(gap - 0.02), b)
}

/// Keeps bullets apart. Those of a pane and its box at the same place sit side by side, mint first. In a slot without room
/// for two on top of each other (or side by side), the two purple ones at opposite sides give way to each other, the same
/// each. Otherwise purple gives way, along its edge.
fn spread(kind: Kind, placed: &Placed, mut all: Vec<Handle>, gap: f32) -> Vec<Handle> {
    let of = |h: &Handle| if let Grip::Bullet { of, side } = h.grip { (of, side) } else { unreachable!() };
    let rank = |h: &Handle| level(kind, of(h).0);
    all.sort_by_key(rank);
    let slide = |h: &mut Handle, by: f32| {
        let (x, y) = if of(h).1.is_side() { (0.0, by) } else { (by, 0.0) };
        for r in [&mut h.rect, &mut h.hit] {
            (r.x, r.y) = (r.x + x, r.y + y);
        }
    };
    for b in 0..all.len() {
        let side = of(&all[b]).1;
        let other = match rank(&all[b]) {
            Level::Box => (0..b).find(|m| rank(&all[*m]) == Level::Pane && of(&all[*m]).1 == side),
            Level::Slot => (0..b).find(|m| rank(&all[*m]) == Level::Slot && of(&all[*m]).1 == side.opposite()),
            Level::Pane => None,
        };
        let Some(m) = other.filter(|m| close(&all[*m].rect, &all[b].rect, gap)) else { continue };
        let at = |h: &Handle| if side.is_side() { h.rect.y } else { h.rect.x };
        let (first, second) = if at(&all[m]) <= at(&all[b]) + 0.5 { (m, b) } else { (b, m) };
        let by = (all[b].rect.w + gap - (at(&all[second]) - at(&all[first]))) / 2.0;
        slide(&mut all[first], -by);
        slide(&mut all[second], by);
    }
    let mut out: Vec<Handle> = vec![];
    for h in all {
        let (of, side) = of(&h);
        let r = of.rect(placed);
        // One pixel to one side, one to the other, two, and so on. In a tiny slot that can be past the ends of its edge, by
        // three others at most.
        let far = (if side.is_side() { r.h } else { r.w } + h.rect.w) / 2.0 + 3.0 * (h.rect.w + gap);
        let step = h.rect.w / BULLET;
        let free = (0..=(2.0 * far / step) as i32).map(|n| (n + 1) / 2 * if n % 2 == 0 { -1 } else { 1 }).find_map(|n| {
            let mut h = h.clone();
            slide(&mut h, n as f32 * step);
            out.iter().all(|o| !close(&o.rect, &h.rect, gap)).then_some(h)
        });
        out.extend(free);
    }
    out
}

/// The other handles that show, or without `near` all that there can be. Edges are always there.
pub fn handles(s: &Surface, placed: &Placed, near: Option<&Near>) -> Vec<Handle> {
    let rules = s.kind.rules();
    let mut out: Vec<Handle> = vec![];
    let px = near.map_or(1.0, |n| 1.0 / n.k);
    if rules.groups == Groups::Boxes {
        for (group, r) in &placed.groups {
            let head = Rect::new(r.x, r.y, r.w, rules.bar);
            if near.is_some_and(|n| !head.contains(n.x, n.y)) {
                continue;
            }
            for (deeper, x) in [(false, r.right() - 40.0), (true, r.right() - 22.0)] {
                if s.can_level(*group, deeper) {
                    out.push(Handle::new(Grip::Level { group: *group, deeper }, square((x, r.y + rules.bar / 2.0), 16.0)));
                }
            }
        }
    }
    for (slot, r) in placed.slots.iter().filter(|(slot, _)| near.is_none_or(|n| n.on.slot == *slot)) {
        if s.slot[slot].holds == Holds::Nothing {
            let list = offers(s.kind);
            let size = if r.h < 44.0 { 18.0 } else { 26.0 };
            let step = size + if r.h < 44.0 { 1.0 } else { 6.0 };
            let across = (((r.w - 34.0) / step).floor().max(0.0) as usize).min(list.len());
            let rows = if across > 0 { list.len().div_ceil(across) } else { 9 };
            let (cx, cy) = r.center();
            if across == 0 || (rows as f32) * step > r.h - 10.0 {
                out.push(Handle::new(Grip::More { slot: *slot }, square((cx, cy), (r.w.min(r.h) * 0.5).min(18.0))));
            } else {
                for (n, with) in list.iter().enumerate() {
                    let (row, col) = (n / across, n % across);
                    let in_row = (list.len() - row * across).min(across) as f32;
                    let x = cx + (col as f32 - (in_row - 1.0) / 2.0) * step;
                    let y = cy + (row as f32 - (rows as f32 - 1.0) / 2.0) * step;
                    out.push(Handle::new(Grip::Offer { slot: *slot, with }, square((x, y), size)));
                }
            }
        }
    }
    // Edges last: a button that lies on one goes first.
    for l in placed.lines.iter().rev() {
        out.push(Handle::new(Grip::Line(l.clone()), l.rect.expand(3.0 * px)));
    }
    out
}

/// The outer border at a point, if it can be dragged there. `None` for an axis: not at such a side.
pub fn border_at(s: &Surface, placed: &Placed, x: f32, y: f32, k: f32) -> Option<Grip> {
    let near = BORDER / k;
    let within = |a: f32, to: f32| a > -near && a < to + near;
    if s.kind == Kind::FullWindow || !within(x, s.w) || !within(y, s.h) {
        return None;
    }
    if s.kind.rules().groups == Groups::Boxes {
        let there = (y - s.h).abs() < near && placed.groups.iter().any(|(_, r)| r.bottom() > s.h - 0.5 && x >= r.x && x <= r.right());
        return there.then_some(Grip::Border { x: None, y: Some(Edge::Bottom) });
    }
    // A corner reaches a little further than a side.
    let side = |a: f32, to: f32, near: f32, sides: [Edge; 2]| if a.abs() < near.min(to / 2.0) { Some(sides[0]) } else if (a - to).abs() < near.min(to / 2.0) { Some(sides[1]) } else { None };
    let (across, down) = ([Edge::Left, Edge::Right], [Edge::Top, Edge::Bottom]);
    let at = (side(x, s.w, near, across), side(y, s.h, near, down));
    let (x, y) = match at {
        (None, None) => return None,
        (Some(e), None) => (Some(e), side(y, s.h, 2.0 * near, down)),
        (None, Some(e)) => (side(x, s.w, 2.0 * near, across), Some(e)),
        both => both,
    };
    Some(Grip::Border { x, y })
}

/// The one of several handles that a point is on: the closest bullet, or else the first of the others.
pub fn pick(all: &[Handle], x: f32, y: f32) -> Option<usize> {
    let there = |n: &usize| all[*n].hit.contains(x, y);
    let far = |n: &usize| { let c = all[*n].rect.center(); (c.0 - x).hypot(c.1 - y) };
    (0..all.len()).filter(|n| all[*n].is_bullet() && there(n)).min_by(|a, b| far(a).total_cmp(&far(b))).or_else(|| (0..all.len()).find(there))
}

// ----- the hand ---------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Mouse {
    pub x: f32,
    pub y: f32,
    pub left: bool,
    pub right: bool,
    pub ctrl: bool,
    /// The key left of 1.
    pub vkc0: bool,
    /// How many pixels of the screen one of the surface is.
    pub k: f32,
    pub time: f64,
}

impl Default for Mouse {
    fn default() -> Mouse {
        Mouse { x: -999.0, y: -999.0, left: false, right: false, ctrl: false, vkc0: false, k: 1.0, time: 0.0 }
    }
}

/// Tells a tap on Shift from all else that is done with that key: pressed and released quickly, and nothing else pressed
/// in between, since that would be a capital letter, or a click with Shift held.
#[derive(Clone, Copy, Default, Debug)]
pub struct Tap {
    down: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Down,
    Up,
    /// Another key, a mouse button, the wheel.
    Other,
}

impl Tap {
    /// True when a tap is complete.
    pub fn step(&mut self, key: Key, time: f64) -> bool {
        match key {
            Key::Down => self.down = Some(time),
            Key::Other => self.down = None,
            Key::Up => return self.down.take().is_some_and(|since| time - since <= TAP),
        }
        false
    }
}

#[derive(Clone, Debug)]
pub enum Does {
    Op(Op),
    /// The mouse now carries a cut for what is on that level, and a click sets it.
    Cut(Axis, At),
    /// Copies something, and with `cut` takes it out too.
    Copy { of: Target, cut: bool },
    /// Greyed out.
    Nothing,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: &'static str,
    pub does: Does,
    /// What would be taken.
    pub goes: Option<Rect>,
    /// What it is about, if that stays.
    pub on: Option<(Rect, Level)>,
    /// Why it is greyed out.
    pub says: Option<&'static str>,
}

impl Entry {
    fn new(name: &'static str, does: Does) -> Entry {
        Entry { name, does, goes: None, on: None, says: None }
    }
}

/// The menu of an edge, of an empty slot, or of what is active.
#[derive(Clone, Debug)]
pub struct EdgeMenu {
    pub x: f32,
    pub y: f32,
    /// How many pixels of the screen one of the surface is: a menu has the same size on all.
    pub k: f32,
    pub entries: Vec<Entry>,
}

pub const ENTRY: (f32, f32) = (150.0, 26.0);

impl EdgeMenu {
    pub fn rect(&self, n: usize) -> Rect {
        Rect::new(self.x, self.y + n as f32 * ENTRY.1 / self.k, ENTRY.0 / self.k, ENTRY.1 / self.k)
    }
    /// Moves it to where all of it can be seen.
    fn keep_in(mut self, room: Option<Rect>) -> EdgeMenu {
        if let Some(room) = room {
            let (edge, size) = (6.0 / self.k, (ENTRY.0 / self.k, self.entries.len() as f32 * ENTRY.1 / self.k));
            self.x = self.x.min(room.right() - size.0 - edge).max(room.x + edge);
            self.y = self.y.min(room.bottom() - size.1 - edge).max(room.y + edge);
        }
        self
    }
    pub fn over(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.entries.len()).find(|n| self.rect(*n).contains(x, y))
    }
}

/// The menu of an edge, at the place where it was clicked. "Join Right" as in Blender: what is at the left grows to the
/// right, over the part of the other one that is beside it.
pub fn edge_menu(s: &Surface, placed: &Placed, l: &Line, x: f32, y: f32, k: f32) -> EdgeMenu {
    let side_by_side = l.axis == Axis::Vertical;
    let (_, sides) = s.beside_seam(l.at, &l.path, l.index, placed).expect("an edge");
    let at = if side_by_side { y } else { x };
    let along = if side_by_side { Axis::Horizontal } else { Axis::Vertical };
    let far = |r: Rect| { let (from, to) = span(r, along); (from - at).max(at - to).max(0.0) };
    let [before, after] = sides.map(|all| all.into_iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).expect("something at the edge").0);
    // What wouldn't work is greyed out.
    let works = |op: Op| if s.can(&op) { Does::Op(op) } else { Does::Nothing };
    let join = |forward: bool| {
        let (grow, into) = if forward { (before, after) } else { (after, before) };
        let name = match (side_by_side, forward) {
            (true, true) => "Join Right",
            (true, false) => "Join Left",
            (false, true) => "Join Down",
            (false, false) => "Join Up",
        };
        let does = works(Op::Join { at: l.at, grow, into });
        let goes = if matches!(does, Does::Op(_)) { s.takes(l.at, grow, into, placed) } else { None };
        Entry { goes, ..Entry::new(name, does) }
    };
    let mut entries: Vec<Entry> = [("Vertical Split", Axis::Vertical), ("Horizontal Split", Axis::Horizontal)].map(|(name, axis)| Entry::new(name, Does::Cut(axis, l.at))).into();
    entries.extend(if side_by_side { [join(true), join(false)] } else { [join(false), join(true)] });
    entries.push(Entry::new("Swap", works(Op::Swap { at: l.at, path: l.path.clone(), index: l.index })));
    EdgeMenu { x, y, k, entries }
}

/// What a level is called where the user reads it.
pub fn word(of: Target) -> &'static str {
    match of {
        Target::Slot(_) => "Slot",
        Target::Pane(_) => "Pane",
        Target::Group(_) => "Box",
    }
}

/// Why something that was copied can't go somewhere, if it can't.
pub fn refuses(s: &Surface, into: Target, clip: &Arc<Clip>) -> Option<&'static str> {
    if !s.suits(clip) {
        return Some(if clip.from.kind == Kind::Menu { "This was copied from a menu." } else { "This was copied from a box." });
    }
    (!s.can(&Op::Paste { into, clip: clip.clone() })).then_some("The destination is too small.")
}

/// The one of what is active that is on the level of what was copied.
pub fn same_level(on: &Focus, clip: &Clip) -> Target {
    match clip.of {
        Target::Slot(_) => Target::Slot(on.slot),
        Target::Pane(_) => Target::Pane(on.pane),
        Target::Group(_) => Target::Group(on.group),
    }
}

/// The menu of what is active, in menus and boxes: what was copied goes there, which is called Paste if that is empty and
/// Replace if it isn't, and each of the three can be copied or cut.
pub fn place_menu(s: &Surface, placed: &Placed, on: &Focus, clip: Option<&Arc<Clip>>, x: f32, y: f32, k: f32) -> EdgeMenu {
    let mut entries = vec![];
    if let Some(clip) = clip {
        let into = same_level(on, clip);
        let name = match (into, s.is_empty(into)) {
            (Target::Slot(_), true) => "Paste Slot",
            (Target::Slot(_), false) => "Replace Slot",
            (Target::Pane(_), true) => "Paste Pane",
            (Target::Pane(_), false) => "Replace Pane",
            (Target::Group(_), true) => "Paste Box",
            (Target::Group(_), false) => "Replace Box",
        };
        let says = refuses(s, into, clip);
        let does = if says.is_none() { Does::Op(Op::Paste { into, clip: clip.clone() }) } else { Does::Nothing };
        entries.push(Entry { says, on: Some((into.rect(placed), level(s.kind, into))), ..Entry::new(name, does) });
    }
    let all = if s.kind == Kind::Menu { [["Copy Slot", "Copy Pane", "Copy Menu"], ["Cut Slot", "Cut Pane", "Cut Menu"]] } else { [["Copy Slot", "Copy Pane", "Copy Box"], ["Cut Slot", "Cut Pane", "Cut Box"]] };
    for (names, cut) in all.into_iter().zip([false, true]) {
        for (name, of) in names.into_iter().zip([Target::Slot(on.slot), Target::Pane(on.pane), Target::Group(on.group)]) {
            let r = of.rect(placed);
            entries.push(if !s.can_take(of) {
                Entry { says: Some("Not in this demo."), ..Entry::new(name, Does::Nothing) }
            } else if cut {
                Entry { goes: Some(r), ..Entry::new(name, Does::Copy { of, cut }) }
            } else {
                Entry { on: Some((r, level(s.kind, of))), ..Entry::new(name, Does::Copy { of, cut }) }
            });
        }
    }
    EdgeMenu { x, y, k, entries }
}

/// What a bullet divides that is dragged to a point, and on which side the new part is. The bullet between two slots
/// divides the one into which it is dragged.
pub fn aim(s: &Surface, placed: &Placed, of: Target, side: Edge, x: f32, y: f32) -> Option<(Target, Edge)> {
    if of.rect(placed).contains(x, y) {
        return Some((of, side));
    }
    let Target::Slot(slot) = of else { return None };
    next_in_line(s, slot, side).filter(|n| placed.slot(*n).contains(x, y)).map(|n| (Target::Slot(n), side.opposite()))
}

/// What the mouse divides, and how: nothing if that is too small for two.
pub struct Cut {
    pub of: Target,
    pub side: Edge,
    pub to: Option<(Op, Rect)>,
}

#[derive(Clone, Debug)]
pub enum Held {
    /// A bullet as it was when it was taken, and whether the mouse has moved so far that it is a drag.
    Bullet { of: Target, side: Edge, handle: Handle, x: f32, y: f32, moved: bool },
    /// An outer border, and where the mouse took hold of it. Until it lets go, points are counted from where the surface
    /// began then.
    Border { sides: (Option<Edge>, Option<Edge>), x: f32, y: f32, was: Surface },
    Line { line: Line, x: f32, y: f32, was: Surface },
    /// The right button is down on an edge, and nothing is decided yet.
    Right { line: Line, x: f32, y: f32, since: f64, moved: bool },
    /// The right button is down on something in tiling mode, whose menu opens if it is let go quickly and in place.
    Ask { x: f32, y: f32, since: f64, moved: bool },
    /// The button went down on something that acts when it is let go.
    Button { grip: Grip },
    /// From the menu of an edge: the next click divides what is under the mouse on the level of that edge.
    Cut { axis: Axis, at: At },
}

#[derive(Clone, Default)]
pub struct Hand {
    pub held: Option<Held>,
    pub menu: Option<EdgeMenu>,
    /// What the mouse is on.
    pub near: Option<Near>,
    /// What is active. It stays so when the mouse leaves the surface.
    pub focus: Option<Focus>,
    /// Whether the bullets show: a tap on Shift turns that on and off, and what is done with a bullet turns it off.
    pub bullets: bool,
    pub scope: Scope,
    /// What was copied last, on any surface.
    pub clip: Option<Arc<Clip>>,
    /// The part of the surface that can be seen, in which a menu has to be.
    pub room: Option<Rect>,
    /// Whether vkc0 is held.
    pub vkc0: bool,
    /// Whoever shows the surface has buttons of its own for the levels of boxes and for what empty slots are filled with.
    pub plain: bool,
    was: Mouse,
}

impl Hand {
    /// A hand that holds nothing, with the bullets as they are.
    pub fn free(&self) -> Hand {
        Hand { bullets: self.bullets, scope: self.scope, clip: self.clip.clone(), plain: self.plain, ..Hand::default() }
    }

    /// What Ctrl+C and Ctrl+X are about, in menus and boxes: a box if the mouse is on its heading, a slot if it is inside
    /// of one, and a pane if it is at an edge of that, also between two slots, where it can't be told which one is meant.
    pub fn pointed(s: &Surface, placed: &Placed, x: f32, y: f32, k: f32) -> Option<Target> {
        let rules = s.kind.rules();
        let on = Hand::under(s, placed, x, y, k).filter(|_| rules.lines)?;
        let r = placed.group(on.group);
        if Rect::new(r.x, r.y, r.w, rules.bar).contains(x, y) {
            return Some(Target::Group(on.group));
        }
        let r = placed.pane(on.pane);
        let near = BORDER / k;
        if !r.expand(near).contains(x, y) {
            return None;
        }
        let r = placed.slot(on.slot);
        let inside = r.expand(-near.min(r.w.min(r.h) / 4.0));
        Some(if inside.contains(x, y) { Target::Slot(on.slot) } else { Target::Pane(on.pane) })
    }

    /// Copies something, and gives the change if it is cut too.
    pub fn copy(&mut self, s: &Surface, of: Target, cut: bool) -> Option<Op> {
        self.clip = Some(Arc::new(Clip { of, from: s.clone(), cut }));
        cut.then_some(Op::TakeOut { of })
    }

    /// What the mouse is on, whatever was active before.
    pub fn under(s: &Surface, placed: &Placed, x: f32, y: f32, k: f32) -> Option<Focus> {
        let far = |r: &Rect| distance(*r, x, y);
        let closest = |all: &[(Id, Rect)]| all.iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))).copied();
        if s.kind.rules().groups == Groups::Apps && !Rect::new(0.0, 0.0, s.w, s.h).contains(x, y) {
            return None; // a window doesn't see the mouse outside of it
        }
        let (group, r) = closest(&placed.groups)?;
        if far(&r) > AROUND / k {
            return None;
        }
        let slots: Vec<(Id, Rect)> = placed.slots.iter().filter(|(id, _)| s.group_of(*id) == Some(group)).copied().collect();
        Focus::on(s, closest(&slots)?.0)
    }

    /// Works out what is active. While bullets show, that stays so on the way to one, since those of a pane are outside
    /// of it, unless `now` is set.
    fn look(&mut self, s: &Surface, placed: &Placed, m: &Mouse, now: bool) {
        let (x, y, k) = (m.x, m.y, m.k);
        self.vkc0 = m.vkc0;
        let under = Hand::under(s, placed, x, y, k);
        let old = self.focus.filter(|f| f.there(s));
        let first = || placed.slots.first().and_then(|s1| Focus::on(s, s1.0));
        let stays = |old: &Focus| {
            let Some(new) = under else { return true };
            if now {
                return false;
            }
            // Those between two slots reach into the other one.
            if pick(&bullets(s, placed, old, self.scope, self.vkc0, k), x, y).is_some() {
                return true;
            }
            if new.pane == old.pane || (!s.kind.rules().lines && new.group == old.group) {
                return false;
            }
            let r = placed.slot(new.slot);
            // Never as far as the middle of the other one, however small it is.
            let own = if s.kind.rules().lines { placed.pane(old.pane) } else { placed.group(old.group) };
            distance(own, x, y) <= (SLACK / k).min(r.w.min(r.h) * 0.45)
        };
        self.focus = match old {
            Some(old) if self.bullets && stays(&old) => Some(old),
            _ => under.or(old).or_else(first),
        };
        self.near = under.and(self.focus).map(|on| Near { x, y, k, on });
    }

    /// The active pane, box or app area: while bullets show, also if the mouse isn't on it.
    pub fn active(&self) -> Option<Focus> {
        if self.bullets { self.focus } else { self.near.map(|n| n.on) }
    }

    /// All that shows now and can be taken hold of. While bullets show, menus and boxes have no buttons at the middle of
    /// their empty slots.
    pub fn shows(&self, s: &Surface, placed: &Placed, k: f32) -> Vec<Handle> {
        let mut out = match self.focus.filter(|f| self.bullets && f.there(s)) {
            Some(on) => bullets(s, placed, &on, self.scope, self.vkc0, k),
            None => vec![],
        };
        let n = out.len();
        // Bullets lie over what else there is.
        if let Some(near) = self.near.filter(|n| n.on.there(s)) {
            out.extend(handles(s, placed, Some(&near)));
        }
        let (lit, rest) = out.split_at(n);
        let under = |h: &Handle| !matches!(h.grip, Grip::Line(_)) && lit.iter().any(|b| overlap(&b.rect, &h.rect));
        // The buttons at the middle of an empty slot go together, instead of leaving holes.
        let offer = |h: &Handle| matches!(h.grip, Grip::Offer { .. });
        let none = rest.iter().any(|h| offer(h) && under(h));
        let gone = |h: &Handle| (self.bullets && s.kind.rules().lines || self.plain) && matches!(h.grip, Grip::Offer { .. } | Grip::More { .. }) || self.plain && matches!(h.grip, Grip::Level { .. });
        let mut stays: Vec<bool> = rest.iter().map(|h| !under(h) && !(none && offer(h)) && !gone(h)).collect();
        stays.splice(0..0, vec![true; n]);
        let mut stays = stays.into_iter();
        out.retain(|_| stays.next().unwrap());
        out
    }

    /// The handle under the mouse.
    pub fn over(&mut self, s: &Surface, placed: &Placed, m: &Mouse) -> Option<Handle> {
        self.look(s, placed, m, false);
        let all = self.shows(s, placed, m.k);
        let n = pick(&all, m.x, m.y);
        // An inner edge ends at the border, and there it goes first.
        n.map(|n| all[n].clone()).or_else(|| border_at(s, placed, m.x, m.y, m.k).map(|grip| Handle::new(grip, Rect::new(m.x, m.y, 0.0, 0.0))))
    }

    /// How far the upper left corner of the surface has moved while its left or upper border is dragged.
    pub fn shift(&self, s: &Surface) -> (f32, f32) {
        let Some(Held::Border { sides, was, .. }) = &self.held else { return (0.0, 0.0) };
        (if sides.0 == Some(Edge::Left) { was.w - s.w } else { 0.0 }, if sides.1 == Some(Edge::Top) { was.h - s.h } else { 0.0 })
    }

    /// What is being divided right now: by a bullet that is dragged, or by the cut that the mouse carries. While Ctrl is
    /// held, in the middle.
    pub fn cut(&self, s: &Surface, placed: &Placed, x: f32, y: f32, ctrl: bool) -> Option<Cut> {
        let (of, side) = match self.held.as_ref()? {
            Held::Bullet { of, side, handle, moved: true, .. } if !handle.rect.contains(x, y) => aim(s, placed, *of, *side, x, y)?,
            Held::Cut { axis, at } => {
                let slot = placed.slot_at(x, y);
                let of = match at {
                    At::Groups => Target::Group(placed.groups.iter().find(|g| g.1.contains(x, y))?.0),
                    At::Group(_) if s.kind.rules().lines => Target::Pane(s.pane_of(slot?)?),
                    _ => Target::Slot(slot?),
                };
                (of, if *axis == Axis::Vertical { Edge::Right } else { Edge::Bottom })
            }
            _ => return None,
        };
        Some(Cut { of, side, to: s.cut(placed, of, side, (!ctrl).then_some((x, y))) })
    }

    /// The bullet that is being dragged. It stays where it is until the button is let go, and all others are gone meanwhile.
    /// It has a ÷ if what is divided gets smaller, and a plus if the new part comes on top of it. Where the mouse divides
    /// nothing, that is foreseen from a cut through the middle.
    pub fn dragged(&self, s: &Surface, placed: &Placed, x: f32, y: f32, ctrl: bool) -> Option<Handle> {
        let Some(Held::Bullet { of, side, handle, moved: true, .. }) = &self.held else { return None };
        let to = self.cut(s, placed, x, y, ctrl).and_then(|cut| cut.to).or_else(|| s.cut(placed, *of, *side, None));
        let next = to.and_then(|(op, _)| s.after(&op));
        Some(Handle { squeezes: next.is_none_or(|next| s.squeezed_in(placed, &next)), ..handle.clone() })
    }

    /// Lets go of a bullet or a cut, and nothing is done.
    pub fn give_up(&mut self) {
        self.held = None;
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
                    Some(Does::Op(op)) => {
                        // Tiling mode ends when something has got its place.
                        self.bullets &= !matches!(op, Op::Paste { .. });
                        Some(op)
                    }
                    Some(Does::Copy { of, cut }) => self.copy(s, of, cut),
                    Some(Does::Cut(axis, at)) => {
                        self.held = Some(Held::Cut { axis, at });
                        None
                    }
                    _ => None,
                };
            }
        }
        if let Some(Held::Cut { .. }) = self.held {
            if left_down || right_down {
                let cut = self.cut(s, &placed, m.x, m.y, m.ctrl).filter(|_| left_down);
                self.held = None;
                self.was.left = false; // this press is used up
                return cut?.to.map(|(op, _)| op);
            }
            return None;
        }
        if let Some(Held::Bullet { x, y, moved, .. }) = &mut self.held {
            *moved |= (m.x - *x).hypot(m.y - *y) > STATIC / m.k;
            if right_down {
                self.give_up();
                return None;
            }
            if !left_up {
                return None;
            }
            let cut = self.cut(s, &placed, m.x, m.y, m.ctrl);
            let Some(Held::Bullet { handle, moved, .. }) = self.held.take() else { unreachable!() };
            let op = if moved { cut?.to?.0 } else { handle.click()? };
            self.bullets = false;
            return Some(op);
        }
        if left_down {
            let over = self.over(s, &placed, &m);
            match over.map(|h| (h.grip.clone(), h)) {
                Some((Grip::Bullet { of, side }, handle)) => self.held = Some(Held::Bullet { of, side, handle, x: m.x, y: m.y, moved: false }),
                Some((Grip::Border { x, y }, _)) => self.held = Some(Held::Border { sides: (x, y), x: m.x, y: m.y, was: s.clone() }),
                Some((Grip::Line(line), _)) => self.held = Some(Held::Line { line, x: m.x, y: m.y, was: s.clone() }),
                Some((grip, _)) => self.held = Some(Held::Button { grip }),
                // A click puts the focus where it is.
                None => self.look(s, &placed, &m, true),
            }
            return None;
        }
        if right_down {
            // An edge, also under a bullet.
            if let Some(line) = placed.lines.iter().rev().find(|l| l.rect.expand(3.0 / m.k).contains(m.x, m.y)) {
                self.held = Some(Held::Right { line: line.clone(), x: m.x, y: m.y, since: m.time, moved: false });
            } else if self.bullets && s.kind.rules().lines {
                // On a bullet it is about what that belongs to, and else about what the mouse is on.
                let on_one = self.over(s, &placed, &m).is_some_and(|h| h.is_bullet());
                self.look(s, &placed, &m, !on_one);
                if self.near.is_some() {
                    self.held = Some(Held::Ask { x: m.x, y: m.y, since: m.time, moved: false });
                }
            }
            return None;
        }
        if let Some(Held::Ask { x, y, since, moved }) = &mut self.held {
            *moved |= (m.x - *x).hypot(m.y - *y) > STATIC / m.k;
            if right_up {
                if let (true, Some(on)) = (!*moved && m.time - *since <= QUICK, self.focus.filter(|f| f.there(s))) {
                    self.menu = Some(place_menu(s, &placed, &on, self.clip.as_ref(), m.x, m.y, m.k).keep_in(self.room));
                }
                self.held = None;
            }
            return None;
        }
        if let Some(Held::Right { line, x, y, since, moved }) = &mut self.held {
            *moved |= (m.x - *x).hypot(m.y - *y) > STATIC;
            if *moved && s.kind == Kind::Menu {
                // In a menu, a drag with the right button moves the edge too, and never a bullet that lies on it.
                // Elsewhere it pans, and belongs to the page, the canvas or the area.
                let (line, x, y) = (line.clone(), *x, *y);
                let by = if line.axis == Axis::Vertical { m.x - x } else { m.y - y };
                let op = Op::Move { at: line.at, path: line.path.clone(), index: line.index, by };
                self.held = Some(Held::Line { line, x, y, was: s.clone() });
                return Some(op);
            }
            if right_up {
                if !*moved && m.time - *since <= QUICK {
                    self.menu = Some(edge_menu(s, &placed, line, m.x, m.y, m.k).keep_in(self.room));
                }
                self.held = None;
            }
            return None;
        }
        if let (Some(Held::Line { line, x, y, .. }), true) = (&self.held, m.left || m.right) {
            let by = if line.axis == Axis::Vertical { m.x - x } else { m.y - y };
            return Some(Op::Move { at: line.at, path: line.path.clone(), index: line.index, by });
        }
        if let (Some(Held::Border { sides, x, y, was }), true) = (&self.held, m.left) {
            let by = |side: Option<Edge>, by: f32| side.map_or(0.0, |e| if e.comes_first() { -by } else { by });
            return Some(Op::Resize { w: was.w + by(sides.0, m.x - x), h: was.h + by(sides.1, m.y - y) });
        }
        if right_up && matches!(self.held, Some(Held::Line { .. })) {
            self.held = None;
        }
        if left_up {
            let Held::Button { grip } = self.held.take()? else { return None };
            if self.over(s, &placed, &m).is_none_or(|h| h.grip != grip) {
                return None;
            }
            if let Grip::More { slot } = grip {
                let entries = offers(s.kind).iter().map(|with| Entry::new(with, Does::Op(Op::Fill { slot, with: Some(with.to_string()) }))).collect();
                self.menu = Some(EdgeMenu { x: m.x, y: m.y, k: m.k, entries }.keep_in(self.room));
                return None;
            }
            return press(grip);
        }
        None
    }

    /// The surface as it was when the edge was taken hold of: each `Move` or `Resize` starts from there.
    pub fn before_drag(&self) -> Option<&Surface> {
        if let Some(Held::Line { was, .. } | Held::Border { was, .. }) = &self.held { Some(was) } else { None }
    }
}

/// What a click does.
pub fn press(grip: Grip) -> Option<Op> {
    Some(match grip {
        Grip::Bullet { of, side } => Op::Add { by: of, side },
        Grip::Level { group, deeper } => Op::Level { group, deeper },
        Grip::Offer { slot, with } => Op::Fill { slot, with: Some(with.into()) },
        _ => return None,
    })
}
