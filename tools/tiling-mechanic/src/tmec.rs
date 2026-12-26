//! One tiling mechanic: a surface is divided into groups (the boxes of a page, the app areas of a window), these into
//! panes, panes into slots, and a slot into panes again. At every level it is the same tree, `umodo_layout::Tiling`,
//! which the prototype shell already uses for app areas and inner areas. What differs between a menu, a page and a
//! window is in `Rules`.

use std::collections::BTreeMap;
use umodo_layout::tiling::{Child, Node, Tiling};
use umodo_layout::{Axis, Edge, Rect};

pub type Id = u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Menu,
    /// A page of Stax, with its boxes.
    Page,
    /// One box on a canvas.
    IdexBox,
    Window,
    FullWindow,
}

pub const KINDS: [Kind; 5] = [Kind::Menu, Kind::Page, Kind::IdexBox, Kind::Window, Kind::FullWindow];

/// What a surface is divided into first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Groups {
    /// Nothing: its panes are one group, such as the tower of a menu.
    One,
    /// Boxes, each with a heading and a level.
    Boxes,
    /// App areas, each with a tab bar.
    Apps,
}

/// All that differs between the kinds.
pub struct Rules {
    /// Panes show as rows and columns of slots, with fit and even and plus buttons between the slots.
    /// Without it (a window), every pane has one slot, an inner area, and the user never sees the word pane.
    pub lines: bool,
    pub groups: Groups,
    /// How tall the heading of a box or the tab bar of an app area is.
    pub bar: f32,
    /// The sides on which something can be added without taking room from what is there.
    pub grows: &'static [Edge],
    /// What is in the slots decides how tall they are. In a window, the window does.
    pub tall_as_content: bool,
    /// A split starts in the middle; otherwise where the mouse is.
    pub halves: bool,
    /// Pixels between groups, panes, slots.
    pub gaps: [f32; 3],
    /// How much a new pane or area gets: width, height.
    pub new: [f32; 2],
    /// The least width of a slot.
    pub least: f32,
}

impl Kind {
    pub fn rules(self) -> Rules {
        let content = Rules { lines: true, groups: Groups::One, bar: 0.0, grows: &Edge::ALL, tall_as_content: true, halves: true, gaps: [0.0, 3.0, 1.0], new: [130.0, 30.0], least: 24.0 };
        match self {
            Kind::Menu => content,
            Kind::IdexBox => Rules { gaps: [0.0, 8.0, 8.0], new: [220.0, 72.0], least: 48.0, ..content },
            // The page decides how wide its boxes are together, so one that is added at a side shares the width.
            Kind::Page => Rules { groups: Groups::Boxes, bar: 30.0, grows: &[Edge::Top, Edge::Bottom], gaps: [16.0, 8.0, 8.0], new: [220.0, 72.0], least: 48.0, ..content },
            Kind::Window => Rules { lines: false, groups: Groups::Apps, bar: BAR, grows: &Edge::ALL, tall_as_content: false, halves: false, gaps: [5.0, 3.0, 0.0], new: [260.0, 180.0], least: 60.0 },
            Kind::FullWindow => Rules { grows: &[], ..Kind::Window.rules() },
        }
    }
}

/// The tab bar of an app area.
pub const BAR: f32 = 24.0;

pub const APPS: [&str; 4] = ["Idex", "Explorer", "Stax", "Curator"];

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

/// A group of panes: a menu's tower, a box, an app area.
#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    pub panes: Tiling,
    /// The heading of a box, or the app.
    pub title: String,
    /// Of a box: 1 at the top of the page, 2 for its children, and so on. A box's parent is the nearest one before it
    /// (in reading order) with a smaller level, so order and level are all it takes to tell the whole hierarchy.
    pub level: usize,
}

/// Which of the trees something is in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    /// The groups of a surface.
    Groups,
    /// The panes of a group.
    Group(Id),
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
    pub groups: Tiling,
    pub group: BTreeMap<Id, Group>,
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
    pub groups: Vec<(Id, Rect)>,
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
    pub fn group(&self, id: Id) -> Rect {
        self.groups.iter().find(|s| s.0 == id).map_or(Rect::ZERO, |s| s.1)
    }
}

/// What a corner belongs to, and so what it splits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Group(Id),
    Pane(Id),
    Slot(Id),
}

impl Target {
    pub fn rect(self, placed: &Placed) -> Rect {
        match self {
            Target::Group(id) => placed.group(id),
            Target::Pane(id) => placed.pane(id),
            Target::Slot(id) => placed.slot(id),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /// A corner is dragged inwards. The new part is empty: a pane, or a box or app area with one pane.
    Split { of: Target, axis: Axis, new_first: bool, frac: f32 },
    /// The plus in the middle of a slot's edge.
    AddSlot { slot: Id, side: Edge },
    /// The plus beyond the border of a menu or of a box on a canvas, or the second one at a window's edge: a pane
    /// along that whole side of the group.
    AddPane { group: Id, side: Edge },
    /// From the menu of an edge: one side goes, and the other takes its place.
    Join { at: At, path: Vec<usize>, index: usize, keep_before: bool },
    Swap { at: At, path: Vec<usize>, index: usize },
    /// An edge is dragged by some pixels.
    Move { at: At, path: Vec<usize>, index: usize, by: f32 },
    Size { pane: Id, sizing: Sizing },
    Fill { slot: Id, with: Option<String> },
    /// The plus at a quarter of a window's edge.
    AddApp { side: Edge },
    /// The plus at a side of a box: another box there.
    AddBox { by: Id, side: Edge },
    /// A box becomes a child of the one before it, or leaves its parent, together with all boxes under it.
    Level { group: Id, deeper: bool },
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
    /// No box before it could be its parent, or it has none to leave.
    NoParent,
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
        let mut s = Surface { kind, w, h, groups: single(1), group: BTreeMap::new(), pane: BTreeMap::new(), slot: BTreeMap::new(), next: 1 };
        s.new_group();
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

    fn new_group(&mut self) -> Id {
        let (g, p) = (self.id(), self.new_pane(Holds::Nothing));
        let title = if self.kind.rules().groups == Groups::Apps { APPS[g as usize % APPS.len()] } else { "" };
        self.group.insert(g, Group { panes: single(p), title: title.into(), level: 1 });
        g
    }

    fn new_pane(&mut self, holds: Holds) -> Id {
        let (p, s) = (self.id(), self.id());
        self.slot.insert(s, Slot { holds, tall: 0.0 });
        self.pane.insert(p, Pane { line: single(s), sizing: Sizing::Even });
        p
    }

    pub fn tree(&self, at: At) -> &Tiling {
        match at {
            At::Groups => &self.groups,
            At::Group(g) => &self.group[&g].panes,
            At::Line(p) => &self.pane[&p].line,
            At::Inside(s) => match &self.slot[&s].holds {
                Holds::Panes(t) => t,
                _ => panic!("slot {s} holds no panes"),
            },
        }
    }

    fn tree_mut(&mut self, at: At) -> &mut Tiling {
        match at {
            At::Groups => &mut self.groups,
            At::Group(g) => &mut self.group.get_mut(&g).unwrap().panes,
            At::Line(p) => &mut self.pane.get_mut(&p).unwrap().line,
            At::Inside(s) => match &mut self.slot.get_mut(&s).unwrap().holds {
                Holds::Panes(t) => t,
                _ => panic!("slot {s} holds no panes"),
            },
        }
    }

    pub fn gap(&self, at: At) -> f32 {
        self.kind.rules().gaps[match at {
            At::Groups => 0,
            At::Group(_) | At::Inside(_) => 1,
            At::Line(_) => 2,
        }]
    }

    /// The tree a pane is in.
    pub fn home(&self, pane: Id) -> Option<At> {
        let group = self.group.iter().find(|(_, g)| g.panes.contains(pane)).map(|(g, _)| At::Group(*g));
        group.or_else(|| self.slot.iter().find(|(_, s)| matches!(&s.holds, Holds::Panes(t) if t.contains(pane))).map(|(s, _)| At::Inside(*s)))
    }

    pub fn pane_of(&self, slot: Id) -> Option<Id> {
        self.pane.iter().find(|(_, p)| p.line.contains(slot)).map(|(p, _)| *p)
    }

    /// The group a slot is in, however deep.
    pub fn group_of(&self, slot: Id) -> Option<Id> {
        match self.home(self.pane_of(slot)?)? {
            At::Inside(outer) => self.group_of(outer),
            At::Group(g) => Some(g),
            _ => None,
        }
    }

    // ----- the boxes of a page: order and level --------------------------------------------------------

    /// A box and all boxes under it: it, and those after it with a larger level.
    pub fn branch(&self, group: Id) -> Vec<Id> {
        let level = self.group[&group].level;
        let mut after = self.groups.leaves().into_iter().skip_while(|g| *g != group);
        let first = after.next();
        first.into_iter().chain(after.take_while(|g| self.group[g].level > level)).collect()
    }

    pub fn parent(&self, group: Id) -> Option<Id> {
        let before: Vec<Id> = self.groups.leaves().into_iter().take_while(|g| *g != group).collect();
        before.into_iter().rev().find(|g| self.group[g].level < self.group[&group].level)
    }

    /// Every box in reading order with its number, such as 1.2 for the second one under the first.
    pub fn numbers(&self) -> Vec<(Id, String)> {
        let mut at: Vec<usize> = vec![];
        self.groups.leaves().into_iter().map(|g| {
            at.resize(self.group[&g].level, 0);
            *at.last_mut().unwrap() += 1;
            (g, at.iter().map(usize::to_string).collect::<Vec<_>>().join("."))
        }).collect()
    }

    /// Whether a box could be a child of the one before it, or leave its parent.
    pub fn can_level(&self, group: Id, deeper: bool) -> bool {
        if self.kind.rules().groups != Groups::Boxes || !self.group.contains_key(&group) {
            return false;
        }
        let order = self.groups.leaves();
        let before = order.iter().position(|g| *g == group).and_then(|n| n.checked_sub(1)).map_or(0, |n| self.group[&order[n]].level);
        let level = self.group[&group].level;
        if deeper { level <= before } else { level > 1 }
    }

    /// The level of a new box: that of the one it was added to. But if what follows it belongs to a box before it, the
    /// new one joins those. So no box ever gets another parent because one was added.
    fn take_level(&mut self, new: Id, like: usize) {
        let next = self.groups.leaves().into_iter().skip_while(|g| *g != new).nth(1).map_or(0, |g| self.group[&g].level);
        self.group.get_mut(&new).unwrap().level = like.max(next);
    }

    /// No level is skipped, and the first box is at the top.
    fn close_up(&mut self) {
        let mut before = 0;
        for g in self.groups.leaves() {
            let level = &mut self.group.get_mut(&g).unwrap().level;
            *level = (*level).clamp(1, before + 1);
            before = *level;
        }
    }

    /// Beyond which part of the page a new box goes, as a path in the tree. At the left and right, that is the box
    /// itself. Above and below, it is the whole row that the box stands in, because the others in it share that side
    /// too, and a corner already adds one for a single box.
    fn beyond(&self, group: Id, side: Edge) -> Vec<usize> {
        let mut path = self.groups.path_to(group).unwrap_or_default();
        while !side.is_side() && !path.is_empty() {
            let (n, up) = path.split_last().unwrap();
            let Some(Node::Split { axis, children }) = node_at(&self.groups.root, up) else { break };
            let last = if side.comes_first() { *n == 0 } else { n + 1 == children.len() };
            // A column that isn't the page itself stands in a row.
            if *axis == Axis::Horizontal && (!last || up.is_empty()) {
                break;
            }
            path.pop();
        }
        path
    }

    /// The boxes of that part.
    pub fn beyond_boxes(&self, group: Id, side: Edge) -> Vec<Id> {
        node_at(&self.groups.root, &self.beyond(group, side)).map_or(vec![], leaves)
    }

    // ----- where everything is ------------------------------------------------------------------------

    pub fn place(&self) -> Placed {
        let mut out = Placed::default();
        let bar = self.kind.rules().bar;
        for (g, r) in self.place_tree(At::Groups, Rect::new(0.0, 0.0, self.w, self.h), &mut out) {
            out.groups.push((g, r));
            self.place_panes(At::Group(g), Rect::new(r.x, r.y + bar, r.w, (r.h - bar).max(0.0)), &mut out);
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
            self.h = self.tall(At::Groups, 0.0, self.w);
        }
    }

    /// The page got wider or narrower.
    pub fn set_width(&mut self, w: f32) {
        self.w = w;
        self.freshen();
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
                At::Groups => self.kind.rules().bar + self.tall(At::Group(*id), x, width),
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

    /// Gives a group, pane or slot (with all that is in it) another height, in proportion.
    fn set_tall(&mut self, at: At, node: &Node, factor: f32, placed: &Placed) {
        for leaf in leaves(node) {
            let slots = match at {
                At::Groups => {
                    // The heading keeps its height.
                    let (h, bar) = (placed.group(leaf).h, self.kind.rules().bar);
                    let root = self.group[&leaf].panes.root.clone();
                    self.set_tall(At::Group(leaf), &root, ((h * factor - bar) / (h - bar)).max(0.0), placed);
                    continue;
                }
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
            Op::Split { of: Target::Group(group), axis, new_first, frac } => {
                if r.groups == Groups::One {
                    return Err(No::NotHere);
                }
                let like = self.group.get(group).ok_or(No::Gone)?.level;
                let new = self.new_group();
                let frac = if r.halves { 0.5 } else { *frac };
                self.groups.split(*group, *axis, new, *new_first, frac).map_err(|_| No::Gone)?;
                self.take_level(new, like);
            }
            Op::Split { of: Target::Pane(pane), axis, new_first, frac } => {
                if !r.lines {
                    return Err(No::NotHere);
                }
                if let Node::Leaf(slot) = self.pane.get(pane).ok_or(No::Gone)?.line.root {
                    return self.change(&Op::Split { of: Target::Slot(slot), axis: *axis, new_first: *new_first, frac: *frac });
                }
                let home = self.home(*pane).ok_or(No::Gone)?;
                let new = self.new_pane(Holds::Nothing);
                self.tree_mut(home).split(*pane, *axis, new, *new_first, if r.halves { 0.5 } else { *frac }).unwrap();
            }
            Op::Split { of: Target::Slot(slot), axis, new_first, frac } => {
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
            Op::AddPane { group, side } => {
                if r.groups == Groups::Boxes {
                    return Err(No::NotHere); // on a page, what goes beyond a box is another box
                }
                if !r.grows.contains(side) || !self.at_edge(self.place().group(*group), *side) {
                    return Err(No::NoRoom);
                }
                let new = self.new_pane(Holds::Nothing);
                let axis = side.split_axis();
                if r.tall_as_content && axis == Axis::Horizontal {
                    // Heights follow from the content, so only the tree changes.
                    beside_all(&mut self.tree_mut(At::Group(*group)).root, axis, new, side.comes_first(), 1.0, 1.0, 0.0);
                } else {
                    self.grow(*group, *side, new, r.new[if axis == Axis::Vertical { 0 } else { 1 }]);
                }
            }
            Op::AddApp { side } => {
                if r.groups != Groups::Apps {
                    return Err(No::NotHere);
                }
                if !r.grows.contains(side) {
                    return Err(No::NoRoom);
                }
                let new = self.new_group();
                let axis = side.split_axis();
                let size = r.new[if axis == Axis::Vertical { 0 } else { 1 }];
                let extent = if axis == Axis::Vertical { self.w } else { self.h };
                beside_all(&mut self.groups.root, axis, new, side.comes_first(), extent, size, r.gaps[0]);
                if axis == Axis::Vertical { self.w += size + r.gaps[0] } else { self.h += size + r.gaps[0] }
            }
            Op::AddBox { by, side } => {
                if r.groups != Groups::Boxes {
                    return Err(No::NotHere);
                }
                if !self.group.contains_key(by) {
                    return Err(No::Gone);
                }
                let like = self.beyond_boxes(*by, *side).iter().map(|g| self.group[g].level).min().unwrap_or(1);
                let path = self.beyond(*by, *side);
                let new = self.new_group();
                insert(&mut self.groups.root, &path, side.split_axis(), new, side.comes_first());
                self.take_level(new, like);
            }
            Op::Level { group, deeper } => {
                if r.groups != Groups::Boxes {
                    return Err(No::NotHere);
                }
                if !self.can_level(*group, *deeper) {
                    return Err(No::NoParent);
                }
                for g in self.branch(*group) {
                    let level = &mut self.group.get_mut(&g).unwrap().level;
                    *level = if *deeper { *level + 1 } else { *level - 1 };
                }
            }
            Op::Join { at, path, index, keep_before } => {
                let (keep, go) = if *keep_before { (*index, *index + 1) } else { (*index + 1, *index) };
                let stacked = children_axis(self.tree(*at), path) == Some(Axis::Horizontal);
                let width = self.place().lines.iter().find(|l| l.at == *at && l.path == *path).map_or(0.0, |l| l.rect.w);
                let children = line_at(&mut self.tree_mut(*at).root, path).ok_or(No::Gone)?;
                let Some(Node::Leaf(gone)) = children.get(go).map(|c| c.node.clone()) else { return Err(No::TooMuchWouldGo) };
                let kept = children.get(keep).ok_or(No::Gone)?.node.clone();
                if *at == At::Groups {
                    // The boxes under one that goes move up to its parent.
                    for g in self.branch(gone).into_iter().skip(1) {
                        self.group.get_mut(&g).unwrap().level -= 1;
                    }
                }
                let children = line_at(&mut self.tree_mut(*at).root, path).unwrap();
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
                let levels: Vec<usize> = self.groups.leaves().iter().map(|g| self.group[g].level).collect();
                let children = line_at(&mut self.tree_mut(*at).root, path).ok_or(No::Gone)?;
                if index + 1 >= children.len() {
                    return Err(No::Gone);
                }
                let node = children[*index].node.clone();
                children[*index].node = std::mem::replace(&mut children[index + 1].node, node);
                // Boxes trade their levels too, so that the outline keeps its shape.
                for (g, level) in self.groups.leaves().into_iter().zip(levels) {
                    self.group.get_mut(&g).unwrap().level = level;
                }
            }
            Op::Move { at, path, index, by } => {
                let placed = self.place();
                let line = placed.lines.iter().find(|l| l.at == *at && l.path == *path && l.index == *index).ok_or(No::Gone)?.clone();
                if r.tall_as_content && line.axis == Axis::Horizontal {
                    self.move_stacked(&line, *by, &placed);
                } else {
                    let least = (self.kind.rules().least + if *at == At::Groups && line.axis == Axis::Horizontal { r.bar } else { 0.0 }) / line.extent;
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
            At::Group(_) | At::Inside(_) => {
                let l = self.pane[&id].line.leaves();
                if l.len() > 1 {
                    return None;
                }
                l[0]
            }
            At::Groups => return None,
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

    /// Makes room beyond a side of a group, and puts a pane there. All else keeps its size, or gets larger.
    fn grow(&mut self, group: Id, side: Edge, new: Id, size: f32) {
        let axis = side.split_axis();
        let upright = axis == Axis::Vertical;
        let (outer, inner) = (self.gap(At::Groups), self.gap(At::Group(group)));
        let extent = along(self.place().group(group), axis) - if upright { 0.0 } else { self.kind.rules().bar };
        widen(&mut self.groups.root, group, axis, if upright { self.w } else { self.h }, size + inner, outer);
        beside_all(&mut self.tree_mut(At::Group(group)).root, axis, new, side.comes_first(), extent, size, inner);
        if upright { self.w += size + inner } else { self.h += size + inner }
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
        all(&mut self.groups.root);
        self.group.values_mut().for_each(|g| all(&mut g.panes.root));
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
        self.close_up();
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
            At::Groups => {
                let g = self.group.remove(&id).unwrap();
                g.panes.leaves().into_iter().for_each(|p| self.forget(At::Group(id), p));
            }
            At::Group(_) | At::Inside(_) => {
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
        self.groups.check()?;
        let (mut panes, mut slots) = (vec![], vec![]);
        let mut trees: Vec<&Tiling> = self.group.values().map(|g| &g.panes).collect();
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
        if r.groups == Groups::One && !matches!(self.groups.root, Node::Leaf(_)) {
            return Err("groups in a menu or a box on a canvas".into());
        }
        let mut before = 0;
        for g in self.groups.leaves() {
            let level = self.group.get(&g).map_or(0, |g| g.level);
            if level < 1 || level > before + 1 || (r.groups != Groups::Boxes && level != 1) {
                return Err(format!("{g} has level {level} after {before}"));
            }
            before = level;
        }
        for (name, mut used, there) in [("group", self.groups.leaves(), self.group.keys().copied().collect::<Vec<_>>()), ("pane", panes, self.pane.keys().copied().collect()), ("slot", slots, self.slot.keys().copied().collect())] {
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
        let bar = self.kind.rules().bar;
        if bar > 0.0 {
            parts.extend(placed.groups.iter().map(|(_, r)| Rect::new(r.x, r.y, r.w, bar.min(r.h))));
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

    /// Whether something has nothing beyond that side.
    pub fn at_edge(&self, r: Rect, side: Edge) -> bool {
        match side {
            Edge::Left => r.x < 0.5,
            Edge::Right => r.right() > self.w - 0.5,
            Edge::Top => r.y < 0.5,
            Edge::Bottom => r.bottom() > self.h - 0.5,
        }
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

fn node_at<'a>(node: &'a Node, path: &[usize]) -> Option<&'a Node> {
    path.iter().try_fold(node, |node, i| match node {
        Node::Leaf(_) => None,
        Node::Split { children, .. } => children.get(*i).map(|c| &c.node),
    })
}

fn children_axis(t: &Tiling, path: &[usize]) -> Option<Axis> {
    if let Node::Split { axis, .. } = node_at(&t.root, path)? { Some(*axis) } else { None }
}

/// The three functions that the tree of the layout crate lacks. The first two keep the sizes in pixels.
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

/// Second: `new` gets `size` pixels beside all that is in a tree.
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

/// Third: `new` beside a part of a tree, where the room is shared. Those in its row or column give up the same part
/// each, so that equal ones stay equal.
fn insert(root: &mut Node, path: &[usize], axis: Axis, id: Id, first: bool) {
    let new = |frac: f32| Child { frac, node: Node::Leaf(id) };
    if let Some((n, up)) = path.split_last() {
        if children_axis(&Tiling { root: root.clone() }, up) == Some(axis) {
            let children = line_at(root, up).unwrap();
            let all = children.len() as f32 + 1.0;
            children.iter_mut().for_each(|c| c.frac *= (all - 1.0) / all);
            children.insert(if first { *n } else { n + 1 }, new(1.0 / all));
            return;
        }
        return insert(&mut line_at(root, up).unwrap()[*n].node, &[], axis, id, first);
    }
    let was = Child { frac: 0.5, node: root.clone() };
    *root = Node::Split { axis, children: if first { vec![new(0.5), was] } else { vec![was, new(0.5)] } };
}

/// Puts a whole tree where a leaf was.
fn graft(node: &mut Node, leaf: Id, tree: &Node) {
    match node {
        Node::Leaf(id) if *id == leaf => *node = tree.clone(),
        Node::Leaf(_) => {}
        Node::Split { children, .. } => children.iter_mut().for_each(|c| graft(&mut c.node, leaf, tree)),
    }
}
