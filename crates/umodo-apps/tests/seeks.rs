//! Saved searches as people use them: the menu that saves one, what each of its switches brings back, the word and the hotkey,
//! folders, and the section in its three forms. One test, since a process has one core.

use serde_json::{Value, json};
use std::path::Path;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

/// The view that is on now, as the contexts say.
fn view(q: &Quiet) -> String {
    q.shell.contexts(q.win).iter().find_map(|c| c.strip_prefix("explorer:view/").map(String::from)).unwrap_or_default()
}

/// What is in the results, not in the panels.
fn found(q: &Quiet, text: &str) -> bool {
    q.stage.texts.iter().any(|t| t.0.starts_with(text) && t.1.min.x > 215.0 && t.1.min.x < 1100.0 && t.1.min.y > 158.0)
}

fn over_results(q: &mut Quiet) {
    q.at(700.0, 640.0);
}

fn read(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}

/// What is clicked can move what comes after it.
fn click(q: &mut Quiet, text: &str) {
    q.click(text);
    rest(q);
}

/// The check mark in the title bar of the menu.
fn confirm(q: &mut Quiet) {
    let bar = q.need("Save Seek").center().y;
    let c = metalcore::icons::find("check").unwrap();
    let r = q.stage.texts.iter().find(|t| t.0.contains(c) && (t.1.center().y - bar).abs() < 8.0).expect("a check mark").1.center();
    q.click_at(r.x, r.y);
    rest(q);
}

/// Where the button of a saved search is. The row is scrolled until it is in sight.
fn seek(q: &mut Quiet, name: &str) -> egui::Pos2 {
    q.at(700.0, 132.0);
    for by in [0.0, 400.0, 400.0, 400.0, -200.0, -200.0, -200.0, -200.0] {
        if by != 0.0 {
            q.wheel(by);
            rest(q);
        }
        if let Some(t) = q.stage.texts.iter().find(|t| t.0 == name && t.1.min.x > 390.0 && t.1.max.x < 1090.0 && (t.1.center().y - 132.0).abs() < 10.0) {
            return t.1.center();
        }
    }
    panic!("no {name:?} in the row")
}

/// Everything, as if nothing had been searched.
fn everything(q: &mut Quiet) {
    let c = seek(q, "All files");
    q.click_at(c.x, c.y);
    until(q, "all files", |q| found(q, "02 Moth"));
}

#[test]
fn saved_and_brought_back() {
    let w = World::new("seeks");
    let folder = w.core.home.assets("seeks").join("explorer");
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio/Harbor Lights/Script"), "seek": {"umodo": "seek/1", "view": {"as": "icons"}} }));
    until(&mut q, "the folder", |q| found(q, "shot list"));
    let search = icon(&q, "search");
    assert!(search.min.y < 200.0);
    let c = q.stage.texts.iter().filter(|t| t.0 == "Search").map(|t| t.1).min_by(|a, b| a.min.y.total_cmp(&b.min.y)).unwrap().center();
    q.click_at(c.x, c.y);
    q.write("draft");
    until(&mut q, "only drafts", |q| found(q, "harbor-lights draft") && !found(q, "shot list"));

    // The menu has all of its parts. Without a name there is nothing to save.
    over_results(&mut q);
    q.hot("Ctrl+S");
    rest(&mut q);
    for s in ["Save Seek", "Icon", "Name", "Save Search", "Save Infos", "Save View", "Save UI", "Save Macro", "Hotkey", "First Key", "Second Key", "Press Once"] {
        assert!(q.says(s), "the menu lacks {s:?}");
    }
    look(&q, "save-seek");
    q.write("Harbor drafts");
    // Nothing at all: it says so, and saves nothing.
    q.click("Save Search").click("Save Infos").click("Save View");
    assert!(q.says("Nothing would be saved: switch on at least one of these."));
    confirm(&mut q);
    assert!(q.says("Save Seek") && !folder.join("Harbor drafts.seek").exists());
    // Only the search, with a word and a hotkey that is pressed twice.
    click(&mut q, "Save Search");
    click(&mut q, "Save Macro");
    let all: String = q.stage.texts.iter().map(|t| t.0.replace('\n', " ")).collect();
    assert!(all.contains("Write a word to restore"), "{all}");
    click(&mut q, "abracadabra");
    q.write("hl");
    // A list with a search.
    for (list, key) in [("First Key", "Ctrl"), ("Second Key", "9")] {
        click(&mut q, list);
        q.write(key);
        q.hot("Enter");
        rest(&mut q);
    }
    click(&mut q, "Press Once");
    assert!(q.says("Press Twice"));
    look(&q, "save-seek-filled");
    confirm(&mut q);
    until(&mut q, "the file", |_| folder.join("Harbor drafts.seek").is_file());
    let j = read(&folder.join("Harbor drafts.seek"));
    assert!(j.get("search").is_some() && j.get("show").is_none() && j.get("view").is_none() && j.get("ui").is_none(), "{j}");
    assert!(j["word"] == json!("hl") && j["hotkey"] == json!("Ctrl+9") && j["twice"] == json!(true), "{j}");

    // It brings back its search and nothing else: the view stays as it is now.
    everything(&mut q);
    over_results(&mut q);
    q.hot("Alt+2");
    assert_eq!(view(&q), "list");
    let c = seek(&mut q, "Harbor drafts");
    q.click_at(c.x, c.y);
    until(&mut q, "the search again", |q| found(q, "harbor-lights draft") && !found(q, "shot list") && !found(q, "02 Moth"));
    assert_eq!(view(&q), "list");
    // One step back is what was there before.
    over_results(&mut q);
    q.hot("Alt+Left");
    until(&mut q, "everything", |q| found(q, "02 Moth"));

    // Its word does the same, and the rest of the text stays.
    let c = icon(&q, "search").center();
    q.click_at(c.x + 60.0, c.y);
    q.hot("Ctrl+A");
    q.write("4 hl ");
    until(&mut q, "one draft", |q| found(q, "harbor-lights draft 4.md") && !found(q, "harbor-lights draft 3.md"));

    // Its hotkey, pressed twice. Once isn't enough.
    everything(&mut q);
    over_results(&mut q);
    q.hot("Ctrl+9");
    q.wait(1.0);
    rest(&mut q);
    assert!(found(&q, "02 Moth"));
    q.hot("Ctrl+9").hot("Ctrl+9");
    until(&mut q, "the search again", |q| found(q, "harbor-lights draft 4.md") && found(q, "harbor-lights draft 3.md") && !found(q, "02 Moth"));

    // Only the view: a preset, which leaves the search alone.
    over_results(&mut q);
    q.hot("Alt+5");
    q.hot("Ctrl+S");
    q.write("Large tiles");
    q.click("Save Search").click("Save Infos");
    confirm(&mut q);
    until(&mut q, "a second file", |_| folder.join("Large tiles.seek").is_file());
    let j = read(&folder.join("Large tiles.seek"));
    assert!(j.get("search").is_none() && j["view"]["as"] == json!("tiles"), "{j}");
    over_results(&mut q);
    q.hot("Alt+1");
    q.click("Presets");
    q.click("Large tiles");
    until(&mut q, "the view", |q| view(q) == "tiles");
    assert!(found(&q, "harbor-lights draft 4.md") && !found(&q, "02 Moth"));

    // A folder is one on disk, and a search that is let go over it is in it then.
    // The button for it stays in sight, however far the row is scrolled. There is another one in the tree at the left.
    seek(&mut q, "Large tiles");
    let add = q.stage.texts.iter().filter(|t| t.0.contains(metalcore::icons::find("folder-plus").unwrap()) && (t.1.center().y - 132.0).abs() < 14.0 && t.1.min.x > 215.0).map(|t| t.1.center()).next().expect("Add Folder");
    q.click_at(add.x, add.y);
    until(&mut q, "a folder", |q| folder.join("New folder").is_dir() && q.says("Name of the Folder"));
    q.hot("Ctrl+A");
    q.write("Film");
    q.hot("Enter");
    until(&mut q, "its name", |q| folder.join("Film").is_dir() && q.says("Film"));
    look(&q, "seeks-folder");
    let (a, b) = (seek(&mut q, "Harbor drafts"), seek(&mut q, "Film"));
    q.drag((a.x, a.y), (b.x, b.y));
    until(&mut q, "the search in the folder", |_| folder.join("Film/Harbor drafts.seek").is_file() && !folder.join("Harbor drafts.seek").exists());
    look(&q, "seeks-row");

    // Dragging the edge of the division down makes bricks of the row, and back up a row again.
    let lines = |q: &Quiet| {
        let l = ["Recent", "All files", "Pictures", "Sound", "Videos", "Documents", "Large files", "Rated", "Tags", "Film", "Large tiles"];
        let mut y: Vec<f32> = q.stage.texts.iter().filter(|t| l.contains(&t.0.as_str()) && t.1.min.x > 215.0 && t.1.max.x < 1095.0 && t.1.min.y > 115.0 && t.1.max.y < 300.0).map(|t| t.1.center().y).collect();
        y.sort_by(f32::total_cmp);
        1 + y.windows(2).filter(|w| w[1] - w[0] > 12.0).count()
    };
    assert_eq!(lines(&q), 1);
    q.drag((655.0, 163.0), (655.0, 230.0));
    rest(&mut q);
    look(&q, "seeks-bricks");
    assert!(lines(&q) >= 2);
    for s in ["Recent", "Rated", "Film", "Large tiles"] {
        assert!(q.says(s), "{s} is out of sight");
    }
    // The edge stands at a whole row, a little above the first result.
    let edge = q.stage.texts.iter().find(|t| t.0 == "harbor-lights draft 2.md").unwrap().1.center().y - 21.0;
    q.drag((655.0, edge), (655.0, edge - 95.0));
    rest(&mut q);
    look(&q, "seeks-row-again");
    assert_eq!(lines(&q), 1);

    // Its button is dragged to the panel at the left: there it is a tree, with the folders first.
    let book = q.stage.texts.iter().find(|t| t.0.contains(metalcore::icons::find("book").unwrap()) && t.1.min.x > 210.0 && t.1.min.x < 260.0).expect("the button of the section").1.center();
    q.drag((book.x, book.y), (100.0, 400.0));
    rest(&mut q);
    look(&q, "seeks-tree");
    assert!(q.says("Search seeks") && !q.stage.texts.iter().any(|t| t.0 == "Rated" && t.1.min.x > 215.0), "it isn't a row any more");
    let y = |q: &Quiet, s: &str| q.stage.texts.iter().find(|t| t.0 == s && t.1.max.x < 210.0 && t.1.min.y > 100.0).unwrap_or_else(|| panic!("no {s:?} in the tree")).1.center().y;
    assert!(y(&q, "Film") < y(&q, "Large tiles") && y(&q, "Film") < y(&q, "Harbor drafts"));
    // How often it was shown, and how much it found the last time.
    let row = y(&q, "Harbor drafts");
    let cells: Vec<String> = q.stage.texts.iter().filter(|t| t.1.max.x < 210.0 && (t.1.center().y - row).abs() < 6.0).map(|t| t.0.clone()).collect();
    assert!(cells.contains(&"3".to_string()), "{cells:?}");

    // Only the panels: they are as they were again.
    over_results(&mut q);
    q.hot("Ctrl+S");
    q.write("Panels");
    for s in ["Save Search", "Save Infos", "Save View", "Save UI", "Save Macro"] {
        click(&mut q, s);
    }
    click(&mut q, "abracadabra");
    q.write("pp");
    confirm(&mut q);
    until(&mut q, "its file", |_| folder.join("Panels.seek").is_file());
    assert!(read(&folder.join("Panels.seek"))["ui"].is_object());
    q.click_at(213.0, 454.0);
    rest(&mut q);
    assert!(!q.says("Search seeks"), "the panel is closed");
    let c = icon(&q, "search").center();
    q.click_at(c.x + 60.0, c.y);
    q.hot("End");
    q.write(" pp ");
    until(&mut q, "the panel", |q| q.says("Search seeks") && q.says("harbor-lights draft 4.md") && !q.says("02 Moth"));
}
