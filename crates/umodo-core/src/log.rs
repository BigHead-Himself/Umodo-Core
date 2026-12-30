//! What ran, when, how long it took and what came of it.

use crate::home::Home;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const KEEP: usize = 3000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ran {
    pub id: u64,
    pub what: String,
    /// "doo", "group", "trigger".
    pub kind: String,
    /// Microseconds.
    pub at: i64,
    #[serde(default)]
    pub took: i64,
    /// None: it is still running.
    #[serde(default)]
    pub ok: Option<bool>,
    #[serde(default)]
    pub say: String,
}

#[derive(Default)]
pub struct Log {
    path: PathBuf,
    pub all: RwLock<VecDeque<Ran>>,
    n: AtomicU64,
    pub mark: AtomicU64,
}

impl Log {
    pub fn open(h: &Home) -> Log {
        let path = h.local("logs").join("runs.jsonl");
        let mut all: VecDeque<Ran> = std::fs::read_to_string(&path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        if all.len() > KEEP {
            all.drain(..all.len() - KEEP);
            let s: String = all.iter().filter_map(|r| serde_json::to_string(r).ok()).map(|s| s + "\n").collect();
            let _ = std::fs::write(&path, s);
        }
        Log { n: AtomicU64::new(all.back().map_or(0, |r| r.id) + 1), path, all: RwLock::new(all), mark: AtomicU64::new(0) }
    }

    pub fn begin(&self, what: &str, kind: &str, at: i64) -> u64 {
        let id = self.n.fetch_add(1, Ordering::Relaxed);
        self.all.write().unwrap().push_back(Ran { id, what: what.into(), kind: kind.into(), at, ..Default::default() });
        self.mark.fetch_add(1, Ordering::Relaxed);
        id
    }

    pub fn end(&self, id: u64, r: Result<(Duration, String), String>) {
        let mut l = self.all.write().unwrap();
        if l.len() > KEEP {
            l.pop_front();
        }
        if let Some(x) = l.iter_mut().rev().find(|x| x.id == id) {
            x.ok = Some(r.is_ok());
            match r {
                Ok((t, s)) => (x.took, x.say) = (t.as_micros() as i64, s),
                Err(e) => x.say = e,
            }
            if let (Ok(s), Ok(mut f)) = (serde_json::to_string(x), std::fs::OpenOptions::new().create(true).append(true).open(&self.path)) {
                let _ = writeln!(f, "{s}");
            }
        }
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn running(&self) -> usize {
        self.all.read().unwrap().iter().filter(|r| r.ok.is_none()).count()
    }

    /// How often each thing ran, and whether the last time went well.
    pub fn of(&self, what: &str) -> (usize, Option<Ran>) {
        let l = self.all.read().unwrap();
        (l.iter().filter(|r| r.what == what).count(), l.iter().rev().find(|r| r.what == what).cloned())
    }
}
