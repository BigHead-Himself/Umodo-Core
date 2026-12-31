//! The table and the tree with what each of them offers: every option shows at once and is saved with the search. One test in a file, since a process has one core.

mod seen;
use seen::*;

#[test]
fn table() {
    let w = World::new("table");
    let mut q = open(&w, "studio/Harbor Lights");
    table_view(&mut q);
    heads(&mut q);
    tree_view(&mut q);
}

fn table_view(q: &mut Quiet) {
    press(q, "Table");
    until(q, "a table", |q| !at(q, "Rating").is_empty());
    look(q, "table");
    // Totals: what each column says is chosen below it, and stays that way.
    press(q, "Totals");
    assert_eq!(option(q, "totals"), true);
    let sum = |q: &Quiet| q.stage.texts.iter().find(|t| t.0.starts_with("Sum  ") && t.1.min.y > 800.0).cloned();
    let s = sum(q).expect("the sum of all sizes").1.center();
    q.click_at(s.x, s.y);
    rest(q);
    pick(q, "Highest");
    assert_eq!(option(q, "totals-of")["size"], "highest");
    assert!(q.stage.texts.iter().any(|t| t.0.starts_with("Highest  ")), "{:?}", row(q));
    look(q, "table-totals");
    // Lines, whole texts, and the columns that stay.
    set(q, "Lines", Some("Both"));
    assert_eq!(option(q, "table-lines"), "both");
    set(q, "Whole texts", None);
    assert_eq!(option(q, "wrap"), true);
    set(q, "Columns that stay", Some("3"));
    assert_eq!(option(q, "freeze"), 3.0);
    look(q, "table-lines");
    set(q, "Whole texts", None);
    assert_eq!(option(q, "wrap"), Value::Null);
    // The height of the rows.
    let gap = |q: &Quiet| one(q, "Script").center().y - one(q, "Footage").center().y;
    let was = gap(q);
    let c = metalcore::icons::find("scaling").unwrap();
    let r = row(q).into_iter().find(|t| t.0.contains(c)).expect("the row height").1;
    q.click_at(r.max.x + 60.0, r.center().y);
    rest(q);
    assert!(gap(q) > was + 4.0 && saved(q)["size"].is_number(), "{} {was}", gap(q));
    look(q, "table-high");
    q.click_at(r.max.x + 6.0, r.center().y);
    rest(q);
    assert_eq!((gap(q), saved(q)["size"].clone()), (was, Value::Null));
}

fn heads(q: &mut Quiet) {
    q.shell.run("explorer", "back", Default::default(), None);
    set(q, "Lines", Some("None"));
    // Every head has a menu for its column.
    head(q, "Size", &["Highest first"]);
    assert_eq!(saved(q)["sort"], json!(["size desc"]));
    let first = |q: &Quiet| q.stage.texts.iter().filter(|t| t.1.min.x > 250.0 && t.1.min.x < 600.0 && t.1.min.y > 186.0).min_by(|a, b| a.1.min.y.total_cmp(&b.1.min.y)).map(|t| t.0.clone());
    assert!(!at(q, "Footage").is_empty(), "{:?}", first(q));
    head(q, "Rating", &["Then sort by it"]);
    assert_eq!(saved(q)["sort"], json!(["size desc", "rating"]));
    assert!(at(q, "4").is_empty(), "stars");
    head(q, "Rating", &["Show as", "Text"]);
    look(q, "table-as-text");
    assert!(!at(q, "4").is_empty(), "numbers");
    head(q, "Size", &["Show as", "Bars"]);
    look(q, "table-as-bars");
    let shown = |q: &Quiet, name: &str| {
        let all = serde_json::to_string(&serde_json::to_value(q.shell.as_work()).unwrap()).unwrap();
        all.contains(name)
    };
    assert!(shown(q, "\"bars\""), "how a column looks is saved with the search");
    head(q, "Size", &["Stays in sight, up to here"]);
    head(q, "Folder", &["Hide"]);
    assert!(!q.stage.texts.iter().any(|t| t.0 == "Folder" && t.1.max.y < 185.0 && t.1.min.x > 212.0));
    head(q, "Rating", &["Group by it"]);
    assert_eq!(saved(q)["group"], json!(["rating"]));
    look(q, "table-grouped");
    head(q, "Rating", &["No groups"]);
    assert_eq!(saved(q)["group"], Value::Null);
}

fn tree_view(q: &mut Quiet) {
    press(q, "Tree");
    look(q, "tree");
    // Only the first level is open as usual.
    assert!(at(q, "A001 quay at dawn.mp4").is_empty() && !at(q, "Footage").is_empty(), "{:?}", row(q));
    let b = either(q, "Open levels", "0");
    press(q, &b);
    let field = q.stage.texts.iter().rev().find(|t| t.0 == "0").unwrap().1.center();
    q.click_at(field.x, field.y);
    q.hot("Ctrl+A");
    q.write("1");
    q.hot("Enter");
    rest(q);
    q.hot("Escape");
    rest(q);
    look(q, "tree-open");
    assert!(option(q, "open") == 1.0 && !at(q, "A001 quay at dawn.mp4").is_empty());
    press(q, "Columns");
    assert!(saved(q)["table"] == true && !at(q, "Changed").is_empty());
    look(q, "tree-columns");
    set(q, "Things without others in them", Some("First"));
    assert_eq!(option(q, "single"), "first");
    assert!(one(q, "Harbor Lights rough cut.mp4").min.y < one(q, "Footage").min.y);
    set(q, "Lines", None);
    assert_eq!(option(q, "tree-lines"), false);
    look(q, "tree-no-lines");
}
