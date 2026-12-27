//! A folder of its own for each test, and a way to wait until something is as it should be.
#![allow(dead_code)]

pub mod samples;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use umodex::ask::Ask;
use umodex::results::Row;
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
        // As the index writes it: /sdcard is only a link.
        Dir(seekore::seeker::real_folder(&umodo_formats::address::path_text(&std::path::absolute(&d).unwrap())).into())
    }

    /// Another way to the same folder, if there can be one here.
    pub fn link(&self) -> Option<String> {
        let to = self.path("");
        let base = std::env::var("LIVE_DIR").unwrap_or_default();
        if base.starts_with("/sdcard") {
            return Some(format!("{base}/{}/files", self.0.file_name()?.to_str()?));
        }
        let at = self.0.join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&to, &at).ok()?;
        #[cfg(windows)]
        std::process::Command::new("cmd").args(["/c", "mklink", "/j"]).arg(&at).arg(to.replace('/', "\\")).output().ok().filter(|o| o.status.success())?;
        Some(umodo_formats::address::path_text(&at))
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
        Setup {
            logs: self.0.join("logs"),
            device: device.into(),
            files: seekore::seeker::Setup { dir: Some(self.0.join(format!("index-{device}"))), roots: vec![self.path("")], ..Default::default() },
            umodo: None,
            inside: vec![],
        }
    }

    pub fn open(&self, device: &str) -> Umodex {
        let u = Umodex::open(self.setup(device), |_| {}).unwrap();
        assert!(u.wait(Duration::from_secs(60)));
        u
    }
}

/// Moves a file or folder. Right after something was written, a virus scanner may have it open for a moment.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> std::io::Result<()> {
    let s = Instant::now();
    loop {
        match std::fs::rename(&from, &to) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && s.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(5)),
            r => return r,
        }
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
    u.search(Ask::from(text).sort(sort).unwrap(), 0..100).rows
}

/// The names of what is found.
pub fn found(u: &Umodex, text: &str) -> Vec<String> {
    rows(u, text, "name").into_iter().map(|r| r.file.map_or(r.title, |f| f.name)).collect()
}

/// Waits until it is so, for some seconds at most.
pub fn until(what: &str, f: impl Fn() -> bool) {
    let s = Instant::now();
    while !f() {
        assert!(s.elapsed() < most(), "never came true: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits until this comes out, for some seconds at most.
pub fn until_is<T: PartialEq + std::fmt::Debug>(what: &str, want: T, f: impl Fn() -> T) {
    let s = Instant::now();
    loop {
        let got = f();
        if got == want {
            return;
        }
        assert!(s.elapsed() < most(), "{what}: {got:?}, and not {want:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn most() -> Duration {
    Duration::from_secs(if std::env::var("LIVE_DIR").is_ok() { 20 } else { 15 })
}
