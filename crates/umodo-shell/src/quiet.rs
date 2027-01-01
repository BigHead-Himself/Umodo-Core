//! Windows without a window: input from a script, and pictures in memory.

use crate::shell::{Ask, Desk, Shell};
use egui::{Key, Modifiers, PointerButton, Rect, vec2};
use metalcore::render::Stage;
use std::sync::{Arc, Mutex};
use umodo_host::{Hello, Win};

/// A window that is only drawn into memory.
pub struct Quiet {
    pub shell: Shell,
    pub stage: Stage,
    pub win: Win,
    /// What the shell asked the system for.
    pub asked: Vec<Ask>,
    /// What other threads want of the shell, as the core does: done before the next frame.
    pub wants: Wants,
}

pub type Wants = Arc<Mutex<Vec<Box<dyn FnOnce(&mut Shell) + Send>>>>;

impl Quiet {
    pub fn new(w: f32, h: f32, mut hello: Hello, desk: Arc<dyn Desk>) -> Quiet {
        hello.quiet = true;
        let mut shell = Shell::new(hello, Arc::new(|| ()), desk);
        shell.apps.patient = true;
        shell.texts = true;
        Quiet { shell, stage: Stage::new(w, h), win: 0, asked: vec![], wants: Default::default() }
    }

    fn pass(&mut self, after: f64, draw: bool) {
        let wants = std::mem::take(&mut *self.wants.lock().unwrap());
        wants.into_iter().for_each(|f| f(&mut self.shell));
        let (shell, stage) = (&mut self.shell, &mut self.stage);
        if self.win == 0 {
            self.win = shell.front;
        }
        let win = self.win;
        let ctx = stage.ctx.clone();
        shell.before(&ctx);
        if draw {
            stage.frame(after, |ui| shell.show(ui, win));
        } else {
            stage.run(after, |ui| shell.show(ui, win));
        }
        // What the apps say lies under what the shell has popped up.
        let mut texts = shell.picture_texts(win);
        texts.append(&mut stage.texts);
        stage.texts = texts;
        self.asked.append(&mut shell.asks);
    }

    /// One frame, a sixtieth of a second later.
    pub fn frame(&mut self) -> &mut Quiet {
        self.pass(1.0 / 60.0, false);
        self
    }

    /// The same, and it can be saved as a picture.
    pub fn drawn(&mut self) -> &mut Quiet {
        self.pass(1.0 / 60.0, true);
        self
    }

    /// Goes on with the window that opened last, as large as said.
    pub fn newest(&mut self, w: f32, h: f32) -> &mut Quiet {
        self.win = self.shell.windows.last().expect("a window").id;
        self.size(w, h)
    }

    /// Frames until nothing moves any more, the last one drawn.
    pub fn settle(&mut self) -> &mut Quiet {
        for _ in 0..60 {
            self.pass(1.0 / 60.0, false);
            if self.stage.next > 0.2 && !self.shell.busy() {
                break;
            }
        }
        self.pass(1.0 / 60.0, true);
        self
    }

    /// Lets time go by.
    pub fn wait(&mut self, s: f64) -> &mut Quiet {
        self.pass(s, false);
        self.settle()
    }

    pub fn at(&mut self, x: f32, y: f32) -> &mut Quiet {
        self.stage.mouse(x, y);
        self.settle()
    }

    /// The mouse goes to a text.
    pub fn over(&mut self, text: &str) -> &mut Quiet {
        let c = self.need(text).center();
        self.at(c.x, c.y)
    }

    pub fn need(&self, text: &str) -> Rect {
        self.stage.find(text).unwrap_or_else(|| panic!("\"{text}\" can't be seen. There is: {:?}", self.stage.texts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()))
    }

    pub fn press(&mut self, x: f32, y: f32, b: PointerButton) -> &mut Quiet {
        self.stage.mouse(x, y);
        self.frame();
        self.stage.button(x, y, b, true);
        self.frame();
        self.stage.button(x, y, b, false);
        self.settle()
    }

    pub fn click_at(&mut self, x: f32, y: f32) -> &mut Quiet {
        self.press(x, y, PointerButton::Primary)
    }

    /// Clicks on a text.
    pub fn click(&mut self, text: &str) -> &mut Quiet {
        let c = self.need(text).center();
        self.click_at(c.x, c.y)
    }

    pub fn right_click(&mut self, text: &str) -> &mut Quiet {
        let c = self.need(text).center();
        self.press(c.x, c.y, PointerButton::Secondary)
    }

    pub fn right_click_at(&mut self, x: f32, y: f32) -> &mut Quiet {
        self.press(x, y, PointerButton::Secondary)
    }

    /// A tap on Shift turns tiling mode on and off.
    pub fn tap_shift(&mut self) -> &mut Quiet {
        self.stage.hold(Modifiers::SHIFT);
        self.frame();
        self.stage.hold(Modifiers::NONE);
        self.settle()
    }

    pub fn double_click(&mut self, text: &str) -> &mut Quiet {
        let c = self.need(text).center();
        for _ in 0..2 {
            self.stage.mouse(c.x, c.y).button(c.x, c.y, PointerButton::Primary, true);
            self.frame();
            self.stage.button(c.x, c.y, PointerButton::Primary, false);
            self.frame();
        }
        self.settle()
    }

    /// Drags from one place to another, in steps.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) -> &mut Quiet {
        self.hold(from, to);
        self.stage.button(to.0, to.1, PointerButton::Primary, false);
        self.settle()
    }

    /// The same without letting go.
    pub fn hold(&mut self, from: (f32, f32), to: (f32, f32)) -> &mut Quiet {
        self.stage.mouse(from.0, from.1);
        self.frame();
        self.stage.button(from.0, from.1, PointerButton::Primary, true);
        self.frame();
        for n in 1..=8 {
            let t = n as f32 / 8.0;
            self.stage.mouse(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            self.frame();
        }
        self.settle()
    }

    /// Turns the wheel where the mouse is.
    pub fn wheel(&mut self, by: f32) -> &mut Quiet {
        let source = egui::MouseWheelSource::Wheel;
        self.stage.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, by), phase: egui::TouchPhase::Move, source, modifiers: Modifiers::NONE });
        self.settle()
    }

    /// Presses a hotkey: "Ctrl+Shift+P", "`+W", "Esc+Alt", "F2".
    pub fn hot(&mut self, keys: &str) -> &mut Quiet {
        let mut m = Modifiers::NONE;
        let mut lead: Vec<Key> = vec![];
        let mut last = None;
        for k in keys.split('+') {
            match k {
                "Ctrl" => (m.ctrl, m.command) = (true, true),
                "Shift" => m.shift = true,
                "Alt" => m.alt = true,
                "`" => lead.push(Key::Backtick),
                "Esc" => lead.push(Key::Escape),
                k => last = Key::from_name(k),
            }
        }
        for k in &lead {
            self.stage.key(*k, true);
            self.frame();
        }
        if m != Modifiers::NONE {
            self.stage.hold(m);
            self.frame();
        }
        if let Some(k) = last {
            self.stage.key(k, true);
            self.frame();
            self.stage.key(k, false);
            self.frame();
        }
        if m != Modifiers::NONE {
            // A tap on Shift alone is something else, so time goes by.
            self.stage.time += 0.6;
            self.stage.hold(Modifiers::NONE);
        }
        for k in lead {
            self.stage.key(k, false);
        }
        self.settle()
    }

    pub fn write(&mut self, text: &str) -> &mut Quiet {
        self.stage.text(text);
        self.settle()
    }

    pub fn says(&self, text: &str) -> bool {
        self.stage.says(text)
    }

    pub fn save(&self, path: &str) {
        self.stage.save(path);
    }

    /// Another size, as when a window is dragged larger.
    pub fn size(&mut self, w: f32, h: f32) -> &mut Quiet {
        self.stage.size = vec2(w, h);
        self.settle()
    }
}
