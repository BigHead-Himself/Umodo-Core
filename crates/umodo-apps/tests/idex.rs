//! Idex as people use it: a page that is written, and a canvas on which boxes are made, moved, wired, and brought back. One
//! test, since a process has one core.

use serde_json::{Value, json};
use std::path::PathBuf;
use umodo_try::{World, rest, run, until};

/// Waits until a file is there and has something in it.
fn has(q: &mut umodo_shell::quiet::Quiet, p: &std::path::Path, what: &str) {
    until(q, &format!("{what:?} in {}", p.display()), |_| std::fs::read_to_string(p).is_ok_and(|s| s.contains(what)));
}

fn area(q: &umodo_shell::quiet::Quiet) -> umodo_host::Area {
    q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap()
}

#[test]
fn pages_and_canvases() {
    let w = World::new("idex");
    let spaces: PathBuf = w.core.home.spaces();

    // A page is written like a document, and gets its space, its file and its name by itself.
    let mut q = w.window("idex", "page", Value::Null);
    // Without the Overview, which has a row for each box, with the same name.
    run(&mut q, "", "app-right", Value::Null);
    q.click("Title");
    q.write("Night walk");
    q.hot("Enter");
    q.write("We meet at the gate.");
    let f = spaces.join("Night walk/Night walk.boxy");
    has(&mut q, &f, "We meet at the gate.");
    assert!(spaces.join("Night walk/_space/id.json").is_file());
    // With a second box, it is a stak.
    q.hot("Enter");
    q.write("# ");
    q.write("The way");
    q.hot("Enter");
    q.write("Along the **river**");
    let f = spaces.join("Night walk/Night walk.stak");
    has(&mut q, &f, "\"bold\":\"river\"");
    let t = std::fs::read_to_string(&f).unwrap();
    assert!(t.contains("\"box\":\"The way\"") && !spaces.join("Night walk/Night walk.boxy").exists(), "{t}");
    // Back, and forth again.
    q.hot("Ctrl+Z");
    q.hot("Ctrl+Z");
    until(&mut q, "it is taken back", |q| !q.says("Along the river"));
    q.hot("Ctrl+Y");
    q.hot("Ctrl+Y");
    until(&mut q, "it is there again", |q| q.says("Along the river"));
    // A box beside it, which gets half of the room, and a slot beside its text.
    q.hot("Ctrl+Shift+Enter");
    q.write("The way back");
    has(&mut q, &f, "The way back");
    let t = std::fs::read_to_string(&f).unwrap();
    assert!(t.contains("\"beside\"") && t.contains("\"empty\":true"), "{t}");
    q.hot("Ctrl+Z");
    q.hot("Ctrl+Z");
    until(&mut q, "one box less", |q| !q.says("The way back"));
    // What somebody else writes into the file shows.
    rest(&mut q);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    rest(&mut q);
    let t = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, t.replace("We meet at the gate.", "We meet at the old mill.")).unwrap();
    until(&mut q, "the change from outside", |q| q.says("We meet at the old mill."));
    // Words are found and replaced in all boxes.
    q.hot("Ctrl+F");
    q.write("river");
    until(&mut q, "one of one", |q| q.says("1 of 1"));

    // A canvas: a double click makes a box, with a file of its own.
    let space = spaces.parent().unwrap().join("Spaces/Harbor Lights");
    assert!(space.is_dir(), "{}", space.display());
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    run(&mut q, "", "app-right", Value::Null);
    until(&mut q, "the canvas", |q| q.says("Harbor Lights") && q.says("Otto"));
    q.click_at(1012.0, 500.0);
    q.click_at(1012.0, 500.0);
    rest(&mut q);
    q.write("Rain jackets for everybody");
    has(&mut q, &space.join("Rain jackets for everybody.boxy"), "Rain jackets for everybody");
    // Out of the text, and the box is what the keys are about: another one below it.
    q.hot("Escape");
    q.hot("Ctrl+Enter");
    q.write("Tea");
    has(&mut q, &space.join("Tea.boxy"), "Tea");
    // A wire between two makes a stak of them, and taking it back brings both files back.
    q.hot("Escape");
    let at = |q: &umodo_shell::quiet::Quiet, s: &str| q.need(s);
    let (a, b) = (at(&q, "Rain jackets for everybody"), at(&q, "Tea"));
    q.stage.key(egui::Key::V, true);
    q.drag((a.center().x, a.center().y), (b.center().x, b.center().y));
    q.stage.key(egui::Key::V, false);
    rest(&mut q);
    let stak = std::fs::read_dir(&space).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "stak") && std::fs::read_to_string(p).is_ok_and(|t| t.contains("Rain jackets") && t.contains("Tea")));
    assert!(stak.is_some() && !space.join("Tea.boxy").exists(), "{:?}", std::fs::read_dir(&space).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
    q.hot("Ctrl+Z");
    rest(&mut q);
    assert!(space.join("Tea.boxy").exists() && space.join("Rain jackets for everybody.boxy").exists() && !stak.unwrap().exists());
    // What is deleted goes to the bin, and comes back.
    q.click("Tea");
    q.hot("Escape");
    q.hot("Delete");
    rest(&mut q);
    assert!(!space.join("Tea.boxy").exists());
    q.hot("Ctrl+Z");
    rest(&mut q);
    assert!(space.join("Tea.boxy").exists());
    // Where a box lies is written down.
    let f = space.join("_space/idex/_.ican");
    let was = std::fs::read_to_string(&f).unwrap();
    let r = q.need("Otto");
    q.drag((r.center().x + 60.0, r.min.y - 4.0), (r.center().x + 100.0, r.min.y + 60.0));
    until(&mut q, "the place of a box", |_| std::fs::read_to_string(&f).is_ok_and(|t| t != was));

    // The Overview finds what is in the boxes.
    q.shell.section(area(&q), "overview", Some(true));
    q.settle();
    until(&mut q, "the tree", |q| q.says("Overview") && q.says("Production plan"));
    // The tips at the bottom name a hotkey that is called the same.
    let r = q.stage.texts.iter().filter(|t| t.0 == "Search").map(|t| t.1).min_by(|a, b| a.min.y.total_cmp(&b.min.y)).unwrap();
    q.click_at(r.center().x, r.center().y);
    q.write("boots");
    until(&mut q, "no box has that name", |q| q.says("Nothing fits"));
    q.click("Look into the texts too");
    until(&mut q, "a piece of a text", |q| q.stage.texts.iter().any(|t| t.0.contains("Rubber boots") && t.0.contains('…')));
}
