#![cfg_attr(windows, windows_subsystem = "windows")]
//! tiling-mechanic: one mechanic for menus, boxes and windows.
//!
//!   tiling-mechanic                a window to try it
//!   tiling-mechanic --trial        random hands, and checks after each step
//!   tiling-mechanic --time         how long it takes to work out where everything is
//!   tiling-mechanic --shots DIR    pictures: the three kinds, what shows near the mouse, and a page being built

mod file;
#[path = "../../infinite-loop/src/gpu.rs"]
mod gpu;
mod grips;
mod look;
#[cfg(test)]
mod tests;
mod tmec;
mod trial;

use egui::{Align2, FontId, Painter, Pos2, pos2, vec2};
use grips::{Grip, Hand, Handle, Mouse, handles};
use look::View;
use tmec::{Holds, Id, Kind, Op, Sizing, Surface, Target};
use umodo_layout::{Axis, Corner, Edge};

/// One surface with the hand on it.
#[derive(Clone)]
struct Desk {
    s: Surface,
    hand: Hand,
    undo: Vec<Surface>,
    mouse: (f32, f32),
    last: Option<Result<(), tmec::No>>,
    /// What the mouse is over.
    over: Option<Handle>,
}

impl Desk {
    fn new(s: Surface) -> Desk {
        Desk { s, hand: Hand::default(), undo: vec![], mouse: (-999.0, -999.0), last: None, over: None }
    }

    fn step(&mut self, m: Mouse) {
        self.mouse = (m.x, m.y);
        let before = self.hand.before_drag().cloned();
        let op = self.hand.step(&self.s, m);
        if let (Some(op @ Op::Move { .. }), Some(was)) = (&op, before) {
            // A drag always starts from how it was, so that going back gives back.
            let mut next = was.clone();
            self.last = Some(next.apply(op));
            if self.last == Some(Ok(())) {
                if self.undo.last() != Some(&was) {
                    self.undo.push(was);
                }
                self.s = next;
            }
        } else if let Some(op) = op {
            self.act(&op);
        }
        if self.hand.held.is_none() && self.hand.menu.is_none() {
            let placed = self.s.place();
            self.over = self.hand.over(&self.s, &placed, &m);
        }
    }

    fn act(&mut self, op: &Op) {
        let was = self.s.clone();
        self.last = Some(self.s.apply(op));
        if self.s != was {
            self.undo.push(was);
        }
    }
}

fn filled(kind: Kind, w: f32, h: f32, what: &[&str]) -> Surface {
    let mut s = Surface::new(kind, w, h);
    // A column with one thing in each slot.
    for (n, c) in what.iter().enumerate() {
        let slots = s.pane.values().next().unwrap().line.leaves();
        let last = *slots.last().unwrap();
        if n > 0 {
            s.apply(&Op::AddSlot { slot: last, side: Edge::Bottom }).unwrap();
        }
        let slots = s.pane.values().next().unwrap().line.leaves();
        let with = (!c.is_empty()).then(|| c.to_string());
        s.apply(&Op::Fill { slot: *slots.last().unwrap(), with }).unwrap();
    }
    s
}

fn first(s: &Surface, what: &str) -> Id {
    *s.slot.iter().find(|(_, x)| x.holds == Holds::Content(what.into())).unwrap_or_else(|| panic!("no {what}")).0
}

/// The empty slot that came last.
fn empty(s: &Surface) -> Id {
    *s.slot.iter().rev().find(|(_, x)| x.holds == Holds::Nothing).expect("an empty slot").0
}

/// The box that came last.
fn newest(s: &Surface) -> Id {
    *s.group.keys().last().unwrap()
}

fn a_menu() -> Surface {
    let mut s = filled(Kind::Menu, 230.0, 0.0, &["category", "item", "hotkey", ""]);
    let slot = first(&s, "item");
    s.apply(&trial::corner(&s, Target::Slot(slot), Corner::TopRight, 150.0, 45.0)).unwrap();
    let e = *s.slot.iter().find(|(id, x)| x.holds == Holds::Nothing && s.pane_of(**id).is_some_and(|p| matches!(s.home(p), Some(tmec::At::Inside(_))))).unwrap().0;
    s.apply(&Op::Fill { slot: e, with: Some("item".into()) }).unwrap();
    // Below the column, a pane that is a row of three.
    let group = s.groups.leaves()[0];
    s.apply(&Op::AddPane { group, side: Edge::Bottom }).unwrap();
    for with in ["automenu", "item"] {
        let e = empty(&s);
        s.apply(&Op::Fill { slot: e, with: Some(with.into()) }).unwrap();
        s.apply(&Op::AddSlot { slot: e, side: Edge::Right }).unwrap();
    }
    s
}

/// A page like the one drawn in issue #6: a box, below it a left one, two small ones on top of each other, and a right one,
/// all of them its children; and then another box.
fn a_page() -> Surface {
    let mut s = Surface::new(Kind::Page, 560.0, 0.0);
    let fill = |s: &mut Surface, with: &str| { let slot = empty(s); s.apply(&Op::Fill { slot, with: Some(with.into()) }).unwrap(); slot };
    let below = |s: &mut Surface, slot: Id| { let of = Target::Pane(s.pane_of(slot).unwrap()); s.apply(&Op::Split { of, axis: Axis::Horizontal, new_first: false, frac: 0.5 }).unwrap(); };
    let add = |s: &mut Surface, by: Id, side: Edge| { s.apply(&Op::AddBox { by, side }).unwrap(); newest(s) };
    let name = |s: &mut Surface, g: Id, title: &str| s.group.get_mut(&g).unwrap().title = title.into();
    let trip = s.groups.leaves()[0];
    name(&mut s, trip, "Trip to the coast");
    let text = fill(&mut s, "text");
    below(&mut s, text);
    for with in ["picture", "table"] {
        let slot = fill(&mut s, with);
        s.apply(&Op::AddSlot { slot, side: Edge::Right }).unwrap();
    }
    let costs = add(&mut s, trip, Edge::Bottom);
    name(&mut s, costs, "Costs");
    s.apply(&Op::Level { group: costs, deeper: true }).unwrap();
    let text = fill(&mut s, "text");
    s.apply(&Op::AddSlot { slot: text, side: Edge::Bottom }).unwrap();
    fill(&mut s, "file");
    let tides = add(&mut s, costs, Edge::Right);
    name(&mut s, tides, "Tides");
    let food = add(&mut s, tides, Edge::Right);
    name(&mut s, food, "Food");
    fill(&mut s, "text");
    fill(&mut s, "file");
    s.apply(&Op::Split { of: Target::Group(tides), axis: Axis::Horizontal, new_first: false, frac: 0.5 }).unwrap();
    let boat = newest(&s);
    name(&mut s, boat, "Boat");
    let pack = add(&mut s, food, Edge::Bottom);
    name(&mut s, pack, "Before we go");
    s.apply(&Op::Level { group: pack, deeper: false }).unwrap();
    // A pane at the left, and at the right one above a row of three slots.
    let left = fill(&mut s, "inner area");
    s.apply(&Op::AddSlot { slot: left, side: Edge::Right }).unwrap();
    let right = fill(&mut s, "picture");
    s.apply(&Op::Split { of: Target::Slot(right), axis: Axis::Horizontal, new_first: false, frac: 0.5 }).unwrap();
    for _ in 0..2 {
        let slot = empty(&s);
        s.apply(&Op::AddSlot { slot, side: Edge::Right }).unwrap();
    }
    s
}

fn a_window(kind: Kind) -> Surface {
    let mut s = Surface::new(kind, 620.0, 430.0);
    let one = empty(&s);
    s.apply(&Op::Fill { slot: one, with: Some("Contents".into()) }).unwrap();
    let app = s.groups.leaves()[0];
    s.apply(&Op::Split { of: Target::Group(app), axis: Axis::Vertical, new_first: false, frac: 0.42 }).unwrap();
    let e = empty(&s);
    s.apply(&Op::Fill { slot: e, with: Some("Canvas".into()) }).unwrap();
    s.apply(&Op::Split { of: Target::Slot(one), axis: Axis::Horizontal, new_first: false, frac: 0.45 }).unwrap();
    s
}

fn fresh(n: usize) -> Surface {
    match n {
        0 => a_menu(),
        1 => a_page(),
        _ => a_window(Kind::Window),
    }
}

// ----- the window ---------------------------------------------------------------------------------------------------------

struct App {
    desks: Vec<Desk>,
    active: usize,
    /// How far the page is scrolled down.
    scroll: f32,
    /// Where on the scroll bar's thumb the mouse has hold of it.
    thumb: Option<f32>,
    /// Where Ctrl+S saves.
    folder: std::path::PathBuf,
    /// Said at the bottom, until then.
    says: (String, f64),
}

const NAMES: [(&str, &str); 3] = [("Standard menu", "One tower of panes. It grows on all four sides"), ("Page of Stax", "Boxes with headings; in them, panes of slots. It grows down, and the boxes share its width"), ("Umodo window", "App areas, and in them inner areas. It grows on all four sides, unless it is maximized")];

const HELP: &str = "Near an edge, a mint plus adds a pane, a box or an app area beyond it. Drag a mint corner inwards to split the pane, box or app area.   Hold Ctrl for the purple corners and plus buttons, which do the same for slots and inner areas.\n\
Drag an edge to move it; right-click it (quick, without moving) to join or swap.   \u{2039} \u{203a} in a heading: the level of a box.   F and E: fit and even, for the active pane.   Delete: empties a slot.   Ctrl+Z: undo.   R: start again.   Ctrl+S, Ctrl+O: save and open all three.";

/// The room beside the boxes of a page, left and right. At the right it holds the plus button of a box, and then the
/// scroll bar.
const ROOM: (f32, f32) = (40.0, 56.0);
const BAR_AT: f32 = 16.0;
const BAR_WIDE: f32 = 8.0;

/// Where a surface is on the screen, and the part of the screen in which it shows.
struct Place {
    v: View,
    column: egui::Rect,
    area: egui::Rect,
}

/// The track of the page's scroll bar and its thumb, if the page is taller than its area.
fn scroll_bar(area: egui::Rect, tall: f32, scroll: f32) -> (egui::Rect, egui::Rect) {
    let track = egui::Rect::from_min_max(pos2(area.max.x - BAR_AT, area.min.y + 4.0), pos2(area.max.x - BAR_AT + BAR_WIDE, area.max.y - 8.0));
    let share = (area.height() / tall).min(1.0);
    let size = (track.height() * share).max(30.0).min(track.height());
    let far = if tall > area.height() { scroll / (tall - area.height()) } else { 0.0 };
    (track, egui::Rect::from_min_size(track.min + vec2(0.0, (track.height() - size) * far), vec2(BAR_WIDE, size)))
}

fn page_tall(s: &Surface) -> f32 {
    s.h + 24.0 + 44.0
}

impl App {
    fn new() -> App {
        let folder = std::env::var_os("LOCALAPPDATA").map_or(std::env::temp_dir(), std::path::PathBuf::from).join("Umodo").join("Tiling demo");
        App { folder, desks: (0..3).map(|n| Desk::new(fresh(n))).collect(), active: 1, scroll: 0.0, thumb: None, says: (String::new(), 0.0) }
    }

    fn step(&mut self, ctx: &egui::Context) {
        let win = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(win, 0.0, look::BACK);
        let (at, mut left, right, ctrl, time) = ctx.input(|i| (i.pointer.latest_pos().filter(|_| i.pointer.has_pointer()).unwrap_or(pos2(-999.0, -999.0)), i.pointer.primary_down(), i.pointer.secondary_down(), i.modifiers.ctrl, i.time));
        let places = self.places(win);
        self.turn(ctx, &places[1], at, &mut left);
        let places = self.places(win);
        let busy = self.desks[self.active].hand.held.is_some();
        if !busy {
            if let Some(n) = places.iter().position(|v| v.column.contains(at)) {
                self.active = n;
            }
        }
        self.files(ctx, time);
        for (n, Place { v, column, area }) in places.iter().enumerate() {
            head(&p, *column, n);
            let d = &mut self.desks[n];
            if n == self.active {
                // What has scrolled out of sight can't be reached.
                let (x, y) = if area.contains(at) || busy { v.back(at) } else { (-999.0, -999.0) };
                d.step(Mouse { x, y, left, right, ctrl, k: v.k, time });
                keys(ctx, d, n);
                ctx.set_cursor_icon(cursor(d));
            } else {
                d.hand = Hand::default();
            }
            let placed = d.s.place();
            let clip = p.with_clip_rect(*area);
            look::surface(&clip, *v, &d.s, &placed, d.hand.near.as_ref());
            if n == self.active {
                look::doing(&clip, *v, &d.s, &placed, &d.hand, d.mouse);
            }
            if n == 1 {
                let (track, thumb) = scroll_bar(*area, page_tall(&d.s), self.scroll);
                let hot = self.thumb.is_some() || thumb.expand(3.0).contains(at);
                p.rect_filled(track, 4.0, look::neutral(0.12));
                p.rect_filled(thumb, 4.0, look::neutral(if hot { 0.45 } else { 0.28 }));
            }
        }
        p.text(win.left_bottom() + vec2(24.0, -14.0), Align2::LEFT_BOTTOM, HELP, FontId::proportional((win.width() / 118.0).clamp(10.0, 13.5)), look::DIM);
        if time < self.says.1 {
            p.text(win.right_bottom() + vec2(-24.0, -60.0), Align2::RIGHT_BOTTOM, &self.says.0, FontId::proportional(13.5), look::MINT);
        }
    }

    /// The wheel and the scroll bar of the page.
    fn turn(&mut self, ctx: &egui::Context, page: &Place, at: Pos2, left: &mut bool) {
        let tall = page_tall(&self.desks[1].s);
        let most = (tall - page.area.height()).max(0.0);
        if page.column.contains(at) && self.desks[1].hand.held.is_none() {
            self.scroll -= ctx.input(|i| i.smooth_scroll_delta().y);
        }
        let (track, thumb) = scroll_bar(page.area, tall, self.scroll);
        if ctx.input(|i| i.pointer.primary_pressed()) && track.expand(4.0).contains(at) {
            self.thumb = Some(if thumb.contains(at) { at.y - thumb.min.y } else { thumb.height() / 2.0 });
        }
        if !*left {
            self.thumb = None;
        }
        if let Some(from) = self.thumb {
            *left = false; // this press is the scroll bar's
            self.scroll = (at.y - from - track.min.y) / (track.height() - thumb.height()).max(1.0) * most;
        }
        self.scroll = self.scroll.clamp(0.0, most);
    }

    fn files(&mut self, ctx: &egui::Context, time: f64) {
        let hit = |k: egui::Key| ctx.input(|i| i.modifiers.ctrl && i.key_pressed(k));
        let folder = &self.folder;
        let all: Vec<&Surface> = self.desks.iter().map(|d| &d.s).collect();
        let done = if hit(egui::Key::S) {
            file::save(folder, &all).map(|_| format!("Saved in {}", folder.display()))
        } else if hit(egui::Key::O) && !folder.exists() {
            Err("Nothing has been saved yet".into())
        } else if hit(egui::Key::O) {
            file::open(folder, &all).map(|read| {
                for (d, s) in self.desks.iter_mut().zip(read) {
                    let was = std::mem::replace(&mut d.s, s);
                    d.undo.push(was);
                    d.hand = Hand::default();
                }
                "Opened as it was saved".into()
            })
        } else {
            return;
        };
        self.says = (done.unwrap_or_else(|e| e), time + 4.0);
    }

    fn places(&mut self, win: egui::Rect) -> Vec<Place> {
        let mut x = win.min.x + 12.0;
        let wide = win.width() - 24.0;
        let mut out = vec![];
        for (n, share) in [0.22, 0.39, 0.39].into_iter().enumerate() {
            let column = egui::Rect::from_min_size(pos2(x, win.min.y + 12.0), vec2(wide * share - 10.0, win.height() - 80.0));
            x += wide * share;
            let s = &mut self.desks[n].s;
            let area = egui::Rect::from_min_max(column.min + vec2(0.0, 60.0), column.max);
            let v = if n == 1 {
                // The page is as wide as there is room.
                let w = (area.width() - ROOM.0 - ROOM.1).max(300.0).floor();
                if s.w != w {
                    s.set_width(w);
                }
                View { at: (area.min + vec2(ROOM.0, 24.0 - self.scroll)).round(), k: 1.0 }
            } else {
                let k = ((area.width() - 60.0) / s.w).min((area.height() - 60.0) / s.h).min(1.0);
                View { at: pos2(area.center().x - s.w * k / 2.0, area.min.y + 30.0).round(), k }
            };
            out.push(Place { v, column, area });
        }
        out
    }
}

fn cursor(d: &Desk) -> egui::CursorIcon {
    let along = |l: &tmec::Line| if l.axis == Axis::Vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
    match (&d.hand.held, &d.hand.menu, d.over.as_ref().map(|h| &h.grip)) {
        (Some(grips::Held::Line { line, .. }), ..) => along(line),
        (Some(grips::Held::Corner { .. }), ..) | (None, None, Some(Grip::Corner { .. })) => egui::CursorIcon::AllScroll,
        (None, None, Some(Grip::Line(l))) => along(l),
        _ => egui::CursorIcon::Default,
    }
}

fn head(p: &Painter, column: egui::Rect, n: usize) {
    let p = p.with_clip_rect(column.intersect(p.clip_rect()));
    p.rect_filled(column, 8.0, egui::Color32::from_rgb(15, 18, 24));
    p.text(column.min + vec2(18.0, 12.0), Align2::LEFT_TOP, NAMES[n].0, FontId::proportional(18.0), look::TEXT);
    p.text(column.min + vec2(18.0, 36.0), Align2::LEFT_TOP, NAMES[n].1, FontId::proportional(12.5), look::DIM);
}

fn keys(ctx: &egui::Context, d: &mut Desk, n: usize) {
    let hit = |k: egui::Key| ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(k));
    if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z)) {
        if let Some(s) = d.undo.pop() {
            d.s = s;
            d.hand = Hand::default();
        }
    }
    if hit(egui::Key::R) {
        *d = Desk::new(fresh(n));
    }
    let Some(near) = d.hand.near.filter(|n| d.s.slot.contains_key(&n.slot) && d.s.pane.contains_key(&n.pane)) else { return };
    if hit(egui::Key::F) {
        d.act(&Op::Size { pane: near.pane, sizing: Sizing::Fit });
    }
    if hit(egui::Key::E) {
        d.act(&Op::Size { pane: near.pane, sizing: Sizing::Even });
    }
    if hit(egui::Key::Delete) {
        d.act(&Op::Fill { slot: near.slot, with: None });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.step(ui.ctx());
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
}

// ----- a pretend mouse -----------------------------------------------------------------------------------------------------------

/// A mouse that goes somewhere and clicks, on a surface without a window.
struct Script {
    d: Desk,
    time: f64,
    ctrl: bool,
}

impl Script {
    fn new(s: Surface) -> Script {
        Script { d: Desk::new(s), time: 0.0, ctrl: false }
    }
    fn go(&mut self, x: f32, y: f32, left: bool, right: bool) {
        self.time += 0.05;
        self.d.step(Mouse { x, y, left, right, ctrl: self.ctrl, k: 1.0, time: self.time });
    }
    fn hover(&mut self, x: f32, y: f32) {
        self.go(x, y, false, false);
    }
    fn click(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        self.go(x, y, true, false);
        self.go(x, y, false, false);
    }
    #[cfg(test)]
    fn right_click(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        self.go(x, y, false, true);
        self.go(x, y, false, false);
    }
    /// The middle of a handle of the slot, or of the pane, box or app area that it is in. The mouse goes there from the
    /// middle of the slot, with Ctrl held if it is a purple one, and has to find it there.
    fn find(&mut self, slot: Id, f: impl Fn(&Grip) -> bool) -> (f32, f32) {
        let s = &self.d.s;
        let placed = s.place();
        let (pane, group) = (s.pane_of(slot), s.group_of(slot));
        let its = |g: &Grip| match g {
            Grip::SlotPlus { slot: x, .. } | Grip::Offer { slot: x, .. } | Grip::More { slot: x } | Grip::Corner { of: Target::Slot(x), .. } => *x == slot,
            Grip::PanePlus { group: x, .. } | Grip::AreaPlus { group: x, .. } | Grip::BoxPlus { by: x, .. } | Grip::Level { group: x, .. } | Grip::Corner { of: Target::Group(x), .. } => Some(*x) == group,
            Grip::Corner { of: Target::Pane(x), .. } => Some(*x) == pane,
            Grip::AppPlus { .. } => true,
            Grip::Line(_) => false,
        };
        let h = handles(s, &placed, None).into_iter().find(|h| its(&h.grip) && f(&h.grip)).expect("that handle");
        let (x, y) = placed.slot(slot).center();
        self.ctrl = h.grip.purple() == Some(true);
        self.hover(x, y + 1.0);
        let (x, y) = h.rect.center();
        self.hover(x, y);
        assert_eq!(self.d.over.as_ref().map(|o| &o.grip), Some(&h.grip), "it doesn't show where it is");
        (x, y)
    }
    fn press(&mut self, slot: Id, f: impl Fn(&Grip) -> bool) {
        let (x, y) = self.find(slot, f);
        self.click(x, y);
    }
    fn slot_in(&self, of: Target) -> Id {
        let s = &self.d.s;
        *s.slot.iter().find(|(id, x)| !matches!(x.holds, Holds::Panes(_)) && match of {
            Target::Slot(slot) => **id == slot,
            Target::Pane(p) => s.pane_of(**id) == Some(p),
            Target::Group(g) => s.group_of(**id) == Some(g),
        }).expect("a slot in it").0
    }
    /// Drags a corner to a point given in shares of what it belongs to, and holds it there.
    fn pull(&mut self, of: Target, corner: Corner, to: (f32, f32)) -> (f32, f32) {
        let (x, y) = self.find(self.slot_in(of), |g| *g == Grip::Corner { of, corner });
        let r = of.rect(&self.d.s.place());
        self.go(x, y, true, false);
        let to = (r.x + r.w * to.0, r.y + r.h * to.1);
        self.go((x + to.0) / 2.0, (y + to.1) / 2.0, true, false);
        self.go(to.0, to.1, true, false);
        to
    }
    fn drop(&mut self) {
        let (x, y) = self.d.mouse;
        self.hover(x, y);
    }
}

/// The arrangement drawn in issue #6, with the mouse alone: a box, and below it a left one, two small ones on top
/// of each other, and a right one, all of them its children. `keep` sees each step before it is done.
fn build(q: &mut Script, mut keep: impl FnMut(&Script, &str)) {
    let slot = empty(&q.d.s);
    q.press(slot, |g| matches!(g, Grip::Offer { with: "picture", .. }));
    q.find(slot, |g| matches!(g, Grip::BoxPlus { side: Edge::Bottom, .. }));
    keep(q, "1. Near the lower edge of a box, a plus adds another one");
    q.press(slot, |g| matches!(g, Grip::BoxPlus { side: Edge::Bottom, .. }));
    let left = empty(&q.d.s);
    q.find(left, |g| matches!(g, Grip::Level { deeper: true, .. }));
    keep(q, "2. In its heading: under the box before it");
    q.press(left, |g| matches!(g, Grip::Level { deeper: true, .. }));
    q.find(left, |g| matches!(g, Grip::BoxPlus { side: Edge::Right, .. }));
    keep(q, "3. Near its right edge, a plus adds one beside it");
    q.press(left, |g| matches!(g, Grip::BoxPlus { side: Edge::Right, .. }));
    let middle = empty(&q.d.s);
    q.press(middle, |g| matches!(g, Grip::BoxPlus { side: Edge::Right, .. }));
    let of = Target::Group(q.d.s.group_of(middle).unwrap());
    q.pull(of, Corner::BottomRight, (0.12, 0.55));
    keep(q, "4. The middle one is split by a mint corner");
    q.drop();
    let line = |q: &Script, n: usize| q.d.s.place().lines.iter().filter(|l| l.at == tmec::At::Groups && l.axis == Axis::Vertical).nth(n).expect("an edge between boxes").rect.center();
    for (n, by) in [(0, 60.0), (1, -40.0)] {
        let (x, y) = line(q, n);
        q.hover(x, y);
        q.go(x, y, true, false);
        q.go(x + by, y, true, false);
        if n == 1 {
            keep(q, "5. The edges between boxes can be dragged");
        }
        q.go(x + by, y, false, false);
    }
    let last = empty(&q.d.s);
    let (x, y) = q.d.s.place().slot(last).center();
    q.hover(x, y + 20.0);
    keep(q, "6. Number, order and level are in the headings");
}

// ----- pictures ------------------------------------------------------------------------------------------------------------------

struct Sheet {
    gpu: gpu::Gpu,
    size: [u32; 2],
}

impl Sheet {
    fn new(size: [u32; 2]) -> Sheet {
        Sheet { gpu: gpu::Gpu::new(size, 1), size }
    }
    fn save(&mut self, path: &std::path::Path, f: impl Fn(&Painter)) {
        let ctx = egui::Context::default();
        let raw = |time: f64| egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(self.size[0] as f32, self.size[1] as f32))), time: Some(time), ..Default::default() };
        let mut gpu_ready = None;
        for n in 0..3 {
            let out = ctx.run_ui(raw(n as f64), |ui| f(&ui.ctx().layer_painter(egui::LayerId::background())));
            self.gpu.draw(vec![gpu::Layer { who: 0, ctx: &ctx, out, scale: 1.0, at: [0.0; 2] }], wgpu::Color::BLACK);
            gpu_ready = Some(());
        }
        gpu_ready.unwrap();
        let file = std::io::BufWriter::new(std::fs::File::create(path).expect("a file"));
        let mut e = png::Encoder::new(file, self.size[0], self.size[1]);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&self.gpu.read()).unwrap();
    }
}

fn draw(p: &Painter, v: View, d: &Desk, arrow: bool) {
    let placed = d.s.place();
    look::surface(p, v, &d.s, &placed, d.hand.near.as_ref());
    look::doing(p, v, &d.s, &placed, &d.hand, d.mouse);
    if arrow {
        look::arrow(p, v.at + vec2(d.mouse.0, d.mouse.1) * v.k);
    }
}

/// Each picture of a row in a panel of its own, with a line about it.
fn panels(sheet: &mut Sheet, path: &std::path::Path, across: usize, size: egui::Vec2, all: &[(String, Desk, egui::Vec2)]) {
    sheet.save(path, |p| {
        p.rect_filled(p.clip_rect(), 0.0, look::BACK);
        for (n, (name, d, at)) in all.iter().enumerate() {
            let corner = pos2(12.0 + (n % across) as f32 * (size.x + 10.0), 12.0 + (n / across) as f32 * (size.y + 10.0));
            let r = egui::Rect::from_min_size(corner, size);
            p.rect_filled(r, 8.0, egui::Color32::from_rgb(15, 18, 24));
            p.text(corner + vec2(18.0, 13.0), Align2::LEFT_TOP, name, FontId::proportional(16.0), look::TEXT);
            let clip = p.with_clip_rect(egui::Rect::from_min_max(corner + vec2(0.0, 40.0), r.max));
            draw(&clip, View { at: corner + *at, k: 1.0 }, d, true);
        }
    });
}

fn shots(dir: &str) {
    let dir = std::path::Path::new(dir);
    std::fs::create_dir_all(dir).expect("a folder");
    // The three kinds, with the mouse on one slot of each.
    let mut menu = Script::new(a_menu());
    let e = empty(&menu.d.s);
    let (x, y) = menu.d.s.place().slot(e).center();
    menu.hover(x, y + 12.0);
    let mut page = Script::new(a_page());
    let e = empty(&page.d.s);
    let r = page.d.s.place().slot(e);
    page.hover(r.x + 8.0, r.y + r.h * 0.5);
    let mut w = Script::new(a_window(Kind::Window));
    let app = *w.d.s.group.keys().last().unwrap();
    w.pull(Target::Group(app), Corner::TopRight, (0.3, 0.2));
    let mut sheet = Sheet::new([1640, 980]);
    sheet.save(&dir.join("kinds.png"), |p| {
        p.rect_filled(p.clip_rect(), 0.0, look::BACK);
        for (n, (d, x, wide)) in [(&menu.d, 12.0, 316.0), (&page.d, 338.0, 660.0), (&w.d, 1008.0, 620.0)].into_iter().enumerate() {
            let column = egui::Rect::from_min_size(pos2(x, 12.0), vec2(wide, 956.0));
            head(p, column, n);
            let k = ((wide - 60.0) / d.s.w).min(1.0);
            draw(p, View { at: pos2(column.center().x - d.s.w * k / 2.0, 100.0).round(), k }, d, true);
        }
    });

    // What shows near the mouse.
    let mut near: Vec<(String, Desk, egui::Vec2)> = vec![];
    let costs = |s: &Surface| s.groups.leaves()[1];
    let text = |q: &Script| { let s = &q.d.s; *s.slot.keys().find(|id| s.group_of(**id) == Some(costs(s)) && s.slot[*id].holds == Holds::Content("text".into())).unwrap() };
    let mut q = Script::new(a_page());
    let r = q.d.s.place().slot(first(&q.d.s, "picture"));
    let up = vec2(40.0, 60.0) - vec2(0.0, r.y - 60.0);
    q.hover(r.x + 5.0, r.y + r.h * 0.4);
    near.push(("At an edge: purple for the slot, mint for its pane".into(), q.d.clone(), up));
    let r = q.d.s.place().slot(first(&q.d.s, "table"));
    q.ctrl = true;
    q.hover(r.x + r.w * 0.5, r.bottom() - 30.0);
    near.push(("With Ctrl: the plus buttons of the pane's slots".into(), q.d.clone(), up));
    let mut q = Script::new(a_page());
    let t = text(&q);
    let at = |s: &Surface| vec2(40.0, 60.0) - vec2(0.0, s.place().group(costs(s)).y - 30.0);
    q.find(t, |g| matches!(g, Grip::BoxPlus { side: Edge::Left, .. }));
    near.push(("Near the left edge of a box".into(), q.d.clone(), at(&q.d.s)));
    let of = Target::Group(costs(&q.d.s));
    q.pull(of, Corner::BottomRight, (0.5, 0.86));
    near.push(("A mint corner splits the box".into(), q.d.clone(), at(&q.d.s)));
    let mut q = Script::new(a_page());
    q.pull(Target::Slot(t), Corner::TopRight, (0.4, 0.75));
    near.push(("With Ctrl, a purple corner splits the slot".into(), q.d.clone(), at(&q.d.s)));
    let mut q = Script::new(a_page());
    q.find(t, |g| matches!(g, Grip::Level { .. }));
    near.push(("The level of a box, in its heading".into(), q.d.clone(), at(&q.d.s)));
    panels(&mut Sheet::new([1846, 744]), &dir.join("near.png"), 3, vec2(604.0, 355.0), &near);

    // A page, step by step.
    let mut steps: Vec<(String, Desk, egui::Vec2)> = vec![];
    let mut q = Script::new(Surface::new(Kind::Page, 540.0, 0.0));
    let title = q.d.s.groups.leaves()[0];
    q.d.s.group.get_mut(&title).unwrap().title = "Trip to the coast".into();
    build(&mut q, |q, name| steps.push((name.into(), q.d.clone(), vec2(34.0, 54.0))));
    panels(&mut Sheet::new([1846, 1344]), &dir.join("steps.png"), 3, vec2(604.0, 655.0), &steps);
    let lines = |s: &Surface| file::write_lines(s).iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n");
    std::fs::write(dir.join("files.txt"), format!("menu\n{}\n\nwindow\n{}\n\npage\n{}\n\nsteps\n{}\n", file::write(&menu.d.s), file::write(&w.d.s), lines(&page.d.s), lines(&q.d.s))).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--trial"] => std::process::exit(if trial::all(20_000, 6) { 0 } else { 1 }),
        ["--time"] => trial::time(),
        ["--shots", dir] => shots(dir),
        _ => {
            let viewport = egui::ViewportBuilder::default().with_title("One tiling mechanic").with_inner_size([1500.0, 860.0]).with_active(!args.iter().any(|a| a == "--no-focus"));
            let options = eframe::NativeOptions { viewport, ..Default::default() };
            eframe::run_native("One tiling mechanic", options, Box::new(|_| Ok(Box::new(App::new())))).expect("a window");
        }
    }
}
