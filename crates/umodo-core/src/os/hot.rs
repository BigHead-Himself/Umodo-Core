//! Hotkeys, as far as they are the same on all systems: what happens with a key, and what runs when one is pressed.

use crate::core::Core;
use crate::lasts::Lasts;
use crate::menus::{Ask, MenuKeys};
use crate::sys::{ENTER, Sys, Window};
use bindcore::{Bound, Code, Fire, Input, Matcher, Phase, Verdict};
use serde_json::Map;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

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
    /// One of Umodo's own windows is in front.
    own: bool,
    /// Another program with hotkeys runs.
    others: bool,
}

/// Whether a hotkey runs while one of Umodo's own windows is in front. They hear their keys themselves, also that vkc0, Esc
/// and the like are held, which is what jumping, diving and tiling are made of. Only CapsLock they never hear.
fn in_own_windows(b: &Bound) -> bool {
    let keys = || b.held.iter().chain(&b.key);
    keys().any(|c| *c == Code::CAPS_LOCK) || b.key.is_some() && keys().all(|c| c.is_mouse() || c.is_wheel())
}

/// What is handed to the thread that runs things.
pub enum Heard {
    Fire(Fire),
    Send(Vec<(Code, bool)>),
}

impl Hooked {
    pub fn new(core: &Arc<Core>, out: Sender<Heard>, caret: fn() -> bool) -> Hooked {
        let mark = core.keys.mark();
        Hooked { m: Matcher::new(core.keys.global()), menu: Matcher::default(), menu_keys: Default::default(), menu_mark: 0, menu_open: false, to_menu: false, mark, core: core.clone(), out, since: Instant::now(), on: true, set: u64::MAX, asks_field: core.keys.asks_field(), caret, own: false, others: false }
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
            let _ = self.out.send(Heard::Fire(f.clone()));
        }
        if !v.then.is_empty() {
            let _ = self.out.send(Heard::Send(v.then.clone()));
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
        self.others = on;
    }

    /// Whether one of Umodo's own windows is in front. On Linux, nothing of that matters: the keys are taken before any
    /// window has them.
    #[cfg(windows)]
    pub fn own(&mut self, on: bool) {
        self.own = on;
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
            menus.ask(Ask::Hotkey { keys: keys.clone(), fire: f, over: over.clone() });
        }
        (!v.pass || !v.send.is_empty() || !v.then.is_empty()).then_some(v)
    }

    /// What becomes of a key.
    pub fn verdict(&mut self, code: Code, place: Option<Code>, down: bool, at: (i32, i32), types: Option<char>, inside: bool) -> Verdict {
        let taken = Verdict { pass: false, ..Default::default() };
        let core = self.core.clone();
        self.to_menu = false;
        if self.set != core.settings.mark() {
            self.set = core.settings.mark();
            let tap = core.settings.get("umodo", "hold-time").as_f64();
            (self.m.tap, self.menu.tap) = (tap, tap);
            let on = core.settings.is_on("umodo", "hotkeys-on");
            if self.on && !on {
                let v = self.m.reset();
                self.give(&v);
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
        let own = self.own;
        // The others don't get the keys of Umodo's windows.
        self.m.beside = self.others && !own;
        self.m.feed(i, |b| (!own || in_own_windows(b)) && b.when.iter().all(|c| w.holds(c, &now)))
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
                self.core.menus.ask(Ask::Hotkey { keys: keys.clone(), fire: f.clone(), over: self.core.menus.over.read().unwrap().clone() });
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
    let mut lasts = Lasts::new(&core);
    for h in rx {
        match h {
            Heard::Send(l) => sys.replay(&l),
            Heard::Fire(f) => {
                let b = f.bound();
                if f.phase == Phase::End {
                    lasts.end(&f.of, f.n);
                    continue;
                }
                core.counts.add(&format!("hotkey/{}", b.id), core.now().at);
                if f.erase > 0 {
                    sys.keys(&(0..f.erase).flat_map(|_| [(Code::BACKSPACE, true), (Code::BACKSPACE, false)]).collect::<Vec<_>>());
                }
                let mut with = Map::new();
                with.insert("round".into(), serde_json::json!(match f.phase { Phase::Again(n) => n, _ => 0 }));
                if f.phase == Phase::Start {
                    lasts.begin(&f.of, f.n, with);
                } else if let Some(d) = if f.phase == Phase::Twice { &b.hotkey.does_twice } else { &b.hotkey.does } {
                    core.run_in_order(d, with);
                }
                if let Some(c) = f.after {
                    sys.types(&c.to_string(), &ENTER);
                }
            }
        }
    }
}

#[cfg(test)]
mod drags {
    use super::*;
    use crate::Home;
    use std::sync::Mutex;
    use std::time::Duration;

    /// Writes down what is pressed.
    #[derive(Default)]
    struct Hands(Mutex<Vec<String>>);

    impl Sys for Hands {
        fn keys(&self, l: &[(Code, bool)]) {
            self.0.lock().unwrap().extend(l.iter().map(|(c, down)| format!("{}{}", c.name(), if *down { "↓" } else { "↑" })));
        }
    }

    impl Hands {
        /// What was pressed since the last time. So many keys are waited for.
        fn did(&self, n: usize) -> String {
            let since = Instant::now();
            while self.0.lock().unwrap().len() < n && since.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(2));
            }
            std::mem::take(&mut *self.0.lock().unwrap()).join(" ")
        }
    }

    #[test]
    fn what_a_hotkey_presses_last_stays_down_until_it_is_let_go() {
        let root = std::env::temp_dir().join(format!("umodo-drags-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("your-stuff/assets/hotkeys")).unwrap();
        std::fs::write(root.join("umodo.json"), "{\"umodo\":\"main/1\"}").unwrap();
        let keys = r#"{"umodo":"keys/1","keys":[
            {"hotkey":"MMouse","type":"drag","does":{"send":"H LMouse"},"does-after":{"send":"V"}},
            {"hotkey":"LAlt+LMouse","type":"drag","does":{"doo":"umodo:send","with":{"keys":"Ctrl+MMouse"}}},
            {"hotkey":"F8","type":"drag","does":[{"doo":"umodo:wait","with":{"time":"150ms"}},{"send":"Space"}],"does-after":[{"send":"B"},{"send":"C"}]},
            {"hotkey":"F9","type":"drag","does-after":{"send":"Z"}}]}"#;
        std::fs::write(root.join("your-stuff/assets/hotkeys/Own.ukeys"), keys).unwrap();
        let sys = Arc::new(Hands::default());
        let core = Core::open(Home::open(&root).unwrap(), sys.clone(), vec![]);
        let (out, heard) = std::sync::mpsc::channel();
        let c = core.clone();
        let runs = std::thread::spawn(move || run(c, heard));
        let mut h = Hooked::new(&core, out, || false);
        let (middle, left, alt, f8, f9) = (Code(4), Code(1), Code(0xA4), Code(0x77), Code(0x78));
        let mut key = |c: Code, down: bool| {
            let v = h.verdict(c, None, down, (0, 0), None, false);
            h.give(&v);
            v.pass
        };

        // The Hand tool of a program, on the middle button.
        assert!(!key(middle, true));
        assert_eq!(sys.did(3), "H↓ H↑ LMouse↓");
        assert!(!key(middle, false));
        assert_eq!(sys.did(3), "LMouse↑ V↓ V↑");
        assert_eq!(core.counts.of("hotkey/Own/1").0, 1);

        // The program doesn't hear of Alt meanwhile, and of the keys that the last one is pressed with until the end.
        assert!(key(alt, true) && !key(left, true));
        assert_eq!(sys.did(3), "LAlt↑ LCtrl↓ MMouse↓".replace("LCtrl", &Code::CTRL.name()));
        key(left, false);
        assert_eq!(sys.did(3), "MMouse↑ LCtrl↑ LAlt↓".replace("LCtrl", &Code::CTRL.name()));
        assert!(key(alt, false));

        // Let go before it has begun: everything happens all the same, one after the other.
        key(f8, true);
        key(f8, false);
        assert_eq!(sys.did(6), "Space↓ Space↑ B↓ B↑ C↓ C↑");

        // One that only does something when it is let go: nothing is wrong with that.
        let wrong = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let w = wrong.clone();
        core.listen(move |_| {
            w.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
        assert!(!key(f9, true) && !key(f9, false));
        assert_eq!((sys.did(2).as_str(), wrong.load(std::sync::atomic::Ordering::Relaxed)), ("Z↓ Z↑", 0));

        // Nobody listens any more, and nothing stays down.
        key(middle, true);
        assert_eq!(sys.did(3), "H↓ H↑ LMouse↓");
        drop(h);
        runs.join().unwrap();
        assert_eq!(sys.did(3), "LMouse↑ V↓ V↑");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::Home;

    #[test]
    fn capslock_leads_hotkeys_in_umodos_windows_and_the_rest_stays_theirs() {
        let root = std::env::temp_dir().join(format!("umodo-own-windows-{}", std::process::id()));
        std::fs::create_dir_all(root.join("your-stuff/assets/hotkeys")).unwrap();
        std::fs::write(root.join("umodo.json"), "{\"umodo\":\"main/1\"}").unwrap();
        let keys = r#"{"umodo":"keys/1","keys":[
            {"hotkey":"CapsLock+Space","id":"menu","does":"umodo:menu"},
            {"hotkey":"CapsLock+LCtrl","id":"speak","does":"umodo:menu"},
            {"hotkey":"[Backquote]+1","id":"one","does":"umodo:menu"},
            {"hotkey":"Ctrl+Alt+K","id":"k","does":"umodo:menu"},
            {"hotkey":"RMouse+LMouse","id":"both","does":"umodo:menu"}]}"#;
        std::fs::write(root.join("your-stuff/assets/hotkeys/Own.ukeys"), keys).unwrap();
        let core = Core::open(Home::open(&root).unwrap(), crate::os::sys(), vec![]);
        let (out, _heard) = std::sync::mpsc::channel();
        let mut h = Hooked::new(&core, out, || false);
        let place = |c: u16| (c == 0xC0).then_some(Code(bindcore::PLACE + 0x29));
        // Presses keys one after the other, and lets them go: which hotkeys ran, which keys the window heard go down, and
        // what was pressed for it.
        let mut press = |own: bool, l: &[u16]| {
            h.own(own);
            h.beside(true);
            let (mut ran, mut heard, mut sent) = (vec![], vec![], vec![]);
            for (c, down) in l.iter().map(|c| (*c, true)).chain(l.iter().rev().map(|c| (*c, false))) {
                let v = h.verdict(Code(c), place(c), down, (0, 0), None, false);
                ran.extend(v.fires.iter().map(|f| core.keys.global().all[f.n].id.rsplit('/').next().unwrap().to_string()));
                sent.extend(v.send.iter().filter(|s| s.1).map(|s| s.0.0));
                if v.pass && down {
                    heard.push(c);
                }
            }
            (ran, heard, sent)
        };
        let (caps, ctrl, alt, left_of_1) = (0x14, 0xA2, 0xA4, 0xC0);
        for own in [false, true] {
            assert_eq!(press(own, &[caps, 0x20]), (vec!["menu".into()], vec![], vec![]), "own window: {own}");
            assert_eq!(press(own, &[caps, ctrl]), (vec!["speak".into()], vec![], vec![]), "own window: {own}");
            assert_eq!(press(own, &[2, 1]).0, ["both"], "own window: {own}");
        }
        assert_eq!(press(false, &[left_of_1, 0x31]).0, ["one"]);
        assert_eq!(press(false, &[ctrl, alt, 0x4B]).0, ["k"]);
        // At once, not only when something else is pressed or it is let go.
        assert_eq!(press(true, &[left_of_1, 0x31]), (vec![], vec![left_of_1, 0x31], vec![]));
        assert_eq!(press(true, &[ctrl, alt, 0x4B]), (vec![], vec![ctrl, alt, 0x4B], vec![]));
        // CapsLock and a key that is no hotkey: it doesn't switch to capitals there, though another program with hotkeys runs.
        assert_eq!(press(true, &[caps, 0x58]), (vec![], vec![0x58], vec![]));
        // By itself it does what it always does.
        assert_eq!(press(true, &[caps]).2, [caps]);
        let _ = std::fs::remove_dir_all(root);
    }
}
