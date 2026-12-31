//! Explorer goes on where it was: earlier searches after a restart, the hotkeys for views and saved searches, and what hotkeys
//! can depend on. One test, since a process has one core.

use egui::{Key, PointerButton};
use serde_json::{Value, json};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, run, until};

fn holds(q: &Quiet, c: &str) -> bool {
    q.shell.contexts(q.win).contains(c)
}

/// The search strip has it, the tips at the bottom name a hotkey that is called the same.
fn search(q: &mut Quiet, text: &str) {
    let r = q.stage.texts.iter().filter(|t| t.0 == "Search").map(|t| t.1).min_by(|a, b| a.min.y.total_cmp(&b.min.y)).expect("the search field");
    q.click_at(r.center().x, r.center().y);
    q.write(text);
    rest(q);
}

/// The view that is on now, as the contexts say.
fn view(q: &Quiet) -> String {
    q.shell.contexts(q.win).iter().find_map(|c| c.strip_prefix("explorer:view/").map(String::from)).unwrap_or_default()
}

fn wheel_with_v(q: &mut Quiet, by: f32) {
    q.stage.key(Key::V, true);
    q.frame();
    q.wheel(by);
}

#[test]
fn what_was_before() {
    let w = World::new("past");
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio") }));
    until(&mut q, "the folder", |q| q.says("Harbor Lights"));

    // What hotkeys can depend on.
    assert!(holds(&q, "explorer:view/table") && holds(&q, "explorer:item-type/any") && !holds(&q, "explorer:in-search"));
    let c = q.need("Size").center();
    q.at(c.x, c.y);
    assert!(holds(&q, "explorer:on-header"));
    q.at(600.0, 600.0);
    assert!(!holds(&q, "explorer:on-header") && !holds(&q, "explorer:on-branch") && !holds(&q, "explorer:read-only"));
    let c = q.stage.texts.iter().find(|t| t.0 == "Harbor Lights" && t.1.min.x > 215.0 && t.1.min.x < 900.0).unwrap().1.center();
    q.click_at(c.x, c.y);
    assert!(holds(&q, "explorer:on-branch"), "a folder has others in it");

    // V and the wheel go through the views, and the list of them is gone when it is let go.
    q.at(600.0, 600.0);
    wheel_with_v(&mut q, -40.0);
    assert!(q.says("View Selector") && view(&q) == "list", "{}", view(&q));
    q.wheel(-40.0);
    assert_eq!(view(&q), "icons");
    q.wheel(40.0);
    q.wheel(40.0);
    assert_eq!(view(&q), "table");
    q.stage.key(Key::V, false);
    rest(&mut q);
    assert!(!q.says("View Selector"));
    // Alone, it opens the list and closes it.
    q.hot("V");
    assert!(q.says("View Selector"));
    q.hot("V");
    assert!(!q.says("View Selector"));

    // The right button with E and Q goes through the saved searches, and no menu opens when it is let go.
    let shown = |q: &Quiet| q.shell.window(q.win).unwrap().now().inner.values().next().unwrap().now().title.clone();
    let mut seen = vec![];
    for k in [Key::E, Key::E, Key::Q] {
        q.at(600.0, 600.0);
        q.stage.button(600.0, 600.0, PointerButton::Secondary, true);
        q.frame();
        q.stage.key(k, true);
        q.frame();
        q.stage.key(k, false);
        q.frame();
        q.stage.button(600.0, 600.0, PointerButton::Secondary, false);
        rest(&mut q);
        assert!(!q.says("Paste") && !q.says("New folder here"), "no menu");
        seen.push(shown(&q));
    }
    assert!(seen[0] == seen[2] && seen[0] != seen[1] && !seen[0].is_empty(), "{seen:?}");

    // P keeps a thing in the preview, whatever is selected then.
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio") }));
    until(&mut q, "the folder", |q| q.says("Harbor Lights"));
    let row = |q: &Quiet, s: &str| q.stage.texts.iter().find(|t| t.0 == s && t.1.min.x > 215.0 && t.1.min.x < 900.0).unwrap_or_else(|| panic!("no {s}")).1.center();
    let big = |q: &Quiet, s: &str| q.stage.texts.iter().any(|t| t.0 == s && t.1.min.x > 1100.0 && t.1.min.y > 600.0);
    let c = row(&q, "Music");
    q.click_at(c.x, c.y);
    until(&mut q, "the folder in the preview", |q| big(q, "Music"));
    q.hot("P");
    let c = row(&q, "Notes");
    q.click_at(c.x, c.y);
    rest(&mut q);
    assert!(big(&q, "Music") && !big(&q, "Notes"));
    q.hot("P");
    until(&mut q, "it follows again", |q| big(q, "Notes"));

    // The caret in the search is a context too. What was searched is there after a restart.
    search(&mut q, "lighthouse");
    assert!(holds(&q, "explorer:in-search"));
    until(&mut q, "what was found", |q| q.says("A004 lighthouse.mp4"));
    q.hot("Enter");
    let c = icon(&q, "history").center();
    q.click_at(c.x, c.y);
    assert!(q.says("Looked at before") && q.says("lighthouse"));
    q.hot("Escape");
    run(&mut q, "", "close-app-tab", Value::Null);
    let folder = w.home.join("local/apps/explorer/searches");
    until(&mut q, "a file for each", |_| std::fs::read_dir(&folder).is_ok_and(|d| d.count() >= 2));
    drop(q);
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio/Music") }));
    until(&mut q, "another folder", |q| q.says("Copper Kettle Trio"));
    let c = icon(&q, "history").center();
    q.click_at(c.x, c.y);
    assert!(q.says("Earlier"), "{:?}", q.stage.texts);
    q.click("lighthouse");
    until(&mut q, "the search again", |q| q.says("A004 lighthouse.mp4"));
    // All of them can be forgotten.
    let c = icon(&q, "history").center();
    q.click_at(c.x, c.y);
    q.click("Forget all of these");
    until(&mut q, "no files", |_| std::fs::read_dir(&folder).is_ok_and(|d| d.count() == 0));

    // A folder of the system can only be looked at.
    #[cfg(windows)]
    {
        let mut q = w.window("explorer", "contents", json!({ "path": std::env::var("SystemRoot").unwrap() }));
        until(&mut q, "it can't be changed", |q| holds(q, "explorer:read-only"));
        assert!(!holds(&w.window("explorer", "contents", json!({ "path": w.home.join("studio") })), "explorer:read-only"));
    }
}
