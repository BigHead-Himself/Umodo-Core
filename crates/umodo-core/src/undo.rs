//! The way back for files that apps change: hotkeys, menus, triggers, doos, themes.

use crate::core::Core;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Step {
    what: String,
    /// What the files were. None: there was no such file.
    files: Vec<(PathBuf, Option<Vec<u8>>)>,
    at: Instant,
}

#[derive(Default)]
pub struct Undo(Mutex<(Vec<Step>, Vec<Step>)>);

const MOST: usize = 200;

fn as_now(files: &[PathBuf]) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    files.iter().map(|p| (p.clone(), std::fs::read(p).ok())).collect()
}

impl Core {
    /// To be called before files are changed: from here, what they are now can be brought back. `what` is said then.
    pub fn step(&self, what: &str, files: &[PathBuf]) {
        let mut u = self.undo.0.lock().unwrap();
        u.1.clear();
        // Dragging a slider is one step, not a hundred.
        if let Some(l) = u.0.last_mut() && l.what == what && l.at.elapsed() < Duration::from_secs(2) && l.files.iter().map(|f| &f.0).eq(files) {
            l.at = Instant::now();
            return;
        }
        u.0.push(Step { what: what.into(), files: as_now(files), at: Instant::now() });
        if u.0.len() > MOST {
            u.0.remove(0);
        }
    }

    /// Takes the last change back, or makes it again. What it was.
    pub fn go_back(&self, forth: bool) -> Option<String> {
        let mut u = self.undo.0.lock().unwrap();
        let s = if forth { u.1.pop() } else { u.0.pop() }?;
        let now = Step { files: as_now(&s.files.iter().map(|f| f.0.clone()).collect::<Vec<_>>()), what: s.what.clone(), at: Instant::now() - Duration::from_secs(9) };
        for (p, was) in &s.files {
            let _ = match was {
                Some(b) => p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(p, b)),
                None => std::fs::remove_file(p),
            };
        }
        if forth { u.0.push(now) } else { u.1.push(now) }
        drop(u);
        self.reload();
        Some(s.what)
    }
}
