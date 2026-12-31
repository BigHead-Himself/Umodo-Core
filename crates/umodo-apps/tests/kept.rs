//! What all views share: groups as sections, tabs and pages, the longest text, pages of things, presets, the way back to the
//! default view, and each type of things as it was looked at last. One test, since a process has one core.

mod seen;
use seen::*;

/// Chooses what type of things is searched.
fn kind(q: &mut Quiet, was: &str, to: &str) {
    let r = q.stage.texts.iter().find(|t| t.0 == was && t.1.min.x > 900.0 && t.1.max.x < 1100.0 && (t.1.center().y - 91.0).abs() < 8.0).unwrap_or_else(|| panic!("the type isn't {was:?}")).1.center();
    q.click_at(r.x, r.y);
    rest(q);
    if to != "Any" {
        pick(q, "Files");
    }
    pick(q, to);
    rest(q);
}

/// The view that is on now, as the contexts say.
fn view(q: &Quiet) -> String {
    q.shell.contexts(q.win).iter().find_map(|c| c.strip_prefix("explorer:view/").map(String::from)).unwrap_or_default()
}

/// How many names of the made-up files are in sight.
fn names(q: &Quiet) -> usize {
    q.stage.texts.iter().filter(|t| [".mp4", ".wav", ".png", ".md", ".csv"].iter().any(|e| t.0.ends_with(e)) && t.1.min.x > 212.0 && t.1.max.x < WIDE - 305.0).count()
}

#[test]
fn kept() {
    let w = World::new("kept");
    let mut q = open(&w, "studio/Harbor Lights");
    groups(&mut q);
    lengths(&mut q);
    presets(&mut q);
    each_type(&w, &mut q);
}

fn groups(q: &mut Quiet) {
    press(q, "Icons");
    choose(q, "Group by", "Kind");
    look(q, "grouped-sections");
    assert!(!at(q, "Pictures").is_empty() && !at(q, "Videos").is_empty() && saved(q)["into"].is_null());
    assert!(names(q) > 12, "all groups are there: {}", names(q));
    let b = if offers(q, "Sections") { "Sections" } else { panic!("{:?}", row(q)) };
    press(q, b);
    look(q, "grouped-tabs");
    assert_eq!(saved(q)["into"], "tabs");
    assert_eq!((at(q, "still-01.png").len(), at(q, "horn.wav").len()), (0, 1), "only the first group");
    let tab = one(q, "Pictures").center();
    q.click_at(tab.x, tab.y);
    rest(q);
    assert_eq!((at(q, "still-01.png").len(), at(q, "horn.wav").len()), (1, 0));
    press(q, "Tabs");
    look(q, "grouped-pages");
    assert_eq!(saved(q)["into"], "pages");
    press(q, "Pages");
    assert!(saved(q)["into"].is_null());
    choose(q, "Group by: Kind", "Nothing");
    assert!(offers(q, "Group by"));
}

fn lengths(q: &mut Quiet) {
    press(q, "Table");
    set(q, "Longest text", Some("10"));
    look(q, "longest");
    assert_eq!(saved(q)["longest"], 10);
    // Also of a path, whose end says the most. Names are never cut by it.
    assert!(at(q, "…/Stills").len() > 5 && !at(q, "harbor-lights draft 4.md").is_empty(), "{:?}", q.stage.texts.iter().filter(|t| t.0.contains("Stills")).map(|t| &t.0).collect::<Vec<_>>());
    assert!(!at(q, "Yesterday…").is_empty());
    set(q, "Items per page", Some("10"));
    look(q, "pages");
    assert_eq!((saved(q)["page"].clone(), names(q)), (json!(10), 6), "ten things, and four of them are folders");
    let two = one(q, "2").center();
    q.click_at(two.x, two.y);
    rest(q);
    look(q, "page-2");
    assert_eq!((names(q), at(q, "B002 fog over water.mp4").len(), at(q, "Footage").len()), (10, 1, 0));
    // One click, and all of it is as usual.
    as_usual(q);
    assert!(saved(q)["page"].is_null() && saved(q)["longest"].is_null());
    assert!(names(q) > 20, "{}", names(q));
}

fn presets(q: &mut Quiet) {
    press(q, "Icons");
    choose(q, "Names: Below", "Beside");
    choose(q, "Presets", "Save the view as a preset");
    look(q, "preset");
    q.write("Names beside");
    q.hot("Ctrl+Enter");
    rest(q);
    press(q, "Table");
    set(q, "Lines", Some("Both"));
    assert_eq!(option(q, "table-lines"), "both");
    choose(q, "Presets", "Names beside");
    assert_eq!((view(q).as_str(), option(q, "icons-names")), ("icons", json!("beside")));
    assert!(row(q).iter().any(|t| t.0 == "33 things"), "it looks at the same things");
    // It says which one is on.
    press(q, "Presets");
    look(q, "preset-on");
    q.hot("Escape");
    rest(q);
}

/// Each type of things is shown as it was looked at last; the first time, as the app says.
fn each_type(w: &World, q: &mut Quiet) {
    kind(q, "Any", "Pictures");
    look(q, "type-pictures");
    assert_eq!(view(q), "bricks");
    press(q, "Cards");
    let b = either(q, "Picture", "Whole");
    choose(q, &b, "Fills the card");
    assert_eq!(option(q, "cards-picture"), "cut");
    kind(q, "Pictures", "Any");
    assert_eq!((view(q).as_str(), option(q, "icons-names")), ("icons", json!("beside")));
    kind(q, "Any", "Pictures");
    assert_eq!((view(q).as_str(), option(q, "cards-picture")), ("cards", json!("cut")));
    // Back to what the app says, and that stays too.
    as_usual(q);
    assert_eq!(view(q), "bricks");
    kind(q, "Pictures", "Any");
    kind(q, "Any", "Pictures");
    assert_eq!(view(q), "bricks");
    press(q, "Tiles");
    kind(q, "Pictures", "Any");

    // A search for something special has a view of its own. What it brings isn't how folders look from then on, but what is
    // changed there is.
    let rated = |q: &mut Quiet| {
        q.click("Rated");
        until(q, "what has stars", |q| offers(q, "table") || saved(q)["sort"] == json!(["rating desc"]));
        rest(q);
        assert_eq!(view(q), "table");
    };
    let folder = |q: &mut Quiet, name: &str| {
        let r = one(q, name).center();
        q.click_at(r.x, r.y);
        q.hot("G");
        until(q, "its folder", |q| !at(q, "still-02.png").is_empty());
        rest(q);
    };
    rated(q);
    folder(q, "still-03.png");
    look(q, "folder-after-rated");
    assert_eq!((view(q).as_str(), option(q, "icons-names"), saved(q)["sort"].clone()), ("icons", json!("beside"), Value::Null));
    rated(q);
    press(q, "Tiles");
    folder(q, "still-03.png");
    assert_eq!((view(q).as_str(), saved(q)["sort"].clone()), ("tiles", Value::Null));
    press(q, "Icons");

    // A new window knows it, and so does one after a restart.
    std::thread::sleep(std::time::Duration::from_millis(2100));
    q.wait(2.2);
    let was = q.shell.as_work();
    let mut n = w.window("explorer", "contents", json!({ "path": w.home.join("studio/Harbor Lights/Stills") }));
    n.size(WIDE, 1000.0);
    until(&mut n, "the folder", |q| names(q) > 5);
    look(&n, "new-window");
    assert_eq!((view(&n).as_str(), option(&n, "icons-names")), ("icons", json!("beside")));
    kind(&mut n, "Any", "Pictures");
    assert_eq!(view(&n), "tiles");
    let win = n.win;
    n.shell.open_work(&was, Some(win));
    rest(&mut n);
    look(&n, "restart");
    assert!(view(&n) == "icons" && offers(&n, "Names: Beside"), "{:?}", row(&n));
}
