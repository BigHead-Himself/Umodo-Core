//! Quick filters as people use them: a search becomes one, several are on at once, they are found, changed and deleted, and
//! what is on can be seen beside the search bar. One test, since a process has one core.

use serde_json::json;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

/// What is in the results, not in the panels.
fn found(q: &Quiet, text: &str) -> bool {
    q.stage.texts.iter().any(|t| t.0.starts_with(text) && t.1.min.x > 215.0 && t.1.min.x < 1100.0 && t.1.min.y > 158.0)
}

/// A click where nothing is: the caret isn't in the search bar any more.
fn over_results(q: &mut Quiet) {
    q.click_at(700.0, 700.0);
}

/// Writes into the search bar instead of what is in it.
fn search(q: &mut Quiet, text: &str) {
    let c = icon(q, "search").center();
    q.click_at(c.x + 60.0, c.y);
    q.hot("Ctrl+A");
    q.write(text);
    rest(q);
}

fn click(q: &mut Quiet, text: &str) {
    q.click(text);
    rest(q);
}

/// A button of the popup, not a result of the same name.
fn chip(q: &Quiet, text: &str) -> egui::Pos2 {
    q.stage.texts.iter().filter(|t| t.0 == text && t.1.min.x > 400.0 && t.1.max.x < 960.0 && t.1.min.y > 100.0).map(|t| t.1.center()).last().unwrap_or_else(|| panic!("no {text:?} in the popup"))
}

#[test]
fn quick_filters() {
    let w = World::new("filters");
    let file = w.core.home.assets("seeks").join("explorer/_filters.seek");
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio/Harbor Lights/Script") }));
    until(&mut q, "the folder", |q| found(q, "shot list"));

    // The button that saves is dim while there is nothing to save.
    over_results(&mut q);
    q.hot("Shift+F");
    rest(&mut q);
    for s in ["Quick Filters", "Search filters", "Save search as filter", "Match all of them"] {
        assert!(q.says(s), "the menu lacks {s:?}");
    }
    click(&mut q, "Save search as filter");
    assert!(!q.says("Rename or edit"), "it did something without a search");
    q.hot("Escape");

    // What is in the search bar becomes a filter that is on, gets a name, and leaves the search bar.
    search(&mut q, "draft");
    until(&mut q, "only drafts", |q| !found(q, "shot list"));
    over_results(&mut q);
    q.hot("Shift+F");
    rest(&mut q);
    click(&mut q, "Save search as filter");
    assert!(q.says("Rename or edit"));
    q.hot("Ctrl+A");
    q.write("Only drafts");
    q.hot("Enter");
    until(&mut q, "its name in the file", |_| std::fs::read_to_string(&file).is_ok_and(|s| s.contains("Only drafts")));
    look(&q, "quick-filters");
    q.hot("Escape");
    rest(&mut q);
    assert!(q.says("Filters Active") && found(&q, "harbor-lights draft") && !found(&q, "shot list") && !q.stage.texts.iter().any(|t| t.0 == "draft"), "it is on, and the search bar is empty");

    // A second one. Both have to fit at first, or one of them.
    search(&mut q, "4 | list");
    until(&mut q, "one of the drafts", |q| found(q, "harbor-lights draft 4.md") && !found(q, "harbor-lights draft 3.md"));
    over_results(&mut q);
    q.hot("Shift+F");
    rest(&mut q);
    click(&mut q, "Save search as filter");
    q.hot("Ctrl+A");
    q.write("Four or list");
    q.hot("Enter");
    until(&mut q, "what fits both", |q| found(q, "harbor-lights draft 4.md") && !found(q, "harbor-lights draft 3.md") && !found(q, "shot list"));
    click(&mut q, "Match all of them");
    until(&mut q, "all that fit one of them", |q| found(q, "shot list") && found(q, "harbor-lights draft 2.md") && q.says("Match any of them"));
    click(&mut q, "Match any of them");
    until(&mut q, "all of them again", |q| !found(q, "shot list"));

    // They are found by their names and by what they look for.
    click(&mut q, "Search filters");
    q.write("four");
    rest(&mut q);
    assert!(q.says("Four or list") && !q.says("Only drafts"));
    q.hot("Ctrl+A").hot("Backspace");
    rest(&mut q);
    look(&q, "quick-filters-two");
    // A click turns one off, a right click deletes it, and that can be taken back.
    let c = chip(&q, "Four or list");
    q.click_at(c.x, c.y);
    until(&mut q, "all drafts", |q| found(q, "harbor-lights draft 2.md") && !found(q, "shot list"));
    let c = chip(&q, "Four or list");
    q.right_click_at(c.x, c.y);
    rest(&mut q);
    click(&mut q, "Delete");
    until(&mut q, "one less", |q| !std::fs::read_to_string(&file).unwrap().contains("Four or list") && !q.stage.texts.iter().any(|t| t.0 == "Four or list"));
    click(&mut q, "Undo");
    until(&mut q, "both again", |_| std::fs::read_to_string(&file).unwrap().contains("Four or list"));
    q.hot("Escape");
    rest(&mut q);

    // What is on, one per line with an X.
    click(&mut q, "Filters Active");
    look(&q, "filters-active");
    assert!(q.says("Only drafts") && q.says("None of them"));
    click(&mut q, "Only drafts");
    until(&mut q, "everything", |q| found(q, "shot list") && !q.says("Filters Active"));

    // The arrow writes them into the search bar and turns them off. One step back undoes it.
    over_results(&mut q);
    q.hot("Shift+F");
    rest(&mut q);
    let c = chip(&q, "Only drafts");
    q.click_at(c.x, c.y);
    q.hot("Escape");
    until(&mut q, "only drafts", |q| !found(q, "shot list") && q.says("Filters Active"));
    let c = q.stage.texts.iter().find(|t| t.0.contains(metalcore::icons::find("arrow-up-to-line").unwrap())).expect("the arrow").1.center();
    q.click_at(c.x, c.y);
    until(&mut q, "the text in the search bar", |q| q.stage.texts.iter().any(|t| t.0 == "draft" && t.1.min.y < 110.0) && !q.says("Filters Active"));
    assert!(!found(&q, "shot list"));
    click(&mut q, "Undo");
    until(&mut q, "the filter again", |q| q.says("Filters Active") && !q.stage.texts.iter().any(|t| t.0 == "draft" && t.1.min.y < 110.0));
}
