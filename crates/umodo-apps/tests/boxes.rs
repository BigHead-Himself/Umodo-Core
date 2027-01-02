//! Boxes as people use them with the mouse: the buttons in their headings on a page, and typing in them on a canvas. One test,
//! since a process has one core.

use serde_json::{Value, json};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, look, rest, run, until};

/// Clicks a button in the heading of a box on a page: the n-th from the right.
fn heading(q: &mut Quiet, title: &str, n: usize) {
    let r = q.need(title);
    // The boxes of a page are as wide as it is, and it is in the middle of the window.
    let right = 700.0 + 380.0;
    q.over(title);
    q.click_at(right - 8.0 - 19.0 * n as f32 + 9.0, r.center().y - 2.0);
    rest(q);
}

#[test]
fn boxes_and_the_mouse() {
    let w = World::new("boxes");
    let spaces = w.core.home.spaces();
    let mut q = w.window("idex", "page", Value::Null);
    // The page alone: the Overview has a row for each box, with the same name.
    run(&mut q, "", "app-right", Value::Null);
    q.click("Title");
    q.write("Night walk");
    for (title, text) in [("The way", "Along the river"), ("The way back", "Over the hill")] {
        q.hot("Enter");
        q.write("# ");
        q.write(title);
        q.hot("Enter");
        q.write(text);
    }
    let f = spaces.join("Night walk/Night walk.stak");
    let file = |what: &str| std::fs::read_to_string(&f).is_ok_and(|t| t.contains(what));
    until(&mut q, "both boxes in the file", |_| file("The way back") && file("Over the hill"));
    // From the right: more actions, dive in, slide to the canvas, into the box before it, out of its parent, fold away.
    heading(&mut q, "The way", 6);
    assert!(q.says("3 words folded away") && !q.says("Along the river"), "it folds");
    heading(&mut q, "The way", 6);
    assert!(q.says("Along the river"), "and opens again");
    heading(&mut q, "The way back", 4);
    until(&mut q, "one box in the other", |_| file("\"level\":2"));
    // The nested one has buttons that work too.
    heading(&mut q, "The way back", 6);
    assert!(!q.says("Over the hill"), "a nested one folds");
    heading(&mut q, "The way back", 6);
    heading(&mut q, "The way back", 5);
    until(&mut q, "side by side again", |_| !file("\"level\":2"));
    heading(&mut q, "The way", 1);
    assert!(q.says("Duplicate") || q.says("Delete"), "a menu: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    q.hot("Escape");
    rest(&mut q);
    heading(&mut q, "The way", 2);
    until(&mut q, "only this box", |q| q.says("All of Night walk") && !q.says("Over the hill"));
    q.click("All of Night walk");
    until(&mut q, "the whole page", |q| q.says("Over the hill"));
    // A click on a button doesn't stop the writing.
    q.click("Along the river");
    q.hot("End");
    heading(&mut q, "The way", 6);
    heading(&mut q, "The way", 6);
    q.write(" and the mill");
    until(&mut q, "the text goes on", |_| file("Along the river and the mill"));
    heading(&mut q, "The way", 3);
    until(&mut q, "the canvas", |q| q.says("Night walk") && !q.says("Insert"));

    // On a canvas: a click into a box, and what is typed goes there.
    let space = spaces.parent().unwrap().join("Spaces/Harbor Lights");
    let empty = space.join("Rain.stak");
    std::fs::write(&empty, "{\"umodo\":\"stak/1\",\"title\":\"Rain\"}\n{\"box\":\"\"}\n").unwrap();
    let place = space.join("_space/idex/_.ican");
    let t = std::fs::read_to_string(&place).unwrap();
    std::fs::write(&place, t.replacen("\"things\": [", "\"things\": [\n    {\"box\": \"Rain.stak\", \"at\": [1130, 380], \"size\": [280, 0], \"placed\": true},", 1)).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    run(&mut q, "", "app-right", Value::Null);
    until(&mut q, "the canvas", |q| q.says("Harbor Lights") && q.says("Otto") && q.says("Rain"));
    // One in a frame, with text in it.
    let r = q.need("Otto");
    q.click_at(r.max.x + 2.0, r.center().y);
    q.wait(0.4);
    q.write(" Brandt");
    until(&mut q, "its title", |_| std::fs::read_to_string(space.join("Otto.boxy")).is_ok_and(|t| t.contains("Otto Brandt")) || space.join("Otto Brandt.boxy").is_file());
    // An empty one outside of all frames, wired to the one on its left.
    let r = q.need("Rain");
    q.click_at(r.min.x + 334.0, r.center().y);
    q.wait(0.4);
    q.write("Jackets for everybody");
    until(&mut q, "an empty box is written", |_| std::fs::read_to_string(&empty).is_ok_and(|t| t.contains("Jackets for everybody")));

    // One click puts a box on an empty page, and what is typed goes into it.
    let mut q = w.window("idex", "page", Value::Null);
    q.click("Add box");
    rest(&mut q);
    q.write("Things to bring");
    rest(&mut q);
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/add-box.png"));
    }
    // Its history has the text too, if the page was written down before somebody typed.
    let written = |what: &str| { let mut n = 0; look(&spaces, &mut |p| if p.extension().is_some_and(|e| e != "tcore") && std::fs::read_to_string(p).is_ok_and(|t| t.contains(what)) { n += 1 }); n };
    until(&mut q, "a page with a box", |_| written("Things to bring") == 1);
}
