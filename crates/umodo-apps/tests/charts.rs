//! Lines and bars with all that can be said about them: each option changes the chart at once and is saved with the search, and
//! what a chart doesn't have isn't offered for it. One test in a file, since a process has one core.

mod seen;
use seen::*;

#[test]
fn charts() {
    let w = World::new("charts");
    let mut q = open(&w, "studio/Harbor Lights");
    lines(&mut q);
    bars(&mut q);
}

/// One more value: Ctrl and a click.
fn add(q: &mut Quiet, button: &str, what: &str) {
    press(q, button);
    q.stage.hold(egui::Modifiers { ctrl: true, command: true, ..Default::default() });
    pick(q, what);
    q.stage.hold(egui::Modifiers::NONE);
    rest(q);
}

fn lines(q: &mut Quiet) {
    choose(q, "Charts", "Lines");
    look(q, "lines");
    // One line that counts has no ranges, nothing to sum up, and nothing to put on top of each other.
    let all = offered(q);
    for s in ["Sum up by", "Ranges", "Several values", "Its name", "Hole", "Most bars"] {
        assert!(!all.contains(&s), "{s}: {all:?}");
    }
    for s in ["One for each", "Lines", "Points", "Gaps stay open", "Average of the last", "Area below", "Values", "Table below", "Start at zero", "Logarithmic", "Line at", "Line at the average"] {
        assert!(all.contains(&s), "{s}: {all:?}");
    }
    let b = either(q, "Up Y", "How many");
    choose(q, &b, "Size");
    assert_eq!(saved(q)["y"], json!(["size"]));
    let all = marks(q);
    assert!(all.iter().any(|t| t.ends_with(" MB")) && all.contains(&"0 bytes".into()), "{all:?}");
    changes(q, "Sum up by", Some("Average"), "sum", json!("average"));
    assert!(says(q, "Size (average)"));
    changes(q, "Sum up by", Some("Sum"), "sum", Value::Null);
    changes(q, "One for each", Some("Week"), "per", json!("week"));
    changes(q, "One for each", Some("Auto"), "per", Value::Null);
    changes(q, "Lines", Some("Smooth"), "form", json!("smooth"));
    changes(q, "Lines", Some("In steps"), "form", json!("steps"));
    assert!(!offered(q).contains(&"Area below"), "steps have none");
    changes(q, "Lines", Some("Straight"), "form", Value::Null);
    changes(q, "Points", Some("Never"), "points", json!("off"));
    changes(q, "Points", Some("If there are few"), "points", Value::Null);
    changes(q, "Average of the last", Some("5"), "smooth", json!(5.0));
    changes(q, "Average of the last", Some("1"), "smooth", Value::Null);
    changes(q, "Area below", None, "area", json!(true));
    changes(q, "Values", None, "lines-values", json!(true));
    changes(q, "Gaps stay open", None, "gaps", json!(true));
    look(q, "lines-gaps");
    changes(q, "Gaps stay open", None, "gaps", Value::Null);
    changes(q, "Values", None, "lines-values", Value::Null);
    // A goal is typed as people say it, and can have a name.
    changes(q, "Line at", Some("1 MB"), "line", json!(1048576.0));
    assert!(says(q, "Goal"));
    changes(q, "Its name", Some("=Enough"), "called", json!("Enough"));
    assert!(says(q, "Enough") && !says(q, "Goal"));
    changes(q, "Line at the average", None, "mean", json!(true));
    assert!(says(q, "Average"));
    look(q, "lines-goal");
    // Ten times as much with each step: there is no zero on such an axis.
    changes(q, "Logarithmic", None, "log", json!(true));
    let all = marks(q);
    assert!(["1 KB", "10 KB", "100 KB", "1 MB"].iter().all(|s| all.contains(&s.to_string())), "{all:?}");
    assert!(!offered(q).contains(&"Start at zero"));
    look(q, "lines-log");
    changes(q, "Logarithmic", None, "log", Value::Null);
    changes(q, "Start at zero", None, "zero", json!(false));
    // Two values: on one axis, brought to the same range, or with an axis each.
    add(q, "Up Y: Size", "Rating");
    assert_eq!(saved(q)["y"], json!(["size", "rating"]));
    assert!(says(q, "Size") && says(q, "Rating"), "their names above the chart");
    changes(q, "Ranges", Some("Normalized"), "ranges", json!("normal"));
    assert!(marks(q).is_empty() && !offered(q).contains(&"Line at"), "there is no axis that fits both: {:?}", marks(q));
    changes(q, "Ranges", Some("Own axes"), "ranges", json!("own"));
    let all = marks(q);
    assert!(all.iter().any(|t| t.ends_with(" MB")) && all.contains(&"4".into()), "{all:?}");
    look(q, "lines-own");
    changes(q, "Several values", Some("Stacked"), "together", Value::Null);
    assert_eq!(saved(q)["together"], "stacked");
    assert!(!offered(q).contains(&"Ranges"), "what is on top of each other has one axis");
    changes(q, "Several values", Some("Stacked to 100 %"), "together", Value::Null);
    assert_eq!(saved(q)["together"], "shares");
    assert!(marks(q).contains(&"100 %".into()));
    look(q, "lines-shares");
    // The table below shows the same things.
    changes(q, "Table below", None, "below", json!(true));
    assert!(says(q, "Name") && says(q, "A002 boats leave.mp4"));
    look(q, "lines-below");
    as_usual(q);
    assert_eq!((saved(q)["y"].clone(), saved(q)["options"].clone()), (Value::Null, Value::Null));
}

fn bars(q: &mut Quiet) {
    choose(q, "Charts", "Bars");
    let b = either(q, "Along X", "Auto");
    choose(q, &b, "Kind");
    assert_eq!(saved(q)["x"], "kind");
    look(q, "bars");
    let all = offered(q);
    for s in ["One for each", "Lines", "Points", "Gaps stay open", "Average of the last", "Area below", "Ranges", "Several values", "Sum up by"] {
        assert!(!all.contains(&s), "{s}: {all:?}");
    }
    // What was along the bottom stands at the side.
    let (a, b) = (one(q, "Pictures"), one(q, "Videos"));
    assert!((a.center().y - b.center().y).abs() < 2.0 && a.max.x < b.min.x);
    press_icon(q, "arrow-right-left");
    assert_eq!(saved(q)["sideways"], true);
    let (a, b) = (one(q, "Pictures"), one(q, "Videos"));
    assert!(near(a.max.x, b.max.x) && a.max.y < b.min.y, "{a:?} {b:?}");
    look(q, "bars-sideways");
    press_icon(q, "arrow-right-left");
    changes(q, "Values", None, "bars-values", json!(true));
    assert!(says(q, "9"), "so many videos: {:?}", marks(q));
    changes(q, "Most bars", Some("3"), "bars-most", json!(3.0));
    assert!(says(q, "Other (4)") && !says(q, "Notes"), "{:?}", q.stage.texts.iter().map(|t| &t.0).filter(|t| t.starts_with("Other")).collect::<Vec<_>>());
    changes(q, "Most bars", Some("0"), "bars-most", Value::Null);
    // Divided by another info: on top of each other, side by side, or as parts of 100 %.
    choose(q, "Color: None", "Rating");
    assert_eq!(saved(q)["color"], "rating");
    let b = "Several values";
    changes(q, b, Some("Side by side"), "together", Value::Null);
    assert_eq!(saved(q)["together"], "side-by-side");
    look(q, "bars-side");
    changes(q, b, Some("Stacked to 100 %"), "together", Value::Null);
    assert_eq!(saved(q)["together"], "shares");
    assert!(marks(q).contains(&"100 %".into()) && !offered(q).contains(&"Logarithmic"));
    look(q, "bars-shares");
}
