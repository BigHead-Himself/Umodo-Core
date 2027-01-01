//! The core apps in the made-up world, without a screen: every area opens, and a few things are done as people do them.
//! One test, since a process has one core.

use umodo_host::Args;
use umodo_try::{World, look, rest, run, until};

#[test]
fn the_apps_do_what_they_say() {
    let w = World::new("apps");
    let (home, core) = (w.home.clone(), w.core.clone());

    // All files of the made-up world are right.
    let mut bad = vec![];
    look(&home.join("your-stuff"), &mut |p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if name.rsplit('.').next().is_some_and(|e| e.starts_with('u') && e != "url") {
            let r = umodo_formats::registry::check(&std::fs::read_to_string(p).unwrap(), Some(&name));
            bad.extend(r.problems.iter().filter(|x| x.grade == umodo_formats::schema::Grade::Wrong).map(|x| format!("{name}: {} {}", x.at, x.say)));
        }
    });
    assert!(bad.is_empty(), "{bad:#?}");

    // Every area draws something, and no app falls over.
    let all: Vec<(String, String)> = core.apps.read().unwrap().iter().flat_map(|m| m.areas.iter().map(|a| (m.name.clone(), a.name.clone())).collect::<Vec<_>>()).collect();
    for (app, area) in all {
        let q = w.window(&app, &area, serde_json::Value::Null);
        assert!(q.stage.texts.len() > 10, "{app}/{area} is empty");
        assert!(!q.says("has stopped"), "{app}/{area} fell over");
    }

    // A new menu, filled by two clicks in Add, with a hotkey that opens it.
    let mut q = w.window("menus", "editor", serde_json::Value::Null);
    run(&mut q, "menus", "new", serde_json::json!({"type": "standard"}));
    run(&mut q, "menus", "down", serde_json::Value::Null);
    run(&mut q, "menus", "add", serde_json::Value::Null);
    q.write("count the");
    until(&mut q, "only what fits is offered", |q| q.says("Count the words") && !q.says("Tidy up the text"));
    q.double_click("Count the words");
    rest(&mut q);
    let f = w.file("assets/menus/New menu.umenu");
    assert!(f.contains(r#""does": "count-words.js""#), "{f}");
    run(&mut q, "menus", "undo", serde_json::Value::Null);
    assert!(!w.file("assets/menus/New menu.umenu").contains("count-words"));
    // Its slots are tiled by commands and by the mouse.
    run(&mut q, "menus", "take-out", serde_json::Value::Null);
    let v: serde_json::Value = serde_json::from_str(&w.file("assets/menus/New menu.umenu")).unwrap();
    assert_eq!(v["layout"]["column"].as_array().unwrap().len(), 3, "{v}");
    // A radial one that came with Umodo becomes one's own with the first change.
    let mut q = w.window("menus", "editor", serde_json::json!({"menu": "Go", "slot": "/pies/0/heads/0"}));
    run(&mut q, "menus", "take-out", serde_json::Value::Null);
    let v: serde_json::Value = serde_json::from_str(&w.file("assets/menus/Go.umenu")).unwrap();
    assert!(v["pies"][0].get("heads").is_none(), "{v}");
    assert!(core.menus.get("Go").unwrap().from.is_empty());

    // The Explorer: files are found while one types, work on them can be taken back, and what is said about them stays.
    let studio = home.join("studio");
    let at = |p: &str| studio.join(p).to_string_lossy().replace('\\', "/");
    let mut q = w.window("explorer", "contents", serde_json::json!({"path": at("Kiln & Co")}));
    until(&mut q, "the folder", |q| q.says("Invoices") && q.says("glazes.csv"));
    // The preview of the folder lists it as well, further to the right.
    let r = q.stage.texts.iter().filter(|t| t.0 == "glazes.csv").map(|t| t.1).min_by(|a, b| a.min.x.total_cmp(&b.min.x)).unwrap();
    q.click_at(r.center().x, r.center().y);
    rest(&mut q);
    run(&mut q, "explorer", "item-duplicate", serde_json::Value::Null);
    until(&mut q, "the second one", |q| q.says("glazes (2).csv"));
    run(&mut q, "explorer", "undo", serde_json::Value::Null);
    until(&mut q, "it is gone", |q| !q.says("glazes (2).csv"));
    core.say_about(&[at("Kiln & Co/glazes.csv")], "tag", Some(serde_json::json!(["cone 9"]))).unwrap();
    until(&mut q, "the tag", |q| q.says("cone 9"));
    q.hot("Ctrl+F");
    q.write("#shop vase");
    until(&mut q, "what is searched in it", |q| q.says("iron vase.png") && !q.says("Invoices"));
    // One name for a file and for what Umodo has: both are found.
    let mut q = w.window("explorer", "contents", serde_json::json!({"seek": "All files"}));
    q.hot("Ctrl+F");
    q.write("harbor");
    until(&mut q, "files and menus", |q| q.says("Harbor Lights.umenu") || q.says("Harbor Lights") && q.says("harbor mix 2.wav"));

    // Omni: an arrangement puts areas of several apps side by side, and one of the sections alone.
    let mut q = w.window("omni", "empty", serde_json::Value::Null);
    q.click("1 Cutting room");
    until(&mut q, "three areas", |q| q.says("B001 rain.mp4") && q.says("Back up the book"));
    // Two of them are linked in it.
    q.click("B001 rain.mp4");
    until(&mut q, "the preview follows", |q| q.stage.texts.iter().filter(|t| t.0 == "B001 rain.mp4").count() > 1);
    q.click("3 Files and folders");
    until(&mut q, "a section and two areas", |q| q.says("iris.png") && q.says("plants.csv") && q.says("studio"));
    q.shell.run("", "save-workspace", Args(serde_json::json!({"what": "app", "name": "Again", "bare": true})), None);
    rest(&mut q);
    let f = w.file("assets/workspaces/app-omni/Again.uwork");
    assert!(f.contains(r#""part": "folders""#) && !f.contains("\"state\""), "{f}");

    drop(q);
    let _ = std::fs::remove_dir_all(home);
}
