//! Tries a bridge against the program that is open: `bridge <main folder> <bridge> [seconds] [doo {json}]…`
//! The folder is made if it isn't there. With `UMODO_PUT` set, the add-on is put into the program for the time of the try.

use serde_json::{Map, Value};
use std::time::Duration;
use umodo_core::{Core, Home};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let sys = umodo_core::os::sys();
    let core = Core::open(Home::open(std::path::Path::new(&a[0])).unwrap(), sys, vec![]).share();
    core.packages.fetch(&core);
    core.get_package("bridge", &a[1]).unwrap();
    umodo_core::bridges::listen(&core).unwrap();
    let b = core.bridges.get(&a[1]).unwrap();
    println!("add-on goes to {:?}", core.bridges.places(&core, &b));
    let put = std::env::var_os("UMODO_PUT").is_some();
    if put {
        println!("put into {:?}", core.bridges.put(&core, &b));
    }
    if b.addon.is_none() {
        core.bridges.start(&b).unwrap();
    }
    let secs: f64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(3.0);
    // The program that is in front hears that it is, and says what goes on in it.
    let c = core.clone();
    std::thread::spawn(move || loop {
        c.bridges.look(&c);
        std::thread::sleep(Duration::from_millis(500));
    });
    let t = std::time::Instant::now();
    while t.elapsed().as_secs_f64() < secs && !core.bridges.is_linked(&a[1]) {
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("linked: {} after {:.1} s, {}", core.bridges.is_linked(&a[1]), t.elapsed().as_secs_f64(), core.bridges.hello(&a[1]));
    std::thread::sleep(Duration::from_millis(2500));
    for x in a.iter().skip(3) {
        let (n, w) = x.split_once(' ').unwrap_or((x, "{}"));
        let w: Map<String, Value> = serde_json::from_str(w).unwrap();
        let t = std::time::Instant::now();
        let r = core.bridges.run(&a[1], n, w);
        println!("{n}: {:.0} ms, {r:?}", t.elapsed().as_secs_f64() * 1000.0);
    }
    std::thread::sleep(Duration::from_millis(1500));
    println!("contexts {:?}", core.world.read().unwrap().said);
    println!("variables {:?}", core.world.read().unwrap().variables);
    core.bridges.end();
    if put {
        core.bridges.take(&core, &b);
    }
}
