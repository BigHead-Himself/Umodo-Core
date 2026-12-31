//! Icons, a list, cards and bricks with what each of them offers: every option shows at once and is saved with the search. One test in a file, since a process has one core.

mod seen;
use seen::*;

#[test]
fn views() {
    let w = World::new("views");
    let mut q = open(&w, "studio/Harbor Lights");
    icon_view(&mut q);
    list_view(&mut q);
    card_view(&mut q);
    brick_view(&mut q);
}

fn icon_view(q: &mut Quiet) {
    press(q, "Icons");
    look(q, "icons");
    assert_eq!(saved(q), json!({ "as": "icons" }), "what is as usual isn't saved");
    let below = one(q, "shot list.csv");
    choose(q, "Names: Below", "Beside");
    look(q, "icons-beside");
    assert_eq!(option(q, "icons-names"), "beside");
    assert!(offers(q, "Names: Beside") && one(q, "shot list.csv") != below);
    choose(q, "Names: Beside", "None");
    assert_eq!(option(q, "icons-names"), "none");
    assert!(at(q, "shot list.csv").is_empty() && icons(q, "file-text") == 1, "only the icons are left");
    choose(q, "Names: None", "Below");
    assert_eq!((one(q, "shot list.csv"), saved(q)), (below, json!({ "as": "icons" })));
    assert_eq!(icons(q, "image"), 0);
    choose(q, "Pictures: Thumbnails", "Icons");
    assert_eq!((option(q, "icons-picture"), icons(q, "image")), (json!("icon"), 12));
    choose(q, "Pictures: Icons", "Thumbnails");
    // Things without infos have none to choose, and none to cut.
    assert!(!offers(q, "Infos: 5"));
    more(q);
    assert!(q.says("Items per page") && !q.says("Longest text"));
    q.hot("Escape");
    rest(q);
}

fn list_view(q: &mut Quiet) {
    press(q, "List");
    let (a, b) = (one(q, "Footage"), one(q, "Script"));
    assert!(near(a.min.x, b.min.x) && a.min.y < b.min.y - 9.0, "{a} {b}");
    choose(q, "Columns: One column", "Across first");
    assert_eq!(option(q, "list-columns"), "across");
    let (a, b, c) = (one(q, "Footage"), one(q, "Script"), one(q, "waves.wav"));
    assert!(near(a.max.y, b.max.y) && a.max.x < b.min.x && c.min.y > a.max.y, "{a} {b} {c}");
    look(q, "list-across");
    choose(q, "Columns: Across first", "Down first");
    let (a, b, c) = (one(q, "Footage"), one(q, "Script"), one(q, "waves.wav"));
    assert!(near(a.min.x, b.min.x) && a.min.y < b.min.y - 9.0 && c.min.x > a.max.x, "{a} {b} {c}");
    look(q, "list-down");
}

fn card_view(q: &mut Quiet) {
    press(q, "Cards");
    // What the list was set to is still there, but does nothing here.
    assert_eq!(saved(q), json!({ "as": "cards", "options": { "list-columns": "down" } }));
    assert!(!offers(q, "Columns: Down first"));
    let sizes = |q: &Quiet| at(q, "Size:").len();
    assert_eq!(sizes(q), 0);
    press(q, "Names of infos");
    assert!(sizes(q) > 5 && option(q, "cards-names") == true);
    press(q, "Names of infos");
    choose(q, "Color: None", "Kind");
    assert!(offers(q, "Color: Kind") && saved(q)["color"] == "kind");
    choose(q, "Picture: Whole", "Fills the card");
    assert_eq!(option(q, "cards-picture"), "cut");
    look(q, "cards");
    // Which infos stand on them.
    let sized = |q: &Quiet| q.stage.texts.iter().filter(|t| t.0 == "3.3 MB" && t.1.min.x > 212.0 && t.1.min.y < LOW.0).count();
    assert_eq!(sized(q), 1);
    let main = q.win;
    press(q, "Infos: 5");
    assert_eq!(q.shell.windows.len(), 2, "the Info Selector");
    q.newest(980.0, 700.0);
    rest(q);
    let y = q.need("Size").center().y;
    q.click_at(38.0, y);
    rest(q);
    q.hot("Escape");
    q.win = main;
    q.size(WIDE, 1000.0);
    rest(q);
    assert!(sized(q) == 0 && offers(q, "Infos: 4"), "without the size");
    q.hot("Ctrl+Z");
    choose(q, "Color: Kind", "None");
    choose(q, "Picture: Fills the card", "Whole");
}

fn brick_view(q: &mut Quiet) {
    press(q, "Bricks");
    let of = |q: &Quiet, n: usize| one(q, &format!("still-{n:02}.png"));
    look(q, "bricks");
    // So many columns.
    let left = |q: &Quiet| {
        let mut l: Vec<i32> = (1..=12).flat_map(|n| at(q, &format!("still-{n:02}.png"))).map(|r| (r.center().x / 8.0).round() as i32).collect();
        l.sort();
        l.dedup();
        l.len()
    };
    let was = left(q);
    let b = either(q, "Columns", "As many as fit");
    press(q, &b);
    let w = q.stage.texts.iter().rev().find(|t| t.0 == "As many as fit").unwrap().1.center();
    q.click_at(w.x, w.y);
    rest(q);
    let n = option(q, "bricks-columns").as_f64().expect("a number of columns");
    q.hot("Escape");
    rest(q);
    look(q, "bricks-few");
    assert!(n >= 1.0 && left(q) <= n as usize && left(q) != was, "{n} columns, not {} as before {was}", left(q));
    let b = either(q, "Bricks", "Same width");
    choose(q, &b, "Same height");
    assert_eq!(saved(q)["rows"], true);
    // The number of columns is for those of the same width only.
    let title = q.stage.texts.iter().any(|t| t.0.starts_with("Columns: ") && t.1.min.y > LOW.0);
    assert!(!title);
    look(q, "bricks-rows");
    let b = either(q, "Place of the infos", "Beside the picture");
    choose(q, &b, "Nowhere");
    look(q, "bricks-rows-bare");
    assert_eq!(option(q, "infos"), "none");
    assert!(at(q, "still-01.png").is_empty(), "only the pictures");
    let b = either(q, "Place of the infos", "Nowhere");
    choose(q, &b, "Over it, below the mouse");
    look(q, "bricks-rows-over");
    let b = either(q, "Place of the infos", "Over it, below the mouse");
    choose(q, &b, "Beside the picture");
    let _ = of(q, 1);
    let b = either(q, "Bricks", "Same height");
    choose(q, &b, "Same width");
}
