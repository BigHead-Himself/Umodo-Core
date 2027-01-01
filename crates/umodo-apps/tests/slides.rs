//! Sliding between a page and its canvas: the boxes in sight move from their place on one to their place on the other, and
//! turning the wheel back turns them around. One test, since a process has one core.

use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Rect, TouchPhase, vec2};
use serde_json::{Value, json};
use std::path::Path;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/slides-{name}.png"));
    }
}

/// What the active area is: "page" or "canvas".
fn kind(q: &Quiet) -> String {
    q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().kind.clone()
}

/// All places where this is said, but for the Overview at the side.
fn all(q: &Quiet, s: &str) -> Vec<Rect> {
    q.stage.texts.iter().filter(|t| t.0 == s && t.1.max.x < 890.0).map(|t| t.1).collect()
}

fn one(q: &Quiet, s: &str) -> Rect {
    let l = all(q, s);
    assert_eq!(l.len(), 1, "{s:?} is said once: {:?}", q.stage.texts);
    l[0]
}

/// A turn of the wheel with Alt held, and nothing after it.
fn turn(q: &mut Quiet, by: f32) {
    q.stage.hold(Modifiers::ALT);
    q.stage.event(Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, by), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers: Modifiers::ALT });
}

/// Every picture until nothing moves any more: where a title is, and how wide it is.
fn way(q: &mut Quiet, title: &str, name: &str) -> Vec<Rect> {
    let mut out = vec![];
    for n in 0..60 {
        if name.is_empty() { q.frame() } else { q.drawn() };
        let l = all(q, title);
        assert!(l.len() <= 1, "no text is there twice on the way, in picture {n}: {l:?}");
        out.extend(l);
        if !name.is_empty() {
            look(q, &format!("{name}-{n:02}"));
        }
        if n > 6 && q.stage.next > 0.2 && !q.shell.busy() {
            break;
        }
    }
    q.stage.hold(Modifiers::NONE);
    out
}

/// It goes from one to the other in small steps, and never back.
fn flows(l: &[Rect], from: Rect, to: Rect) {
    let d = to.min - from.min;
    let far = |r: &Rect| (r.min - from.min).dot(d) / d.length_sq();
    assert!((l[0].min - from.min).length() < 2.0, "it begins where it was: {from} {:?}", l[0]);
    assert!((l[l.len() - 1].min - to.min).length() < 0.6, "it ends where it is then: {to} {:?}", l[l.len() - 1]);
    let steps: Vec<f32> = l.windows(2).map(|w| far(&w[1]) - far(&w[0])).collect();
    assert!(steps.iter().all(|s| *s > -0.02 && *s < 0.2), "in small steps: {steps:?}");
    let n = steps.iter().filter(|s| s.abs() > 0.0005).count();
    assert!((10..=18).contains(&n), "in a quarter of a second: {n} {steps:?}");
}

fn stak(at: &Path, title: &str, boxes: &[(&str, &str)]) {
    let mut s = json!({ "umodo": "stak/1", "title": title }).to_string() + "\n";
    for (n, (b, t)) in boxes.iter().enumerate() {
        s += &(json!({ "box": b, "level": 1, "id": format!("b{n:03}") }).to_string() + "\n");
        for t in t.split('\n') {
            s += &(json!({ "text": t }).to_string() + "\n");
        }
    }
    std::fs::write(at, s).unwrap();
}

const LONG: &str = "The train leaves from the last platform, which is a good way from the entrance. Whoever wants a seat by the window should be there a quarter of an hour before.\nThere is no kitchen on board.";

#[test]
fn boxes_slide() {
    let w = World::new("slides");
    let space = w.core.home.spaces().join("Journey");
    std::fs::create_dir_all(space.join("_space/idex")).unwrap();
    std::fs::write(space.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"j0urney00001\"}\n").unwrap();
    stak(&space.join("Trip.stak"), "Trip", &[("Train", LONG), ("Hotel", "Two nights, with breakfast"), ("Museum", "Closed on Mondays"), ("Market", LONG), ("Harbor", "The boat goes at ten\nand comes back at six"), ("Dinner", LONG), ("Way home", LONG), ("Photos", "All in one folder")]);
    std::fs::write(space.join("Packing.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Packing\"}\n{\"text\":\"Socks\"}\n").unwrap();
    let place = |id: Option<&str>, x: i32, y: i32| { let mut v = json!({ "box": "Trip.stak", "at": [x, y], "placed": true }); if let Some(id) = id { v["id"] = json!(id) } v };
    let mut things: Vec<Value> = vec![place(None, 60, 260)];
    things.extend((0..8).map(|n| place(Some(&format!("b{n:03}")), 420 + n % 2 * 340, 20 + n / 2 * 190)));
    things.push(json!({ "box": "Packing.boxy", "at": [60, 520], "placed": true }));
    std::fs::write(space.join("_space/idex/_.ican"), json!({ "umodo": "ican/1", "view": [560, 400, 0.9], "things": things }).to_string()).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    until(&mut q, "the canvas", |q| q.says("Dinner") && q.says("Packing"));
    rest(&mut q);
    look(&q, "canvas");

    // In: the box under the mouse keeps its height, and its page comes along.
    let (was, home) = (one(&q, "Dinner"), one(&q, "Trip"));
    let m = was.center();
    q.at(m.x, m.y);
    turn(&mut q, 40.0);
    let l = way(&mut q, "Dinner", "in");
    assert_eq!(kind(&q), "page");
    let now = one(&q, "Dinner");
    flows(&l, was, now);
    assert!((now.center().y - m.y).abs() < 30.0, "the line under the mouse stays there: {m:?} {now}");
    assert!(now.height() > was.height() && !q.says("Packing"));

    // Out again, with the mouse where it is: everything is where it was.
    turn(&mut q, -40.0);
    let l = way(&mut q, "Dinner", "out");
    assert_eq!(kind(&q), "canvas");
    flows(&l, now, one(&q, "Dinner"));
    q.at(5.0, 5.0);
    let d = one(&q, "Trip").min - home.min;
    assert!(d.length() < 1.5, "the canvas is where it was: {d:?}");

    // Turned back on the way: nothing has changed in the end.
    let m = one(&q, "Dinner").center();
    q.at(m.x, m.y);
    let was = one(&q, "Dinner");
    turn(&mut q, 40.0);
    for _ in 0..12 {
        q.frame();
    }
    assert_eq!(kind(&q), "page");
    let far = one(&q, "Dinner");
    assert!((far.min - was.min).length() > 4.0, "it was on its way: {was} {far}");
    turn(&mut q, -60.0);
    let l = way(&mut q, "Dinner", "back");
    assert_eq!(kind(&q), "canvas");
    assert!((l[l.len() - 1].min - was.min).length() < 0.6, "{was} {:?}", l[l.len() - 1]);
    assert!(l.windows(2).all(|w| (w[1].min - was.min).length() <= (w[0].min - was.min).length() + 6.0), "it only goes back: {was} {l:?}");

    // From a page that is scrolled down, and back to it.
    turn(&mut q, 40.0);
    way(&mut q, "Dinner", "");
    q.at(450.0, 300.0);
    q.wheel(-240.0);
    rest(&mut q);
    let (was, other) = (one(&q, "Dinner"), one(&q, "Way home"));
    turn(&mut q, -40.0);
    for _ in 0..10 {
        q.frame();
    }
    assert_eq!(kind(&q), "canvas");
    turn(&mut q, 60.0);
    way(&mut q, "Dinner", "");
    assert_eq!(kind(&q), "page");
    assert!((one(&q, "Dinner").min - was.min).length() < 0.6 && (one(&q, "Way home").min - other.min).length() < 0.6, "the page is where it was: {was} {}", one(&q, "Dinner"));

    // Without movements, it is there at once.
    w.core.settings.set("umodo", "movements", Some(json!("off"))).unwrap();
    rest(&mut q);
    let (from, m) = (one(&q, "Dinner"), one(&q, "Dinner").center());
    q.at(m.x, m.y);
    turn(&mut q, -40.0);
    let l = way(&mut q, "Dinner", "");
    assert_eq!(kind(&q), "canvas");
    let to = one(&q, "Dinner");
    assert!(l.iter().all(|r| (r.min - from.min).length() < 0.6 || (r.min - to.min).length() < 0.6), "{from} {to} {l:?}");
    w.core.settings.set("umodo", "movements", Some(json!("on"))).unwrap();
    rest(&mut q);
    drop(q);
    many(&w);
    titles(&w);
    in_a_box(&w);
}

/// A title in a long box that is chosen in the Overview: the page comes in with that title at the top.
fn titles(w: &World) {
    let space = w.core.home.spaces().join("Shelf");
    std::fs::create_dir_all(space.join("_space/idex")).unwrap();
    std::fs::write(space.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"sh3lf0000003\"}\n").unwrap();
    let mut s = String::from("{\"umodo\":\"stak/1\",\"title\":\"Both\"}\n{\"box\":\"First\",\"level\":1,\"id\":\"aaaa\"}\n");
    for n in 0..60 {
        if n % 10 == 0 {
            s += &(json!({ "title": format!("Part {n}"), "level": 1 }).to_string() + "\n");
        }
        s += &(json!({ "text": format!("Line {n} of it") }).to_string() + "\n");
    }
    s += "{\"box\":\"Second\",\"level\":1,\"id\":\"bbbb\"}\n{\"text\":\"The other one\"}\n";
    std::fs::write(space.join("Both.stak"), s).unwrap();
    let things = json!([{ "box": "Both.stak", "at": [100, 400], "placed": true }, { "box": "Both.stak", "id": "aaaa", "at": [500, 80], "size": [260, 300], "placed": true }, { "box": "Both.stak", "id": "bbbb", "at": [500, 480], "placed": true }]);
    std::fs::write(space.join("_space/idex/_.ican"), json!({ "umodo": "ican/1", "view": [500, 300, 1.0], "things": things }).to_string()).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    until(&mut q, "the canvas", |q| q.says("The other one"));
    rest(&mut q);
    let titles = icon(&q, "heading").center();
    q.click_at(titles.x, titles.y);
    until(&mut q, "the titles", |q| q.stage.texts.iter().any(|t| t.0 == "Part 30" && t.1.min.x > 1130.0));
    let r = q.stage.texts.iter().find(|t| t.0 == "Part 30" && t.1.min.x > 1130.0).unwrap().1;
    // Ctrl and the middle button: it slides there.
    q.stage.hold(Modifiers::CTRL | Modifiers::COMMAND);
    q.press(r.center().x, r.center().y, PointerButton::Middle);
    q.stage.hold(Modifiers::NONE);
    until(&mut q, "the page", |q| kind(q) == "page");
    rest(&mut q);
    look(&q, "title");
    let y = one(&q, "Part 30").min.y;
    assert!(y > 70.0 && y < 130.0, "the title is at the top: {y}");
    // On the page, a double click on another title goes there.
    q.double_click("Part 10");
    rest(&mut q);
    look(&q, "title-2");
    let y = one(&q, "Part 10").min.y;
    assert!(y > 70.0 && y < 130.0, "the other title is at the top: {y}");
}

/// A page that lies in a box of another canvas stays as it is, and slides in there.
fn in_a_box(w: &World) {
    let desk = w.core.home.spaces().join("Desk");
    std::fs::create_dir_all(desk.join("_space/idex")).unwrap();
    std::fs::write(desk.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"d3sk00000003\"}\n").unwrap();
    let things = json!([{ "ui": { "area": "page", "app": "idex", "opens": "../Shelf/Both.stak" }, "id": "pg01", "at": [300, 0], "size": [640, 560], "placed": true }]);
    std::fs::write(desk.join("_space/idex/_.ican"), json!({ "umodo": "ican/1", "view": [500, 300, 1.0], "things": things }).to_string()).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": desk }));
    until(&mut q, "the page in the box", |q| q.says("Line 3 of it"));
    let m = one(&q, "Line 3 of it").center();
    q.click_at(m.x, m.y);
    q.wheel(-500.0);
    rest(&mut q);
    let was = one(&q, "Part 20");
    for _ in 0..12 {
        q.wait(0.25);
    }
    assert_eq!(one(&q, "Part 20"), was, "it isn't opened again and again");
    let g = q.shell.guests.values().find(|g| g.here).unwrap().area;
    let (a, seen) = (q.shell.guest_kind(g), |q: &Quiet| all(q, "First").len() + all(q, "Second").len());
    assert_eq!(a, "page");
    turn(&mut q, -40.0);
    way(&mut q, "Second", "box");
    assert_eq!((q.shell.guest_kind(g).as_str(), kind(&q).as_str()), ("canvas", "canvas"));
    rest(&mut q);
    assert!(q.stage.next > 0.2, "with the mouse on it, the window comes to rest: {}", q.stage.next);
    assert!(seen(&q) >= 1);
    q.shell.run("idex", "slide", umodo_host::Args::default(), Some(g));
    way(&mut q, "Second", "");
    assert_eq!(q.shell.guest_kind(g), "page");
}

/// A hundred boxes, from a page that is scrolled far down to a canvas on which all of them can be seen, and back.
fn many(w: &World) {
    let space = w.core.home.spaces().join("Notes");
    std::fs::create_dir_all(space.join("_space/idex")).unwrap();
    std::fs::write(space.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"n0tes0000001\"}\n").unwrap();
    let names: Vec<String> = (1..=100).map(|n| format!("Note {n}")).collect();
    let boxes: Vec<(&str, &str)> = names.iter().enumerate().map(|(n, s)| (s.as_str(), if n % 3 == 0 { LONG } else { "One line, and not a long one" })).collect();
    stak(&space.join("All.stak"), "All", &boxes);
    let mut things = vec![json!({ "box": "All.stak", "at": [-400, 0], "placed": true })];
    things.extend((0..100).map(|n| json!({ "box": "All.stak", "id": format!("b{n:03}"), "at": [n % 10 * 290, n / 10 * 200], "placed": true })));
    std::fs::write(space.join("_space/idex/_.ican"), json!({ "umodo": "ican/1", "view": [1250, 1000, 0.33], "things": things }).to_string()).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    until(&mut q, "the canvas", |q| q.says("Note 100"));
    rest(&mut q);
    look(&q, "many");
    let timed = |q: &mut Quiet, what: &str| {
        let mut l: Vec<f32> = vec![];
        for _ in 0..40 {
            let s = std::time::Instant::now();
            q.frame();
            l.push(s.elapsed().as_secs_f32() * 1000.0);
            if l.len() > 6 && q.stage.next > 0.2 && !q.shell.busy() {
                break;
            }
        }
        let most = l.iter().cloned().fold(0.0, f32::max);
        eprintln!("=> {what}: {} pictures, {:.1} ms on average, {most:.1} ms at most: {:?}", l.len(), l.iter().sum::<f32>() / l.len() as f32, l.iter().map(|x| x.round() as i32).collect::<Vec<_>>());
    };
    // The Overview is scrolled down, and a panel of the canvas is open. Both stay as they are.
    let a = q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().area;
    q.shell.section(a, "wires", Some(true));
    q.at(1250.0, 700.0);
    q.wheel(-700.0);
    rest(&mut q);
    let beside = |q: &Quiet| q.stage.texts.iter().filter(|t| t.1.min.x > 1150.0 && t.0.starts_with("Note ")).map(|t| (t.0.clone(), t.1.min.y.round())).collect::<Vec<_>>();
    let open = |q: &Quiet| q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().panels.clone();
    let (tree, panels) = (beside(&q), open(&q));
    assert!(!tree.iter().any(|t| t.0 == "Note 1") && tree.len() > 5, "it is scrolled: {tree:?}");
    let was = one(&q, "Note 74");
    q.at(was.center().x, was.center().y);
    rest(&mut q);
    let s = std::time::Instant::now();
    for _ in 0..10 {
        q.frame();
    }
    eprintln!("=> the canvas as it is: {:.1} ms", s.elapsed().as_secs_f32() * 100.0);
    turn(&mut q, 40.0);
    let l = way(&mut q, "Note 74", "many-in");
    assert_eq!(kind(&q), "page");
    flows(&l, was, one(&q, "Note 74"));
    assert!((one(&q, "Note 74").center().y - was.center().y).abs() < 30.0);
    // It goes on from there to the box that is active now.
    let tree = beside(&q);
    assert!(!tree.iter().any(|t| t.0 == "Note 1") && tree.iter().any(|t| t.0 == "Note 74"), "{tree:?}");
    turn(&mut q, -40.0);
    timed(&mut q, "out");
    q.stage.hold(Modifiers::NONE);
    assert_eq!(kind(&q), "canvas");
    rest(&mut q);
    assert_eq!(beside(&q), tree);
    assert_eq!(open(&q), panels);
    look(&q, "many-again");
    assert!((one(&q, "Note 74").min - was.min).length() < 1.5);
    turn(&mut q, 40.0);
    timed(&mut q, "in");
    q.stage.hold(Modifiers::NONE);
    assert_eq!(kind(&q), "page");
}
