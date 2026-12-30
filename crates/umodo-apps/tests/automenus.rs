//! App Runner in the editor of menus: its categories are filled by hand, and end up in the menu's file.

use serde_json::{Value, json};
use umodo_core::menus::front;
use umodo_try::{World, rest, run, until};

#[test]
fn categories_of_an_automenu() {
    let w = World::new("automenus");
    let folder = w.home.join("your-stuff/assets/shortcuts");
    std::fs::create_dir_all(&folder).unwrap();
    for f in std::fs::read_dir(&folder).unwrap().flatten() {
        std::fs::remove_file(f.path()).unwrap();
    }
    for f in ["Calculator.lnk", "Kiln planner.lnk", "Settings.url"] {
        std::fs::write(folder.join(f), "").unwrap();
    }
    let file = || -> Value { serde_json::from_str(&w.file("assets/menus/App Runner.umenu")).unwrap() };
    let things = || {
        let m = w.core.menus.get("App Runner").unwrap();
        front::things(&w.core, &m.doc, "shortcuts").into_iter().filter_map(|t| Some((t.category?, t.title?))).collect::<Vec<_>>()
    };
    let is = |c: &str, t: &str| (c.to_string(), t.to_string());
    assert_eq!(things(), [is("Basics", "Calculator"), is("System", "Settings"), is("General", "Kiln planner")]);

    let mut q = w.window("menus", "editor", json!({"menu": "App Runner"}));
    q.size(1500.0, 3400.0);
    run(&mut q, "menus", "automenu", Value::Null);
    until(&mut q, "the section is there", |q| q.says("Categories") && q.says("Not in a category yet"));
    // What belongs to none is put into one by hand. The menu that came with Umodo becomes one's own with that.
    let at = q.need("Not in a category yet");
    let below = q.stage.texts.iter().filter(|t| t.0 == "Kiln planner.lnk").map(|t| t.1.center()).find(|c| c.y > at.max.y).expect("it is listed there");
    q.click_at(below.x, below.y);
    until(&mut q, "it asks where to", |q| q.says("Belongs to"));
    let top = q.need("Belongs to");
    let graphic = q.stage.texts.iter().filter(|t| t.0 == "Graphic Apps").map(|t| t.1.center()).find(|c| c.y > top.max.y && (c.x - top.center().x).abs() < 120.0).expect("the categories");
    q.click_at(graphic.x, graphic.y);
    rest(&mut q);
    let v = file();
    let graphic = v["autos"][0]["categories"].as_array().unwrap().iter().find(|c| c["category"] == "Graphic Apps").unwrap().clone();
    assert!(graphic["entries"].as_array().unwrap().contains(&json!("Kiln planner.lnk")), "{graphic}");
    assert_eq!(things(), [is("Basics", "Calculator"), is("Graphic Apps", "Kiln planner"), is("System", "Settings")]);
    // One more goes into the last tower.
    q.click("Another category");
    rest(&mut q);
    let v = file();
    assert_eq!(v["autos"][0]["categories"].as_array().unwrap().last().unwrap()["category"], "New category");
    assert!(v["layout"]["beside"][2]["shows"].as_array().unwrap().contains(&json!("New category")), "{}", v["layout"]);
    // All of it can be taken back.
    run(&mut q, "menus", "undo", Value::Null);
    run(&mut q, "menus", "undo", Value::Null);
    assert!(!w.home.join("your-stuff/assets/menus/App Runner.umenu").exists() || !w.file("assets/menus/App Runner.umenu").contains("Kiln planner"));
}
