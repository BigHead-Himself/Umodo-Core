//! The core apps in the made-up world, without a screen: every area opens, and a few things are done as people do them.
//! One test, since a process has one core.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use umodo_core::sys::Sys;
use umodo_core::{Core, Home, desk, services};
use umodo_sdk::{Args, Hello, How};
use umodo_shell::quiet::Quiet;

/// A system without windows, whose trash is really empty.
struct Bare;

impl Sys for Bare {
    fn trash(&self, p: &Path) -> Result<(), String> {
        assert!(p.starts_with(std::env::temp_dir()), "{} isn't part of the test", p.display());
        if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }.map_err(|e| e.to_string())
    }
}

struct World {
    home: std::path::PathBuf,
    core: Arc<Core>,
}

impl World {
    fn window(&self, app: &str, kind: &str, state: serde_json::Value) -> Quiet {
        let hello = Hello { folder: self.home.to_string_lossy().into_owned(), look: services::look(&self.core), now: self.core.stands_at(), ..Default::default() };
        let mut q = Quiet::new(1400.0, 900.0, hello, Arc::new(desk::Of(self.core.clone())));
        for (m, make) in self.core.apps.read().unwrap().iter().zip(umodo_apps::all()) {
            q.shell.add(Arc::new(services::For(self.core.clone(), m.name.clone())), make);
        }
        q.shell.open_window(app);
        q.frame();
        let from = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().and_then(|i| i.tabs.first().map(|t| t.area)));
        q.shell.open(app, kind, How::Here, from, state);
        rest(&mut q);
        q
    }

    fn file(&self, p: &str) -> String {
        std::fs::read_to_string(self.home.join("your-stuff").join(p)).unwrap_or_else(|e| panic!("{p}: {e}"))
    }
}

/// What is read in threads is there a little later.
fn rest(q: &mut Quiet) {
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(8));
        q.settle();
    }
}

fn run(q: &mut Quiet, app: &str, c: &str, with: serde_json::Value) {
    q.shell.run(app, c, Args(with), None);
    rest(q);
}

#[test]
fn the_apps_do_what_they_say() {
    let home = std::env::temp_dir().join(format!("umodo-apps-test-{}", std::process::id()));
    umodo_demo::make(&home).unwrap();
    let core = Core::open(Home::open(&home).unwrap(), Arc::new(Bare) as Arc<dyn Sys>, umodo_apps::all().iter().map(|m| m().manifest()).collect()).share();
    let w = World { home: home.clone(), core: core.clone() };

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
    rest(&mut q);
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
    q.click("glazes.csv");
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
    q.click("3 Files and folders");
    until(&mut q, "a section and two areas", |q| q.says("iris.png") && q.says("plants.csv") && q.says("studio"));
    q.shell.run("", "save-workspace", Args(serde_json::json!({"what": "app", "name": "Again", "bare": true})), None);
    rest(&mut q);
    let f = w.file("assets/workspaces/app-omni/Again.uwork");
    assert!(f.contains(r#""part": "folders""#) && !f.contains("\"state\""), "{f}");

    drop(q);
    let _ = std::fs::remove_dir_all(home);
}

/// Waits for what other threads do.
fn until(q: &mut Quiet, what: &str, f: impl Fn(&Quiet) -> bool) {
    let start = std::time::Instant::now();
    while !f(q) {
        assert!(start.elapsed() < Duration::from_secs(8), "never came true: {what}. There is {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
        rest(q);
    }
}

fn look(p: &Path, f: &mut dyn FnMut(&Path)) {
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        if e.path().is_dir() { look(&e.path(), f) } else { f(&e.path()) }
    }
}
