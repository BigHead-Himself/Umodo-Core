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
use umodo_sdk::node::{Group, Lane, LaneDid, Span};
use umodo_sdk::emath::Align2;
use umodo_sdk::parts::board::{Board, Drawing, board, drawing};
use umodo_sdk::parts::kit::{Added, Cell, Head, Lanes, Quick, RowDid, Rows, Stay, Top, WeekDid, Weeks, goal_bars, stack, strip};
use umodo_sdk::parts::play::{Film, Link as Goes, Player, Reader, film, reader};
use umodo_sdk::parts::{self, Columns, Field, Month, Pop, Reel, Setv, Slide, pop, show, split};
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::{Back, Id, Sense, Ui};
use umodo_sdk::{Cx, Hello, Input, Load, Manifest, Opened, Part, Run, Say, Section};

struct Try {
    l: Link,
    n: u64,
    parts: Vec<(Part, Rect)>,
    last: Drawn,
    says: Vec<Say>,
    manifest: Manifest,
    /// What the mouse carries.
    carry: Option<Load>,
    /// It lies on a canvas, which looks here.
    eye: Option<[f64; 3]>,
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
        let mut t = Try { l, n: 0, parts, last: Default::default(), says: vec![], manifest: Default::default(), carry: None, eye: None };
        t.frames(3, vec![]);
        t
    }
    fn frames(&mut self, n: usize, mut events: Vec<Event>) {
        for _ in 0..n {
            self.n += 1;
            let places = self.parts.iter().enumerate().map(|(n, (part, rect))| Place { area: 7, since: 7, kind: "explore".into(), part: part.clone(), rect: *rect, clip: *rect, focus: n == 0, room: [0.0; 2], alone: false, flat: false, eye: self.eye, still: false }).collect();
            self.l.say(ToApp::Frame(Frame { window: 1, n: self.n, size: vec2(1400.0, 600.0), ppp: 1.0, time: self.n as f64 / 30.0, focused: true, max_texture: 4096, events: std::mem::take(&mut events), places, drag: self.carry.clone(), let_go: false, texts: true, vkc0: false }));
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
    /// With the button held from one place to another, in some steps.
    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frames(1, vec![Event::PointerMoved(from)]);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frames(1, vec![button(from, true)]);
        for n in 1..=6 {
            self.frames(1, vec![Event::PointerMoved(from + (to - from) * (n as f32 / 6.0))]);
        }
        self.frames(2, vec![button(to, false)]);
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

/// Days, and what is on them.
#[derive(Default)]
struct Diary {
    month: jiff::civil::Date,
    days: Option<(jiff::civil::Date, jiff::civil::Date)>,
    view: (f64, f64),
    /// The one whose name is being changed, and that name.
    open: Option<(u64, String)>,
    hidden: bool,
    size: f64,
    kept: f64,
    said: Vec<String>,
}

impl App for Diary {
    fn manifest(&self) -> Manifest {
        Manifest { sections: vec![Section::new("weeks", "Weeks", "calendar", ""), Section::new("side", "Side", "info", "")], ..Manifest::new("diary", "Diary", "calendar", 120.0, "") }
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let d = |n| jiff::civil::date(2026, 11, n);
        let h = HOUR as f64;
        match v.section() {
            "side" => {
                let b = Month::new(&mut self.month, cx.now().local().date()).drags().full([(d(20), 0.5)]);
                let b = if let Some((a, b2)) = self.days { b.chosen(a, b2) } else { b };
                if let Some(x) = b.show(ui) {
                    self.days = Some(x);
                }
                ui.label(format!("month {} days {:?}", self.month, self.days.map(|d| (d.0.to_string(), d.1.to_string()))));
                let mut seen = !self.hidden;
                let r = show::line("Birthdays").dot(Color::hue(20.0)).dim(self.hidden).show_with(ui, |ui| umodo_sdk::parts::eye(ui, &mut seen, "Show it").clicked());
                if r.inner {
                    self.hidden = !seen;
                } else if r.response.clicked() {
                    self.said.push("only birthdays".into());
                }
                let r = ui.add(Slide::new(&mut self.size, 0.0, 100.0).name("size"));
                if r.settled() {
                    self.kept = self.size;
                    self.said.push("kept".into());
                }
                ui.label(format!("writing: {}", ui.ctx().is_writing()));
                ui.label(self.said.join(", "));
            }
            "weeks" => {
                let stays = vec![
                    Stay { id: 1, from: d(17), to: d(19), text: "Fair".into(), ..Default::default() },
                    Stay { id: 2, from: d(18), to: d(18), at: "15:00".into(), text: "Dentist".into(), ..Default::default() },
                ];
                let done = Weeks::new("weeks", &mut self.month, d(18), stays).show(ui);
                match done.did {
                    Some(WeekDid::Moved { id, by }) => self.said.push(format!("{id} moved by {by}")),
                    Some(WeekDid::Clicked(id)) => self.said.push(format!("{id} clicked")),
                    Some(WeekDid::Open(d)) => self.said.push(format!("{d} opened")),
                    _ => (),
                }
            }
            _ => {
                let span = |id, a: f64, b: f64, text: &str| Span { id, from: a * h, to: b * h, text: text.into(), ..Default::default() };
                let lanes: Vec<Lane> = (17..20).map(|n| Lane { title: format!("Day {n}"), spans: if n == 18 { vec![span(5, 9.0, 12.0, "digging")] } else { vec![] }, side: if n == 17 { vec![span(0, 8.0, 10.0, "what was")] } else { vec![] }, ..Default::default() }).collect();
                let tops = vec![Top { id: 9, from: -1, to: 1, text: "Holidays".into(), ..Default::default() }];
                let done = Lanes::new("days", &lanes, &mut self.view, (0.0, 24.0 * h)).down(true).hours().edit(h / 4.0).tops(tops).name_tip("Only this day").takes(&["task"], h).show(ui);
                match done.did {
                    Some(LaneDid::Top { id, by }) => self.said.push(format!("{id} goes {by} days on")),
                    Some(LaneDid::AboveDouble { lane }) => self.said.push(format!("above {lane}")),
                    Some(LaneDid::Head(lane)) => self.said.push(format!("head {lane}")),
                    Some(LaneDid::Double { id, .. }) => self.open = Some((id, String::new())),
                    _ => (),
                }
                if let Some((lane, at, load)) = done.dropped {
                    self.said.push(format!("{} at {} in {lane}", load.text, at / h));
                }
                if let Some((id, mut name)) = self.open.take() {
                    let p = Pop::long("name", "pencil", "Its name").beside(&done.response, id).show(ui.ctx(), |ui| Field::new(&mut name).first().faint("Name").show(ui).entered);
                    if p.inner {
                        self.said.push(format!("named {name}"));
                    } else if p.ended.is_none() {
                        self.open = Some((id, name));
                    }
                }
            }
        }
    }
}

#[test]
fn days_are_drawn_by_the_core() {
    let app = || -> Box<dyn App> { Box::new(Diary { month: jiff::civil::date(2026, 11, 1), view: (6.0 * HOUR as f64, 20.0 * HOUR as f64), ..Default::default() }) };
    let parts = [(Part::Main, 420.0), (Part::Section("weeks".into()), 620.0), (Part::Section("side".into()), 280.0)];
    let mut t = Try::new(umodo_thin::run("diary", app, Arc::new(NoServices), Arc::new(|| ())), "explore", Value::Null, &parts);
    let within = |t: &Try, n: usize, text: &str| {
        let r = t.parts[n].1;
        t.last.texts.iter().filter(|x| x.0 == text && r.contains_rect(x.1)).map(|x| x.1.center()).next().unwrap_or_else(|| panic!("no {text:?} in {:?}", t.texts()))
    };

    // ----- a month at the side
    assert!(t.sees("November 2026") && t.sees("month 2026-11-01 days None"), "{:?}", t.texts());
    let (a, b) = (within(&t, 2, "10"), within(&t, 2, "12"));
    t.press(a, PointerButton::Primary);
    assert!(t.sees(r#"days Some(("2026-11-10", "2026-11-10"))"#), "{:?}", t.texts());
    t.drag(b, a);
    assert!(t.sees(r#"days Some(("2026-11-10", "2026-11-12"))"#), "{:?}", t.texts());

    // ----- weeks: what goes on for days is one bar, and it can be carried to other days
    assert!(t.sees("Fair") && t.sees("Dentist"), "{:?}", t.texts());
    t.click("Dentist");
    assert!(t.sees("2 clicked"), "{:?}", t.texts());
    let col = within(&t, 1, "24").x - within(&t, 1, "23").x;
    let from = t.at("Fair");
    t.drag(from, from + vec2(col, 0.0));
    assert!(t.sees("1 moved by 1"), "{:?}", t.texts());
    let day = within(&t, 1, "24");
    t.press(day, PointerButton::Primary);
    assert!(t.sees("2026-11-24 opened"), "{:?}", t.texts());

    // ----- days beside each other, with what takes all of one above them
    assert!(t.sees("Day 17") && t.sees("digging") && !t.sees("what was"), "{:?}", t.texts());
    t.click("Day 19");
    assert!(t.sees("head 2"), "{:?}", t.texts());
    let wide = t.at("Day 18").x - t.at("Day 17").x;
    let from = t.at("Holidays");
    t.drag(from, from + vec2(wide, 0.0));
    assert!(t.sees("9 goes 1 days on"), "{:?}", t.texts());
    let above = pos2(t.at("Day 19").x, t.at("Holidays").y);
    t.press(above, PointerButton::Primary);
    t.press(above, PointerButton::Primary);
    assert!(t.sees("above 2"), "{:?}", t.texts());
    // What is carried there goes to the moment under the mouse.
    let nine = t.at("digging");
    t.carry = Some(Load { kind: "task".into(), text: "Rake".into(), ..Default::default() });
    let to = pos2(t.at("Day 17").x, nine.y + 200.0);
    t.drag(nine + vec2(0.0, 100.0), to);
    t.carry = None;
    t.frames(1, vec![]);
    assert!(t.texts().iter().any(|s| s.contains("Rake at ") && s.contains(" in 0")), "{:?}", t.texts());

    // ----- a pop-up beside one of them, whose field has the keyboard at once
    for _ in 0..2 {
        t.press(nine, PointerButton::Primary);
    }
    t.frames(4, vec![]);
    let title = t.at("Its name");
    assert!((title.x - nine.x).abs() < 260.0 && title.x > nine.x, "{title:?} {nine:?}");
    t.types("Spade");
    t.frames(2, vec![]);
    assert!(t.sees("Spade"), "{:?}", t.texts());
    assert!(t.sees("writing: true"), "also in another part: {:?}", t.texts());
    t.key(egui::Key::Enter);
    t.frames(2, vec![]);
    assert!(t.sees("named Spade") && !t.sees("Its name") && t.sees("writing: false"), "{:?}", t.texts());

    // ----- a line with an eye, and a slider whose value is kept once it is let go
    t.icon("eye");
    assert!(!t.sees("only birthdays"), "{:?}", t.texts());
    t.icon("eye-off");
    t.click("Birthdays");
    assert!(t.sees("only birthdays"), "{:?}", t.texts());
    assert!(!t.sees("kept"));
    let bar = t.parts[2].1;
    let y = (t.at("Birthdays").y + t.at("writing").y) / 2.0;
    t.drag(pos2(bar.min.x + 20.0, y), pos2(bar.min.x + 150.0, y));
    assert_eq!(t.texts().iter().filter(|s| s.contains("kept")).map(|s| s.matches("kept").count()).sum::<usize>(), 1, "{:?}", t.texts());
}

// ----- a day in a gym: a clock, cards that are carried from day to day, a list of days without an end -------------------------

struct Gym {
    until: std::time::Instant,
    days: [Vec<&'static str>; 3],
    menu: Option<&'static str>,
    note: String,
    typed: String,
    row: Option<usize>,
    /// The day in the middle of the list, and the one that was pressed.
    at: (i64, i64, i64),
    pressed: i64,
    first: i64,
    runs: usize,
    said: Vec<String>,
}

impl App for Gym {
    fn manifest(&self) -> Manifest {
        Manifest { sections: vec![Section::new("plan", "Plan", "calendar", ""), Section::new("days", "Days", "list", "")], ..Manifest::new("gym", "Gym", "dumbbell", 5.0, "") }
    }
    fn open(&mut self, _: &mut Cx, _: u64, _: &str, _: &Value) {
        self.first = 1;
    }
    fn view(&mut self, ui: &mut Ui, _: &mut Cx, v: &View) {
        match v.section() {
            "plan" => {
                let mut menu = None;
                let to = Columns::new(150.0).lit(1).takes(&["exercise"]).show(ui, "days", 3, |ui, n| {
                    ui.strong_text(&format!("Day {n}"));
                    for x in &self.days[n] {
                        let r = show::line(*x).icon("dumbbell").more("3 sets of 12, with 32 kg and a pause of 1:30").foot("Back").right("7").card().drag().show(ui);
                        r.carries(Load { kind: "exercise".into(), text: x.to_string(), ..Default::default() });
                        if r.secondary_clicked() {
                            menu = Some(*x);
                        }
                        if self.menu == Some(*x) || menu == Some(*x) {
                            pop::context_menu(&r, |ui| if pop::menu_item(ui, "x", &format!("Without {x}"), "").clicked() { self.said.push(format!("no {x}")) });
                        }
                    }
                });
                self.menu = menu.or(self.menu);
                if let Some((n, load)) = to {
                    self.days.iter_mut().for_each(|d| d.retain(|x| *x != load.text));
                    self.days[n].push(["Row", "Press", "Squat"].into_iter().find(|x| *x == load.text).unwrap());
                }
            }
            "days" => {
                let done = Reel::new("days", self.first, 300).guess(50.0).show(ui, |ui, n| {
                    for k in 0..=(n % 4) {
                        ui.label(format!("{n}.{k}"));
                    }
                });
                if let Some(d) = done {
                    self.at = (d.first, d.mid, d.last);
                    self.pressed = d.pressed.unwrap_or(self.pressed);
                }
            }
            _ => {
                self.runs += 1;
                let left = (self.until - std::time::Instant::now()).as_millis() as i64 - std::time::Instant::now().saturating_duration_since(self.until).as_millis() as i64;
                show::Clock::left(left).ring(120.0, 3000).says("Pause").over("It is over").show(ui);
                show::Clock::up(61_000).show(ui);
                show::Clock::at(3_723_000).show(ui);
                if let Some(s) = parts::later(ui, "note", &self.note, |f| f.faint("Note")) {
                    self.said.push(format!("note {s}"));
                    self.note = s;
                }
                for d in "0123456789".chars() {
                    if ui.typed(&d.to_string()) {
                        self.typed.push(d);
                    }
                }
                let cells = [Cell::new("Set", 1.0).says()];
                let rows = vec![vec!["first".to_string()], vec!["second".to_string()]];
                if let Some(RowDid::Over(n)) = (Rows { id: Id::new("sets"), cells: &cells, total: None, fits: &|_, _| vec![] }).show(ui, &rows) {
                    self.row = n;
                }
                ui.label(format!("typed {}", self.typed));
                ui.label(format!("over {:?}", self.row));
                ui.label(format!("day {} pressed {}", self.at.1, self.pressed));
                ui.label(format!("runs {}", self.runs));
                ui.label(self.said.join(", "));
            }
        }
    }
    fn run(&mut self, _: &mut Cx, _: &Run) -> bool {
        self.first = -20;
        true
    }
}

#[test]
fn a_clock_columns_and_a_list_without_an_end() {
    let app = || -> Box<dyn App> { Box::new(Gym { until: std::time::Instant::now() + Duration::from_millis(2500), days: [vec!["Row"], vec!["Press"], vec!["Squat"]], menu: None, note: String::new(), typed: String::new(), row: None, at: (0, 0, 0), pressed: 0, first: 1, runs: 0, said: vec![] }) };
    let parts = [(Part::Main, 380.0), (Part::Section("plan".into()), 620.0), (Part::Section("days".into()), 300.0)];
    let mut t = Try::new(umodo_thin::run("gym", app, Arc::new(NoServices), Arc::new(|| ())), "explore", Value::Null, &parts);

    // ----- the clock goes on without the app
    assert!(t.sees("Pause") && t.sees("1:02:03") && !t.sees("It is over"), "{:?}", t.texts());
    assert!(t.sees("1:01") || t.sees("1:02"), "{:?}", t.texts());
    let runs = |t: &Try| t.texts().iter().find_map(|s| s.strip_prefix("runs ").and_then(|n| n.parse::<usize>().ok())).unwrap();
    let before = runs(&t);
    std::thread::sleep(Duration::from_millis(2600));
    t.frames(1, vec![]);
    assert!(t.sees("It is over") && t.sees("0:00") && t.sees("1:03"), "{:?}", t.texts());
    assert_eq!(runs(&t), before, "nobody asked the app");

    // ----- cards are carried from one day to another, and say more than their name
    let x = |t: &Try, s: &str| t.at(s).x;
    assert!(t.texts().iter().any(|s| s.starts_with("3 sets of 12")) && t.sees("Back"), "{:?}", t.texts());
    assert!(x(&t, "Row") < x(&t, "Press") && x(&t, "Press") < x(&t, "Squat"));
    let (from, to) = (t.at("Row"), pos2(x(&t, "Squat"), 400.0));
    t.carry = Some(Load { kind: "exercise".into(), text: "Row".into(), ..Default::default() });
    t.drag(from, to);
    t.carry = None;
    t.frames(2, vec![]);
    assert!((x(&t, "Row") - x(&t, "Squat")).abs() < 20.0, "{:?} {:?}", t.at("Row"), t.at("Squat"));
    // A menu that is only there once the app knows what was clicked.
    let at = t.at("Press");
    t.press(at, PointerButton::Secondary);
    t.frames(1, vec![]);
    t.click("Without Press");
    assert!(t.sees("no Press"), "{:?}", t.texts());

    // ----- a field that counts once it is left, and numbers that are typed beside it
    t.click("Note");
    t.types("7 kg");
    assert!(!t.texts().iter().any(|s| s.starts_with("note") || s.contains("note 7")), "{:?}", t.texts());
    t.key(egui::Key::Enter);
    t.frames(2, vec![]);
    assert!(t.sees("no Press, note 7 kg") && t.sees("typed "), "{:?}", t.texts());
    t.types("12");
    assert!(t.sees("typed 12"), "{:?}", t.texts());
    let row = t.at("second");
    t.frames(1, vec![Event::PointerMoved(row)]);
    t.frames(1, vec![]);
    assert!(t.sees("over Some(1)"), "{:?}", t.texts());

    // ----- only the days in sight are there, however many there are
    let days = |t: &Try| { let r = t.parts[2].1; let mut l: Vec<(i64, f32)> = t.last.texts.iter().filter(|x| r.contains(x.1.center()) && x.0.ends_with(".0")).map(|x| (x.0.trim_end_matches(".0").parse().unwrap(), x.1.min.y)).collect(); l.sort_by_key(|d| d.0); l };
    let l = days(&t);
    assert!(l[0].0 == 1 && l.len() < 20, "{l:?}");
    let mid = t.parts[2].1.center();
    let wheel = |t: &mut Try, by: f32| {
        t.frames(1, vec![Event::PointerMoved(mid), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, by), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
        t.frames(20, vec![]);
    };
    wheel(&mut t, -3000.0);
    let l = days(&t);
    assert!(l[0].0 > 20 && l.windows(2).all(|w| w[1].0 == w[0].0 + 1), "{l:?}");
    // Upwards, days come that were never seen: what is in sight goes down evenly.
    let (n, y) = l[1];
    wheel(&mut t, 120.0);
    let now = days(&t).iter().find(|d| d.0 == n).map(|d| d.1).unwrap();
    assert!((now - y - 120.0).abs() < 2.0, "{y} -> {now}");
    // Days that come in front of them don't move them.
    let l = days(&t);
    t.run("more");
    t.frames(3, vec![]);
    assert_eq!(days(&t), l);
    t.press(mid, PointerButton::Primary);
    let said = t.texts().iter().find(|s| s.starts_with("day ")).unwrap().to_string();
    let n: Vec<i64> = said.split(' ').filter_map(|w| w.parse().ok()).collect();
    assert!(n[0] == n[1] && l.iter().any(|d| d.0 == n[0]), "{said} {l:?}");
}

// ----- a talk that is played back beside what was written about it -------------------------------------------------------------

struct Talk {
    play: Player,
    view: (f64, f64),
    sure: usize,
    runs: usize,
    said: Vec<String>,
}

impl App for Talk {
    fn manifest(&self) -> Manifest {
        Manifest { sections: vec![Section::new("text", "Text", "file-text", "")], ..Manifest::new("talk", "Talk", "mic", 160.0, "") }
    }
    fn view(&mut self, ui: &mut Ui, _: &mut Cx, v: &View) {
        let s = 1e6;
        if v.section() == "text" {
            self.runs += 1;
            let text = "# A title\n\nFirst this. Then that.\n\nAt last the end.".to_string();
            let link = |line, from, to, at| Goes { line, from, to, at: Some(at), tip: format!("at {at}") };
            let links = vec![link(2, 0, 11, 1.0), link(2, 12, 22, 20.0), link(4, 0, 16, 40.0)];
            let done = self.play.clone().show(ui, |ui| ui.group(Group::default().how("col").high(300.0), |ui| reader(ui, Reader { text, links, stays: 12.0, ..Default::default() })).inner);
            if let Some(n) = done {
                self.play.go([1.0, 20.0, 40.0][n]);
                self.said.push(format!("link {n}"));
            }
            ui.add_enabled_ui(self.sure < 9, |ui| {
                Setv::new("gauge", "Effort").steps(ui, &mut self.sure, &["low".into(), "high".into(), "most".into()], 1);
            });
            ui.label(format!("effort {}", self.sure));
            ui.label(format!("at {:.0} on {}", self.play.at(), self.play.is_on()));
            ui.label(format!("runs {}", self.runs));
            return drop(ui.label(self.said.join(", ")));
        }
        self.play.clone().show(ui, |ui| {
            ui.group(Group::default().how("col").high(300.0), |ui| {
                split(ui, "two", &[1.0, 1.0], 100.0, |ui, n| {
                    if n == 0 {
                        ui.label("left of it");
                    } else if film(ui, Film { says: vec![(0.0, 5.0, "hello".into()), (20.0, 25.0, "and there".into())], text: "No pictures".into(), icon: "image-off".into(), ..Default::default() }).clicked() {
                        self.play.play(!self.play.is_on());
                    }
                })
            });
            let words = (0..60u64).map(|n| Span { id: n, from: n as f64 * s, to: (n as f64 + 0.9) * s, text: format!("word{n}"), ..Default::default() }).collect();
            let lanes = [Lane { title: "Voice".into(), high: 24.0, spans: words, fixed: true, ..Default::default() }];
            match Lanes::new("lanes", &lanes, &mut self.view, (0.0, 60.0 * s)).plays().played().show(ui).did {
                Some(LaneDid::Clicked { id, .. }) => self.play.go(id as f64),
                Some(LaneDid::Empty { at, .. } | LaneDid::Ruler(at)) => self.play.go(at / s),
                _ => (),
            }
        });
        let mut more = false;
        self.play.strip(ui, true, 32.0, |ui| more = ui.add(parts::Btn::new("").icon("film").tip("More")).clicked());
        if more {
            self.said.push("more".into());
        }
    }
}

#[test]
fn what_plays_goes_on_without_the_app() {
    let app = || -> Box<dyn App> { Box::new(Talk { play: Player::new(60.0), view: (0.0, 10e6), sure: 1, runs: 0, said: vec![] }) };
    let parts = [(Part::Main, 760.0), (Part::Section("text".into()), 420.0)];
    let mut t = Try::new(umodo_thin::run("talk", app, Arc::new(NoServices), Arc::new(|| ())), "explore", Value::Null, &parts);
    assert!(t.sees("0:00 of 1:00") && t.sees("hello") && t.sees("word0") && !t.sees("word30"), "{:?}", t.texts());
    assert!(t.sees("First this.") && t.sees("A title"), "{:?}", t.texts());
    let runs = |t: &Try| t.texts().iter().find_map(|s| s.strip_prefix("runs ").and_then(|n| n.parse::<usize>().ok())).unwrap();

    // ----- it plays, and nobody asks the app
    t.icon("play");
    assert!(t.sees("on true"), "{:?}", t.texts());
    let before = runs(&t);
    std::thread::sleep(Duration::from_millis(1100));
    t.frames(1, vec![]);
    assert!(t.sees("0:01 of 1:00"), "{:?}", t.texts());
    assert_eq!(runs(&t), before, "nobody asked the app");
    t.icon("pause");
    assert!(t.sees("on false"), "{:?}", t.texts());

    // ----- a sentence of the text leads to its moment, and everything else goes there
    t.click("At last the end.");
    t.frames(2, vec![]);
    assert!(t.sees("link 2") && t.sees("0:40 of 1:00") && t.sees("word40") && !t.sees("word0"), "{:?}", t.texts());
    // A word leads to where it was said.
    t.click("word42");
    t.frames(2, vec![]);
    assert!(t.sees("0:42 of 1:00"), "{:?}", t.texts());
    t.icon("film");
    assert!(t.sees("more"), "{:?}", t.texts());

    // ----- two columns whose edge can be dragged
    let (left, film) = (t.at("left of it"), t.at("No pictures"));
    let edge = (t.parts[0].1.min.x + t.parts[0].1.max.x) / 2.0;
    t.drag(pos2(edge, 200.0), pos2(edge - 120.0, 200.0));
    t.frames(2, vec![]);
    assert!((t.at("left of it") - left).length() < 2.0 && film.x - t.at("No pictures").x > 40.0, "{film:?} {:?}", t.at("No pictures"));

    // ----- a slider over names
    assert!(t.sees("high") && t.sees("effort 1"));
    let y = t.at("Effort").y;
    let r = t.parts[1].1;
    let name = t.at("high").x;
    t.drag(pos2((r.min.x + name) / 2.0 + 10.0, y), pos2(name - 30.0, y));
    t.frames(2, vec![]);
    assert!(t.sees("most") && t.sees("effort 2"), "{:?}", t.texts());
}

// ----- a board that hears what is done on it, with a drawdoo ------------------------------------------------------------------

#[derive(Default)]
struct Paper {
    heard: Vec<String>,
    at: [f32; 2],
    note: String,
    zoom: f64,
}

const RED: Color = Color::from_rgb(250, 0, 0);

impl App for Paper {
    fn manifest(&self) -> Manifest {
        Manifest { sections: vec![Section::new("note", "Note", "type", "")], ..Manifest::new("paper", "Paper", "pencil", 200.0, "") }
    }
    fn view(&mut self, ui: &mut Ui, _: &mut Cx, v: &View) {
        if v.section() == "note" {
            return drop(Field::new(&mut self.note).tip("A note").faint("A note").show(ui));
        }
        let r = board(ui, "paper");
        for i in r.input() {
            self.heard.push(match i {
                Input::Move(at) => {
                    self.at = at;
                    continue;
                }
                Input::Button { button, down, held, .. } => format!("{button} {down} {}", held.shift),
                Input::Key { key, down, held } => format!("{key} {down} {}", held.ctrl),
                Input::Wheel(by, _) => {
                    self.zoom *= 2.0;
                    format!("wheel {}", by[1])
                }
                Input::Held(h) => format!("held {} {}", h.ctrl, h.shift),
                i => format!("{i:?}"),
            });
        }
        r.wants(Board::default().keys("A Ctrl+Z Escape Ctrl+C").lets(v.eye.is_some()));
        r.fill(|ui| {
            let d = Drawing { middle: [0.0, 0.0], zoom: self.zoom, ground: Color::from_rgb(30, 30, 30), ..Default::default() };
            let square = json!({"object": "shape", "points": [[-20, -20], [20, -20], [20, 20], [-20, 20]], "closed": true, "curve": 0, "width": 2, "color": "#fa0000", "fill": "#fa0000"});
            drawing(ui, "all", d, |d| {
                d.object(1, &square.to_string().into());
                // Something that it doesn't understand is no reason to draw nothing.
                d.object(2, &"{".to_string().into());
            });
            ui.allocate_exact_size(umodo_sdk::emath::Vec2::ZERO, Sense::hover());
            let p = ui.painter();
            let back = Back { fill: Color::from_rgb(0, 0, 250), line: RED, round: 4.0, pad: [6.0, 3.0] };
            let c = Color::from_rgb(255, 255, 255);
            let font = umodo_sdk::color::theme().font();
            p.note(umodo_sdk::emath::pos2(10.0, 8.0), Align2::LEFT_TOP, format!("{:.0} {:.0}", self.at[0], self.at[1]), font.clone(), c, 300.0, back.clone());
            if let Some([x, y, zoom]) = v.eye {
                p.note(umodo_sdk::emath::pos2(10.0, 200.0), Align2::LEFT_TOP, format!("looks at {x} {y}, {zoom} times as large"), font.clone(), c, 300.0, back.clone());
            }
            p.note(umodo_sdk::emath::pos2(10.0, 400.0), Align2::LEFT_TOP, self.heard.join(" / "), font, c, 300.0, back);
        });
    }
}

#[test]
fn a_board_hears_what_is_done_on_it() {
    let app = || -> Box<dyn App> { Box::new(Paper { zoom: 1.0, ..Default::default() }) };
    let parts = [(Part::Main, 600.0), (Part::Section("note".into()), 300.0)];
    let mut t = Try::new(umodo_thin::run("paper", app, Arc::new(NoServices), Arc::new(|| ())), "explore", Value::Null, &parts);
    let mid = t.parts[0].1.center();
    // How far the red of the drawdoo goes.
    let red = |t: &Try| {
        let mut r = Rect::NOTHING;
        t.last.base.iter().flat_map(|c| &c.mesh.vertices).filter(|v| v.color == egui::Color32::from_rgb(250, 0, 0) && (v.pos.y - mid.y).abs() < 100.0 && (v.pos.x - mid.x).abs() < 100.0).for_each(|v| r.extend_with(v.pos));
        r
    };
    let r = red(&t);
    assert!((r.center() - mid).length() < 1.0 && (38.0..46.0).contains(&r.width()) && (38.0..46.0).contains(&r.height()), "{r:?} around {mid:?}");

    // ----- the mouse: what it does is in the same picture
    let heard = |t: &mut Try| {
        let l = t.texts().iter().find(|s| s.contains(" / ") || s.contains("true") || s.contains("held")).map(|s| s.to_string()).unwrap_or_default();
        l
    };
    let p = t.parts[0].1.min + vec2(100.0, 50.0);
    t.frames(1, vec![Event::PointerMoved(p)]);
    assert!(t.sees("100 50"), "{:?}", t.texts());
    let button = |pos, button, pressed, modifiers| Event::PointerButton { pos, button, pressed, modifiers };
    t.frames(1, vec![button(p, PointerButton::Primary, true, Modifiers::NONE)]);
    assert_eq!(heard(&mut t), "left true false");
    // With a button held, it is heard beyond the edge too.
    let out = t.parts[1].1.center();
    t.frames(1, vec![Event::PointerMoved(out)]);
    assert!(t.sees(&format!("{:.0} {:.0}", out.x - t.parts[0].1.min.x, out.y - t.parts[0].1.min.y)), "{:?}", t.texts());
    t.frames(2, vec![button(out, PointerButton::Primary, false, Modifiers::NONE)]);
    assert_eq!(heard(&mut t), "left true false / left false false / Gone");
    // Without one, it isn't.
    t.frames(1, vec![Event::PointerMoved(out + vec2(5.0, 5.0))]);
    assert!(!t.sees(&format!("{:.0} {:.0}", out.x + 5.0 - t.parts[0].1.min.x, out.y + 5.0 - t.parts[0].1.min.y)), "{:?}", t.texts());
    t.frames(1, vec![Event::PointerMoved(p), Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
    assert!(heard(&mut t).ends_with("Gone / wheel 40"), "{:?}", t.texts());
    let r2 = red(&t);
    assert!(r2.width() > r.width() * 1.7 && (r2.center() - mid).length() < 1.0, "{r:?} {r2:?}");

    // ----- keys: those that it wants, and what is held. Hotkeys get the others
    let key = |key, pressed, modifiers| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    t.frames(1, vec![key(egui::Key::A, true, Modifiers::NONE), key(egui::Key::B, true, Modifiers::NONE), key(egui::Key::Z, true, Modifiers::NONE)]);
    assert!(heard(&mut t).ends_with("wheel 40 / A true false"), "{:?}", t.texts());
    assert_eq!(t.last.keys.iter().map(|k| k.0).collect::<Vec<_>>(), [egui::Key::B, egui::Key::Z]);
    t.frames(1, vec![key(egui::Key::A, false, Modifiers::NONE), key(egui::Key::Z, true, ctrl), Event::Copy, Event::Cut]);
    assert!(heard(&mut t).contains("A false false / Z true true / Copy") && !t.sees("Cut"), "{:?}", t.texts());

    // ----- what is held is let go when the keys go elsewhere, and what is typed there isn't heard
    t.frames(1, vec![key(egui::Key::A, true, Modifiers::NONE)]);
    t.click("A note");
    t.frames(1, vec![]);
    let before = heard(&mut t);
    assert!(before.contains("A true false") && before.rfind("A false false") > before.rfind("A true false"), "{before}");
    t.frames(2, vec![key(egui::Key::A, true, Modifiers::NONE), Event::Text("a".into())]);
    assert_eq!(heard(&mut t), before);
    assert!(t.texts().contains(&"a") && t.last.typing, "{:?}", t.texts());
    // A click on the board gets them back.
    t.press(p, PointerButton::Secondary);
    t.frames(1, vec![key(egui::Key::A, true, Modifiers::NONE)]);
    assert!(heard(&mut t).ends_with("right true false / right false false / A true false"), "{:?}", t.texts());

    // ----- on a canvas: where that looks is in the same picture, and the wheel is for the canvas
    let before = heard(&mut t);
    for eye in [[30.0, -20.0, 0.5], [31.0, -20.0, 0.5]] {
        t.eye = Some(eye);
        t.frames(1, vec![]);
        assert!(t.sees(&format!("looks at {} -20, 0.5 times as large", eye[0])), "{:?}", t.texts());
    }
    t.frames(1, vec![Event::PointerMoved(p), Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 20.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
    assert!(heard(&mut t) == before && t.last.lets && t.last.wheel.y > 0.0, "{} {} {:?}", heard(&mut t), t.last.lets, t.last.wheel);
    t.eye = None;
    t.frames(2, vec![]);
    assert!(!t.last.lets && !t.sees("looks at"), "{:?}", t.texts());
}
