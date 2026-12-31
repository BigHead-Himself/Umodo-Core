//! Controls that are wired to nodes, one doo out of several, and nodes on a page with the wires along its margins. One test,
//! since a process has one core.

mod wires;

use wires::*;

#[test]
fn controls_groups_and_pages() {
    let (w, space) = world("node-groups");
    // What a program or a person may have written.
    let doos = "../../../assets/doos/Test";
    std::fs::write(space.join("One.boxy"), format!("{{\"umodo\":\"boxy/1\"}}\n{{\"embed\":\"shout\",\"id\":\"one\",\"file\":\"{doos}/shout.py\",\"with\":{{\"words\":\"tea\"}}}}\n")).unwrap();
    std::fs::write(space.join("Two.boxy"), format!("{{\"umodo\":\"boxy/1\"}}\n{{\"embed\":\"letters\",\"id\":\"two\",\"file\":\"{doos}/letters.py\"}}\n")).unwrap();
    std::fs::create_dir_all(space.join("_space/idex")).unwrap();
    std::fs::write(space.join("_space/idex/_.ican"), json!({"umodo": "ican/1", "things": [
        {"box": "One.boxy", "at": [-240, -200], "size": [320, 0], "placed": true},
        {"box": "Two.boxy", "at": [130, -100], "size": [320, 0], "placed": true}], "wires": [{"from": "one.loud", "to": "two.text", "type": "flow"}]}).to_string()).unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": space }));
    run(&mut q, "idex", "add", Value::Null);
    until(&mut q, "both nodes", |q| q.says("Shout") && q.says("Letters"));
    look(&q, "read");
    add(&mut q, "Slider");
    look(&q, "slider");
    // A control passes on where it stands: its output is at the right edge of its box while the mouse is there.
    let (from, to) = (spot(&q, "Slider"), spot(&q, "Ends with"));
    q.drag((844.0, from.1), (219.0, to.1));
    rest(&mut q);
    click(&mut q, "Letters");
    q.hot("Ctrl+Enter");
    until(&mut q, "the number at the end", |q| q.says("TEA50") && q.says("5"));
    look(&q, "fed");
    q.drag((698.0, from.1), (763.0, from.1));
    until(&mut q, "all of them follow the slider", |q| q.says("TEA100") && q.says("6"));
    // A button that is wired to a node runs it.
    add(&mut q, "Button");
    let runs = w.core.log.of("shout.py").0;
    let (from, to) = (spot(&q, "Run"), spot(&q, "Shout"));
    q.drag((811.0, from.1), (219.0, to.1));
    rest(&mut q);
    q.click_at(from.0, from.1);
    until(&mut q, "it ran once more", |_| w.core.log.of("shout.py").0 == runs + 1);
    look(&q, "button");
    // One doo out of both, which takes what comes from outside.
    q.hot("Ctrl+A");
    rest(&mut q);
    look(&q, "several");
    q.click("Make doo group");
    let f = w.core.home.assets("doos").join("Shout and Letters.udoos");
    until(&mut q, "the group", |q| f.is_file() && q.says("Shout and Letters"));
    look(&q, "group");
    let out = w.core.try_doo("Shout and Letters", &json!({"slider": 7}).as_object().unwrap().clone(), &|| false).unwrap().out;
    assert_eq!(Value::Object(out), json!({"count": 4, "same": "TEA7"}));
    q.hot("Ctrl+Enter");
    until(&mut q, "what came out of the group", |q| q.stage.texts.iter().filter(|t| t.0 == "TEA100").count() >= 4);
    look(&q, "group-ran");

    // On a page, what comes from other boxes of the space shows too, and wires go along the margins.
    let mut p = w.window("idex", "page", json!({ "path": space.join("One.boxy") }));
    until(&mut p, "the node on its page", |q| q.says("TEA100") && q.says("Ends with"));
    look(&p, "page");
    std::fs::write(space.join("Both.boxy"), format!("{{\"umodo\":\"boxy/1\"}}\n{{\"box\":\"Both of them\"}}\n{{\"text\":\"The first one writes it large.\"}}\n{{\"embed\":\"shout\",\"id\":\"a\",\"file\":\"{doos}/shout.py\",\"with\":{{\"words\":\"rain\"}}}}\n{{\"text\":\"The second one counts.\"}}\n{{\"embed\":\"letters\",\"id\":\"b\",\"file\":\"{doos}/letters.py\"}}\n{{\"wire\":\"a.loud\",\"to\":\"b.text\"}}\n")).unwrap();
    let mut p = w.window("idex", "page", json!({ "path": space.join("Both.boxy") }));
    until(&mut p, "both nodes on one page", |q| q.says("Shout") && q.says("Letters"));
    look(&p, "margins");
}
