//! What the tests of nodes share: a space, two doos to put into it, and where things are on its canvas.
#![allow(dead_code, unused_imports)]

pub use serde_json::{Value, json};
use std::path::PathBuf;
pub use umodo_shell::quiet::Quiet;
pub use umodo_try::{World, rest, run, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
pub fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/nodes-{name}.png"));
    }
}

/// "Shout" writes words large with something at the end, and "Letters" says how many there are, and gives them on.
pub fn world(name: &str) -> (World, PathBuf) {
    let w = World::new(name);
    let dir = w.core.home.assets("doos").join("Test");
    std::fs::create_dir_all(&dir).unwrap();
    let doo = |name: &str, code: &str, side: Value| {
        std::fs::write(dir.join(name), format!("import json, sys\ngiven = json.load(sys.stdin)\nprint(json.dumps({code}))\n")).unwrap();
        std::fs::write(dir.join(format!("{name}.udoo")), side.to_string()).unwrap();
    };
    doo("shout.py", "{'loud': given['words'].upper() + given['end']}", json!({"umodo": "doo/1", "title": "Shout", "good-for": ["node"],
        "inputs": [{"input": "words", "title": "Words", "needed": true}, {"input": "end", "title": "Ends with", "default": "!"}], "outputs": [{"output": "loud", "title": "Loud"}]}));
    doo("letters.py", "{'count': len(given['text']), 'same': given['text']}", json!({"umodo": "doo/1", "title": "Letters", "good-for": ["node"],
        "inputs": [{"input": "text", "title": "Text", "needed": true}], "outputs": [{"output": "count", "title": "How many", "type": "number"}, {"output": "same", "title": "The same"}]}));
    w.core.reload();
    let space = w.core.home.spaces().join("Wires");
    std::fs::create_dir_all(&space).unwrap();
    (w, space)
}

fn place(q: &Quiet, text: &str) -> egui::Rect {
    q.stage.texts.iter().filter(|t| t.0 == text && t.1.min.x > 215.0 && t.1.max.x < 1120.0).map(|t| t.1).next().unwrap_or_else(|| panic!("no node says {text:?}: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>()))
}

/// Where a node says this, on the canvas between the panels.
pub fn spot(q: &Quiet, text: &str) -> (f32, f32) {
    let r = place(q, text);
    (r.center().x, r.center().y)
}

/// Where the wires of an output or an input begin: at the edge of its box, beside its name.
pub fn end(q: &Quiet, text: &str, out: bool) -> (f32, f32) {
    let r = place(q, text);
    (if out { r.max.x + 10.0 } else { r.min.x - 10.0 }, r.center().y)
}

pub fn click(q: &mut Quiet, text: &str) {
    let at = spot(q, text);
    q.click_at(at.0, at.1);
    rest(q);
}

/// Adds something from the section "Add", by its name.
pub fn add(q: &mut Quiet, name: &str) {
    let field = q.need("Add").center() + egui::vec2(0.0, 30.0);
    q.click_at(field.x, field.y);
    q.hot("Ctrl+A");
    q.write(name);
    // In the list below, not in the field, nor on the canvas.
    let row = |q: &Quiet| q.stage.texts.iter().find(|t| t.0 == name && t.1.max.x < 205.0 && t.1.min.y > field.y + 12.0).map(|t| t.1.center());
    until(q, name, |q| row(q).is_some());
    let at = row(q).unwrap();
    q.click_at(at.x, at.y);
    rest(q);
}
