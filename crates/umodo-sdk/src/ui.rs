//! What a view is described with. It reads as if it were drawn at once: `if ui.btn("plus", "New", "").clicked() { … }`. In truth the
//! view only notes down what is there, and Umodo's core draws it, whenever it wants to and without asking the app. Once somebody
//! has done something with a part of it, the view runs again, and there `clicked()` or `changed()` is true. It runs once more after
//! that, and what has become of it goes to the core.
//!
//! So a view can run at any time and as often as it likes, and nothing in it may count on the next picture.

use crate::color::Color;
use crate::node::{self, Did, Node, Shape, What, asks};
use crate::say::{Held, Load};
use emath::{Align2, Pos2, Rect, Vec2, pos2, vec2};
use std::any::{Any, TypeId};
use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

/// What a thing is known by, from one run to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u64);

impl Id {
    pub fn new(x: impl Hash) -> Id {
        Id(0).with(x)
    }
    pub fn with(self, x: impl Hash) -> Id {
        let mut h = DefaultHasher::new();
        (self.0, x).hash(&mut h);
        Id(h.finish())
    }
}

/// What lasts from one run to the next, for one part.
#[derive(Default)]
pub struct Keep {
    /// The menus and folds that are open there, as far as the core has said so.
    pub open: HashMap<u64, bool>,
    /// What has the keyboard, and what the mouse is over.
    pub focus: Option<u64>,
    pub over: Option<(u64, [f32; 2])>,
    pub rooms: HashMap<u64, [f32; 2]>,
    /// How large the part is.
    pub size: Vec2,
    pub data: Data,
    /// In how many seconds it wants to run again.
    pub again: Option<f64>,
    pub time: f64,
    /// Somebody types in a field of the part, or holds one of its controls with the mouse.
    pub writes: bool,
    pub held: bool,
}

/// Values that an app keeps for one of its things, one for each type.
#[derive(Default)]
pub struct Data(HashMap<(Id, TypeId), Box<dyn Any>>);

impl Data {
    pub fn get_temp<T: Clone + 'static>(&self, id: Id) -> Option<T> {
        self.0.get(&(id, TypeId::of::<T>()))?.downcast_ref().cloned()
    }
    pub fn insert_temp<T: 'static>(&mut self, id: Id, v: T) {
        self.0.insert((id, TypeId::of::<T>()), Box::new(v));
    }
    pub fn remove<T: 'static>(&mut self, id: Id) {
        self.0.remove(&(id, TypeId::of::<T>()));
    }
    pub fn get_temp_mut_or_default<T: Default + 'static>(&mut self, id: Id) -> &mut T {
        self.0.entry((id, TypeId::of::<T>())).or_insert_with(|| Box::<T>::default()).downcast_mut().unwrap()
    }
}

#[derive(Default)]
struct Flat {
    node: Node,
    inside: Vec<usize>,
    /// How often an id was taken in it.
    same: HashMap<u64, u32>,
}

/// One run of a view.
#[derive(Default)]
struct Pass {
    part: Id,
    all: Vec<Flat>,
    did: Option<(u64, Did)>,
    keep: Keep,
    keys: Vec<String>,
    typed: Vec<String>,
    /// The view wants to know whether somebody types.
    asks: std::cell::Cell<u8>,
}

/// What belongs to the whole part.
#[derive(Clone)]
pub struct Ctx(Rc<RefCell<Pass>>);

impl Ctx {
    /// Runs a view. `did`: what it is run for.
    pub(crate) fn run(part: Id, keep: Keep, did: Option<(u64, Did)>, f: impl FnOnce(&mut Ui)) -> (Node, Keep) {
        let ctx = Ctx(Rc::new(RefCell::new(Pass { part, all: vec![Flat::default()], did, keep, ..Default::default() })));
        f(&mut Ui { ctx: ctx.clone(), at: 0, seed: part });
        let mut p = ctx.0.borrow_mut();
        let (keys, typed) = (std::mem::take(&mut p.keys), std::mem::take(&mut p.typed));
        let mut all = std::mem::take(&mut p.all);
        all[0].node.what = node::Group { keys, typed, ..Default::default() }.into();
        all[0].node.asks = p.asks.get();
        (tree(&mut all, 0), std::mem::take(&mut p.keep))
    }

    pub fn request_repaint(&self) {
        self.request_repaint_after_secs(0.0);
    }
    pub fn request_repaint_after(&self, d: Duration) {
        self.request_repaint_after_secs(d.as_secs_f32());
    }
    /// The view runs again after this time, even if nothing happens.
    pub fn request_repaint_after_secs(&self, s: f32) {
        let k = &mut self.0.borrow_mut().keep;
        k.again = Some(k.again.map_or(s as f64, |a| a.min(s as f64)));
    }
    /// Whether somebody types in a field here, or still holds a control with the mouse. What a change leads to can wait for its end.
    pub fn is_writing(&self) -> bool {
        let p = self.0.borrow();
        p.asks.set(p.asks.get() | asks::WRITES);
        p.keep.writes || p.keep.held
    }
    pub(crate) fn did(&self, id: u64) -> Option<Did> {
        self.0.borrow().did.as_ref().filter(|d| d.0 == id).map(|d| d.1.clone())
    }
    fn open(&self, id: u64) -> Option<bool> {
        self.0.borrow().keep.open.get(&id).copied()
    }
    /// The part itself, for what lies over it.
    pub(crate) fn root(&self) -> Ui {
        Ui { ctx: self.clone(), at: 0, seed: self.0.borrow().part }
    }
}

fn tree(all: &mut [Flat], at: usize) -> Node {
    let inside = std::mem::take(&mut all[at].inside);
    let mut n = std::mem::take(&mut all[at].node);
    n.inside = inside.into_iter().map(|i| tree(all, i)).collect();
    n
}

/// Something that can be put into a view.
pub trait Widget {
    fn ui(self, ui: &mut Ui) -> Response;
}

impl<F: FnOnce(&mut Ui) -> Response> Widget for F {
    fn ui(self, ui: &mut Ui) -> Response {
        self(ui)
    }
}

/// What a group gave back, and the group itself.
pub struct InnerResponse<R> {
    pub inner: R,
    pub response: Response,
}

/// A place in a view at which things are put, one after the other.
pub struct Ui {
    ctx: Ctx,
    at: usize,
    seed: Id,
}

impl Ui {
    // ----- what everything else is made of -----------------------------------------------------------------------

    /// Puts something here. `label`: what it is told apart by from others of its kind beside it.
    pub fn put(&mut self, label: impl Hash, what: impl Into<What>) -> Response {
        self.place(label, what.into())
    }
    fn place(&self, label: impl Hash, what: What) -> Response {
        let id = self.seed.with((what.name(), label));
        let mut p = self.ctx.0.borrow_mut();
        let n = p.all[self.at].same.entry(id.0).or_default();
        *n += 1;
        let id = if *n == 1 { id } else { id.with(*n) };
        let at = p.all.len();
        p.all.push(Flat { node: Node { id: id.0, what, ..Default::default() }, ..Default::default() });
        p.all[self.at].inside.push(at);
        drop(p);
        Response { ctx: self.ctx.clone(), id, at: Target::Thing(at), changed: false }
    }

    /// Something with others inside of it.
    pub fn hold<R>(&mut self, label: impl Hash, what: impl Into<What>, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let response = self.put(label, what);
        InnerResponse { inner: response.fill(f), response }
    }

    pub fn group<R>(&mut self, g: node::Group, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.hold("", g, f)
    }

    pub fn add(&mut self, w: impl Widget) -> Response {
        w.ui(self)
    }

    pub fn ctx(&self) -> &Ctx {
        &self.ctx
    }

    // ----- where things are --------------------------------------------------------------------------------------

    /// Whatever is inside has ids of its own.
    pub fn push_id<R>(&mut self, id: impl Hash, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let response = self.put("", node::Group::default());
        let Target::Thing(at) = response.at else { unreachable!() };
        let inner = f(&mut Ui { ctx: self.ctx.clone(), at, seed: self.seed.with(id) });
        InnerResponse { inner, response }
    }
    pub fn scope<R>(&mut self, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.group(node::Group::default(), f)
    }
    pub fn horizontal<R>(&mut self, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.group(node::Group::default().how("row"), f)
    }
    pub fn horizontal_wrapped<R>(&mut self, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.group(node::Group::default().how("wrap"), f)
    }
    pub fn vertical<R>(&mut self, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.group(node::Group::default().how("col"), f)
    }
    pub fn vertical_centered<R>(&mut self, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.group(node::Group::default().how("center"), f)
    }
    pub fn indent<R>(&mut self, id: impl Hash, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.hold(id, node::Group::default().indent(18.0), f)
    }
    /// The distance between the things in this group from here on.
    pub fn gap(&mut self, x: f32, y: f32) {
        if let What::Group(g) = &mut self.ctx.0.borrow_mut().all[self.at].node.what {
            g.gap = Some([x, y]);
        }
    }
    pub fn add_space(&mut self, size: f32) {
        self.put("", node::Gap { size: node::finite(size) });
    }

    /// What is inside can't be used now.
    pub fn add_enabled_ui<R>(&mut self, on: bool, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        self.group(node::Group::default().off(!on), f)
    }
    pub fn add_enabled(&mut self, on: bool, w: impl Widget) -> Response {
        if on { self.add(w) } else { self.add_enabled_ui(false, |ui| ui.add(w)).inner }
    }
    pub fn only_if<R>(&mut self, on: bool, f: impl FnOnce(&mut Ui) -> R) -> R {
        self.add_enabled_ui(on, f).inner
    }

    fn room(&self) -> Vec2 {
        // Nothing was put here since it was asked the last time.
        let last = { let p = self.ctx.0.borrow(); p.all[self.at].inside.last().and_then(|i| if let What::Room(r) = &p.all[*i].node.what { Some(vec2(r.wide, r.high)) } else { None }) };
        if let Some(r) = last {
            return r;
        }
        // Taken for as wide as the part at first. If it isn't, the core says so, and the view runs again.
        let r = self.place("", node::Room::default().into());
        let Target::Thing(at) = r.at else { unreachable!() };
        let mut p = self.ctx.0.borrow_mut();
        let [wide, high] = p.keep.rooms.get(&r.id.0).copied().unwrap_or([p.keep.size.x, p.keep.size.y]);
        p.all[at].node.what = node::Room { wide, high }.into();
        vec2(wide, high)
    }
    pub fn available_width(&self) -> f32 {
        self.room().x
    }
    pub fn available_height(&self) -> f32 {
        self.room().y
    }
    pub fn available_size(&self) -> Vec2 {
        self.room()
    }

    // ----- what is kept ------------------------------------------------------------------------------------------

    pub fn id(&self) -> Id {
        self.seed.with("itself")
    }
    pub fn scope_id(&self) -> Id {
        self.id()
    }
    pub fn data<R>(&self, f: impl FnOnce(&Data) -> R) -> R {
        f(&self.ctx.0.borrow().keep.data)
    }
    pub fn data_mut<R>(&self, f: impl FnOnce(&mut Data) -> R) -> R {
        f(&mut self.ctx.0.borrow_mut().keep.data)
    }
    /// Seconds since the app began.
    pub fn time(&self) -> f64 {
        self.ctx.0.borrow().keep.time
    }

    /// Whether this key was pressed just now. As long as the view asks for it, it isn't for anything else there, not even for a text
    /// field. Its name is as in hotkeys: "ArrowUp", "Enter".
    pub fn key(&self, name: &str) -> bool {
        let mut p = self.ctx.0.borrow_mut();
        if !p.keys.iter().any(|k| k == name) {
            p.keys.push(name.into());
        }
        matches!(&p.did, Some((0, Did::Key { key, .. })) if key == name)
    }
    /// The same, but while somebody types in a field, the key belongs to that. A name of one letter or number is what was written, on
    /// whatever keyboard.
    pub fn typed(&self, name: &str) -> bool {
        let mut p = self.ctx.0.borrow_mut();
        if !p.typed.iter().any(|k| k == name) {
            p.typed.push(name.into());
        }
        matches!(&p.did, Some((0, Did::Key { key, .. })) if key == name)
    }

    /// The id that something put here next would have.
    pub(crate) fn would_be(&self, kind_and_label: impl Hash) -> Id {
        self.seed.with(kind_and_label)
    }

    // ----- drawing of its own ------------------------------------------------------------------------------------

    /// A picture of its own. Places in it are measured from its upper left corner.
    pub fn allocate_exact_size(&mut self, size: Vec2, sense: Sense) -> (Rect, Response) {
        let r = self.put("", node::Canvas { size: size.into(), clicks: sense.clicks, drags: sense.drags, ..Default::default() });
        (Rect::from_min_size(Pos2::ZERO, size), r)
    }

    /// Draws on the picture that was begun here last.
    pub fn painter(&self) -> Painter {
        let p = self.ctx.0.borrow();
        let at = p.all[self.at].inside.iter().rev().copied().find(|i| matches!(p.all[*i].node.what, What::Canvas(_)));
        Painter { ctx: self.ctx.clone(), at: at.expect("a picture to draw on: allocate_exact_size"), into: vec![] }
    }
}

/// The box behind a text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Back {
    pub fill: Color,
    pub line: Color,
    pub round: f32,
    /// How far the text is from its edges.
    pub pad: [f32; 2],
}

/// What the mouse can do with something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sense {
    pub clicks: bool,
    pub drags: bool,
}

impl Sense {
    pub const fn hover() -> Sense {
        Sense { clicks: false, drags: false }
    }
    pub const fn click() -> Sense {
        Sense { clicks: true, drags: false }
    }
    pub const fn drag() -> Sense {
        Sense { clicks: false, drags: true }
    }
    pub const fn click_and_drag() -> Sense {
        Sense { clicks: true, drags: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Color,
}

impl Stroke {
    pub fn new(width: f32, color: Color) -> Stroke {
        Stroke { width, color }
    }
}

/// A picture that is drawn on.
#[derive(Clone)]
pub struct Painter {
    ctx: Ctx,
    at: usize,
    /// The place inside of cuts and zones where shapes go.
    into: Vec<usize>,
}

impl Painter {
    fn with<R>(&self, f: impl FnOnce(&mut Vec<Shape>) -> R) -> R {
        let mut p = self.ctx.0.borrow_mut();
        let What::Canvas(c) = &mut p.all[self.at].node.what else { unreachable!() };
        let mut l = &mut c.shapes;
        for i in &self.into {
            l = match &mut l[*i] {
                Shape::Cut { shapes, .. } => shapes,
                Shape::Zone { hover, .. } => hover,
                _ => unreachable!(),
            };
        }
        f(l)
    }
    pub fn add(&self, s: Shape) {
        self.with(|l| l.push(s));
    }
    fn inside(&self, s: Shape) -> Painter {
        let n = self.with(|l| {
            l.push(s);
            l.len() - 1
        });
        let mut into = self.into.clone();
        into.push(n);
        Painter { into, ..self.clone() }
    }

    /// Whatever is drawn with it is cut to this part.
    pub fn with_clip_rect(&self, r: Rect) -> Painter {
        self.inside(Shape::Cut { at: four(r), shapes: vec![] })
    }

    pub fn rect_filled(&self, r: Rect, round: f32, fill: Color) {
        self.add(Shape::Rect { at: four(r), round, fill, line: Color::default(), thick: 0.0 });
    }
    /// The line is inside of it.
    pub fn rect_stroke(&self, r: Rect, round: f32, s: Stroke) {
        self.add(Shape::Rect { at: four(r), round, fill: Color::default(), line: s.color, thick: s.width });
    }
    pub fn rect(&self, r: Rect, round: f32, fill: Color, s: Stroke) {
        self.add(Shape::Rect { at: four(r), round, fill, line: s.color, thick: s.width });
    }
    pub fn line_segment(&self, [a, b]: [Pos2; 2], s: Stroke) {
        self.line(vec![a, b], s);
    }
    pub fn line(&self, points: Vec<Pos2>, s: Stroke) {
        self.add(Shape::Line { points: points.into_iter().map(Into::into).collect(), color: s.color, thick: s.width, closed: false, fill: Color::default(), dash: [0.0; 2] });
    }
    /// Dashes that are so long, and so far from each other.
    pub fn dashed(&self, [a, b]: [Pos2; 2], s: Stroke, dash: f32, gap: f32) {
        self.add(Shape::Line { points: vec![a.into(), b.into()], color: s.color, thick: s.width, closed: false, fill: Color::default(), dash: [dash, gap] });
    }
    pub fn circle_filled(&self, at: Pos2, r: f32, fill: Color) {
        self.add(Shape::Circle { at: at.into(), r, fill, line: Color::default(), thick: 0.0 });
    }
    pub fn circle(&self, at: Pos2, r: f32, fill: Color, s: Stroke) {
        self.add(Shape::Circle { at: at.into(), r, fill, line: s.color, thick: s.width });
    }
    pub fn circle_stroke(&self, at: Pos2, r: f32, s: Stroke) {
        self.add(Shape::Circle { at: at.into(), r, fill: Color::default(), line: s.color, thick: s.width });
    }
    pub fn text(&self, at: Pos2, to: Align2, text: impl Into<String>, font: crate::color::Font, color: Color) {
        self.text_in(at, to, text, font, color, 0.0);
    }
    /// A text that is cut where it gets wider than `room`.
    pub fn text_in(&self, at: Pos2, to: Align2, text: impl Into<String>, font: crate::color::Font, color: Color, room: f32) {
        self.add(Shape::Text { at: at.into(), text: text.into(), to: corner(to).into(), font, color, room });
    }
    /// A text in a box that is as large as it needs. Lines that get wider than `room` go on below.
    pub fn note(&self, at: Pos2, to: Align2, text: impl Into<String>, font: crate::color::Font, color: Color, room: f32, back: Back) {
        self.add(Shape::Note { at: at.into(), text: text.into(), to: corner(to).into(), font, color, room, fill: back.fill, line: back.line, round: back.round, pad: back.pad });
    }
    pub fn icon(&self, at: Pos2, icon: &str, size: f32, color: Color) {
        self.add(Shape::Icon { at: at.into(), icon: icon.into(), size, color });
    }
    pub fn slice(&self, at: Pos2, inner: f32, outer: f32, from: f32, to: f32, color: Color) {
        self.add(Shape::Slice { at: at.into(), inner, outer, from, to, color });
    }

    /// A place in the picture that takes the mouse by itself. What is drawn with the painter that comes along is only seen while the
    /// mouse is over it.
    pub fn zone(&self, r: Rect, id: impl Hash, sense: Sense) -> (Response, Painter) {
        let canvas = self.ctx.0.borrow().all[self.at].node.id;
        let id = Id(canvas).with(id);
        let p = self.inside(Shape::Zone { id: id.0, at: four(r), tip: String::new(), cursor: String::new(), drags: sense.drags, hover: vec![], asks: 0 });
        (Response { ctx: self.ctx.clone(), id, at: Target::Zone(p.clone().into(), self.at), changed: false }, p)
    }
}

impl From<Painter> for Rc<Vec<usize>> {
    fn from(p: Painter) -> Rc<Vec<usize>> {
        Rc::new(p.into)
    }
}

pub(crate) fn four(r: Rect) -> [f32; 4] {
    [r.min.x, r.min.y, r.max.x, r.max.y].map(node::finite)
}

fn corner(a: Align2) -> &'static str {
    use emath::Align::{Center, Max, Min};
    match a.0 {
        [Min, Min] => "left top",
        [Center, Min] => "top",
        [Max, Min] => "right top",
        [Min, Center] => "left",
        [Center, Center] => "center",
        [Max, Center] => "right",
        [Min, Max] => "left bottom",
        [Center, Max] => "bottom",
        [Max, Max] => "right bottom",
    }
}

#[derive(Clone)]
enum Target {
    Thing(usize),
    /// Inside of which shapes, in which picture.
    Zone(Rc<Vec<usize>>, usize),
}

/// Something that is there, and what was done with it just now.
#[derive(Clone)]
pub struct Response {
    pub ctx: Ctx,
    pub id: Id,
    at: Target,
    pub(crate) changed: bool,
}

impl Response {
    /// Puts things inside of it.
    pub fn fill<R>(&self, f: impl FnOnce(&mut Ui) -> R) -> R {
        let Target::Thing(at) = self.at else { panic!("nothing can be put into a zone of a picture") };
        f(&mut Ui { ctx: self.ctx.clone(), at, seed: self.id })
    }

    pub(crate) fn node(&self) -> Option<RefMut<'_, Node>> {
        let Target::Thing(at) = self.at else { return None };
        Some(RefMut::map(self.ctx.0.borrow_mut(), |p| &mut p.all[at].node))
    }

    fn keep(&self) -> Ref<'_, Keep> {
        Ref::map(self.ctx.0.borrow(), |p| &p.keep)
    }

    /// The app wants to hear this of it.
    fn ask(&self, what: u8) {
        match &self.at {
            Target::Thing(_) => self.node().unwrap().asks |= what,
            Target::Zone(into, at) => Painter { ctx: self.ctx.clone(), at: *at, into: into[..into.len() - 1].to_vec() }.with(|l| {
                if let Shape::Zone { asks, .. } = &mut l[into[into.len() - 1]] {
                    *asks |= what;
                }
            }),
        }
    }

    /// It can be clicked or dragged, also if it is something that usually only says something, as a text.
    pub fn interact(self, sense: Sense) -> Response {
        self.ask(if sense.clicks { asks::CLICK } else { 0 } | if sense.drags { asks::DRAG } else { 0 });
        self
    }

    pub fn did(&self) -> Option<Did> {
        self.ctx.did(self.id.0)
    }
    /// The value that a control was set to just now.
    pub(crate) fn set<T: serde::de::DeserializeOwned>(&self) -> Option<T> {
        match self.did()? {
            Did::Set { to, .. } => serde_json::from_value(to).ok(),
            _ => None,
        }
    }

    fn pressed(&self, with: &str) -> bool {
        matches!(self.did(), Some(Did::Clicked { button, .. }) if button == with)
    }
    pub fn clicked(&self) -> bool {
        self.pressed("left")
    }
    pub fn secondary_clicked(&self) -> bool {
        self.pressed("right")
    }
    pub fn middle_clicked(&self) -> bool {
        self.pressed("middle")
    }
    pub fn double_clicked(&self) -> bool {
        matches!(self.did(), Some(Did::Clicked { button, twice: true, .. }) if button == "left")
    }
    /// Which keys were held while it was clicked or dragged.
    pub fn held(&self) -> Held {
        match self.did() {
            Some(Did::Clicked { held, .. } | Did::Pulled { held, .. } | Did::Key { held, .. }) => held,
            _ => Held::default(),
        }
    }
    pub fn changed(&self) -> bool {
        self.changed
    }
    pub fn mark_changed(&mut self) {
        self.changed = true;
    }
    /// It was changed, and the mouse doesn't hold it any more: now is the time to write it down.
    pub fn settled(&self) -> bool {
        self.changed && !matches!(self.did(), Some(Did::Set { more: true, .. }))
    }

    pub fn hovered(&self) -> bool {
        self.ask(asks::HOVER);
        self.keep().over.is_some_and(|o| o.0 == self.id.0)
    }
    /// Where the mouse is over it, measured from its corner.
    pub fn hover_pos(&self) -> Option<Pos2> {
        self.ask(asks::HOVER | asks::MOVES);
        self.keep().over.filter(|o| o.0 == self.id.0).map(|o| o.1.into())
    }
    /// Where it was clicked, or where the mouse that drags it is.
    pub fn interact_pointer_pos(&self) -> Option<Pos2> {
        match self.did()? {
            Did::Clicked { at, .. } | Did::Pulled { at, .. } | Did::Dropped { at, .. } => Some(at.into()),
            _ => None,
        }
    }

    fn pulled(&self, wanted: &str) -> bool {
        matches!(self.did(), Some(Did::Pulled { phase, .. }) if phase == wanted || wanted.is_empty())
    }
    pub fn drag_started(&self) -> bool {
        self.pulled("start")
    }
    pub fn dragged(&self) -> bool {
        self.pulled("")
    }
    pub fn drag_stopped(&self) -> bool {
        self.pulled("end")
    }
    pub fn drag_delta(&self) -> Vec2 {
        match self.did() {
            Some(Did::Pulled { by, .. }) => by.into(),
            _ => Vec2::ZERO,
        }
    }

    pub fn has_focus(&self) -> bool {
        self.ask(asks::FOCUS);
        self.keep().focus == Some(self.id.0)
    }
    pub fn lost_focus(&self) -> bool {
        self.ask(asks::FOCUS);
        matches!(self.did(), Some(Did::Focus { on: false }))
    }
    pub fn gained_focus(&self) -> bool {
        self.ask(asks::FOCUS);
        matches!(self.did(), Some(Did::Focus { on: true }))
    }

    /// Shows this text while the mouse is over it. It may have Markdown.
    pub fn tip(self, text: impl AsRef<str>) -> Response {
        let text = text.as_ref();
        match &self.at {
            Target::Thing(_) => self.node().unwrap().tip = text.into(),
            Target::Zone(into, at) => Painter { ctx: self.ctx.clone(), at: *at, into: into[..into.len() - 1].to_vec() }.with(|l| {
                if let Shape::Zone { tip, .. } = &mut l[into[into.len() - 1]] {
                    *tip = text.into();
                }
            }),
        }
        self
    }
    /// How the pointer looks over it, as in CSS: "grab", "pointer".
    pub fn on_hover_cursor(self, name: &str) -> Response {
        match &self.at {
            Target::Thing(_) => self.node().unwrap().cursor = name.into(),
            Target::Zone(into, at) => Painter { ctx: self.ctx.clone(), at: *at, into: into[..into.len() - 1].to_vec() }.with(|l| {
                if let Shape::Zone { cursor, .. } = &mut l[into[into.len() - 1]] {
                    *cursor = name.into();
                }
            }),
        }
        self
    }

    /// Whether it is open, for what can be opened and closed. `usual`: as long as nobody has done either.
    pub(crate) fn open(&self, usual: bool) -> bool {
        self.ctx.open(self.id.0).unwrap_or(usual)
    }
    pub(crate) fn set_open(&self, on: bool) {
        self.ctx.0.borrow_mut().keep.open.insert(self.id.0, on);
    }

    /// The mouse carries this from here if it is dragged, also into other apps.
    pub fn carries(&self, load: Load) {
        if let Some(mut n) = self.node() {
            n.load = Some(load);
        }
    }
    /// What the mouse carried and let go here just now, if it is of one of these kinds.
    pub fn takes(&self, kinds: &[&str]) -> Option<Load> {
        if let Some(mut n) = self.node() {
            n.takes = kinds.iter().map(|k| k.to_string()).collect();
        }
        match self.did()? {
            Did::Dropped { load, .. } if kinds.contains(&load.kind.as_str()) => Some(load),
            _ => None,
        }
    }
}

/// How things in a view are dragged and dropped, as core apps do it.
pub trait Carry {
    fn drag(&mut self, r: &Response, load: impl FnOnce() -> Load);
    fn dropped(&self, r: &Response, kinds: &[&str]) -> Option<Load>;
}

impl Carry for crate::cx::Cx {
    fn drag(&mut self, r: &Response, load: impl FnOnce() -> Load) {
        r.carries(load());
    }
    fn dropped(&self, r: &Response, kinds: &[&str]) -> Option<Load> {
        r.takes(kinds)
    }
}

/// The middle of a part of a picture.
pub fn middle(r: Rect) -> Pos2 {
    pos2((r.min.x + r.max.x) / 2.0, (r.min.y + r.max.y) / 2.0)
}
