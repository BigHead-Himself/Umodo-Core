//! Bubbles, the treemap, the pie, the heat map and the nodes with all that can be said about them: each option changes the chart at
//! once and is saved with the search, and what a chart doesn't have isn't offered for it. One test in a file, since a process
//! has one core.

mod seen;
use seen::*;

#[test]
fn graphs() {
    let w = World::new("graphs");
    let mut q = open(&w, "studio/Harbor Lights");
    bubbles(&mut q);
    treemap(&mut q);
    pie(&mut q);
    heat_map(&mut q);
    nodes(&mut q);
}

/// These are offered, and nothing else.
fn has(q: &mut Quiet, all: &[&str]) {
    let mut l = offered(q);
    let mut all = all.to_vec();
    l.sort();
    all.sort();
    assert_eq!(l, all);
}

fn bubbles(q: &mut Quiet) {
    choose(q, "Charts", "Bubbles");
    let b = either(q, "Along X", "Auto");
    choose(q, &b, "Changed");
    let b = either(q, "Up Y", "Auto");
    choose(q, &b, "Size");
    assert_eq!((saved(q)["x"].clone(), saved(q)["y"].clone()), (json!("modified"), json!(["size"])));
    look(q, "bubbles");
    // Without an info that decides how large they are, there is no smallest one and no largest one.
    has(q, &["Names", "Line through the middle", "Table below", "Logarithmic"]);
    assert!(says(q, "Stills"));
    changes(q, "Names", Some("None"), "bubbles-names", json!("off"));
    assert!(!says(q, "Stills"));
    changes(q, "Line through the middle", None, "trend", json!(true));
    changes(q, "Logarithmic", None, "log", json!(true));
    assert!(marks(q).contains(&"10 KB".into()), "{:?}", marks(q));
    let b = either(q, "Size", "All the same");
    choose(q, &b, "Size");
    assert_eq!(saved(q)["dot"], "size");
    has(q, &["Names", "Line through the middle", "Table below", "Logarithmic", "Smallest", "Largest"]);
    changes(q, "Smallest", Some("12"), "small", json!(12.0));
    changes(q, "Largest", Some("60"), "large", json!(60.0));
    look(q, "bubbles-large");
    // What was along the bottom goes up.
    press_icon(q, "arrow-right-left");
    assert_eq!((saved(q)["x"].clone(), saved(q)["y"].clone()), (json!("size"), json!(["modified"])));
    assert!(says(q, "Nov 9") && !offered(q).contains(&"Logarithmic"), "days stand at the side now, not ten times as much with each step");
    look(q, "bubbles-swapped");
    changes(q, "Table below", None, "below", json!(true));
    assert!(says(q, "Name"));
    as_usual(q);
}

fn treemap(q: &mut Quiet) {
    choose(q, "Charts", "Treemap");
    look(q, "treemap");
    has(q, &["Smallest with a name", "Small ones together", "Table below"]);
    let b = either(q, "Area", "How many");
    choose(q, &b, "Size");
    assert_eq!(saved(q)["y"], json!(["size"]));
    has(q, &["Sum up by", "Smallest with a name", "Small ones together", "Table below"]);
    changes(q, "Smallest with a name", Some("200"), "least", json!(200.0));
    changes(q, "Smallest with a name", Some("25"), "least", Value::Null);
    changes(q, "Small ones together", Some("8"), "other", json!(8.0));
    look(q, "treemap-other");
    changes(q, "Small ones together", Some("0"), "other", Value::Null);
    choose(q, "Group by", "Kind");
    look(q, "treemap-grouped");
    has(q, &["Sum up by", "Levels in sight", "Smallest with a name", "Small ones together", "Table below"]);
    changes(q, "Levels in sight", Some("1"), "depth", json!(1.0));
    as_usual(q);
}

fn pie(q: &mut Quiet) {
    choose(q, "Charts", "Pie");
    look(q, "pie");
    has(q, &["Hole", "Written on it", "Most slices", "Table below"]);
    assert!(says(q, "In all"), "how many there are stands in the hole");
    changes(q, "Hole", None, "hole", json!(false));
    assert!(!says(q, "In all"));
    changes(q, "Hole", None, "hole", Value::Null);
    let shares = |q: &Quiet| q.stage.texts.iter().filter(|t| t.0.ends_with(" %") && t.1.min.x > 212.0 && t.1.max.x < WIDE - 305.0).count();
    assert!(shares(q) > 4);
    changes(q, "Written on it", Some("Values"), "show", json!("values"));
    assert!(shares(q) == 0 && says(q, "12"));
    changes(q, "Most slices", Some("3"), "pie-most", json!(3.0));
    assert!(says(q, "Other (4)"), "{:?}", q.stage.texts.iter().map(|t| &t.0).filter(|t| t.starts_with("Other")).collect::<Vec<_>>());
    changes(q, "Most slices", Some("0"), "pie-most", Value::Null);
    // A ring for each level of groups.
    choose(q, "Group by", "Kind");
    let was = picture(q);
    press_icon(q, "plus");
    pick(q, "Ending");
    assert_eq!(saved(q)["group"].as_array().map(|l| l.len()), Some(2), "{}", saved(q));
    assert!(picture(q) != was && says(q, "png"));
    look(q, "pie-rings");
    as_usual(q);
}

fn heat_map(q: &mut Quiet) {
    choose(q, "Charts", "Heat map");
    look(q, "heat");
    // Each day is a field: there are no rows to choose.
    assert!(!row(q).iter().any(|t| t.0.starts_with("Rows")));
    has(q, &["Colors", "In 5 steps", "Values"]);
    changes(q, "In 5 steps", None, "steps", json!(true));
    changes(q, "Colors", Some("Two colors"), "colors", json!("two"));
    has(q, &["Colors", "Middle value", "In 5 steps", "Values"]);
    changes(q, "Middle value", Some("=3"), "middle", json!(3.0));
    changes(q, "Values", None, "heat-map-values", json!(true));
    look(q, "heat-values");
    let b = either(q, "Columns", "Auto");
    choose(q, &b, "Kind");
    let b = either(q, "Rows", "Auto");
    choose(q, &b, "Rating");
    assert_eq!((saved(q)["x"].clone(), saved(q)["color"].clone()), (json!("kind"), json!("rating")));
    look(q, "heat-table");
    let (a, b) = (one(q, "Pictures"), one(q, "Videos"));
    assert!((a.center().y - b.center().y).abs() < 2.0);
    press_icon(q, "arrow-right-left");
    assert_eq!((saved(q)["x"].clone(), saved(q)["color"].clone()), (json!("rating"), json!("kind")));
    let (a, b) = (one(q, "Pictures"), one(q, "Videos"));
    assert!((a.center().x - b.center().x).abs() < 40.0 && a.max.y < b.min.y);
    as_usual(q);
}

fn nodes(q: &mut Quiet) {
    choose(q, "Charts", "Nodes");
    look(q, "nodes");
    let links = ["Folders and parents", "Siblings", "Tags", "Links in texts", "Other links", "Without links too", "Distance", "Table below"];
    has(q, &links);
    // The folder itself isn't among the things, but holds five of them together.
    assert!(says(q, "Harbor Lights") && !says(q, "#film/harbor"));
    set(q, "Tags", None);
    assert_eq!(option(q, "tags"), true);
    assert!(says(q, "#film/harbor") && says(q, "#keep"));
    look(q, "nodes-tags");
    set(q, "Folders and parents", None);
    assert_eq!(option(q, "parents"), false);
    assert!(!says(q, "Harbor Lights") && says(q, "#film/harbor"));
    set(q, "Without links too", None);
    assert_eq!(option(q, "alone"), false);
    // It has no tag.
    assert!(!says(q, "A003 rope close.mp4") && says(q, "A002 boats leave.mp4"));
    look(q, "nodes-linked");
    // A tag that is clicked twice shows all that has it.
    let c = one(q, "#keep").center();
    q.click_at(c.x, c.y - 22.0);
    q.click_at(c.x, c.y - 22.0);
    until(q, "what has the tag", |q| offers(q, "2 things") && says(q, "A002 boats leave.mp4") && says(q, "A004 lighthouse.mp4"));
}
