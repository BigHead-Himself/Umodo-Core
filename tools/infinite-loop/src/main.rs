//! infinite-loop [film.mp4]: zooms out of the live screen again and again, without a window.
//! Prints whether the switch from the live screen to its picture can be seen, and what it costs;
//! with a file name it also writes the film, which ends where it starts (needs ffmpeg).

mod gpu;
mod scenes;

use egui::{Color32, Painter, Pos2, Rect, TextureId, pos2, vec2};
use gpu::{Gpu, Layer, Picture};
use scenes::*;
use std::io::Write;
use umodo_layout::{AppCatalog, Rect as URect, Session, Workspace, plan_window};
use umodo_shell::Shell;

const FPS: f64 = 60.0;
const LINE: f32 = 15.0;

struct Film {
    gpu: Gpu,
    /// The canvases, staks and pictures; and the shell, which is magnified as a whole.
    ctx: egui::Context,
    shell_ctx: egui::Context,
    time: f64,
    pointer: Pos2,
    sink: Option<std::process::Child>,
    /// Only the last frame of every movement: for the rounds before the film is taken.
    fast: bool,
    frames: usize,
    zoom_ms: Vec<(f64, f64)>,
    report: bool,
}

fn new_shell() -> Shell {
    let catalog = AppCatalog::from_yaml(include_str!("../../../config/apps.yaml")).expect("the catalogue parses");
    Shell::new(Session::new(Workspace::starter(&catalog), catalog))
}

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(W, H))
}

fn ease(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

impl Film {
    fn input(&self, scale: f32, events: Vec<egui::Event>) -> egui::RawInput {
        let mut raw = egui::RawInput { screen_rect: Some(screen()), time: Some(self.time), predicted_dt: 1.0 / FPS as f32, events, focused: true, ..Default::default() };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
        raw
    }

    /// One frame of the canvases' context, drawn with a painter only.
    fn paint(&self, mut f: impl FnMut(&Painter)) -> egui::FullOutput {
        self.ctx.run_ui(self.input(1.0, vec![]), |ui| f(&ui.ctx().layer_painter(egui::LayerId::background())))
    }

    fn shell_frame(&self, shell: &mut Shell, scale: f32, events: Vec<egui::Event>) -> egui::FullOutput {
        self.shell_ctx.run_ui(self.input(scale, events), |ui| shell.ui(ui))
    }

    /// Draws a frame; into the film too, with the pointer over it.
    fn show(&mut self, shell: Option<(egui::FullOutput, f32, [f32; 2])>, main: egui::FullOutput) -> (f64, f64) {
        let mut layers = Vec::new();
        if let Some((out, scale, at)) = shell {
            layers.push(Layer { who: 1, ctx: &self.shell_ctx, out, scale, at });
        }
        layers.push(Layer { who: 0, ctx: &self.ctx, out: main, scale: 1.0, at: [0.0, 0.0] });
        let cost = self.gpu.draw(layers, wgpu::Color::BLACK);
        self.time += 1.0 / FPS;
        self.frames += 1;
        if let Some(sink) = &mut self.sink {
            let mut px = self.gpu.read();
            pointer(&mut px, self.pointer);
            sink.stdin.as_mut().unwrap().write_all(&px).expect("ffmpeg takes the frame");
        }
        cost
    }

    /// Plays a movement of `seconds`: `f(self, x)` draws it at x from 0 to 1.
    fn play(&mut self, seconds: f64, mut f: impl FnMut(&mut Film, f32, f32)) {
        let n = (seconds * FPS) as usize;
        for i in 0..=n {
            if self.fast && i < n && i > 0 {
                self.time += 1.0 / FPS;
                continue;
            }
            f(self, i as f32 / n as f32, i as f32 / FPS as f32);
        }
    }

    fn move_to(&mut self, from: Pos2, to: Pos2, x: f32) {
        self.pointer = from + (to - from) * ease(x);
    }

    /// The screen becomes a picture, and the first frame of what is around it has to look the same.
    fn step_back(&mut self, what: &str, old: Option<Picture>, first: impl FnOnce(&mut Film, TextureId)) -> Picture {
        let before = self.gpu.read();
        let t = std::time::Instant::now();
        let pic = self.gpu.keep(0, true);
        let made = gpu::ms(t);
        let sink = self.sink.take();
        first(self, pic.id);
        self.sink = sink;
        let (n, most) = difference(&before, &self.gpu.read());
        if self.report {
            println!("{what}: {n} of {} pixels differ (by {most} of 255 at most); picture made in {made:.2} ms, {:.1} MB; the one before is dropped: {}", W as usize * H as usize, pic.bytes as f64 / 1e6, old.is_some());
        }
        if let Some(o) = old {
            self.gpu.drop_picture(0, o);
        }
        pic
    }
}

/// How many pixels differ, and by how much at most.
fn difference(a: &[u8], b: &[u8]) -> (usize, u8) {
    let mut n = 0;
    let mut most = 0;
    for (p, q) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let d = p.iter().zip(q).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
        n += (d > 0) as usize;
        most = most.max(d);
    }
    (n, most)
}

/// An arrow, drawn into the film only: a screenshot doesn't have the pointer.
fn pointer(px: &mut [u8], at: Pos2) {
    let shape = [(0.0, 0.0), (0.0, 25.0), (5.8, 19.4), (9.8, 28.8), (13.6, 27.2), (9.6, 18.0), (17.6, 18.0)];
    let inside = |x: f32, y: f32| {
        let mut c = false;
        for i in 0..shape.len() {
            let ((x0, y0), (x1, y1)) = (shape[i], shape[(i + 1) % shape.len()]);
            if (y0 > y) != (y1 > y) && x < (x1 - x0) * (y - y0) / (y1 - y0) + x0 {
                c = !c;
            }
        }
        c
    };
    for y in -3..33 {
        for x in -3..23 {
            let (sx, sy) = (at.x as i32 + x, at.y as i32 + y);
            if sx < 0 || sy < 0 || sx >= W as i32 || sy >= H as i32 {
                continue;
            }
            let (mut dark, mut white) = (0.0, 0.0);
            for s in 0..16 {
                let (qx, qy) = (x as f32 + (s % 4) as f32 / 4.0 + 0.125, y as f32 + (s / 4) as f32 / 4.0 + 0.125);
                if inside(qx, qy) {
                    white += 1.0 / 16.0;
                } else if [(1.6, 0.0), (-1.6, 0.0), (0.0, 1.6), (0.0, -1.6), (1.1, 1.1), (-1.1, -1.1)].iter().any(|(a, b)| inside(qx + a, qy + b)) {
                    dark += 1.0 / 16.0;
                }
            }
            let i = (sy as usize * W as usize + sx as usize) * 4;
            for c in &mut px[i..i + 3] {
                *c = (*c as f32 * (1.0 - dark - white) + 255.0 * white) as u8;
            }
        }
    }
}

/// The largest area of the shell's window, and in it the box for the picture.
fn tile(shell: &Shell) -> Rect {
    let ws = &shell.session.ws;
    let rect = shell.window_rect(ws.windows[0].id).unwrap_or(URect::new(0.0, 0.0, W, H));
    let plan = plan_window(ws, &ws.windows[0], rect, &shell.theme.metrics);
    let r = plan.areas.iter().flat_map(|a| a.frame.iter().flat_map(|f| f.iares.iter().map(|i| i.content))).max_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h))).expect("an area");
    let r = Rect::from_min_size(pos2(r.x, r.y), vec2(r.w, r.h));
    let w = (r.width() * 0.96).min(r.height() * 0.96 * W / H).floor();
    Rect::from_center_size(r.center(), vec2(w, w * H / W))
}

/// The film once: starts at the shell with `last` in its tile and gives the picture that is in the tile at the end.
fn round(f: &mut Film, last: Option<Picture>) -> Picture {
    // The shell, live: a tab is chosen, a border is dragged and put back.
    let mut shell = new_shell();
    for _ in 0..3 {
        let _ = f.shell_frame(&mut shell, 1.0, vec![]);
    }
    let last_id = last.as_ref().map(|p| p.id);
    let home = pos2(1130.0, 700.0);
    let ws = &shell.session.ws;
    let plan = plan_window(ws, &ws.windows[0], shell.window_rect(ws.windows[0].id).unwrap(), &shell.theme.metrics);
    let border = plan.splitters.iter().max_by(|a, b| a.rect.h.total_cmp(&b.rect.h)).map(|s| pos2(s.rect.x + s.rect.w / 2.0, s.rect.y + s.rect.h * 0.62)).expect("a border between areas");
    f.pointer = home;
    let push = |at: Pos2, down: bool| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() };
    let mut was = 0;
    f.play(3.0, |f, x, _| {
        // To the border, drag it left, back, and away again.
        let far = border - vec2(150.0, 0.0);
        let (a, b, k, phase) = if x < 0.25 { (home, border, x / 0.25, 1) } else if x < 0.5 { (border, far, (x - 0.25) / 0.25, 2) } else if x < 0.75 { (far, border, (x - 0.5) / 0.25, 2) } else { (border, home, (x - 0.75) / 0.25, 3) };
        f.move_to(a, b, k);
        let mut events = vec![egui::Event::PointerMoved(f.pointer)];
        if phase == 2 && was < 2 {
            events.push(push(f.pointer, true));
        }
        if phase == 3 && was == 2 {
            events.push(push(f.pointer, false));
        }
        was = phase;
        let out = f.shell_frame(&mut shell, 1.0, events);
        let r = tile(&shell);
        let main = f.paint(|p| picture(p, last_id, r));
        f.show(Some((out, 1.0, [0.0, 0.0])), main);
    });

    // A canvas around it.
    let pivot = pos2(1010.0, 430.0);
    let pic = f.step_back("shell -> canvas", last, |f, id| {
        let main = f.paint(|p| canvas(p, screen(), View::about(pivot, 1.0), 0.0, Some(id), false));
        f.show(None, main);
    });
    let id = Some(pic.id);
    zoom_out(f, pivot, CANVAS, |p, v, t| canvas(p, screen(), v, t, id, false));
    let start = f.pointer;
    f.play(1.6, |f, x, t| {
        f.move_to(start, pos2(330.0, 470.0), x);
        let main = f.paint(|p| canvas(p, screen(), View::about(pivot, CANVAS), 1.3 + t, id, false));
        f.show(None, main);
    });

    // A stak around that.
    let pivot = pos2(960.0, 640.0);
    let pic = f.step_back("canvas -> stak", Some(pic), |f, id| {
        let main = f.paint(|p| stak(p, screen(), View::about(pivot, 1.0), 0.0, Some(id)));
        f.show(None, main);
    });
    let id = Some(pic.id);
    zoom_out(f, pivot, STAK, |p, v, t| stak(p, screen(), v, t, id));
    let start = f.pointer;
    f.play(1.2, |f, x, t| {
        f.move_to(start, pos2(700.0, 880.0), x);
        let main = f.paint(|p| stak(p, screen(), View::about(pivot, STAK), 1.3 + t, id));
        f.show(None, main);
    });

    // Another canvas, and a drawing that leaves the window.
    let pivot = pos2(800.0, 400.0);
    let pic = f.step_back("stak -> canvas", Some(pic), |f, id| {
        let main = f.paint(|p| canvas(p, screen(), View::about(pivot, 1.0), 0.0, Some(id), true));
        f.show(None, main);
    });
    let id = Some(pic.id);
    zoom_out(f, pivot, CANVAS, |p, v, t| canvas(p, screen(), v, t, id, true));
    let v = View::about(pivot, CANVAS);
    let edge = 1240.0;
    let points: Vec<Pos2> = (0..=400).map(|i| stroke_point(i as f32 / 400.0)).collect();
    let cross = points.iter().position(|q| q.x > edge - LINE).expect("it leaves the window");
    // The canvas has the drawing up to `cross`, the layer over all windows has the rest; the window is as wide as `right`.
    let both = |p: &Painter, right: f32, n: usize, t: f32| {
        let win = Rect::from_min_max(Pos2::ZERO, pos2(right, H));
        desktop(p);
        if right < W {
            for i in 0..14 {
                p.rect_filled(Rect::from_min_max(pos2(right, 0.0), pos2(right + i as f32 * 2.5, H)), 0.0, Color32::from_black_alpha(9));
            }
        }
        let c = p.with_clip_rect(win);
        canvas(&c, win, v, t, id, true);
        if n > 0 {
            draw_stroke(&c, &points[..=n.min(cross)], LINE, ORANGE);
        }
        if n > cross {
            draw_stroke(p, &points[cross..=n], LINE, ORANGE);
        }
    };
    let start = f.pointer;
    f.play(0.6, |f, x, t| {
        f.move_to(start, pos2(W - 2.0, 520.0), x);
        let main = f.paint(|p| both(p, W, 0, 1.3 + t));
        f.show(None, main);
    });
    f.play(0.8, |f, x, t| {
        let right = W + (edge - W) * ease(x);
        f.pointer = pos2(right - 2.0, 520.0);
        let main = f.paint(|p| both(p, right.round(), 0, 1.9 + t));
        f.show(None, main);
    });
    f.play(0.4, |f, x, t| {
        f.move_to(pos2(edge - 2.0, 520.0), points[0], x);
        let main = f.paint(|p| both(p, edge, 0, 2.7 + t));
        f.show(None, main);
    });
    f.play(1.9, |f, x, t| {
        let n = (400.0 * ease(x)) as usize;
        f.pointer = points[n];
        let main = f.paint(|p| both(p, edge, n, 3.1 + t));
        f.show(None, main);
    });
    let start = f.pointer;
    f.play(0.4, |f, x, t| {
        f.move_to(start, pos2(edge - 2.0, 760.0), x);
        let main = f.paint(|p| both(p, edge, 400, 5.0 + t));
        f.show(None, main);
    });
    f.play(0.8, |f, x, t| {
        let right = edge + (W - edge) * ease(x);
        f.pointer = pos2(right - 2.0, 760.0);
        let main = f.paint(|p| both(p, right.round(), 400, 5.4 + t));
        f.show(None, main);
    });
    if f.report {
        seams(f, &points, cross, id, v);
    }
    let start = f.pointer;
    f.play(0.6, |f, x, t| {
        f.move_to(start, pos2(1020.0, 700.0), x);
        let main = f.paint(|p| both(p, W, 400, 6.2 + t));
        f.show(None, main);
    });

    // The shell again, with all of that in its tile: the film is where it started.
    let mut shell = new_shell();
    for _ in 0..3 {
        let _ = f.shell_frame(&mut shell, 1.0, vec![]);
    }
    let r = tile(&shell);
    let small = r.width() / W;
    // The point of the screen that stays: where the tile's place on the full screen is the same as in the shell.
    let still = pos2(r.min.x / (1.0 - small), r.min.y / (1.0 - r.height() / H));
    let frame = |f: &mut Film, shell: &mut Shell, z: f32, id: TextureId, at: Pos2| {
        let k = z / small;
        let v = View::about(still, z);
        let corner = v.p(0.0, 0.0) - r.min * k;
        let out = f.shell_frame(shell, k, vec![egui::Event::PointerMoved(at)]);
        let main = f.paint(|p| picture(p, Some(id), Rect::from_min_max(v.p(0.0, 0.0), v.p(W, H))));
        f.show(Some((out, k, [corner.x, corner.y])), main)
    };
    let pic = f.step_back("canvas -> shell", Some(pic), |f, id| {
        frame(f, &mut shell, 1.0, id, home);
    });
    let start = f.pointer;
    let id = pic.id;
    f.play(1.6, |f, x, _| {
        f.move_to(start, home, x);
        let z = (small.ln() * ease(x)).exp();
        let cost = frame(f, &mut shell, z, id, home);
        if !f.fast {
            f.zoom_ms.push(cost);
        }
    });
    pic
}

fn zoom_out(f: &mut Film, pivot: Pos2, end: f32, draw: impl Fn(&Painter, View, f32)) {
    let start = f.pointer;
    f.play(1.3, |f, x, t| {
        f.move_to(start, pivot, (x * 4.0).min(1.0));
        let v = View::about(pivot, (end.ln() * ease(x)).exp());
        let main = f.paint(|p| draw(p, v, t));
        let cost = f.show(None, main);
        if !f.fast {
            f.zoom_ms.push(cost);
        }
    });
}

/// Does the drawing in two parts look like one? And does a see-through window over the canvas give the same pixels?
fn seams(f: &mut Film, points: &[Pos2], cross: usize, id: Option<TextureId>, v: View) {
    let sink = f.sink.take();
    let whole = f.paint(|p| {
        canvas(p, screen(), v, 6.2, id, true);
        draw_stroke(p, points, LINE, ORANGE);
    });
    f.gpu.draw(vec![Layer { who: 0, ctx: &f.ctx, out: whole, scale: 1.0, at: [0.0; 2] }], wgpu::Color::BLACK);
    let one = f.gpu.read();
    let two = f.paint(|p| {
        canvas(p, screen(), v, 6.2, id, true);
        draw_stroke(p, &points[..=cross], LINE, ORANGE);
        draw_stroke(p, &points[cross..], LINE, ORANGE);
    });
    f.gpu.draw(vec![Layer { who: 0, ctx: &f.ctx, out: two, scale: 1.0, at: [0.0; 2] }], wgpu::Color::BLACK);
    let parts = f.gpu.read();
    let (n, most) = difference(&one, &parts);
    println!("one line against two that meet: {n} pixels differ (by {most} at most)");
    // The second part in a see-through window of its own, laid over the canvas by the compositor.
    let over = f.paint(|p| draw_stroke(p, &points[cross..], LINE, ORANGE));
    f.gpu.draw(vec![Layer { who: 0, ctx: &f.ctx, out: over, scale: 1.0, at: [0.0; 2] }], wgpu::Color::TRANSPARENT);
    let layer = f.gpu.keep(0, false);
    let laid = f.paint(|p| {
        canvas(p, screen(), v, 6.2, id, true);
        draw_stroke(p, &points[..=cross], LINE, ORANGE);
        picture(p, Some(layer.id), screen());
    });
    f.gpu.draw(vec![Layer { who: 0, ctx: &f.ctx, out: laid, scale: 1.0, at: [0.0; 2] }], wgpu::Color::BLACK);
    let (n, most) = difference(&parts, &f.gpu.read());
    println!("drawn in the canvas's window against a see-through window over it: {n} pixels differ (by {most} at most)");
    f.gpu.drop_picture(0, layer);
    f.sink = sink;
}

/// How good the picture looks when it is small, with and without smaller versions of it: against the average of the pixels it stands for.
fn sharpness(f: &mut Film) {
    let mut shell = new_shell();
    for _ in 0..4 {
        let out = f.shell_frame(&mut shell, 1.0, vec![]);
        let main = f.paint(|_| {});
        f.show(Some((out, 1.0, [0.0; 2])), main);
    }
    let full = f.gpu.read();
    let pics = [f.gpu.keep(0, true), f.gpu.keep(0, false)];
    for z in [0.7f32, 0.52, 0.42, 0.3, 0.2] {
        let (w, h) = ((W * z) as usize, (H * z) as usize);
        let mut best = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let (x0, x1, y0, y1) = ((x as f32 / z) as usize, (((x + 1) as f32 / z) as usize).min(W as usize), (y as f32 / z) as usize, (((y + 1) as f32 / z) as usize).min(H as usize));
                let mut s = 0.0;
                for q in y0..y1 {
                    for p in x0..x1 {
                        s += full[(q * W as usize + p) * 4 + 1] as f32;
                    }
                }
                best[y * w + x] = s / ((x1 - x0) * (y1 - y0)) as f32;
            }
        }
        let err: Vec<f64> = pics.iter().map(|pic| {
            let id = pic.id;
            let main = f.paint(|p| picture(p, Some(id), Rect::from_min_size(Pos2::ZERO, vec2(W * z, H * z))));
            f.show(None, main);
            let got = f.gpu.read();
            let s: f64 = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| (got[(y * W as usize + x) * 4 + 1] as f64 - best[y * w + x] as f64).powi(2)).sum();
            (s / (w * h) as f64).sqrt()
        }).collect();
        println!("picture at {z}: off by {:.2} with smaller versions, {:.2} without (root mean square, of 255)", err[0], err[1]);
    }
    for p in pics {
        f.gpu.drop_picture(0, p);
    }
}

fn main() {
    let film = std::env::args().nth(1);
    let gpu = Gpu::new([W as u32, H as u32], 2);
    println!("{}, {}x{}", gpu.name, W, H);
    let mut f = Film { gpu, ctx: Default::default(), shell_ctx: Default::default(), time: 0.0, pointer: Pos2::ZERO, sink: None, fast: true, frames: 0, zoom_ms: Vec::new(), report: false };
    sharpness(&mut f);
    // Twice without a film: then the picture in the picture in the tile is the film's own end.
    let mut last = None;
    for _ in 0..3 {
        last = Some(round(&mut f, last));
    }
    f.fast = false;
    f.report = true;
    f.frames = 0;
    if let Some(path) = &film {
        let size = format!("{W}x{H}");
        f.sink = Some(std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "60", "-i", "-", "-c:v", "libx264", "-preset", "medium", "-crf", "19", "-pix_fmt", "yuv420p", "-movflags", "+faststart", path]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg"));
    }
    last = Some(round(&mut f, last));
    if let Some(mut s) = f.sink.take() {
        drop(s.stdin.take());
        println!("film: {} frames, {:?}", f.frames, s.wait().expect("ffmpeg ends"));
    }
    let mut cpu: Vec<f64> = f.zoom_ms.iter().map(|c| c.0).collect();
    let mut card: Vec<f64> = f.zoom_ms.iter().map(|c| c.1).collect();
    cpu.sort_by(f64::total_cmp);
    card.sort_by(f64::total_cmp);
    println!("a frame of the zooms ({}): processor {:.2} ms median, {:.2} at most; graphics card {:.2} median, {:.2} at most", cpu.len(), cpu[cpu.len() / 2], cpu[cpu.len() - 1], card[card.len() / 2], card[card.len() - 1]);
    // Many rounds: nothing may pile up.
    f.fast = true;
    f.report = false;
    let before = memory();
    for _ in 0..25 {
        last = Some(round(&mut f, last));
    }
    println!("100 steps back later: the program's memory went from {before} to {} MB; pictures kept: 1 ({:.1} MB)", memory(), last.unwrap().bytes as f64 / 1e6);
}

/// Private memory of this program in MB (Windows and Linux).
fn memory() -> u64 {
    if cfg!(windows) {
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &format!("[int]((Get-Process -Id {}).PrivateMemorySize64 / 1MB)", std::process::id())]).output();
        out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(0)
    } else {
        let s = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
        s.split(' ').nth(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * 4096 / 1_000_000
    }
}
