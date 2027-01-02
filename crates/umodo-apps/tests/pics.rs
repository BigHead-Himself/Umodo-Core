//! A picture that stands for something of a thin app: it is chosen out of those that the index knows, and kept with the app.

use serde_json::{Value, json};
use std::path::Path;
use std::sync::Mutex;
use umodo_sdk::parts::pic;
use umodo_sdk::run::{App, View};
use umodo_sdk::ui::Ui;
use umodo_sdk::{Area, AreaKind, Cx, Manifest, node};
use umodo_try::{World, rest, shot, until};

/// Its picture, as the app was told.
static FILE: Mutex<String> = Mutex::new(String::new());

fn file() -> String {
    FILE.lock().unwrap().clone()
}

/// A dish with a picture, and what one looks like that is only looked at.
#[derive(Default)]
struct Dishes;

impl App for Dishes {
    fn manifest(&self) -> Manifest {
        Manifest { areas: vec![AreaKind::new("dish", "Dish", "soup", "A dish")], ..Manifest::new("dishes", "Dishes", "soup", 20.0, "What is cooked") }
    }
    fn open(&mut self, _: &mut Cx, _: Area, _: &str, _: &Value) {}
    fn view(&mut self, ui: &mut Ui, _: &mut Cx, v: &View) {
        if !v.section().is_empty() {
            return;
        }
        ui.label("Noodles with soup");
        let p = node::Pic::default().file(file()).icon("image").text("Picture of the dish").high(200.0).films();
        if let Some(f) = pic(ui, "picture", p) {
            *FILE.lock().unwrap() = f;
        }
        ui.label("What is below it");
        pic(ui, "only seen", node::Pic::default().file(file()).text("Nothing to see").high(90.0).still());
    }
}

fn picture(at: &Path, color: [u8; 3]) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    let l: Vec<u8> = (0..120 * 60).flat_map(|i| if i % 120 < 60 { [color[0], color[1], color[2], 255] } else { [240, 240, 240, 255] }).collect();
    umodo_core::pictures::write_rgba(at, [120, 60], &l).unwrap();
}

#[test]
fn a_picture_is_chosen_and_kept() {
    let w = World::with("pics", vec![|| Box::new(Dishes)]);
    let studio = w.home.join("studio/Meals");
    picture(&studio.join("Zoodles in a bowl.png"), [220, 60, 30]);
    picture(&studio.join("Zoodles in a pan.png"), [30, 160, 60]);
    std::fs::write(studio.join("Zoodles.txt"), "No picture").unwrap();
    until_found(&w);

    let mut q = w.window("dishes", "dish", json!({}));
    until(&mut q, "there is a place for a picture", |q| q.says("Picture of the dish") && q.says("Nothing to see"));
    let below = q.need("What is below it").min.y;

    // ----- one of those that are called so
    q.click("Picture of the dish");
    until(&mut q, "there are some to choose from, or none", |q| q.says("Search, or type a path"));
    q.write("zoodles");
    until(&mut q, "both are there", |q| q.says("Zoodles in a bowl.png") && q.says("Zoodles in a pan.png"));
    assert!(!q.says("Zoodles.txt"));
    shot(&q, "pics-choose");
    q.click("Zoodles in a bowl.png");
    until(&mut q, "the app has it", |_| file() == "assets/dishes/pictures/Zoodles in a bowl.png");
    let kept = w.home.join("your-stuff").join(file());
    assert_eq!(std::fs::read(&kept).unwrap(), std::fs::read(studio.join("Zoodles in a bowl.png")).unwrap());
    until(&mut q, "it is seen, as high as it may be", |q| !q.says("Picture of the dish") && !q.says("Nothing to see") && (q.need("What is below it").min.y - below - (200.0 - 64.0)).abs() < 2.0);
    shot(&q, "pics-chosen");
    // The first one may go now.
    std::fs::remove_file(studio.join("Zoodles in a bowl.png")).unwrap();

    // ----- another one by its path, and the same once more, which is kept only once
    let at = q.need("What is below it");
    let r = (at.min.x + 30.0, at.min.y - 60.0);
    for _ in 0..2 {
        q.click_at(r.0, r.1);
        until(&mut q, "it is asked for another one", |q| q.says("Search, or type a path"));
        q.write(&studio.join("Zoodles in a pan.png").to_string_lossy());
        until(&mut q, "it is found by its path", |q| q.says("Zoodles in a pan.png"));
        q.hot("Enter");
        until(&mut q, "the app has the other one", |q| file() == "assets/dishes/pictures/Zoodles in a pan.png" && !q.says("Search, or type a path"));
        rest(&mut q);
    }
    let all: Vec<_> = std::fs::read_dir(kept.parent().unwrap()).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(all.len(), 2, "{all:?}");

    // ----- none any more
    q.click_at(r.0, r.1);
    until(&mut q, "it can go", |q| q.says("None"));
    q.click("None");
    until(&mut q, "it has none", |q| file().is_empty() && q.says("Picture of the dish") && (q.need("What is below it").min.y - below).abs() < 1.0);

    // ----- what is asked for in order, and only in a place
    let find = |with: Value| -> Vec<String> { w.call("dishes", "item.find", with)["rows"].as_array().unwrap().iter().map(|r| r["infos"]["title"].as_str().unwrap().to_string()).collect() };
    let studio = studio.to_string_lossy().replace('\\', "/");
    assert_eq!(find(json!({ "find": "ext:png zoodles", "in": [studio], "sort": "name desc" })), ["Zoodles in a pan.png"]);
    assert_eq!(find(json!({ "find": "zoodles", "in": [studio], "sort": "name desc" })), ["Zoodles.txt", "Zoodles in a pan.png"]);
    assert!(find(json!({ "find": "zoodles", "in": ["nowhere:/"] })).is_empty());
}

/// The index has to see what was just written.
fn until_found(w: &World) {
    for _ in 0..1000 {
        if w.call("dishes", "item.find", json!({ "find": "ext:png;txt zoodles" }))["total"] == 3 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the index never saw the pictures");
}
