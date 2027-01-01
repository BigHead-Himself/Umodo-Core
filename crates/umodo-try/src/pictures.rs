//! Pictures of apps, without a window: `apps <folder> [scene…]`.
//!
//! A scene is an app with an area and steps, separated by semicolons:
//! `settings/main;click=Look;over=Theme;hot=Ctrl+F;write=menu;at=300,200;size=900x600;light;state={"app":"umodo"}`.
//! Without scenes, all areas of all apps are drawn.

use egui::ColorImage;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use umodo_core::sys::{Clip, Screen, Sys, Window};
use umodo_core::{Core, Home, desk, services};
use umodo_host::{Hello, How};
use umodo_shell::quiet::Quiet;

use crate::Make;

struct Fake;

impl Sys for Fake {
    fn windows(&self) -> Vec<Window> {
        let w = |id, title: &str, path: &str| Window { id, title: title.into(), app: path.rsplit('/').next().unwrap().into(), path: path.into(), ..Default::default() };
        vec![w(1, "Trip to Lisbon - Page", "C:/Windows/explorer.exe"), w(2, "budget-2026.xlsx - Excel", "C:/Windows/System32/notepad.exe"), w(3, "untitled.blend - Blender 5.2", "C:/Windows/System32/mspaint.exe")]
    }
    fn icon(&self, path: &Path, size: u32) -> Option<ColorImage> {
        umodo_core::os::sys().icon(path, size)
    }
    fn screen(&self, _: (i32, i32)) -> Screen {
        Screen { work: [0, 0, 1920, 1040], whole: [0, 0, 1920, 1080], scale: 1.0 }
    }
    fn layout(&self, c: char) -> Option<bindcore::Code> {
        umodo_core::os::sys().layout(c)
    }
}

/// `more`: apps that aren't in the core's program.
pub fn pictures(more: Vec<Make>) {
    let mut a = std::env::args().skip(1);
    let to = PathBuf::from(a.next().expect("a folder for the pictures"));
    let mut scenes: Vec<String> = a.collect();
    std::fs::create_dir_all(&to).unwrap();
    // Nobody is startled by a sound that a picture has in it.
    mediacore::mute();
    let home = std::env::var_os("UMODO_HOME").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join(format!("umodo-apps-{}", std::process::id())));
    if std::env::var_os("UMODO_HOME").is_none() {
        umodo_demo::make(&home).unwrap();
    }
    let apps: Vec<Make> = umodo_apps::all().into_iter().chain(more).collect();
    let core = Core::open(Home::open(&home).unwrap(), Arc::new(Fake), apps.iter().map(|m| m().manifest()).collect()).share();
    // What the index knows is there from the start on, as it is a moment after Umodo has started.
    for _ in 0..1000 {
        if core.index().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    core.clips.add(&Clip::text("https://example.org/a/page"), "chrome.exe", core.now().at - 60_000_000);
    if scenes.is_empty() {
        scenes = core.apps.read().unwrap().iter().flat_map(|m| m.areas.iter().filter(|a| !a.hidden).map(|a| format!("{}/{}", m.name, a.name)).collect::<Vec<_>>()).collect();
    }
    for (n, s) in scenes.iter().enumerate() {
        let mut steps = s.split(';');
        let what = steps.next().unwrap_or("");
        let steps: Vec<(&str, &str)> = steps.map(|s| s.split_once('=').unwrap_or((s, ""))).collect();
        let get = |k: &str| steps.iter().find(|s| s.0 == k).map(|s| s.1);
        let (app, kind) = what.split_once('/').unwrap_or((what, ""));
        let _ = core.settings.set("umodo", "mode", get("light").map(|_| serde_json::json!("light")));
        let (w, h) = get("size").and_then(|s| s.split_once('x')).map_or((1280.0, 800.0), |(w, h)| (w.parse().unwrap(), h.parse().unwrap()));
        let hello = Hello { folder: home.to_string_lossy().into_owned(), own: home.join("local/apps").to_string_lossy().into_owned(), look: services::look(&core), now: core.stands_at(), ..Default::default() };
        let mut q = Quiet::new(w, h, hello, Arc::new(desk::Of(core.clone())));
        for (m, make) in core.apps.read().unwrap().iter().zip(&apps) {
            q.shell.add(Arc::new(services::For(core.clone(), m.name.clone())), *make);
        }
        let wants = q.wants.clone();
        core.listen(move |f| wants.lock().unwrap().push(f));
        let state = get("state").map_or(serde_json::Value::Null, |s| serde_json::from_str(&s.replace("{umodo}", &home.to_string_lossy().replace('\\', "/"))).expect("the state as JSON"));
        if kind.is_empty() || state.is_null() && core.app(app).is_some_and(|m| m.start == kind) {
            q.shell.open_window(app);
        } else {
            q.shell.open_window(app);
            q.frame();
            let from = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().and_then(|i| i.tabs.first().map(|t| t.area)));
            q.shell.open(app, kind, How::Here, from, state);
        }
        q.settle();
        // What is read in threads is there a little later.
        let rest = |q: &mut Quiet| for _ in 0..12 { std::thread::sleep(std::time::Duration::from_millis(12)); q.settle(); };
        rest(&mut q);
        // A step that can't be done says so, and the picture shows how far it got.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for (k, v) in &steps {
                let two = || v.split_once(',').map(|(a, b)| (a.trim().parse::<f32>().unwrap(), b.trim().parse::<f32>().unwrap())).unwrap();
                match *k {
                    "click" => drop(q.click(v)),
                    "over" => drop(q.over(v)),
                    "right" => drop(q.right_click(v)),
                    "double" => drop(q.double_click(v)),
                    "hot" => drop(q.hot(v)),
                    "write" => drop(q.write(v)),
                    "at" => { let p = two(); q.at(p.0, p.1); }
                    "click-at" => { let p = two(); q.click_at(p.0, p.1); }
                    "right-at" => { let p = two(); q.right_click_at(p.0, p.1); }
                    "drag" => { let l: Vec<f32> = v.split(',').map(|x| x.trim().parse().unwrap()).collect(); q.drag((l[0], l[1]), (l[2], l[3])); }
                    "hold" => { let l: Vec<f32> = v.split(',').map(|x| x.trim().parse().unwrap()).collect(); q.hold((l[0], l[1]), (l[2], l[3])); }
                    "shift" => drop(q.tap_shift()),
                    "run" => { let (c, w) = v.split_once(' ').unwrap_or((v, "null")); let (a, c) = c.split_once(':').unwrap_or((app, c)); q.shell.run(a, c, umodo_host::Args(serde_json::from_str(w).unwrap()), None); q.settle(); }
                    "show" => {
                        let a = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap();
                        q.shell.section(a, v, Some(true));
                        q.settle();
                    }
                    // The window that opened last, as large as said.
                    "window" => {
                        let (w, h) = v.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).unwrap();
                        q.newest(w, h);
                    }
                    "wheel" => { let l: Vec<f32> = v.split(',').map(|x| x.trim().parse().unwrap()).collect(); q.at(l[0], l[1]); q.wheel(l[2]); }
                    "wait" => { std::thread::sleep(std::time::Duration::from_millis(v.parse().unwrap())); q.settle(); }
                    "says" => println!("{s}: {} \"{v}\"", if q.says(v) { "says" } else { "doesn't say" }),
                    "file" => println!("{v}: {}", std::fs::read_to_string(home.join(v)).unwrap_or_else(|e| e.to_string())),
                    "texts" => println!("{:?}", q.stage.texts.iter().map(|t| t.0.as_str()).collect::<Vec<_>>()),
                    _ => continue,
                }
                rest(&mut q);
            }
        }));
        let name = get("name").map(str::to_string).unwrap_or_else(|| what.replace('/', "-"));
        q.save(&to.join(format!("{n:02}-{name}.png")).to_string_lossy());
        if let Some(c) = crate::clash(&q) {
            println!("{name}: {c}");
        }
    }
    if std::env::var_os("UMODO_HOME").is_none() {
        let _ = std::fs::remove_dir_all(home);
    }
}
