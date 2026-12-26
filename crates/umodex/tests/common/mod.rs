//! A folder of its own for each test, and a way to wait until something is as it should be.
#![allow(dead_code)]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use umodex::results::{Row, Sort};
use umodex::{Setup, Umodex};
use umodo_formats::types::info::Act;

/// `LIVE_DIR`: where to test, for other disks.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        let base = std::env::var("LIVE_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let d = base.join(format!("umodex-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("files")).unwrap();
        std::fs::create_dir_all(d.join("logs")).unwrap();
        Dir(std::path::absolute(&d).unwrap())
    }

    pub fn path(&self, p: &str) -> String {
        umodo_formats::address::path_text(&self.0.join("files").join(p)).trim_end_matches('/').to_string()
    }

    pub fn write(&self, p: &str, text: &str) -> String {
        let path = self.path(p);
        std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    pub fn setup(&self, device: &str) -> Setup {
        Setup { logs: self.0.join("logs"), device: device.into(), files: seekore::seeker::Setup { dir: Some(self.0.join(format!("index-{device}"))), roots: vec![self.path("")], ..Default::default() } }
    }

    pub fn open(&self, device: &str) -> Umodex {
        let u = Umodex::open(self.setup(device), |_| {}).unwrap();
        assert!(u.wait(Duration::from_secs(60)));
        u
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn act(v: Value) -> Act {
    let mut v = v;
    if v.get("time").is_none() {
        v["time"] = json!("");
    }
    serde_json::from_value(v).unwrap()
}

/// Says something about a file.
pub fn say(u: &Umodex, path: &str, what: Value) {
    let mut a = u.about(path).unwrap();
    let w = act(what);
    (a.r#is, a.set, a.add, a.drop, a.ties) = (w.r#is, w.set, w.add, w.drop, w.ties);
    u.say(vec![a]).unwrap();
}

pub fn rows(u: &Umodex, text: &str, sort: &str) -> Vec<Row> {
    let r = u.search(text, &Sort::read(sort));
    u.files().with(|d| r.rows(&u.state(), d, 0..100)).unwrap()
}

/// The names of what is found.
pub fn found(u: &Umodex, text: &str) -> Vec<String> {
    rows(u, text, "name").into_iter().map(|r| r.file.map_or(r.title, |f| f.name)).collect()
}

/// Waits until it is so, for some seconds at most.
pub fn until(what: &str, f: impl Fn() -> bool) {
    let s = Instant::now();
    while !f() {
        assert!(s.elapsed() < Duration::from_secs(if std::env::var("LIVE_DIR").is_ok() { 40 } else { 15 }), "never came true: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
