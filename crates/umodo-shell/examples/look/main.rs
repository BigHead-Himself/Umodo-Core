//! Pictures of windows: `cargo run -p umodo-shell --example look -- <folder>`

mod demo;

use std::sync::Arc;
use umodo_sdk::{Hello, NoServices};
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
    q.shell.open_window("trees");
    q.settle();
    save(&q, "areas of an app");
    q.click("Explore");
    save(&q, "an area with panels");
    q.over("Beech");
    save(&q, "tooltip");
    q.click("Beech");
    q.hot("Ctrl+Shift+P");
    save(&q, "palette");
    q.write("tab");
    save(&q, "palette, searched");
    q.hot("Esc");
    q.hot("Esc+Alt");
    save(&q, "cheat sheet");
    q.hot("Esc");
    q.hot("Ctrl+G");
    save(&q, "toast");
    q.hot("`+N");
    save(&q, "another tab");
}
