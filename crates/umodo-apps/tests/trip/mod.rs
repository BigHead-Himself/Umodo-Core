//! A made-up space for the tests of the Overview, and how they look at the panel that it is in.
#![allow(dead_code)]

pub use serde_json::json;
use std::path::Path;
pub use umodo_shell::quiet::Quiet;
pub use umodo_try::{World, rest, until};

/// A space with a stak, two boxes, a folder, another space and something that is drawn.
pub fn trip(root: &Path) {
    let w = |p: &str, s: &str| {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    };
    w("_space/id.json", "{\"umodo\":\"id/1\",\"id\":\"tr1p00000001\"}\n");
    w("Report/_.stak", concat!("{\"umodo\":\"stak/1\",\"title\":\"Report\"}\n", "{\"text\":\"Three weeks by the river.\"}\n", "{\"box\":\"Costs\",\"id\":\"c0st\",\"level\":1}\n", "{\"text\":\"Mostly for hotels.\"}\n", "{\"title\":\"What was left\",\"level\":1}\n",
        "{\"text\":\"A second night in Porto.\"}\n", "{\"box\":\"Flights\",\"id\":\"fl1g\",\"level\":2}\n", "{\"text\":\"Three of them.\"}\n"));
    w("Packing.boxy", "{\"umodo\":\"boxy/1\",\"title\":\"Packing\"}\n{\"text\":\"Rain jacket and two jumpers.\"}\n");
    w("Ideas.boxy", "{\"umodo\":\"boxy/1\",\"title\":\"Ideas\"}\n{\"text\":\"A day at the sea.\"}\n");
    w("Old/2019.md", "By the river.\n");
    w("Next/_space/id.json", "{\"umodo\":\"id/1\",\"id\":\"n3xt00000001\"}\n");
    w("Next/Madeira.boxy", "{\"umodo\":\"boxy/1\",\"title\":\"Madeira\"}\n{\"text\":\"In spring.\"}\n");
    w("_space/idex/_.draw", r##"{"umodo":"draw/1","space":{"on":"canvas"},"objects":[{"object":"ellipse","id":"a1b2","name":"the best part","named":true,"points":[[0,0],[100,40]]}]}"##);
    w("_space/idex/_.ican", r#"{"umodo":"ican/1","things":[{"box":"Report/_.stak","at":[0,0],"placed":true},{"box":"Packing.boxy","at":[600,0],"placed":true},{"box":"Ideas.boxy","at":[600,200],"placed":true},{"draws":["a1b2"],"in":"Report/_.stak"}]}"#);
}

/// The tree begins below the two buttons that make something.
pub fn below(q: &Quiet) -> f32 {
    q.need("New Folder").max.y
}

/// The tree in the panel at the right: what it says, from top to bottom.
pub fn panel(q: &Quiet) -> Vec<String> {
    let mut l: Vec<_> = q.stage.texts.iter().filter(|t| t.1.min.x > 1130.0 && t.1.min.y > below(q) && t.1.min.y < 760.0).collect();
    l.sort_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y));
    // Icons are letters of a font of their own, and "S" is the button that leaves only one row.
    l.into_iter().map(|t| t.0.trim_matches(|c: char| c >= '\u{E000}' || c == ' ').to_string()).filter(|t| !t.is_empty() && t != "S").collect()
}

/// Pictures for whoever wants to look: where UMODO_LOOK says.
pub fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

/// A row of the tree, not the box of the same name on the canvas.
pub fn row(q: &Quiet, text: &str) -> (f32, f32) {
    let r = q.stage.texts.iter().filter(|t| t.0 == text && t.1.min.x > 1130.0 && t.1.min.y > below(q)).map(|t| t.1).next().unwrap_or_else(|| panic!("no row {text:?} in {:?}", panel(q)));
    (r.center().x, r.center().y)
}

pub fn click(q: &mut Quiet, text: &str) {
    let (x, y) = row(q, text);
    q.click_at(x, y);
    rest(q);
}

/// Writes into the search field of the panel. The tips at the bottom name a hotkey that is called the same.
pub fn look_for(q: &mut Quiet, text: &str) {
    let r = q.stage.texts.iter().filter(|t| t.0 == "Search").map(|t| t.1).min_by(|a, b| a.min.y.total_cmp(&b.min.y)).expect("the search field");
    q.click_at(r.center().x, r.center().y);
    q.write(text);
    rest(q);
}

/// Ctrl and the middle button on a row: to it on the other surface.
pub fn slide(q: &mut Quiet, text: &str) {
    let (x, y) = row(q, text);
    q.stage.hold(egui::Modifiers { ctrl: true, command: true, ..Default::default() });
    q.press(x, y, egui::PointerButton::Middle);
    q.stage.hold(egui::Modifiers::NONE);
    rest(q);
}

/// The button of a pack: the six stand evenly in the strip where Explorer has its address.
pub fn pack(q: &mut Quiet, n: usize) {
    q.click_at(1165.0 + 40.0 * n as f32, 131.0);
    rest(q);
}
