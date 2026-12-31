//! Settings: a value for one device alone, the values that a setting had before, its line in the file, and what only works
//! after a restart.

use egui::Rect;
use serde_json::{Value, json};
use std::sync::atomic::Ordering::Relaxed;
use umodo_core::core;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/settings-{name}.png"));
    }
}

/// Where the panel of the setting begins.
const PANEL: f32 = 1124.0;

fn all(q: &Quiet, text: &str, x: std::ops::Range<f32>) -> Vec<Rect> {
    q.stage.texts.iter().filter(|t| t.0 == text && x.contains(&t.1.center().x)).map(|t| t.1).collect()
}

/// Where the panel says this, from the top.
fn panel(q: &Quiet, text: &str) -> Vec<Rect> {
    let mut l = all(q, text, PANEL..1400.0);
    l.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    l
}

fn list(q: &Quiet, text: &str) -> Vec<Rect> {
    all(q, text, 196.0..PANEL)
}

fn icon(name: &str) -> String {
    metalcore::icons::find(name).unwrap().to_string()
}

fn click(q: &mut Quiet, l: Vec<Rect>, what: &str) {
    let r = l.first().unwrap_or_else(|| panic!("nothing says {what:?}: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>())).center();
    q.click_at(r.x, r.y);
    rest(q);
}

fn set(name: &str) -> Value {
    core().settings.get("umodo", name)
}

#[test]
fn one_device_earlier_values_and_the_file() {
    let w = World::new("settings");
    let q = &mut w.window("settings", "main", json!({"app": "umodo", "name": "mode"}));
    rest(q);
    let s = &core().settings;
    look(q, "one");
    assert!(!panel(q, "Light or dark").is_empty() && !panel(q, "It was never changed").is_empty());

    // The same control as in the list, and what it was at first.
    let to = |q: &mut Quiet, what: &str| { let l = panel(q, what); click(q, l, what) };
    to(q, "Light");
    assert_eq!((set("mode"), umodo_core::services::look(core()).light), (json!("light"), true), "it works at once");
    until(q, "what it was", |q| panel(q, "at first").len() == 1);
    s.calm(true);
    assert!(!panel(q, "Default: Dark").is_empty());

    // Only on this device: all others keep what they have.
    to(q, "Only on this device");
    to(q, "System");
    assert_eq!((set("mode"), s.shared("umodo", "mode"), s.is_only_here("umodo", "mode")), (json!("system"), json!("light"), true));
    assert!(!panel(q, "All others").is_empty());
    assert_eq!(list(q, &icon("monitor")).len(), 1, "the list says that it is so only here");
    s.calm(true);
    rest(q);
    look(q, "here");

    // Another one has a value of its own too: it wrote that into the file.
    let file = s.path("umodo");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["when"].as_array_mut().unwrap().push(json!({"when": {"device": "laptop"}, "set": {"mode": "dark", "zoom": 130}}));
    std::fs::write(&file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    s.look();
    until(q, "the other device", |q| !panel(q, "laptop").is_empty());
    assert_eq!((set("mode"), set("zoom")), (json!("system"), json!(100)));

    // The seek finds everything that isn't the same everywhere.
    let find = all(q, "Light or dark", 300.0..900.0);
    click(q, find, "Light or dark");
    q.hot("Ctrl+A");
    q.hot("Delete");
    let l = all(q, "Devices", 0.0..190.0);
    click(q, l, "Devices");
    look(q, "devices");
    assert!(!list(q, "Light or dark").is_empty() && !list(q, "Size of everything").is_empty() && list(q, "Theme").is_empty());
    assert!(!list(q, "Here: System. laptop: Dark. All others: Light.").is_empty(), "{:?}", q.stage.texts);
    assert!(!list(q, "laptop: 130%. All others: 100%.").is_empty());

    // An earlier value again: Light, which was the last one before.
    let l = panel(q, &icon("undo-2"));
    assert_eq!(l.len(), 2, "Light, and Dark at first");
    click(q, l, "Take this one again");
    assert_eq!((set("mode"), s.shared("umodo", "mode"), s.is_only_here("umodo", "mode")), (json!("light"), json!("light"), true));
    let past = s.past("umodo", "mode");
    assert_eq!(past.iter().map(|w| w.value.clone()).collect::<Vec<_>>(), [Some(json!("light")), Some(json!("system")), Some(json!("light")), None]);
    assert!(past.iter().take(3).all(|w| w.by == "user" && w.t > 0));

    // The other device follows the others again.
    let l = panel(q, &icon("x")).into_iter().filter(|r| (r.center().y - panel(q, "laptop")[0].center().y).abs() < 6.0).collect();
    click(q, l, "x");
    assert!(panel(q, "laptop").is_empty() && s.elsewhere("umodo", "mode").is_empty() && !s.elsewhere("umodo", "zoom").is_empty());

    // Its line in the file.
    to(q, "mode");
    until(q, "the file", |q| q.says("\"when\"") && q.says("Open elsewhere"));
    look(q, "file");
    let n = std::fs::read_to_string(&file).unwrap().lines().position(|l| l.contains("\"mode\": \"light\"") && l.contains("when")).or_else(|| std::fs::read_to_string(&file).unwrap().lines().enumerate().filter(|l| l.1.contains("\"mode\"")).map(|l| l.0).last()).unwrap();
    assert!(q.stage.texts.iter().any(|t| t.0 == (n + 1).to_string()), "line {n}");

    // With a mistake in it, the last valid version counts, and nothing can be set until it is right.
    let good = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, good.replacen("\n  },\n  \"when\"", ",\n  \"when\"", 1)).unwrap();
    s.look();
    until(q, "the mistake", |q| q.stage.texts.iter().any(|t| t.0.starts_with("Line 11: a } is missing") && t.0.ends_with("The last valid version is in use.")));
    look(q, "mistake");
    assert_eq!(set("mode"), json!("light"));
    assert!(s.set("umodo", "mode", None).unwrap_err().contains("line 11"));
    std::fs::write(&file, &good).unwrap();
    s.look();
    assert!(s.set("umodo", "mode", None).is_ok());
    what_works_at_once_and_what_needs_a_restart(&w);
}

fn what_works_at_once_and_what_needs_a_restart(w: &World) {
    let q = &mut w.window("settings", "main", json!({"app": "umodo", "name": "newest"}));
    rest(q);
    let s = &core().settings;
    assert!(list(q, "Restart now").is_empty() && !panel(q, "Works after a restart of Umodo").is_empty());
    let l = panel(q, "Off");
    click(q, l, "Off");
    assert_eq!(set("newest"), json!(true));
    look(q, "restart");
    let l = list(q, "Restart now");
    click(q, l, "Restart now");
    until(q, "a restart", |_| core().again.load(Relaxed));
    core().again.store(false, Relaxed);

    // The size of everything, and the bar at the bottom.
    s.set("umodo", "zoom", Some(json!(125))).unwrap();
    until(q, "the size", |q| q.shell.zoom == 1.25);
    s.set("umodo", "zoom", None).unwrap();
    until(q, "the size as it was", |q| q.shell.zoom == 1.0);
    assert!(q.says("Search settings"));
    let y = q.stage.size.y - 40.0;
    let bar = |q: &Quiet| q.stage.texts.iter().filter(|t| t.1.center().y > y).cloned().collect::<Vec<_>>();
    let l = bar(q).into_iter().filter(|t| t.0 == icon("x")).map(|t| t.1).collect();
    click(q, l, "x");
    until(q, "no bar", |q| !bar(q).iter().any(|t| t.0 == "Take the last change back"));
    assert_eq!(set("tips-bar"), json!(false));
    look(q, "bar");
    let l = all(q, "Undo", 0.0..1400.0);
    click(q, l, "Undo");
    until(q, "the bar", |q| bar(q).iter().any(|t| t.0 == "Take the last change back"));
    assert!(s.own("umodo", "tips-bar").is_none());
}
