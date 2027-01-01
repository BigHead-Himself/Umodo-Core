//! A drag with the right button moves what lies under the mouse: lists, panels, pages, canvases, and parts of apps in boxes. One
//! test, since a process has one core.

use egui::{Modifiers, PointerButton};
use serde_json::json;
use umodo_host::How;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

/// Drags with the right button, in steps, and lets go.
fn pull(q: &mut Quiet, from: (f32, f32), by: (f32, f32)) {
    q.at(from.0, from.1);
    q.stage.button(from.0, from.1, PointerButton::Secondary, true);
    q.frame();
    for n in 1..=12 {
        let t = n as f32 / 12.0;
        q.stage.mouse(from.0 + by.0 * t, from.1 + by.1 * t);
        q.frame();
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    rest(q);
    q.stage.button(from.0 + by.0, from.1 + by.1, PointerButton::Secondary, false);
    rest(q);
}

fn with_ctrl(q: &mut Quiet, from: (f32, f32), by: (f32, f32)) {
    q.stage.hold(Modifiers { ctrl: true, command: true, ..Default::default() });
    pull(q, from, by);
    q.stage.hold(Modifiers::NONE);
    rest(q);
}

/// Where a text is, not the same one in a panel.
fn there(q: &Quiet, s: &str, x: std::ops::Range<f32>) -> egui::Pos2 {
    q.stage.texts.iter().find(|t| t.0 == s && x.contains(&t.1.min.x)).unwrap_or_else(|| panic!("{s} isn't in sight: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>())).1.min
}

/// Whether a menu is open. The bar with tips at the bottom may name the same commands.
fn menu(q: &Quiet) -> bool {
    q.stage.texts.iter().any(|t| t.0 == "Rename" && t.1.max.y < 870.0)
}

fn near(a: egui::Pos2, b: egui::Pos2, by: (f32, f32)) -> bool {
    (b - a - egui::vec2(by.0, by.1)).length() < 1.5
}

#[test]
fn the_right_button_moves_things() {
    let w = World::new("pan");
    let folder = w.home.join("studio/Box");
    std::fs::create_dir_all(&folder).unwrap();
    for n in 0..80 {
        std::fs::write(folder.join(format!("f{n:02}.txt")), "x").unwrap();
    }
    let few = w.home.join("studio/Few");
    std::fs::create_dir_all(&few).unwrap();
    std::fs::write(few.join("one.txt"), "x").unwrap();
    let list = json!({ "path": folder, "seek": { "umodo": "seek/1", "view": { "as": "list" } } });

    // A list. No menu opens after it, and one does after a click.
    let mut q = w.window("explorer", "contents", list.clone());
    until(&mut q, "the files", |q| q.says("f12.txt"));
    let mid = 215.0..1100.0;
    let was = there(&q, "f12.txt", mid.clone());
    pull(&mut q, (700.0, 600.0), (30.0, -150.0));
    assert!(near(was, there(&q, "f12.txt", mid.clone()), (0.0, -150.0)), "{was} {}", there(&q, "f12.txt", mid.clone()));
    assert!(!menu(&q), "a menu: {:?}", q.stage.texts.iter().filter(|t| t.0 == "Rename").collect::<Vec<_>>());
    let c = there(&q, "f12.txt", mid.clone());
    q.press(c.x + 5.0, c.y + 5.0, PointerButton::Secondary);
    assert!(menu(&q), "no menu");
    q.hot("Escape");
    // The mouse can leave the list.
    let was = there(&q, "f20.txt", mid.clone());
    pull(&mut q, (700.0, 200.0), (0.0, -160.0));
    assert!(near(was, there(&q, "f20.txt", mid.clone()), (0.0, -160.0)));

    // A page, and a list in one of its boxes. With Ctrl, the page moves although the mouse is over the list.
    let shelf = w.core.home.spaces().join("Shelf");
    std::fs::create_dir_all(shelf.join("_space")).unwrap();
    std::fs::write(shelf.join("_space/id.json"), "{\"umodo\":\"id/1\",\"id\":\"sh3lf0000001\"}\n").unwrap();
    let many: String = (0..60).map(|n| format!("{{\"text\":\"Line {n:02}\"}}\n")).collect();
    let ui = json!({ "area": "contents", "app": "explorer", "opens": "../../../../studio/Box", "state": { "seek": list["seek"] } });
    let page = shelf.join("Papers.boxy");
    std::fs::write(&page, format!("{{\"umodo\":\"boxy/1\",\"title\":\"Papers\"}}\n{{\"embed\":\"Box\",\"ui\":{ui},\"height\":300}}\n{many}")).unwrap();
    let of = q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().area;
    q.shell.open("idex", "page", How::Here, Some(of), json!({ "path": page }));
    until(&mut q, "the page with the list in it", |q| q.says("Line 03") && q.says("f03.txt"));
    let all = 0.0..1100.0;
    let (line, file) = (there(&q, "Line 03", all.clone()), there(&q, "f03.txt", all.clone()));
    let in_list = (file.x + 200.0, file.y + 60.0);
    pull(&mut q, in_list, (0.0, -40.0));
    assert!(near(file, there(&q, "f03.txt", all.clone()), (0.0, -40.0)) && near(line, there(&q, "Line 03", all.clone()), (0.0, 0.0)), "only the list");
    with_ctrl(&mut q, in_list, (0.0, -50.0));
    assert!(near(file, there(&q, "f03.txt", all.clone()), (0.0, -90.0)) && near(line, there(&q, "Line 03", all.clone()), (0.0, -50.0)), "all of the page: {line} {}", there(&q, "Line 03", all.clone()));
    let c = there(&q, "Line 03", all.clone());
    pull(&mut q, (c.x + 300.0, c.y + 8.0), (0.0, 50.0));
    assert!(near(line, there(&q, "Line 03", all.clone()), (0.0, 0.0)));

    // A canvas goes both ways. Over a box in which nothing can move, all of it moves too.
    std::fs::write(shelf.join("Two.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Two\"}\n{\"text\":\"Only a line\"}\n").unwrap();
    let ui = json!({ "area": "contents", "app": "explorer", "opens": "../../../../studio/Few", "state": { "seek": list["seek"] } });
    std::fs::write(shelf.join("Few.boxy"), format!("{{\"umodo\":\"boxy/1\",\"title\":\"Few\"}}\n{{\"embed\":\"Few\",\"ui\":{ui},\"height\":270}}\n")).unwrap();
    std::fs::create_dir_all(shelf.join("_space/idex")).unwrap();
    std::fs::write(shelf.join("_space/idex/_.ican"), "{\"umodo\":\"ican/1\",\"things\":[{\"box\":\"Two.boxy\",\"at\":[0,0],\"placed\":true},{\"box\":\"Few.boxy\",\"at\":[0,200],\"size\":[420,340],\"placed\":true},{\"box\":\"Papers.boxy\",\"at\":[600,0],\"size\":[420,500],\"placed\":true}]}").unwrap();
    let mut q = w.window("idex", "canvas", json!({ "path": shelf }));
    until(&mut q, "the canvas", |q| q.says("Only a line") && q.says("one.txt"));
    let (text, file) = (there(&q, "Only a line", all.clone()), there(&q, "one.txt", all.clone()));
    pull(&mut q, (250.0, 760.0), (120.0, -90.0));
    assert!(near(text, there(&q, "Only a line", all.clone()), (120.0, -90.0)), "{text} {}", there(&q, "Only a line", all.clone()));
    pull(&mut q, (text.x + 125.0, text.y - 85.0), (-60.0, 40.0));
    assert!(near(text, there(&q, "Only a line", all.clone()), (60.0, -50.0)), "over a box");
    let c = there(&q, "one.txt", all.clone());
    pull(&mut q, (c.x + 60.0, c.y + 60.0), (-60.0, 50.0));
    assert!(near(text, there(&q, "Only a line", all.clone()), (0.0, 0.0)) && near(file, there(&q, "one.txt", all.clone()), (0.0, 0.0)), "over a box with nothing to move in it: {text} {}", there(&q, "Only a line", all.clone()));
    assert!(!menu(&q));
}
