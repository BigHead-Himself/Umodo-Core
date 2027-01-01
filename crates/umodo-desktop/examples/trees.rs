//! A window with apps that only exist to try windows: `cargo run -p umodo-desktop --example trees [shy]`

#[path = "../../umodo-shell/examples/look/demo.rs"]
mod demo;

use std::sync::Arc;
use umodo_host::{Hello, NoServices};
use umodo_shell::{NoDesk, Shell};

fn main() {
    let shy = std::env::args().any(|a| a == "shy");
    umodo_desktop::run(umodo_desktop::Options { shy, ..Default::default() }, |t| {
        if let Some(s) = std::env::var("TREES_FOR").ok().and_then(|s| s.parse().ok()) {
            let t = t.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs_f32(s));
                t.with(|s| println!("the first window was there after {:?}", s.first));
                t.quit();
            });
        }
        let mut s = Shell::new(Hello::default(), Arc::new(move || t.ring()), Arc::new(NoDesk));
        s.add(Arc::new(NoServices), || Box::new(demo::Launcher::default()));
        s.add(Arc::new(NoServices), || Box::new(demo::Trees::default()));
        s.add(Arc::new(NoServices), || Box::new(demo::Idex));
        s.open_window("trees");
        s
    })
    .unwrap();
}
