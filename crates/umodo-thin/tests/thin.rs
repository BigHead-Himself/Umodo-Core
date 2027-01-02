//! An app that only says what is to be seen: the core draws it, and tells it what somebody does.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use umodo_host::{Drawn, Frame, FromApp, Link, NoServices, Place, ToApp, pulse};
use umodo_sdk::parts::{Btn, Field, Nest, Num, Pop, Setv, nest, pop, show, toggle};
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::{Sense, Ui};
use umodo_sdk::{Cx, Hello, Load, Manifest, Opened, Part, Run, Say};

/// A list of things to buy, with a bit of everything in it.
#[derive(Default)]
struct Buys {
    new: String,
    all: Vec<(String, i32, bool)>,
    about: bool,
    marks: Vec<f32>,
    runs: Arc<Mutex<usize>>,
}

impl App for Buys {
    fn manifest(&self) -> Manifest {
        Manifest::new("buys", "Buys", "shopping-cart", 120.0, "")
    }
    fn open(&mut self, _: &mut Cx, _: u64, _: &str, state: &Value) {
        self.all = state.as_array().into_iter().flatten().map(|t| (t.as_str().unwrap().to_string(), 1, false)).collect();
    }
    fn save(&self, _: u64) -> Value {
        json!(self.all.iter().map(|a| &a.0).collect::<Vec<_>>())
    }
    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        self.all.clear();
        cx.toast("trash-2", format!("{} did it", r.command));
        true
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        *self.runs.lock().unwrap() += 1;
        if v.focus {
            cx.context("buying");
        }
        v.first_row(ui, |ui| {
            let t = Field::new(&mut self.new).faint("Something new").wide(150.0).show(ui);
            if (t.entered || ui.btn("plus", "Add", "").clicked()) && !self.new.is_empty() {
                self.all.push((std::mem::take(&mut self.new), 1, false));
                cx.toast("check", "added");
            }
            if ui.btn("info", "About", "What this is").clicked() {
                self.about = true;
            }
        });
        let wide = ui.available_width();
        ui.label(format!("so wide: {wide}"));
        let mut gone = None;
        for (n, (name, many, done)) in self.all.iter_mut().enumerate() {
            ui.push_id(n, |ui| {
                ui.horizontal(|ui| {
                    toggle::check(ui, done, "");
                    let r = ui.add(Btn::new(name.clone()).flat());
                    pop::context_menu(&r, |ui| {
                        if pop::menu_item(ui, "trash-2", "Remove it", "").clicked() {
                            gone = Some(n);
                        }
                    });
                    ui.add(Num::new(many).range(1.0, 9.0).tip("How many"));
                    if *done {
                        ui.faint("is there");
                    }
                });
            });
        }
        if let Some(n) = gone {
            self.all.remove(n);
        }
        nest("box", "More").closed().show(ui, |ui| ui.label("what was hidden"));
        let _: fn(&'static str, &'static str) -> Nest = nest;
        let (_, r) = ui.allocate_exact_size(vec2(200.0, 20.0), Sense::click_and_drag());
        for m in &self.marks {
            ui.painter().circle_filled(pos2(*m, 10.0), 4.0, umodo_sdk::color::theme().c.accent);
        }
        if r.clicked() {
            self.marks.extend(r.interact_pointer_pos().map(|p| p.x));
        }
        ui.faint(&format!("marks: {:?}", self.marks));
        if self.about {
            let p = Pop::long("about", "info", "About this").confirm(Some("Good")).show(ui.ctx(), |ui| {
                let mut on = false;
                Setv::new("bell", "Loud").switch(ui, &mut on, false);
                show::nothing(ui, "shopping-cart", "A list", "of things to buy");
            });
            self.about = p.ended.is_none();
        }
        if ui.key("ArrowUp") {
            self.all.reverse();
        }
    }
}

struct Try {
    l: Link,
    n: u64,
    last: Drawn,
    says: Vec<Say>,
    wide: f32,
}

impl Try {
    fn new(l: Link, state: Value) -> Try {
        l.say(ToApp::Hello(Hello { quiet: true, ..Default::default() }));
        l.say(ToApp::Open(Opened { area: 7, kind: "main".into(), state }));
        let mut t = Try { l, n: 0, last: Default::default(), says: vec![], wide: 420.0 };
        t.frames(3, vec![]);
        t
    }
    fn frames(&mut self, n: usize, mut events: Vec<Event>) {
        for _ in 0..n {
            self.n += 1;
            let rect = Rect::from_min_size(pos2(20.0, 10.0), vec2(self.wide, 400.0));
            let place = Place { area: 7, since: 7, kind: "main".into(), part: Part::Main, rect, clip: rect, focus: true, room: [30.0, 30.0], alone: false, flat: false, eye: None, still: false };
            self.l.say(ToApp::Frame(Frame { window: 1, n: self.n, size: vec2(600.0, 500.0), ppp: 1.0, time: self.n as f64 / 30.0, focused: true, max_texture: 4096, events: std::mem::take(&mut events), places: vec![place], drag: None::<Load>, let_go: false, texts: true, vkc0: false }));
            loop {
                match self.l.from.recv_timeout(Duration::from_secs(30)).expect("an answer") {
                    FromApp::Drawn(d) => {
                        self.says.extend(d.says.iter().cloned());
                        self.last = *d;
                        break;
                    }
                    FromApp::Say(s) => self.says.push(s),
                    FromApp::Gone(why) => panic!("gone: {why}"),
                    _ => (),
                }
            }
        }
    }
    fn sees(&self, text: &str) -> bool {
        self.last.texts.iter().any(|t| t.0.contains(text))
    }
    fn at(&self, text: &str) -> Pos2 {
        self.last.texts.iter().find(|t| t.0.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {:?}", self.texts())).1.center()
    }
    fn texts(&self) -> Vec<&str> {
        self.last.texts.iter().map(|t| &*t.0).collect()
    }
    fn press(&mut self, p: Pos2, button: PointerButton) {
        self.frames(1, vec![Event::PointerMoved(p)]);
        for pressed in [true, false] {
            self.frames(1, vec![Event::PointerButton { pos: p, button, pressed, modifiers: Modifiers::NONE }]);
        }
    }
    fn click(&mut self, text: &str) {
        self.press(self.at(text), PointerButton::Primary);
    }
}

#[test]
fn the_core_draws_it_and_tells_it_what_is_done() {
    let runs = Arc::new(Mutex::new(0));
    let r = runs.clone();
    let l = umodo_thin::run("buys", move || Box::new(Buys { runs: r, ..Default::default() }), Arc::new(NoServices), Arc::new(|| ()));
    let mut t = Try::new(l, json!(["Milk", "Eggs"]));
    assert!(t.sees("Milk") && t.sees("Eggs") && t.sees("so wide: 420"), "{:?}", t.texts());
    assert!(t.says.contains(&Say::Contexts(vec!["buys:buying".into()])));

    // Nothing happens, so the app isn't asked for anything.
    let n = *runs.lock().unwrap();
    t.frames(10, vec![]);
    assert_eq!(*runs.lock().unwrap(), n);

    // What comes of a click or of a key is in the picture of the same frame.
    t.click("Something new");
    t.frames(1, vec![Event::Text("Bread".into())]);
    assert!(t.sees("Bread"));
    t.frames(1, vec![Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert!(t.sees("Bread") && t.sees("Something new"), "{:?}", t.texts());
    assert!(t.says.iter().any(|s| matches!(s, Say::Toast { text, .. } if text == "added")));

    // The menu of the right button, with what is in it.
    t.press(t.at("Milk"), PointerButton::Secondary);
    assert!(t.sees("Remove it"), "{:?}", t.texts());
    t.click("Remove it");
    t.frames(20, vec![]);
    assert!(!t.sees("Milk") && !t.sees("Remove it"), "{:?}", t.texts());

    // A fold, a picture of its own, and a pop-up.
    assert!(!t.sees("what was hidden"));
    t.click("More");
    t.frames(20, vec![]);
    assert!(t.sees("what was hidden"), "{:?}", t.texts());
    let below = t.at("marks: []");
    t.press(pos2(20.0 + 50.0, below.y - 20.0), PointerButton::Primary);
    assert!(t.sees("marks: [50.0]"), "{:?}", t.texts());
    t.click("About");
    t.frames(20, vec![]);
    assert!(t.sees("About this") && t.sees("of things to buy"));
    // Its checkmark.
    t.click(&metalcore::icons::find("check").unwrap().to_string());
    t.frames(20, vec![]);
    assert!(!t.sees("About this"));

    // Another width, and what it is saved with.
    t.wide = 300.0;
    t.frames(2, vec![]);
    assert!(t.sees("so wide: 300"), "{:?}", t.texts());
    t.l.say(ToApp::Save(7));
    let saved = loop {
        if let FromApp::Saved { state, .. } = t.l.from.recv_timeout(Duration::from_secs(20)).unwrap() {
            break state;
        }
    };
    assert_eq!(saved, json!(["Eggs", "Bread"]));
    t.l.say(ToApp::Run(Run { command: "clear".into(), ..Default::default() }));
    t.frames(2, vec![]);
    assert!(!t.sees("Eggs") && t.says.iter().any(|s| matches!(s, Say::Toast { text, .. } if text == "clear did it")));
}

#[test]
fn one_that_breaks_is_gone_and_says_why() {
    struct Bad;
    impl App for Bad {
        fn manifest(&self) -> Manifest {
            Manifest::new("bad", "Bad", "", 0.0, "")
        }
        fn view(&mut self, _: &mut Ui, _: &mut Cx, _: &View) {}
        fn event(&mut self, _: &mut Cx, _: &str, _: &Value) {
            panic!("on purpose");
        }
    }
    let l = umodo_thin::run("bad", || Box::new(Bad), Arc::new(NoServices), Arc::new(|| ()));
    l.say(ToApp::Hello(Hello::default()));
    l.say(ToApp::Event { name: "anything".into(), with: Value::Null });
    let why = loop {
        if let FromApp::Gone(why) = l.from.recv_timeout(Duration::from_secs(20)).unwrap() {
            break why;
        }
    };
    assert_eq!(why, "on purpose");
}

#[test]
fn whoever_watches_sees_where_it_is_stuck() {
    struct Stuck(Arc<AtomicBool>);
    impl App for Stuck {
        fn manifest(&self) -> Manifest {
            Manifest::new("stuck", "Stuck", "", 0.0, "")
        }
        fn view(&mut self, _: &mut Ui, _: &mut Cx, _: &View) {}
        fn event(&mut self, _: &mut Cx, _: &str, _: &Value) {
            while !self.0.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    // What each of its two is at: the one in the core that stands for it, and it itself.
    let at = || pulse::all().iter().filter(|p| p.app == "stuck").map(|p| p.at()).collect::<Vec<_>>();
    let until = |what: &str, f: &dyn Fn() -> bool| {
        let since = Instant::now();
        while !f() {
            assert!(since.elapsed() < Duration::from_secs(10), "never came true: {what}, {:?}", at());
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let end = Arc::new(AtomicBool::new(false));
    let e = end.clone();
    let l = umodo_thin::run("stuck", move || Box::new(Stuck(e)), Arc::new(NoServices), Arc::new(|| ()));
    l.say(ToApp::Hello(Hello::default()));
    // Before the core has said the first thing to it, it has nothing to do either.
    let begun = || pulse::all().iter().any(|p| p.app == "stuck" && !p.worked().is_zero());
    until("both have begun and wait", &|| begun() && at() == [None, None]);
    l.say(ToApp::Event { name: "anything".into(), with: Value::Null });
    until("only the app is at it", &|| matches!(at()[..], [None, Some(_)]));
    let was = at();
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(at(), was);
    end.store(true, SeqCst);
    until("it has gone on", &|| at() == [None, None]);
    drop(l);
    until("nobody is there any more", &|| at().is_empty());
}

#[test]
fn one_that_needs_a_newer_core_isnt_started() {
    struct New;
    impl App for New {
        fn manifest(&self) -> Manifest {
            Manifest { needs: 1000, since: "9.1.0".into(), ..Manifest::new("new", "New", "", 0.0, "") }
        }
        fn view(&mut self, _: &mut Ui, _: &mut Cx, _: &View) {}
    }
    let l = umodo_thin::run("new", || Box::new(New), Arc::new(NoServices), Arc::new(|| ()));
    let FromApp::Gone(why) = l.from.recv_timeout(Duration::from_secs(20)).unwrap() else { panic!() };
    assert_eq!(why, "New needs a newer Umodo: 9.1.0 or later");
}

#[test]
fn an_answer_is_no_reason_to_look_again() {
    /// Asks the core for something each time that it is looked at.
    #[derive(Default)]
    struct Asks {
        later: bool,
        runs: Arc<AtomicUsize>,
        beats: Arc<AtomicUsize>,
    }
    impl App for Asks {
        fn manifest(&self) -> Manifest {
            Manifest::new("asks", "Asks", "", 0.0, "")
        }
        fn view(&mut self, ui: &mut Ui, cx: &mut Cx, _: &View) {
            self.runs.fetch_add(1, SeqCst);
            ui.label(cx.call("anything", Value::Null).unwrap_err());
            if std::mem::take(&mut self.later) {
                cx.beat();
            }
            self.later = ui.add(Btn::new("Later")).clicked();
        }
        fn beat(&mut self, _: &mut Cx) -> Option<f64> {
            self.beats.fetch_add(1, SeqCst);
            None
        }
    }
    let (runs, beats) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let a = Asks { runs: runs.clone(), beats: beats.clone(), ..Default::default() };
    let l = umodo_thin::run("asks", move || Box::new(a), Arc::new(NoServices), Arc::new(|| ()));
    let mut t = Try::new(l, Value::Null);
    assert!(t.sees("There is no \"anything\" here"), "{:?}", t.texts());
    let rest = || std::thread::sleep(Duration::from_millis(200));
    rest();
    let n = runs.load(SeqCst);
    rest();
    assert_eq!(runs.load(SeqCst), n);

    // What a view has changed is taken up at once, though nothing else happens.
    let was = beats.load(SeqCst);
    t.click("Later");
    rest();
    assert_eq!(beats.load(SeqCst), was + 1);
}
