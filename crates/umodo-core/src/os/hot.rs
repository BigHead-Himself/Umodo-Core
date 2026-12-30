//! Hotkeys, as far as they are the same on all systems: what happens with a key, and what runs when one is pressed.

use crate::core::Core;
use crate::menus::{Ask, MenuKeys};
use crate::sys::{Sys, Window};
use bindcore::{Code, Fire, Input, Matcher, Phase, Verdict};
use serde_json::Map;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;
use umodo_formats::types::run::Does;

pub struct Hooked {
    pub core: Arc<Core>,
    m: Matcher,
    /// The hotkeys of the menus that are open, and the keys that belong to them.
    menu: Matcher,
    menu_keys: Arc<MenuKeys>,
    menu_mark: u64,
    menu_open: bool,
    /// The last key went to a menu.
    pub to_menu: bool,
    /// The number of the hotkeys that it has.
    mark: u64,
    out: Sender<Heard>,
    since: Instant,
    /// Hotkeys are switched on, as the settings with this number say.
    on: bool,
    set: u64,
    /// One of the hotkeys asks whether somebody is typing in a field.
    asks_field: bool,
    /// Whether the caret stands in the window in front.
    caret: fn() -> bool,
}

/// What is handed to the thread that runs things.
pub enum Heard {
    Fire(Fire, Arc<bindcore::Table>),
    Send(Vec<(Code, bool)>),
}

impl Hooked {
    pub fn new(core: &Arc<Core>, out: Sender<Heard>, caret: fn() -> bool) -> Hooked {
        let mark = core.keys.mark();
        Hooked { m: Matcher::new(core.keys.global()), menu: Matcher::default(), menu_keys: Default::default(), menu_mark: 0, menu_open: false, to_menu: false, mark, core: core.clone(), out, since: Instant::now(), on: true, set: u64::MAX, asks_field: core.keys.asks_field(), caret }
    }

    fn now(&self) -> f64 {
        self.since.elapsed().as_secs_f64() * 1000.0
    }

    /// Runs what fires. What is to be sent goes along, unless the system does that itself.
    pub fn give(&mut self, v: &Verdict) {
        if !v.send.is_empty() {
            let _ = self.out.send(Heard::Send(v.send.clone()));
        }
        for f in &v.fires {
            let _ = self.out.send(Heard::Fire(f.clone(), self.core.keys.global()));
        }
    }

    /// Whether the key goes no further. `inside`: the mouse is over a menu.
    #[cfg(windows)]
    pub fn feed(&mut self, code: Code, place: Option<Code>, down: bool, at: (i32, i32), types: Option<char>, inside: bool) -> bool {
        let v = self.verdict(code, place, down, at, types, inside);
        self.give(&v);
        if v.pass && v.first && (down || code.is_wheel()) {
            // What is sent and what runs takes a moment, and the key belongs after it.
            let _ = self.out.send(Heard::Send(vec![(code, true)]));
            return true;
        }
        !v.pass
    }

    /// Whether another program with hotkeys runs, which gets what leads nothing here.
    #[cfg(windows)]
    pub fn beside(&mut self, on: bool) {
        self.m.beside = on;
    }

    /// Whether no key is held.
    #[cfg(windows)]
    pub fn is_idle(&self) -> bool {
        self.m.is_idle() && self.menu.is_idle()
    }

    /// The hotkeys of menus come first. None: it is none of theirs.
    fn of_menus(&mut self, i: Input) -> Option<Verdict> {
        let menus = &self.core.menus;
        let code = i.code?;
        let mark = menus.keys_mark.load(Ordering::Relaxed);
        if self.menu_mark != mark {
            self.menu_mark = mark;
            self.menu_keys = menus.keys.read().unwrap().clone();
            self.menu.set(self.menu_keys.table.clone());
        }
        let open = !menus.open.read().unwrap().is_empty();
        if open && !self.menu_open {
            self.menu.know(&self.m);
        }
        self.menu_open = open;
        // A key that went down in a menu goes up there, too, even if the menu is gone.
        if !(open || !i.down && self.menu.is_down(code)) {
            return None;
        }
        let over = menus.over.read().unwrap().clone();
        let keys = self.menu_keys.clone();
        let mut v = self.menu.feed(i, |b| open && keys.takes(b.n, over.as_ref()));
        for f in std::mem::take(&mut v.fires) {
            menus.ask(Ask::Hotkey { keys: keys.clone(), n: f.n, phase: f.phase, over: over.clone() });
        }
        (!v.pass || !v.send.is_empty()).then_some(v)
    }

    /// What becomes of a key.
    pub fn verdict(&mut self, code: Code, place: Option<Code>, down: bool, at: (i32, i32), types: Option<char>, inside: bool) -> Verdict {
        let taken = Verdict { pass: false, ..Default::default() };
        let core = self.core.clone();
        self.to_menu = false;
        if self.set != core.settings.mark() {
            self.set = core.settings.mark();
            let on = core.settings.is_on("umodo", "hotkeys-on");
            if self.on && !on {
                self.m.reset();
            }
            self.on = on;
        }
        if code.any_side() == Code::SHIFT {
            core.menus.shift.store(down, Ordering::Relaxed);
        }
        let i = Input { code: Some(code), place, down, time: self.now(), mouse: (at.0 as f64, at.1 as f64), types };
        if !core.recorder.is_on() && let Some(v) = self.of_menus(i) {
            self.to_menu = true;
            return v;
        }
        // Clicks in a menu are its own, unless the button went down before it was there.
        if inside && code.is_mouse() && !self.m.is_down(code) {
            return Verdict { pass: true, ..Default::default() };
        }
        if !core.menus.open.read().unwrap().is_empty() && !code.is_mouse() {
            let bare = ![0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C].iter().any(|v| self.m.is_down(Code(*v)));
            if bare && core.menus.taken.read().unwrap().contains(&code) {
                if down {
                    core.menus.ask(Ask::Key(code));
                }
                return taken;
            }
        }
        if core.recorder.feed(code, place, down) {
            return taken;
        }
        if !self.on {
            return Verdict { pass: true, ..Default::default() };
        }
        // Umodo's own windows say it themselves.
        if down && self.asks_field && !code.is_mouse() && !core.in_front.load(Ordering::Relaxed) {
            let is = (self.caret)();
            if core.world.read().unwrap().text_field != is {
                core.world.write().unwrap().text_field = is;
            }
        }
        let now = core.now();
        let w = core.world.read().unwrap();
        self.m.feed(i, |b| b.when.iter().all(|c| w.holds(c, &now)))
    }

    /// The mouse moved. On Linux nobody says where to.
    #[cfg(windows)]
    pub fn moved(&mut self, x: f64, y: f64) {
        for m in [&mut self.m, &mut self.menu] {
            let v = m.moved(x, y);
            if !v.send.is_empty() {
                let _ = self.out.send(Heard::Send(v.send));
            }
        }
    }

    /// In how many milliseconds something is due, because a hotkey waits for something not to happen.
    pub fn next(&self) -> Option<f64> {
        [self.m.next(), self.menu.next()].into_iter().flatten().min_by(f64::total_cmp).map(|n| (n - self.now()).max(0.0))
    }

    /// Time went by.
    pub fn tick(&mut self) {
        if self.m.next().is_some_and(|n| n <= self.now() + 1.0) {
            let v = self.m.tick(self.now() + 1.0);
            self.give(&v);
        }
        if self.menu.next().is_some_and(|n| n <= self.now() + 1.0) {
            let v = self.menu.tick(self.now() + 1.0);
            let keys = self.menu_keys.clone();
            for f in &v.fires {
                self.core.menus.ask(Ask::Hotkey { keys: keys.clone(), n: f.n, phase: f.phase, over: self.core.menus.over.read().unwrap().clone() });
            }
            if !v.send.is_empty() {
                let _ = self.out.send(Heard::Send(v.send));
            }
        }
    }

    /// Takes the hotkeys as they are now.
    pub fn again(&mut self) {
        if self.mark != self.core.keys.mark() {
            self.mark = self.core.keys.mark();
            self.m.set(self.core.keys.global());
            self.asks_field = self.core.keys.asks_field();
        }
    }

    /// Whether a button of the mouse could be a hotkey now, with the keys that are down. Windows' hook has the mouse anyway.
    #[cfg(target_os = "linux")]
    pub fn wants_mouse(&self) -> bool {
        if self.core.recorder.is_on() {
            return true;
        }
        if !self.on {
            return false;
        }
        let (now, w) = (self.core.now(), self.core.world.read().unwrap());
        self.m.table().all.iter().any(|b| !b.off && b.key.is_some_and(Code::is_mouse) && b.held.iter().all(|c| self.m.is_down(*c)) && b.when.iter().all(|c| w.holds(c, &now)))
    }
}

/// A window came to the front, or has another title.
pub fn front(core: &Arc<Core>, w: Window) {
    let mut world = core.world.write().unwrap();
    let new = world.app != w.app;
    core.recorder_of_tracks.front(&w.app, &w.title);
    (world.app, world.window) = (w.app, w.title);
    drop(world);
    if new {
        core.triggers.look(core);
    }
}

pub fn run(core: Arc<Core>, rx: Receiver<Heard>) {
    let sys: Arc<dyn Sys> = core.sys.clone();
    for h in rx {
        match h {
            Heard::Send(l) => sys.replay(&l),
            Heard::Fire(f, t) => {
                let Some(b) = t.all.get(f.n) else { continue };
                core.counts.add(&format!("hotkey/{}", b.id), core.now().at);
                if f.erase > 0 {
                    sys.keys(&(0..f.erase).flat_map(|_| [(Code::BACKSPACE, true), (Code::BACKSPACE, false)]).collect::<Vec<_>>());
                }
                let does: Option<Does> = match f.phase { Phase::Twice => b.hotkey.does_twice.clone(), Phase::End => None, _ => b.hotkey.does.clone() };
                let mut with = Map::new();
                with.insert("round".into(), serde_json::json!(match f.phase { Phase::Again(n) => n, _ => 0 }));
                if let Some(d) = does {
                    match &d {
                        // What is typed or shown goes in order with what is typed by hand.
                        Does::With(c) if c.types.is_some() || c.menu.is_some() || c.send.is_some() => {
                            if let Err(e) = core.run_now(&d, &with) {
                                core.toast("circle-alert", e);
                            }
                        }
                        Does::Doo(n) if n.ends_with(".umenu") => {
                            let _ = core.run_now(&d, &with);
                        }
                        _ => core.run(&d, with),
                    }
                }
                if let Some(c) = f.after {
                    sys.types(&c.to_string());
                }
            }
        }
    }
}
