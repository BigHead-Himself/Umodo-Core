//! The address and the search bar of Explorer in wide and narrow windows. One test, since a process has one core.

use egui::Pos2;
use serde_json::json;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

/// The search field, by its icon in the middle of the window: the trees at the left have such fields too.
fn field(q: &Quiet) -> Pos2 {
    let c = metalcore::icons::find("search").unwrap();
    q.stage.texts.iter().filter(|t| t.0.contains(c) && t.1.min.y < 170.0).map(|t| t.1.center()).max_by(|a, b| a.x.total_cmp(&b.x)).expect("the search field")
}

/// Whether a name is among the results.
fn found(q: &Quiet, name: &str) -> bool {
    let from = q.need("Name").min;
    q.stage.texts.iter().any(|t| t.0.starts_with(name) && t.1.min.y > from.y && (t.1.min.x - from.x).abs() < 60.0)
}

#[test]
fn the_address_and_a_tall_search() {
    let w = World::new("bar");
    let at = w.home.join("studio/Harbor Lights/Script");
    let mut q = w.window("explorer", "contents", json!({ "path": at }));
    for wide in [1400.0, 820.0, 560.0] {
        q.size(wide, 760.0);
        until(&mut q, "the folder", |q| found(q, "shot list"));

        // The folders stand in one line, with the arrows between them at the same height.
        let row: Vec<(String, egui::Rect)> = q.stage.texts.iter().filter(|t| t.1.min.y > 38.0 && t.1.max.y < 66.0 && t.1.min.x > 60.0).cloned().collect();
        let names: Vec<f32> = row.iter().filter(|t| t.0 == "Script" || t.0 == "Harbor Lights").map(|t| t.1.center().y).collect();
        assert_eq!(names.len(), 2, "{wide}: {row:?}");
        let c = metalcore::icons::find("chevron-right").unwrap();
        let arrows: Vec<f32> = row.iter().filter(|t| t.0.contains(c)).map(|t| t.1.center().y).collect();
        assert!(!arrows.is_empty() && arrows.iter().all(|y| (y - names[0]).abs() < 2.5), "{wide}: names at {names:?}, arrows at {arrows:?}");

        // The lower edge of the search bar is dragged down: a field of several lines, right below what was above it.
        let (new, f) = (icon(&q, "plus"), field(&q));
        let edge = q.need("Name").min.x.max(f.x) + if wide > 1000.0 { 200.0 } else { 100.0 };
        q.drag((edge, f.y + 14.0), (edge, f.y + 14.0 + 75.0));
        rest(&mut q);
        let tall = field(&q);
        assert!(tall.y - new.center().y < 45.0 || tall.y < 170.0, "no hole above it");
        q.click_at(tall.x + 60.0, tall.y);
        q.write("draft");
        q.hot("Enter");
        q.write("!3");
        rest(&mut q);
        look(&q, &format!("bar-{wide}"));
        until(&mut q, "what fits both lines", |q| found(q, "harbor-lights draft 4") && !found(q, "harbor-lights draft 3") && !found(q, "shot list"));

        // Back up: a single line in its usual place. The edge has stayed where the mouse let go of it.
        q.hot("Ctrl+A").hot("Backspace");
        rest(&mut q);
        q.drag((edge, f.y + 14.0 + 75.0), (edge, f.y + 5.0));
        rest(&mut q);
        assert!((field(&q) - f).length() < 3.0, "{wide}: it was at {f:?} and is at {:?}", field(&q));
    }

    // A folder in the address goes there.
    q.size(1400.0, 760.0);
    let c = q.stage.texts.iter().find(|t| t.0 == "Harbor Lights" && t.1.max.y < 66.0).unwrap().1.center();
    q.click_at(c.x, c.y);
    until(&mut q, "the folder above", |q| found(q, "Footage"));
}
