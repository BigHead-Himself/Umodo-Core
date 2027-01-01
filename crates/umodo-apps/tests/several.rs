//! Several boxes at once: the section "Box" shows what they have in common, and sets it for all of them. And a wire to a box
//! that is only there for now keeps it. One test, since a process has one core.

use egui::{Key, Modifiers, PointerButton};
use serde_json::{Value, json};
use umodo_host::{Area, How};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/several-{name}.png"));
    }
}

/// Where the canvas says this, between the panels.
fn at(q: &Quiet, s: &str) -> (f32, f32) {
    let r = q.stage.texts.iter().find(|t| t.0 == s && t.1.max.x < 890.0).map(|t| t.1).unwrap_or_else(|| panic!("nothing says {s:?}: {:?}", q.stage.texts));
    (r.center().x, r.center().y)
}

fn area(q: &Quiet) -> Area {
    q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().area
}

fn json_of(p: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(p).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

#[test]
fn several_boxes() {
    let w = World::new("several");
    let space = w.core.home.spaces().join("Shelf");
    std::fs::create_dir_all(space.join("_space/idex")).unwrap();
    std::fs::write(space.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"sh3lf0000002\"}\n").unwrap();
    std::fs::write(space.join("Red.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Red\",\"tags\":[\"warm\",\"paint\"]}\n{\"text\":\"Like a brick\"}\n").unwrap();
    std::fs::write(space.join("Blue.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Blue\",\"tags\":[\"paint\"]}\n{\"text\":\"Like the sea\"}\n").unwrap();
    std::fs::write(space.join("Both.stak"), "{\"umodo\":\"stak/1\",\"title\":\"Both\"}\n{\"box\":\"First\",\"level\":1,\"id\":\"aaaa\",\"tags\":[\"paint\"]}\n{\"text\":\"One of them\"}\n{\"box\":\"Second\",\"level\":1,\"id\":\"bbbb\"}\n{\"text\":\"The other one\"}\n").unwrap();
    let canvas = space.join("_space/idex/_.ican");
    std::fs::write(&canvas, json!({"umodo": "ican/1", "view": [500, 300, 1.0], "things": [
        {"box": "Red.boxy", "at": [100, 100], "size": [200, 0], "placed": true}, {"box": "Blue.boxy", "at": [400, 100], "size": [260, 0], "placed": true},
        {"box": "Both.stak", "at": [100, 400], "placed": true}, {"box": "Both.stak", "id": "aaaa", "at": [500, 380], "placed": true}, {"box": "Both.stak", "id": "bbbb", "at": [500, 480], "placed": true}]}).to_string()).unwrap();
    let head = |n: &str| json_of(&space.join(n)).remove(0);
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    until(&mut q, "the canvas", |q| q.says("Like a brick") && q.says("Like the sea"));
    let a = area(&q);
    q.shell.section(a, "box", Some(true));
    rest(&mut q);

    // Two of them, with Shift.
    let (red, blue) = (at(&q, "Red"), at(&q, "Blue"));
    q.click_at(red.0, red.1);
    rest(&mut q);
    assert!(!q.says("2 boxes") && q.says("warm"), "one box shows its own tags");
    let shift = |q: &mut Quiet, p: (f32, f32)| {
        q.stage.hold(Modifiers::SHIFT);
        q.click_at(p.0, p.1);
        q.stage.hold(Modifiers::NONE);
        rest(q);
    };
    shift(&mut q, blue);
    look(&q, "two");
    assert!(q.says("2 boxes") && q.says("paint") && !q.says("warm"), "only what both have: {:?}", q.stage.texts);

    // A tag for both. What only one of them had stays.
    q.click("Tags of all of them");
    q.write("walls");
    q.hot("Enter");
    until(&mut q, "both have the new tag", |_| head("Red.boxy")["tags"] == json!(["warm", "paint", "walls"]) && head("Blue.boxy")["tags"] == json!(["paint", "walls"]));
    // One Ctrl+Z takes it from both.
    q.hot("Escape");
    q.hot("Ctrl+Z");
    until(&mut q, "neither has it any more", |_| head("Red.boxy")["tags"] == json!(["warm", "paint"]) && head("Blue.boxy")["tags"] == json!(["paint"]));
    q.hot("Ctrl+Y");
    until(&mut q, "both have it again", |_| head("Red.boxy")["tags"] == json!(["warm", "paint", "walls"]) && head("Blue.boxy")["tags"] == json!(["paint", "walls"]));

    // A color for both, which their pages know of too.
    let row = q.need("Look");
    q.click_at(row.min.x + 60.0, row.center().y + 37.0);
    rest(&mut q);
    look(&q, "color");
    until(&mut q, "both have a color", |_| head("Red.boxy")["tint"].is_number() && head("Red.boxy")["tint"] == head("Blue.boxy")["tint"]);

    // The same width for both.
    let row = q.need("Width");
    q.click_at(row.max.x + 60.0, row.center().y);
    q.click_at(row.max.x + 60.0, row.center().y);
    q.hot("Ctrl+A");
    q.write("300");
    q.hot("Enter");
    let things = || -> Value { serde_json::from_str(&std::fs::read_to_string(&canvas).unwrap_or_default()).unwrap_or_default() };
    until(&mut q, "both are as wide", |_| (0..2).all(|n| things()["things"][n]["size"][0].as_f64() == Some(300.0)));
    look(&q, "wide");

    // On a page: a selection that goes over two boxes.
    let mut p = w.window("idex", "page", json!({ "path": space.join("Both.stak") }));
    until(&mut p, "the page", |q| q.says("The other one"));
    let a = area(&p);
    p.shell.section(a, "box", Some(true));
    rest(&mut p);
    let (from, to) = (at(&p, "One of them"), at(&p, "The other one"));
    p.drag((from.0 - 10.0, from.1), (to.0 + 10.0, to.1));
    rest(&mut p);
    look(&p, "page");
    assert!(p.says("2 boxes"));
    p.click("Tags of all of them");
    p.write("pair");
    p.hot("Enter");
    let tags = || -> Vec<Value> { json_of(&space.join("Both.stak")).iter().filter(|l| l["box"].is_string()).map(|l| l["tags"].clone()).collect() };
    until(&mut p, "both boxes of the page have it", |_| tags() == [json!(["paint", "pair"]), json!(["pair"])]);

    // A folder jumps onto the canvas, and is only there for now. A wire to it keeps it.
    let of = area(&q);
    q.shell.open("explorer", "contents", How::Tab, Some(of), json!({ "path": w.home.join("studio/Harbor Lights") }));
    rest(&mut q);
    q.at(500.0, 450.0);
    q.stage.key(Key::Backtick, true);
    q.frame();
    q.stage.button(500.0, 450.0, PointerButton::Secondary, true);
    q.frame();
    q.stage.key(Key::Backtick, false);
    for n in 1..=12 {
        q.stage.mouse(500.0 - 25.0 * n as f32, 450.0 + 5.0 * n as f32);
        q.frame();
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    q.stage.button(200.0, 510.0, PointerButton::Secondary, false);
    rest(&mut q);
    until(&mut q, "it has landed", |q| q.shell.fly.is_none());
    rest(&mut q);
    look(&q, "guest");
    let guest = q.shell.guests.iter().find(|g| g.1.here && g.0.2.starts_with("guest")).map(|g| g.1.rect).expect("the folder is a guest");
    let both = at(&q, "Both");
    assert!(things()["wires"].is_null(), "nothing is wired");
    q.at(both.0, both.1);
    q.stage.key(Key::V, true);
    q.frame();
    q.drag(both, (guest.center().x, guest.min.y + 40.0));
    q.stage.key(Key::V, false);
    rest(&mut q);
    look(&q, "wired");
    until(&mut q, "it is kept, and wired", |_| { let c = things(); c["wires"].as_array().is_some_and(|l| l.len() == 1 && l[0]["from"] == json!("Both.stak")) && c["things"].as_array().unwrap().iter().any(|t| t["ui"].is_object() && t["id"] == c["wires"][0]["to"]) });
}
