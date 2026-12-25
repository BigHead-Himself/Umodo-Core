//! One tiling mechanic: a surface is divided into app areas (windows only), these into panes, panes into slots,
//! and a slot into panes again. At every level it is the same tree, `umodo_layout::Tiling`, which the prototype
//! shell already uses for app areas and inner areas. What differs between a menu, a box and a window is in `Rules`.

use std::collections::BTreeMap;
use umodo_layout::tiling::{Child, Node, Tiling};
use umodo_layout::{Axis, Edge, Rect};

pub type Id = u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Menu,
    StaxBox,
    IdexBox,
    Window,
    FullWindow,
}

pub const KINDS: [Kind; 5] = [Kind::Menu, Kind::StaxBox, Kind::IdexBox, Kind::Window, Kind::FullWindow];

/// All that differs between the kinds.
pub struct Rules {
    /// Panes show as rows and columns of slots, with fit and even and plus buttons between the slots.
    /// Without it (a window), every pane has one slot, an inner area, and the user never sees the word pane.
    pub lines: bool,
    /// The surface is divided into app areas first, each with a tab bar and corners of its own.
    pub apps: bool,
    /// The sides on which something can be added without taking room from what is there.
    pub grows: &'static [Edge],
    /// What is in the slots decides how tall they are. In a window, the window does.
    pub tall_as_content: bool,
    /// A split starts in the middle; otherwise where the mouse is.
    pub halves: bool,
    /// Pixels between app areas, panes, slots.
    pub gaps: [f32; 3],
    /// How much a new pane or area gets: width, height.
    pub new: [f32; 2],
    /// The least width of a slot.
    pub least: f32,
}

impl Kind {
    pub fn rules(self) -> Rules {
        let content = Rules { lines: true, apps: false, grows: &Edge::ALL, tall_as_content: true, halves: true, gaps: [0.0, 3.0, 1.0], new: [130.0, 30.0], least: 24.0 };
        match self {
            Kind::Menu => content,
            Kind::IdexBox => Rules { gaps: [0.0, 8.0, 8.0], new: [220.0, 72.0], least: 48.0, ..content },
            // The page decides how wide a box is.
            Kind::StaxBox => Rules { grows: &[Edge::Top, Edge::Bottom], gaps: [0.0, 8.0, 8.0], new: [220.0, 72.0], least: 48.0, ..content },
            Kind::Window => Rules { lines: false, apps: true, grows: &Edge::ALL, tall_as_content: false, halves: false, gaps: [5.0, 3.0, 0.0], new: [260.0, 180.0], least: 60.0 },
            Kind::FullWindow => Rules { grows: &[], ..Kind::Window.rules() },
        }
    }
}

/// The tab bar of an app area.
pub const BAR: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sizing {
    /// Every slot as large as its content asks for.
    Fit,
    Even,
    /// The user has changed one.
    Hand,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pane {
    /// Its slots: one, or a row or column of them, never both.
    pub line: Tiling,
    pub sizing: Sizing,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Holds {
    Nothing,
    Content(String),
    Panes(Tiling),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Slot {
    pub holds: Holds,
    /// A height set by hand; 0: as its content.
    pub tall: f32,
}

/// Which of the trees something is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    /// The app areas of a surface.
    Apps,
    /// The panes of an app area (a menu or a box has a single one, which it doesn't show).
    App(Id),
    /// The slots of a pane.
    Line(Id),
    /// The panes inside a slot.
    Inside(Id),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Surface {
    pub kind: Kind,
    pub w: f32,
    pub h: f32,
    pub apps: Tiling,
    pub app: BTreeMap<Id, Tiling>,
    pub pane: BTreeMap<Id, Pane>,
    pub slot: BTreeMap<Id, Slot>,
    next: Id,
}

/// An edge between two neighbours.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub at: At,
    pub path: Vec<usize>,
    pub index: usize,
    pub axis: Axis,
    pub rect: Rect,
    pub extent: f32,
}

#[derive(Clone, Default, Debug)]
pub struct Placed {
    pub apps: Vec<(Id, Rect)>,
    pub panes: Vec<(Id, Rect)>,
    /// All slots, also those that hold panes.
    pub slots: Vec<(Id, Rect)>,
    pub lines: Vec<Line>,
}

impl Placed {
    pub fn slot(&self, id: Id) -> Rect {
        self.slots.iter().find(|s| s.0 == id).map_or(Rect::ZERO, |s| s.1)
    }
    pub fn pane(&self, id: Id) -> Rect {
        self.panes.iter().find(|s| s.0 == id).map_or(Rect::ZERO, |s| s.1)
    }
    /// The innermost slot at a point.
    pub fn slot_at(&self, x: f32, y: f32) -> Option<Id> {
        self.slots.iter().rev().filter(|(_, r)| r.contains(x, y)).min_by(|a, b| (a.1.w * a.1.h).total_cmp(&(b.1.w * b.1.h))).map(|s| s.0)
    }
    pub fn app(&self, id: Id) -> Rect {
        self.apps.iter().find(|s| s.0 == id).map_or(Rect::ZERO, |s| s.1)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /// A corner of a slot is dragged inwards: two panes with one slot each.
    Split { slot: Id, axis: Axis, new_first: bool, frac: f32 },
    /// The plus in the middle of a slot's edge.
    AddSlot { slot: Id, side: Edge },
    /// The plus at a quarter of a pane's outer edge: a pane beyond it, as wide as this one, or along the whole side.
    AddPane { pane: Id, side: Edge, whole: bool },
    /// From the menu of an edge: one side goes, and the other takes its place.
    Join { at: At, path: Vec<usize>, index: usize, keep_before: bool },
    Swap { at: At, path: Vec<usize>, index: usize },
    /// An edge is dragged by some pixels.
    Move { at: At, path: Vec<usize>, index: usize, by: f32 },
    Size { pane: Id, sizing: Sizing },
    Fill { slot: Id, with: Option<String> },
    /// A corner of an app area is dragged inwards.
    SplitApp { app: Id, axis: Axis, new_first: bool, frac: f32 },
    /// The plus at a quarter of a window's edge.
    AddApp { side: Edge },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum No {
    /// This kind of surface doesn't have that.
    NotHere,
    /// A slot of a row is only divided into panes on top of each other, one of a column only side by side.
    AlongItsLine,
    /// A row only takes slots at its sides, a column only above and below.
    AcrossItsLine,
    /// It has a neighbour on that side, or the surface can't grow there.
    NoRoom,
    /// Only a single slot, pane or area can go.
    TooMuchWouldGo,
    TooSmall,
    Gone,
}

fn single(leaf: Id) -> Tiling {
    Tiling::single(leaf)
}

pub fn axis_of(line: &Tiling) -> Option<Axis> {
    match &line.root {
        Node::Leaf(_) => None,
        Node::Split { axis, .. } => Some(*axis),
    }
}

fn along(r: Rect, axis: Axis) -> f32 {
    if axis == Axis::Vertical { r.w } else { r.h }
}

/// How wide something would like to be, and how tall it must be at a width.
fn needs(kind: Kind, with: &str, width: f32) -> (f32, f32) {
    let menu = kind == Kind::Menu;
    let lines = |chars: f32| ((chars * 7.4 / (width - 20.0).max(40.0)).ceil().max(1.0) * 21.0 + 18.0).round();
    match with {
        "" if menu => (60.0, 30.0),
        "" => (120.0, 72.0),
        "automenu" => (150.0, 88.0),
        "category" => (110.0, 30.0),
        _ if menu => (30.0 + with.len() as f32 * 8.0, 30.0),
        "text" => (300.0, lines(150.0)),
        "caption" => (200.0, lines(38.0)),
        "table" => (260.0, 118.0),
        "picture" => (240.0, (width * 0.56).round().max(40.0)),
        "file" => (120.0, 90.0),
        "inner area" => (320.0, 190.0),
        "app" => (380.0, 230.0),
        _ => (160.0, 60.0),
    }
}

impl Surface {
    pub fn new(kind: Kind, w: f32, h: f32) -> Surface {
        let mut s = Surface { kind, w, h, apps: single(1), app: BTreeMap::new(), pane: BTreeMap::new(), slot: BTreeMap::new(), next: 2 };
        let p = s.new_pane(Holds::Nothing);
        s.app.insert(1, single(p));
        s.settle();
        s
    }

    fn id(&mut self) -> Id {
        self.next += 1;
        self.next - 1
    }

    pub fn set_next(&mut self, next: Id) {
        self.next = next;
    }

    fn new_pane(&mut self, holds: Holds) -> Id {
        let (p, s) = (self.id(), self.id());
        self.slot.insert(s, Slot { holds, tall: 0.0 });
        self.pane.insert(p, Pane { line: single(s), sizing: Sizing::Even });
        p
    }

    pub fn tree(&self, at: At) -> &Tiling {
        match at {
            At::Apps => &self.apps,
            At::App(a) => &self.app[&a],
            At::Line(p) => &self.pane[&p].line,
            At::Inside(s) => match &self.slot[&s].holds {
                Holds::Panes(t) => t,
                _ => panic!("slot {s} holds no panes"),
            },
        }
    }

    fn tree_mut(&mut self, at: At) -> &mut Tiling {
        match at {
            At::Apps => &mut self.apps,
            At::App(a) => self.app.get_mut(&a).unwrap(),
            At::Line(p) => &mut self.pane.get_mut(&p).unwrap().line,
            At::Inside(s) => match &mut self.slot.get_mut(&s).unwrap().holds {
                Holds::Panes(t) => t,
                _ => panic!("slot {s} holds no panes"),
            },
        }
    }

    pub fn gap(&self, at: At) -> f32 {
        self.kind.rules().gaps[match at {
            At::Apps => 0,
            At::App(_) | At::Inside(_) => 1,
            At::Line(_) => 2,
        }]
    }

    /// The tree a pane is in.
    pub fn home(&self, pane: Id) -> Option<At> {
        let app = self.app.iter().find(|(_, t)| t.contains(pane)).map(|(a, _)| At::App(*a));
        app.or_else(|| self.slot.iter().find(|(_, s)| matches!(&s.holds, Holds::Panes(t) if t.contains(pane))).map(|(s, _)| At::Inside(*s)))
    }

    pub fn pane_of(&self, slot: Id) -> Option<Id> {
        self.pane.iter().find(|(_, p)| p.line.contains(slot)).map(|(p, _)| *p)
    }

    /// A slot, the slot it is inside of, and so on outwards.
    pub fn around(&self, slot: Id) -> Vec<Id> {
        let mut out = vec![slot];
        while let Some(At::Inside(s)) = self.pane_of(out[out.len() - 1]).and_then(|p| self.home(p)) {
            out.push(s);
        }
        out
    }

    /// From the outermost tree to `pane`: each tree with the leaf that leads on.
    fn way(&self, pane: Id) -> Vec<(At, Id)> {
        let mut out = vec![];
        let mut p = pane;
        loop {
            match self.home(p).expect("every pane is somewhere") {
                At::App(a) => {
                    out.push((At::App(a), p));
                    out.push((At::Apps, a));
                    out.reverse();
                    return out;
                }
                At::Inside(s) => {
                    out.push((At::Inside(s), p));
                    p = self.pane_of(s).expect("every slot is in a pane");
                    out.push((At::Line(p), s));
                }
                _ => unreachable!(),
            }
        }
    }

    // ----- where everything is ------------------------------------------------------------------------

    pub fn place(&self) -> Placed {
        let mut out = Placed::default();
        for (a, r) in self.place_tree(At::Apps, Rect::new(0.0, 0.0, self.w, self.h), &mut out) {
            out.apps.push((a, r));
            let below = if self.kind.rules().apps { Rect::new(r.x, r.y + BAR, r.w, (r.h - BAR).max(0.0)) } else { r };
            self.place_panes(At::App(a), below, &mut out);
        }
        out
    }

    fn place_tree(&self, at: At, r: Rect, out: &mut Placed) -> Vec<(Id, Rect)> {
        let (leaves, lines) = self.tree(at).layout(r, self.gap(at));
        out.lines.extend(lines.into_iter().map(|l| Line { at, path: l.path, index: l.index, axis: l.axis, rect: l.rect, extent: l.extent }));
        leaves.into_iter().map(|l| (l.leaf, l.rect)).collect()
    }

    fn place_panes(&self, at: At, r: Rect, out: &mut Placed) {
        for (p, r) in self.place_tree(at, r, out) {
            out.panes.push((p, r));
            for (s, r) in self.place_tree(At::Line(p), r, out) {
                out.slots.push((s, r));
                if matches!(self.slot[&s].holds, Holds::Panes(_)) {
                    self.place_panes(At::Inside(s), r, out);
                }
            }
        }
    }

    // ----- heights that follow from the content -----------------------------------------------------------

    /// Sets the shares of everything that is stacked to what the content needs at its width, and the surface's height
    /// to the sum. Placing is then the same as in a window.
    pub fn settle(&mut self) {
        if self.kind.rules().tall_as_content {
            let app = self.apps.leaves()[0];
            self.h = self.tall(At::App(app), 0.0, self.w);
        }
    }

    fn tall(&mut self, at: At, x: f32, width: f32) -> f32 {
        let mut root = self.tree(at).root.clone();
        let h = self.tall_node(at, &mut root, x, width);
        self.tree_mut(at).root = root;
        h
    }

    /// `x` and `width` are whole pixels, cut as `Tiling::layout` cuts them: a text that is measured at another width
    /// than it is drawn at may need another line.
    fn tall_node(&mut self, at: At, node: &mut Node, x: f32, width: f32) -> f32 {
        let gap = self.gap(at);
        match node {
            Node::Leaf(id) => match at {
                At::Line(_) => self.tall_slot(*id, x, width),
                _ => self.tall(At::Line(*id), x, width),
            },
            Node::Split { axis: Axis::Vertical, children } => {
                let n = children.len();
                let room = width - gap * (n as f32 - 1.0);
                let (mut from, mut share, mut most) = (x, 0.0, 0f32);
                for (i, c) in children.iter_mut().enumerate() {
                    share += c.frac;
                    let to = if i + 1 == n { x + width } else { (x + share * room + gap * i as f32).round().max(from) };
                    most = most.max(self.tall_node(at, &mut c.node, from, to - from));
                    from = to + gap;
                }
                most
            }
            Node::Split { axis: Axis::Horizontal, children } => {
                let mut hs: Vec<f32> = children.iter_mut().map(|c| self.tall_node(at, &mut c.node, x, width)).collect();
                if matches!(at, At::Line(p) if self.pane[&p].sizing == Sizing::Even) {
                    let most = hs.iter().copied().fold(0.0, f32::max);
                    hs.fill(most);
                }
                let sum: f32 = hs.iter().sum();
                for (c, h) in children.iter_mut().zip(&hs) {
                    c.frac = h / sum;
                }
                sum + gap * (hs.len() as f32 - 1.0)
            }
        }
    }

    fn tall_slot(&mut self, slot: Id, x: f32, width: f32) -> f32 {
        let s = &self.slot[&slot];
        let own = match &s.holds {
            Holds::Nothing => needs(self.kind, "", width).1,
            Holds::Content(c) => needs(self.kind, c, width).1,
            Holds::Panes(_) => return self.tall(At::Inside(slot), x, width),
        };
        own.max(self.slot[&slot].tall)
    }

    /// How tall a slot has to be, where its content decides.
    pub fn need(&self, slot: Id, width: f32) -> Option<f32> {
        self.kind.rules().tall_as_content.then(|| self.clone().tall_slot(slot, 0.0, width))
    }

    /// Gives a pane or slot (with all that is in it) another height, in proportion.
    fn set_tall(&mut self, at: At, node: &Node, factor: f32, placed: &Placed) {
        for leaf in leaves(node) {
            let slots = match at {
                At::Line(_) => vec![leaf],
                _ => self.pane[&leaf].line.leaves(),
            };
            for s in slots {
                if let Holds::Panes(t) = &self.slot[&s].holds {
                    let root = t.root.clone();
                    self.set_tall(At::Inside(s), &root, factor, placed);
                } else {
                    self.slot.get_mut(&s).unwrap().tall = (placed.slot(s).h * factor).round();
                }
            }
        }
    }

    // ----- what the user does -------------------------------------------------------------------------------

    pub fn apply(&mut self, op: &Op) -> Result<(), No> {
        let mut next = self.clone();
        next.change(op)?;
        next.freshen();
        let small = next.kind.rules().least;
        let was = self.place();
        let now = next.place();
        // Nothing may become too small to use, unless it was before.
        for (s, r) in &now.slots {
            let old = was.slot(*s);
            if (r.w < small && (old.w == 0.0 || r.w < old.w)) || (!next.kind.rules().tall_as_content && r.h < small && (old.h == 0.0 || r.h < old.h)) {
                return Err(No::TooSmall);
            }
        }
        *self = next;
        Ok(())
    }

    fn change(&mut self, op: &Op) -> Result<(), No> {
        let r = self.kind.rules();
        match op {
            Op::Split { slot, axis, new_first, frac } => {
                let pane = self.pane_of(*slot).ok_or(No::Gone)?;
                if matches!(self.slot[slot].holds, Holds::Panes(_)) {
                    return Err(No::NotHere); // its own slots have corners, it has none
                }
                let frac = if r.halves { 0.5 } else { *frac };
                // Half of what it needs, not of what it is stretched to beside a taller neighbour.
                let half = match self.need(*slot, self.place().slot(*slot).w) {
                    Some(need) if *axis == Axis::Horizontal => (need - r.gaps[1]) / 2.0,
                    _ => 0.0,
                };
                let (old, new) = match axis_of(&self.pane[&pane].line) {
                    Some(a) if a == *axis => return Err(No::AlongItsLine),
                    Some(_) => {
                        // One slot of a row or column: it now holds two panes, and the line stays whole.
                        let was = std::mem::replace(&mut self.slot.get_mut(slot).unwrap().holds, Holds::Nothing);
                        let tall = std::mem::replace(&mut self.slot.get_mut(slot).unwrap().tall, 0.0);
                        let (a, b) = (self.new_pane(was), self.new_pane(Holds::Nothing));
                        let inner = self.pane[&a].line.leaves()[0];
                        self.slot.get_mut(&inner).unwrap().tall = tall;
                        let mut t = single(a);
                        t.split(a, *axis, b, *new_first, frac).unwrap();
                        self.slot.get_mut(slot).unwrap().holds = Holds::Panes(t);
                        (a, b)
                    }
                    None => {
                        let home = self.home(pane).ok_or(No::Gone)?;
                        let b = self.new_pane(Holds::Nothing);
                        self.tree_mut(home).split(pane, *axis, b, *new_first, frac).unwrap();
                        (pane, b)
                    }
                };
                if half > 0.0 {
                    for p in [old, new] {
                        let s = self.pane[&p].line.leaves()[0];
                        self.slot.get_mut(&s).unwrap().tall = half;
                    }
                }
            }
            Op::AddSlot { slot, side } => {
                if !r.lines {
                    return Err(No::NotHere);
                }
                let pane = self.pane_of(*slot).ok_or(No::Gone)?;
                if axis_of(&self.pane[&pane].line).is_some_and(|a| a != side.split_axis()) {
                    return Err(No::AcrossItsLine);
                }
                let new = self.id();
                self.slot.insert(new, Slot { holds: Holds::Nothing, tall: 0.0 });
                let axis = axis_of(&self.pane[&pane].line);
                if axis.is_none() {
                    // A row starts with slots of the same width, a column with slots as tall as what they hold.
                    self.pane.get_mut(&pane).unwrap().sizing = if side.is_side() { Sizing::Even } else { Sizing::Fit };
                }
                let line = &mut self.pane.get_mut(&pane).unwrap().line;
                line.split(*slot, side.split_axis(), new, side.comes_first(), 0.5).unwrap();
                self.even_out(pane, Some(new));
            }
            Op::AddPane { pane, side, whole } => {
                let home = self.home(*pane).ok_or(No::Gone)?;
                if !r.grows.contains(side) || !touches(self.place().pane(*pane), *side, self.w, self.h, r.apps) {
                    return Err(No::NoRoom);
                }
                let new = self.new_pane(Holds::Nothing);
                let axis = side.split_axis();
                let way = self.way(*pane);
                if r.tall_as_content && axis == Axis::Horizontal {
                    // Heights follow from the content, so only the tree changes.
                    if *whole {
                        let app = way[0].1;
                        beside_all(&mut self.app.get_mut(&app).unwrap().root, axis, new, side.comes_first(), 1.0, 1.0, 0.0);
                    } else {
                        self.tree_mut(home).split(*pane, axis, new, side.comes_first(), 0.5).unwrap();
                    }
                } else {
                    let size = r.new[if axis == Axis::Vertical { 0 } else { 1 }];
                    self.grow(&way, *side, new, size, *whole);
                }
            }
            Op::AddApp { side } => {
                if !r.apps {
                    return Err(No::NotHere);
                }
                if !r.grows.contains(side) {
                    return Err(No::NoRoom);
                }
                let (a, p) = (self.id(), self.new_pane(Holds::Nothing));
                self.app.insert(a, single(p));
                let axis = side.split_axis();
                let size = r.new[if axis == Axis::Vertical { 0 } else { 1 }];
                let extent = if axis == Axis::Vertical { self.w } else { self.h };
                beside_all(&mut self.apps.root, axis, a, side.comes_first(), extent, size, r.gaps[0]);
                if axis == Axis::Vertical { self.w += size + r.gaps[0] } else { self.h += size + r.gaps[0] }
            }
            Op::SplitApp { app, axis, new_first, frac } => {
                if !r.apps {
                    return Err(No::NotHere);
                }
                let (a, p) = (self.id(), self.new_pane(Holds::Nothing));
                self.app.insert(a, single(p));
                self.apps.split(*app, *axis, a, *new_first, *frac).map_err(|_| No::Gone)?;
            }
            Op::Join { at, path, index, keep_before } => {
                let (keep, go) = if *keep_before { (*index, *index + 1) } else { (*index + 1, *index) };
                let stacked = children_axis(self.tree(*at), path) == Some(Axis::Horizontal);
                let width = self.place().lines.iter().find(|l| l.at == *at && l.path == *path).map_or(0.0, |l| l.rect.w);
                let children = line_at(&mut self.tree_mut(*at).root, path).ok_or(No::Gone)?;
                let Some(Node::Leaf(gone)) = children.get(go).map(|c| c.node.clone()) else { return Err(No::TooMuchWouldGo) };
                let kept = children.get(keep).ok_or(No::Gone)?.node.clone();
                let share = children.remove(go).frac;
                children[if keep > go { keep - 1 } else { keep }].frac += share;
                self.tree_mut(*at).normalize();
                let went = self.only_tall(*at, gone);
                if let Node::Leaf(k) = kept {
                    // Heights set by hand add up; others follow the content, and what is below moves up.
                    let had = self.only_tall(*at, k);
                    if let (Some((s, a)), Some((_, b))) = (had, went) {
                        if a > 0.0 && b > 0.0 && stacked {
                            let all = a + b + self.gap(*at);
                            self.slot.get_mut(&s).unwrap().tall = 0.0;
                            if self.need(s, width).unwrap_or(0.0) < all {
                                self.slot.get_mut(&s).unwrap().tall = all;
                            }
                        }
                    }
                }
                self.forget(*at, gone);
                if let At::Line(p) = at {
                    self.even_out(*p, None);
                }
                self.tidy();
            }
            Op::Swap { at, path, index } => {
                let children = line_at(&mut self.tree_mut(*at).root, path).ok_or(No::Gone)?;
                if index + 1 >= children.len() {
                    return Err(No::Gone);
                }
                let node = children[*index].node.clone();
                children[*index].node = std::mem::replace(&mut children[index + 1].node, node);
            }
            Op::Move { at, path, index, by } => {
                let placed = self.place();
                let line = placed.lines.iter().find(|l| l.at == *at && l.path == *path && l.index == *index).ok_or(No::Gone)?.clone();
                if r.tall_as_content && line.axis == Axis::Horizontal {
                    self.move_stacked(&line, *by, &placed);
                } else {
                    let least = (self.kind.rules().least + if *at == At::Apps && line.axis == Axis::Horizontal { BAR } else { 0.0 }) / line.extent;
                    self.tree_mut(*at).move_splitter(path, *index, by / line.extent, least).map_err(|_| No::Gone)?;
                }
                if let At::Line(p) = at {
                    // In a column, a slot is as tall as its content unless a height is set, which is what fit means too.
                    self.pane.get_mut(p).unwrap().sizing = if line.axis == Axis::Vertical { Sizing::Hand } else { Sizing::Fit };
                }
            }
            Op::Size { pane, sizing } => {
                if !r.lines {
                    return Err(No::NotHere);
                }
                self.pane.get_mut(pane).ok_or(No::Gone)?.sizing = *sizing;
                for s in self.pane[pane].line.leaves() {
                    self.slot.get_mut(&s).unwrap().tall = 0.0;
                }
                self.even_out(*pane, None);
            }
            Op::Fill { slot, with } => {
                let s = self.slot.get_mut(slot).ok_or(No::Gone)?;
                if matches!(s.holds, Holds::Panes(_)) {
                    return Err(No::NotHere);
                }
                s.holds = with.clone().map_or(Holds::Nothing, Holds::Content);
                let pane = self.pane_of(*slot).unwrap();
                self.even_out(pane, None);
            }
        }
        Ok(())
    }

    /// The single slot of a slot or pane, and its height set by hand.
    fn only_tall(&self, at: At, id: Id) -> Option<(Id, f32)> {
        let s = match at {
            At::Line(_) => id,
            At::App(_) | At::Inside(_) => {
                let l = self.pane[&id].line.leaves();
                if l.len() > 1 {
                    return None;
                }
                l[0]
            }
            At::Apps => return None,
        };
        Some((s, self.slot[&s].tall))
    }

    /// The edge between two things on top of each other, whose heights follow from their content: the upper one gets
    /// taller, the lower one gives what it doesn't need, and the surface grows by the rest.
    fn move_stacked(&mut self, line: &Line, by: f32, placed: &Placed) {
        let children = line_at(&mut self.tree_mut(line.at).root, &line.path).unwrap();
        let (a, b) = (children[line.index].clone(), children[line.index + 1].clone());
        let (ha, hb) = (a.frac * line.extent, b.frac * line.extent);
        let least = |s: &Surface, n: &Node| {
            let mut free = s.clone();
            free.slot.values_mut().for_each(|s| s.tall = 0.0);
            free.tall_node(line.at, &mut n.clone(), line.rect.x, line.rect.w)
        };
        let by = by.clamp(-(ha - least(self, &a.node)).max(0.0), f32::MAX);
        self.set_tall(line.at, &a.node, (ha + by) / ha, placed);
        self.set_tall(line.at, &b.node, ((hb - by) / hb).max(0.0), placed);
    }

    /// Makes room beyond `side` at every level around, and puts `new` there. All else keeps its size, or gets larger.
    fn grow(&mut self, way: &[(At, Id)], side: Edge, new: Id, size: f32, whole: bool) {
        let axis = side.split_axis();
        let placed = self.place();
        // In a window, the whole side is that of the app area; elsewhere that of the surface.
        let last = if whole { way.iter().position(|(at, _)| matches!(at, At::App(_))).unwrap() } else { way.len() - 1 };
        let by = size + self.gap(way[last].0);
        for (n, (at, leaf)) in way.iter().enumerate().take(last + 1) {
            let extent = match at {
                At::Apps => if axis == Axis::Vertical { self.w } else { self.h },
                At::App(a) => along(placed.app(*a), axis) - if self.kind.rules().apps && axis == Axis::Horizontal { BAR } else { 0.0 },
                At::Line(p) => along(placed.pane(*p), axis),
                At::Inside(s) => along(placed.slot(*s), axis),
            };
            let gap = self.gap(*at);
            let root = &mut self.tree_mut(*at).root;
            if n < last {
                widen(root, *leaf, axis, extent, by, gap);
                if let At::Line(p) = at {
                    let pane = self.pane.get_mut(p).unwrap();
                    if axis_of(&pane.line) == Some(axis) {
                        pane.sizing = Sizing::Hand; // one slot of the row just got wider
                    }
                }
            } else if whole {
                beside_all(root, axis, new, side.comes_first(), extent, size, gap);
            } else {
                beside(root, *leaf, axis, new, side.comes_first(), extent, size, gap);
            }
        }
        if axis == Axis::Vertical { self.w += by } else { self.h += by }
    }

    /// Shares with five digits, the last one taking the rest: as they are in a file, so that it gives back the same pixels.
    fn round(&mut self) {
        fn all(node: &mut Node) {
            let Node::Split { children, .. } = node else { return };
            let n = children.len();
            if children.iter().all(|c| (c.frac - 1.0 / n as f32).abs() < 1e-5) {
                children.iter_mut().for_each(|c| c.frac = 1.0 / n as f32);
            } else {
                let mut rest = 100_000i64;
                for (i, c) in children.iter_mut().enumerate() {
                    let part = if i + 1 == n { rest } else { (c.frac as f64 * 1e5).round() as i64 };
                    rest -= part;
                    c.frac = (part as f64 / 1e5) as f32;
                }
            }
            children.iter_mut().for_each(|c| all(&mut c.node));
        }
        all(&mut self.apps.root);
        self.app.values_mut().for_each(|t| all(&mut t.root));
        self.pane.values_mut().for_each(|p| all(&mut p.line.root));
        for s in self.slot.values_mut() {
            if let Holds::Panes(t) = &mut s.holds {
                all(&mut t.root);
            }
        }
    }

    /// Works out all that follows from the rest, which is also what a file leaves out.
    pub fn freshen(&mut self) {
        for p in self.pane.keys().copied().collect::<Vec<_>>() {
            self.even_out(p, None);
        }
        self.round();
        self.settle();
    }

    /// How wide a slot would like to be, with all that is in it.
    fn want(&self, at: At, node: &Node) -> f32 {
        match node {
            Node::Leaf(id) => match at {
                At::Line(_) => match &self.slot[id].holds {
                    Holds::Nothing => needs(self.kind, "", 300.0).0,
                    Holds::Content(c) => needs(self.kind, c, 300.0).0,
                    Holds::Panes(t) => self.want(At::Inside(*id), &t.root),
                },
                _ => self.want(At::Line(*id), &self.pane[id].line.root),
            },
            Node::Split { axis, children } => {
                let each = children.iter().map(|c| self.want(at, &c.node));
                if *axis == Axis::Vertical { each.sum::<f32>() + self.gap(at) * (children.len() as f32 - 1.0) } else { each.fold(0.0, f32::max) }
            }
        }
    }

    /// Fit and even, along the line. After a change by hand, a new slot just gets the size of an average one.
    fn even_out(&mut self, pane: Id, new: Option<Id>) {
        let sizing = self.pane[&pane].sizing;
        let like: BTreeMap<Id, f32> = self.pane[&pane].line.leaves().into_iter().map(|s| (s, self.want(At::Line(pane), &Node::Leaf(s)))).collect();
        let Node::Split { axis: Axis::Vertical, children } = &mut self.pane.get_mut(&pane).unwrap().line.root else { return };
        let n = children.len() as f32;
        let id = |c: &Child| match c.node { Node::Leaf(id) => id, _ => unreachable!() };
        match sizing {
            Sizing::Even => children.iter_mut().for_each(|c| c.frac = 1.0 / n),
            Sizing::Fit => {
                let sum: f32 = like.values().sum();
                children.iter_mut().for_each(|c| c.frac = like[&id(c)] / sum);
            }
            Sizing::Hand => {
                if let Some(at) = new.and_then(|new| children.iter().position(|c| id(c) == new)) {
                    // The split gave it half of one neighbour; give that back, and take a little from all.
                    let from = if at > 0 && (at + 1 == children.len() || (children[at - 1].frac - children[at].frac).abs() < 1e-6) { at - 1 } else { at + 1 };
                    let half = children[at].frac;
                    children[from].frac += half;
                    children[at].frac = 0.0;
                    children.iter_mut().for_each(|c| c.frac *= (n - 1.0) / n);
                    children[at].frac = 1.0 / n;
                }
            }
        }
    }

    /// Takes everything that was in a slot, pane or area out of the lists.
    fn forget(&mut self, at: At, id: Id) {
        match at {
            At::Apps => {
                let t = self.app.remove(&id).unwrap();
                t.leaves().into_iter().for_each(|p| self.forget(At::App(id), p));
            }
            At::App(_) | At::Inside(_) => {
                let p = self.pane.remove(&id).unwrap();
                p.line.leaves().into_iter().for_each(|s| self.forget(At::Line(id), s));
            }
            At::Line(_) => {
                if let Holds::Panes(t) = self.slot.remove(&id).unwrap().holds {
                    t.leaves().into_iter().for_each(|p| self.forget(At::Inside(id), p));
                }
            }
        }
    }

    /// A pane whose only slot holds panes is those panes, and a slot that holds one pane with one slot is that slot.
    fn tidy(&mut self) {
        loop {
            let outer = self.pane.iter().find_map(|(p, pane)| match pane.line.root {
                Node::Leaf(s) if matches!(self.slot[&s].holds, Holds::Panes(_)) => Some((*p, s)),
                _ => None,
            });
            if let Some((p, s)) = outer {
                let home = self.home(p).unwrap();
                self.pane.remove(&p);
                let Holds::Panes(t) = self.slot.remove(&s).unwrap().holds else { unreachable!() };
                graft(&mut self.tree_mut(home).root, p, &t.root);
                self.tree_mut(home).normalize();
                continue;
            }
            let inner = self.slot.iter().find_map(|(s, slot)| match &slot.holds {
                Holds::Panes(t) => match t.root {
                    Node::Leaf(p) => match self.pane[&p].line.root {
                        Node::Leaf(only) => Some((*s, p, only)),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            });
            let Some((s, p, only)) = inner else { return };
            self.pane.remove(&p);
            let only = self.slot.remove(&only).unwrap();
            self.slot.insert(s, only);
        }
    }

    // ----- is everything as it should be? -------------------------------------------------------------------------

    pub fn check(&self) -> Result<(), String> {
        let r = self.kind.rules();
        self.apps.check()?;
        let (mut panes, mut slots) = (vec![], vec![]);
        let mut trees: Vec<&Tiling> = self.app.values().collect();
        trees.extend(self.slot.values().filter_map(|s| if let Holds::Panes(t) = &s.holds { Some(t) } else { None }));
        for t in trees {
            t.check()?;
            panes.extend(t.leaves());
        }
        for (p, pane) in &self.pane {
            pane.line.check()?;
            slots.extend(pane.line.leaves());
            match &pane.line.root {
                Node::Split { children, .. } if children.iter().any(|c| matches!(c.node, Node::Split { .. })) => return Err(format!("pane {p} has rows and columns at once")),
                Node::Split { .. } if !r.lines => return Err("an inner area in a line".into()),
                Node::Leaf(s) if matches!(self.slot[s].holds, Holds::Panes(_)) => return Err(format!("pane {p} only holds panes")),
                _ => {}
            }
        }
        for (s, slot) in &self.slot {
            if let Holds::Panes(t) = &slot.holds {
                if !r.lines {
                    return Err("panes inside an inner area".into());
                }
                if let Node::Leaf(p) = t.root {
                    if matches!(self.pane[&p].line.root, Node::Leaf(_)) {
                        return Err(format!("slot {s} holds a single slot"));
                    }
                }
            }
        }
        if !r.apps && !matches!(self.apps.root, Node::Leaf(_)) {
            return Err("app areas in a menu or box".into());
        }
        for (name, mut used, there) in [("app", self.apps.leaves(), self.app.keys().copied().collect::<Vec<_>>()), ("pane", panes, self.pane.keys().copied().collect()), ("slot", slots, self.slot.keys().copied().collect())] {
            used.sort_unstable();
            if used != there {
                return Err(format!("{name}s: {used:?} in the trees, {there:?} in the list"));
            }
        }
        self.covers()
    }

    /// Slots, edges and bars together cover the surface once, without gaps.
    fn covers(&self) -> Result<(), String> {
        let placed = self.place();
        let all = Rect::new(0.0, 0.0, self.w, self.h);
        let mut parts: Vec<Rect> = placed.slots.iter().filter(|(s, _)| !matches!(self.slot[s].holds, Holds::Panes(_))).map(|s| s.1).collect();
        parts.extend(placed.lines.iter().map(|l| l.rect));
        if self.kind.rules().apps {
            parts.extend(placed.apps.iter().map(|(_, r)| Rect::new(r.x, r.y, r.w, BAR.min(r.h))));
        }
        let area: f32 = parts.iter().map(|r| r.w * r.h).sum();
        if (area - all.w * all.h).abs() > 0.5 + all.w * all.h * 1e-6 {
            return Err(format!("covers {area} of {}", all.w * all.h));
        }
        for (n, a) in parts.iter().enumerate() {
            if !all.contains_rect(a) {
                return Err(format!("{a:?} is outside"));
            }
            for b in &parts[n + 1..] {
                let (w, h) = (a.right().min(b.right()) - a.x.max(b.x), a.bottom().min(b.bottom()) - a.y.max(b.y));
                if w > 0.01 && h > 0.01 {
                    return Err(format!("{a:?} and {b:?} overlap"));
                }
            }
        }
        Ok(())
    }

    /// Whether a pane has nothing beyond that side.
    pub fn at_edge(&self, r: Rect, side: Edge) -> bool {
        touches(r, side, self.w, self.h, self.kind.rules().apps)
    }
}

fn touches(r: Rect, side: Edge, w: f32, h: f32, apps: bool) -> bool {
    match side {
        Edge::Left => r.x < 0.5,
        Edge::Right => r.right() > w - 0.5,
        // An app area's tab bar is above its panes.
        Edge::Top => r.y < if apps { BAR + 0.5 } else { 0.5 },
        Edge::Bottom => r.bottom() > h - 0.5,
    }
}

pub fn leaves(node: &Node) -> Vec<Id> {
    Tiling { root: node.clone() }.leaves()
}

fn has(node: &Node, leaf: Id) -> bool {
    match node {
        Node::Leaf(id) => *id == leaf,
        Node::Split { children, .. } => children.iter().any(|c| has(&c.node, leaf)),
    }
}

fn line_at<'a>(node: &'a mut Node, path: &[usize]) -> Option<&'a mut Vec<Child>> {
    match node {
        Node::Leaf(_) => None,
        Node::Split { children, .. } => match path.split_first() {
            None => Some(children),
            Some((i, rest)) => line_at(&mut children.get_mut(*i)?.node, rest),
        },
    }
}

fn children_axis(t: &Tiling, path: &[usize]) -> Option<Axis> {
    let mut node = &t.root;
    for i in path {
        let Node::Split { children, .. } = node else { return None };
        node = &children.get(*i)?.node;
    }
    if let Node::Split { axis, .. } = node { Some(*axis) } else { None }
}

/// The three functions that the tree of the layout crate lacks. All of them keep the sizes in pixels.
///
/// First: `leaf`, which lies at an outer side, gets `by` pixels more, and nothing else gets smaller.
fn widen(node: &mut Node, leaf: Id, axis: Axis, extent: f32, by: f32, gap: f32) {
    let Node::Split { axis: a, children } = node else { return };
    let i = children.iter().position(|c| has(&c.node, leaf)).expect("the leaf is in here");
    if *a != axis {
        return widen(&mut children[i].node, leaf, axis, extent, by, gap);
    }
    let room = extent - gap * (children.len() as f32 - 1.0);
    let mut sizes: Vec<f32> = children.iter().map(|c| c.frac * room).collect();
    widen(&mut children[i].node, leaf, axis, sizes[i], by, gap);
    sizes[i] += by;
    children.iter_mut().zip(&sizes).for_each(|(c, s)| c.frac = s / (room + by));
}

/// Second: `new` gets `size` pixels beside `leaf`, on its outer side.
fn beside(node: &mut Node, leaf: Id, axis: Axis, new: Id, first: bool, extent: f32, size: f32, gap: f32) {
    if matches!(node, Node::Leaf(_)) {
        return beside_all(node, axis, new, first, extent, size, gap);
    }
    let Node::Split { axis: a, children } = node else { unreachable!() };
    let i = children.iter().position(|c| has(&c.node, leaf)).expect("the leaf is in here");
    if *a != axis {
        return beside(&mut children[i].node, leaf, axis, new, first, extent, size, gap);
    }
    if matches!(children[i].node, Node::Leaf(_)) {
        return beside_all(node, axis, new, first, extent, size, gap);
    }
    let room = extent - gap * (children.len() as f32 - 1.0);
    let mut sizes: Vec<f32> = children.iter().map(|c| c.frac * room).collect();
    beside(&mut children[i].node, leaf, axis, new, first, sizes[i], size, gap);
    sizes[i] += size + gap;
    children.iter_mut().zip(&sizes).for_each(|(c, s)| c.frac = s / (room + size + gap));
}

/// Third: the same along the whole side of a tree.
fn beside_all(node: &mut Node, axis: Axis, new: Id, first: bool, extent: f32, size: f32, gap: f32) {
    let mut children = match node {
        Node::Split { axis: a, children } if *a == axis => std::mem::take(children),
        _ => vec![Child { frac: 1.0, node: node.clone() }],
    };
    let room = extent - gap * (children.len() as f32 - 1.0);
    children.iter_mut().for_each(|c| c.frac *= room / (room + size));
    children.insert(if first { 0 } else { children.len() }, Child { frac: size / (room + size), node: Node::Leaf(new) });
    *node = Node::Split { axis, children };
}

/// Puts a whole tree where a leaf was.
fn graft(node: &mut Node, leaf: Id, tree: &Node) {
    match node {
        Node::Leaf(id) if *id == leaf => *node = tree.clone(),
        Node::Leaf(_) => {}
        Node::Split { children, .. } => children.iter_mut().for_each(|c| graft(&mut c.node, leaf, tree)),
    }
}
