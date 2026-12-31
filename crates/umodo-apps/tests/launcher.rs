//! The Launcher as people use it: a menu of any of the four types, with folders of one's own as its groups, and the same for
//! the areas and the workspaces of an app. One test, since a process has one core.

mod seen;
use egui::{Pos2, Rect};
use seen::*;
use umodo_core::launcher;
use umodo_formats::types::menu::MenuType;

const MAIN: [&str; 12] = ["Settings", "Hotkeys", "Doos", "Triggers", "Menus", "Moapps", "Plugins", "Themes", "Bridges", "Explorer", "Omni", "Idex"];

/// The buttons, below the search bar and above what is last in the area.
fn there(q: &Quiet, text: &str) -> Option<Rect> {
    q.stage.texts.iter().find(|t| t.0 == text && t.1.min.y > 125.0 && t.1.max.y < 780.0).map(|t| t.1)
}

fn at(q: &Quiet, text: &str) -> Pos2 {
    there(q, text).unwrap_or_else(|| panic!("there is no {text:?}, but {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>())).center()
}

/// The middle of all of them, and how far they reach.
fn around(q: &Quiet, l: &[&str]) -> (Pos2, Rect) {
    let r = l.iter().fold(Rect::NOTHING, |r, n| { let p = at(q, n); r.union(Rect::from_min_max(p, p)) });
    (r.center(), r)
}

fn press(q: &mut Quiet, text: &str) {
    q.click(text);
    rest(q);
}

fn open(w: &World, of: &str) -> Quiet {
    let mut q = if of.is_empty() { w.window("launcher", "main", Value::Null) } else { w.window("launcher", "areas", json!({"app": of})) };
    q.size(1280.0, 800.0);
    let area = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap();
    q.shell.section(area, "view", Some(true));
    rest(&mut q);
    q
}

/// What the only area of the window is.
fn now(q: &Quiet) -> (String, String) {
    q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| (i.now().app.clone(), i.now().kind.clone()))).unwrap()
}

#[test]
fn a_menu_that_opens_things() {
    let w = World::new("launcher");
    let works = w.core.home.assets("workspaces").join("app-explorer");
    std::fs::create_dir_all(&works).unwrap();
    std::fs::write(works.join("Reading.uwork"), json!({"umodo": "work/1", "title": "Reading", "apps": {"app": "explorer", "areas": {"beside": [{"app": "explorer", "area": "contents"}, {"app": "explorer", "area": "preview"}]}}}).to_string()).unwrap();
    let set = |key: &str| launcher::chosen(&w.core, "", key);
    let mut q = open(&w, "");

    // In rows, in the middle of the room.
    let (c, all) = around(&q, &MAIN);
    assert!((c.x - 640.0).abs() < 1.5, "they aren't in the middle: {c}");
    assert!((c.y - 460.0).abs() < 40.0 && all.height() > 180.0, "they aren't in the middle: {all}");
    look(&q, "launcher-rows");

    // Around the logo. All of the names can be read, and as many are at the left as at the right.
    for (title, word, name) in [("Radial-wings", "wings", "wings"), ("Radial-shine", "shine", "shine"), ("Radial-rings", "rings", "rings")] {
        press(&mut q, title);
        assert_eq!(set("type"), word);
        look(&q, &format!("launcher-{name}"));
        let l: Vec<f32> = MAIN.iter().map(|n| at(&q, n).x - 640.0).collect();
        assert!(l.iter().filter(|x| **x < -20.0).count().abs_diff(l.iter().filter(|x| **x > 20.0).count()) <= 1, "{title}: {l:?}");
    }

    // Folders of one's own are its groups. The first one gets its name right away.
    press(&mut q, "In my folders");
    press(&mut q, "New folder");
    q.hot("Ctrl+A");
    q.write("Work");
    q.hot("Enter");
    rest(&mut q);
    q.click_at(60.0, 700.0);
    rest(&mut q);
    let mine = || launcher::folders(&w.core, "");
    assert_eq!(mine().iter().map(|c| c.category.as_str()).collect::<Vec<_>>(), ["Work"]);
    // What is dragged onto its name, or onto what is in it, is in it.
    for (n, a) in ["Explorer", "Idex"].iter().enumerate() {
        let (from, to) = (at(&q, a), at(&q, if n == 0 { "Work" } else { "Explorer" }));
        q.drag((from.x, from.y), (to.x, to.y));
        rest(&mut q);
        look(&q, &format!("launcher-folder-{n}"));
    }
    assert_eq!(mine()[0].entries, ["explorer", "idex"]);
    let menu = |of: &str| launcher::shown(&w.core, of).1;
    for (title, kind) in [("Radial-rings", MenuType::Rings), ("Radial-wings", MenuType::Wings), ("Radial-shine", MenuType::Shine), ("Standard", MenuType::Standard)] {
        press(&mut q, title);
        look(&q, &format!("launcher-work-{}", title.to_lowercase()));
        assert_eq!(menu("").r#type.unwrap_or(MenuType::Standard), kind);
        // The folder is nearest to its own.
        let far = |a: &str| at(&q, a).distance(at(&q, "Work"));
        for (a, b) in [("Explorer", "Omni"), ("Idex", "Omni"), ("Explorer", "Plugins"), ("Idex", "Settings")] {
            assert!(far(a) < far(b), "{title}: {a} is further from its folder than {b}: {} and {}", far(a), far(b));
        }
    }
    // What is dragged onto another one takes its place, and the other one makes room for it.
    let order = || set("order").as_array().unwrap().iter().filter(|x| *x == "idex" || *x == "explorer").cloned().collect::<Vec<_>>();
    let gap = |q: &Quiet| { let d = at(q, "Explorer") - at(q, "Idex"); assert!(d.y.abs() < 3.0, "not in one row"); d.x };
    assert!(gap(&q) > 100.0 && order() == ["idex", "explorer"]);
    let (from, to) = (at(&q, "Idex"), at(&q, "Explorer"));
    q.drag((from.x, from.y), (to.x, to.y));
    rest(&mut q);
    assert!(gap(&q) < -100.0 && order() == ["explorer", "idex"]);
    // A click on the name of a folder shows what it is, and takes it apart.
    press(&mut q, "Work");
    press(&mut q, "Take apart");
    assert!(mine().is_empty() && there(&q, "Work").is_none());
    press(&mut q, "Together");

    // The keys go from one to the next, and Enter opens it.
    press(&mut q, "Radial-wings");
    q.click("Search apps and areas");
    q.hot("ArrowDown");
    rest(&mut q);
    look(&q, "launcher-keys");
    // The same with the mouse, in a radial menu.
    let p = at(&q, "Doos");
    q.click_at(p.x, p.y);
    rest(&mut q);
    assert_eq!(now(&q).0, "doos");

    // The Launcher of an app has its areas and its workspaces, and looks as the other one until it gets a look of its own.
    let mut q = open(&w, "explorer");
    let its = ["Contents", "Preview", "Page", "Canvas", "Reading"];
    around(&q, &its);
    assert!(there(&q, "Settings").is_none());
    look(&q, "launcher-app");
    press(&mut q, "Radial-rings");
    assert_eq!((launcher::chosen(&w.core, "explorer", "type"), set("type")), (json!("rings"), json!("wings")));
    look(&q, "launcher-app-rings");
    // A folder in it, by the menu of the right mouse button.
    let p = at(&q, "Preview");
    q.right_click_at(p.x, p.y);
    rest(&mut q);
    q.over("Put into a folder");
    rest(&mut q);
    press(&mut q, "New folder");
    q.hot("Ctrl+A");
    q.write("Looking");
    q.hot("Enter");
    rest(&mut q);
    q.click_at(60.0, 700.0);
    rest(&mut q);
    look(&q, "launcher-app-folder");
    let f = launcher::folders(&w.core, "explorer");
    assert_eq!((f[0].category.as_str(), &f[0].entries), ("Looking", &vec!["explorer/preview".to_string()]));
    around(&q, &["Looking", "Others"]);
    around(&q, &its);

    // All of it is there again after a restart.
    w.core.settings.reload();
    let mut q = open(&w, "explorer");
    around(&q, &["Looking", "Others"]);
    // Edited in Menus, it is a file like any other.
    press(&mut q, "Edit in Menus");
    until(&mut q, "the menu in Menus", |q| now(q).0 == "menus" || q.shell.window(q.win).is_some_and(|w| w.now().inner.values().any(|i| i.now().app == "menus")));
    look(&q, "launcher-edit");
    let file = w.core.menus.get("Launcher of Explorer").expect("its file");
    assert_eq!(file.doc.r#type, Some(MenuType::Rings));
    let mut doc = (*file.doc).clone();
    doc.turn = Some(90.0);
    w.core.menus.save(&w.core, "Launcher of Explorer", &doc).unwrap();
    let mut q = open(&w, "explorer");
    assert_eq!(menu("explorer").turn, Some(90.0));
    look(&q, "launcher-own");
    // Its folders are in the file now.
    let (from, to) = (at(&q, "Canvas"), at(&q, "Looking"));
    q.drag((from.x, from.y), (to.x, to.y));
    rest(&mut q);
    assert_eq!(launcher::auto_in(&menu("explorer")).unwrap().categories[0].entries, ["explorer/preview", "idex/canvas"]);

    // A workspace of the app takes the place of its Launcher.
    let p = at(&q, "Reading");
    q.click_at(p.x, p.y);
    rest(&mut q);
    let l: Vec<String> = q.shell.window(q.win).unwrap().now().inner.values().map(|i| i.now().kind.clone()).collect();
    assert_eq!(l.len(), 2, "{l:?}");
}
