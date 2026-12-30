//! Apps draw with every move of the mouse: what they ask the system for in between has to be little.

use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use umodo_core::sys::{Sys, Window};
use umodo_try::World;

/// Counts how often somebody wants to know which windows there are.
#[derive(Default)]
struct Counts(AtomicUsize);

impl Sys for Counts {
    fn windows(&self) -> Vec<Window> {
        self.0.fetch_add(1, Ordering::Relaxed);
        ["Notes.exe", "paint.exe", "firefox.exe"].iter().enumerate().map(|(n, a)| Window { id: n as i64 + 1, title: format!("Window {n}"), app: a.to_string(), path: format!("C:/Programs/{a}"), ..Default::default() }).collect()
    }
    fn trash(&self, p: &Path) -> Result<(), String> {
        Err(p.display().to_string())
    }
}

/// App Navigator is made of the open windows, and the panel at the right lists contexts with the programs that are open.
#[test]
fn the_editor_of_menus_does_not_list_the_windows_in_every_frame() {
    let sys = Arc::new(Counts::default());
    let w = World::on("quick", sys.clone(), vec![]);
    let mut q = w.window("menus", "editor", json!({"menu": "App Navigator"}));
    assert!(q.says("Window 0") && q.says("Contexts"), "{:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
    let before = sys.0.load(Ordering::Relaxed);
    let start = std::time::Instant::now();
    for n in 0..100 {
        q.stage.mouse(500.0 + n as f32 * 3.0, 300.0 + n as f32);
        q.frame();
    }
    let (asked, took) = (sys.0.load(Ordering::Relaxed) - before, start.elapsed());
    // A few automenus twice a second, and the programs once.
    assert!(asked as f32 <= 4.0 + took.as_secs_f32() * 10.0, "{asked} times in 100 frames, which took {took:?}");
}
