//! A main folder with made-up things in it. Its clock stands still at [`NOW`], so that everything looks the same on any
//! day and on any computer.

use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};
use umodo_core::sys::Nothing;
use umodo_core::{Core, Home};

mod body;
mod draw;
mod life;
mod mindoos;
mod studio;

include!(concat!(env!("OUT_DIR"), "/shipped.rs"));

/// The moment at which everything stands still: a Wednesday afternoon.
pub const NOW: &str = "2026-11-18T14:30:00Z";

const MINUTE: i64 = 60_000_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Numbers that look like chance, and are the same every time.
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Chance {
        Chance(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// From 0 to 1.
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    pub fn whole(&mut self, a: i64, b: i64) -> i64 {
        a + (self.next() * (b - a + 1) as f64) as i64
    }
    pub fn of<'a, T>(&mut self, l: &'a [T]) -> &'a T {
        &l[(self.next() * l.len() as f64) as usize % l.len()]
    }
}

/// Fills `folder`. What is there already with the same name is replaced.
pub fn make(folder: &Path) -> Result<(), String> {
    // It has the same name on any computer.
    let name = folder.join("umodo.json");
    if !name.exists() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        std::fs::write(&name, json!({"umodo": "main/1", "device": life::DEVICE, "core": umodo_core::home::VERSION, "keep": 3}).to_string()).map_err(|e| e.to_string())?;
    }
    let home = Home::open(folder)?;
    for (name, data) in FILES {
        let to = folder.join(name);
        std::fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&to, data).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    let now = umodo_formats::time::Now::fixed(NOW).at;
    runs(&home, now)?;
    studio::make(&folder.join("studio"), now)?;
    draw::make(&home.drawdoos(), now)?;
    mindoos::make(&home.recodoos(), now)?;
    let done = life::items(&home.stuff().join("umodex"), now)?;
    life::tracks(&home.stuff().join("tracks"), now, done)?;
    // What the core writes down is from this moment too.
    umodo_formats::time::pretend(Some(now));
    let core = Core::open(home, std::sync::Arc::new(Nothing), vec![]);
    core.settings.set("umodo", "stands-at", Some(json!(NOW)))?;
    for name in ["hotkeys-on", "start-with-system", "in-programs"] {
        core.settings.set("umodo", name, Some(json!(false)))?;
    }
    core.settings.set("umodo", "clipboard-history", Some(json!(false)))?;
    core.settings.set("umodo", "updates", Some(json!(false)))?;
    for (app, name, v) in life::settings() {
        core.settings.set(app, name, Some(v))?;
    }
    for b in ["blender", "excel", "obsidian", "photoshop"] {
        core.get_package("bridge", b)?;
    }
    core.settings.set("explorer", "folders", Some(json!("{umodo}/studio")))?;
    let until = Instant::now() + Duration::from_secs(20);
    let index = loop {
        match core.index() {
            Some(i) => break i,
            None if Instant::now() > until => return Err(format!("the files can't be read: {}", core.index.trouble())),
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    index.wait(Duration::from_secs(20));
    drop(index);
    for s in studio::SAID {
        let p = [folder.join("studio").join(s.path).to_string_lossy().replace('\\', "/")];
        if s.stars > 0 {
            core.say_about(&p, "rating", Some(json!(s.stars)))?;
        }
        if !s.tags.is_empty() {
            core.say_about(&p, "tag", Some(json!(s.tags)))?;
        }
    }
    core.index.close();
    umodo_formats::time::pretend(None);
    umodo_formats::time::stand_still(None);
    for d in ["studio", "your-stuff"] {
        studio::age(&folder.join(d), now)?;
    }
    Ok(())
}

/// What ran in the last weeks.
fn runs(h: &Home, now: i64) -> Result<(), String> {
    let mut c = Chance::new(7);
    let mut l: Vec<(i64, Value)> = vec![];
    let mut add = |at: i64, what: &str, kind: &str, took: f64, wrong: &str, say: &str| l.push((at, json!({"what": what, "kind": kind, "at": at, "took": (took * 1e6) as i64, "ok": wrong.is_empty(), "say": if wrong.is_empty() { say } else { wrong }})));
    let midnight = now - now.rem_euclid(DAY);
    for d in 0..21 {
        let day = midnight - d * DAY;
        let past = |t: i64| t < now - MINUTE;
        // 2026-11-18 is a Wednesday.
        let week = (3 - d).rem_euclid(7);
        let work = (1..=5).contains(&week);
        if past(day + 22 * HOUR + 30 * MINUTE) {
            add(day + 22 * HOUR + 30 * MINUTE, "Lights out", "trigger", c.between(0.02, 0.09), "", if work || week == 0 { "If tomorrow is a working day" } else { "" });
        }
        if work {
            for k in 0..9 {
                let t = day + 9 * HOUR + k * 50 * MINUTE;
                if past(t) {
                    add(t, "Stand up", "trigger", c.between(6.1, 6.4), "", "");
                    add(t, "stand-up.ahk", "doo", c.between(6.0, 6.3), "", "");
                }
            }
            if past(day + 18 * HOUR) {
                let wrong = if d > 1 { "" } else { "ConnectionError: files.example.org doesn't answer" };
                add(day + 18 * HOUR, "Back up the book", "trigger", c.between(1.2, 4.0), wrong, "");
            }
        }
        for _ in 0..c.whole(0, 5) {
            let t = day + (c.between(8.5, 20.0) * HOUR as f64) as i64;
            if past(t) {
                add(t, "Sort downloads", "trigger", c.between(0.3, 0.7), "", *c.of(&["invoice 1184.pdf", "kiln-04.png", "harbor-mix.wav", "fern plate.png", "field-guide-proof.pdf"]));
                add(t, "sort-downloads.ps1", "doo", c.between(0.3, 0.6), "", "");
            }
        }
        for _ in 0..c.whole(1, 9) {
            let t = day + (c.between(9.0, 19.0) * HOUR as f64) as i64;
            let (what, long) = *c.of(&[("title-case.py", 0.09), ("title-case.py", 0.08), ("count-words.js", 0.06), ("palette.py", 0.1), ("timecode.py", 0.08), ("publish-title.udoos", 0.2)]);
            if past(t) {
                add(t, what, if what.ends_with("doos") { "group" } else { "doo" }, long * c.between(0.8, 1.5), "", "");
            }
        }
    }
    add(now - 37 * MINUTE, "upload.py", "doo", 0.4, "ConnectionError: files.example.org doesn't answer\nTraceback (most recent call last):\n  File \"upload.py\", line 13, in <module>\n    send(given[\"file\"], given.get(\"to\", \"files.example.org\"))\n  File \"upload.py\", line 9, in send\n    raise ConnectionError(f\"{to} doesn't answer\")\nConnectionError: files.example.org doesn't answer", "");
    l.sort_by_key(|x| x.0);
    let s: String = l.into_iter().enumerate().map(|(n, (_, mut v))| {
        v["id"] = json!(n + 1);
        v.to_string() + "\n"
    }).collect();
    std::fs::write(h.local("logs").join("runs.jsonl"), s).map_err(|e| e.to_string())?;
    let mut c = Chance::new(11);
    let keys = [("hotkey/Mine/title", 214), ("hotkey/Mine/publish", 31), ("hotkey/Mine/count", 58), ("hotkey/Mine/date", 122), ("hotkey/Mine/files-menu", 340), ("hotkey/Mine/downloads", 96), ("hotkey/Mine/swipe", 410), ("hotkey/Mine/blender-grab", 1280), ("hotkey/Mine/blender-stack", 77), ("hotkey/Mine/close", 603), ("hotkey/umodo/umodo-menu", 288), ("hotkey/umodo/palette", 175), ("hotkey/umodo/clipboard", 92)];
    let m: serde_json::Map<String, Value> = keys.iter().map(|(k, n)| (k.to_string(), json!([n, now - c.whole(1, 60 * 24 * 6) * MINUTE]))).collect();
    std::fs::write(h.local("logs").join("counts.json"), Value::Object(m).to_string()).map_err(|e| e.to_string())
}
