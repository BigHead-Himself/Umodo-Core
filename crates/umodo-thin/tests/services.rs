//! What the core has for all apps, in an app that only says what is to be seen: results as in Explorer, lanes, rows, rules.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::record::HOUR;
use umodo_host::{Drawn, Frame, FromApp, Link, NoServices, Place, ToApp};
use umodo_sdk::color::Color;
use umodo_sdk::explore::{self, Did, Explorer, Explores, InfoKind, Item, Kind, Listed, Saved, Shared, Shown};
use umodo_sdk::kit::{Goal, Period, Scale};
use umodo_sdk::node::{Lane, LaneDid, Span};
use umodo_sdk::parts::kit::{Added, Cell, Head, Lanes, Quick, RowDid, Rows, goal_bars, stack, strip};
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::{Id, Ui};
use umodo_sdk::{Cx, Hello, Manifest, Opened, Part, Run, Say, Section};

struct Try {
    l: Link,
    n: u64,
    parts: Vec<(Part, Rect)>,
    last: Drawn,
    says: Vec<Say>,
    manifest: Manifest,
}

impl Try {
    fn new(l: Link, kind: &str, state: Value, parts: &[(Part, f32)]) -> Try {
        l.say(ToApp::Hello(Hello { quiet: true, now: Some("2026-11-18T14:30:00".into()), ..Default::default() }));
        l.say(ToApp::Open(Opened { area: 7, kind: kind.into(), state }));
        let mut x = 10.0;
        let parts = parts
            .iter()
            .map(|(p, w)| {
                x += w + 10.0;
                (p.clone(), Rect::from_min_size(pos2(x - w - 10.0, 10.0), vec2(*w, 560.0)))
            })
            .collect();
        let mut t = Try { l, n: 0, parts, last: Default::default(), says: vec![], manifest: Default::default() };
        t.frames(3, vec![]);
        t
    }
    fn frames(&mut self, n: usize, mut events: Vec<Event>) {
        for _ in 0..n {
            self.n += 1;
            let places = self.parts.iter().enumerate().map(|(n, (part, rect))| Place { area: 7, since: 7, kind: "explore".into(), part: part.clone(), rect: *rect, clip: *rect, focus: n == 0, room: [0.0; 2], alone: false, flat: false }).collect();
            self.l.say(ToApp::Frame(Frame { window: 1, n: self.n, size: vec2(1400.0, 600.0), ppp: 1.0, time: self.n as f64 / 30.0, focused: true, max_texture: 4096, events: std::mem::take(&mut events), places, drag: None, texts: true, vkc0: false }));
            loop {
                match self.l.from.recv_timeout(Duration::from_secs(30)).expect("an answer") {
                    FromApp::Drawn(d) => {
                        self.says.extend(d.says.iter().cloned());
                        self.last = *d;
                        break;
                    }
                    FromApp::Say(s) => self.says.push(s),
                    FromApp::Ready(m) => self.manifest = *m,
                    FromApp::Gone(why) => panic!("gone: {why}"),
                    _ => (),
                }
            }
        }
    }
    fn texts(&self) -> Vec<&str> {
        self.last.texts.iter().map(|t| &*t.0).collect()
    }
    fn sees(&self, text: &str) -> bool {
        self.last.texts.iter().any(|t| t.0.contains(text))
    }
    fn at(&self, text: &str) -> Pos2 {
        self.last.texts.iter().find(|t| t.0.contains(text)).unwrap_or_else(|| panic!("no {text:?} in {:?}", self.texts())).1.center()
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
    fn icon(&mut self, name: &str) {
        self.click(&metalcore::icons::find(name).unwrap().to_string());
    }
    fn types(&mut self, text: &str) {
        self.frames(1, vec![Event::Text(text.into())]);
    }
    fn key(&mut self, key: egui::Key) {
        self.frames(1, vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        self.frames(1, vec![]);
    }
    fn run(&mut self, command: &str) {
        self.l.say(ToApp::Run(Run { command: command.into(), area: Some(7), ..Default::default() }));
        self.frames(2, vec![]);
    }
    fn saved(&mut self) -> Value {
        self.l.say(ToApp::Save(7));
        loop {
            if let FromApp::Saved { state, .. } = self.l.from.recv_timeout(Duration::from_secs(20)).unwrap() {
                return state;
            }
        }
    }
    fn toasted(&self, text: &str) -> bool {
        self.says.iter().any(|s| matches!(s, Say::Toast { text: t, .. } if t == text))
    }
}

/// What grows in a garden.
struct Garden {
    list: Shared,
    ex: Explores,
    all: Vec<&'static str>,
}

fn garden() -> Box<dyn App> {
    let list = Listed::new(vec![Kind::new("plant", "Plants", "leaf", "What grows")], vec![InfoKind::new("height", "Height", "ruler", Shown::Number("cm".into())), InfoKind::tags()], &[]);
    let list: Shared = Rc::new(RefCell::new(list));
    let l = list.clone();
    let seeks = vec![Saved::new("Plants", "leaf", ViewKind::Table, "@plant", "height"), Saved::new("Beds", "map", ViewKind::Table, "", "").extra("beds")];
    let ex = Explores::new(&["explore"], seeks, move |_| Explorer::new(&l).nothing("Nothing grows", "Sow something.").with_own("beds", "Beds", "map").with_new("Sow", "Something new"));
    Box::new(Garden { list, ex, all: vec!["Apple", "Leek", "Melon"] })
}

impl App for Garden {
    fn manifest(&self) -> Manifest {
        Manifest { areas: vec![explore::area("explore", "Explore", "search", "", &[], &["detail"]).lacks(&["item-copy", "rate-"])], sections: vec![Section::new("detail", "Detail", "info", "")], ..Manifest::new("garden", "Garden", "leaf", 120.0, "") }
    }
    fn open(&mut self, cx: &mut Cx, area: u64, kind: &str, _: &Value) {
        self.ex.open(cx, area, kind);
    }
    fn close(&mut self, _: &mut Cx, area: u64) {
        self.ex.close(area);
    }
    fn save(&self, _: u64) -> Value {
        json!({ "mine": self.all.len() })
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let items = self.all.iter().enumerate().map(|(n, t)| Item::new("plant", format!("plant{n}"), *t, "leaf").info("height", 10 * n + 7)).collect();
        self.list.borrow_mut().set(items);
        if v.section() == "detail" {
            ui.label(format!("chosen: {}", self.ex.active(Some(v.area)).map_or("none".into(), |i| i.title)));
        } else if !self.ex.view(ui, v) {
            ui.label(format!("the {} of its own", self.ex.own(v.area).unwrap()));
        }
        for (area, d) in self.ex.did() {
            match d {
                Did::Open(i, _) => cx.toast("check", format!("{} is open in {area}", i.title)),
                Did::Act(n, _) if n == "new" => self.all.push("Quince"),
                _ => (),
            }
        }
    }
    fn run(&mut self, _: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "to-beds" => self.ex.show(7, "Beds"),
            "to-melon" => self.ex.pick(7, "plant2"),
            _ => return false,
        }
        true
    }
}

#[test]
fn results_are_found_and_shown_by_the_core() {
    let run = || umodo_thin::run("garden", garden, Arc::new(NoServices), Arc::new(|| ()));
    let parts = [(Part::Main, 640.0), (Part::Section("detail".into()), 200.0), (Part::Section("select".into()), 420.0)];
    let mut t = Try::new(run(), "explore", Value::Null, &parts);
    // What every area with results has comes from the core.
    assert!(t.manifest.section("filters").is_some() && t.manifest.section("detail").is_some());
    let has = |c: &str| t.manifest.commands.iter().any(|x| x.name == c);
    assert!(has("item-open") && !has("item-copy") && !has("rate-3"));

    assert!(["Apple", "Leek", "Melon", "chosen: none"].iter().all(|s| t.sees(s)), "{:?}", t.texts());
    t.click("Leek");
    assert!(t.sees("chosen: Leek"), "{:?}", t.texts());
    // A command that the app doesn't know, and one that is its own.
    t.run("item-down");
    assert!(t.sees("chosen: Melon"), "{:?}", t.texts());
    t.run("item-up");
    t.run("item-up");
    assert!(t.sees("chosen: Apple"));
    t.run("to-melon");
    assert!(t.sees("chosen: Melon"));
    // The one under the mouse is meant before the one that is selected.
    t.run("item-open");
    assert!(t.toasted("Leek is open in 7"), "{:?}", t.says);
    // Something new: the button is in the section that the core draws.
    t.click("Sow");
    t.frames(2, vec![]);
    assert!(t.sees("Quince") && t.sees("Apple"), "{:?}", t.texts());
    // What is looked for.
    let find = t.at("Search");
    t.press(find, PointerButton::Primary);
    t.types("melon");
    t.frames(2, vec![]);
    assert!(!t.sees("Apple") && t.sees("Melon"), "{:?}", t.texts());

    // A view of its own, and that it is there again in the next area.
    t.run("to-beds");
    assert!(t.sees("the beds of its own") && !t.sees("Apple"), "{:?}", t.texts());
    let saved = t.saved();
    assert!(saved["custom"] == "beds" && saved["mine"] == 4, "{saved}");
    let t = Try::new(run(), "explore", saved, &parts);
    assert!(t.sees("the beds of its own"), "{:?}", t.texts());
}

/// A bit of everything that has a time, a goal or an order.
struct Kit {
    view: (f64, f64),
    period: Period,
    quick: Quick,
    rules: Vec<(String, bool)>,
    rows: Vec<Vec<String>>,
    said: Vec<String>,
}

const KINDS: [&str; 3] = ["Carrot", "Cabbage", "Chard"];

impl App for Kit {
    fn manifest(&self) -> Manifest {
        Manifest::new("kit", "Kit", "box", 120.0, "")
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, _: &View) {
        let now = cx.now();
        let today = now.local().date();
        if strip(ui, &mut self.period, &Scale::ALL, &now, &|d| d == today, |_| ()) {
            self.said.push(format!("period {}", self.period.scale.name()));
        }
        ui.label(format!("from {}", self.period.day));
        if let Some(Added::Text(t)) = self.quick.show(ui, "quick", "Water the beds 15:00", &[], &[]) {
            self.said.push(format!("line {t}"));
            self.quick.text.clear();
        }
        if let Some(n) = goal_bars(ui, &[Goal { name: "Water".into(), unit: "l".into(), now: 3.0, least: Some(5.0), on: true, ..Default::default() }]) {
            self.said.push(format!("goal {n}"));
        }
        let h = HOUR as f64;
        let span = |id, a: f64, b: f64, text: &str| Span { id, from: a * h, to: b * h, text: text.into(), color: Color::named("accent"), ..Default::default() };
        let lanes = [Lane { title: "Bed 1".into(), spans: vec![span(1, 1.0, 5.0, "digging"), span(2, 6.0, 9.0, "sowing")], ..Default::default() }];
        let done = Lanes::new("lanes", &lanes, &mut self.view, (0.0, 24.0 * h)).now(7.0 * h).show(ui);
        if let Some(LaneDid::Clicked { id, .. }) = done.did {
            self.said.push(format!("span {id}"));
        }
        let fits = |c: usize, s: &str| if c == 0 { KINDS.iter().filter(|k| k.to_lowercase().starts_with(&s.to_lowercase())).map(|k| ("leaf".to_string(), k.to_string(), String::new())).collect() } else { vec![] };
        let cells = [Cell::new("What", 160.0).faint("Add one"), Cell::new("How many", 80.0).number()];
        match (Rows { id: Id::new("rows"), cells: &cells, total: None, fits: &fits }).show(ui, &self.rows) {
            Some(RowDid::Set(r, c, s)) => {
                if r == self.rows.len() {
                    self.rows.push(vec![String::new(); 2]);
                }
                self.rows[r][c] = s;
            }
            Some(RowDid::Fit(r, _, n, _)) => self.said.push(format!("fit {r} {n}")),
            _ => (),
        }
        stack(ui, "rules", &mut self.rules, "rule", |r| &mut r.1, |r| Head { icon: "funnel".into(), title: r.0.clone(), ..Default::default() }, |ui, _, r| { ui.label(format!("what {} does", r.0)); false }, || ("Another".into(), true));
        ui.label(self.said.join(", "));
    }
}

#[test]
fn what_has_a_time_or_an_order_is_drawn_by_the_core() {
    let app = || -> Box<dyn App> {
        let h = HOUR as f64;
        Box::new(Kit { view: (0.0, 12.0 * h), period: Period::new(Scale::Day, jiff::civil::date(2026, 11, 18)), quick: Default::default(), rules: vec![("First".into(), true), ("Second".into(), false)], rows: vec![vec!["Carrot".into(), "3".into()]], said: vec![] })
    };
    let l = umodo_thin::run("kit", app, Arc::new(NoServices), Arc::new(|| ()));
    let mut t = Try::new(l, "explore", Value::Null, &[(Part::Main, 700.0)]);
    assert!(["from 2026-11-18", "Water", "digging", "sowing", "Carrot", "First", "Second"].iter().all(|s| t.sees(s)), "{:?}", t.texts());
    t.click("Week");
    assert!(t.sees("period week"), "{:?}", t.texts());
    t.click("sowing");
    assert!(t.sees("span 2"), "{:?}", t.texts());
    t.click("Water the beds");
    t.types("Weed 9:00");
    t.key(egui::Key::Enter);
    assert!(t.sees("line Weed 9:00") && t.sees("Water the beds"), "{:?}", t.texts());
    // What fits is asked for while somebody types.
    t.click("Add one");
    t.types("ca");
    t.frames(3, vec![]);
    assert!(t.sees("Cabbage") && !t.sees("Chard"), "{:?}", t.texts());
    t.key(egui::Key::Escape);
    // A rule is opened, another one is added.
    assert!(!t.sees("what First does"));
    t.click("First");
    t.frames(20, vec![]);
    assert!(t.sees("what First does"), "{:?}", t.texts());
    t.click("Add a rule");
    t.frames(20, vec![]);
    assert!(t.sees("Another") && !t.sees("what Second does"), "{:?}", t.texts());
    t.icon("x");
}
