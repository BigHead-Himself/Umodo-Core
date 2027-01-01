//! Jumping and diving: from any area to a page or a canvas and back, by a drag with a key held. One test, since a process has
//! one core.

use egui::{Key, Modifiers, PointerButton, vec2};
use serde_json::json;
use umodo_host::{Area, How};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

fn now(q: &Quiet) -> (Area, String, String) {
    let k = q.shell.window(q.win).unwrap().now();
    let t = k.focus.and_then(|s| k.inner.get(&s)).or(k.inner.values().next()).unwrap().now();
    (t.area, t.app.clone(), t.kind.clone())
}

/// The list has it in sight. The preview at the right says what is in the folder as well.
fn lists(q: &Quiet, file: &str) -> bool {
    q.stage.texts.iter().any(|t| t.0 == file && t.1.min.x < 600.0)
}

/// Presses the mouse with a key held, and moves it so far, in steps. Without letting go.
fn pull(q: &mut Quiet, key: Key, b: PointerButton, from: (f32, f32), by: (f32, f32)) {
    q.at(from.0, from.1);
    q.stage.key(key, true);
    q.frame();
    q.stage.button(from.0, from.1, b, true);
    q.frame();
    q.stage.key(key, false);
    for n in 1..=12 {
        let t = n as f32 / 12.0;
        q.stage.mouse(from.0 + by.0 * t, from.1 + by.1 * t);
        q.frame();
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    rest(q);
}

fn drop(q: &mut Quiet, b: PointerButton, at: (f32, f32)) {
    q.stage.button(at.0, at.1, b, false);
    rest(q);
    until(q, "it has landed", |q| q.shell.fly.is_none());
    rest(q);
}

fn jump(q: &mut Quiet, key: Key, b: PointerButton, from: (f32, f32), by: (f32, f32)) {
    pull(q, key, b, from, by);
    drop(q, b, (from.0 + by.0, from.1 + by.1));
}

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

#[test]
fn there_and_back() {
    const L: PointerButton = PointerButton::Primary;
    const R: PointerButton = PointerButton::Secondary;
    let w = World::new("jump");
    let spaces = w.core.home.spaces();
    let shelf = spaces.join("Shelf");
    std::fs::create_dir_all(shelf.join("_space")).unwrap();
    std::fs::write(shelf.join("_space/id.json"), "{\"umodo\":\"id/1\",\"id\":\"sh3lf0000001\"}\n").unwrap();
    let page = shelf.join("Papers.boxy");
    std::fs::write(&page, "{\"umodo\":\"boxy/1\",\"title\":\"Papers\"}\n{\"text\":\"What came in\"}\n").unwrap();
    std::fs::create_dir_all(w.home.join("studio/Box")).unwrap();
    for n in 0..60 {
        std::fs::write(w.home.join(format!("studio/Box/f{n:02}.txt")), "x").unwrap();
    }
    let shows = json!({ "path": w.home.join("studio/Box"), "seek": { "umodo": "seek/1", "view": { "as": "list" } } });

    // A page is used, then a folder in the same place.
    let mut q = w.window("idex", "page", json!({ "path": page }));
    until(&mut q, "the page", |q| q.says("What came in"));
    let of = now(&q).0;
    q.shell.open("explorer", "contents", How::Tab, Some(of), shows);
    until(&mut q, "the folder", |q| q.says("f03.txt"));
    q.at(700.0, 450.0);
    q.wheel(-600.0);
    until(&mut q, "further down in it", |q| q.says("f30.txt") && !lists(q, "f01.txt"));
    let (area, app, _) = now(&q);
    assert_eq!(app, "explorer");
    let before = q.need("f30.txt");

    // Less than half of the way, and back again: nothing has happened.
    pull(&mut q, Key::Backtick, L, (700.0, 450.0), (0.0, 120.0));
    assert!(q.shell.fly.is_some() && q.says("f30.txt") && now(&q).1 == "idex", "{:?}", now(&q));
    let on = q.need("f30.txt");
    look(&q, "jump-1");
    q.stage.mouse(700.0, 452.0);
    drop(&mut q, L, (700.0, 452.0));
    assert_eq!((now(&q).0, now(&q).1.as_str()), (area, "explorer"));
    assert!((q.need("f30.txt").min.y - before.min.y).abs() < 1.0 && on.height() <= before.height() + 0.5);

    // All of it: the folder is in a box on the page, just as it was, and the page doesn't know it.
    pull(&mut q, Key::Backtick, L, (700.0, 450.0), (0.0, 300.0));
    look(&q, "jump-2");
    drop(&mut q, L, (700.0, 750.0));
    assert_eq!(now(&q).1, "idex");
    assert!(q.says("What came in") && q.says("f30.txt"), "{:?}", q.stage.texts);
    look(&q, "jump-3");
    assert_eq!(q.shell.guests.values().map(|g| g.area).collect::<Vec<_>>(), [area], "it is the same one");
    std::thread::sleep(std::time::Duration::from_millis(1000));
    rest(&mut q);
    assert!(!std::fs::read_to_string(&page).unwrap().contains("explorer"));

    // Up again from the box.
    let c = q.need("f30.txt").center();
    jump(&mut q, Key::Backtick, L, (c.x, c.y), (60.0, -300.0));
    assert_eq!((now(&q).0, now(&q).1.as_str()), (area, "explorer"));
    assert!(q.says("f30.txt") && !lists(&q, "f01.txt") && q.shell.guests.is_empty());
    look(&q, "jump-4");

    // To a new canvas, and into the same box again after a dive.
    q.stage.hold(Modifiers::ALT);
    pull(&mut q, Key::Backtick, R, (700.0, 450.0), (-300.0, 60.0));
    q.stage.hold(Modifiers::NONE);
    drop(&mut q, R, (400.0, 510.0));
    assert_eq!((now(&q).1.as_str(), now(&q).2.as_str()), ("idex", "canvas"));
    look(&q, "jump-5");
    let c = q.need("f30.txt").center();
    let was = q.shell.guests.values().next().unwrap().rect;
    jump(&mut q, Key::Backtick, L, (c.x, c.y), (300.0, 0.0));
    assert_eq!(now(&q).1, "explorer");
    jump(&mut q, Key::Backtick, R, (700.0, 450.0), (-300.0, 0.0));
    let is = q.shell.guests.values().next().unwrap().rect;
    assert!((is.center() - was.center()).length() < 3.0 && (is.size() - was.size()).length() < 3.0, "{was:?} {is:?}");

    // Kept, it is a box like the others, and is still the same one.
    let g = q.shell.guests.values().next().unwrap();
    let (area, top) = (g.area, g.rect.right_top() + vec2(-31.0, -13.0));
    q.click_at(top.x, top.y);
    until(&mut q, "it is on the canvas", |q| q.shell.guests.keys().any(|k| q.shell.guests[k].here && !k.2.starts_with("guest")));
    rest(&mut q);
    assert_eq!(q.shell.guests.values().filter(|g| g.here).map(|g| g.area).collect::<Vec<_>>(), [area]);
    assert!(q.says("f30.txt") && !lists(&q, "f01.txt"));
    until(&mut q, "it is in the file", |_| spaces.join("space-1/_space/idex/_.ican").is_file() && std::fs::read_to_string(spaces.join("space-1/_space/idex/_.ican")).unwrap().contains("studio/Box"));
    look(&q, "jump-6");
    let c = q.need("f30.txt").center();
    jump(&mut q, Key::Backtick, L, (c.x, c.y), (0.0, -300.0));
    assert_eq!(now(&q).0, area);
    jump(&mut q, Key::Backtick, R, (700.0, 450.0), (-300.0, 0.0));
    let here: Vec<_> = q.shell.guests.iter().filter(|g| g.1.here).map(|(k, g)| (k.2.clone(), g.area)).collect();
    assert!(here.len() == 1 && here[0].1 == area && !here[0].0.starts_with("guest"), "back into its own box: {here:?}");

    // Esc is about the whole app area, with all that is in it.
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio/Box") }));
    until(&mut q, "a folder", |q| q.says("f03.txt"));
    let one = now(&q).0;
    q.shell.open("idex", "page", How::Beside, Some(one), json!({ "path": page }));
    until(&mut q, "a page beside it", |q| q.says("What came in"));
    let two: Vec<Area> = q.shell.window(q.win).unwrap().now().inner.values().map(|i| i.now().area).collect();
    assert_eq!(two.len(), 2);
    pull(&mut q, Key::Escape, R, (400.0, 450.0), (-330.0, 0.0));
    look(&q, "jump-7");
    drop(&mut q, R, (70.0, 450.0));
    assert_eq!((q.shell.window(q.win).unwrap().now().inner.len(), now(&q).2.as_str()), (1, "canvas"));
    let mut in_box: Vec<Area> = q.shell.guests.values().filter(|g| g.here).map(|g| g.area).collect();
    in_box.sort();
    assert_eq!(in_box, two);
    look(&q, "jump-8");
    let c = q.need("What came in").center();
    jump(&mut q, Key::Escape, L, (c.x, c.y), (0.0, -330.0));
    let k = q.shell.window(q.win).unwrap().now();
    let mut now_there: Vec<Area> = k.inner.values().map(|i| i.now().area).collect();
    now_there.sort();
    assert_eq!((now_there, k.apps.values().next().unwrap().now().app.as_str()), (two, "explorer"));
    look(&q, "jump-9");

    // An app doesn't take in an area of any other: then the page shows it in full.
    std::fs::write(shelf.join("Tasks.boxy"), "{\"umodo\":\"boxy/1\",\"title\":\"Tasks\"}\n{\"text\":\"What to do\"}\n{\"embed\":\"Doos\",\"ui\":{\"area\":\"code\",\"app\":\"doos\"},\"height\":300}\n").unwrap();
    q.shell.open("idex", "page", How::Here, Some(one), json!({ "path": shelf.join("Tasks.boxy") }));
    until(&mut q, "the doos are in the page", |q| q.says("What to do") && q.shell.guests.values().any(|g| g.here && g.app == "doos"));
    let c = q.shell.guests.values().find(|g| g.here && g.app == "doos").unwrap().rect.center();
    jump(&mut q, Key::Backtick, L, (c.x, c.y), (0.0, -330.0));
    until(&mut q, "only the doos", |q| q.says("Back to its box") && !q.says("What to do"));
    look(&q, "jump-10");
    jump(&mut q, Key::Backtick, L, (c.x, c.y), (0.0, 60.0));
    until(&mut q, "the page again", |q| q.says("What to do"));
}
