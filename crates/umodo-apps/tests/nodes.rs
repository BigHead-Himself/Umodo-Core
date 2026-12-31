//! Nodes on a canvas: doos in boxes pass on what comes out of them along wires, which never go in a circle, and all of it is
//! there again after a restart. One test, since a process has one core.

mod wires;

use wires::*;

#[test]
fn doos_on_a_canvas() {
    let (w, space) = world("nodes");
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    run(&mut q, "idex", "add", Value::Null);
    add(&mut q, "Shout");
    look(&q, "one");
    let at = spot(&q, "Shout");
    q.drag(at, (480.0, 200.0));
    add(&mut q, "Letters");
    let at = spot(&q, "Letters");
    q.drag(at, (840.0, 300.0));
    rest(&mut q);
    // Something to begin with, and what comes out is passed on.
    let words = spot(&q, "Words");
    q.click_at(words.0 + 90.0, words.1);
    q.write("good morning");
    q.drag(end(&q, "Loud", true), end(&q, "Text", false));
    rest(&mut q);
    look(&q, "wired");
    // The second one needs the first, which runs before it.
    q.hot("Escape");
    click(&mut q, "Letters");
    q.hot("Ctrl+Enter");
    until(&mut q, "what came out of both", |q| q.says("GOOD MORNING!") && q.says("13"));
    look(&q, "ran");
    // Something else goes in: both run again by themselves.
    q.click_at(words.0 + 90.0, words.1);
    q.hot("Ctrl+A");
    q.write("good night");
    until(&mut q, "both ran again", |q| q.says("GOOD NIGHT!") && q.says("11"));
    // Back into the first one would be a circle.
    q.drag(end(&q, "The same", true), end(&q, "Words", false));
    rest(&mut q);
    look(&q, "circle");
    assert!(q.stage.texts.iter().any(|t| t.0.contains("in a circle")) && q.says("good night"), "a loop is refused");
    // A result that is kept stays, whatever goes in.
    click(&mut q, "Letters");
    q.click("Keep the result");
    rest(&mut q);
    q.click_at(words.0 + 90.0, words.1);
    q.hot("Ctrl+A");
    q.write("good");
    until(&mut q, "only the first ran again", |q| q.says("GOOD!"));
    rest(&mut q);
    assert!(q.says("11") && q.says("GOOD NIGHT!"));
    look(&q, "kept");
    // All of it is there again after a restart, and nothing runs for that.
    until(&mut q, "it is written down", |_| std::fs::read_to_string(space.join("Shout.boxy")).is_ok_and(|t| t.contains("\"words\":\"good\"")));
    let runs = |w: &World| (w.core.log.of("shout.py").0, w.core.log.of("letters.py").0);
    let before = runs(&w);
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    until(&mut q, "what came out before", |q| q.says("GOOD!") && q.says("GOOD NIGHT!") && q.says("11"));
    rest(&mut q);
    look(&q, "again");
    assert_eq!(before, runs(&w), "opening it runs nothing");
    // Let go, it takes in what it has missed.
    click(&mut q, "Letters");
    q.click("Keep the result");
    until(&mut q, "it ran again", |q| q.says("5") && !q.says("GOOD NIGHT!"));

    // Pulled off its input, a wire is cut, and Ctrl+Z brings it back.
    let wires = || std::fs::read_to_string(space.join("_space/idex/_.ican")).unwrap().matches("\"flow\"").count();
    until(&mut q, "one wire is written down", |_| wires() == 1);
    q.drag(end(&q, "Text", false), (700.0, 700.0));
    look(&q, "pulled");
    until(&mut q, "it is cut", |_| wires() == 0);
    q.hot("Ctrl+Z");
    until(&mut q, "it is back", |_| wires() == 1);
    // So does Delete, once it was clicked.
    let (a, b) = (end(&q, "Loud", true), end(&q, "Text", false));
    q.click_at((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    look(&q, "picked");
    q.hot("Delete");
    until(&mut q, "it is cut again", |_| wires() == 0);
    q.hot("Ctrl+Z");
    until(&mut q, "it is back again", |_| wires() == 1);
    // V and B are letters for whoever writes, and nothing else.
    let words = spot(&q, "Words");
    q.click_at(words.0 + 90.0, words.1);
    q.hot("Ctrl+A");
    q.write("vb");
    until(&mut q, "what was written", |q| q.says("VB!"));
}
