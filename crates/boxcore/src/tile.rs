//! Boxes, panes and slots in the tiling mechanic: the boxes of a page, or one box of a canvas, as a surface of `tmec`, and
//! back. What is in a slot goes by the number of its first line, so the same lines are found again wherever they went.

use crate::edit::Editor;
use crate::page::{Block, Boxed, Kind, Page, Sel};
use egui::{Pos2, Rect, Sense, Ui, pos2};
use metalcore::{th, tiles};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex};
use tmec::{Axis, Child, Clip, Edge, Grip, Group, Hand, Held, Holds, Id, Measure, Node, Op, Pane, Sizing, Surface, Target, Tiling};
use umodo_formats::types::metal::{self, Beside, Column, Row, Sizes, Stacked, Tiles};
use umodo_formats::types::text::{Boxes, BoxesBeside, BoxesStacked, NoSlot, Slot};

type Lines = Vec<Arc<Block>>;
/// How wide and how high a slot was when it was drawn, by the first line in it.
type Seen = Arc<Mutex<HashMap<String, (f32, f32)>>>;

/// How high an empty slot is.
pub const EMPTY: f32 = 76.0;
/// Between boxes, panes and slots, as `tmec` has it for pages.
pub const GAP: f32 = 8.0;
/// A box that holds nothing but its title.
const BARE: &str = "-";

/// A page as a surface, and what is in its slots.
pub struct Plan {
    pub s: Surface,
    holds: BTreeMap<String, Lines>,
    /// Which box a group is.
    pub boxes: Vec<(Id, u64)>,
    /// What else is said about a pane, such as a title.
    said: BTreeMap<Id, metal::Pane>,
    /// It is what is right under the title of a page, which stays above all boxes.
    first: bool,
    /// Slots that go by what is in them are as wide as they were drawn.
    drawn: Seen,
}

fn split(axis: Axis, all: Vec<Node>, shares: &[f64]) -> Node {
    if all.len() == 1 {
        return all.into_iter().next().unwrap();
    }
    let n = all.len();
    let sum: f64 = shares.iter().sum();
    let frac = |i: usize| if shares.len() == n && sum > 0.0 { (shares[i] / sum) as f32 } else { 1.0 / n as f32 };
    Node::Split { axis, children: all.into_iter().enumerate().map(|(i, node)| Child { frac: frac(i), node }).collect() }
}

/// The shares that are worth to be written down: not those that are equal.
fn shares(all: &[Child]) -> Vec<f64> {
    let n = all.len() as f32;
    if all.iter().all(|c| (c.frac - 1.0 / n).abs() < 0.003) { vec![] } else { all.iter().map(|c| (c.frac as f64 * 1000.0).round() / 1000.0).collect() }
}

fn tiling(root: Node) -> Tiling {
    let mut t = Tiling { root };
    t.normalize();
    t
}

impl Plan {
    /// `boxes`: those that are shown. `frames`: what each has around its lines. `shut`: which are folded away.
    #[allow(clippy::too_many_arguments)]
    pub fn read(p: &Page, kind: tmec::Kind, boxes: &[Boxed], lie: Option<&Boxes>, wide: f32, frames: &HashMap<u64, [f32; 4]>, shut: &dyn Fn(u64) -> bool, seen: &Seen) -> Plan {
        let mut s = Surface::new(kind, wide, 100.0);
        (s.group, s.pane, s.slot) = Default::default();
        let drawn = seen.clone();
        let seen = seen.clone();
        s.measure = Measure::new(move |_, with, wide| match with {
            "" => (120.0, EMPTY),
            BARE => (120.0, 1.0),
            _ => {
                let (w, h) = seen.lock().unwrap().get(with).copied().unwrap_or((wide, 24.0));
                // Text gets higher where there is less room, as far as can be told without laying it out.
                (w.max(40.0), if wide < w - 1.0 { h * w / wide.max(20.0) } else { h }.max(1.0))
            }
        });
        let mut me = Plan { s, holds: BTreeMap::from([(BARE.into(), vec![])]), boxes: vec![], said: BTreeMap::new(), first: boxes.first().is_some_and(|b| b.level == 0), drawn };
        let mut names: HashMap<&str, Id> = HashMap::new();
        let mut hidden = 0..0;
        for b in boxes {
            if hidden.contains(&b.own.start) {
                continue;
            }
            let g = me.s.new_id();
            let root = if shut(b.key) {
                hidden = b.own.start..b.end;
                me.pane(vec![p.blocks[b.own.start + 1..b.end].to_vec()], Axis::Vertical, &[], Sizing::Even, None)
            } else {
                me.panes(p, b)
            };
            let x = &p.blocks[b.own.start];
            me.s.group.insert(g, Group { panes: tiling(root), title: x.text.text().into(), level: b.level.max(1) as usize });
            if let Some(f) = frames.get(&b.key) {
                me.s.around.insert(g, *f);
            }
            if let Some(id) = &x.line.id {
                names.insert(id, g);
            }
            me.boxes.push((g, b.key));
        }
        let mut left: Vec<Id> = me.boxes.iter().map(|b| b.0).collect();
        let mut all = vec![];
        if let Some(l) = lie {
            all.extend(group_node(l, &names, &mut left));
        }
        all.extend(left.into_iter().map(Node::Leaf));
        me.s.groups = tiling(split(Axis::Horizontal, all, &[]));
        me.s.freshen();
        me
    }

    fn slot(&mut self, lines: Lines) -> Id {
        let id = self.s.new_id();
        let empty = lines.iter().all(|b| b.kind == Kind::Empty);
        let holds = if empty {
            Holds::Nothing
        } else {
            let key = lines[0].key.to_string();
            self.holds.insert(key.clone(), lines);
            Holds::Content(key)
        };
        self.s.slot.insert(id, tmec::Slot { holds, tall: 0.0, look: id });
        id
    }

    fn pane(&mut self, slots: Vec<Lines>, axis: Axis, shares: &[f64], sizing: Sizing, said: Option<&metal::Pane>) -> Node {
        let slots: Vec<Node> = slots.into_iter().map(|l| Node::Leaf(self.slot(l))).collect();
        let id = self.s.new_id();
        self.s.pane.insert(id, Pane { line: tiling(split(axis, slots, shares)), sizing });
        if let Some(x) = said.filter(|x| **x != metal::Pane::default()) {
            self.said.insert(id, x.clone());
        }
        Node::Leaf(id)
    }

    /// The panes of a box: text that follows each other is one, and so is anything else.
    fn panes(&mut self, p: &Page, b: &Boxed) -> Node {
        let mut out: Vec<Node> = vec![];
        let mut run: Lines = vec![];
        for x in &p.blocks[b.own.start + 1..b.own.end] {
            if x.kind != Kind::Panes && x.line.slot.is_some() {
                continue;
            }
            if x.kind != Kind::Panes && (x.kind.is_words() || x.kind == Kind::Wire) {
                run.push(x.clone());
                continue;
            }
            if !run.is_empty() {
                out.push(self.pane(vec![std::mem::take(&mut run)], Axis::Vertical, &[], Sizing::Even, None));
            }
            match &x.line.panes {
                Some(t) if x.kind == Kind::Panes => out.push(self.tiles(p, b, t)),
                _ => out.push(self.pane(vec![vec![x.clone()]], Axis::Vertical, &[], Sizing::Even, None)),
            }
        }
        if !run.is_empty() {
            out.push(self.pane(vec![run], Axis::Vertical, &[], Sizing::Even, None));
        }
        if out.is_empty() {
            let n = self.pane(vec![vec![]], Axis::Vertical, &[], Sizing::Even, None);
            self.s.slot.values_mut().last().unwrap().holds = Holds::Content(BARE.into());
            out.push(n);
        }
        split(Axis::Horizontal, out, &[])
    }

    fn tiles(&mut self, p: &Page, b: &Boxed, t: &Tiles<Slot>) -> Node {
        let lines = |s: &Slot| -> Lines {
            let Slot::Named(n) = s else { return vec![] };
            p.blocks[b.own.start + 1..b.own.end].iter().filter(|x| x.kind != Kind::Panes && x.line.slot.as_ref() == Some(n)).cloned().collect()
        };
        let sized = |fit: bool, shares: &[f64]| if fit { Sizing::Fit } else if shares.is_empty() { Sizing::Even } else { Sizing::Hand };
        match t {
            Tiles::Slot(s) => self.pane(vec![lines(s)], Axis::Vertical, &[], Sizing::Even, None),
            Tiles::Row(r) => {
                let (all, fit) = (r.row.iter().map(lines).collect::<Vec<_>>(), r.sizes == Some(Sizes::Fit));
                let drawn: Vec<f64> = if fit {
                    let seen = self.drawn.lock().unwrap();
                    all.iter().filter_map(|l| Some(seen.get(&l.first()?.key.to_string())?.0 as f64)).collect()
                } else {
                    vec![]
                };
                self.pane(all, Axis::Vertical, if fit { &drawn } else { &r.widths }, sized(fit, &r.widths), Some(&r.pane))
            }
            Tiles::Column(c) => self.pane(c.column.iter().map(lines).collect(), Axis::Horizontal, &[], if c.sizes == Some(Sizes::Even) { Sizing::Even } else { Sizing::Fit }, Some(&c.pane)),
            Tiles::Beside(x) => {
                let all = x.beside.iter().map(|t| self.tiles(p, b, t)).collect();
                split(Axis::Vertical, all, &x.widths)
            }
            Tiles::Stacked(x) => {
                let all = x.stacked.iter().map(|t| self.tiles(p, b, t)).collect();
                split(Axis::Horizontal, all, &[])
            }
        }
    }

    /// The lines of all boxes as a changed surface has them, and how these lie. `kept`: what was copied, or cut out before.
    pub fn write(&self, s: &Surface, p: &Page, kept: &BTreeMap<String, Lines>) -> (Vec<Block>, Option<Boxes>) {
        let mut out: Vec<Block> = vec![];
        let mut done: HashSet<u64> = HashSet::new();
        let mut ids: Vec<(Id, String)> = vec![];
        let mut add = |out: &mut Vec<Block>, b: &Block, slot: Option<&String>| {
            let mut b = b.clone();
            if b.key != 0 && !done.insert(b.key) {
                // The second of two is a new one.
                b.key = 0;
                b.line.id = None;
            }
            b.line.slot = slot.cloned();
            out.push(b);
        };
        for g in s.groups.leaves() {
            let x = &s.group[&g];
            let old = self.boxes.iter().find(|b| b.0 == g).and_then(|b| p.get(b.1));
            let mut b = old.map_or_else(|| Block::new(Kind::Box, x.title.as_str()), |b| (**b).clone());
            let by = x.level as i32 - b.level() as i32;
            if self.s.kind.rules().groups == tmec::Groups::Boxes && !self.first {
                b.line.level = Some(x.level as u32);
                let id = b.line.id.clone().unwrap_or_else(|| umodo_formats::ids::short(4, |s| ids.iter().any(|i| i.1 == s) || p.blocks.iter().any(|b| b.line.id.as_deref() == Some(s))));
                ids.push((g, id.clone()));
                b.line.id = Some(id);
                add(&mut out, &b, None);
            }
            let root = &x.panes.root;
            let parts: Vec<&Node> = match root {
                Node::Split { axis: Axis::Horizontal, children } => children.iter().map(|c| &c.node).collect(),
                n => vec![n],
            };
            let alone = parts.len() == 1;
            let mut names: Vec<String> = vec![];
            let mut words = false;
            for n in parts {
                let mut held: Vec<(String, Lines)> = vec![];
                if let Node::Leaf(pane) = n
                    && let Node::Leaf(slot) = s.pane[pane].line.root
                    && !self.said.contains_key(pane)
                {
                    let l = self.lines(&s.slot[&slot].holds, kept);
                    let text = l.first().is_some_and(|b| b.kind.is_words());
                    if l.is_empty() && !(alone && s.slot[&slot].holds == Holds::Content(BARE.into())) {
                        add(&mut out, &Block::new(Kind::Empty, ""), None);
                        words = false;
                        continue;
                    }
                    // A box that is folded away has all that is under it as one.
                    if !(text && words) || l.iter().any(|b| b.kind == Kind::Box) {
                        for b in &l {
                            let slot = b.line.slot.clone().filter(|_| l.iter().any(|b| b.kind == Kind::Box || b.kind == Kind::Panes));
                            let mut b = (**b).clone();
                            if b.kind == Kind::Box {
                                b.line.level = Some((b.level() as i32 + by).max(1) as u32);
                            }
                            add(&mut out, &b, slot.as_ref());
                        }
                        words = text;
                        continue;
                    }
                }
                words = false;
                let t = self.named(s, n, kept, &mut names, &mut held);
                let mut b = Block::new(Kind::Panes, "");
                b.line.panes = Some(t);
                add(&mut out, &b, None);
                for (name, l) in held {
                    if l.is_empty() {
                        add(&mut out, &Block::new(Kind::Empty, ""), Some(&name));
                    }
                    l.iter().for_each(|b| add(&mut out, b, Some(&name)));
                }
            }
        }
        let plain = match &s.groups.root {
            Node::Leaf(_) => true,
            Node::Split { axis, children } => *axis == Axis::Horizontal && children.iter().all(|c| matches!(c.node, Node::Leaf(_))),
        };
        (out, (!plain).then(|| lying(&s.groups.root, &ids)))
    }

    fn lines(&self, h: &Holds, kept: &BTreeMap<String, Lines>) -> Lines {
        match h {
            Holds::Nothing => vec![],
            Holds::Content(k) => self.holds.get(k).or_else(|| kept.get(k)).cloned().unwrap_or_default(),
        }
    }

    fn named(&self, s: &Surface, n: &Node, kept: &BTreeMap<String, Lines>, names: &mut Vec<String>, held: &mut Vec<(String, Lines)>) -> Tiles<Slot> {
        match n {
            Node::Leaf(pane) => {
                let x = &s.pane[pane];
                let said = self.said.get(pane).cloned().unwrap_or_default();
                let mut one = |id: Id| {
                    let l = self.lines(&s.slot[&id].holds, kept);
                    // The name that it had, if it is still its own.
                    let was = l.first().and_then(|b| b.line.slot.clone()).filter(|n| !names.contains(n));
                    let name = was.unwrap_or_else(|| (0..).map(letters).find(|n| !names.contains(n)).unwrap());
                    names.push(name.clone());
                    held.push((name.clone(), l));
                    Slot::Named(name)
                };
                match &x.line.root {
                    Node::Leaf(id) if said == metal::Pane::default() => Tiles::Slot(one(*id)),
                    Node::Leaf(id) => Tiles::Row(Row { row: vec![one(*id)], widths: vec![], sizes: None, narrow: None, pane: said }),
                    Node::Split { axis, children } => {
                        let all: Vec<Slot> = children.iter().map(|c| if let Node::Leaf(id) = c.node { one(id) } else { Slot::Empty(NoSlot {}) }).collect();
                        // A row starts out even, and a column goes by what is in it: only the other way around is written down.
                        if *axis == Axis::Vertical {
                            let fit = x.sizing == Sizing::Fit;
                            Tiles::Row(Row { row: all, widths: if fit { vec![] } else { shares(children) }, sizes: fit.then_some(Sizes::Fit), narrow: None, pane: said })
                        } else {
                            Tiles::Column(Column { column: all, sizes: (x.sizing == Sizing::Even).then_some(Sizes::Even), narrow: None, pane: said })
                        }
                    }
                }
            }
            Node::Split { axis, children } => {
                let all = children.iter().map(|c| self.named(s, &c.node, kept, names, held)).collect();
                if *axis == Axis::Vertical {
                    Tiles::Beside(Beside { beside: all, widths: shares(children), pane: Default::default() })
                } else {
                    Tiles::Stacked(Stacked { stacked: all, pane: Default::default() })
                }
            }
        }
    }
}

/// a, b … z, aa, ab …
fn letters(n: usize) -> String {
    let c = (b'a' + (n % 26) as u8) as char;
    if n < 26 { c.into() } else { format!("{}{c}", letters(n / 26 - 1)) }
}

fn group_node(l: &Boxes, names: &HashMap<&str, Id>, left: &mut Vec<Id>) -> Option<Node> {
    let mut all = |l: &[Boxes]| -> Vec<Node> { l.iter().filter_map(|x| group_node(x, names, left)).collect() };
    let (axis, l, shares) = match l {
        Boxes::One(id) => {
            let g = *names.get(id.as_str())?;
            let i = left.iter().position(|x| *x == g)?;
            left.remove(i);
            return Some(Node::Leaf(g));
        }
        Boxes::Beside(x) => (Axis::Vertical, all(&x.beside), &x.widths[..]),
        Boxes::Stacked(x) => (Axis::Horizontal, all(&x.stacked), &[][..]),
    };
    (!l.is_empty()).then(|| split(axis, l, shares))
}

fn lying(n: &Node, ids: &[(Id, String)]) -> Boxes {
    match n {
        Node::Leaf(g) => Boxes::One(ids.iter().find(|i| i.0 == *g).map(|i| i.1.clone()).unwrap_or_default()),
        Node::Split { axis, children } => {
            let all = children.iter().map(|c| lying(&c.node, ids)).collect();
            if *axis == Axis::Vertical { Boxes::Beside(BoxesBeside { beside: all, widths: shares(children) }) } else { Boxes::Stacked(BoxesStacked { stacked: all }) }
        }
    }
}

/// How the boxes of a page lie once some came, went or moved: those beside each other stay so as long as they follow each
/// other, and all others are stacked in their order.
pub fn mended(lie: &Boxes, order: &[String]) -> Option<Boxes> {
    fn prune(l: &Boxes, order: &[String]) -> Option<Boxes> {
        let all = |l: &[Boxes]| -> Vec<Boxes> { l.iter().filter_map(|x| prune(x, order)).collect() };
        match l {
            Boxes::One(id) => order.contains(id).then(|| l.clone()),
            Boxes::Beside(x) => {
                let now = all(&x.beside);
                let widths = if now.len() == x.beside.len() { x.widths.clone() } else { vec![] };
                match now.len() { 0 => None, 1 => now.into_iter().next(), _ => Some(Boxes::Beside(BoxesBeside { beside: now, widths })) }
            }
            Boxes::Stacked(x) => {
                let now = all(&x.stacked);
                match now.len() { 0 => None, 1 => now.into_iter().next(), _ => Some(Boxes::Stacked(BoxesStacked { stacked: now })) }
            }
        }
    }
    fn ids(l: &Boxes, out: &mut Vec<String>) {
        match l {
            Boxes::One(id) => out.push(id.clone()),
            Boxes::Beside(x) => x.beside.iter().for_each(|x| ids(x, out)),
            Boxes::Stacked(x) => x.stacked.iter().for_each(|x| ids(x, out)),
        }
    }
    let parts = match prune(lie, order)? {
        Boxes::Stacked(x) => x.stacked,
        l => vec![l],
    };
    let rows: Vec<(Vec<String>, Boxes)> = parts.into_iter().filter(|l| matches!(l, Boxes::Beside(_))).map(|l| { let mut v = vec![]; ids(&l, &mut v); (v, l) }).collect();
    let mut out = vec![];
    let mut i = 0;
    let mut any = false;
    while i < order.len() {
        if let Some((v, l)) = rows.iter().find(|r| order[i..].starts_with(&r.0)) {
            out.push(l.clone());
            i += v.len();
            any = true;
        } else {
            out.push(Boxes::One(order[i].clone()));
            i += 1;
        }
    }
    any.then(|| if out.len() == 1 { out.pop().unwrap() } else { Boxes::Stacked(BoxesStacked { stacked: out }) })
}

/// What was copied last, on any page or canvas.
static CLIP: Mutex<Option<(Arc<Clip>, BTreeMap<String, Lines>)>> = Mutex::new(None);

/// Where the surface is, and what it is about.
pub struct Where<'a> {
    pub kind: tmec::Kind,
    pub boxes: &'a [Boxed],
    pub origin: Pos2,
    pub z: f32,
    pub wide: f32,
    /// What each box has around its lines.
    pub frames: &'a HashMap<u64, [f32; 4]>,
    pub shut: &'a dyn Fn(u64) -> bool,
    /// The part of the screen in which it can be seen.
    pub room: Rect,
}

/// A box of a canvas that has got another width: how wide, and whether it grew to the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grown {
    pub wide: f32,
    pub left: bool,
}

/// The hand that tiles a page or a box of a canvas.
#[derive(Default)]
pub struct Tiler {
    pub hand: Hand,
    seen: Seen,
    plan: Option<(u64, u64, f32, Plan)>,
    /// To be done with the next picture: another box, pane or slot beside the active one.
    pub wants: Option<(Level, Edge)>,
    /// To be done with the next picture: how wide the slots of the active pane are, or how high.
    pub sizes: Option<Sizing>,
    /// Why something wasn't done.
    pub said: Option<&'static str>,
    drags: u64,
}

pub use tmec::grips::Level;

impl Tiler {
    /// After all is drawn: the bullets, the edges, and what the mouse does with them.
    pub fn run(&mut self, ui: &mut Ui, p: &mut Page, e: &mut Editor, q: Where, taken: &mut bool) -> Option<Grown> {
        if e.only_read || p.locked.is_some() {
            self.hand.bullets = false;
            return None;
        }
        let (mouse, left, right, ctrl, time) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.pointer.secondary_down(), i.modifiers.ctrl, i.time));
        let holds = self.hand.held.is_some() || self.hand.menu.is_some();
        let over = holds || ui.rect_contains_pointer(q.room);
        if !over && !self.hand.bullets && self.wants.is_none() && self.sizes.is_none() {
            self.hand.near = None;
            return None;
        }
        // How high all is that was just drawn.
        let mut sum = 0u64;
        {
            let mut seen = self.seen.lock().unwrap();
            for (k, w, h) in &e.slots {
                seen.insert(k.to_string(), (*w, *h));
            }
            for b in q.boxes {
                let f = q.frames.get(&b.key).copied().unwrap_or_default();
                sum = sum.wrapping_mul(31).wrapping_add((f[1] * 8.0) as u64 + (f[3] * 8.0) as u64 + u64::from((q.shut)(b.key)));
            }
            for (_, w, h) in &e.slots {
                sum = sum.wrapping_mul(31).wrapping_add((w * 8.0) as u64 ^ ((h * 8.0) as u64) << 20);
            }
        }
        if self.plan.as_ref().is_none_or(|x| x.0 != p.version || x.1 != sum || x.2 != q.wide) {
            let plan = Plan::read(p, q.kind, q.boxes, p.head.boxes.as_ref(), q.wide, q.frames, q.shut, &self.seen);
            self.plan = Some((p.version, sum, q.wide, plan));
        }
        let plan = &self.plan.as_ref().unwrap().3;
        if plan.s.groups.leaves().is_empty() || plan.boxes.is_empty() {
            return None;
        }
        let placed = plan.s.place();
        let at = |m: Pos2| (m - q.origin) / q.z;
        let (x, y) = mouse.filter(|_| over).map_or((-9999.0, -9999.0), |m| (at(m).x, at(m).y));
        let see = (at(q.room.min), at(q.room.max));
        let h = &mut self.hand;
        h.plain = true;
        h.room = Some(tmec::Rect::new(see.0.x, see.0.y, see.1.x - see.0.x, see.1.y - see.0.y));
        h.clip = CLIP.lock().unwrap().as_ref().map(|c| c.0.clone());
        let had = h.clip.as_ref().map(Arc::as_ptr);
        let mut mo = tmec::Mouse { x, y, left: left && over, right: right && over, ctrl, vkc0: metalcore::vkc0(ui.ctx()), k: q.z, time };
        // The border of a page is the window's, and that of a box on a canvas is the canvas's.
        let grip = h.over(&plan.s, &placed, &mo).map(|g| g.grip);
        let border = matches!(grip, Some(Grip::Border { .. }));
        // The right button is for what it lies on then.
        if grip.is_some() || h.bullets || h.held.is_some() || h.menu.is_some() {
            metalcore::pan::mine(ui, q.room);
        }
        // Boxes are as high as what is in them, so there is nothing to drag between what is stacked.
        let flat = matches!(&grip, Some(Grip::Line(l)) if l.axis == Axis::Horizontal);
        if h.held.is_none() && (border || flat) {
            mo.left = false;
        }
        let was = h.before_drag().cloned();
        let held = h.held.is_some();
        let mut op = h.step(&plan.s, mo);
        if self.wants.is_some() || self.sizes.is_some() {
            // About what the caret is in, if the mouse hasn't chosen anything.
            let key = p.box_of(e.sel.to.block);
            let g = plan.boxes.iter().find(|b| Some(b.1) == key).or(plan.boxes.last()).map(|b| b.0);
            let holds = |id: &Id| matches!(&plan.s.slot[id].holds, Holds::Content(k) if plan.holds[k].iter().any(|b| b.key == e.sel.to.block));
            let slot = plan.s.slot.keys().copied().find(holds).or_else(|| g.and_then(|g| plan.s.slot.keys().copied().find(|s| plan.s.group_of(*s) == Some(g))));
            if let Some(sizing) = self.sizes.take() {
                let on = h.active().filter(|f| h.bullets && plan.s.pane.contains_key(&f.pane)).map(|f| f.pane);
                op = on.or(slot.and_then(|s| plan.s.pane_of(s))).map(|pane| Op::Size { pane, sizing });
            }
            if let Some((level, side)) = self.wants.take() {
                let by = match level {
                    Level::Box => g.map(Target::Group),
                    Level::Pane => slot.and_then(|s| plan.s.pane_of(s)).map(Target::Pane),
                    Level::Slot => slot.map(Target::Slot),
                };
                op = by.map(|by| Op::Add { by, side });
            }
        }
        // What was copied stays there for other pages, with the lines in it.
        if let Some(c) = h.clip.clone().filter(|c| Some(Arc::as_ptr(c)) != had) {
            let mut kept = BTreeMap::new();
            let mut c = (*c).clone();
            let n = p.version;
            for s in c.from.slot.values_mut() {
                if let Holds::Content(k) = &mut s.holds && k != BARE {
                    let new = format!("{k} of {n}");
                    kept.insert(new.clone(), plan.holds.get(k).cloned().unwrap_or_default());
                    *k = new;
                }
            }
            *CLIP.lock().unwrap() = Some((Arc::new(c), kept));
        }
        if !held && h.held.is_some() {
            self.drags += 1;
        }
        let mut grown = None;
        if plan.first && matches!(op, Some(Op::Add { by: Target::Group(_), .. } | Op::AddShort { by: Target::Group(_), .. } | Op::Split { of: Target::Group(_), .. })) {
            // The title of a page stays above, so another box can only come below it.
            e.sel = p.does(crate::page::Spot::new(q.boxes[0].key, 0).into(), crate::page::Do::NewBox(Default::default()));
            e.focus = true;
            return None;
        }
        if let Some(op) = op {
            let mut s = was.filter(|_| matches!(op, Op::Move { .. })).unwrap_or_else(|| plan.s.clone());
            let old: HashSet<Id> = s.slot.keys().copied().collect();
            match s.apply(&op) {
                Ok(()) => {
                    let kept = CLIP.lock().unwrap().as_ref().map(|c| c.1.clone()).unwrap_or_default();
                    let new = s.slot.keys().copied().find(|x| !old.contains(x));
                    let (lines, lie) = plan.write(&s, p, &kept);
                    let own = q.boxes.first().map_or(0..0, |a| if q.kind == tmec::Kind::Page && !plan.first { a.own.start..q.boxes.last().unwrap().own.end } else { a.own.start + 1..a.own.end });
                    let (what, group) = match &op {
                        Op::Move { .. } => ("Size", Some(self.drags)),
                        Op::Size { .. } => ("Size", None),
                        Op::Add { .. } | Op::AddShort { .. } => ("Add", None),
                        Op::Split { .. } => ("Split", None),
                        Op::Join { .. } => ("Join", None),
                        Op::Swap { .. } => ("Swap", None),
                        Op::TakeOut { .. } => ("Take out", None),
                        Op::Paste { .. } => ("Paste", None),
                        _ => ("Tile", None),
                    };
                    // The caret goes into what is new.
                    let nth = new.map(|n| {
                        let before = s.groups.leaves().into_iter().flat_map(|g| s.group[&g].panes.leaves()).flat_map(|p| s.pane[&p].line.leaves()).take_while(|x| *x != n);
                        before.filter(|x| s.slot[x].holds == Holds::Nothing).count()
                    });
                    let empties = |p: &Page, r: Range<usize>| -> Vec<u64> { p.blocks[r].iter().filter(|b| b.kind == Kind::Empty).map(|b| b.key).collect() };
                    let n = lines.len();
                    let boxes: HashSet<u64> = p.blocks.iter().filter(|b| b.kind == Kind::Box).map(|b| b.key).collect();
                    p.laid(what, group, e.sel, own.clone(), lines, (q.kind == tmec::Kind::Page && !plan.first).then_some(lie));
                    if let Some(k) = nth.and_then(|n2| empties(p, own.start..(own.start + n).min(p.blocks.len())).get(n2).copied()) {
                        e.sel = Sel::from(crate::page::Spot::new(k, 0));
                    }
                    // Of a new box, it is the title.
                    if let Some(k) = p.blocks.iter().find(|b| b.kind == Kind::Box && !boxes.contains(&b.key)).map(|b| b.key) {
                        e.sel = Sel::from(crate::page::Spot::new(k, 0));
                        e.focus = true;
                    }
                    if (s.w - plan.s.w).abs() > 0.5 {
                        grown = Some(Grown { wide: s.w, left: matches!(op, Op::Add { side: Edge::Left, .. } | Op::AddShort { side: Edge::Left, .. }) });
                    }
                    self.hand.near = None;
                    ui.ctx().request_repaint();
                }
                Err(e) => {
                    self.said = Some(match e {
                        tmec::No::TooSmall => "There isn't enough room for that",
                        tmec::No::TooMuchWouldGo => "More than one of them would have to go",
                        tmec::No::Crossed => "What is left couldn't be divided any more",
                        _ => "That doesn't work here",
                    });
                }
            }
        }
        let plan = &self.plan.as_ref().unwrap().3;
        let hot = self.hand.held.is_some() || self.hand.menu.is_some() || self.hand.over(&plan.s, &placed, &mo).is_some_and(|g| !matches!(g.grip, Grip::Border { .. }) && !matches!(&g.grip, Grip::Line(l) if l.axis == Axis::Horizontal && !right));
        if hot {
            *taken = true;
            if let Some(m) = mouse {
                ui.interact(Rect::from_center_size(m, egui::Vec2::splat(4.0)), ui.scope_id().with("tiles"), Sense::click_and_drag());
            }
        }
        if let Some(Grip::Line(l)) = self.hand.over(&plan.s, &placed, &mo).map(|h| h.grip)
            && l.axis == Axis::Vertical
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        // Without tiling mode, all that shows is what is being done.
        if self.hand.bullets || self.hand.held.is_some() || self.hand.menu.is_some() || hot {
            let v = tiles::View { at: q.origin, k: q.z };
            let t = th(ui);
            tiles::doing(&ui.painter().clone().with_clip_rect(q.room), &t, v, &plan.s, &placed, &self.hand, (x, y), ctrl);
        }
        grown
    }

    /// Where all is, for tests: the boxes, and the slots by the first line in them.
    pub fn slots(&self, origin: Pos2, z: f32) -> Vec<(String, Rect)> {
        let Some((_, _, _, p)) = &self.plan else { return vec![] };
        let to = |r: tmec::Rect| Rect::from_min_size(pos2(origin.x + r.x * z, origin.y + r.y * z), egui::vec2(r.w * z, r.h * z));
        p.s.place().slots.iter().map(|(id, r)| (match &p.s.slot[id].holds { Holds::Content(k) => k.clone(), Holds::Nothing => String::new() }, to(*r))).collect()
    }

    pub fn is_busy(&self) -> bool {
        self.wants.is_some() || self.sizes.is_some() || self.hand.bullets || self.hand.menu.is_some() || matches!(self.hand.held, Some(Held::Cut { .. } | Held::Bullet { .. } | Held::Line { .. }))
    }
}

