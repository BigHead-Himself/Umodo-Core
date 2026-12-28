#![cfg_attr(windows, windows_subsystem = "windows")]
//! tiling-mechanic: one mechanic for menus, boxes and windows.
//!
//!   tiling-mechanic                a window to try it
//!   tiling-mechanic --trial        random hands, and checks after each step
//!   tiling-mechanic --trial STEPS FROM TO    the same with fewer steps, or with other seeds
//!   tiling-mechanic --time         how long it takes to work out where everything is
//!   tiling-mechanic --shots DIR    pictures: the three kinds, what the bullets do, and a page being built

mod file;
#[path = "../../infinite-loop/src/gpu.rs"]
mod gpu;
mod grips;
#[cfg(windows)]
mod hook;
mod look;
#[cfg(test)]
mod tests;
mod tmec;
mod trial;

use egui::{Align2, FontId, Painter, Pos2, pos2, vec2};
use grips::{Focus, Grip, Hand, Handle, Held, Key, Mouse, Scope, Tap};
use look::View;
use tmec::{Holds, Id, Kind, Op, Sizing, Surface, Target};
use umodo_layout::{Axis, Edge};

/// One surface with the hand on it.
#[derive(Clone)]
struct Desk {
    s: Surface,
    hand: Hand,
    undo: Vec<Surface>,
    mouse: (f32, f32),
    ctrl: bool,
    last: Option<Result<(), tmec::No>>,
    /// What the mouse is over.
    over: Option<Handle>,
    /// Where its upper left corner is in its panel, and how large it shows, since a border was dragged. Before that it is
    /// in the middle.
    pin: Option<(egui::Vec2, f32)>,
}

impl Desk {
    fn new(s: Surface) -> Desk {
        Desk { s, hand: Hand::default(), undo: vec![], mouse: (-999.0, -999.0), ctrl: false, last: None, over: None, pin: None }
    }

    fn step(&mut self, m: Mouse) {
        (self.mouse, self.ctrl) = ((m.x, m.y), m.ctrl);
        let before = self.hand.before_drag().cloned();
        let op = self.hand.step(&self.s, m);
        if let (Some(op @ (Op::Move { .. } | Op::Resize { .. })), Some(was)) = (&op, before) {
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

    /// Ctrl+C and Ctrl+X: the slot that the mouse is on, the pane at whose edge it is, or the box on whose heading.
    fn copy(&mut self, cut: bool, k: f32) {
        if self.hand.held.is_some() {
            return;
        }
        if let Some(of) = Hand::pointed(&self.s, &self.s.place(), self.mouse.0, self.mouse.1, k).filter(|of| self.s.can_take(*of)) {
            self.hand.menu = None;
            if let Some(op) = self.hand.copy(&self.s, of, cut) {
                self.act(&op);
            }
        }
    }

    /// Ctrl+V: what was copied goes where the mouse is, on its own level, whether or not something is there. Gives why it
    /// doesn't, if it doesn't.
    fn paste(&mut self, k: f32) -> Option<&'static str> {
        let clip = self.hand.clip.clone()?;
        let on = Hand::under(&self.s, &self.s.place(), self.mouse.0, self.mouse.1, k).filter(|_| self.hand.held.is_none() && self.s.kind.rules().lines)?;
        let into = grips::same_level(&on, &clip);
        self.hand.menu = None;
        if let Some(why) = grips::refuses(&self.s, into, &clip) {
            return Some(why);
        }
        self.act(&Op::Paste { into, clip });
        self.hand.bullets = false;
        None
    }

    fn maximize(&mut self, w: f32, h: f32) {
        self.undo.push(self.s.clone());
        self.s.maximize(w, h);
        self.hand = self.hand.free();
    }
}

#[cfg(test)]
fn filled(kind: Kind, w: f32, h: f32, what: &[&str]) -> Surface {
    let mut s = Surface::new(kind, w, h);
    // A column with one thing in each slot.
    for (n, c) in what.iter().enumerate() {
        let slots = s.pane.values().next().unwrap().line.leaves();
        let last = *slots.last().unwrap();
        if n > 0 {
            s.apply(&Op::Add { by: Target::Slot(last), side: Edge::Bottom }).unwrap();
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

/// Something divided on one side, in the middle.
fn split(s: &mut Surface, of: Target, side: Edge) {
    let op = s.cut(&s.place(), of, side, None).expect("room for two").0;
    s.apply(&op).unwrap();
}

fn fill(s: &mut Surface, with: &str) -> Id {
    let slot = empty(s);
    s.apply(&Op::Fill { slot, with: Some(with.into()) }).unwrap();
    slot
}

fn pane(s: &Surface, slot: Id) -> Target {
    Target::Pane(s.pane_of(slot).unwrap())
}

/// Five panes: a category; two items beside each other; a hotkey and an empty slot in a column; and a row of three.
fn a_menu() -> Surface {
    let mut s = Surface::new(Kind::Menu, 230.0, 0.0);
    let add = |s: &mut Surface, by: Target, side: Edge| s.apply(&Op::Add { by, side }).unwrap();
    let category = fill(&mut s, "category");
    let of = pane(&s, category);
    // What an item is called in the picture goes by its number: these are "Rotate", "Copy link" and "Take a note".
    s.set_next(7);
    add(&mut s, of, Edge::Bottom);
    let item = fill(&mut s, "item");
    let of = pane(&s, item);
    s.set_next(10);
    add(&mut s, of, Edge::Bottom);
    s.set_next(14);
    split(&mut s, of, Edge::Right);
    fill(&mut s, "item");
    let hotkey = fill(&mut s, "hotkey");
    let of = pane(&s, hotkey);
    add(&mut s, of, Edge::Bottom);
    s.set_next(22); // "Send to"
    for with in ["automenu", "item"] {
        let slot = fill(&mut s, with);
        add(&mut s, Target::Slot(slot), Edge::Right);
    }
    add(&mut s, Target::Slot(hotkey), Edge::Bottom);
    s
}

/// A page like the one drawn in issue #6: a box, below it a left one, two small ones on top of each other, and a right one,
/// all of them its children; and then another box.
fn a_page() -> Surface {
    let mut s = Surface::new(Kind::Page, 560.0, 0.0);
    let below = |s: &mut Surface, slot: Id| { let by = pane(s, slot); s.apply(&Op::Add { by, side: Edge::Bottom }).unwrap(); };
    let slot = |s: &mut Surface, by: Id, side: Edge| s.apply(&Op::Add { by: Target::Slot(by), side }).unwrap();
    let add = |s: &mut Surface, by: Id, side: Edge| { s.apply(&Op::Add { by: Target::Group(by), side }).unwrap(); newest(s) };
    let name = |s: &mut Surface, g: Id, title: &str| s.group.get_mut(&g).unwrap().title = title.into();
    let trip = s.groups.leaves()[0];
    name(&mut s, trip, "Trip to the coast");
    // Below the text a pane with a picture and a table, and two empty ones on top of each other.
    let text = fill(&mut s, "text");
    below(&mut s, text);
    let picture = fill(&mut s, "picture");
    slot(&mut s, picture, Edge::Right);
    slot(&mut s, picture, Edge::Right);
    let third = s.pane[&s.pane_of(picture).unwrap()].line.leaves()[2];
    s.apply(&Op::Fill { slot: s.pane[&s.pane_of(picture).unwrap()].line.leaves()[1], with: Some("table".into()) }).unwrap();
    split(&mut s, Target::Slot(third), Edge::Bottom);
    let costs = add(&mut s, trip, Edge::Bottom);
    name(&mut s, costs, "Costs");
    s.apply(&Op::Level { group: costs, deeper: true }).unwrap();
    let text = fill(&mut s, "text");
    slot(&mut s, text, Edge::Bottom);
    fill(&mut s, "file");
    // In its row, not along the page. The next one comes between the two, and all three are as wide.
    let food = add(&mut s, costs, Edge::Right);
    name(&mut s, food, "Food");
    fill(&mut s, "text");
    let tides = add(&mut s, costs, Edge::Right);
    name(&mut s, tides, "Tides");
    fill(&mut s, "file");
    split(&mut s, Target::Group(tides), Edge::Bottom);
    let boat = newest(&s);
    name(&mut s, boat, "Boat");
    let pack = add(&mut s, food, Edge::Bottom);
    name(&mut s, pack, "Before we go");
    s.apply(&Op::Level { group: pack, deeper: false }).unwrap();
    // A pane at the left, and at the right a row with a picture above a row of three slots.
    let left = fill(&mut s, "inner area");
    let of = pane(&s, left);
    split(&mut s, of, Edge::Right);
    let right = fill(&mut s, "picture");
    let of = pane(&s, right);
    split(&mut s, of, Edge::Bottom);
    let row = empty(&s);
    slot(&mut s, row, Edge::Right);
    slot(&mut s, row, Edge::Right);
    slot(&mut s, right, Edge::Right);
    s
}

fn a_window(kind: Kind) -> Surface {
    let mut s = Surface::new(kind, 620.0, 430.0);
    let one = fill(&mut s, "Contents");
    let app = s.groups.leaves()[0];
    s.apply(&Op::Split { of: Target::Group(app), side: Edge::Right, new: 258.0 }).unwrap();
    fill(&mut s, "Canvas");
    s.apply(&Op::Split { of: Target::Slot(one), side: Edge::Bottom, new: 180.0 }).unwrap();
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
    /// Whether the plus bullets show on the active surface, and whose. A tap on Shift turns them on and off.
    bullets: bool,
    scope: Scope,
    tap: Tap,
    /// Where Ctrl+S saves.
    folder: std::path::PathBuf,
    /// Said at the bottom, until then.
    says: (String, f64),
    /// What was copied last.
    clip: Option<std::sync::Arc<tmec::Clip>>,
    /// Whether vkc0 is held, if there is a hook that sees it before any other program. Otherwise the window looks itself.
    vkc0: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

const NAMES: [(&str, &str); 3] = [("Standard menu", "One tower of panes. It grows on all four sides"), ("Page of Stax", "Boxes with headings; in them, panes of slots. It grows down, and the boxes share its width"), ("Umodo window", "App areas, and in them inner areas. It grows on all four sides, unless it is maximized")];

const HELP: &str = "Tap Shift (quickly) for tiling mode, which shows the plus bullets. Blue: the box. Mint: the pane or app area. Purple: the slot or inner area under the mouse. Circles: one more in the same row or column.   B: mint for all panes.\n\
Click to add one more on that side: with + nothing gets smaller, with ÷ what is there makes room. It goes along the longest edge there is, or with the key left of 1 held only along that side.   Drag inwards to split there, or in the middle while Ctrl is held.   M: maximize the window.\n\
Right-click in tiling mode, in the menu or on the page: copy, cut, paste or replace a slot, pane or box.   Ctrl+C, Ctrl+X: the slot under the mouse, the pane at any edge of a slot, the box at its heading.   Ctrl+V: there, also over what is there.\n\
Drag an edge or an outer border to size it; right-click an edge (quickly, without moving) to split, join or swap.   \u{2039} \u{203a} in a heading: level of a box.   F, E: fit, even.   Delete: empty a slot, not in tiling mode.   Ctrl+Z: undo.   R: start again.   Ctrl+S, Ctrl+O: save, open.";

/// The room beside the boxes of a page, left and right. At the right it holds the bullets of a box, and then the scroll
/// bar.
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
        App { folder, desks: (0..3).map(|n| Desk::new(fresh(n))).collect(), active: 1, bullets: false, scope: Scope::Pane, tap: Tap::default(), scroll: 0.0, thumb: None, says: (String::new(), 0.0), clip: None, vkc0: None }
    }

    fn step(&mut self, ctx: &egui::Context) {
        let win = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(win, 0.0, look::BACK);
        let (at, mut left, right, ctrl, time) = ctx.input(|i| (i.pointer.latest_pos().filter(|_| i.pointer.has_pointer()).unwrap_or(pos2(-999.0, -999.0)), i.pointer.primary_down(), i.pointer.secondary_down(), i.modifiers.ctrl, i.time));
        let vkc0 = match &self.vkc0 {
            Some(held) => held.load(std::sync::atomic::Ordering::Relaxed),
            None => ctx.input(|i| i.key_down(egui::Key::Backtick)),
        };
        let places = self.places(win);
        self.turn(ctx, &places[1], at, &mut left);
        let places = self.places(win);
        let busy = self.desks[self.active].hand.held.is_some();
        if !busy {
            if let Some(n) = places.iter().position(|v| v.column.contains(at)) {
                self.active = n;
            }
        }
        if self.tapped(ctx, time) {
            self.bullets = !self.bullets;
            self.desks[self.active].hand.menu = None;
        }
        self.files(ctx, time);
        self.maximize(ctx, &places[2], at);
        let places = self.places(win);
        for (n, Place { v, column, area }) in places.iter().enumerate() {
            head(&p, *column, n);
            let d = &mut self.desks[n];
            if n == 2 {
                button(&p, *column, at, d.s.kind);
            }
            (d.hand.bullets, d.hand.scope, d.hand.clip) = (self.bullets && n == self.active, self.scope, self.clip.clone());
            let corner = v.back(area.min);
            d.hand.room = Some(umodo_layout::Rect::new(corner.0, corner.1, area.width() / v.k, area.height() / v.k));
            let mut v = *v;
            if n == self.active {
                // What has scrolled out of sight can't be reached. A border stays in the panel.
                let at = if matches!(d.hand.held, Some(Held::Border { .. })) && n != 1 { at.clamp(area.min + vec2(8.0, 8.0), area.max - vec2(8.0, 8.0)) } else { at };
                let (x, y) = if area.contains(at) || busy { v.back(at) } else { (-999.0, -999.0) };
                let shift = d.hand.shift(&d.s);
                d.step(Mouse { x, y, left, right, ctrl, vkc0, k: v.k, time });
                keys(ctx, d, n);
                if let Some(why) = clipboard(ctx, d, v.k) {
                    self.says = (why.into(), time + 4.0);
                }
                let new = d.hand.clip.as_ref().filter(|c| self.clip.as_ref().is_none_or(|was| !std::sync::Arc::ptr_eq(was, c)));
                if let Some(clip) = new {
                    let says = format!("{} {}", grips::word(clip.of), if clip.cut { "cut" } else { "copied" });
                    // Without a text there, the window doesn't hear of Ctrl+V. It is a clipboard of its own, not the system's.
                    ctx.copy_text(format!("{} of the tiling demo", grips::word(clip.of)));
                    self.says = (says, time + 4.0);
                    self.clip = Some(clip.clone());
                }
                // After something is done with a bullet, they are gone.
                self.bullets = d.hand.bullets;
                ctx.set_cursor_icon(cursor(d));
                if matches!(d.hand.held, Some(Held::Border { .. })) {
                    if n != 1 {
                        d.pin = Some((v.at - area.min, v.k));
                    }
                    let (x, y) = d.hand.shift(&d.s);
                    v.at += vec2(x, y) * v.k;
                } else if shift != (0.0, 0.0) {
                    // Let go: it stays where it is.
                    let by = vec2(shift.0, shift.1) * v.k;
                    v.at += by;
                    d.pin = d.pin.map(|(at, k)| (at + by, k));
                }
            } else {
                d.hand = d.hand.free();
            }
            let placed = d.s.place();
            let clip = p.with_clip_rect(*area);
            look::surface(&clip, v, &d.s, &placed, d.hand.near.as_ref(), d.hand.active());
            if n == self.active {
                look::doing(&clip, v, &d.s, &placed, &d.hand, d.mouse, d.ctrl);
            }
            if n == 1 {
                let (track, thumb) = scroll_bar(*area, page_tall(&d.s), self.scroll);
                let hot = self.thumb.is_some() || thumb.expand(3.0).contains(at);
                p.rect_filled(track, 4.0, look::neutral(0.12));
                p.rect_filled(thumb, 4.0, look::neutral(if hot { 0.45 } else { 0.28 }));
            }
        }
        p.text(win.left_bottom() + vec2(24.0, -14.0), Align2::LEFT_BOTTOM, HELP, FontId::proportional((win.width() / 126.0).clamp(9.5, 13.0)), look::DIM);
        if time < self.says.1 {
            p.text(win.right_bottom() + vec2(-24.0, -88.0), Align2::RIGHT_BOTTOM, &self.says.0, FontId::proportional(13.5), look::MINT);
        }
    }

    /// Whether Shift was tapped since the last picture.
    fn tapped(&mut self, ctx: &egui::Context, time: f64) -> bool {
        let (events, down) = ctx.input(|i| (i.events.clone(), i.pointer.any_down()));
        let mut done = false;
        for e in events {
            let key = match e {
                egui::Event::ModifiersChanged(m) if m.ctrl || m.alt || m.command || m.mac_cmd || down => Key::Other,
                egui::Event::ModifiersChanged(m) => if m.shift { Key::Down } else { Key::Up },
                egui::Event::Key { key: egui::Key::ShiftLeft | egui::Key::ShiftRight, .. } => continue,
                egui::Event::Key { pressed: true, .. } | egui::Event::PointerButton { pressed: true, .. } | egui::Event::MouseWheel { .. } | egui::Event::Text(_) | egui::Event::WindowFocused(_) => Key::Other,
                _ => continue,
            };
            done ^= self.tap.step(key, time);
        }
        done
    }

    /// The button in the heading of the window, and its key. Maximized, it takes all of its panel.
    fn maximize(&mut self, ctx: &egui::Context, place: &Place, at: Pos2) {
        let clicked = ctx.input(|i| i.pointer.primary_pressed()) && button_rect(place.column).contains(at);
        if clicked || ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(egui::Key::M)) {
            let size = place.area.size().floor();
            self.desks[2].maximize(size.x, size.y);
        }
        if ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(egui::Key::B)) {
            self.scope = if self.scope == Scope::Pane { Scope::Box } else { Scope::Pane };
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
        // While an edge is dragged, the page doesn't move away from under the mouse.
        if self.desks[1].hand.held.is_none() {
            self.scroll = self.scroll.clamp(0.0, most);
        }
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
                    d.hand = d.hand.free();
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
            let column = egui::Rect::from_min_size(pos2(x, win.min.y + 12.0), vec2(wide * share - 10.0, win.height() - 100.0));
            x += wide * share;
            let pin = self.desks[n].pin.filter(|_| n != 1);
            let held = matches!(self.desks[n].hand.held, Some(Held::Border { .. }));
            let s = &mut self.desks[n].s;
            let area = egui::Rect::from_min_max(column.min + vec2(0.0, 60.0), column.max);
            let v = if n == 1 {
                // The page is as wide as there is room.
                let w = (area.width() - ROOM.0 - ROOM.1).max(300.0).floor();
                if s.w != w {
                    let h = s.h;
                    s.set_size(w, h);
                }
                View { at: (area.min + vec2(ROOM.0, 24.0 - self.scroll)).round(), k: 1.0 }
            } else if s.kind == Kind::FullWindow {
                let size = area.size().floor();
                if [s.w, s.h] != [size.x, size.y] {
                    s.set_size(size.x, size.y);
                }
                View { at: area.min.round(), k: 1.0 }
            } else if let Some((at, k)) = pin.filter(|(at, k)| held || area.expand(1.0).contains_rect(egui::Rect::from_min_size(area.min + *at, vec2(s.w, s.h) * *k))) {
                // Where it was put by dragging a border, as long as it fits there.
                View { at: (area.min + at).round(), k }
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
    let along = |axis: Axis| if axis == Axis::Vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
    let around = |x: Option<Edge>, y: Option<Edge>| match (x, y) {
        (Some(x), Some(y)) if x.comes_first() == y.comes_first() => egui::CursorIcon::ResizeNwSe,
        (Some(_), Some(_)) => egui::CursorIcon::ResizeNeSw,
        (Some(_), None) => egui::CursorIcon::ResizeHorizontal,
        _ => egui::CursorIcon::ResizeVertical,
    };
    match (&d.hand.held, &d.hand.menu, d.over.as_ref().map(|h| &h.grip)) {
        (Some(Held::Line { line, .. }), ..) => along(line.axis),
        (Some(Held::Border { sides: (x, y), .. }), ..) => around(*x, *y),
        (None, None, Some(Grip::Border { x, y })) => around(*x, *y),
        (Some(Held::Bullet { side, moved: true, .. }), ..) => along(side.split_axis()),
        (Some(Held::Bullet { .. }), ..) | (None, None, Some(Grip::Bullet { .. })) => egui::CursorIcon::PointingHand,
        (None, None, Some(Grip::Line(l))) => along(l.axis),
        _ => egui::CursorIcon::Default,
    }
}

fn button_rect(column: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(pos2(column.max.x - 102.0, column.min.y + 11.0), vec2(90.0, 23.0))
}

fn button(p: &Painter, column: egui::Rect, at: Pos2, kind: Kind) {
    let r = button_rect(column);
    p.rect_filled(r, 4.0, look::neutral(if r.contains(at) { 0.34 } else { 0.2 }));
    p.text(r.center(), Align2::CENTER_CENTER, if kind == Kind::FullWindow { "Restore" } else { "Maximize" }, FontId::proportional(12.5), look::TEXT);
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
            d.hand = d.hand.free();
        }
    }
    if hit(egui::Key::R) {
        *d = Desk { hand: d.hand.free(), ..Desk::new(fresh(n)) };
    }
    let Some(near) = d.hand.near.map(|n| n.on).filter(|n| d.s.has(Target::Slot(n.slot)) && d.s.has(Target::Pane(n.pane))) else { return };
    if hit(egui::Key::F) {
        d.act(&Op::Size { pane: near.pane, sizing: Sizing::Fit });
    }
    if hit(egui::Key::E) {
        d.act(&Op::Size { pane: near.pane, sizing: Sizing::Even });
    }
    // That is about what is in the slot, and tiling mode is only about slots, panes and boxes.
    if hit(egui::Key::Delete) && !d.hand.bullets {
        d.act(&Op::Fill { slot: near.slot, with: None });
    }
}

/// Ctrl+C, Ctrl+X and Ctrl+V, which come as events of their own and not as keys. Gives why something can't be pasted.
fn clipboard(ctx: &egui::Context, d: &mut Desk, k: f32) -> Option<&'static str> {
    let mut why = None;
    for e in ctx.input(|i| i.events.clone()) {
        match e {
            egui::Event::Copy => d.copy(false, k),
            egui::Event::Cut => d.copy(true, k),
            egui::Event::Paste(_) | egui::Event::PasteImage(_) => why = d.paste(k),
            _ => {}
        }
    }
    why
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
    vkc0: bool,
}

impl Script {
    fn new(s: Surface) -> Script {
        Script { d: Desk::new(s), time: 0.0, ctrl: false, vkc0: false }
    }
    fn go(&mut self, x: f32, y: f32, left: bool, right: bool) {
        self.time += 0.05;
        self.d.step(Mouse { x, y, left, right, ctrl: self.ctrl, vkc0: self.vkc0, k: 1.0, time: self.time });
    }
    fn hover(&mut self, x: f32, y: f32) {
        self.go(x, y, false, false);
    }
    fn click(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        self.go(x, y, true, false);
        self.go(x, y, false, false);
    }
    /// Tapped Shift, with the mouse on a slot, at a point given in shares of it.
    fn show(&mut self, slot: Id, to: (f32, f32)) {
        self.d.hand.bullets = true;
        let r = self.d.s.place().slot(slot);
        self.hover(r.x + r.w * to.0, r.y + r.h * to.1);
    }
    #[cfg(test)]
    fn right_click(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        self.go(x, y, false, true);
        self.go(x, y, false, false);
    }
    /// The middle of a handle of the slot, or of the pane, box or app area that it is in. The mouse goes there from the
    /// middle of the slot, with the bullets on if it is one, and has to find it there.
    fn find(&mut self, slot: Id, f: impl Fn(&Grip) -> bool) -> (f32, f32) {
        let s = &self.d.s;
        let on = Focus::on(s, slot).unwrap();
        let its = |g: &Grip| match g {
            Grip::Bullet { of, .. } => [Target::Slot(slot), Target::Pane(on.pane), Target::Group(on.group)].contains(of),
            Grip::Offer { slot: x, .. } | Grip::More { slot: x } => *x == slot,
            Grip::Level { group, .. } => *group == on.group,
            Grip::Line(_) | Grip::Border { .. } => false,
        };
        let placed = s.place();
        let mut all = grips::bullets(s, &placed, &on, self.d.hand.scope, self.vkc0, 1.0);
        all.extend(grips::handles(s, &placed, None));
        let h = all.into_iter().find(|h| its(&h.grip) && f(&h.grip)).expect("that handle");
        let (x, y) = placed.slot(slot).center();
        self.d.hand.bullets = h.is_bullet();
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
    /// Clicks a bullet.
    fn add(&mut self, by: Target, side: Edge) {
        let slot = self.slot_in(by);
        self.press(slot, |g| *g == Grip::Bullet { of: by, side });
    }
    fn slot_in(&self, of: Target) -> Id {
        let s = &self.d.s;
        *s.slot.keys().find(|id| match of {
            Target::Slot(slot) => **id == slot,
            Target::Pane(p) => s.pane_of(**id) == Some(p),
            Target::Group(g) => s.group_of(**id) == Some(g),
        }).expect("a slot in it")
    }
    /// Drags a bullet to a point given in shares of what it belongs to, and holds it there.
    fn pull(&mut self, of: Target, side: Edge, to: (f32, f32)) -> (f32, f32) {
        let (x, y) = self.find(self.slot_in(of), |g| *g == Grip::Bullet { of, side });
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
    let boxed = |q: &Script, slot: Id| Target::Group(q.d.s.group_of(slot).unwrap());
    q.press(slot, |g| matches!(g, Grip::Offer { with: "picture", .. }));
    let of = boxed(q, slot);
    q.find(slot, |g| *g == Grip::Bullet { of, side: Edge::Bottom });
    keep(q, "1. Shift tapped: the blue bullet below adds a box");
    q.add(of, Edge::Bottom);
    let left = empty(&q.d.s);
    q.find(left, |g| matches!(g, Grip::Level { deeper: true, .. }));
    keep(q, "2. In its heading: under the box before it");
    q.press(left, |g| matches!(g, Grip::Level { deeper: true, .. }));
    let of = boxed(q, left);
    q.find(left, |g| *g == Grip::Bullet { of, side: Edge::Right });
    keep(q, "3. The blue bullet at the right adds one in its row");
    q.add(of, Edge::Right);
    // Another one between those two.
    q.add(of, Edge::Right);
    let middle = empty(&q.d.s);
    let of = boxed(q, middle);
    q.pull(of, Edge::Bottom, (0.5, 0.62));
    keep(q, "4. Dragged inwards, a blue one splits the box");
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
    look::surface(p, v, &d.s, &placed, d.hand.near.as_ref(), d.hand.active());
    look::doing(p, v, &d.s, &placed, &d.hand, d.mouse, d.ctrl);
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
    // The three kinds after a tap on Shift.
    let mut menu = Script::new(a_menu());
    let e = first(&menu.d.s, "hotkey");
    menu.show(e, (0.8, 0.6));
    let mut page = Script::new(a_page());
    let e = first(&page.d.s, "inner area");
    page.show(e, (0.7, 0.75));
    let mut w = Script::new(a_window(Kind::Window));
    let e = first(&w.d.s, "Canvas");
    w.show(e, (0.7, 0.7));
    let mut sheet = Sheet::new([1640, 1100]);
    sheet.save(&dir.join("kinds.png"), |p| {
        p.rect_filled(p.clip_rect(), 0.0, look::BACK);
        for (n, (d, x, wide)) in [(&menu.d, 12.0, 316.0), (&page.d, 338.0, 660.0), (&w.d, 1008.0, 620.0)].into_iter().enumerate() {
            let column = egui::Rect::from_min_size(pos2(x, 12.0), vec2(wide, 1076.0));
            head(p, column, n);
            let k = ((wide - 60.0) / d.s.w).min(1.0);
            draw(p, View { at: pos2(column.center().x - d.s.w * k / 2.0, 100.0).round(), k }, d, true);
        }
    });

    // What the bullets do.
    let mut near: Vec<(String, Desk, egui::Vec2)> = vec![];
    let trip = vec2(26.0, 0.0);
    let last = |s: &Surface| *s.groups.leaves().last().unwrap();
    let low = |s: &Surface| vec2(26.0, 62.0) - vec2(0.0, s.place().group(last(s)).y - 20.0);
    let slot = first(&page.d.s, "picture");
    let mut q = Script::new(a_page());
    q.show(slot, (0.6, 0.6));
    near.push(("With ÷ something there gets smaller, with + nothing".into(), q.d.clone(), trip));
    q.pull(Target::Slot(slot), Edge::Bottom, (0.5, 0.6));
    near.push(("Dragged inwards, a bullet stays, with a ÷ if it squeezes".into(), q.d.clone(), trip));
    q.drop();
    q.hover(-90.0, 0.0);
    near.push(("... and the pane has become three".into(), q.d.clone(), trip));
    // The same bullet without and with vkc0: that of the lower pane at the right of the last box, and that above "Tides".
    let lower = empty(&page.d.s);
    let tides = *page.d.s.group.iter().find(|g| g.1.title == "Tides").expect("that box").0;
    let row = |s: &Surface| vec2(26.0, 62.0) - vec2(0.0, s.place().group(tides).y - 60.0);
    for (of, slot, side, says) in [
        (pane(&page.d.s, lower), lower, Edge::Left, ["A click goes along the longest edge", "Key left of 1 held: only along its own side", "... and it has made room alone"]),
        (Target::Group(tides), page.d.s.pane[&page.d.s.group[&tides].panes.leaves()[0]].line.leaves()[0], Edge::Top, ["Above \"1.2 Tides\": along the row, and the page grows", "Key left of 1 held: only above \"1.2 Tides\"", "... in its column"]),
    ] {
        let mut q = Script::new(a_page());
        let at = |s: &Surface| if side == Edge::Top { row(s) } else { low(s) };
        for (vkc0, says) in [(false, says[0]), (true, says[1])] {
            q.vkc0 = vkc0;
            let (x, y) = q.find(slot, |g| *g == Grip::Bullet { of, side });
            q.hover(x + 6.0, y + 6.0); // still on it, and its sign can be seen
            near.push((says.into(), q.d.clone(), at(&q.d.s)));
        }
        let was = at(&q.d.s);
        q.add(of, side);
        q.hover(-90.0, 0.0);
        near.push((says[2].into(), q.d.clone(), if side == Edge::Top { was } else { at(&q.d.s) }));
    }
    let area = first(&page.d.s, "inner area");
    // The menu of the edge between the area at the left and the picture beside its upper part.
    let mut q = Script::new(a_page());
    let placed = q.d.s.place();
    let line = placed.lines.iter().find(|l| l.at == tmec::At::Group(last(&q.d.s)) && l.axis == Axis::Vertical).expect("an edge").rect;
    let (x, y) = (line.center().0, placed.slot(area).y + 50.0);
    q.hover(x, y);
    q.go(x, y, false, true);
    q.go(x, y, false, false);
    let list = q.d.hand.menu.clone().expect("the menu of the edge");
    let r = list.rect(list.entries.iter().position(|e| e.name == "Join Left").expect("that entry"));
    q.hover(r.x + 110.0, r.y + 14.0);
    near.push(("Join takes the piece that is red".into(), q.d.clone(), low(&q.d.s)));
    q.click(r.x + 110.0, r.y + 14.0);
    q.hover(-90.0, 0.0);
    near.push(("... and the other one keeps the rest".into(), q.d.clone(), low(&q.d.s)));
    let mut q = Script::new(a_window(Kind::Window));
    let (x, y) = (q.d.s.w - 1.0, q.d.s.h - 1.0);
    q.hover(x, y);
    q.go(x, y, true, false);
    q.go(x - 90.0, y - 70.0, true, false);
    near.push(("A border or corner sizes all of it".into(), q.d.clone(), vec2(24.0, 60.0)));
    // Maximized, with either app area active, and a menu, where a slot is too low for two on top of each other.
    for (area, says) in [("Canvas", "Maximized, all mint ones face inward: with Idex active"), ("Contents", "... and with Explorer active")] {
        let mut s = a_window(Kind::Window);
        s.maximize(570.0, 420.0);
        let slot = first(&s, area);
        let mut q = Script::new(s);
        q.show(slot, (0.5, 0.4));
        near.push((says.into(), q.d.clone(), vec2(24.0, 60.0)));
    }
    let mut q = Script::new(a_menu());
    let slot = first(&q.d.s, "hotkey");
    q.show(slot, (0.3, 0.5));
    near.push(("In a low slot, the upper and the lower one give way".into(), q.d.clone(), vec2(60.0, 60.0)));
    panels(&mut Sheet::new([1886, 2632]), &dir.join("bullets.png"), 3, vec2(618.0, 516.0), &near);

    // Copy, cut, paste and replace.
    let mut all: Vec<(String, Desk, egui::Vec2)> = vec![];
    let ask = |q: &mut Script, slot: Id, at: (f32, f32), name: &str| {
        q.show(slot, at);
        let (x, y) = q.d.mouse;
        q.hover(x, y);
        q.go(x, y, false, true);
        q.go(x, y, false, false);
        let menu = q.d.hand.menu.clone().expect("a menu");
        let r = menu.rect(menu.entries.iter().position(|e| e.name == name).expect("that entry"));
        q.hover(r.x + 100.0, r.y + 12.0);
    };
    let press = |q: &mut Script| { let (x, y) = q.d.mouse; q.click(x, y); };
    let find = |s: &Surface, title: &str| *s.group.iter().find(|g| g.1.title == title).expect("that box").0;
    let mut q = Script::new(a_page());
    let picture = first(&q.d.s, "picture");
    ask(&mut q, picture, (0.2, 0.3), "Copy Slot");
    all.push(("Tiling mode: no center buttons, and a right click".into(), q.d.clone(), trip));
    press(&mut q);
    let text = first(&q.d.s, "text");
    ask(&mut q, text, (0.2, 0.3), "Replace Slot");
    all.push(("On another slot: Replace, or Paste if it is empty".into(), q.d.clone(), trip));
    press(&mut q);
    q.hover(-90.0, 0.0);
    all.push(("Replaced, and tiling mode is off".into(), q.d.clone(), trip));
    let tides = find(&page.d.s, "Tides");
    for (title, says) in [("Tides", ["Cut Box: what is red goes", "... and only \"Boat\" gets larger"]), ("Costs", ["The same with \"Costs\"", "... and the two beside it take its room"])] {
        let mut q = Script::new(a_page());
        let g = find(&q.d.s, title);
        let slot = q.slot_in(Target::Group(g));
        let at = vec2(26.0, 62.0) - vec2(0.0, q.d.s.place().group(tides).y - 60.0);
        ask(&mut q, slot, (0.3, 0.3), "Cut Box");
        all.push((says[0].into(), q.d.clone(), at));
        press(&mut q);
        q.d.hand.bullets = false;
        q.hover(-90.0, 0.0);
        all.push((says[1].into(), q.d.clone(), at));
    }
    // No room for two on top of each other.
    let mut q = Script::new(a_page());
    let first_box = q.d.s.groups.leaves()[0];
    q.pull(Target::Group(first_box), Edge::Bottom, (0.5, 0.4));
    all.push(("Dragged where there is no room for two: a plus".into(), q.d.clone(), trip));
    q.drop();
    q.hover(-90.0, 0.0);
    all.push(("... and nothing got smaller".into(), q.d.clone(), vec2(26.0, -60.0)));
    // A pane with a row of three, for a narrow pane.
    let mut q = Script::new(a_menu());
    let auto = first(&q.d.s, "automenu");
    ask(&mut q, auto, (0.3, 0.5), "Copy Pane");
    press(&mut q);
    let item = first(&q.d.s, "category");
    ask(&mut q, item, (0.4, 0.5), "Replace Pane");
    all.push(("In a menu".into(), q.d.clone(), vec2(60.0, 60.0)));
    let mut q = Script::new(a_page());
    let costs = find(&q.d.s, "Costs");
    let slot = q.slot_in(Target::Group(costs));
    let (x, y) = q.find(slot, |g| *g == Grip::Bullet { of: Target::Group(costs), side: Edge::Left });
    q.hover(x + 6.0, y + 6.0);
    all.push(("At the side of the page: as tall as the row".into(), q.d.clone(), vec2(46.0, 122.0 - q.d.s.place().group(tides).y)));
    panels(&mut Sheet::new([1886, 2110]), &dir.join("copy.png"), 3, vec2(618.0, 516.0), &all);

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

/// The app with the hook for vkc0, which a hotkey program may keep from the window.
#[allow(unused_variables)]
fn watched(ctx: &egui::Context) -> App {
    let app = App::new();
    #[cfg(windows)]
    let app = App { vkc0: hook::vkc0(ctx.clone()), ..app };
    app
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--trial"] => std::process::exit(if trial::all(4_000, 0..12) { 0 } else { 1 }),
        ["--trial", steps, from, to] => std::process::exit(if trial::all(steps.parse().unwrap(), from.parse().unwrap()..to.parse().unwrap()) { 0 } else { 1 }),
        ["--time"] => trial::time(),
        ["--shots", dir] => shots(dir),
        _ => {
            let viewport = egui::ViewportBuilder::default().with_title("One tiling mechanic").with_inner_size([1500.0, 860.0]).with_active(!args.iter().any(|a| a == "--no-focus"));
            let options = eframe::NativeOptions { viewport, ..Default::default() };
            eframe::run_native("One tiling mechanic", options, Box::new(|c| Ok(Box::new(watched(&c.egui_ctx))))).expect("a window");
        }
    }
}
