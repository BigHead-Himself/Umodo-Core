//! A drawdoo of the screen on a canvas. As long as somebody draws there, the canvas lies under it and only moves, and the sections
//! that they draw with are in the panels of the canvas. What draws here is a stand-in for Drawdoo.

use egui::Pos2;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use umodo_sdk::color::{Color, theme};
use umodo_sdk::emath::Align2;
use umodo_sdk::parts::Field;
use umodo_sdk::parts::board::{Board, board};
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::{Back, Sense, Ui};
use umodo_sdk::{Area, AreaKind, Command, Cx, Division, Edge, Input, Manifest, Panel, Run, Say, Section};
use umodo_shell::model::Panels;
use umodo_try::{Quiet, World, icon, rest, run, shot, until};

/// What it was told.
static HEARD: Mutex<Vec<String>> = Mutex::new(vec![]);

fn heard() -> Vec<String> {
    std::mem::take(&mut HEARD.lock().unwrap())
}

#[derive(Default)]
struct Pens {
    /// Something is being drawn, and then the wheel is for that.
    busy: bool,
    name: String,
    draws: bool,
    /// Those that are a canvas itself, not a screen on it.
    own: BTreeSet<Area>,
}

impl App for Pens {
    fn manifest(&self) -> Manifest {
        let kind = AreaKind::new("board", "Board", "pencil", "Where it draws")
            .panel(Panel::at(Edge::Left).with(Division::new(224.0, &["draw"])))
            .panel(Panel::at(Edge::Right).with(Division::new(300.0, &["color"]).inactive(&["objects"])))
            .panel(Panel::at(Edge::Top).with(Division::new(60.0, &["file"])));
        Manifest {
            areas: vec![kind],
            sections: [("draw", "Draw"), ("color", "Color"), ("objects", "Objects"), ("file", "File")].map(|(n, t)| Section::new(n, t, "pencil", "")).to_vec(),
            commands: vec![Command::new("canvas", "On the canvas, and back", "pencil", &[])],
            tips: vec!["Press anywhere".into()],
            ..Manifest::new("drawdoo", "Drawdoo", "pencil", 265.0, "Draws")
        }
    }
    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        assert!(kind == "board" && state["layer"] == true, "{state}");
        assert_eq!(state["on"] == "canvas", state["path"].as_str().unwrap().ends_with("_.draw"), "{state}");
        if state["on"] == "canvas" {
            self.own.insert(a);
        }
    }
    fn run(&mut self, _: &mut Cx, r: &Run) -> bool {
        HEARD.lock().unwrap().push(format!("{} {}, from {}", r.command, Path::new(r.args.text("path")).file_name().unwrap().display(), r.args.0["from"].is_u64()));
        true
    }
    fn tick(&mut self, cx: &mut Cx) {
        if self.draws {
            cx.context("drawing");
        }
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        match v.section() {
            "" => {}
            "color" => return drop(Field::new(&mut self.name).tip("Name").faint("A name").wide(200.0).show(ui)),
            s => return drop(ui.label(format!("These are the parts of {s}"))),
        }
        let Some([x, y, zoom]) = v.eye else { return };
        self.draws = !v.still;
        let r = board(ui, "board");
        for i in r.input() {
            let t = match i {
                Input::Button { at, button, down, .. } if at[0] > -5000.0 => format!("{button} {down} at {:.0} {:.0}", x + at[0] as f64 / zoom, y + at[1] as f64 / zoom),
                Input::Key { key, down: true, .. } => {
                    if key == "Escape" {
                        cx.say(Say::Close(v.area));
                    }
                    self.busy ^= key == "B";
                    key
                }
                Input::Wheel(..) => "wheel".into(),
                _ => continue,
            };
            HEARD.lock().unwrap().push(t);
        }
        r.wants(Board::default().keys("A B Escape").lets(!self.busy));
        r.fill(|ui| {
            ui.allocate_exact_size(umodo_sdk::emath::Vec2::ZERO, Sense::hover());
            let back = Back { fill: Color::from_rgb(40, 0, 60), line: Color::from_rgb(200, 90, 250), round: 2.0, pad: [0.0, 0.0] };
            let all: &[(&str, f64, f64)] = if self.own.contains(&v.area) { &[("the canvas itself", 400.0, 500.0)] } else { &[("first corner", 0.0, 0.0), ("last corner", 1920.0, 1080.0), ("far away", 2500.0, 400.0)] };
            for &(name, a, b) in all {
                ui.painter().note(umodo_sdk::emath::pos2(((a - x) * zoom) as f32, ((b - y) * zoom) as f32), Align2::LEFT_TOP, name, theme().font(), Color::from_rgb(255, 255, 255), 300.0, back.clone());
            }
        });
    }
}

/// Where the corners of the screen are, and how large it is seen.
fn corners(q: &Quiet) -> (Pos2, Pos2, f32) {
    let (a, b) = (q.need("first corner").min, q.need("last corner").min);
    let z = (b.x - a.x) / 1920.0;
    assert!(((b.y - a.y) / 1080.0 - z).abs() < 0.002, "{a:?} {b:?}");
    (a, b, z)
}

fn panels(q: &Quiet) -> Panels {
    q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().panels.clone()
}

#[test]
fn drawing_on_a_canvas() {
    let w = World::with("screen", vec![|| Box::new(Pens::default())]);
    let root = w.core.home.spaces().join("Sketches");
    std::fs::create_dir_all(root.join("_space")).unwrap();
    std::fs::write(root.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"sk3tch000001\"}\n").unwrap();
    std::fs::write(root.join("Words.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Words\"}\n{\"text\":\"Something to read\"}\n").unwrap();
    let file = root.join("Plan.draw");
    std::fs::write(&file, json!({"umodo": "draw/1", "space": {"on": "screen", "monitors": [{"area": [-1280, 0, 1280, 1024]}, {"area": [0, 0, 1920, 1080], "main": true}]}, "objects": []}).to_string()).unwrap();
    let ican = root.join("_space/idex/_.ican");

    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    q.size(2400.0, 1400.0);
    until(&mut q, "the canvas is there", |q| q.says("Something to read"));
    q.at(1100.0, 700.0);
    let own = panels(&q);
    assert!(!q.says("parts of draw"));

    // ----- it comes, and its screen nearly fills the window
    run(&mut q, "idex", "draw-on", json!({ "path": file }));
    until(&mut q, "it is there", |q| q.says("first corner") && q.says("These are the parts of draw"));
    rest(&mut q);
    let room = q.shell.live[&q.win].geo.inner[0].main;
    let (a, b, z) = corners(&q);
    assert!(a.x > room.min.x && b.x < room.max.x && a.y > room.min.y && b.y < room.max.y, "{a:?} {b:?} in {room:?}");
    assert!((b.x - a.x) > room.width() * 0.9 || (b.y - a.y) > room.height() * 0.8, "{a:?} {b:?} in {room:?}");
    until(&mut q, "it is written down", |_| std::fs::read_to_string(&ican).is_ok_and(|s| s.contains("\"screen\": \"Plan.draw\"") || s.contains("\"screen\":\"Plan.draw\"")));

    // ----- the sections that it draws with are in the panels, after the own ones, with the name of whose they are
    assert!(q.says("A name"));
    assert!(!q.says("parts of objects") && !q.says("parts of file"));
    let now = panels(&q);
    for e in [Edge::Left, Edge::Right] {
        let (was, is) = (own.side(e), now.side(e));
        assert!(is.is_open() && is.divisions.len() == was.divisions.len() + 1, "{e:?}: {is:?}");
        assert!(is.divisions.last().unwrap().sections.iter().all(|s| s.name.starts_with("drawdoo:")), "{is:?}");
    }
    assert!(q.stage.texts.iter().filter(|t| t.0 == "Drawdoo").count() >= 2, "{:?}", q.stage.texts);
    // Nothing of that is kept.
    let t = q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().clone();
    assert_eq!(t.own(), own);

    // ----- clicks and keys are for the drawing, without a click into it first
    assert!(w.held("drawdoo:").contains(&"drawdoo:drawing".to_string()) && w.held("boxcore:").is_empty(), "{:?}", w.held(""));
    heard();
    q.hot("A");
    assert_eq!(heard(), ["A"]);
    let words = q.need("Something to read").center();
    q.click_at(words.x, words.y);
    let at = (words - a) / z;
    let all: Vec<(String, Vec<f32>)> = heard().iter().filter_map(|s| s.split_once(" at ").map(|(a, b)| (a.into(), b.split(' ').map(|n| n.parse().unwrap()).collect()))).collect();
    assert_eq!(all.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["left true", "left false"]);
    // (A text is some pixels below where it is said to be.)
    assert!(at.y < -100.0 && all.iter().all(|(_, n)| (n[0] - at.x).abs() < 2.0 && (n[1] - at.y).abs() < 8.0), "also beyond the edges of the screen: {all:?} {at:?}");
    q.write("x");
    assert!(!q.says("Something to readx") && !q.says("xSomething to read"));

    // ----- the wheel is for the canvas, and the drawing goes with it, in the same picture
    q.at(a.x, a.y);
    q.wheel(-120.0);
    let (a2, _, z2) = corners(&q);
    assert!(z2 < z * 0.95 && (a2 - a).length() < 1.5 && heard().is_empty(), "{a:?} {a2:?} {z} {z2}");
    let word = q.need("Something to read").center();
    assert!(((word - a2) / z2 - at).length() < 6.0, "the canvas and the drawing lie as they did: {word:?} {at:?}");
    // Unless it has a use for it.
    q.hot("B");
    q.wheel(-120.0);
    assert!((corners(&q).2 - z2).abs() < 1e-4);
    assert_eq!(heard(), ["B", "wheel"]);
    q.hot("B");
    // A drag with the right button moves both, and is no click.
    heard();
    let from = a2 + egui::vec2(300.0, 200.0);
    q.stage.mouse(from.x, from.y);
    q.frame();
    q.stage.button(from.x, from.y, egui::PointerButton::Secondary, true);
    q.frame();
    for n in 1..=8 {
        q.stage.mouse(from.x + 10.0 * n as f32, from.y + 5.0 * n as f32);
        q.frame();
        let moved = corners(&q).0 - a2;
        let missing = egui::vec2(10.0, 5.0) * n as f32 - moved;
        assert!(n < 3 || missing.length() < 16.0, "it follows the mouse: {moved:?} at {n}");
    }
    q.stage.button(from.x + 80.0, from.y + 40.0, egui::PointerButton::Secondary, false);
    q.settle();
    let a3 = corners(&q).0;
    assert!((a3 - a2 - egui::vec2(80.0, 40.0)).length() < 1.5, "{a2:?} {a3:?}");
    assert!(!heard().iter().any(|s| s.starts_with("right false")), "no menu opens");

    // ----- what is typed into one of its sections stays there
    q.click("A name");
    rest(&mut q);
    q.write("Seed");
    q.hot("A");
    assert!(q.says("Seed") && !heard().contains(&"A".into()), "{:?}", q.stage.texts);
    q.click_at(a3.x + 200.0, a3.y + 100.0);
    heard();
    q.hot("A");
    assert_eq!(heard(), ["A"]);

    // ----- a section can be put elsewhere, and is there the next time
    q.shell.section(q.shell.guest(q.win).unwrap().area, "objects", Some(true));
    until(&mut q, "another one of its sections", |q| q.says("parts of objects"));

    // ----- Esc ends it, and everything is as it was before
    q.hot("Escape");
    until(&mut q, "its sections are gone", |q| !q.says("parts of draw"));
    assert!(panels(&q) == own && q.shell.guest(q.win).is_none() && q.says("first corner"), "what was drawn stays");
    assert_eq!(heard(), ["Escape"]);
    let (a, _, z) = corners(&q);
    q.click("Something to read");
    rest(&mut q);
    assert!(heard().is_empty() && w.held("boxcore:").contains(&"boxcore:caret-in-stak".to_string()), "{:?}", w.held(""));
    q.hot("Escape");
    q.hot("Escape");

    // ----- it begins again with the button above it
    q.click_at(a.x + 200.0, a.y + 900.0 * z);
    q.click("Draw");
    until(&mut q, "its sections are there again, as they lay there last", |q| q.says("parts of draw") && q.says("parts of objects"));
    heard();
    q.click("Free mode");
    rest(&mut q);
    assert!(heard().contains(&"canvas Plan.draw, from true".to_string()));
    until(&mut q, "nobody draws here any more", |q| !q.says("parts of draw"));

    // ----- in another window it is there too, and nobody draws
    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    q.size(2400.0, 1400.0);
    until(&mut q, "it is in its place", |q| q.says("first corner") && q.says("Something to read"));
    rest(&mut q);
    assert!(!q.says("parts of draw") && panels(&q).side(Edge::Left).divisions.len() == own.side(Edge::Left).divisions.len());
    let (a, _, z) = corners(&q);
    let word = q.need("Something to read").center();
    assert!(((word - a) / z - at).length() < 8.0, "{word:?} {a:?} {z} {at:?}");

    // ----- the pencil draws on a canvas itself, among its boxes
    let root = w.core.home.spaces().join("Words");
    std::fs::create_dir_all(root.join("_space/idex")).unwrap();
    std::fs::write(root.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"w0rds0000001\"}\n").unwrap();
    std::fs::write(root.join("_space/idex/_.ican"), json!({"umodo": "ican/1", "things": [{"box": "Words.boxy", "at": [300, 200], "size": [400, 0], "placed": true}]}).to_string()).unwrap();
    std::fs::write(root.join("Words.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Words\"}\n{\"text\":\"Something else to read\"}\n").unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    q.size(2400.0, 1400.0);
    until(&mut q, "another canvas", |q| q.says("Something else to read"));
    rest(&mut q);
    let was = q.need("Something else to read").min;
    let pencil = icon(&q, "pencil").center();
    q.click_at(pencil.x, pencil.y);
    for _ in 0..4 {
        rest(&mut q);
    }
    shot(&q, "canvas-itself");
    until(&mut q, "it is drawn on", |q| q.says("parts of draw") && q.says("the canvas itself"));
    assert!(w.held("drawdoo:").contains(&"drawdoo:drawing".to_string()));
    assert_eq!(q.need("Something else to read").min, was, "the canvas looks where it did");
    let far = was - q.need("the canvas itself").min;
    q.at(was.x, was.y);
    q.wheel(-120.0);
    let now = q.need("Something else to read").min - q.need("the canvas itself").min;
    assert!(now.length() < far.length() * 0.95 && (now.angle() - far.angle()).abs() < 0.02, "it lies as it did among the boxes: {far:?} {now:?}");
    // Nothing was drawn, so nothing stays of it.
    q.hot("Escape");
    until(&mut q, "nobody draws", |q| !q.says("parts of draw"));
    assert!(!q.says("the canvas itself") && !std::fs::read_to_string(root.join("_space/idex/_.ican")).unwrap().contains("screen"));
    std::fs::write(root.join("_space/idex/_.draw"), json!({"umodo": "draw/1", "space": {"on": "canvas"}, "objects": []}).to_string()).unwrap();
    until(&mut q, "what was drawn stays there", |q| q.says("the canvas itself"));
    assert!(!q.says("parts of draw"));
    // With its key, and again no more.
    q.hot("P");
    until(&mut q, "drawn on again", |q| q.says("parts of draw"));
    run(&mut q, "idex", "draw", json!({}));
    until(&mut q, "no more", |q| !q.says("parts of draw"));
    assert!(q.says("the canvas itself"));
}
