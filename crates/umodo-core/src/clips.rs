//! The clipboard's history: what was copied, with the program it came from.

use crate::home::Home;
use crate::sys::Clip;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    /// Microseconds.
    pub at: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PathBuf>,
    /// A PNG beside the history.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

impl Entry {
    pub fn kind(&self) -> &'static str {
        if !self.picture.is_empty() {
            "picture"
        } else if !self.files.is_empty() {
            "files"
        } else if self.text.starts_with("https://") || self.text.starts_with("http://") {
            "link"
        } else if metalcore::theme::parse(self.text.trim()).is_some() && self.text.trim().starts_with('#') {
            "color"
        } else {
            "text"
        }
    }
    pub fn title(&self) -> String {
        match self.kind() {
            "picture" => "Picture".into(),
            "files" => match self.files.as_slice() {
                [f] => f.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                l => format!("{} files", l.len()),
            },
            _ => self.text.trim().lines().next().unwrap_or("").chars().take(120).collect(),
        }
    }
}

#[derive(Default)]
pub struct Clips {
    folder: PathBuf,
    pub all: RwLock<Vec<Entry>>,
    pub most: AtomicUsize,
    rest: AtomicUsize,
    pub mark: AtomicU64,
}

impl Clips {
    pub fn open(h: &Home) -> Clips {
        let folder = h.local("cache").join("clipboard");
        let _ = std::fs::create_dir_all(&folder);
        let all = std::fs::read_to_string(folder.join("history.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        Clips { folder, all: RwLock::new(all), most: AtomicUsize::new(200), ..Default::default() }
    }

    /// The next thing that is copied isn't somebody's own doing.
    pub fn rest(&self) {
        self.rest.fetch_add(1, Ordering::Relaxed);
    }

    pub fn path(&self, e: &Entry) -> PathBuf {
        self.folder.join(&e.picture)
    }

    /// Newest first.
    pub fn add(&self, c: &Clip, from: &str, at: i64) {
        if self.rest.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_ok() || c.is_empty() || c.secret {
            return;
        }
        let mut e = Entry { id: umodo_formats::ids::short(6, |_| false), at, text: c.text.clone().unwrap_or_default(), files: c.files.clone(), from: from.into(), ..Default::default() };
        if e.text.len() > 2_000_000 {
            return;
        }
        if let Some(p) = c.picture.as_ref().filter(|_| e.text.is_empty() && e.files.is_empty()) {
            e.picture = format!("{}.png", e.id);
            if std::fs::write(self.folder.join(&e.picture), metalcore::render::png(p)).is_err() {
                return;
            }
        }
        let mut l = self.all.write().unwrap();
        if let Some(n) = l.iter().position(|o| o.picture.is_empty() && e.picture.is_empty() && o.text == e.text && o.files == e.files) {
            // Copied again: it moves up.
            let o = l.remove(n);
            e.pinned = o.pinned;
        }
        l.insert(0, e);
        let most = self.most.load(Ordering::Relaxed);
        while l.len() > most {
            let Some(n) = l.iter().rposition(|e| !e.pinned) else { break };
            let o = l.remove(n);
            self.forget(&o);
        }
        self.keep(&l);
    }

    fn forget(&self, e: &Entry) {
        if !e.picture.is_empty() {
            let _ = std::fs::remove_file(self.path(e));
        }
    }

    fn keep(&self, l: &[Entry]) {
        let s: String = l.iter().filter_map(|e| serde_json::to_string(e).ok()).map(|s| s + "\n").collect();
        let _ = std::fs::write(self.folder.join("history.jsonl"), s);
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get(&self, id: &str) -> Option<Clip> {
        let l = self.all.read().unwrap();
        let e = l.iter().find(|e| e.id == id).or_else(|| id.parse::<usize>().ok().and_then(|n| l.get(n)))?;
        let picture = (!e.picture.is_empty()).then(|| crate::pictures::read(&self.path(e))).flatten().map(std::sync::Arc::new);
        Some(Clip { text: Some(e.text.clone()).filter(|t| !t.is_empty()), files: e.files.clone(), picture, ..Default::default() })
    }

    pub fn change(&self, id: &str, f: impl FnOnce(&mut Entry)) {
        let mut l = self.all.write().unwrap();
        if let Some(e) = l.iter_mut().find(|e| e.id == id) {
            f(e);
        }
        self.keep(&l);
    }

    pub fn delete(&self, id: &str) {
        let mut l = self.all.write().unwrap();
        if let Some(n) = l.iter().position(|e| e.id == id) {
            let e = l.remove(n);
            self.forget(&e);
        }
        self.keep(&l);
    }

    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }
}
