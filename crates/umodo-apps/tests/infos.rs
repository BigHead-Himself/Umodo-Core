//! The Info Selector as people use it: a window of its own in which infos of a thing, of what it is linked with, and formulas
//! are found, added and taken away, while the results follow. One test, since a process has one core.

use serde_json::json;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

fn click(q: &mut Quiet, text: &str) {
    q.click(text);
    rest(q);
}

/// Where the row of an info is in one of the two tables: 0 those that are shown, 1 those that were found.
fn row(q: &Quiet, title: &str, table: usize) -> Option<egui::Pos2> {
    let line = q.need("Found Infos").center().y;
    q.stage.texts.iter().find(|t| t.0 == title && t.1.min.x < 200.0 && t.1.min.y > 110.0 && (t.1.center().y > line) == (table == 1)).map(|t| t.1.center())
}

/// The box in front of an info.
fn check(q: &mut Quiet, title: &str, table: usize) {
    let c = row(q, title, table).unwrap_or_else(|| panic!("no {title:?} in table {table}: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>()));
    q.click_at(32.0, c.y);
    rest(q);
}

/// Writes into a field instead of what is in it.
fn write(q: &mut Quiet, at: egui::Pos2, text: &str) {
    q.click_at(at.x, at.y);
    q.hot("Ctrl+A");
    q.write(text);
    rest(q);
}

#[test]
fn the_info_selector() {
    let w = World::new("infos");
    // Without anything it shows what was changed last: files, which are in folders.
    let mut q = w.window("explorer", "contents", json!({}));
    until(&mut q, "the files", |q| q.says("ideas.md"));
    let main = q.win;
    let c = q.need("INFO").center();
    q.click_at(c.x, c.y);
    q.newest(980.0, 700.0);
    rest(&mut q);
    let own = q.win;
    assert!(own != main);
    until(&mut q, "what the files are linked with", |q| q.says("Lineage"));
    for s in ["Info Selector", "Search Infos to Add", "Ask AI", "All", "Add Info via Formula", "Selected Infos", "Found Infos", "Status", "Title", "Lineage", "Depth", "Author", "Modified"] {
        assert!(q.says(s), "the selector lacks {s:?}");
    }
    look(&q, "infos");
    let results = |q: &mut Quiet, f: &dyn Fn(&Quiet) -> bool, what: &str| {
        q.win = main;
        q.size(1400.0, 900.0);
        until(q, what, f);
        q.win = own;
        q.size(980.0, 700.0);
        rest(q);
    };

    // An info that is found goes to the others with a click on its box, and the results show it at once.
    let find = q.need("Search Infos to Add").center();
    write(&mut q, find, "ending");
    assert!(row(&q, "Ending", 1).is_some() && row(&q, "Kind", 1).is_none(), "only what fits");
    check(&mut q, "Ending", 1);
    assert!(row(&q, "Ending", 0).is_some() && row(&q, "Ending", 1).is_none(), "it is among the others now");
    results(&mut q, &|q| q.stage.texts.iter().any(|t| t.0 == "Ending" && t.1.min.y < 200.0) , "a column more");
    check(&mut q, "Ending", 0);
    results(&mut q, &|q| !q.stage.texts.iter().any(|t| t.0 == "Ending" && t.1.min.y < 200.0), "it is gone again");

    // Infos of what a thing is linked with, and the way to them. With a depth of 1 there is no way to show.
    write(&mut q, find, "folder size");
    let ways: Vec<String> = q.stage.texts.iter().filter(|t| t.0.starts_with(['↑', '↓', '↔', '~'])).map(|t| t.0.clone()).collect();
    assert!(!ways.is_empty(), "{:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    look(&q, "infos-linked");
    click(&mut q, "All");
    click(&mut q, "Children Only");
    let ways: Vec<String> = q.stage.texts.iter().filter(|t| t.0.starts_with(['↑', '↓', '↔', '~'])).map(|t| t.0.clone()).collect();
    assert!(ways.iter().all(|w| w.starts_with('↓')), "{ways:?}");
    click(&mut q, "Children Only");
    click(&mut q, "All");
    write(&mut q, find, "");
    let depth = q.stage.texts.iter().find(|t| t.0 == "3" && t.1.min.y < 100.0).expect("the depth").1.center();
    q.click_at(depth.x, depth.y);
    q.hot("Ctrl+A");
    q.write("1");
    q.hot("Enter");
    rest(&mut q);
    assert!(!q.says("Lineage") && !q.says("Depth"), "both need more than one step");

    // A formula is an info as well.
    let c = q.need("Add Info via Formula").center();
    write(&mut q, c, "=size * 2");
    let c = q.stage.texts.iter().filter(|t| t.0.contains(metalcore::icons::find("plus").unwrap()) && t.1.min.y < 100.0).map(|t| t.1.center()).max_by(|a, b| a.x.total_cmp(&b.x)).expect("the plus");
    q.click_at(c.x, c.y);
    rest(&mut q);
    look(&q, "infos-formula");
    results(&mut q, &|q| q.says("257 bytes") && q.says("514"), "twice as many bytes");
    let _ = icon(&q, "list-checks");
}
