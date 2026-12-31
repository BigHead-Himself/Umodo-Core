//! The filters of Explorer: each info has controls that fit it, and what they are set to is kept. One test, since a process has
//! one core.

use egui::{Pos2, Rect};
use serde_json::json;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

/// How many things are found, as the bottom row says it.
fn things(q: &Quiet) -> usize {
    let l: Vec<usize> = q.stage.texts.iter().filter(|t| t.1.min.y > 1500.0).filter_map(|t| t.0.strip_suffix(" things").or(t.0.strip_suffix(" thing"))?.parse().ok()).collect();
    *l.first().unwrap_or(&0)
}

/// A text in the panel at the left, below the header of a filter.
fn below(q: &Quiet, head: &str, text: &str) -> Rect {
    let y = q.stage.texts.iter().filter(|t| t.0 == head && t.1.max.x < 210.0).map(|t| t.1.min.y).fold(f32::MAX, f32::min);
    let l = q.stage.texts.iter().filter(|t| t.0 == text && t.1.max.x < 230.0 && t.1.min.y > y).map(|t| t.1);
    l.min_by(|a, b| a.min.y.total_cmp(&b.min.y)).unwrap_or_else(|| panic!("no {text:?} below {head:?}: {:?}", q.stage.texts.iter().filter(|t| t.1.min.x < 210.0).map(|t| &t.0).collect::<Vec<_>>()))
}

fn click(q: &mut Quiet, at: Pos2) {
    q.click_at(at.x, at.y);
    rest(q);
}

#[test]
fn filters_with_controls_that_fit() {
    let w = World::new("chips");
    let mut q = w.window("explorer", "contents", json!({ "seek": "All files" }));
    q.size(1400.0, 1700.0);
    until(&mut q, "all files", |q| things(q) > 60);
    let all = things(&q);
    let area = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap();
    q.shell.section(area, "folders", Some(false));
    q.shell.section(area, "filters", Some(true));
    until(&mut q, "the filters", |q| q.says("Add filter"));

    // A chip goes on from "with it" to "without it" to "off".
    let c = below(&q, "Kind", "Notes").center();
    click(&mut q, c);
    until(&mut q, "only notes", |q| things(q) == 8);
    let c = below(&q, "Kind", "Notes").center();
    click(&mut q, c);
    until(&mut q, "all but notes", |q| things(q) == all - 8);
    let c = below(&q, "Kind", "Notes").center();
    click(&mut q, c);
    until(&mut q, "all again", |q| things(q) == all);

    // Stars: at least, exactly, at most.
    let r = below(&q, "Rating", "At least");
    click(&mut q, egui::pos2(170.0, r.center().y));
    until(&mut q, "four stars or more", |q| things(q) < 30);
    let four = things(&q);
    look(&q, "chips-stars");
    click(&mut q, r.center());
    until(&mut q, "exactly four", |q| q.says("Exactly") && things(q) < four);
    let same = things(&q);
    let c = below(&q, "Rating", "Exactly").center();
    click(&mut q, c);
    until(&mut q, "four at most", |q| q.says("At most") && things(q) >= same);

    // All of it is let through again.
    q.click("Clear all");
    until(&mut q, "no filter", |q| things(q) == all && !q.says("Clear all"));

    // Dates: a preset, and its days one step back.
    let c = below(&q, "Changed", "All").center();
    click(&mut q, c);
    look(&q, "chips-when");
    q.click("Today");
    until(&mut q, "today", |q| things(q) < all);
    assert!(q.stage.texts.iter().any(|t| t.0 == "Files" && t.1.max.y < 30.0), "the tab says what is shown");
    let today = things(&q);
    let y = below(&q, "Changed", "Today").center().y + 31.0;
    click(&mut q, egui::pos2(28.0, y));
    until(&mut q, "yesterday", |q| q.says("Yesterday") && things(q) != today);
    q.click("Clear all");
    until(&mut q, "no filter", |q| things(q) == all);

    // An info that isn't among the filters: sizes, from one to another.
    q.click("Add filter");
    rest(&mut q);
    q.click("Size");
    rest(&mut q);
    look(&q, "chips-size");
    let to = below(&q, "Size", "to").center();
    click(&mut q, egui::pos2(to.x - 48.0, to.y));
    q.hot("Ctrl+A").write("0.5");
    look(&q, "chips-typed");
    q.hot("Enter");
    rest(&mut q);
    look(&q, "chips-enter");
    until(&mut q, "what is larger than half a megabyte", |q| things(q) > 0 && things(q) < 20);
    let large = things(&q);
    // The end at the right is dragged to the left: nothing as large as the film any more.
    q.drag((188.0, to.y - 31.0), (120.0, to.y - 31.0));
    rest(&mut q);
    look(&q, "chips-drag");
    until(&mut q, "a little less", |q| things(q) < large);
    look(&q, "chips-sizes");
    let some = things(&q);

    // The filters are a part of what is open: they are there again after a restart.
    let was = q.shell.as_work();
    let mut q = w.window("explorer", "contents", json!({}));
    q.size(1400.0, 1700.0);
    let win = q.win;
    q.shell.open_work(&was, Some(win));
    until(&mut q, "the same things", |q| things(q) == some && q.says("Clear all"));

    // The arrow in its header lets everything through again.
    let c = metalcore::icons::find("undo-2").unwrap();
    let y = below(&q, "Filters", "Size").center().y;
    let c = q.stage.texts.iter().find(|t| t.0.contains(c) && (t.1.center().y - y).abs() < 6.0 && t.1.max.x < 210.0).unwrap().1.center();
    click(&mut q, c);
    until(&mut q, "everything again", |q| things(q) == all);

    // Texts: contains, is, starts with, is empty.
    q.click("Add filter");
    rest(&mut q);
    look(&q, "chips-add");
    q.write("folder");
    rest(&mut q);
    q.hot("Enter");
    until(&mut q, "a filter for folders", |q| q.stage.texts.iter().any(|t| t.0 == "Folder" && t.1.max.x < 210.0));
    look(&q, "chips-folder");
}
