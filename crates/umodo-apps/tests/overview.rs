//! The Overview of a space as people use it: what it shows, how it finds texts, how it goes to things, and what can be done
//! with them. One test, since a process has one core.

mod trip;
use trip::*;

#[test]
fn everything_in_a_space() {
    let w = World::new("overview");
    let root = w.core.home.spaces().join("Portugal");
    trip(&root);
    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    until(&mut q, "the tree", |q| panel(q).iter().any(|t| t == "Flights"));
    // Folders, then what lies on top of the canvas: the space inside has just got its place there, above the others. The boxes
    // of a stak show at first; other spaces are packed.
    assert_eq!(panel(&q), ["Old", "2019.md", "Drawdoos", "Next", "Ideas", "Packing", "Report", "Costs", "Flights"]);
    // Packed again, and what is drawn instead of the drawing.
    pack(&mut q, 1);
    assert!(!panel(&q).contains(&"Costs".to_string()), "{:?}", panel(&q));
    pack(&mut q, 0);
    assert_eq!(panel(&q), ["Old", "2019.md", "Next", "Ideas", "Packing", "Report", "the best part"]);
    pack(&mut q, 0);
    pack(&mut q, 1);
    pack(&mut q, 4);
    assert_eq!(panel(&q)[3..5], ["Next", "Madeira"], "{:?}", panel(&q));

    // A click goes to a box on the canvas.
    click(&mut q, "Flights");
    // One on a folder closes it, and opens it again.
    click(&mut q, "Old");
    assert!(!panel(&q).contains(&"2019.md".to_string()));
    click(&mut q, "Old");
    assert!(panel(&q).contains(&"2019.md".to_string()));

    // Words are looked for in names first. The texts are searched when they are open.
    look_for(&mut q, "jumpers");
    until(&mut q, "nothing with that name", |q| q.says("Nothing fits"));
    q.click("Look into the texts too");
    until(&mut q, "the place in the text", |q| panel(q).iter().any(|t| t.contains("two jumpers")));
    assert_eq!(panel(&q)[0], "Packing");

    // Back to everything, with the texts packed again.
    q.click("jumpers");
    q.hot("Ctrl+A");
    q.hot("Backspace");
    pack(&mut q, 5);
    until(&mut q, "all of it again", |q| panel(q).contains(&"Report".to_string()));

    // A new folder goes into the one that was clicked last, and gets its name at once.
    q.click("New Folder");
    until(&mut q, "a folder", |_| root.join("Old/New folder").is_dir());
    rest(&mut q);
    q.write("Photos");
    q.hot("Enter");
    until(&mut q, "with its name", |q| root.join("Old/Photos").is_dir() && panel(q).contains(&"Photos".to_string()));
    // F2 is for the row that was clicked last, and so is Delete.
    click(&mut q, "Ideas");
    q.hot("F2");
    q.write("Plans");
    q.hot("Enter");
    until(&mut q, "a box with another name", |q| root.join("Plans.boxy").is_file() && !root.join("Ideas.boxy").exists() && panel(q).contains(&"Plans".to_string()));
    click(&mut q, "2019.md");
    q.hot("Delete");
    until(&mut q, "a file less", |q| !root.join("Old/2019.md").exists() && !panel(q).contains(&"2019.md".to_string()));

    // A hop comes back to what is open, and to where it was scrolled.
    click(&mut q, "Costs");
    let there = q.need("Mostly for hotels.");
    let hops = q.need("Hops").center().y;
    q.click_at(1290.0, hops);
    until(&mut q, "its popup", |q| q.says("Save Scroll Position"));
    q.hot("Enter");
    until(&mut q, "a file", |_| root.join("_space/idex/Hops/Costs.seek").is_file());
    click(&mut q, "Plans");
    until(&mut q, "another place", |q| !q.says("Mostly for hotels.") || q.need("Mostly for hotels.") != there);
    let r = q.stage.texts.iter().find(|t| t.0.starts_with("Cos") && (t.1.center().y - hops).abs() < 8.0).map(|t| t.1).expect("a button for the hop");
    q.click_at(r.min.x + 4.0, r.center().y);
    until(&mut q, "back again", |q| q.says("Mostly for hotels.") && (q.need("Mostly for hotels.").min - there.min).length() < 2.0);

    // Ctrl and the middle button: from the canvas to the page, whose stak is open and alone then.
    pack(&mut q, 1);
    slide(&mut q, "Report");
    until(&mut q, "the page", |q| q.says("Add box"));
    assert_eq!(panel(&q), ["Report", "Costs", "Flights"]);
    // On its canvas again, everything is there.
    slide(&mut q, "Flights");
    until(&mut q, "the canvas", |q| q.says("Tidy up") && !q.says("Add box"));
    assert!(panel(&q).contains(&"Plans".to_string()) && panel(&q).contains(&"Next".to_string()), "{:?}", panel(&q));

    // A frame gets a name, and keeps it.
    q.click_at(500.0, 700.0);
    q.hot("Ctrl+A");
    q.hot("G");
    q.hot("F2");
    look(&q, "frame-naming");
    q.write("Before we go");
    q.hot("Enter");
    until(&mut q, "the name in the file", |_| std::fs::read_to_string(root.join("_space/idex/_.ican")).is_ok_and(|t| t.contains("Before we go")));
    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    until(&mut q, "the frame", |q| q.says("Before we go"));
}
