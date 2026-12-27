#![cfg_attr(windows, windows_subsystem = "windows")]
//! dive-and-jump: an area shrinks into a box of a page or a canvas while the mouse is dragged, and grows back.
//!
//!   dive-and-jump                 a window to try it
//!   dive-and-jump --film F.mp4    the film, without a window (needs ffmpeg)
//!   dive-and-jump --shots DIR     single pictures of the way
//!   dive-and-jump --cut-off DIR   the same for a box that is partly scrolled out of sight
//!   dive-and-jump --numbers       what a picture costs, and whether both ends match
//!   dive-and-jump --late          how far a slow app's last picture is stretched

#[allow(dead_code)]
#[path = "../../infinite-loop/src/gpu.rs"]
mod gpu;
#[allow(dead_code)]
#[cfg(windows)]
#[path = "../../linux-companion/src/hold.rs"]
mod hold;
#[cfg(windows)]
mod hook;
mod look;
mod motion;
mod scene;

use egui::{Pos2, Rect, Vec2, vec2};
use gpu::{Gpu, Layer};
use look::Pen;
use motion::{Settle, number};
use scene::{PAIRS, Pair, Show, paint, split};
use std::io::Write;
use std::time::Instant;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
const FPS: f32 = 60.0;
/// How far one drags for the whole way, in pixels.
const TRAVEL: f32 = 420.0;

// ----- without a window -----------------------------------------------------------------------------

struct Studio {
    gpu: Gpu,
    ctx: egui::Context,
    show: Show,
    notes: Vec<String>,
    mouse: Option<(Pos2, Option<&'static str>)>,
    sink: Option<std::process::Child>,
    frames: usize,
}

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(W, H))
}

fn ease(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

impl Studio {
    fn new() -> Studio {
        let gpu = Gpu::new([W as u32, H as u32], 1);
        let notes = ["Left or down: jump. The area becomes a box.", "Right or up: dive. The box becomes the area."].map(String::from).to_vec();
        Studio { gpu, ctx: Default::default(), show: Show::new(), notes, mouse: None, sink: None, frames: 0 }
    }

    /// Draws one picture; milliseconds for laying out, for triangles and upload, and on the graphics card.
    fn picture(&mut self, glide: f32, alone: bool) -> [f64; 3] {
        let t = Instant::now();
        let raw = egui::RawInput { screen_rect: Some(screen()), time: Some(self.show.time as f64), ..Default::default() };
        let (show, notes, mouse) = (&mut self.show, &self.notes, self.mouse);
        let out = self.ctx.run_ui(raw, |ui| {
            let p = ui.ctx().layer_painter(egui::LayerId::background());
            let mut layers = if alone { show.alone(&p, screen(), notes) } else { show.layers(&p, screen(), notes, glide) };
            if let Some((at, held)) = mouse {
                let mut pen = Pen::new(&p, screen(), 1.0);
                look::pointer(&mut pen, at, held);
                layers.extend(pen.out);
            }
            paint(&p, layers);
        });
        let laid = gpu::ms(t);
        let (cpu, card) = self.gpu.draw(vec![Layer { who: 0, ctx: &self.ctx, out, scale: 1.0, at: [0.0; 2] }], wgpu::Color::BLACK);
        [laid, cpu, card]
    }

    fn frame(&mut self) {
        self.picture(1.0 - (-1.0 / FPS / 0.05f32).exp(), false);
        self.show.time += 1.0 / FPS;
        self.frames += 1;
        if let Some(sink) = &mut self.sink {
            sink.stdin.as_mut().unwrap().write_all(&self.gpu.read()).expect("ffmpeg takes the picture");
        }
    }

    fn play(&mut self, seconds: f32, mut f: impl FnMut(&mut Studio, f32)) {
        let n = (seconds * FPS) as usize;
        for i in 1..=n {
            f(self, i as f32 / n as f32);
            self.frame();
        }
    }

    /// One jump and one dive, as a hand does them: the mouse leads, the area follows, and it settles after letting go.
    fn round(&mut self, pair: Pair) {
        self.show.pair = pair;
        self.show.t = 1.0;
        let (_, _, area) = split(screen());
        let ends = self.show.ends(area);
        // Out: from the middle of the area, left and down.
        let a = area.center() + vec2(170.0, -120.0);
        let b = a + vec2(-215.0, 130.0);
        let was = self.mouse.map_or(a, |m| m.0);
        self.play(0.45, |s, x| s.mouse = Some((was + (a - was) * ease(x), (x > 0.7).then_some(pair.keys()))));
        self.drag(a, b, 1.0, 0.95, pair);
        self.play(0.55, |s, _| s.mouse = Some((b, None)));
        // In: from the box, right and up.
        let a = ends.hole.center() + vec2(40.0, 60.0);
        let c = a + vec2(230.0, -120.0);
        self.play(0.35, |s, x| s.mouse = Some((b + (a - b) * ease(x), (x > 0.7).then_some(pair.keys()))));
        self.drag(a, c, 0.0, 0.95, pair);
        self.play(0.35, |s, _| s.mouse = Some((c, None)));
    }

    fn drag(&mut self, a: Pos2, b: Pos2, began: f32, seconds: f32, pair: Pair) {
        self.play(seconds, |s, x| {
            let at = a + (b - a) * ease(x);
            s.mouse = Some((at, Some(pair.keys())));
            s.show.t = (began + number(a, at) / TRAVEL).clamp(0.0, 1.0);
        });
        let settle = Settle::new(began, self.show.t, 0.0);
        self.play(0.2, |s, x| {
            s.mouse = Some((b, None));
            s.show.t = settle.at(x * 0.2, 1.0);
        });
        self.show.t = settle.to;
    }
}

fn film(path: &str) {
    let mut s = Studio::new();
    let size = format!("{W}x{H}");
    s.sink = Some(std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "60", "-i", "-", "-c:v", "libx264", "-preset", "slow", "-crf", "23", "-pix_fmt", "yuv420p", "-movflags", "+faststart", path]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg"));
    for pair in PAIRS {
        s.round(pair);
    }
    let mut sink = s.sink.take().unwrap();
    drop(sink.stdin.take());
    println!("film: {} pictures, {:?}", s.frames, sink.wait().expect("ffmpeg ends"));
}

fn save(path: &std::path::Path, px: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("a file"));
    let mut e = png::Encoder::new(file, W as u32, H as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn shots(dir: &str) {
    std::fs::create_dir_all(dir).expect("a folder");
    let mut s = Studio::new();
    s.show.time = 1.0;
    for (n, pair) in PAIRS.into_iter().enumerate() {
        for t in [100, 85, 70, 50, 30, 15, 0] {
            s.show.pair = pair;
            s.show.t = t as f32 / 100.0;
            s.picture(1.0, false);
            s.picture(1.0, false);
            save(&std::path::Path::new(dir).join(format!("{}-{t:03}.png", n + 1)), &s.gpu.read());
        }
    }
}

/// The way of a box that was partly scrolled out of sight.
fn cut_off(dir: &str) {
    std::fs::create_dir_all(dir).expect("a folder");
    let mut s = Studio::new();
    s.show.scroll = 420.0;
    for t in [0, 10, 30, 60] {
        s.show.t = t as f32 / 100.0;
        s.picture(1.0, false);
        s.picture(1.0, false);
        save(&std::path::Path::new(dir).join(format!("cut-{t:03}.png")), &s.gpu.read());
    }
}

/// How many pixels differ, right of the area that says what is shown.
fn differ(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate().filter(|(i, (p, q))| i % W as usize >= 325 && p != q).count()
}

fn numbers() {
    for steps in [false, true] {
        println!("{}", if steps { "Letters in steps while a canvas moves:" } else { "Letters made in every size:" });
        for pair in PAIRS {
            if steps && !pair.canvas {
                continue;
            }
            // A new one each time, so that nothing is ready from the round before.
            let mut s = Studio::new();
            s.show.steps = steps;
            s.show.pair = pair;
            for _ in 0..3 {
                s.picture(1.0, true);
            }
            let alone = s.gpu.read();
            s.show.t = 1.0;
            s.picture(1.0, false);
            let full = differ(&alone, &s.gpu.read());
            let mut all: Vec<[f64; 3]> = Vec::new();
            for i in 0..240 {
                s.show.t = (1.0 - (i as f32 + 0.5) / 120.0).abs();
                s.show.time += 1.0 / FPS;
                all.push(s.picture(0.28, false));
            }
            let mut sum: Vec<f64> = all.iter().map(|c| c.iter().sum()).collect();
            sum.sort_by(f64::total_cmp);
            let mid = |n: usize| {
                let mut v: Vec<f64> = all.iter().map(|c| c[n]).collect();
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            };
            println!(
                "{:<20} layout {:.2} + triangles {:.2} + card {:.2}; together {:.2} ms, 1 in 100 above {:.2}, most {:.2}; pixels that differ in full from the app alone: {full}",
                pair.keys(), mid(0), mid(1), mid(2), sum[sum.len() / 2], sum[sum.len() * 99 / 100], sum[sum.len() - 1]
            );
        }
    }
}

/// An app that needs a while for every new size: how far its last picture has to be stretched meanwhile.
fn late() {
    let mut s = Studio::new();
    let (_, _, area) = split(screen());
    for pair in PAIRS {
        s.show.pair = pair;
        let ends = s.show.ends(area);
        for need in [16.0f32, 50.0, 100.0] {
            // One second of dragging with a hand's rhythm to 0.35, then it settles.
            let mut asked: Option<(f32, Vec2)> = None;
            let mut has = ends.full.size();
            let mut most = 0f32;
            let mut worst = (0f32, Vec2::ZERO);
            let settle = Settle::new(1.0, 0.35, 0.0);
            for i in 0..=80 {
                let time = i as f32 / FPS;
                let t = if time < 1.0 { 1.0 - 0.65 * ease(time) } else { settle.at(time - 1.0, 1.0) };
                // On a canvas the box keeps its size, and only the camera moves.
                let want = if pair.canvas { ends.size + (ends.full.size() - ends.size) * t } else { motion::between(ends.hole, ends.full, t).size() };
                if let Some((since, size)) = asked {
                    if (time - since) * 1000.0 >= need {
                        has = size;
                        asked = None;
                    }
                }
                if asked.is_none() && want != has {
                    asked = Some((time, want));
                }
                let off = (want / has - vec2(1.0, 1.0)).abs().max_elem();
                if off > most {
                    (most, worst) = (off, (t, has));
                }
            }
            println!("{:<20} an app that needs {need:>5.1} ms for a new size is stretched by {:.1} % at most (at {:.2} of the way)", pair.keys(), most * 100.0, 1.0 - worst.0);
        }
    }
}

// ----- the window --------------------------------------------------------------------------------------

struct Drag {
    began: f32,
    /// How far it had gone when it was caught on its way, in shares of the whole way.
    caught: f32,
    /// How far the hand went, in points: right minus down.
    gone: f32,
    last: Vec<(f64, f32)>,
    /// Without the hook: where the drag began and where the pointer was before, and how far the mouse has gone on where
    /// the pointer couldn't, at the edge of the screen.
    from: Pos2,
    seen: Pos2,
    beyond: Vec2,
    /// The way of the pointer and the way of the mouse, to know how much the one is of the other.
    ways: Vec2,
}

impl Drag {
    fn new(at: Pos2, began: f32, caught: f32) -> Drag {
        Drag { began, caught, gone: 0.0, last: vec![], from: at, seen: at, beyond: Vec2::ZERO, ways: Vec2::ZERO }
    }

    /// The pointer moved. Its place counts as if the screen had no edge.
    fn follow(&mut self, at: Pos2, mouse: Option<Vec2>) {
        let went = at - self.seen;
        self.seen = at;
        for axis in 0..2 {
            let raw = mouse.unwrap_or_default()[axis];
            if went[axis] != 0.0 {
                self.ways += vec2(went[axis].abs(), raw.abs());
            } else if raw.abs() >= 2.0 {
                self.beyond[axis] += raw * if self.ways.y > 20.0 { self.ways.x / self.ways.y } else { 1.0 };
            }
        }
        self.gone = number(self.from, at + self.beyond);
    }
}

struct Window {
    show: Show,
    drag: Option<Drag>,
    settle: Option<(Settle, f64)>,
    travel: f32,
    slow: f32,
    /// Drags come from here, if there is a hook. Otherwise the window looks at its own input.
    #[cfg(windows)]
    hook: Option<std::sync::mpsc::Receiver<hold::Out>>,
}

/// What the hand did since the last picture.
enum Hand {
    Begin(Pair),
    /// How far it has gone since then, in points.
    Gone(f32),
    End,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.step(ui.ctx());
        ui.ctx().request_repaint();
    }
}

impl Window {
    fn new() -> Window {
        Window {
            show: Show::new(),
            drag: None,
            settle: None,
            travel: TRAVEL,
            slow: 1.0,
            #[cfg(windows)]
            hook: None,
        }
    }

    /// The drags that the hook saw. `None`: there is no hook.
    #[cfg(windows)]
    fn hooked(&self, ctx: &egui::Context) -> Option<Vec<Hand>> {
        use hold::{Button, ESC, Out};
        let hook = self.hook.as_ref()?;
        let one = |o| match o {
            Out::Drag { key, button, .. } => Some(Hand::Begin(Pair { whole: key == ESC, canvas: button == Button::Right })),
            Out::By(n) => Some(Hand::Gone(n as f32 / ctx.pixels_per_point())),
            Out::End => Some(Hand::End),
            _ => None,
        };
        Some(hook.try_iter().filter_map(one).collect())
    }

    #[cfg(not(windows))]
    fn hooked(&self, _: &egui::Context) -> Option<Vec<Hand>> {
        None
    }

    /// The same from the window's own input.
    fn own(&mut self, ctx: &egui::Context) -> Vec<Hand> {
        let mut hand = vec![];
        ctx.input(|i| {
            let left = i.pointer.button_pressed(egui::PointerButton::Primary);
            let right = i.pointer.button_pressed(egui::PointerButton::Secondary);
            // The key left of 1, whatever it types: ` on a US keyboard, ' on a Brazilian one.
            let grave = i.key_down(egui::Key::Backtick) || i.key_down(egui::Key::Quote);
            let esc = i.key_down(egui::Key::Escape);
            if (left || right) && (esc || grave) {
                hand.push(Hand::Begin(Pair { whole: esc, canvas: right }));
            }
            if let (Some(d), Some(at)) = (&mut self.drag, i.pointer.latest_pos()) {
                d.follow(at, i.pointer.motion());
                hand.push(Hand::Gone(d.gone));
                if !i.pointer.any_down() {
                    hand.push(Hand::End);
                }
            }
        });
        hand
    }

    /// A drag begins: a jump from the area, a dive from inside the box, or one that is still on its way is caught.
    fn begin(&mut self, at: Pos2, area: Rect, pair: Pair) {
        let t = self.show.t;
        if t >= 0.999 {
            self.show.scroll = 0.0;
        }
        if t >= 0.999 && (Show { pair, ..Show::new() }).ends(area).full.contains(at) {
            self.show.pair = pair;
            self.drag = Some(Drag::new(at, 1.0, 0.0));
        } else if t < 0.5 && self.show.ends(area).hole.contains(at) {
            self.drag = Some(Drag::new(at, 0.0, 0.0));
        } else if self.settle.is_some() {
            self.drag = Some(Drag::new(at, t.round(), t - t.round()));
        }
        self.settle = None;
    }

    fn step(&mut self, ctx: &egui::Context) {
        let win = ctx.content_rect();
        let (_, _, area) = split(win);
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));
        ctx.input(|i| {
            if i.key_pressed(egui::Key::R) {
                self.show.shape = if self.show.shape.x == 1.0 { vec2(0.7, 1.05) } else if self.show.shape.x < 1.0 { vec2(1.1, 0.62) } else { vec2(1.0, 1.0) };
            }
            if i.key_pressed(egui::Key::S) {
                self.slow = if self.slow > 1.0 { 1.0 } else { 6.0 };
            }
            if i.key_pressed(egui::Key::ArrowUp) {
                self.travel = (self.travel + 60.0).min(1500.0);
            }
            if i.key_pressed(egui::Key::ArrowDown) {
                self.travel = (self.travel - 60.0).max(120.0);
            }
        });
        let hand = match self.hooked(ctx) {
            Some(hand) => hand,
            None => self.own(ctx),
        };
        for h in hand {
            match h {
                Hand::Begin(pair) => {
                    if let (Some(at), None) = (ctx.input(|i| i.pointer.latest_pos()), &self.drag) {
                        self.begin(at, area, pair);
                    }
                }
                Hand::Gone(n) => {
                    if let Some(d) = &mut self.drag {
                        d.gone = n;
                        self.show.t = (d.began + d.caught + n / self.travel).clamp(0.0, 1.0);
                    }
                }
                Hand::End => {
                    if let Some(d) = self.drag.take() {
                        let (t0, v0) = d.last.iter().find(|(time, _)| now - time < 0.08).copied().unwrap_or((now, self.show.t));
                        let speed = if now > t0 { (self.show.t - v0) / (now - t0) as f32 } else { 0.0 };
                        self.settle = Some((Settle::new(d.began, self.show.t, speed), now));
                    }
                }
            }
        }
        if let Some(d) = &mut self.drag {
            d.last.push((now, self.show.t));
            d.last.retain(|(time, _)| now - time < 0.08);
        }
        if let Some((s, since)) = &self.settle {
            self.show.t = s.at((now - since) as f32, self.slow);
            if self.show.t == s.to {
                self.settle = None;
            }
        }
        if self.show.t == 0.0 && !self.show.pair.canvas {
            self.show.scroll = (self.show.scroll - ctx.input(|i| i.smooth_scroll_delta().y)).clamp(-60.0, 700.0);
        }
        self.show.time += dt;
        let notes = [
            "Left or down: jump. The area becomes a box.".to_string(),
            "Right or up, from inside the box: dive. The box becomes the area.".to_string(),
            "vkC0 is the key left of 1.".to_string(),
            "The other keys: the wheel scrolls the page, R gives the box on the canvas another shape, S makes the end slow, Up and Down change how far one drags.".to_string(),
            format!("Now {:.0} pixels for the whole way{}.", self.travel, if self.slow > 1.0 { ", slow" } else { "" }),
        ];
        let p = ctx.layer_painter(egui::LayerId::background());
        let layers = self.show.layers(&p, win, &notes, 1.0 - (-dt / 0.05).exp());
        paint(&p, layers);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--film", path] => film(path),
        ["--shots", dir] => shots(dir),
        ["--cut-off", dir] => cut_off(dir),
        ["--numbers"] => numbers(),
        ["--late"] => late(),
        _ => {
            let viewport = egui::ViewportBuilder::default().with_title("Dive and jump").with_inner_size([1500.0, 900.0]).with_active(!args.iter().any(|a| a == "--no-focus"));
            let options = eframe::NativeOptions { viewport, ..Default::default() };
            let make = || Window {
                #[cfg(windows)]
                hook: hook::listen(),
                ..Window::new()
            };
            eframe::run_native("Dive and jump", options, Box::new(move |_| Ok(Box::new(make())))).expect("a window");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, PointerButton, pos2};

    struct Hand {
        ctx: egui::Context,
        w: Window,
        time: f64,
    }

    impl Hand {
        fn new() -> Hand {
            Hand { ctx: Default::default(), w: Window::new(), time: 0.0 }
        }
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 1.0 / 60.0;
            let raw = egui::RawInput { screen_rect: Some(screen()), time: Some(self.time), events, ..Default::default() };
            let w = &mut self.w;
            let _ = self.ctx.run_ui(raw, |ui| w.step(ui.ctx()));
        }
        fn key(&mut self, key: Key, pressed: bool) {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
        }
        fn button(&mut self, at: Pos2, button: PointerButton, pressed: bool) {
            self.frame(vec![Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE }]);
        }
        fn to(&mut self, a: Pos2, b: Pos2, frames: usize) {
            for i in 1..=frames {
                self.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / frames as f32))]);
            }
        }
        fn rest(&mut self) {
            for _ in 0..30 {
                self.frame(vec![]);
            }
        }
    }

    #[test]
    fn a_drag_goes_on_at_the_edge_of_the_screen() {
        let mut h = Hand::new();
        h.w.travel = 1000.0;
        let (_, _, area) = split(screen());
        let a = pos2(area.min.x + 60.0, area.center().y);
        h.frame(vec![Event::PointerMoved(a)]);
        h.key(Key::Escape, true);
        h.button(a, PointerButton::Primary, true);
        // The pointer goes two pixels for each step of the mouse, as fast as it is set, until the screen ends.
        let room = a.x;
        for i in 1..=20 {
            let x = room - room * i as f32 / 20.0;
            h.frame(vec![Event::PointerMoved(pos2(x, a.y)), Event::MouseMoved(vec2(-room / 40.0, 0.0))]);
        }
        assert!((h.w.show.t - (1.0 - room / 1000.0)).abs() < 0.01, "{}", h.w.show.t);
        for _ in 0..10 {
            h.frame(vec![Event::PointerMoved(pos2(0.0, a.y)), Event::MouseMoved(vec2(-10.0, 0.0))]);
        }
        assert!((h.w.show.t - (1.0 - (room + 200.0) / 1000.0)).abs() < 0.01, "{} instead of {}", h.w.show.t, 1.0 - (room + 200.0) / 1000.0);
        // Turning around counts at once.
        h.frame(vec![Event::PointerMoved(pos2(40.0, a.y)), Event::MouseMoved(vec2(20.0, 0.0))]);
        assert!((h.w.show.t - (1.0 - (room + 160.0) / 1000.0)).abs() < 0.01, "{}", h.w.show.t);
    }

    #[test]
    fn every_key_and_button_jumps_and_dives() {
        for (key, button, pair) in [(Key::Escape, PointerButton::Primary, 0), (Key::Escape, PointerButton::Secondary, 1), (Key::Backtick, PointerButton::Primary, 2), (Key::Quote, PointerButton::Secondary, 3)] {
            let mut h = Hand::new();
            let (_, _, area) = split(screen());
            let a = area.center();
            h.frame(vec![Event::PointerMoved(a)]);
            // Without the key, a drag does nothing.
            h.button(a, button, true);
            h.to(a, a + vec2(-300.0, 0.0), 10);
            h.button(a + vec2(-300.0, 0.0), button, false);
            assert_eq!(h.w.show.t, 1.0);
            // Left: it jumps.
            h.key(key, true);
            h.button(a, button, true);
            h.to(a, a + vec2(-260.0, 0.0), 20);
            assert!((h.w.show.t - (1.0 - 260.0 / TRAVEL)).abs() < 0.01, "{}", h.w.show.t);
            h.button(a + vec2(-260.0, 0.0), button, false);
            h.rest();
            assert_eq!((h.w.show.t, h.w.show.pair), (0.0, PAIRS[pair]));
            // Up, from inside the box: it dives; outside the box, nothing.
            let ends = h.w.show.ends(area);
            let out = pos2(ends.full.max.x - 5.0, ends.full.max.y - 5.0);
            h.button(out, button, true);
            h.to(out, out + vec2(0.0, -300.0), 20);
            h.button(out + vec2(0.0, -300.0), button, false);
            h.rest();
            assert_eq!(h.w.show.t, 0.0);
            let b = ends.hole.center();
            h.button(b, button, true);
            h.to(b, b + vec2(0.0, -260.0), 20);
            h.button(b + vec2(0.0, -260.0), button, false);
            h.key(key, false);
            h.rest();
            assert_eq!(h.w.show.t, 1.0);
        }
    }

    #[test]
    fn a_box_that_is_cut_off_pushes_nothing_at_first() {
        let (_, _, area) = split(screen());
        let mut s = Show::new();
        for scroll in [0.0, 150.0, 400.0, 600.0] {
            s.scroll = scroll;
            for pair in [PAIRS[0], PAIRS[2]] {
                s.pair = pair;
                let e = s.ends(area);
                let mut last = motion::Give::default();
                for i in 0..=1000 {
                    let seen = motion::between(e.hole.intersect(e.content), e.full, i as f32 / 1000.0);
                    let give = motion::Give::of(e.content, seen);
                    if i == 0 {
                        assert_eq!(give, motion::Give::default());
                    }
                    for (a, b) in [(give.l, last.l), (give.t, last.t), (give.r, last.r), (give.b, last.b)] {
                        assert!((0.0..1.2).contains(&(a - b)), "{a} after {b}");
                    }
                    last = give;
                }
                // At the end, everything that was around the box is out.
                assert!((last.l - (e.content.min.x - e.full.min.x)).abs() < 1e-3 && (last.t - (e.content.min.y - e.full.min.y)).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn turning_around_takes_it_back() {
        let mut h = Hand::new();
        let (_, _, area) = split(screen());
        let a = area.center();
        h.frame(vec![Event::PointerMoved(a)]);
        h.key(Key::Escape, true);
        h.button(a, PointerButton::Primary, true);
        h.to(a, a + vec2(0.0, 350.0), 20);
        assert!(h.w.show.t < 0.2);
        h.to(a + vec2(0.0, 350.0), a, 20);
        assert_eq!(h.w.show.t, 1.0);
        h.button(a, PointerButton::Primary, false);
        h.rest();
        assert_eq!(h.w.show.t, 1.0);
        // A flick of 60 pixels is enough.
        h.button(a, PointerButton::Primary, true);
        h.to(a, a + vec2(-60.0, 0.0), 3);
        h.button(a + vec2(-60.0, 0.0), PointerButton::Primary, false);
        h.rest();
        assert_eq!(h.w.show.t, 0.0);
    }
}
