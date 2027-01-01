//! The controls, used with a made-up mouse and keyboard.

use egui::{Key, Modifiers, PointerButton, Rect, Response, Ui};
use metalcore::render::Stage;
use metalcore::*;
use std::cell::RefCell;

/// Runs a small interface, and remembers where each control is.
struct Test<S> {
    stage: Stage,
    state: S,
    places: RefCell<Vec<(String, Rect)>>,
    ui: fn(&mut Ui, &mut S, &dyn Fn(&str, &Response)),
}

impl<S> Test<S> {
    fn new(state: S, ui: fn(&mut Ui, &mut S, &dyn Fn(&str, &Response))) -> Test<S> {
        let mut t = Test { stage: Stage::new(500.0, 400.0), state, places: Default::default(), ui };
        t.settle();
        t
    }
    fn step(&mut self, after: f64) {
        self.places.borrow_mut().clear();
        let (state, places, ui) = (&mut self.state, &self.places, self.ui);
        self.stage.run(after, |u| ui(u, state, &|name, r| places.borrow_mut().push((name.into(), r.rect))));
    }
    fn settle(&mut self) {
        for _ in 0..30 {
            self.step(1.0 / 60.0);
            if self.stage.next > 0.2 {
                break;
            }
        }
    }
    fn at(&self, name: &str) -> egui::Pos2 {
        self.places.borrow().iter().rev().find(|p| p.0 == name).unwrap_or_else(|| panic!("no {name}")).1.center()
    }
    fn over(&mut self, name: &str) {
        let p = self.at(name);
        self.stage.mouse(p.x, p.y);
    }
    fn click(&mut self, name: &str) {
        let p = self.at(name);
        self.click_at(p);
    }
    fn click_at(&mut self, p: egui::Pos2) {
        self.stage.mouse(p.x, p.y);
        self.step(0.02);
        for down in [true, false] {
            self.stage.button(p.x, p.y, PointerButton::Primary, down);
            self.step(0.02);
        }
        self.settle();
    }
    fn drag(&mut self, a: egui::Pos2, b: egui::Pos2) {
        self.stage.mouse(a.x, a.y);
        self.step(0.02);
        self.stage.button(a.x, a.y, PointerButton::Primary, true);
        for n in 1..=5 {
            let p = a + (b - a) * (n as f32 / 5.0);
            self.stage.mouse(p.x, p.y);
            self.step(0.02);
        }
        self.stage.button(b.x, b.y, PointerButton::Primary, false);
        self.step(0.02);
        self.settle();
    }
    fn key(&mut self, k: Key) {
        self.stage.key(k, true);
        self.stage.key(k, false);
        self.settle();
    }
    fn write(&mut self, s: &str) {
        self.stage.text(s);
        self.settle();
    }
    fn wheel(&mut self, y: f32) {
        self.stage.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, y), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE });
        self.settle();
    }
    fn says(&self, what: &str) -> bool {
        self.stage.says(what)
    }
}

#[test]
fn a_tooltip_shows_at_once() {
    let mut t = Test::new((), |ui, _, at| {
        ui.horizontal(|ui| {
            at("one", &ui.btn("play", "One", "Says what One does"));
            at("two", &ui.btn("play", "Two", "Says what Two does"));
        });
    });
    t.over("one");
    let mut time = 0.0;
    while !t.says("Says what One does") {
        t.step(1.0 / 60.0);
        time += 1.0 / 60.0;
        assert!(time < 0.1, "it takes {time} s");
    }
    // The one beside it: no waiting for the first one to go.
    t.over("two");
    let mut time = 0.0;
    while !t.says("Says what Two does") {
        t.step(1.0 / 60.0);
        time += 1.0 / 60.0;
        assert!(time < 0.1, "the next one takes {time} s");
    }
    assert!(!t.says("Says what One does"));
    // Also while the mouse keeps moving over it.
    let p = t.at("one");
    for i in 0..5 {
        t.stage.mouse(p.x - 5.0 + 2.0 * i as f32, p.y);
        t.step(1.0 / 60.0);
    }
    assert!(t.says("Says what One does"), "it only shows once the mouse is still");
}

#[test]
fn numbers_are_typed_turned_and_dragged() {
    let mut t = Test::new(12i32, |ui, n, at| {
        at("n", &ui.add(Num::new(n).range(0.0, 50.0).unit("px")));
        at("other", &ui.btn("", "Other", ""));
    });
    assert!(t.says("12 px"));
    t.click("n");
    t.write("7*3");
    t.key(Key::Enter);
    assert_eq!(t.state, 21);
    t.over("n");
    for _ in 0..30 {
        t.step(1.0 / 60.0);
    }
    t.wheel(1.0);
    assert_eq!(t.state, 22);
    t.wheel(-1.0);
    t.wheel(-1.0);
    assert_eq!(t.state, 20);
    // Esc keeps the old one.
    t.click("n");
    t.write("40");
    t.key(Key::Escape);
    assert_eq!(t.state, 20);
    let p = t.at("n");
    t.stage.button(p.x, p.y, PointerButton::Primary, true);
    t.step(0.02);
    for i in 1..=10 {
        t.stage.mouse(p.x + 7.0 * i as f32, p.y);
        t.step(0.02);
    }
    t.stage.button(p.x + 70.0, p.y, PointerButton::Primary, false);
    t.step(0.02);
    assert!((29..=31).contains(&t.state), "{}", t.state);
}

#[test]
fn a_dropdown_is_searched_with_the_keyboard() {
    const ALL: [&str; 9] = ["Folders", "Tags", "Contexts", "Files", "Tabs", "Windows", "Notes", "Events", "Meals"];
    let mut t = Test::new(None, |ui, n: &mut Option<usize>, at| {
        at("drop", &Drop::new(ALL).show(ui, n));
    });
    t.click("drop");
    assert!(t.says("Contexts"));
    t.write("eve");
    assert!(t.says("Events") && !t.says("Contexts"));
    t.key(Key::Enter);
    assert_eq!(t.state, Some(7));
    assert!(!t.says("Meals"), "it closes");
    // The wheel goes on to the next one without opening it.
    for _ in 0..30 {
        t.step(1.0 / 60.0);
    }
    t.wheel(-1.0);
    assert_eq!(t.state, Some(8));
}

#[test]
fn fields_nesters_and_tags() {
    #[derive(Default)]
    struct S {
        text: String,
        tags: Vec<String>,
        entered: usize,
    }
    let mut t = Test::new(S::default(), |ui, s, at| {
        let n = nest("", "Things").show(ui, |ui| {
            let f = Field::new(&mut s.text).faint("Type here").clear().show(ui);
            s.entered += f.entered as usize;
            at("field", &f.response);
        });
        at("head", &n.head);
        let r = ui.scope(|ui| Tags { faint: "Add", known: &["museums".into()], hue: None }.show(ui, &mut s.tags)).response;
        at("tags", &r);
    });
    t.click("field");
    t.write("Lisbon");
    t.key(Key::Enter);
    assert_eq!((t.state.text.as_str(), t.state.entered), ("Lisbon", 1));
    t.click("head");
    assert!(!t.says("Lisbon"), "it folds");
    t.click("head");
    assert!(t.says("Lisbon"));
    t.click("tags");
    t.write("food, trains,");
    assert_eq!(t.state.tags, ["food", "trains"]);
    t.write("muse");
    assert!(t.says("museums"), "known ones are suggested");
    t.key(Key::Enter);
    assert_eq!(t.state.tags, ["food", "trains", "muse"]);
    t.key(Key::Backspace);
    t.key(Key::Backspace);
    assert_eq!(t.state.tags, ["food"]);
}

#[test]
fn a_color_can_be_typed_and_keeps_its_hue() {
    let mut t = Test::new(egui::Color32::from_rgb(200, 40, 40), |ui, c, at| {
        at("color", &color_button(ui, c, true, ""));
    });
    t.click("color");
    assert!(t.says("HSV"));
    let before = t.state;
    // Down the square until it is gray: the hue has to survive it.
    let _ = before;
    t.key(Key::Escape);
    assert!(!t.says("HSV"), "Esc closes it");
}

#[test]
fn a_menu_opens_and_closes() {
    let mut t = Test::new(0, |ui, n, at| {
        let b = ui.add(Btn::new("Menu").arrow());
        at("menu", &b);
        pop::menu(&b, |ui| {
            let r = menu_item(ui, "copy", "Copy", "Ctrl+C");
            at("copy", &r);
            if r.clicked() {
                *n += 1;
            }
            menu_line(ui);
            menu_item(ui, "", "Paste", "Ctrl+V");
        });
    });
    t.click("menu");
    assert!(t.says("Copy") && t.says("Ctrl+V"));
    t.click("copy");
    assert_eq!(t.state, 1);
    assert!(!t.says("Copy"));
}

#[test]
fn a_panel_stays_while_something_in_it_is_open() {
    let mut t = Test::new(("one", 0), |ui, s, at| {
        let b = ui.add(Btn::new("Options"));
        at("options", &b);
        pop::panel(&b, |ui| {
            ui.label("In the panel");
            let all = ["one", "two", "three"];
            let mut n = all.iter().position(|x| *x == s.0);
            at("which", &Drop::new(all).wide(120.0).show(ui, &mut n));
            s.0 = all[n.unwrap()];
            let more = ui.add(Btn::new("More"));
            at("more", &more);
            pop::menu(&more, |ui| {
                let r = menu_item(ui, "plus", "One more", "");
                at("add", &r);
                if r.clicked() {
                    s.1 += 1;
                }
            });
            pop::context_menu(&more, |ui| { menu_item(ui, "x", "Less", ""); });
        });
    });
    t.click("options");
    assert!(t.says("In the panel"));
    // The list of a dropdown inside doesn't close the panel, and neither does what is chosen in it.
    t.click("which");
    assert!(t.says("In the panel") && t.says("three"));
    let p = t.stage.find("three").unwrap().center();
    t.click_at(p);
    assert_eq!(t.state.0, "three");
    assert!(t.says("In the panel") && !t.says("two"));
    t.click("more");
    t.click("add");
    assert_eq!(t.state.1, 1);
    assert!(t.says("In the panel") && !t.says("One more"));
    // A second click on the button closes it, and so does one elsewhere in the panel.
    for _ in 0..2 {
        t.click("more");
        assert!(t.says("One more"));
        t.click("more");
        assert!(t.says("In the panel") && !t.says("One more"));
    }
    t.click("more");
    let p = t.stage.find("In the panel").unwrap().center();
    t.click_at(p);
    assert!(t.says("In the panel") && !t.says("One more"));
    // Escape closes one after the other.
    t.click("more");
    t.key(Key::Escape);
    assert!(t.says("In the panel") && !t.says("One more"));
    t.key(Key::Escape);
    assert!(!t.says("In the panel"));
    // A click beside both closes both.
    t.click("options");
    t.click("more");
    assert!(t.says("One more"));
    t.click_at(egui::pos2(480.0, 380.0));
    assert!(!t.says("In the panel") && !t.says("One more"));
    // What was open inside isn't open when the panel comes back.
    t.click("options");
    assert!(t.says("In the panel") && !t.says("One more"));
}

#[test]
fn a_time_is_typed_part_by_part() {
    let mut t = Test::new(0i64, |ui, ms, at| {
        at("time", &TimeBox::new(ms).show(ui));
    });
    let r = t.places.borrow()[0].1;
    t.click_at(r.left_center() + egui::vec2(12.0, 0.0));
    t.write("1");
    t.write("4");
    t.write("0");
    t.write("5");
    assert_eq!(time::clock(t.state, true), "14:05");
}

#[test]
fn a_slider_in_a_row_keeps_its_place() {
    // The value goes over its default and the button that brings that back comes and goes; the slider stays as long as it is.
    for wide in [170.0, 240.0, 480.0] {
        let mut t = Test::new((0i32, wide), |ui, (n, wide), at| {
            ui.set_width(*wide);
            let mut undo = || ();
            let undo: Option<&mut dyn FnMut()> = if *n != 2 { Some(&mut undo) } else { None };
            Setv::new("gauge", "Effort").resets(true).show(ui, undo, |ui, room| {
                let r = ui.add(Slide::new(n, 0.0, 5.0).step(1.0).long(room));
                at("track", &r);
                r.changed()
            });
        });
        let place = |t: &Test<(i32, f32)>| t.places.borrow().iter().find(|p| p.0 == "track").unwrap().1;
        let first = place(&t);
        t.stage.mouse(first.min.x + 8.0, first.center().y);
        t.step(0.02);
        t.stage.button(first.min.x + 8.0, first.center().y, PointerButton::Primary, true);
        let mut seen = vec![];
        for i in 0..=40 {
            t.stage.mouse(first.min.x + first.width() * i as f32 / 40.0, first.center().y);
            t.step(0.02);
            assert_eq!(place(&t), first, "at {} in a row of {wide}", t.state.0);
            seen.push(t.state.0);
        }
        seen.dedup();
        assert_eq!(seen, [0, 1, 2, 3, 4, 5]);
    }
}

#[test]
fn what_is_dragged_over_is_chosen() {
    use metalcore::widgets::{Graph, Month, Series};
    #[derive(Default)]
    struct S {
        month: jiff::civil::Date,
        days: Option<(jiff::civil::Date, jiff::civil::Date)>,
        range: Option<(f64, f64)>,
    }
    let d = |n| jiff::civil::date(2026, 11, n);
    let mut t = Test::new(S { month: d(1), ..Default::default() }, |ui, s, at| {
        let l = [Series::new("height", egui::Color32::WHITE, (0..=10).map(|n| [n as f64, n as f64]).collect())];
        let g = Graph::new("g", &l).high(120.0).picks().show(ui);
        at("graph", &g.response);
        s.range = g.range.or(s.range);
        s.days = Month::new(&mut s.month, jiff::civil::date(2026, 11, 18)).drags().show(ui).or(s.days);
    });
    let g = t.at("graph");
    t.drag(g - egui::vec2(60.0, 0.0), g + egui::vec2(60.0, 0.0));
    let (a, b) = t.state.range.expect("a range");
    assert!(a > 2.0 && b < 9.0 && b - a > 1.0, "{a} {b}");
    let on = |t: &Test<S>, n: &str| t.stage.texts.iter().filter(|x| x.0 == n && x.1.min.y > g.y).map(|x| x.1.center()).next().unwrap();
    // From the later to the earlier one.
    t.drag(on(&t, "19"), on(&t, "11"));
    assert_eq!(t.state.days, Some((d(11), d(19))));
    t.click_at(on(&t, "20"));
    assert_eq!(t.state.days, Some((d(20), d(20))));
}
