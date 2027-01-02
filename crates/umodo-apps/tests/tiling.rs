//! Tiling mode in pages and boxes: a tap on Shift turns it on in the middle of a text, F and E size the slots, and the text gets
//! none of these letters. One test in a file, since a process has one core.

use serde_json::{Value, json};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, run, until};

/// A letter, as the keyboard says it: the key, and what it writes.
fn letter(q: &mut Quiet, c: char) {
    q.stage.text(&c.to_string().to_lowercase());
    q.hot(&c.to_string());
    rest(q);
}

fn tiles(q: &Quiet) -> bool {
    q.shell.contexts(q.win).contains("core:tiling")
}

#[test]
fn slots_are_sized_in_the_middle_of_a_text() {
    let w = World::new("tiling");
    let spaces = w.core.home.spaces();
    let mut q = w.window("idex", "page", Value::Null);
    run(&mut q, "", "app-right", Value::Null);
    q.click("Title");
    q.write("Night walk");
    q.hot("Enter");
    q.write("# ");
    q.write("The way");
    q.hot("Enter");
    q.write("Along the river and over the old bridge");
    run(&mut q, "idex", "tile slot right", Value::Null);
    rest(&mut q);
    q.write("Mill");
    let f = spaces.join("Night walk/Night walk.stak");
    let file = || std::fs::read_to_string(&f).unwrap_or_default();
    until(&mut q, "two slots", |_| file().contains("Mill") && file().contains("Along the river"));
    let (left, right) = ("Along the river and over the old bridge", "Mills");
    q.write("s");
    let far = |q: &Quiet| q.need(right).min.x - q.need(left).min.x;
    let even = far(&q);

    // Who is writing has a capital letter in mind, and goes on with another one.
    q.write(" ").tap_shift();
    assert!(!tiles(&q));
    q.hot("Backspace");
    until(&mut q, "all letters", |_| file().contains("\"Mills\""));

    // After a moment it is a tap. Then F and E are about the pane under the mouse, and nothing else does anything.
    q.wait(1.2);
    q.over(left).tap_shift();
    assert!(tiles(&q));
    letter(&mut q, 'F');
    until(&mut q, "as large as what is in them", |_| file().contains("\"sizes\":\"fit\""));
    assert!(far(&q) > even + 50.0, "{} {even}", far(&q));
    assert!(tiles(&q), "it goes on");
    letter(&mut q, 'X');
    letter(&mut q, 'E');
    until(&mut q, "alike", |_| !file().contains("sizes"));
    assert!((far(&q) - even).abs() < 1.0, "{} {even}", far(&q));
    assert!(q.says(left) && q.says(right) && q.says("The way"));

    // Another tap, and the text goes on where it was.
    q.tap_shift();
    assert!(!tiles(&q));
    letter(&mut q, 'E');
    letter(&mut q, 'F');
    until(&mut q, "what was written", |_| file().contains("Millsef"));

    // In a box of a canvas, with slots on top of each other: these go by what is in them from the start.
    let space = spaces.parent().unwrap().join("Spaces/Harbor Lights");
    let rain = space.join("Rain.stak");
    std::fs::write(&rain, "{\"umodo\":\"stak/1\",\"title\":\"Rain\"}\n{\"box\":\"\"}\n{\"text\":\"Jackets\"}\n{\"text\":\"Two for Otto\"}\n{\"text\":\"One for Mira\"}\n").unwrap();
    let place = space.join("_space/idex/_.ican");
    let t = std::fs::read_to_string(&place).unwrap();
    std::fs::write(&place, t.replacen("\"things\": [", "\"things\": [\n    {\"box\": \"Rain.stak\", \"at\": [1130, 380], \"size\": [380, 0], \"placed\": true},", 1)).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    run(&mut q, "", "app-right", Value::Null);
    until(&mut q, "the canvas", |q| q.says("Otto") && q.says("Jackets"));
    q.click("Jackets");
    q.wait(0.5);
    q.click("Jackets");
    run(&mut q, "idex", "tile slot top", Value::Null);
    rest(&mut q);
    q.write("Tea");
    let file = || std::fs::read_to_string(&rain).unwrap_or_default();
    until(&mut q, "two slots in the box", |_| file().contains("Tea"));
    let far = |q: &Quiet| q.need("Jackets").min.y - q.need("Tea").min.y;
    let fit = far(&q);
    q.wait(1.2);
    q.over("Tea").tap_shift();
    assert!(tiles(&q));
    letter(&mut q, 'E');
    until(&mut q, "equally high", |_| file().contains("\"sizes\":\"even\""));
    until(&mut q, "as high as the other one", |q| far(q) > fit + 20.0);
    letter(&mut q, 'F');
    until(&mut q, "as high as what is in them", |_| !file().contains("sizes"));
    assert!((far(&q) - fit).abs() < 1.0, "{} {fit}", far(&q));
    assert!(file().contains("\"Tea\"") && file().contains("\"Jackets\""));
}
