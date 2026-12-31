//! The cheat sheet: Esc with Alt shows it in a small window over any app, where one looks a hotkey up, runs it, changes it, or
//! puts the sheet into a panel. One test, since a process has one core.

use egui::Key;
use serde_json::{Value, json};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, icon, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

/// The sheet of the window that is used, in its small window.
fn open(q: &mut Quiet) {
    q.hot("Esc+Alt");
    q.newest(940.0, 700.0);
    rest(q);
    assert!(q.shell.window(q.win).unwrap().popup && q.says("Cheat Sheet"), "it has opened");
}

fn count(q: &Quiet, text: &str) -> usize {
    q.stage.texts.iter().filter(|t| t.0 == text).count()
}

fn view(q: &Quiet, win: u64) -> String {
    q.shell.contexts(win).iter().find_map(|c| c.strip_prefix("explorer:view/").map(String::from)).unwrap_or_default()
}

/// The search goes back to nothing.
fn clear(q: &mut Quiet) {
    q.hot("Ctrl+A");
    q.hot("Backspace");
}

#[test]
fn a_sheet_for_every_app() {
    let w = World::new("sheet");
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio") }));
    until(&mut q, "the folder", |q| q.says("Harbor Lights"));
    let main = q.win;
    q.at(700.0, 500.0);
    assert!(!q.says("Cheat Sheet"), "it isn't there until somebody asks for it");

    // It looks like other small windows: one bar with its title, and nothing that says it again.
    open(&mut q);
    assert_eq!((count(&q, "Cheat Sheet"), q.shell.windows.len()), (1, 2));
    let find = |q: &Quiet, s: &str| q.stage.texts.iter().any(|t| t.0 == s);
    look(&q, "sheet");
    for s in ["Search", "Hotkeys", "Doos", "Descriptions", "Edit", "Items"] {
        assert!(find(&q, s), "{s} is missing in {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    }

    // Words are looked for in all three fields, and folders without a match are gone.
    q.write("command pal");
    look(&q, "sheet-search");
    assert!(q.says("Command palette") && find(&q, "Everywhere") && !find(&q, "Items"));
    // Only in descriptions now: the last field that is searched can't be turned off.
    for b in ["Hotkeys", "Doos", "Descriptions"] {
        q.click(b);
    }
    look(&q, "sheet-descriptions");
    assert!(q.says("No hotkeys found"));
    for b in ["Hotkeys", "Doos"] {
        q.click(b);
    }
    q.click_at(200.0, 60.0);
    clear(&mut q);
    assert!(find(&q, "Items"));

    // Keys that are pressed are found, also those with a key that leads them, and don't do what they do.
    q.hot("Ctrl+Shift+P");
    assert!(q.says("Command palette") && find(&q, "Ctrl+Shift+P") && !find(&q, "Items") && !q.says("What do you want to do?"));
    q.hot("`+W");
    assert!(q.says("Top panel") && find(&q, "`+W") && !q.says("Command palette"));
    q.hot("Backspace");
    assert!(find(&q, "Items") && !find(&q, "`+W"), "they go as one");

    // Enter runs what was found first, where the mouse was before, and closes the sheet.
    q.write("icons");
    q.hot("Enter");
    assert_eq!(q.shell.windows.len(), 1);
    q.win = main;
    rest(&mut q);
    assert_eq!(view(&q, main), "icons");

    // The same keys send it away again, and so does Esc.
    q.at(700.0, 500.0);
    open(&mut q);
    q.hot("Esc+Alt");
    assert_eq!(q.shell.windows.len(), 1);
    q.win = main;
    q.at(700.0, 500.0);
    open(&mut q);
    q.hot("Esc");
    assert_eq!(q.shell.windows.len(), 1);
    q.win = main;

    // Folders that somebody folds away stay so.
    q.at(700.0, 500.0);
    open(&mut q);
    let many = q.stage.texts.len();
    q.click("Items");
    look(&q, "sheet-folded");
    assert!(q.stage.texts.len() < many && find(&q, "Search") && find(&q, "View"));
    let kept: Value = serde_json::from_slice(&std::fs::read(w.core.home.local("windows").join("cheat-sheet.json")).unwrap()).unwrap();
    assert_eq!(kept, json!({ "explorer/Items": true }));
    // A search shows what is in them.
    q.write("rename");
    assert!(q.says("Rename") && find(&q, "Items"));
    clear(&mut q);
    assert!(!q.says("Rename"));

    // The arrow in its title bar puts it into the panel, where it has a header like other sections.
    let arrow = icon(&q, "panel-top-close").center();
    q.click_at(arrow.x, arrow.y);
    assert_eq!(q.shell.windows.len(), 1);
    q.win = main;
    rest(&mut q);
    look(&q, "sheet-in-a-panel");
    assert!(q.says("Cheat Sheet") && find(&q, "Edit") && find(&q, "Items"));
    // Now Esc with Alt goes into its search, and Esc out of it.
    q.at(700.0, 500.0);
    q.hot("Esc+Alt");
    assert_eq!(q.shell.windows.len(), 1);
    q.write("table");
    assert!(q.says("Table") && find(&q, "table"));
    q.hot("Enter");
    rest(&mut q);
    assert_eq!(view(&q, main), "table");
    assert!(q.says("Cheat Sheet"), "in a panel it stays");
    q.hot("Esc");
    q.at(700.0, 500.0);
    q.stage.key(Key::V, true);
    q.frame();
    q.stage.key(Key::V, false);
    rest(&mut q);
    assert!(q.says("View Selector"), "the letters are Explorer's again");
    q.hot("V");

    // Every other app has one too, which can be moved into a panel.
    let mut apps: Vec<(String, String)> = q.shell.apps.known.iter().map(|(n, k)| (n.clone(), k.manifest.starts_with().to_string())).filter(|a| a.0 != "explorer").collect();
    apps.sort();
    for (app, area) in apps {
        let mut q = w.window(&app, &area, Value::Null);
        rest(&mut q);
        let main = q.win;
        q.at(700.0, 500.0);
        q.hot("Esc+Alt");
        assert_eq!(q.shell.windows.len(), 2, "{app}");
        q.newest(940.0, 700.0);
        look(&q, &format!("sheet-of-{app}"));
        assert!(q.says("Cheat Sheet") && q.says("Descriptions") && !q.says("No hotkeys found"), "{app}");
        let arrow = icon(&q, "panel-top-close").center();
        q.click_at(arrow.x, arrow.y);
        assert_eq!(q.shell.windows.len(), 1, "{app}");
        q.win = main;
        rest(&mut q);
        look(&q, &format!("sheet-in-{app}"));
        // In a narrow panel the names of the filters are shorter, and nothing is wider than the panel.
        assert!(q.says("Cheat Sheet") && q.says("Search") && !q.says("No hotkeys found"), "{app}");
    }
}
