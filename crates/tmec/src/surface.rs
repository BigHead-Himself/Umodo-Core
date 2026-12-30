//! One tiling mechanic: a surface is divided into groups (the boxes of a page, the app areas of a window), these into
//! panes, and panes into slots. A pane holds one slot, or a row or column of them, and never another pane. Groups, panes
//! and slots each lie in the same kind of tree, `crate::tiling::Tiling`, which the prototype shell already uses for app
//! areas and inner areas. What differs between a menu, a page and a window is in `Rules`.

use std::collections::BTreeMap;
use std::sync::Arc;
use crate::tiling::{Child, Node, Tiling};
use crate::geom::{Axis, Edge, Rect};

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
    /// Panes show as rows and columns of slots, with fit and even. Without it (a window), every pane has one slot, an
    /// inner area, and the user never sees the word pane.
    pub lines: bool,
    pub groups: Groups,
    /// How tall the heading of a box or the tab bar of an app area is.
    pub bar: f32,
    /// The sides on which something can be added without taking room from what is there.
    pub grows: &'static [Edge],
    /// What is in the slots decides how tall they are. In a window, the window does.
    pub tall_as_content: bool,
    /// Pixels between groups, panes, slots.
    pub gaps: [f32; 3],
    /// How much a new pane or area gets: width, height.
    pub new: [f32; 2],
    /// The least width of a slot that is made or divided. In a window, also the least height.
    pub least: f32,
    /// What the other slots can be squeezed to by something that is added or divided beside their pane or box.
    pub floor: f32,
    /// The least width of a box. As long as it has that, its slots give way.
    pub narrowest: f32,
}

impl Kind {
    pub fn rules(self) -> Rules {
        let content = Rules { lines: true, groups: Groups::One, bar: 0.0, grows: &Edge::ALL, tall_as_content: true, gaps: [0.0, 3.0, 1.0], new: [130.0, 30.0], least: 24.0, floor: 24.0, narrowest: 0.0 };
        match self {
            Kind::Menu => content,
            Kind::IdexBox => Rules { gaps: [0.0, 8.0, 8.0], new: [220.0, 72.0], least: 32.0, floor: 12.0, ..content },
            // The page decides how wide its boxes are together, so one that is added at a side shares the width.
            Kind::Page => Rules { groups: Groups::Boxes, bar: 30.0, grows: &[Edge::Top, Edge::Bottom], gaps: [8.0, 8.0, 8.0], narrowest: 80.0, ..Kind::IdexBox.rules() },
            Kind::Window => Rules { lines: false, groups: Groups::Apps, bar: BAR, grows: &Edge::ALL, tall_as_content: false, gaps: [5.0, 3.0, 0.0], new: [260.0, 180.0], least: 60.0, floor: 60.0, narrowest: 0.0 },
            Kind::FullWindow => Rules { grows: &[], ..Kind::Window.rules() },
        }
    }
}

/// Edges lie on whole pixels, so something can get smaller by this much without having been squeezed.
pub const ROUNDING: f32 = 2.01;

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
}

#[derive(Clone, PartialEq, Debug)]
pub struct Slot {
    pub holds: Holds,
    /// A height set by hand; 0: as its content.
    pub tall: f32,
    /// Which of the texts, pictures and names it shows: its own number, or in a copy that of the slot it was copied from.
    pub look: Id,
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
}

#[derive(Clone, PartialEq, Debug)]
pub struct Surface {
    pub kind: Kind,
    pub w: f32,
    pub h: f32,
    /// The size to which a maximized window goes back.
    pub normal: [f32; 2],
    pub groups: Tiling,
    pub group: BTreeMap<Id, Group>,
    pub pane: BTreeMap<Id, Pane>,
    pub slot: BTreeMap<Id, Slot>,
    pub measure: Measure,
    /// What a group has around its panes, in pixels: left, top, right and bottom, as the panels of an app area. Without
    /// it, the bar at the top.
    pub around: BTreeMap<Id, [f32; 4]>,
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
    pub fn group(&self, id: Id) -> Rect {
        self.groups.iter().find(|s| s.0 == id).map_or(Rect::ZERO, |s| s.1)
    }
    pub fn slot_at(&self, x: f32, y: f32) -> Option<Id> {
        self.slots.iter().find(|(_, r)| r.contains(x, y)).map(|s| s.0)
    }
    /// Something in one of the trees.
    pub fn leaf(&self, at: At, id: Id) -> Rect {
        match at {
            At::Groups => self.group(id),
            At::Group(_) => self.pane(id),
            At::Line(_) => self.slot(id),
        }
    }
    /// All of a part of a tree.
    fn part(&self, at: At, node: &Node) -> Rect {
        around(leaves(node).into_iter().map(|id| self.leaf(at, id)))
    }
}

/// What a bullet belongs to, and so what it adds or divides: a box or app area, a pane, a slot or inner area.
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

/// What was copied or cut: a slot, a pane or a box, together with the surface as it was then.
#[derive(Clone, PartialEq)]
pub struct Clip {
    pub of: Target,
    pub from: Surface,
    /// Whether it was cut.
    pub cut: bool,
}

impl std::fmt::Debug for Clip {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?} of {}", self.of, crate::file::write(&self.from))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /// A bullet is dragged inwards: divided in two, with a new and empty part on that side, `new` pixels wide or tall. A
    /// slot that is divided along its row or column, or alone in its pane, gives another slot in that pane. Across it, two
    /// panes: then its pane is divided too, as a pane only holds slots.
    Split { of: Target, side: Edge, new: f32 },
    /// A bullet is clicked: another one on that side, along the longest edge that this side is a part of. For a slot of a
    /// row or column, across it, that is a split in the middle.
    Add { by: Target, side: Edge },
    /// The same with vkc0 held, where that edge is longer than the side: only along the side, so in the room of the one
    /// whose bullet it is, which is divided in the middle.
    AddShort { by: Target, side: Edge },
    /// From the menu of an edge: one grows over the other as far as it is long itself. The other keeps the rest, and goes
    /// if there is none.
    Join { at: At, grow: Id, into: Id },
    Swap { at: At, path: Vec<usize>, index: usize },
    /// An edge is dragged by some pixels.
    Move { at: At, path: Vec<usize>, index: usize, by: f32 },
    /// An outer border is dragged: all of it gets that size, in proportion. A page has the width of its window, and only
    /// its last row of boxes follows.
    Resize { w: f32, h: f32 },
    Size { pane: Id, sizing: Sizing },
    Fill { slot: Id, with: Option<String> },
    /// A box becomes a child of the one before it, or leaves its parent, together with all boxes under it.
    Level { group: Id, deeper: bool },
    /// Something is cut, and what is beside it fills the gap. The last one of a box, and the last box of a page, are
    /// emptied instead.
    TakeOut { of: Target },
    /// What was copied goes where something else is, and takes its place.
    Paste { into: Target, clip: Arc<Clip> },
}

/// An edge at which something new can go.
struct Spot {
    /// The tree, and whether it was made anew for this edge.
    root: Node,
    anew: bool,
    /// The part of it beside which that goes.
    path: Vec<usize>,
    /// From where to where the edge goes.
    span: (f32, f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum No {
    /// This kind of surface doesn't have that.
    NotHere,
    /// More than one slot, pane or area would have to give way.
    TooMuchWouldGo,
    /// What is left couldn't be divided by straight lines from side to side any more.
    Crossed,
    TooSmall,
    /// No box before it could be its parent, or it has none to leave.
    NoParent,
    Gone,
}

pub fn axis_of(line: &Tiling) -> Option<Axis> {
    match &line.root {
        Node::Leaf(_) => None,
        Node::Split { axis, .. } => Some(*axis),
    }
}

pub fn along(r: Rect, axis: Axis) -> f32 {
    if axis == Axis::Vertical { r.w } else { r.h }
}

/// The rectangle around several.
pub fn around(all: impl Iterator<Item = Rect>) -> Rect {
    let mut all = all.collect::<Vec<_>>().into_iter();
    let first = all.next().unwrap_or(Rect::ZERO);
    all.fold(first, |a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    })
}

/// Whether something lies at a side of what it is in.
fn touches(all: Rect, r: Rect, side: Edge) -> bool {
    let far = match side {
        Edge::Left => r.x - all.x,
        Edge::Right => all.right() - r.right(),
        Edge::Top => r.y - all.y,
        Edge::Bottom => all.bottom() - r.bottom(),
    };
    far < 0.5
}

type Asks = dyn Fn(Kind, &str, f32) -> (f32, f32) + Send + Sync;

/// Tells how wide something would like to be, and how tall it must be at a width. Whoever shows a surface knows what is in
/// its slots, so it brings its own; `""` asks for an empty slot. All are equal, since a surface is compared by what it is
/// made of.
#[derive(Clone)]
pub struct Measure(pub Arc<Asks>);

impl Measure {
    pub fn new(f: impl Fn(Kind, &str, f32) -> (f32, f32) + Send + Sync + 'static) -> Measure {
        Measure(Arc::new(f))
    }
    fn needs(&self, kind: Kind, with: &str, width: f32) -> (f32, f32) {
        (self.0)(kind, with, width)
    }
}

impl Default for Measure {
    fn default() -> Measure {
        Measure::new(samples)
    }
}

impl PartialEq for Measure {
    fn eq(&self, _: &Measure) -> bool {
        true
    }
}

impl std::fmt::Debug for Measure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Measure")
    }
}

/// The sizes of the sample contents that the demo and the tests fill slots with.
pub fn samples(kind: Kind, with: &str, width: f32) -> (f32, f32) {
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

/// How low an empty slot can be made by hand: a row of a menu, or a line of text.
const LOWEST: f32 = 30.0;

impl Surface {
    pub fn new(kind: Kind, w: f32, h: f32) -> Surface {
        let mut s = Surface { kind, w, h, normal: [w, h], groups: Tiling::single(1), group: BTreeMap::new(), pane: BTreeMap::new(), slot: BTreeMap::new(), measure: Measure::default(), around: BTreeMap::new(), next: 1 };
        s.new_group();
        s.settle();
        s
    }

    fn id(&mut self) -> Id {
        self.next += 1;
        self.next - 1
    }

    /// A number that nothing here has yet, for something that is put in from outside.
    pub fn new_id(&mut self) -> Id {
        self.id()
    }

    pub fn set_next(&mut self, next: Id) {
        self.next = next;
    }

    fn new_group(&mut self) -> Id {
        let (g, p) = (self.id(), self.new_pane());
        let title = if self.kind.rules().groups == Groups::Apps { APPS[g as usize % APPS.len()] } else { "" };
        self.group.insert(g, Group { panes: Tiling::single(p), title: title.into(), level: 1 });
        g
    }

    fn new_pane(&mut self) -> Id {
        let (p, s) = (self.id(), self.new_slot());
        self.pane.insert(p, Pane { line: Tiling::single(s), sizing: Sizing::Even });
        p
    }

    fn new_slot(&mut self) -> Id {
        let s = self.id();
        self.slot.insert(s, Slot { holds: Holds::Nothing, tall: 0.0, look: s });
        s
    }

    pub fn tree(&self, at: At) -> &Tiling {
        match at {
            At::Groups => &self.groups,
            At::Group(g) => &self.group[&g].panes,
            At::Line(p) => &self.pane[&p].line,
        }
    }

    fn tree_mut(&mut self, at: At) -> &mut Tiling {
        match at {
            At::Groups => &mut self.groups,
            At::Group(g) => &mut self.group.get_mut(&g).unwrap().panes,
            At::Line(p) => &mut self.pane.get_mut(&p).unwrap().line,
        }
    }

    fn there(&self, at: At) -> bool {
        match at {
            At::Groups => true,
            At::Group(g) => self.group.contains_key(&g),
            At::Line(p) => self.pane.contains_key(&p),
        }
    }

    pub fn gap(&self, at: At) -> f32 {
        self.kind.rules().gaps[match at {
            At::Groups => 0,
            At::Group(_) => 1,
            At::Line(_) => 2,
        }]
    }

    /// A window fills the screen, or goes back to the size it had.
    pub fn maximize(&mut self, w: f32, h: f32) {
        match self.kind {
            Kind::Window => {
                self.normal = [self.w, self.h];
                self.kind = Kind::FullWindow;
                self.set_size(w, h);
            }
            Kind::FullWindow => {
                self.kind = Kind::Window;
                self.set_size(self.normal[0], self.normal[1]);
            }
            _ => {}
        }
    }

    /// The group a pane is in.
    pub fn home(&self, pane: Id) -> Option<Id> {
        self.group.iter().find(|(_, g)| g.panes.contains(pane)).map(|(g, _)| *g)
    }

    pub fn pane_of(&self, slot: Id) -> Option<Id> {
        self.pane.iter().find(|(_, p)| p.line.contains(slot)).map(|(p, _)| *p)
    }

    pub fn group_of(&self, slot: Id) -> Option<Id> {
        self.home(self.pane_of(slot)?)
    }

    pub fn has(&self, of: Target) -> bool {
        match of {
            Target::Group(g) => self.group.contains_key(&g),
            Target::Pane(p) => self.pane.contains_key(&p),
            Target::Slot(s) => self.slot.contains_key(&s),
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

    // ----- where everything is ------------------------------------------------------------------------

    pub fn place(&self) -> Placed {
        let mut out = Placed::default();
        for (g, r) in self.place_tree(At::Groups, Rect::new(0.0, 0.0, self.w, self.h), &mut out) {
            out.groups.push((g, r));
            for (p, r) in self.place_tree(At::Group(g), self.within(g, r), &mut out) {
                out.panes.push((p, r));
                let slots = self.place_tree(At::Line(p), r, &mut out);
                out.slots.extend(slots);
            }
        }
        out
    }

    /// What a group has around its panes: left, top, right and bottom.
    fn frame(&self, g: Id) -> [f32; 4] {
        self.around.get(&g).copied().unwrap_or([0.0, self.kind.rules().bar, 0.0, 0.0])
    }

    /// The part of a group that its panes are in.
    fn within(&self, g: Id, r: Rect) -> Rect {
        let Some([left, top, right, bottom]) = self.around.get(&g) else { return below(r, self.kind.rules().bar) };
        Rect::new(r.x + left, r.y + top, (r.w - left - right).max(0.0), (r.h - top - bottom).max(0.0))
    }

    fn place_tree(&self, at: At, r: Rect, out: &mut Placed) -> Vec<(Id, Rect)> {
        let (leaves, lines) = self.tree(at).layout(r, self.gap(at));
        out.lines.extend(lines.into_iter().map(|l| Line { at, path: l.path, index: l.index, axis: l.axis, rect: l.rect, extent: l.extent }));
        leaves.into_iter().map(|l| (l.leaf, l.rect)).collect()
    }

    /// Where the panes of a group are, or the groups of the surface, or the slots of a pane.
    pub fn region(&self, at: At, placed: &Placed) -> Rect {
        match at {
            At::Groups => Rect::new(0.0, 0.0, self.w, self.h),
            At::Group(g) => self.within(g, placed.group(g)),
            At::Line(p) => placed.pane(p),
        }
    }

    // ----- heights that follow from the content -----------------------------------------------------------

    /// Sets the shares of everything that is stacked to what the content needs at its width, and the surface's height
    /// to the sum. Placing is then the same as in a window.
    pub fn settle(&mut self) {
        if self.kind.rules().tall_as_content {
            self.h = self.tall(At::Groups, 0.0, self.w).round();
        }
    }

    /// The page got wider or narrower, or the screen of a maximized window has another size.
    pub fn set_size(&mut self, w: f32, h: f32) {
        (self.w, self.h) = (w, h);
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
                At::Line(_) => self.tall_slot(*id, width),
                At::Groups => {
                    let [left, top, right, bottom] = self.frame(*id);
                    top + bottom + self.tall(At::Group(*id), x + left, (width - left - right).max(1.0))
                }
                At::Group(_) => self.tall(At::Line(*id), x, width),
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

    /// What is in a slot is never cut off. An empty one can be made lower than it is by itself.
    fn tall_slot(&self, slot: Id, width: f32) -> f32 {
        let s = &self.slot[&slot];
        match &s.holds {
            Holds::Nothing if s.tall > 0.0 => s.tall.max(LOWEST),
            Holds::Nothing => self.measure.needs(self.kind, "", width).1,
            Holds::Content(c) => self.measure.needs(self.kind, c, width).1.max(s.tall),
        }
    }

    /// How tall a slot has to be, where its content decides.
    pub fn need(&self, slot: Id, width: f32) -> Option<f32> {
        self.kind.rules().tall_as_content.then(|| self.tall_slot(slot, width))
    }

    /// How tall a part of a tree is if its slots are as tall as `slot` says.
    fn height(&self, at: At, node: &Node, slot: &dyn Fn(Id) -> f32) -> f32 {
        match node {
            Node::Leaf(id) => match at {
                At::Line(_) => slot(*id),
                At::Group(_) => self.height(At::Line(*id), &self.pane[id].line.root, slot),
                At::Groups => {
                    let [_, top, _, bottom] = self.frame(*id);
                    top + bottom + self.height(At::Group(*id), &self.group[id].panes.root, slot)
                }
            },
            Node::Split { axis, children } => {
                let each = children.iter().map(|c| self.height(at, &c.node, slot));
                if *axis == Axis::Vertical {
                    return each.fold(0.0, f32::max);
                }
                let n = children.len() as f32;
                (if self.even_column(at) { each.fold(0.0, f32::max) * n } else { each.sum::<f32>() }) + self.gap(at) * (n - 1.0)
            }
        }
    }

    fn even_column(&self, at: At) -> bool {
        matches!(at, At::Line(p) if self.pane[&p].sizing == Sizing::Even)
    }

    /// How low a slot can be made at the width that it has.
    fn lowest(&self, slot: Id, placed: &Placed) -> f32 {
        match &self.slot[&slot].holds {
            Holds::Nothing => LOWEST,
            Holds::Content(c) => self.measure.needs(self.kind, c, placed.slot(slot).w).1,
        }
    }

    /// Sets heights by hand, so that a part of a tree becomes that tall: each slot in proportion to what `slot` says,
    /// but none lower than it can be.
    fn make_tall(&mut self, at: At, node: &Node, tall: f32, slot: &dyn Fn(Id) -> f32, placed: &Placed) {
        match node {
            Node::Leaf(id) => match at {
                At::Line(_) => {
                    let s = self.slot.get_mut(id).unwrap();
                    s.tall = (tall.max(if s.holds == Holds::Nothing { LOWEST } else { 1.0 }) * 100.0).round() / 100.0;
                }
                At::Group(_) => self.make_tall(At::Line(*id), &self.pane[id].line.root.clone(), tall, slot, placed),
                At::Groups => {
                    let [_, top, _, bottom] = self.frame(*id);
                    self.make_tall(At::Group(*id), &self.group[id].panes.root.clone(), tall - top - bottom, slot, placed)
                }
            },
            Node::Split { axis: Axis::Vertical, children } => children.iter().for_each(|c| self.make_tall(at, &c.node, tall, slot, placed)),
            Node::Split { axis: Axis::Horizontal, children } => {
                let even = self.even_column(at);
                let each = |f: &dyn Fn(Id) -> f32| children.iter().map(|c| self.height(at, &c.node, f)).collect::<Vec<f32>>();
                let (mut want, low) = (each(slot), each(&|s| self.lowest(s, placed)));
                if even {
                    want.fill(1.0);
                }
                let room = tall - self.gap(at) * (children.len() as f32 - 1.0);
                // Those that would get too low stay as low as they can be, and the others share the rest.
                let mut fixed = vec![false; want.len()];
                loop {
                    let of = |v: &[f32], f: bool| v.iter().zip(&fixed).filter(|x| *x.1 == f).map(|x| x.0).sum::<f32>();
                    let scale = (room - of(&low, true)).max(0.0) / of(&want, false).max(0.01);
                    let next: Vec<bool> = (0..want.len()).map(|n| fixed[n] || want[n] * scale < low[n]).collect();
                    if next == fixed || even {
                        want.iter_mut().zip(&low).zip(&fixed).for_each(|((w, l), f)| *w = if *f { *l } else { *w * scale });
                        break;
                    }
                    fixed = next;
                }
                for (c, h) in children.iter().zip(want) {
                    self.make_tall(at, &c.node, h, slot, placed);
                }
            }
        }
    }

    /// All slots in a part of a tree.
    fn slots_in(&self, at: At, node: &Node) -> Vec<Id> {
        leaves(node).into_iter().flat_map(|id| match at {
            At::Line(_) => vec![id],
            At::Group(_) => self.pane[&id].line.leaves(),
            At::Groups => self.slots_in(At::Group(id), &self.group[&id].panes.root),
        }).collect()
    }

    /// Its height, if all in it has one that was set by hand.
    fn by_hand(&self, at: At, node: &Node) -> Option<f32> {
        let all = self.slots_in(at, node).iter().all(|s| self.slot[s].tall > 0.0);
        all.then(|| self.height(at, node, &|s| self.slot[&s].tall))
    }

    /// A column whose slots are all as tall as the tallest keeps those heights when one of them changes.
    fn hold(&mut self, pane: Id, placed: &Placed) {
        let p = &self.pane[&pane];
        if self.kind.rules().tall_as_content && p.sizing == Sizing::Even && axis_of(&p.line) == Some(Axis::Horizontal) {
            for s in p.line.leaves() {
                self.slot.get_mut(&s).unwrap().tall = placed.slot(s).h;
            }
            self.pane.get_mut(&pane).unwrap().sizing = Sizing::Fit;
        }
    }

    // ----- how small something can get ----------------------------------------------------------------------

    /// A column that stands beside a taller one is stretched, all of it in proportion. Before one part of it changes, all
    /// get the heights that they show, so that nothing else moves.
    fn pin(&mut self, of: Target, placed: &Placed) {
        let mut chain = vec![];
        let mut up = of;
        loop {
            let (at, id) = match up {
                Target::Group(g) => (At::Groups, g),
                Target::Pane(p) => (At::Group(self.home(p).unwrap()), p),
                Target::Slot(s) => (At::Line(self.pane_of(s).unwrap()), s),
            };
            chain.push((at, id));
            up = match at {
                At::Groups => break,
                At::Group(g) => Target::Group(g),
                At::Line(p) => Target::Pane(p),
            };
        }
        for (at, id) in chain.into_iter().rev() {
            let mut node = self.tree(at).root.clone();
            loop {
                let Node::Split { axis, children } = &node else { break };
                let r = placed.part(at, &node);
                if *axis == Axis::Horizontal && self.clone().tall_node(at, &mut node.clone(), r.x, r.w) + 0.5 < r.h {
                    for s in self.slots_in(at, &node) {
                        self.slot.get_mut(&s).unwrap().tall = placed.slot(s).h;
                        let p = self.pane_of(s).unwrap();
                        if self.even_column(At::Line(p)) && axis_of(&self.pane[&p].line) == Some(Axis::Horizontal) {
                            self.pane.get_mut(&p).unwrap().sizing = Sizing::Fit;
                        }
                    }
                    return;
                }
                let next = children.iter().find(|c| has(&c.node, id)).unwrap().node.clone();
                node = next;
            }
        }
    }

    /// The least extent of a part of a tree along an axis, while all in it keeps its share and no slot gets below `slot`.
    fn least(&self, at: At, node: &Node, axis: Axis, slot: f32) -> f32 {
        let r = self.kind.rules();
        match node {
            Node::Leaf(id) => match at {
                At::Line(_) => slot,
                At::Group(_) => self.least(At::Line(*id), &self.pane[id].line.root, axis, slot),
                At::Groups => {
                    let inside = self.least(At::Group(*id), &self.group[id].panes.root, axis, slot);
                    if axis == Axis::Vertical { inside.max(r.narrowest) } else { inside + r.bar }
                }
            },
            Node::Split { axis: a, children } => {
                let each = children.iter().map(|c| (c.frac, self.least(at, &c.node, axis, slot)));
                // One pixel more, since edges lie on whole pixels.
                if *a == axis { each.map(|(share, least)| (least + 1.0) / share).fold(0.0, f32::max) + self.gap(at) * (children.len() as f32 - 1.0) } else { each.map(|e| e.1).fold(0.0, f32::max) }
            }
        }
    }

    /// The gap that comes between the two parts of something that is divided, and the tree it is in.
    fn inside(&self, of: Target, axis: Axis) -> Option<(At, Id, f32)> {
        let (at, id) = match of {
            Target::Group(g) => (At::Groups, g),
            Target::Pane(p) => (At::Group(self.home(p)?), p),
            Target::Slot(s) => {
                let p = self.pane_of(s)?;
                if !self.kind.rules().lines {
                    return self.inside(Target::Pane(p), axis);
                }
                let across = axis_of(&self.pane[&p].line).is_some_and(|a| a != axis);
                return Some((At::Line(p), s, if across { self.gap(At::Group(0)) } else { self.gap(At::Line(p)) }));
            }
        };
        Some((at, id, self.gap(at)))
    }

    /// Something divided from one of its sides up to a point, or in the middle: the change, and where the new part would
    /// be. Nothing if it is too small for two.
    pub fn cut(&self, placed: &Placed, of: Target, side: Edge, to: Option<(f32, f32)>) -> Option<(Op, Rect)> {
        let rules = self.kind.rules();
        let axis = side.split_axis();
        let (at, id, gap) = self.inside(of, axis)?;
        let r = of.rect(placed);
        let room = along(r, axis) - gap;
        let want = to.map_or(room / 2.0, |(x, y)| r.distance_to(side, x, y) - gap / 2.0);
        let bar = if at == At::Groups { rules.bar } else { 0.0 };
        let new = if rules.tall_as_content && axis == Axis::Horizontal {
            // Where it is too low for two, the new part gets the size that was asked for, and the surface grows.
            match self.heights(placed, of) {
                Some((low, high)) => want.round().clamp(low, high),
                None => want.max(if to.is_none() { bar + rules.new[1] } else { 0.0 }).round().max(bar + LOWEST),
            }
        } else {
            let low = if axis == Axis::Vertical { if at == At::Groups { rules.least.max(rules.narrowest) } else { rules.least } } else { rules.least + bar };
            let old = self.least(at, &Node::Leaf(id), axis, if matches!(of, Target::Slot(_)) { rules.least } else { rules.floor });
            if low + old > room {
                return None;
            }
            want.round().clamp(low, room - old)
        };
        Some((Op::Split { of, side, new }, r.strip(side, new)))
    }

    /// How low and how high the new part can be when something is divided into an upper and a lower part, while the content
    /// still fits. Nothing if there is no room for two.
    pub fn heights(&self, placed: &Placed, of: Target) -> Option<(f32, f32)> {
        let (at, id, gap) = self.inside(of, Axis::Horizontal)?;
        let r = of.rect(placed);
        let low = LOWEST + if at == At::Groups { self.kind.rules().bar } else { 0.0 };
        let high = r.h - gap - self.lowest_of(at, &Node::Leaf(id), r.x, r.w);
        (low <= high).then_some((low, high))
    }

    /// How low a part of a tree can get at a width, with all that is in it as low as it can be.
    fn lowest_of(&self, at: At, node: &Node, x: f32, width: f32) -> f32 {
        let mut own = self.clone();
        own.slot.values_mut().for_each(|s| s.tall = if s.holds == Holds::Nothing { 1.0 } else { 0.0 });
        own.tall_node(at, &mut node.clone(), x, width)
    }

    /// Whether a change would work.
    pub fn can(&self, op: &Op) -> bool {
        self.after(op).is_some()
    }

    /// What a change would make of it, if it works.
    pub fn after(&self, op: &Op) -> Option<Surface> {
        let mut next = self.clone();
        next.apply(op).is_ok().then_some(next)
    }

    /// Whether something that is there now is smaller in `next`: a slot, or several together as a pane, a box or an app area.
    pub fn squeezed_in(&self, placed: &Placed, next: &Surface) -> bool {
        let now = next.place();
        let smaller = |r: Rect, q: Rect| q.w < r.w - ROUNDING || q.h < r.h - ROUNDING;
        // A text that gets wider may need fewer lines: then it is lower, but has all the room it wants.
        let wider = |r: Rect, q: Rect| q.w > r.w + ROUNDING;
        // A pane that is taken apart is several panes afterwards, which says nothing about its slots.
        let whole = |p: Id| self.pane[&p].line.leaves().iter().all(|s| next.pane_of(*s) == Some(p));
        let slots = placed.slots.iter().map(|(id, r)| (*r, now.slot(*id)));
        let panes = placed.panes.iter().filter(|p| whole(p.0)).map(|(id, r)| (*r, now.pane(*id)));
        let groups = placed.groups.iter().map(|(id, r)| (*r, now.group(*id)));
        slots.chain(panes).chain(groups).any(|(r, q)| smaller(r, q) && !wider(r, q))
    }

    // ----- what the user does -------------------------------------------------------------------------------

    pub fn apply(&mut self, op: &Op) -> Result<(), No> {
        match op {
            Op::Add { by, side } => {
                *self = self.added(*by, *side)?.0;
                return Ok(());
            }
            Op::AddShort { by, side } => {
                let (at, id) = self.level(*by)?;
                let placed = self.place();
                if self.spots(at, id, *side, &placed).len() < 2 {
                    return Err(No::NotHere); // its side is all of the edge
                }
                return self.apply(&self.cut(&placed, *by, *side, None).ok_or(No::TooSmall)?.0);
            }
            Op::TakeOut { of } => {
                *self = self.taken_out(*of)?;
                return Ok(());
            }
            Op::Paste { into, clip } => {
                *self = self.pasted(*into, clip)?;
                return Ok(());
            }
            _ => {}
        }
        let mut next = self.clone();
        next.change(op)?;
        self.settled(next, op).map(|next| *self = next)
    }

    /// What is worked out after a change, and whether it fits.
    fn settled(&self, mut next: Surface, op: &Op) -> Result<Surface, No> {
        if let Op::Split { of, side, .. } | Op::Add { by: of @ Target::Slot(_), side } = op {
            next.as_low(self, *of, *side);
        }
        next.freshen();
        if !matches!(op, Op::Fill { .. }) {
            next.fits(self, op)?;
        }
        Ok(next)
    }

    /// In which tree something is beside which something new can go. Not for the slots of a row or column: they have that
    /// row or column, and what is across it is a matter of their pane.
    fn level(&self, by: Target) -> Result<(At, Id), No> {
        let r = self.kind.rules();
        match by {
            _ if !self.has(by) => Err(No::Gone),
            Target::Group(g) if r.groups != Groups::One => Ok((At::Groups, g)),
            Target::Pane(p) if r.lines => Ok((At::Group(self.home(p).unwrap()), p)),
            Target::Slot(s) if !r.lines => self.pane_of(s).map(|p| (At::Group(self.home(p).unwrap()), p)).ok_or(No::Gone),
            _ => Err(No::NotHere),
        }
    }

    /// Another one on that side: what that would make of it, and from where to where the edge goes at which it comes. That
    /// is the longest one at which there is room.
    pub fn added(&self, by: Target, side: Edge) -> Result<(Surface, (f32, f32)), No> {
        let (op, placed) = (Op::Add { by, side }, self.place());
        if matches!(by, Target::Slot(_)) && self.kind.rules().lines {
            let mut next = self.clone();
            next.change(&op)?;
            return Ok((self.settled(next, &op)?, span(by.rect(&placed), turned(side.split_axis()))));
        }
        let (at, id) = self.level(by)?;
        let mut why = No::TooSmall;
        for (n, spot) in self.spots(at, id, side, &placed).into_iter().enumerate() {
            let mut next = self.clone();
            next.add_at(at, side, &spot, n == 0, &placed);
            match self.settled(next, &op) {
                Ok(next) => return Ok((next, spot.span)),
                Err(no) => why = no,
            }
        }
        Err(why)
    }

    /// From where to where the longest edge goes that a side is a part of, whether or not there is room at it.
    pub fn longest(&self, by: Target, side: Edge, placed: &Placed) -> Option<(f32, f32)> {
        let (at, id) = self.level(by).ok()?;
        self.spots(at, id, side, placed).first().map(|s| s.span)
    }

    /// What a click on a bullet does: the change, what comes out of it, and from where to where its edge goes. With `short`
    /// (vkc0 held) the edge is no longer than the side, and otherwise as long as it can be. Where there is only one of the
    /// two, or no room for the other, it is the same with and without.
    pub fn click(&self, by: Target, side: Edge, short: bool) -> Option<(Op, Surface, (f32, f32))> {
        let long = || self.added(by, side).ok().map(|(next, edge)| (Op::Add { by, side }, next, edge));
        let op = Op::AddShort { by, side };
        let near = || self.after(&op).map(|next| (op.clone(), next, span(by.rect(&self.place()), turned(side.split_axis()))));
        if short { near().or_else(long) } else { long().or_else(near) }
    }

    /// Something new beside something low is as low, instead of making all of it taller.
    fn as_low(&mut self, before: &Surface, of: Target, side: Edge) {
        let r = self.kind.rules();
        if !r.tall_as_content || !side.is_side() {
            return;
        }
        let placed = before.place();
        let r = of.rect(&placed);
        let mut natural = before.clone();
        let h = match of {
            Target::Slot(s) => natural.tall_slot(s, r.w),
            Target::Group(g) => natural.tall(At::Group(g), r.x, r.w),
            Target::Pane(p) => natural.tall(At::Line(p), r.x, r.w),
        };
        if h < self.measure.needs(self.kind, "", r.w).1 {
            self.slot.iter_mut().filter(|s| !before.slot.contains_key(s.0)).for_each(|(_, s)| s.tall = h.max(LOWEST));
        }
    }

    /// Nothing may become too small to use, unless it was before.
    fn fits(&self, before: &Surface, op: &Op) -> Result<(), No> {
        let r = self.kind.rules();
        let (was, now) = (before.place(), self.place());
        let touched: Vec<Id> = match op {
            Op::Split { of: Target::Slot(s), .. } => vec![*s],
            Op::Add { by: Target::Slot(s), .. } if r.lines => self.pane_of(*s).map_or(vec![], |p| self.pane[&p].line.leaves()),
            _ => vec![],
        };
        // Divided into upper and lower parts, something narrow gives two that are just as narrow.
        let sideways = !matches!(op, Op::Split { side, .. } | Op::Add { side, .. } if !side.is_side());
        // Where one slot of a row becomes a pane, wider gaps take their room from all.
        let gaps = if matches!(op, Op::Split { of: Target::Slot(_), .. } | Op::Add { by: Target::Slot(_), .. }) { 2.0 * (r.gaps[1] - r.gaps[2]).max(0.0) } else { 0.0 };
        for (s, q) in &now.slots {
            let old = was.slot(*s);
            let is_new = !before.slot.contains_key(s);
            // Edges lie on whole pixels, which can take one away.
            let least = if is_new || touched.contains(s) { r.least } else { r.floor } - 1.01;
            if (q.w < least && (is_new && sideways || q.w + gaps.max(1.01) < old.w)) || (!r.tall_as_content && q.h < least && (is_new || q.h < old.h)) {
                return Err(No::TooSmall);
            }
        }
        for (g, q) in &now.groups {
            if q.w < r.narrowest - 1.01 && (!before.group.contains_key(g) && sideways || before.group.contains_key(g) && q.w < was.group(*g).w) {
                return Err(No::TooSmall);
            }
        }
        Ok(())
    }

    fn change(&mut self, op: &Op) -> Result<(), No> {
        let r = self.kind.rules();
        match op {
            Op::Split { of, .. } | Op::Add { by: of, .. } if !self.has(*of) => return Err(No::Gone),
            Op::Split { of: Target::Group(_), .. } if r.groups == Groups::One => return Err(No::NotHere),
            Op::Split { of: Target::Pane(_), .. } if !r.lines => return Err(No::NotHere),
            Op::Split { of, side, new } => self.divide(*of, *side, *new),
            Op::Add { by: Target::Slot(slot), side } => {
                let pane = self.pane_of(*slot).unwrap();
                let axis = axis_of(&self.pane[&pane].line);
                if axis.is_some_and(|a| a != side.split_axis()) {
                    // A row has no place above its slots. The one that was clicked shares its room.
                    let half = self.cut(&self.place(), Target::Slot(*slot), *side, None).ok_or(No::TooSmall)?.0;
                    return self.change(&half);
                }
                let new = self.new_slot();
                let p = self.pane.get_mut(&pane).unwrap();
                if axis.is_none() {
                    // A row starts with slots of the same width, a column with slots as tall as what they hold.
                    p.sizing = if side.is_side() { Sizing::Even } else { Sizing::Fit };
                }
                p.line.split(*slot, side.split_axis(), new, side.comes_first(), 0.5).unwrap();
                self.even_out(pane, Some(new));
            }
            // Those go at an edge, see `added`.
            Op::Add { .. } | Op::AddShort { .. } => return Err(No::NotHere),
            Op::TakeOut { .. } | Op::Paste { .. } => return Err(No::NotHere),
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
            Op::Join { at, grow, into } => self.join(*at, *grow, *into)?,
            Op::Resize { w, h } => self.resize(*w, *h)?,
            Op::Swap { at, path, index } => {
                if !self.there(*at) {
                    return Err(No::Gone);
                }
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
                if let At::Line(p) = at {
                    self.hold(*p, &placed);
                    // In a column, a slot is as tall as its content unless a height is set, which is what fit means too.
                    self.pane.get_mut(p).unwrap().sizing = if line.axis == Axis::Vertical { Sizing::Hand } else { Sizing::Fit };
                }
                if r.tall_as_content && line.axis == Axis::Horizontal {
                    self.move_stacked(&line, *by, &placed);
                } else {
                    let slot = if matches!(at, At::Line(_)) { r.least } else { r.floor };
                    let children = line_at(&mut self.tree_mut(*at).root, path).unwrap().clone();
                    let (a, b) = (&children[*index], &children[index + 1]);
                    // One that is smaller than that already stays as it is.
                    let spare = |c: &Child| (c.frac * line.extent - self.least(*at, &c.node, line.axis, slot)).max(0.0);
                    let by = by.clamp(-spare(a), spare(b)) / line.extent;
                    let children = line_at(&mut self.tree_mut(*at).root, path).unwrap();
                    children[*index].frac += by;
                    children[index + 1].frac -= by;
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
                (s.holds, s.look) = (with.clone().map_or(Holds::Nothing, Holds::Content), *slot);
                self.even_out(self.pane_of(*slot).unwrap(), None);
            }
        }
        Ok(())
    }

    /// Something in two, with a new part of that size on one side of it.
    fn divide(&mut self, of: Target, side: Edge, new: f32) {
        let r = self.kind.rules();
        let axis = side.split_axis();
        let by_content = r.tall_as_content && axis == Axis::Horizontal;
        let placed = self.place();
        let rect = of.rect(&placed);
        let level = if let Target::Group(g) = of { self.group[&g].level } else { 1 };
        let room_for_two = !by_content || self.heights(&placed, of).is_some();
        let across = matches!(of, Target::Slot(s) if axis_of(&self.pane[&self.pane_of(s).unwrap()].line).is_some_and(|a| a != axis));
        if r.tall_as_content && (by_content || across) {
            self.pin(of, &placed);
        }
        let gap = self.inside(of, axis).unwrap().2;
        // What is divided, in which tree, and what comes beside it.
        let (at, id, part) = match of {
            Target::Group(g) => (At::Groups, g, self.new_group()),
            Target::Pane(p) => (At::Group(self.home(p).unwrap()), p, self.new_pane()),
            Target::Slot(s) => {
                let p = self.pane_of(s).unwrap();
                if r.lines && axis_of(&self.pane[&p].line).is_none_or(|a| a == axis) {
                    self.hold(p, &placed);
                    self.pane.get_mut(&p).unwrap().sizing = if axis == Axis::Vertical { Sizing::Hand } else { Sizing::Fit };
                    (At::Line(p), s, self.new_slot())
                } else {
                    let p = self.alone(s, &placed);
                    (At::Group(self.home(p).unwrap()), p, self.new_pane())
                }
            }
        };
        let rest = along(rect, axis) - gap - new;
        if by_content {
            if room_for_two {
                self.make_tall(at, &Node::Leaf(id), rest, &|s| placed.slot(s).h.max(1.0), &placed);
            } else if self.lowest_of(at, &Node::Leaf(id), rect.x, rect.w) < rect.h - 0.5 {
                // The old one gets as low as it can. If it is already, nothing in it changes.
                for s in self.slots_in(at, &Node::Leaf(id)) {
                    let slot = self.slot.get_mut(&s).unwrap();
                    slot.tall = if slot.holds == Holds::Nothing { LOWEST } else { 0.0 };
                }
            }
            self.make_tall(at, &Node::Leaf(part), new, &|_| 1.0, &placed);
        }
        let extent = along(self.region(at, &placed), axis);
        let (tree_gap, first) = (self.gap(at), side.comes_first());
        let two = [(id, rest.max(1.0)), (part, new)];
        put(&mut self.tree_mut(at).root, id, axis, extent, &if first { [two[1], two[0]] } else { two }, tree_gap);
        if at == At::Groups {
            self.take_level(part, level);
        }
    }

    /// Makes a slot of a row or column a pane of its own: those before it become one pane, and those after it another.
    /// All stays where it is.
    fn alone(&mut self, slot: Id, placed: &Placed) -> Id {
        let pane = self.pane_of(slot).unwrap();
        self.hold(pane, placed);
        let Pane { line: Tiling { root: Node::Split { axis, children } }, sizing } = self.pane[&pane].clone() else { return pane };
        let home = At::Group(self.home(pane).unwrap());
        let at = children.iter().position(|c| has(&c.node, slot)).unwrap();
        let mut parts = vec![];
        for (list, id) in [(&children[..at], None), (&children[at..=at], Some(pane)), (&children[at + 1..], None)] {
            if list.is_empty() {
                continue;
            }
            let id = id.unwrap_or_else(|| self.id());
            let sum: f32 = list.iter().map(|c| c.frac).sum();
            let rect = around(list.iter().flat_map(|c| leaves(&c.node)).map(|s| placed.slot(s)));
            let (root, sizing) = match list {
                [one] => (one.node.clone(), Sizing::Even),
                _ => (Node::Split { axis, children: list.iter().map(|c| Child { frac: c.frac / sum, node: c.node.clone() }).collect() }, sizing),
            };
            self.pane.insert(id, Pane { line: Tiling { root }, sizing });
            parts.push((id, along(rect, axis)));
        }
        let (extent, gap) = (along(self.region(home, placed), axis), self.gap(home));
        put(&mut self.tree_mut(home).root, pane, axis, extent, &parts, gap);
        pane
    }

    /// The edges that a side of something is a part of, the longest first and the side itself last: what lies beside it in
    /// its row or column can have its side on the same line. At each of them, something new can go from end to end. At the
    /// left and right side of a page, that is no longer than the row of the box, so as tall as the largest one in it.
    fn spots(&self, at: At, id: Id, side: Edge, placed: &Placed) -> Vec<Spot> {
        let axis = side.split_axis();
        let root = &self.tree(at).root;
        let spot = |path: &[usize]| Spot { root: root.clone(), anew: false, path: path.to_vec(), span: span(placed.part(at, node_at(root, path).unwrap()), turned(axis)) };
        let mut path = self.tree(at).path_to(id).unwrap_or_default();
        let mut all = vec![spot(&path)];
        let mut outer = true;
        // How many of them are within the row that it stands in. Without one, it has a row to itself.
        let mut in_row = None;
        while let Some((n, up)) = path.split_last() {
            let Some(Node::Split { axis: a, children }) = node_at(root, up) else { break };
            let across = *a != axis;
            if !across {
                in_row = in_row.or(Some(all.len()));
            }
            if !across && *n != if side.comes_first() { 0 } else { children.len() - 1 } {
                outer = false; // it lies between two here
                break;
            }
            path.pop();
            if across {
                all.push(spot(&path));
            }
        }
        if outer && side.is_side() && at == At::Groups && self.kind.rules().groups == Groups::Boxes {
            all.truncate(in_row.unwrap_or(1));
        }
        if !outer {
            all.extend(self.aligned(at, id, side, all.last().unwrap().span, placed));
        }
        all.reverse();
        all
    }

    /// Edges that are longer still, since others lie on the same line by chance: in two rows of two, the edge between the
    /// left and the right ones can go through both rows. How the surface came about doesn't show, so it makes no difference
    /// either. The tree is made anew for each, with everything at its place. The shortest first.
    fn aligned(&self, at: At, id: Id, side: Edge, most: (f32, f32), placed: &Placed) -> Vec<Spot> {
        const OFF: f32 = 1.51;
        let (axis, gap, first) = (side.split_axis(), self.gap(at), side.comes_first());
        let along = turned(axis);
        let list: Vec<(Id, Rect)> = self.tree(at).leaves().into_iter().map(|id| (id, placed.leaf(at, id))).collect();
        let own = placed.leaf(at, id);
        // Where those before the line end. Those after it begin a gap later.
        let end = if first { span(own, axis).0 - gap } else { span(own, axis).1 };
        let close = |a: f32, b: f32| (a - b).abs() < OFF;
        let before: Vec<(f32, f32)> = list.iter().filter(|x| close(span(x.1, axis).1, end)).map(|x| span(x.1, along)).collect();
        let after: Vec<(f32, f32)> = list.iter().filter(|x| close(span(x.1, axis).0, end + gap)).map(|x| span(x.1, along)).collect();
        let (near, far) = if first { (&after, &before) } else { (&before, &after) };
        let mut run = span(own, along);
        while let Some(e) = near.iter().find(|e| close(e.1 + gap, run.0) || close(run.1 + gap, e.0)) {
            run = (run.0.min(e.0), run.1.max(e.1));
        }
        // It can only begin and end where something does on both sides.
        let starts: Vec<f32> = near.iter().map(|e| e.0).filter(|a| *a > run.0 - OFF && *a < most.0 + OFF && far.iter().any(|f| close(f.0, *a))).collect();
        let ends: Vec<f32> = near.iter().map(|e| e.1).filter(|b| *b < run.1 + OFF && *b > most.1 - OFF && far.iter().any(|f| close(f.1, *b))).collect();
        let mut all: Vec<(f32, f32)> = starts.iter().flat_map(|a| ends.iter().map(|b| (*a, *b))).filter(|e| e.0 < most.0 - OFF || e.1 > most.1 + OFF).collect();
        all.sort_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
        all.into_iter().filter_map(|part| self.with_edge(at, side, (end, part), &list, placed)).collect()
    }

    /// The same surface with a tree in which an edge is one of its cuts. Nothing if there is none.
    fn with_edge(&self, at: At, side: Edge, (end, part): (f32, (f32, f32)), list: &[(Id, Rect)], placed: &Placed) -> Option<Spot> {
        const OFF: f32 = 1.51;
        const NEW: Id = Id::MAX;
        let (axis, gap, first) = (side.split_axis(), self.gap(at), side.comes_first());
        let along = turned(axis);
        // Opened along that edge, so that there is room for something wide. All beyond it moves on, and what goes across
        // its line elsewhere gets longer.
        let wide = 100.0;
        let mut open: Vec<(Id, Rect)> = list.iter().map(|(id, r)| {
            let ((from, to), e) = (span(*r, axis), span(*r, along));
            let at_it = (to - end).abs() < OFF && e.0 > part.0 - OFF && e.1 < part.1 + OFF;
            let more = if from > end + gap - OFF { (wide + gap, wide + gap) } else if to > end - OFF && !at_it { (0.0, wide + gap) } else { (0.0, 0.0) };
            (*id, with_span(*r, axis, (from + more.0, to + more.1)))
        }).collect();
        open.push((NEW, with_span(with_span(Rect::ZERO, along, part), axis, (end + gap, end + gap + wide))));
        let mut root = tree_for(&open, axis, gap - 1.01).or_else(|| tree_for(&open, axis, -0.01))?;
        // Taken out again, it leaves the edge.
        let mut path = Tiling { root: root.clone() }.path_to(NEW)?;
        let n = path.pop()?;
        let Some(Node::Split { axis: a, .. }) = node_at(&root, &path) else { return None };
        if *a != axis {
            return None;
        }
        let children = line_at(&mut root, &path)?;
        children.remove(n);
        if n == 0 || n == children.len() {
            return None;
        }
        path.push(if first { n } else { n - 1 });
        let rects: BTreeMap<Id, Rect> = list.iter().copied().collect();
        measure(&mut root, &rects, &list.iter().map(|x| x.0).collect::<Vec<_>>());
        // Boxes are read in the order of the tree, and nothing may have moved.
        let tree = Tiling { root };
        if self.kind.rules().groups == Groups::Boxes && at == At::Groups && tree.leaves() != self.groups.leaves() {
            return None;
        }
        let same = |a: Rect, b: Rect| [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() < 2.01);
        let there = tree.layout(self.region(at, placed), gap).0.into_iter().all(|l| same(l.rect, rects[&l.leaf]));
        there.then_some(Spot { root: tree.root, anew: true, path, span: part })
    }

    /// Something new at an edge. If that is as long as it can be, the surface grows where it can, and nothing gives up
    /// room; where it can't, all that is in that row or column gives the same share of its own. At a shorter one, only what
    /// is beside it gives.
    fn add_at(&mut self, at: At, side: Edge, spot: &Spot, longest: bool, placed: &Placed) {
        let r = self.kind.rules();
        let (axis, gap) = (side.split_axis(), self.gap(at));
        let node = node_at(&spot.root, &spot.path).expect("a part of that tree").clone();
        let part = placed.part(at, &node);
        // Something new beside something low is as low, instead of making all of it taller.
        let low = if r.tall_as_content && side.is_side() { Some(self.clone().tall_node(at, &mut node.clone(), part.x, part.w) - if at == At::Groups { r.bar } else { 0.0 }) } else { None };
        let low = low.filter(|h| *h < self.measure.needs(self.kind, "", part.w).1);
        self.tree_mut(at).root = spot.root.clone();
        if spot.anew {
            let all: Vec<(Id, Rect)> = leaves(&spot.root).into_iter().map(|id| (id, placed.leaf(at, id))).collect();
            self.keep_heights(at, &all, Id::MAX, placed);
        }
        let old: Vec<Id> = self.slot.keys().copied().collect();
        let new = if at == At::Groups { self.new_group() } else { self.new_pane() };
        // Inner areas share the room of their app area.
        let grows = longest && r.grows.contains(&side) && (r.lines || at == At::Groups);
        let extent = along(self.region(at, placed), axis);
        let size = r.new[if side.is_side() { 0 } else { 1 }];
        let root = &mut self.tree_mut(at).root;
        if grows {
            let more = open(root, &spot.path, axis, extent, new, side.comes_first(), size, gap);
            // Heights that follow from the content are worked out later.
            match axis {
                Axis::Vertical => self.w = (self.w + more).round(),
                Axis::Horizontal if !r.tall_as_content => self.h = (self.h + more).round(),
                _ => {}
            }
        } else {
            insert(root, &spot.path, axis, new, side.comes_first());
        }
        if let Some(h) = low {
            self.slot.iter_mut().filter(|s| !old.contains(s.0)).for_each(|(_, s)| s.tall = h.max(LOWEST));
        }
        if at == At::Groups {
            let like = leaves(&node).iter().map(|g| self.group[g].level).min().unwrap_or(1);
            self.take_level(new, like);
        }
    }

    /// The edge at a side of something, as its place in the tree: between which two children of which split. Nothing at an
    /// outer side.
    pub fn seam(&self, at: At, id: Id, side: Edge) -> Option<(Vec<usize>, usize)> {
        let mut path = self.tree(at).path_to(id)?;
        while let Some(n) = path.pop() {
            let Some(Node::Split { axis, children }) = node_at(&self.tree(at).root, &path) else { return None };
            if *axis == side.split_axis() {
                match side.comes_first() {
                    true if n > 0 => return Some((path, n - 1)),
                    false if n + 1 < children.len() => return Some((path, n)),
                    _ => {}
                }
            }
        }
        None
    }

    /// What lies at an edge, before it and after it.
    pub fn beside_seam(&self, at: At, path: &[usize], index: usize, placed: &Placed) -> Option<(Axis, [Vec<(Id, Rect)>; 2])> {
        let Some(Node::Split { axis, children }) = node_at(&self.tree(at).root, path) else { return None };
        let part = |n: usize, side: Edge| -> Option<Vec<(Id, Rect)>> {
            let node = &children.get(n)?.node;
            let all = placed.part(at, node);
            Some(leaves(node).into_iter().map(|id| (id, placed.leaf(at, id))).filter(|(_, r)| touches(all, *r, side)).collect())
        };
        let (last, first) = if *axis == Axis::Vertical { (Edge::Right, Edge::Left) } else { (Edge::Bottom, Edge::Top) };
        Some((*axis, [part(index, last)?, part(index + 1, first)?]))
    }

    /// Two children of a split beside each other lie in another way now: where each leaf goes, and which are new or gone.
    /// Their part of the tree is made anew, and nothing outside of it changes.
    fn relay(&mut self, at: At, path: &[usize], index: usize, all: &[(Id, Rect)], placed: &Placed) -> Result<(), No> {
        let root = self.tree(at).root.clone();
        let Some(Node::Split { axis, children }) = node_at(&root, path) else { return Err(No::Gone) };
        // Best where everything has its gap. Otherwise what is off by less than that gets in line.
        let node = tree_for(all, turned(*axis), self.gap(at) - 1.01).or_else(|| tree_for(all, turned(*axis), -0.01)).ok_or(No::Crossed)?;
        let mut rects: BTreeMap<Id, Rect> = leaves(&root).into_iter().map(|id| (id, placed.leaf(at, id))).collect();
        let (from, to) = (span(placed.part(at, &children[index + 1].node), *axis).1, span(around(all.iter().map(|a| a.1)), *axis).1);
        if to > from + 0.01 {
            // It got longer, and what follows moves on.
            for id in children[index + 2..].iter().flat_map(|c| leaves(&c.node)) {
                let r = rects.get_mut(&id).unwrap();
                *r = if *axis == Axis::Vertical { Rect::new(r.x + to - from, r.y, r.w, r.h) } else { Rect::new(r.x, r.y + to - from, r.w, r.h) };
            }
        }
        rects.extend(all.iter().copied());
        let tree = self.tree_mut(at);
        let list = line_at(&mut tree.root, path).unwrap();
        list.splice(index..index + 2, [Child { frac: 0.0, node }]);
        flat(&mut tree.root);
        let ids: Vec<Id> = all.iter().map(|a| a.0).collect();
        measure(&mut tree.root, &rects, &ids);
        Ok(())
    }

    /// What `grow` takes when it is joined with `into`: a piece of it as long as itself, up to its other side. With the
    /// edge between them, and what is left of the other one before and after that piece.
    #[allow(clippy::type_complexity)]
    fn piece(&self, at: At, grow: Id, into: Id, placed: &Placed) -> Result<((Vec<usize>, usize), Rect, [Option<Rect>; 2]), No> {
        if !self.there(at) || !self.tree(at).contains(grow) || !self.tree(at).contains(into) {
            return Err(No::Gone);
        }
        let side = Edge::ALL.into_iter().find(|e| self.seam(at, grow, *e).is_some_and(|s| Some(s) == self.seam(at, into, e.opposite()))).ok_or(No::Gone)?;
        let along = turned(side.split_axis());
        let (a, r) = (span(placed.leaf(at, grow), along), placed.leaf(at, into));
        let b = span(r, along);
        if a.1 < b.0 + 0.5 || a.0 > b.1 - 0.5 {
            return Err(No::Gone); // they aren't at the same part of the edge
        }
        if a.0 < b.0 - 1.01 || a.1 > b.1 + 1.01 {
            return Err(No::TooMuchWouldGo);
        }
        let gap = self.gap(at);
        let rest = |from: f32, to: f32, edge: f32| match to - from {
            _ if edge <= 1.01 => Ok(None),
            size if size < 1.0 => Err(No::TooSmall),
            _ => Ok(Some(with_span(r, along, (from, to)))),
        };
        let left = [rest(b.0, a.0 - gap, a.0 - b.0)?, rest(a.1 + gap, b.1, b.1 - a.1)?];
        Ok((self.seam(at, grow, side).unwrap(), with_span(r, along, a), left))
    }

    /// The part that would be taken.
    pub fn takes(&self, at: At, grow: Id, into: Id, placed: &Placed) -> Option<Rect> {
        self.piece(at, grow, into, placed).ok().map(|p| p.1)
    }

    fn join(&mut self, at: At, grow: Id, into: Id) -> Result<(), No> {
        let placed = self.place();
        let ((path, index), taken, left) = self.piece(at, grow, into, &placed)?;
        let Some(Node::Split { axis, children }) = node_at(&self.tree(at).root, &path) else { return Err(No::Gone) };
        let (axis, pair) = (*axis, [children[index].node.clone(), children[index + 1].node.clone()]);
        let goes = left == [None, None];
        let under = if goes && at == At::Groups { self.branch_before(into, &placed) } else { vec![] };
        if goes && pair.iter().all(|n| matches!(n, Node::Leaf(_))) {
            self.join_two(at, &path, index, grow, into, axis, &placed);
        } else {
            let mut all: Vec<(Id, Rect)> = pair.iter().flat_map(leaves).filter(|id| *id != into).map(|id| (id, placed.leaf(at, id))).collect();
            let own = all.iter_mut().find(|a| a.0 == grow).unwrap();
            own.1 = around([own.1, taken].into_iter());
            // From the middle, two parts are left. The other one keeps the larger, and the smaller becomes an empty one.
            let along = turned(axis);
            let mut rest: Vec<Rect> = left.into_iter().flatten().collect();
            rest.sort_by(|a, b| crate::surface::along(*b, along).total_cmp(&crate::surface::along(*a, along)));
            let mut new = None;
            for (n, r) in rest.into_iter().enumerate() {
                let id = if n == 0 { into } else { *new.insert(if at == At::Groups { self.new_group() } else { self.new_pane() }) };
                all.push((id, r));
            }
            if let (Some(new), At::Groups) = (new, at) {
                self.group.get_mut(&new).unwrap().level = self.group[&into].level;
            }
            self.relay(at, &path, index, &all, &placed)?;
            self.keep_heights(at, &all, into, &placed);
        }
        for g in under {
            // The boxes under one that goes move up to its parent.
            self.group.get_mut(&g).unwrap().level -= 1;
        }
        if goes {
            self.forget(at, into);
        }
        if let At::Line(p) = at {
            self.even_out(p, None);
        }
        Ok(())
    }

    /// Two in the same row or column, one of which goes.
    #[allow(clippy::too_many_arguments)]
    fn join_two(&mut self, at: At, path: &[usize], index: usize, grow: Id, into: Id, axis: Axis, placed: &Placed) {
        let gap = self.gap(at);
        let children = line_at(&mut self.tree_mut(at).root, path).unwrap();
        let (keep, go) = if children[index].node == Node::Leaf(grow) { (index, index + 1) } else { (index + 1, index) };
        let mut sizes: Vec<f32> = children.iter().map(|c| along(placed.part(at, &c.node), axis)).collect();
        sizes[keep] += sizes[go] + gap;
        sizes.remove(go);
        children.remove(go);
        share(children, &sizes);
        let kept = Node::Leaf(grow);
        if self.kind.rules().tall_as_content && axis == Axis::Horizontal {
            // Heights set by hand add up; others follow the content, and what is below moves up.
            if let (Some(a), Some(b)) = (self.by_hand(at, &kept), self.by_hand(at, &Node::Leaf(into))) {
                let was: BTreeMap<Id, f32> = self.slot.iter().map(|(id, s)| (*id, s.tall)).collect();
                self.make_tall(at, &kept, a + b + gap, &|s| was[&s], placed);
                let slots = self.slots_in(at, &kept);
                let mut free = self.clone();
                slots.iter().for_each(|s| free.slot.get_mut(s).unwrap().tall = 0.0);
                if slots.iter().all(|s| free.tall_slot(*s, placed.slot(*s).w) == self.tall_slot(*s, placed.slot(*s).w)) {
                    *self = free;
                }
            }
        }
        self.tree_mut(at).normalize();
    }

    /// After things were laid in another way: each gets the height that is meant for it, by hand where its content alone
    /// wouldn't give it. `lower` is one that lost a part.
    fn keep_heights(&mut self, at: At, all: &[(Id, Rect)], lower: Id, placed: &Placed) {
        if !self.kind.rules().tall_as_content {
            return;
        }
        let slot = |s: Id| placed.slot(s).h.max(1.0);
        for (id, r) in all.iter().filter(|a| a.0 == lower) {
            if self.by_hand(at, &Node::Leaf(*id)).is_some_and(|h| h > r.h + 0.5) {
                self.make_tall(at, &Node::Leaf(*id), r.h, &slot, placed);
            }
        }
        // Mostly the rows and columns give them that already.
        let mut free = self.clone();
        free.freshen();
        let now = free.place();
        if all.iter().all(|(id, r)| (now.leaf(at, *id).h - r.h).abs() <= 1.01) {
            return;
        }
        for (id, r) in all {
            let leaf = Node::Leaf(*id);
            if self.clone().tall_node(at, &mut leaf.clone(), r.x, r.w) + 0.5 < r.h {
                self.make_tall(at, &leaf, r.h, &|s| if placed.slots.iter().any(|p| p.0 == s) { slot(s) } else { 1.0 }, placed);
            }
        }
    }

    /// The part of the surface that follows when its lower border is dragged: on a page, its last row of boxes.
    pub fn last_row(&self) -> &Node {
        match &self.groups.root {
            Node::Split { axis: Axis::Horizontal, children } if self.kind.rules().groups == Groups::Boxes => &children.last().unwrap().node,
            all => all,
        }
    }

    fn resize(&mut self, w: f32, h: f32) -> Result<(), No> {
        let r = self.kind.rules();
        if self.kind == Kind::FullWindow {
            return Err(No::NotHere);
        }
        let placed = self.place();
        let least = |axis: Axis| self.least(At::Groups, &self.groups.root, axis, r.floor).ceil();
        // What is smaller already can stay so.
        let wide = if r.groups == Groups::Boxes { self.w } else { w.round().max(least(Axis::Vertical).min(self.w)) };
        if !r.tall_as_content {
            self.h = h.round().max(least(Axis::Horizontal).min(self.h));
        } else if (h - self.h).abs() > 0.5 {
            let row = self.last_row().clone();
            let q = placed.part(At::Groups, &row);
            let k = wide / self.w;
            let low = self.lowest_of(At::Groups, &row, (q.x * k).round(), (q.w * k).round());
            self.make_tall(At::Groups, &row, (q.h + h.round() - self.h).max(low), &|s| placed.slot(s).h.max(1.0), &placed);
        }
        self.w = wide;
        Ok(())
    }
    /// The boxes under one, in the order in which they are placed, which still has it if the tree doesn't.
    fn branch_before(&self, group: Id, placed: &Placed) -> Vec<Id> {
        let level = self.group[&group].level;
        placed.groups.iter().map(|g| g.0).skip_while(|g| *g != group).skip(1).take_while(|g| self.group[g].level > level).collect()
    }

    /// The edge between two things on top of each other, whose heights follow from their content: the upper one gets
    /// taller, the lower one gives what it doesn't need, and the surface grows by the rest.
    fn move_stacked(&mut self, line: &Line, by: f32, placed: &Placed) {
        let children = line_at(&mut self.tree_mut(line.at).root, &line.path).unwrap();
        let (a, b) = (children[line.index].node.clone(), children[line.index + 1].node.clone());
        let first = leaves(&a)[0];
        self.pin(match line.at { At::Groups => Target::Group(first), At::Group(_) => Target::Pane(first), At::Line(_) => Target::Slot(first) }, placed);
        let (ra, rb) = (placed.part(line.at, &a), placed.part(line.at, &b));
        let least = self.lowest_of(line.at, &a, ra.x, ra.w);
        let by = by.max(-(ra.h - least).max(0.0));
        let slot = |s: Id| placed.slot(s).h.max(1.0);
        self.make_tall(line.at, &a, ra.h + by, &slot, placed);
        self.make_tall(line.at, &b, rb.h - by, &slot, placed);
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

    /// Fit and even, along the line. After a change by hand, a new slot just gets the size of an average one.
    fn even_out(&mut self, pane: Id, new: Option<Id>) {
        let want = |s: Id| match &self.slot[&s].holds {
            Holds::Nothing => self.measure.needs(self.kind, "", 300.0).0,
            Holds::Content(c) => self.measure.needs(self.kind, c, 300.0).0,
        };
        let like: BTreeMap<Id, f32> = self.pane[&pane].line.leaves().into_iter().map(|s| (s, want(s))).collect();
        let Pane { line, sizing } = self.pane.get_mut(&pane).unwrap();
        let Node::Split { axis: Axis::Vertical, children } = &mut line.root else { return };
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

    // ----- copy, cut and paste ----------------------------------------------------------------------------------------

    /// In which tree something is.
    fn spot_of(&self, of: Target) -> Option<(At, Id)> {
        Some(match of {
            Target::Group(g) => (At::Groups, g),
            Target::Pane(p) => (At::Group(self.home(p)?), p),
            Target::Slot(s) => (At::Line(self.pane_of(s)?), s),
        })
    }

    /// Whether something can be copied, cut or replaced: in menus and boxes, but not a menu or a box on a canvas as a whole.
    pub fn can_take(&self, of: Target) -> bool {
        let r = self.kind.rules();
        r.lines && self.has(of) && (r.groups == Groups::Boxes || !matches!(of, Target::Group(_)))
    }

    pub fn is_empty(&self, of: Target) -> bool {
        self.spot_of(of).is_some_and(|(at, id)| self.slots_in(at, &Node::Leaf(id)).iter().all(|s| self.slot[s].holds == Holds::Nothing))
    }

    /// Slots of a menu hold other things than those of a box.
    pub fn suits(&self, clip: &Clip) -> bool {
        self.kind.rules().lines && (self.kind == Kind::Menu) == (clip.from.kind == Kind::Menu)
    }

    /// Something without what is in it: one empty slot. A box loses its heading too.
    fn emptied(&mut self, of: Target) {
        match of {
            Target::Slot(s) => {
                self.slot.insert(s, Slot { holds: Holds::Nothing, tall: 0.0, look: s });
            }
            Target::Pane(p) => {
                let slots = self.pane[&p].line.leaves();
                slots[1..].iter().for_each(|s| self.forget(At::Line(p), *s));
                self.pane.insert(p, Pane { line: Tiling::single(slots[0]), sizing: Sizing::Even });
                self.emptied(Target::Slot(slots[0]));
            }
            Target::Group(g) => {
                let panes = self.group[&g].panes.leaves();
                panes[1..].iter().for_each(|p| self.forget(At::Group(g), *p));
                let group = self.group.get_mut(&g).unwrap();
                (group.panes, group.title) = (Tiling::single(panes[0]), String::new());
                self.emptied(Target::Pane(panes[0]));
            }
        }
    }

    /// Something is cut. Of all ways in which what is beside it can fill the gap, this takes the one that changes least:
    /// the one in which the fewest get larger; then one that stays in the row or column it was in; then one that sets no
    /// heights by hand; then the one in which the slots change their sizes least, each measured against its own.
    fn taken_out(&self, of: Target) -> Result<Surface, No> {
        if !self.has(of) {
            return Err(No::Gone);
        }
        if !self.can_take(of) {
            return Err(No::NotHere);
        }
        self.without(of)
    }

    /// What is left without something, on any surface: what is beside it fills the gap. An area of a window goes like this
    /// when its last tab is closed.
    pub fn without(&self, of: Target) -> Result<Surface, No> {
        if !self.has(of) {
            return Err(No::Gone);
        }
        let (at, id) = self.spot_of(of).unwrap();
        if matches!(self.tree(at).root, Node::Leaf(_)) {
            // The only slot of a pane goes with it.
            if let (Target::Slot(_), At::Line(p)) = (of, at) {
                if self.group[&self.home(p).unwrap()].panes.leaves().len() > 1 {
                    return self.without(Target::Pane(p));
                }
            }
            let mut next = self.clone();
            next.emptied(of);
            next.freshen();
            return Ok(next);
        }
        let placed = self.place();
        let under = if at == At::Groups { self.branch_before(id, &placed) } else { vec![] };
        let ways = self.ways_without(at, id, &placed).into_iter().map(|(rank, mut next)| {
            for g in &under {
                // The boxes under one that goes move up to its parent.
                next.group.get_mut(g).unwrap().level -= 1;
            }
            next.forget(at, id);
            next.freshen();
            let (larger, change) = self.differs(at, &placed, &next);
            ((larger, rank, (change * 100.0).round() as i64), next)
        });
        ways.min_by_key(|w| w.0).map(|w| w.1).ok_or(No::Crossed)
    }

    /// All ways to fill the gap that something leaves, each as the surface with another tree. The number says which goes
    /// first if as many get larger: 0 in the same row or column, 2 beyond it, and one more with heights by hand.
    fn ways_without(&self, at: At, id: Id, placed: &Placed) -> Vec<(u8, Surface)> {
        const OFF: f32 = 1.51;
        let (root, gap, r) = (&self.tree(at).root, self.gap(at), placed.leaf(at, id));
        let mut path = self.tree(at).path_to(id).unwrap();
        let n = path.pop().unwrap();
        let Some(Node::Split { axis: own, children }) = node_at(root, &path) else { unreachable!("it isn't alone") };
        let rects: BTreeMap<Id, Rect> = leaves(root).into_iter().map(|id| (id, placed.leaf(at, id))).collect();
        let mut out = vec![];
        if *own == Axis::Horizontal {
            // In a column, what is below it moves up. If a taller one is beside it, that stretches all that is left, and
            // so only the one above or the one below can take that room instead.
            let ids: Vec<Id> = children.iter().flat_map(|c| leaves(&c.node)).filter(|x| *x != id).collect();
            let one = [n.checked_sub(1), Some(n + 1).filter(|m| *m < children.len())].into_iter().flatten().filter(|_| !self.even_column(at));
            for takes in [None].into_iter().chain(one.map(Some)) {
                let mut next = self.clone();
                if let Some(m) = takes {
                    let node = &children[m].node;
                    next.pin(match at { At::Groups => Target::Group(id), At::Group(_) => Target::Pane(id), At::Line(_) => Target::Slot(id) }, placed);
                    next.make_tall(at, node, placed.part(at, node).h + gap + r.h, &|s| placed.slot(s).h.max(1.0), placed);
                }
                let root = &mut next.tree_mut(at).root;
                line_at(root, &path).unwrap().remove(n);
                flat(root);
                measure(root, &rects, &ids);
                out.push((takes.is_some() as u8, next));
            }
        }
        // With heights that follow from the content, and where that isn't the same, with those that all of it has now.
        let mut both = |rank: u8, next: Surface, all: &[(Id, Rect)]| {
            let mut kept = next.clone();
            kept.keep_heights(at, all, id, placed);
            let same = kept == next;
            out.push((rank, next));
            if !same {
                out.push((rank + 1, kept));
            }
        };
        for side in Edge::ALL {
            // What lies on that side grows over the gap, if it ends where the gap does.
            let (axis, first) = (side.split_axis(), side.comes_first());
            let along = turned(axis);
            let grown = |r1: Rect| { let (a, b) = (span(r1, axis), span(r, axis)); with_span(r1, axis, if first { (a.0, b.1) } else { (b.0, a.1) }) };
            let beside = if first { n.checked_sub(1) } else { Some(n + 1).filter(|n| *n < children.len()) };
            if let (true, Some(m)) = (*own == axis, beside) {
                if axis == Axis::Vertical {
                    let part = placed.part(at, &children[m].node);
                    let all: Vec<(Id, Rect)> = leaves(&children[m].node).into_iter().map(|id| (id, rects[&id])).map(|(id, r)| (id, if touches(part, r, side.opposite()) { grown(r) } else { r })).collect();
                    let mut next = self.clone();
                    if next.relay(at, &path, n.min(m), &all, placed).is_ok() {
                        both(0, next, &all);
                    }
                }
                continue;
            }
            let (own_end, own_span) = (if first { span(r, axis).0 - gap } else { span(r, axis).1 + gap }, span(r, along));
            let near: Vec<Id> = rects.iter().filter(|(x, q)| {
                let (end, s) = (if first { span(**q, axis).1 } else { span(**q, axis).0 }, span(**q, along));
                **x != id && (end - own_end).abs() < OFF && s.1.min(own_span.1) - s.0.max(own_span.0) > OFF
            }).map(|x| *x.0).collect();
            let all_of = around(near.iter().map(|x| rects[x]));
            if near.is_empty() || (span(all_of, along).0 - own_span.0).abs() > OFF || (span(all_of, along).1 - own_span.1).abs() > OFF {
                continue;
            }
            let all: Vec<(Id, Rect)> = leaves(root).into_iter().filter(|x| *x != id).map(|x| (x, if near.contains(&x) { grown(rects[&x]) } else { rects[&x] })).collect();
            let Node::Split { axis: top, .. } = root else { unreachable!() };
            let Some(mut node) = tree_for(&all, *top, gap - 1.01).or_else(|| tree_for(&all, *top, -0.01)) else { continue };
            let new: BTreeMap<Id, Rect> = all.iter().copied().collect();
            measure(&mut node, &new, &all.iter().map(|x| x.0).collect::<Vec<_>>());
            let tree = Tiling { root: node };
            // Boxes are read in the order of the tree, and nothing else may have moved.
            let order = tree.leaves() == all.iter().map(|x| x.0).collect::<Vec<_>>();
            let same = |a: Rect, b: Rect| [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].iter().all(|d| d.abs() < 2.01);
            if (at != At::Groups || order) && tree.layout(self.region(at, placed), gap).0.into_iter().all(|l| same(l.rect, new[&l.leaf])) {
                let mut next = self.clone();
                *next.tree_mut(at) = tree;
                both(2, next, &all);
            }
        }
        out
    }

    /// How many of a tree got larger, and by how much all slots changed their widths and heights, as shares of these.
    pub fn differs(&self, at: At, placed: &Placed, next: &Surface) -> (usize, f32) {
        let now = next.place();
        let larger = next.tree(at).leaves().into_iter().filter(|id| { let (a, b) = (placed.leaf(at, *id), now.leaf(at, *id)); b.w > a.w + ROUNDING || b.h > a.h + ROUNDING }).count();
        let by = |a: f32, b: f32| (b.max(1.0) / a.max(1.0)).ln().abs();
        (larger, now.slots.iter().map(|(id, b)| (placed.slot(*id), b)).map(|(a, b)| by(a.w, b.w) + by(a.h, b.h)).sum())
    }

    /// What was copied, in the place of something else: that keeps its place and width, and heights follow the content. It
    /// is too small if a slot gets narrower than one can be made, and narrower than it was before.
    fn pasted(&self, into: Target, clip: &Clip) -> Result<Surface, No> {
        if !self.has(into) {
            return Err(No::Gone);
        }
        if !self.can_take(into) || !self.suits(clip) {
            return Err(No::NotHere);
        }
        let (from, was, before) = (&clip.from, clip.from.place(), self.place());
        let mut next = self.clone();
        // How wide each slot was.
        let mut wide: BTreeMap<Id, f32> = before.slots.iter().map(|s| (s.0, s.1.w)).collect();
        match (into, clip.of) {
            (Target::Slot(to), Target::Slot(s)) => {
                let slot = next.slot.get_mut(&to).unwrap();
                (slot.holds, slot.look) = (from.slot[&s].holds.clone(), from.slot[&s].look);
                wide.insert(to, was.slot(s).w);
            }
            (Target::Pane(to), Target::Pane(p)) => {
                next.pane[&to].line.leaves().into_iter().for_each(|s| next.forget(At::Line(to), s));
                let pane = next.copy_of(from, p, &was, &mut wide);
                next.pane.insert(to, pane);
            }
            (Target::Group(to), Target::Group(g)) => {
                next.group[&to].panes.leaves().into_iter().for_each(|p| next.forget(At::Group(to), p));
                let mut panes = from.group[&g].panes.clone();
                renamed(&mut panes.root, &mut |p| {
                    let (new, pane) = (next.id(), next.copy_of(from, p, &was, &mut wide));
                    next.pane.insert(new, pane);
                    new
                });
                // Its place among the other boxes stays, and so does its level.
                let group = next.group.get_mut(&to).unwrap();
                (group.panes, group.title) = (panes, from.group[&g].title.clone());
            }
            _ => return Err(No::NotHere),
        }
        next.freshen();
        let least = self.kind.rules().least - 1.01;
        if next.place().slots.iter().any(|(s, r)| r.w < least && r.w + 1.01 < wide[s]) {
            return Err(No::TooSmall);
        }
        Ok(next)
    }

    /// A pane of another surface with slots of its own.
    fn copy_of(&mut self, from: &Surface, pane: Id, was: &Placed, wide: &mut BTreeMap<Id, f32>) -> Pane {
        let mut pane = from.pane[&pane].clone();
        renamed(&mut pane.line.root, &mut |s| {
            let new = self.id();
            self.slot.insert(new, from.slot[&s].clone());
            wide.insert(new, was.slot(s).w);
            new
        });
        pane
    }

    /// Takes everything that was in a slot, pane or area out of the lists.
    fn forget(&mut self, at: At, id: Id) {
        match at {
            At::Groups => {
                let g = self.group.remove(&id).unwrap();
                g.panes.leaves().into_iter().for_each(|p| self.forget(At::Group(id), p));
            }
            At::Group(_) => {
                let p = self.pane.remove(&id).unwrap();
                p.line.leaves().into_iter().for_each(|s| self.forget(At::Line(id), s));
            }
            At::Line(_) => {
                self.slot.remove(&id).unwrap();
            }
        }
    }

    // ----- is everything as it should be? -------------------------------------------------------------------------

    pub fn check(&self) -> Result<(), String> {
        let r = self.kind.rules();
        self.groups.check()?;
        let (mut panes, mut slots) = (vec![], vec![]);
        for g in self.group.values() {
            g.panes.check()?;
            panes.extend(g.panes.leaves());
        }
        for (p, pane) in &self.pane {
            pane.line.check()?;
            slots.extend(pane.line.leaves());
            match &pane.line.root {
                Node::Split { children, .. } if children.iter().any(|c| matches!(c.node, Node::Split { .. })) => return Err(format!("pane {p} has rows and columns at once")),
                Node::Split { .. } if !r.lines => return Err("an inner area in a line".into()),
                _ => {}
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

    /// Slots, edges and bars together cover the surface once, without gaps, and no pane is in another.
    pub fn covers(&self) -> Result<(), String> {
        let placed = self.place();
        let all = Rect::new(0.0, 0.0, self.w, self.h);
        let meet = |a: &Rect, b: &Rect| a.right().min(b.right()) - a.x.max(b.x) > 0.01 && a.bottom().min(b.bottom()) - a.y.max(b.y) > 0.01;
        for (n, (p, a)) in placed.panes.iter().enumerate() {
            if let Some((q, _)) = placed.panes[n + 1..].iter().find(|(_, b)| meet(a, b)) {
                return Err(format!("panes {p} and {q} are not beside each other"));
            }
            // All that lies in it is its own.
            if let Some((s, _)) = placed.slots.iter().find(|(s, r)| r.w > 0.01 && r.h > 0.01 && meet(a, r) != self.pane[p].line.contains(*s)) {
                return Err(format!("slot {s} and pane {p}"));
            }
        }
        let mut parts: Vec<Rect> = placed.slots.iter().map(|s| s.1).collect();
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
            if let Some(b) = parts[n + 1..].iter().find(|b| meet(a, b)) {
                return Err(format!("{a:?} and {b:?} overlap"));
            }
        }
        Ok(())
    }

}

fn below(r: Rect, bar: f32) -> Rect {
    Rect::new(r.x, r.y + bar, r.w, (r.h - bar).max(0.0))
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

pub fn node_at<'a>(node: &'a Node, path: &[usize]) -> Option<&'a Node> {
    path.iter().try_fold(node, |node, i| match node {
        Node::Leaf(_) => None,
        Node::Split { children, .. } => children.get(*i).map(|c| &c.node),
    })
}

fn renamed(node: &mut Node, new: &mut dyn FnMut(Id) -> Id) {
    match node {
        Node::Leaf(id) => *id = new(*id),
        Node::Split { children, .. } => children.iter_mut().for_each(|c| renamed(&mut c.node, new)),
    }
}

/// Shares from sizes in pixels.
fn share(children: &mut [Child], sizes: &[f32]) {
    let sum: f32 = sizes.iter().sum();
    children.iter_mut().zip(sizes).for_each(|(c, s)| c.frac = s / sum);
}

/// A tree for things that lie like this, cut from side to side along one axis first, where they are at least `gap` apart.
/// Nothing if they can't be cut so.
fn tree_for(all: &[(Id, Rect)], axis: Axis, gap: f32) -> Option<Node> {
    if let [one] = all {
        return Some(Node::Leaf(one.0));
    }
    for axis in [axis, turned(axis)] {
        let mut all = all.to_vec();
        all.sort_by(|a, b| span(a.1, axis).0.total_cmp(&span(b.1, axis).0));
        let mut parts: Vec<(f32, Vec<(Id, Rect)>)> = vec![];
        for (id, r) in all {
            let (from, to) = span(r, axis);
            match parts.last_mut().filter(|p| from < p.0 + gap) {
                Some(p) => {
                    p.0 = p.0.max(to);
                    p.1.push((id, r));
                }
                None => parts.push((to, vec![(id, r)])),
            }
        }
        if parts.len() > 1 {
            let children = parts.iter().map(|p| tree_for(&p.1, turned(axis), gap).map(|node| Child { frac: 0.0, node })).collect::<Option<Vec<_>>>()?;
            return Some(Node::Split { axis, children });
        }
    }
    None
}

/// A split in one along the same axis becomes a part of it. The shares are measured after that.
fn flat(node: &mut Node) {
    let Node::Split { axis, children } = node else { return };
    children.iter_mut().for_each(|c| flat(&mut c.node));
    if children.len() == 1 {
        *node = children.pop().unwrap().node;
        return;
    }
    let axis = *axis;
    *children = std::mem::take(children).into_iter().flat_map(|c| match c.node {
        Node::Split { axis: a, children } if a == axis => children,
        _ => vec![c],
    }).collect();
}

/// The shares of all splits that hold one of these, from where everything is.
fn measure(node: &mut Node, rects: &BTreeMap<Id, Rect>, ids: &[Id]) {
    let Node::Split { axis, children } = node else { return };
    if !children.iter().any(|c| leaves(&c.node).iter().any(|id| ids.contains(id))) {
        return;
    }
    let sizes: Vec<f32> = children.iter().map(|c| along(around(leaves(&c.node).iter().map(|id| rects[id])), *axis).max(0.01)).collect();
    share(children, &sizes);
    children.iter_mut().for_each(|c| measure(&mut c.node, rects, ids));
}

/// Where something begins and ends along an axis.
pub fn span(r: Rect, axis: Axis) -> (f32, f32) {
    if axis == Axis::Vertical { (r.x, r.right()) } else { (r.y, r.bottom()) }
}

/// The same with another beginning and end.
pub fn with_span(r: Rect, axis: Axis, (from, to): (f32, f32)) -> Rect {
    if axis == Axis::Vertical { Rect::new(from, r.y, to - from, r.h) } else { Rect::new(r.x, from, r.w, to - from) }
}

pub fn turned(axis: Axis) -> Axis {
    if axis == Axis::Vertical { Axis::Horizontal } else { Axis::Vertical }
}

/// The three functions that the tree of the layout crate lacks. The first two work with pixels, so that nothing else moves.
///
/// First: several, of these sizes, where one leaf was. Gives by how much all of it has to grow for that. The sizes are
/// whole pixels and the leaf's is not, so what is off by less than one is no growth, and nothing else moves for it.
fn put(node: &mut Node, leaf: Id, axis: Axis, extent: f32, parts: &[(Id, f32)], gap: f32) -> f32 {
    let total = parts.iter().map(|p| p.1).sum::<f32>() + gap * (parts.len() as f32 - 1.0);
    let grows = |own: f32| if (total - own).abs() < 1.01 { 0.0 } else { total - own };
    let new = || parts.iter().map(|p| Child { frac: 0.0, node: Node::Leaf(p.0) });
    match node {
        Node::Leaf(_) => {
            if parts.len() > 1 {
                let mut children: Vec<Child> = new().collect();
                share(&mut children, &parts.iter().map(|p| p.1).collect::<Vec<_>>());
                *node = Node::Split { axis, children };
            }
            grows(extent)
        }
        Node::Split { axis: a, children } => {
            let i = children.iter().position(|c| has(&c.node, leaf)).expect("the leaf is in here");
            if *a != axis {
                return put(&mut children[i].node, leaf, axis, extent, parts, gap);
            }
            let room = extent - gap * (children.len() as f32 - 1.0);
            let mut sizes: Vec<f32> = children.iter().map(|c| c.frac * room).collect();
            let more = if children[i].node == Node::Leaf(leaf) {
                let own = sizes[i];
                children.splice(i..=i, new());
                let more = grows(own);
                let off = (own + more - total) / parts.len() as f32;
                sizes.splice(i..=i, parts.iter().map(|p| p.1 + off));
                more
            } else {
                let more = put(&mut children[i].node, leaf, axis, sizes[i], parts, gap);
                sizes[i] += more;
                more
            };
            share(children, &sizes);
            more
        }
    }
}

/// Second: `id` gets `size` pixels beside a part of a tree, and all else keeps its size. Gives by how much all of it grows.
#[allow(clippy::too_many_arguments)]
fn open(node: &mut Node, path: &[usize], axis: Axis, extent: f32, id: Id, first: bool, size: f32, gap: f32) -> f32 {
    let new = Child { frac: 0.0, node: Node::Leaf(id) };
    let Some((n, rest)) = path.split_first() else {
        let was = Child { frac: 0.0, node: node.clone() };
        let (mut children, sizes) = if first { (vec![new, was], [size, extent]) } else { (vec![was, new], [extent, size]) };
        share(&mut children, &sizes);
        *node = Node::Split { axis, children };
        return size + gap;
    };
    let Node::Split { axis: a, children } = node else { unreachable!("the path is one of this tree") };
    if *a != axis {
        return open(&mut children[*n].node, rest, axis, extent, id, first, size, gap);
    }
    let room = extent - gap * (children.len() as f32 - 1.0);
    let mut sizes: Vec<f32> = children.iter().map(|c| c.frac * room).collect();
    let more = if rest.is_empty() {
        let n = if first { *n } else { n + 1 };
        children.insert(n, new);
        sizes.insert(n, size);
        size + gap
    } else {
        let more = open(&mut children[*n].node, rest, axis, sizes[*n], id, first, size, gap);
        sizes[*n] += more;
        more
    };
    share(children, &sizes);
    more
}

/// Third: `new` beside a part of a tree, where the room is shared. Those in its row or column give up the same part
/// each, so that equal ones stay equal.
fn insert(root: &mut Node, path: &[usize], axis: Axis, id: Id, first: bool) {
    let new = |frac: f32| Child { frac, node: Node::Leaf(id) };
    let in_line = |children: &mut Vec<Child>, at: usize| {
        let all = children.len() as f32 + 1.0;
        children.iter_mut().for_each(|c| c.frac *= (all - 1.0) / all);
        children.insert(at, new(1.0 / all));
    };
    if let Some((n, up)) = path.split_last() {
        if matches!(node_at(root, up), Some(Node::Split { axis: a, .. }) if *a == axis) {
            return in_line(line_at(root, up).unwrap(), if first { *n } else { n + 1 });
        }
        return insert(&mut line_at(root, up).unwrap()[*n].node, &[], axis, id, first);
    }
    match root {
        Node::Split { axis: a, children } if *a == axis => {
            let end = if first { 0 } else { children.len() };
            in_line(children, end);
        }
        _ => {
            let was = Child { frac: 0.5, node: root.clone() };
            *root = Node::Split { axis, children: if first { vec![new(0.5), was] } else { vec![was, new(0.5)] } };
        }
    }
}
