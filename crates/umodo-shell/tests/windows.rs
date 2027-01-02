//! Windows as they are used: with clicks, drags and hotkeys, on apps that only exist for this.

#[path = "../examples/look/demo.rs"]
mod demo;

use serde_json::{Value, json};
use std::sync::Arc;
use umodo_host::{Edge, Hello, How, NoServices};
use umodo_shell::{Ask, NoDesk};
use umodo_shell::model::{Full, State};
use umodo_shell::quiet::Quiet;

fn open(app: &str) -> Quiet {
    with(Arc::new(NoDesk), app)
}

fn with(desk: Arc<dyn umodo_shell::shell::Desk>, app: &str) -> Quiet {
    let mut q = Quiet::new(1100.0, 700.0, Hello::default(), desk);
    q.shell.add(Arc::new(NoServices), || Box::new(demo::Launcher::default()));
    q.shell.add(Arc::new(NoServices), || Box::new(demo::Trees::default()));
    q.shell.add(Arc::new(NoServices), || Box::new(demo::Idex));
    q.shell.open_window(app);
    q.settle();
    q
}

/// What the areas of the workspace show: their apps, and what is in them.
fn areas(q: &Quiet) -> Vec<String> {
    let k = q.shell.window(q.win).unwrap().now();
    let placed = k.surface.place();
    let mut all: Vec<_> = placed.slots.clone();
    all.sort_by(|a, b| (a.1.x, a.1.y).partial_cmp(&(b.1.x, b.1.y)).unwrap());
    all.iter().map(|(s, _)| k.inner[s].tabs.iter().enumerate().map(|(n, t)| format!("{}{}/{}", if n == k.inner[s].active { "*" } else { "" }, t.app, t.kind)).collect::<Vec<_>>().join(" ")).collect()
}

#[test]
fn app_tabs() {
    let mut q = open("trees");
    assert_eq!(areas(&q), ["*trees/explore"]);
    q.at(500.0, 400.0).hot("Ctrl+N");
    assert_eq!(areas(&q), ["*launcher/main"]);
    assert_eq!(q.shell.window(q.win).unwrap().now().apps.values().next().unwrap().tabs.len(), 2);
    // Its tab is in the bar that is there now.
    let bar = q.shell.live[&q.win].geo.groups[0].bar.clone().unwrap();
    let c = bar.tabs[0].1.center();
    q.click_at(c.x, c.y);
    assert_eq!(areas(&q), ["*trees/explore"]);
    assert!(q.says("Beech"));
    q.hot("Ctrl+W");
    assert_eq!(areas(&q), ["*launcher/main"]);
    assert!(!q.says("Beech"), "what an app has drawn goes with its tab");
    q.hot("Ctrl+Shift+T");
    assert_eq!(areas(&q), ["*trees/explore"]);
    // The X of a tab that isn't in front is there as long as the pointer rests on it.
    let r = q.shell.live[&q.win].geo.groups[0].bar.clone().unwrap().tabs[0].1;
    q.at(r.max.x - 9.0, r.center().y);
    for _ in 0..3 {
        q.frame();
    }
    q.click_at(r.max.x - 9.0, r.center().y);
    assert_eq!(q.shell.window(q.win).unwrap().now().apps.values().next().unwrap().tabs.len(), 1);
    assert_eq!(areas(&q), ["*trees/explore"]);
    // Also while something is written in it.
    q.hot("Ctrl+N").click("Find an app").write("two words");
    assert!(q.says("two words"));
    q.hot("Ctrl+W");
    assert_eq!(areas(&q), ["*trees/explore"]);
}

/// Takes files, at its left half only.
#[derive(Default)]
struct Basket(Vec<String>);

impl umodo_host::App for Basket {
    fn manifest(&self) -> umodo_host::Manifest {
        umodo_host::Manifest { areas: vec![umodo_host::AreaKind::new("main", "Basket", "box", "")], start: "main".into(), ..umodo_host::Manifest::new("basket", "Basket", "box", 90.0, "") }
    }
    fn view(&mut self, ui: &mut egui::Ui, cx: &mut umodo_host::Cx, _: &umodo_host::View) {
        use umodo_host::Carry;
        let size = egui::vec2(ui.available_width() / 2.0, 300.0);
        let (_, r) = ui.allocate_exact_size(size, egui::Sense::hover());
        let over = cx.over(&r, &["files"]).map(|l| l.text.clone());
        self.0.extend(cx.dropped(&r, &["files"]).into_iter().flat_map(|l| l.items));
        ui.label(format!("over: {over:?}"));
        ui.label(format!("has: {}", self.0.join(", ")));
    }
}

#[test]
fn files_from_other_programs() {
    let mut q = Quiet::new(1100.0, 700.0, Hello::default(), Arc::new(NoDesk));
    q.shell.add(Arc::new(NoServices), || Box::new(Basket::default()));
    q.shell.open_window("basket");
    q.settle();
    let r = q.shell.live[&q.win].geo.inner[0].main;
    let files = || vec!["C:/Pictures/Beech.png".to_string(), "C:/Pictures/Oak.png".to_string()];
    let carried = |q: &mut Quiet, x: f32, let_go: bool| {
        q.stage.mouse(x, r.min.y + 60.0);
        q.shell.files(q.win, files(), let_go);
        q.drawn();
    };
    carried(&mut q, r.min.x + 50.0, false);
    assert!(q.says("over: Some(\"Beech.png\")") && q.says("has: "), "{:?}", q.stage.texts);
    // They leave the window again.
    q.shell.files(q.win, vec![], false);
    q.settle();
    assert!(q.says("over: None"));
    // Let go where nothing takes them, and where something does.
    carried(&mut q, r.max.x - 50.0, true);
    q.settle();
    assert!(!q.says("Beech"));
    carried(&mut q, r.min.x + 50.0, false);
    carried(&mut q, r.min.x + 50.0, true);
    q.shell.files(q.win, vec![], false);
    q.settle();
    assert!(q.says("has: C:/Pictures/Beech.png, C:/Pictures/Oak.png") && q.says("over: None"), "{:?}", q.stage.texts);
    assert!(q.shell.carry.is_none());
}

#[test]
fn an_app_is_quit_wherever_it_is() {
    let mut q = open("trees");
    q.at(500.0, 400.0).hot("Ctrl+N");
    q.shell.quit_app("trees");
    q.settle();
    assert_eq!(areas(&q), ["*launcher/main"]);
    assert_eq!(q.shell.window(q.win).unwrap().now().apps.values().next().unwrap().tabs.len(), 1);
    q.shell.open_or_focus("trees", "", "");
    q.settle();
    assert!(q.says("Beech"), "it starts again");
}

#[test]
fn tiling() {
    let mut q = open("trees");
    q.at(500.0, 300.0).tap_shift();
    let bullets = |q: &Quiet| {
        let k = q.shell.window(q.win).unwrap().now();
        let g = &q.shell.live[&q.win].geo;
        k.hand.shows(&k.surface, &g.placed, 1.0).into_iter().filter_map(|h| match h.grip {
            tmec::Grip::Bullet { of, side } => Some((of, side, egui::pos2(g.work.min.x + h.rect.x + h.rect.w / 2.0, g.work.min.y + h.rect.y + h.rect.h / 2.0))),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let all = bullets(&q);
    assert_eq!(all.len(), 8, "{all:?}");
    // An inner area at the right of this one, and tiling mode ends.
    let at = all.iter().find(|b| matches!(b.0, tmec::Target::Slot(_)) && b.1 == tmec::Edge::Right).unwrap().2;
    q.click_at(at.x, at.y);
    assert_eq!(areas(&q), ["*trees/explore", "*trees/"]);
    assert!(!q.shell.window(q.win).unwrap().now().hand.bullets);
    assert!(q.says("Areas of Trees"));
    q.click("Picture");
    assert_eq!(areas(&q), ["*trees/explore", "*trees/picture"]);
    // The line between them sizes both.
    let was = q.shell.live[&q.win].geo.inner.clone();
    let (a, b) = (was[0].rect, was[1].rect);
    let y = a.center().y;
    q.drag(((a.max.x + b.min.x) / 2.0, y), (a.max.x + 101.0, y));
    let now = &q.shell.live[&q.win].geo.inner;
    assert!((now[0].rect.width() - a.width() - 100.0).abs() < 3.0, "{} {}", now[0].rect.width(), a.width());
    // An app area at the left, and back.
    q.at(300.0, 300.0).tap_shift();
    let at = bullets(&q).iter().find(|b| matches!(b.0, tmec::Target::Group(_)) && b.1 == tmec::Edge::Left).unwrap().2;
    q.click_at(at.x, at.y);
    assert_eq!(areas(&q), ["*launcher/main", "*trees/explore", "*trees/picture"]);
    q.hot("Ctrl+Alt+Z");
    assert_eq!(areas(&q), ["*trees/explore", "*trees/picture"]);
}

#[test]
fn only_a_tap_on_shift_alone_is_one() {
    use egui::{Key, Modifiers};
    let mut q = open("trees");
    q.at(500.0, 300.0);
    let on = |q: &Quiet| q.shell.window(q.win).unwrap().now().hand.bullets;
    q.tap_shift();
    assert!(on(&q));
    q.tap_shift();
    assert!(!on(&q));
    // With Ctrl, which changes the layout of the keyboard for some.
    for m in [Modifiers::CTRL, Modifiers::CTRL | Modifiers::SHIFT, Modifiers::CTRL, Modifiers::NONE] {
        q.stage.hold(m);
        q.frame();
    }
    assert!(!on(&q));
    // With the system's key, which takes a picture of the screen with S.
    q.stage.key(Key::SuperLeft, true);
    q.tap_shift();
    assert!(!on(&q));
    q.stage.key(Key::SuperLeft, false);
    q.tap_shift();
    assert!(on(&q));
}

#[test]
fn panels() {
    let mut q = open("trees");
    q.at(600.0, 400.0);
    assert!(q.says("Highest, in meters"));
    q.hot("`+A");
    assert!(!q.says("Highest, in meters"), "the left panel is closed");
    q.hot("`+A");
    assert!(q.says("Highest, in meters"));
    // A click on its header folds a section, and with Alt it goes away, except for its button.
    q.click("Filters");
    assert!(!q.says("Highest, in meters") && q.says("Filters"));
    q.click("Filters");
    q.stage.hold(egui::Modifiers::ALT);
    q.click("Filters");
    q.stage.hold(egui::Modifiers::NONE);
    q.settle();
    let state = |q: &Quiet, name: &str| {
        let k = q.shell.window(q.win).unwrap().now();
        k.inner.values().next().unwrap().now().panels.side(Edge::Left).divisions[0].sections.iter().find(|s| s.name == name).unwrap().state
    };
    assert_eq!(state(&q, "filters"), State::Inactive);
    assert!(!q.says("Highest, in meters"));
    // All panels, and back.
    q.at(600.0, 400.0).hot("`+Tab");
    assert!(!q.says("forest") && !q.says("Search"));
    q.hot("`+Tab");
    assert!(q.says("forest"));
    // Its handle drags it.
    let h = q.shell.live[&q.win].geo.inner[0].sides.iter().find(|s| s.edge == Edge::Left).unwrap().handle.unwrap().center();
    q.drag((h.x, h.y), (h.x + 60.0, h.y));
    let w = q.shell.live[&q.win].geo.inner[0].sides.iter().find(|s| s.edge == Edge::Left).unwrap().rect.width();
    assert!((w - 250.0).abs() < 2.0, "{w}");
}

/// Only the icon beside the clock is there. The core gives these commands to the shell, so the shell mustn't give them back.
#[test]
fn commands_without_a_window() {
    struct Core(std::sync::atomic::AtomicUsize);
    impl umodo_shell::shell::Desk for Core {
        fn run(&self, _: &str, _: &Value, _: Option<umodo_host::Area>) -> Result<Value, String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(Value::Null)
        }
    }
    let core = Arc::new(Core(Default::default()));
    let mut q = with(core.clone(), "trees");
    let mut alone = |command: &str| {
        q.shell.windows.iter().map(|w| w.id).collect::<Vec<_>>().into_iter().for_each(|w| q.shell.close_window(w));
        q.shell.asks.clear();
        q.shell.run("umodo", command, Default::default(), None);
        (q.shell.windows.len(), q.shell.asks.contains(&Ask::End))
    };
    assert_eq!(alone("quit"), (0, true));
    assert_eq!(alone("new-window"), (1, false));
    assert_eq!(alone("palette"), (1, false));
    q.win = q.shell.front;
    q.settle();
    assert!(q.says("What do you want to do?"), "in the window that was opened for it");
    assert_eq!(core.0.load(std::sync::atomic::Ordering::Relaxed), 0, "nothing went back to the core");
}

#[test]
fn palette_and_hotkeys() {
    let mut q = open("trees");
    q.at(600.0, 500.0).hot("Ctrl+Shift+P").write("water").hot("Enter");
    assert!(q.says("All trees have water"));
    assert!(!q.says("What do you want to do?"));
    q.hot("N");
    assert!(q.says("Planted an oak") && q.says("Undo"));
    // A hotkey that only holds over an item.
    q.hot("X");
    assert!(!q.says("Cut down") || q.stage.texts.iter().filter(|t| t.0 == "Cut down").count() < 2);
    q.over("Rowan").hot("X");
    assert!(q.stage.texts.iter().filter(|t| t.0 == "Cut down").count() >= 2, "one in the bar of tips, one in the toast");
    // While something is written, letters are letters.
    q.click("Search").write("n");
    assert!(q.says("n"));
}

#[test]
fn tooltips_are_quick() {
    let mut q = open("trees");
    q.at(700.0, 500.0);
    let c = q.need("Yew").center();
    q.stage.mouse(c.x, c.y);
    let since = q.stage.time;
    for _ in 0..12 {
        q.frame();
        if q.stage.texts.iter().any(|t| t.0.contains("Taxus baccata")) {
            break;
        }
    }
    assert!(q.stage.time - since < 0.1, "{}", q.stage.time - since);
}

#[test]
fn tabs_are_dragged() {
    let mut q = open("trees");
    q.at(500.0, 400.0);
    let slot = *q.shell.window(q.win).unwrap().now().inner.keys().next().unwrap();
    q.shell.new_inner_tab(q.win, slot);
    q.settle();
    assert_eq!(areas(&q), ["trees/explore *trees/"]);
    let bar = |q: &Quiet, n: usize| q.shell.live[&q.win].geo.inner[n].bar.clone().unwrap();
    // Onto the lower half of the area: it is divided.
    let from = bar(&q, 0).tabs[1].1.center();
    q.drag((from.x, from.y), (640.0, 560.0));
    let k = q.shell.window(q.win).unwrap().now();
    assert_eq!(k.inner.len(), 2);
    assert_eq!(areas(&q), ["*trees/explore", "*trees/"]);
}

#[test]
fn full_and_flying() {
    let mut q = open("trees");
    q.at(600.0, 400.0).hot("Ctrl+F11");
    assert!(matches!(q.shell.window(q.win).unwrap().now().full, Some(Full::Inner(_))));
    q.hot("Ctrl+F11");
    assert!(q.shell.window(q.win).unwrap().now().full.is_none());
    let slot = *q.shell.window(q.win).unwrap().now().inner.keys().next().unwrap();
    q.shell.fly(q.win, slot);
    q.settle();
    assert_eq!(q.shell.windows.len(), 2);
    let w = q.shell.windows.iter().find(|w| w.popup).unwrap();
    assert_eq!(w.now().inner.values().next().unwrap().now().kind, "explore");
}

#[test]
fn kept_and_read() {
    let mut q = open("trees");
    q.click("Beech");
    let slot = *q.shell.window(q.win).unwrap().now().inner.keys().next().unwrap();
    q.shell.new_inner_tab(q.win, slot);
    q.settle();
    let work = q.shell.window(q.win).unwrap().now().clone();
    let all: std::collections::BTreeMap<String, umodo_host::Manifest> = q.shell.apps.known.iter().map(|(n, k)| (n.clone(), k.manifest.clone())).collect();
    let known = |n: &str| all.get(n).cloned();
    let a = umodo_shell::model::write(&work, &known);
    let text = serde_json::to_string(&a).unwrap();
    let back = serde_json::from_str(&text).unwrap();
    let again = q.shell.make(|m| m.read(&back));
    assert_eq!(serde_json::to_string(&umodo_shell::model::write(&again, &known)).unwrap(), text);
}

/// Umodo itself has a newer version, and the app an older one.
struct Two(std::sync::Mutex<Vec<String>>);

impl umodo_shell::shell::Desk for Two {
    fn versions(&self, app: &str) -> umodo_shell::shell::Versions {
        let v = |now: &str| umodo_shell::shell::Versions { now: now.into(), all: vec!["0.1.0".into(), "0.1.1-test.1".into()] };
        match app { "" => v("0.1.0"), "trees" => v("0.1.1-test.1"), _ => Default::default() }
    }
    fn switch(&self, app: &str, version: &str) {
        self.0.lock().unwrap().push(format!("{app}:{version}"));
    }
}

#[test]
fn versions_have_buttons() {
    let desk = Arc::new(Two(Default::default()));
    let mut q = with(desk.clone(), "trees");
    let (newer, older) = ("\u{e07b}", "\u{e1f5}");
    let r = q.need(newer);
    // Right of the workspaces, and of the button for a new one.
    let plus = q.stage.texts.iter().filter(|t| t.0 == "\u{e13d}" && (t.1.center().y - r.center().y).abs() < 4.0).map(|t| t.1.max.x).fold(0.0, f32::max);
    assert!(plus > 0.0 && r.min.x > plus, "{plus} {r:?}");
    q.click(newer);
    assert_eq!(*desk.0.lock().unwrap(), [":0.1.1-test.1"]);
    // Right of the saved workspaces of the app.
    let (saved, r) = (q.stage.texts.iter().filter(|t| t.0 == "\u{e060}").map(|t| t.1).find(|b| (b.center().y - q.need(older).center().y).abs() < 4.0).unwrap(), q.need(older));
    assert!(r.min.x > saved.max.x && r.min.x - saved.max.x < 20.0, "{saved:?} {r:?}");
    q.click(older).click("0.1.0");
    assert_eq!(*desk.0.lock().unwrap(), [":0.1.1-test.1", "trees:0.1.0"]);
    q.right_click(newer);
    assert!(q.says("Always open the newest versions"));
}

/// A package has a button at the top of the windows.
struct Adds(std::sync::Mutex<Vec<Value>>);

impl umodo_shell::shell::Desk for Adds {
    fn added(&self, to: &str) -> Vec<umodo_shell::shell::Added> {
        let one = umodo_shell::shell::Added { id: "tidy/0".into(), icon: "hash".into(), title: "Tidy up".into(), about: "Puts all tabs in order".into(), does: json!("tidy:up") };
        if to == umodo_shell::shell::BESIDE_SAVED { vec![one] } else { vec![] }
    }
    fn run(&self, what: &str, args: &Value, _: Option<umodo_host::Area>) -> Result<Value, String> {
        self.0.lock().unwrap().push(json!([what, args]));
        Err("Nothing to tidy".into())
    }
}

#[test]
fn packages_add_buttons() {
    let desk = Arc::new(Adds(Default::default()));
    let mut q = with(desk.clone(), "trees");
    let (saved, hash) = ("\u{e060}", "\u{e0ef}");
    // Right of the saved workspaces of the window, and left of the button for a new window.
    let top = |q: &Quiet, icon: &str| q.stage.texts.iter().filter(|t| t.0 == icon).map(|t| t.1).min_by(|a, b| a.min.y.total_cmp(&b.min.y)).unwrap();
    let (left, r, right) = (top(&q, saved), top(&q, hash), top(&q, "\u{e3fd}"));
    assert!(left.max.x < r.min.x && r.min.x - left.max.x < 20.0 && r.max.x < right.min.x && (r.center().y - left.center().y).abs() < 2.0, "{left:?} {r:?} {right:?}");
    q.click_at(r.center().x, r.center().y);
    assert_eq!(*desk.0.lock().unwrap(), [json!(["does", {"does": "tidy:up"}])]);
    q.need("Nothing to tidy");
    // In a narrow window, it is behind the logo with the others.
    let mut q = Quiet::new(420.0, 700.0, Hello::default(), desk.clone());
    q.shell.add(Arc::new(NoServices), || Box::new(demo::Trees::default()));
    q.shell.open_window("trees");
    q.settle();
    q.click_at(18.0, 14.0);
    q.click("Tidy up");
    assert_eq!(desk.0.lock().unwrap().len(), 2);
}

#[test]
fn a_pop_up_goes_with_the_window_that_it_was_opened_from() {
    let mut q = open("trees");
    let main = q.win;
    let pop = |q: &mut Quiet, app: &str, kind: &str, state| {
        q.shell.open(app, kind, How::PopUp, None, state);
        q.shell.windows.last().unwrap().id
    };
    let flying = pop(&mut q, "trees", "picture", json!({"at": "mouse"}));
    q.shell.front = flying;
    let over = pop(&mut q, "launcher", "main", Value::Null);
    q.shell.front = main;
    let other = pop(&mut q, "launcher", "main", Value::Null);
    let s = &mut q.shell;
    assert_eq!([main, flying, over, other].map(|w| s.belongs_to(w)), [None, None, Some(flying), Some(main)]);
    // It is above that window, whether that one is pinned or not.
    assert_eq!([main, flying, over, other].map(|w| s.on_top(w)), [false, true, true, false]);
    s.window_mut(flying).unwrap().top = false;
    assert!(!s.on_top(flying) && !s.on_top(over));
    s.window_mut(over).unwrap().top = true;
    assert!(!s.on_top(flying) && s.on_top(over));
    // Recordings show an app's pop-ups, and what was opened from them, or none of these.
    assert!([main, flying, over, other].iter().all(|w| s.recorded(*w)));
    s.in_recordings.insert("trees".into(), false);
    assert_eq!([main, flying, over, other].map(|w| s.recorded(w)), [true, false, false, true]);
    assert_eq!(s.popups_of("trees"), [flying, over]);
    // Without that window it goes on, with a main one.
    s.close_window(flying);
    assert_eq!((s.belongs_to(over), s.recorded(over)), (Some(main), false));
    s.in_recordings.insert("trees".into(), true);
    assert!(s.recorded(over));
}

#[test]
fn a_long_title_ends_before_the_buttons() {
    let mut q = open("trees");
    q.shell.open("trees", "explore", How::PopUp, None, Value::Null);
    q.win = q.shell.windows.last().unwrap().id;
    q.size(220.0, 300.0);
    q.settle();
    let r = q.need("Expl");
    assert!(r.min.x < 60.0 && r.max.x <= 220.0 - 58.0, "{r:?}");
    q.size(130.0, 300.0);
    q.settle();
    if let Some(r) = q.stage.find("Ex") {
        assert!(r.max.x <= 130.0 - 58.0, "{r:?}");
    }
}
