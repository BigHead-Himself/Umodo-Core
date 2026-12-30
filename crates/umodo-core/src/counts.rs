//! How often things are used: "hotkey/Umodo/launcher", "menu/Files", "app/idex".

use crate::home::Home;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct Counts {
    path: PathBuf,
    all: Mutex<BTreeMap<String, (u64, i64)>>,
    new: AtomicBool,
}

impl Counts {
    pub fn open(h: &Home) -> Counts {
        let path = h.local("logs").join("counts.json");
        let all = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Counts { path, all: Mutex::new(all), new: AtomicBool::new(false) }
    }

    /// Once more, at this moment.
    pub fn add(&self, what: &str, at: i64) {
        let mut l = self.all.lock().unwrap();
        let c = l.entry(what.into()).or_default();
        *c = (c.0 + 1, at);
        self.new.store(true, Ordering::Relaxed);
    }

    /// How often, and when last.
    pub fn of(&self, what: &str) -> (u64, i64) {
        self.all.lock().unwrap().get(what).copied().unwrap_or_default()
    }

    /// Writes it down if there is anything new.
    pub fn keep(&self) {
        if self.new.swap(false, Ordering::Relaxed) {
            let s = serde_json::to_string(&*self.all.lock().unwrap()).unwrap_or_default();
            let _ = std::fs::write(&self.path, s);
        }
    }
}
