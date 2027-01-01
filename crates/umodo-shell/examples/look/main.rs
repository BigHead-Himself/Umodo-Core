//! Pictures of windows: `cargo run -p umodo-shell --example look -- <folder>`

mod demo;

use std::sync::Arc;
use umodo_host::{Hello, NoServices};
use umodo_shell::quiet::Quiet;
use umodo_shell::{NoDesk, Shell};

fn put(s: &mut Shell) {
    s.add(Arc::new(NoServices), || Box::new(demo::Launcher::default()));
    s.add(Arc::new(NoServices), || Box::new(demo::Trees::default()));
    s.add(Arc::new(NoServices), || Box::new(demo::Idex));
}

fn main() {
    let to = std::env::args().nth(1).expect("a folder for the pictures");
    std::fs::create_dir_all(&to).unwrap();
    let mut q = Quiet::new(1100.0, 700.0, Hello::default(), Arc::new(NoDesk));
    put(&mut q.shell);
    let since = std::time::Instant::now();
    let mut n = 0;
    let mut save = |q: &Quiet, name: &str| {
        n += 1;
        q.save(&format!("{to}/{n:02} {name}.png"));
        println!("{:>6} ms  {name}", since.elapsed().as_millis());
    };
    let which = std::env::args().nth(2).unwrap_or_default();
    q.shell.open_window("trees");
    q.settle();
    if which.is_empty() || which == "a" {
        q.click("Beech");
        q.hot("Ctrl+Shift+P");
        q.write("tab");
        save(&q, "palette, searched");
        q.hot("Escape");
        // It is a window of its own.
        let main = q.win;
        q.hot("Esc+Alt");
        q.newest(940.0, 700.0);
        save(&q, "cheat sheet");
        q.hot("Escape");
        q.win = main;
        q.size(1100.0, 700.0);
        q.hot("Ctrl+N");
        save(&q, "another app tab");
        q.click("Trees");
        q.hot("Ctrl+W");
        save(&q, "one is left");
        q.click_at(400.0, 60.0);
    }
    if which.is_empty() || which == "b" {
        q.at(500.0, 300.0);
        q.tap_shift();
        save(&q, "tiling mode");
        q.at(1090.0, 372.0);
        save(&q, "over the bullet of the right edge");
        q.click_at(1090.0, 372.0);
        save(&q, "an area was added");
        q.tap_shift();
        q.click("Picture");
        save(&q, "a picture beside it");
        q.right_click_at(650.0, 300.0);
        save(&q, "menu of an edge");
    }
}
