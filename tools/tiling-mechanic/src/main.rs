#![cfg_attr(windows, windows_subsystem = "windows")]
//! tiling-mechanic: one mechanic for menus, boxes and windows.
//!
//!   tiling-mechanic                a window to try it
//!   tiling-mechanic --trial        random hands, and checks after each step
//!   tiling-mechanic --sides        plus buttons on short sides
//!   tiling-mechanic --time         how long it takes to work out where everything is
//!   tiling-mechanic --shots DIR    pictures: the three kinds, and a box being built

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
use grips::{Grip, Hand, Mouse, handles};
use look::View;
use tmec::{Holds, Id, Kind, Op, Sizing, Surface};
use umodo_layout::{Corner, Edge};

/// One surface with the hand on it.
#[derive(Clone)]
struct Desk {
    s: Surface,
    hand: Hand,
    undo: Vec<Surface>,
    mouse: (f32, f32),
    last: Option<Result<(), tmec::No>>,
}

impl Desk {
    fn new(s: Surface) -> Desk {
        Desk { s, hand: Hand::default(), undo: vec![], mouse: (-99.0, -99.0), last: None }
    }

    fn step(&mut self, m: Mouse) {
        self.mouse = (m.x, m.y);
        let before = self.hand.before_drag().cloned();
        let op = self.hand.step(&self.s, m);
        if self.hand.held.is_none() && self.hand.menu.is_none() {
            let placed = self.s.place();
            self.hand.over(&self.s, &placed, m.x, m.y);
        }
        let Some(op) = op else { return };
        if let (Op::Move { .. }, Some(was)) = (&op, before) {
            // A drag always starts from how it was, so that going back gives back.
            let mut next = was.clone();
            self.last = Some(next.apply(&op));
            if self.last == Some(Ok(())) {
                if self.undo.last() != Some(&was) {
                    self.undo.push(was);
                }
                self.s = next;
            }
            return;
        }
        self.act(&op);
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

fn empty(s: &Surface) -> Id {
    *s.slot.iter().rev().find(|(_, x)| x.holds == Holds::Nothing).expect("an empty slot").0
}

fn a_menu() -> Surface {
    let mut s = filled(Kind::Menu, 210.0, 0.0, &["category", "item", "hotkey", ""]);
    let slot = first(&s, "item");
    s.apply(&trial::corner(&s, slot, Corner::TopRight, 150.0, 45.0)).unwrap();
    let e = *s.slot.iter().find(|(id, x)| x.holds == Holds::Nothing && s.pane_of(**id).is_some_and(|p| matches!(s.home(p), Some(tmec::At::Inside(_))))).unwrap().0;
    s.apply(&Op::Fill { slot: e, with: Some("item".into()) }).unwrap();
    s
}

fn a_box() -> Surface {
    let mut s = Surface::new(Kind::StaxBox, 560.0, 0.0);
    let one = empty(&s);
    s.apply(&Op::Fill { slot: one, with: Some("text".into()) }).unwrap();
    let pane = *s.pane.keys().next().unwrap();
    s.apply(&Op::AddPane { pane, side: Edge::Bottom, whole: false }).unwrap();
    let e = empty(&s);
    s.apply(&Op::Fill { slot: e, with: Some("inner area".into()) }).unwrap();
    s.apply(&Op::AddSlot { slot: e, side: Edge::Right }).unwrap();
    let right = empty(&s);
    s.apply(&Op::Fill { slot: right, with: Some("picture".into()) }).unwrap();
    let r = s.place().slot(right);
    s.apply(&trial::corner(&s, right, Corner::BottomRight, r.x + 5.0, r.y + r.h / 2.0)).unwrap();
    s
}

fn a_window(kind: Kind) -> Surface {
    let mut s = Surface::new(kind, 620.0, 430.0);
    let one = empty(&s);
    s.apply(&Op::Fill { slot: one, with: Some("Contents".into()) }).unwrap();
    let app = s.apps.leaves()[0];
    s.apply(&Op::SplitApp { app, axis: umodo_layout::Axis::Vertical, new_first: false, frac: 0.42 }).unwrap();
    let e = empty(&s);
    s.apply(&Op::Fill { slot: e, with: Some("Canvas".into()) }).unwrap();
    s.apply(&Op::Split { slot: one, axis: umodo_layout::Axis::Horizontal, new_first: false, frac: 0.45 }).unwrap();
    s
}

// ----- the window ---------------------------------------------------------------------------------------------------------

struct App {
    desks: Vec<Desk>,
    active: usize,
}

const NAMES: [(&str, &str); 3] = [("Standard menu", "Grows on all four sides"), ("Box on Stax's page", "Grows up and down; the page sets its width"), ("Umodo window", "Grows on all four sides, unless it is maximised")];

impl App {
    fn new() -> App {
        App { desks: vec![Desk::new(a_menu()), Desk::new(a_box()), Desk::new(a_window(Kind::Window))], active: 1 }
    }

    fn step(&mut self, ctx: &egui::Context) {
        let win = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(win, 0.0, look::BACK);
        let (at, left, right, ctrl, time) = ctx.input(|i| (i.pointer.latest_pos().unwrap_or(pos2(-99.0, -99.0)), i.pointer.primary_down(), i.pointer.secondary_down(), i.modifiers.ctrl, i.time));
        let views = self.views(win);
        let busy = self.desks[self.active].hand.held.is_some();
        if !busy {
            if let Some(n) = views.iter().position(|v| v.1.contains(at)) {
                self.active = n;
            }
        }
        for n in 0..3 {
            let (v, column) = views[n];
            head(&p, column, n);
            let d = &mut self.desks[n];
            if n == self.active {
                let (x, y) = v.back(at);
                d.step(Mouse { x, y, left, right, ctrl, time });
                keys(ctx, d, n);
            } else {
                d.hand = Hand::default();
            }
            let placed = d.s.place();
            let clip = p.with_clip_rect(column);
            look::surface(&clip, v, &d.s, &placed);
            if n == self.active {
                look::doing(&clip, v, &d.s, &placed, &d.hand, v.back(at));
            }
        }
        let help = "Drag a corner of a slot to split it.   Purple plus: another slot in the row or column.   Mint plus: another pane beyond the border (Ctrl: along the whole side).\nDrag an edge to move it, right-click it (quick, without moving) to join or swap.   F and E: fit and even, for the pane under the mouse.   Delete: empties a slot.   Ctrl+Z: undo.   R: start again.";
        p.text(win.left_bottom() + vec2(24.0, -14.0), Align2::LEFT_BOTTOM, help, FontId::proportional(13.5), look::DIM);
    }

    fn views(&self, win: egui::Rect) -> Vec<(View, egui::Rect)> {
        let mut x = win.min.x + 12.0;
        let wide = win.width() - 24.0;
        [0.22, 0.39, 0.39].into_iter().zip(&self.desks).map(|(share, d)| {
            let column = egui::Rect::from_min_size(pos2(x, win.min.y + 12.0), vec2(wide * share - 10.0, win.height() - 80.0));
            x += wide * share;
            let room = column.shrink2(vec2(30.0, 0.0));
            let k = (room.width() / d.s.w).min((room.height() - 100.0) / d.s.h).min(1.0);
            (View { at: pos2(room.center().x - d.s.w * k / 2.0, column.min.y + 74.0), k }, column)
        }).collect()
    }
}

fn head(p: &Painter, column: egui::Rect, n: usize) {
    p.rect_filled(column, 8.0, egui::Color32::from_rgb(15, 18, 24));
    p.text(column.min + vec2(18.0, 12.0), Align2::LEFT_TOP, NAMES[n].0, FontId::proportional(18.0), look::TEXT);
    p.text(column.min + vec2(18.0, 36.0), Align2::LEFT_TOP, NAMES[n].1, FontId::proportional(12.5), look::DIM);
}

fn keys(ctx: &egui::Context, d: &mut Desk, n: usize) {
    let hit = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
    if hit(egui::Key::Z) && ctx.input(|i| i.modifiers.ctrl) {
        if let Some(s) = d.undo.pop() {
            d.s = s;
            d.hand = Hand::default();
        }
    }
    if hit(egui::Key::R) {
        *d = Desk::new(match n { 0 => a_menu(), 1 => a_box(), _ => a_window(Kind::Window) });
    }
    let Some(on) = d.hand.on.filter(|on| d.s.slot.contains_key(on)) else { return };
    let pane = d.s.pane_of(on).unwrap();
    if hit(egui::Key::F) {
        d.act(&Op::Size { pane, sizing: Sizing::Fit });
    }
    if hit(egui::Key::E) {
        d.act(&Op::Size { pane, sizing: Sizing::Even });
    }
    if hit(egui::Key::Delete) {
        d.act(&Op::Fill { slot: on, with: None });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.step(ui.ctx());
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
}

// ----- pictures ------------------------------------------------------------------------------------------------------------------

/// A mouse that goes somewhere and clicks, on a surface without a window.
struct Script {
    d: Desk,
    time: f64,
}

impl Script {
    fn new(s: Surface) -> Script {
        Script { d: Desk::new(s), time: 0.0 }
    }
    fn go(&mut self, x: f32, y: f32, left: bool, right: bool) {
        self.time += 0.05;
        self.d.step(Mouse { x, y, left, right, ctrl: false, time: self.time });
    }
    fn hover(&mut self, x: f32, y: f32) {
        self.go(x, y, false, false);
    }
    fn click(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        self.go(x, y, true, false);
        self.go(x, y, false, false);
    }
    fn right_click(&mut self, x: f32, y: f32) {
        self.hover(x, y);
        self.go(x, y, false, true);
        self.go(x, y, false, false);
    }
    /// The middle of a handle of the slot.
    fn find(&mut self, slot: Id, f: impl Fn(&Grip) -> bool) -> (f32, f32) {
        let placed = self.d.s.place();
        let (x, y) = placed.slot(slot).center();
        self.hover(x, y + 1.0);
        self.d.hand.on = Some(slot);
        handles(&self.d.s, &placed, Some(slot)).into_iter().find(|h| f(&h.grip)).expect("that handle").rect.center()
    }
    fn press(&mut self, slot: Id, f: impl Fn(&Grip) -> bool) {
        let (x, y) = self.find(slot, f);
        self.click(x, y);
    }
    /// Drags a corner of a slot to a point given in shares of the slot, and holds it there.
    fn pull(&mut self, slot: Id, corner: Corner, to: (f32, f32)) -> (f32, f32) {
        let (x, y) = self.find(slot, |g| matches!(g, Grip::Corner { corner: c, .. } if *c == corner));
        let r = self.d.s.place().slot(slot);
        self.hover(x, y);
        self.go(x, y, true, false);
        let to = (r.x + r.w * to.0, r.y + r.h * to.1);
        self.go((x + to.0) / 2.0, (y + to.1) / 2.0, true, false);
        self.go(to.0, to.1, true, false);
        to
    }
}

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
    look::surface(p, v, &d.s, &placed);
    look::doing(p, v, &d.s, &placed, &d.hand, d.mouse);
    if arrow {
        look::arrow(p, v.at + vec2(d.mouse.0, d.mouse.1) * v.k);
    }
}

fn shots(dir: &str) {
    let dir = std::path::Path::new(dir);
    std::fs::create_dir_all(dir).expect("a folder");
    // The three kinds, with the mouse on one slot of each.
    let mut menu = Script::new(a_menu());
    let e = empty(&menu.d.s);
    menu.find(e, |g| matches!(g, Grip::Offer { .. }));
    let mut bx = Script::new(a_box());
    let e = empty(&bx.d.s);
    let (x, y) = bx.find(e, |g| matches!(g, Grip::PanePlus { side: Edge::Bottom, .. }));
    bx.hover(x, y);
    let mut w = Script::new(a_window(Kind::Window));
    let e = empty(&w.d.s);
    w.pull(e, Corner::TopRight, (0.3, 0.42));
    let mut sheet = Sheet::new([1640, 552]);
    sheet.save(&dir.join("kinds.png"), |p| {
        p.rect_filled(p.clip_rect(), 0.0, look::BACK);
        for (n, (d, x, wide)) in [(&menu.d, 12.0, 330.0), (&bx.d, 352.0, 620.0), (&w.d, 982.0, 646.0)].into_iter().enumerate() {
            let column = egui::Rect::from_min_size(pos2(x, 12.0), vec2(wide, 528.0));
            head(p, column, n);
            let k = ((wide - 60.0) / d.s.w).min(1.0);
            draw(p, View { at: pos2(column.center().x - d.s.w * k / 2.0, 100.0), k }, d, true);
        }
    });

    // A box, step by step.
    let mut steps: Vec<(String, Desk)> = vec![];
    let mut q = Script::new(Surface::new(Kind::StaxBox, 500.0, 0.0));
    let mut keep = |q: &Script, s: &str| steps.push((s.to_string(), q.d.clone()));
    let one = empty(&q.d.s);
    q.find(one, |g| matches!(g, Grip::Offer { with: "picture", .. }));
    keep(&q, "1. A new box: one pane, one slot");
    q.press(one, |g| matches!(g, Grip::Offer { with: "picture", .. }));
    let to = q.pull(one, Corner::TopRight, (0.62, 0.2));
    keep(&q, "2. A corner is dragged in: the cut follows the zone");
    q.hover(to.0, to.1);
    let e = empty(&q.d.s);
    let (x, y) = q.find(e, |g| matches!(g, Grip::SlotPlus { side: Edge::Bottom, .. }));
    q.hover(x, y);
    keep(&q, "3. Two panes. A plus adds a slot to one of them");
    q.click(x, y);
    q.press(e, |g| matches!(g, Grip::Offer { with: "text", .. } | Grip::More { .. }));
    if q.d.hand.menu.is_some() {
        let r = q.d.hand.menu.as_ref().unwrap().rect(0);
        q.click(r.x + 20.0, r.y + 10.0);
    }
    let e = empty(&q.d.s);
    q.pull(e, Corner::BottomRight, (0.12, 0.6));
    keep(&q, "4. A slot of a column splits side by side only");
    let m = q.d.mouse;
    q.hover(m.0, m.1);
    let pic = first(&q.d.s, "picture");
    let (x, y) = q.find(pic, |g| matches!(g, Grip::PanePlus { side: Edge::Bottom, .. }));
    q.hover(x, y);
    keep(&q, "5. A plus at a quarter adds a pane, and squeezes nothing");
    q.click(x, y);
    let placed = q.d.s.place();
    let line = placed.lines.iter().find(|l| l.axis == umodo_layout::Axis::Vertical && !matches!(l.at, tmec::At::App(_))).expect("an inner edge").rect;
    q.right_click(line.x + 4.0, line.y + line.h * 0.4);
    let r = q.d.hand.menu.as_ref().expect("the menu").rect(3);
    q.hover(r.x + 60.0, r.y + 12.0);
    keep(&q, "6. A right click on an edge: what goes is red");
    let mut sheet = Sheet::new([1700, 812]);
    sheet.save(&dir.join("steps.png"), |p| {
        p.rect_filled(p.clip_rect(), 0.0, look::BACK);
        for (n, (name, d)) in steps.iter().enumerate() {
            let at = pos2(12.0 + (n % 3) as f32 * 562.0, 12.0 + (n / 3) as f32 * 400.0);
            p.rect_filled(egui::Rect::from_min_size(at, vec2(552.0, 390.0)), 8.0, egui::Color32::from_rgb(15, 18, 24));
            p.text(at + vec2(20.0, 14.0), Align2::LEFT_TOP, name, FontId::proportional(17.0), look::TEXT);
            draw(p, View { at: at + vec2(26.0, 60.0), k: 1.0 }, d, true);
        }
    });
    let lines: Vec<String> = file::write_lines(&steps[5].1.s).iter().map(|l| l.to_string()).collect();
    std::fs::write(dir.join("files.txt"), format!("menu\n{}\n\nwindow\n{}\n\nbox\n{}\n", file::write(&menu.d.s), file::write(&w.d.s), lines.join("\n"))).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--trial"] => std::process::exit(if trial::all(20_000, 6) { 0 } else { 1 }),
        ["--sides"] => trial::short_sides(),
        ["--time"] => trial::time(),
        ["--shots", dir] => shots(dir),
        _ => {
            let viewport = egui::ViewportBuilder::default().with_title("One tiling mechanic").with_inner_size([1500.0, 860.0]).with_active(!args.iter().any(|a| a == "--no-focus"));
            let options = eframe::NativeOptions { viewport, ..Default::default() };
            eframe::run_native("One tiling mechanic", options, Box::new(|_| Ok(Box::new(App::new())))).expect("a window");
        }
    }
}
