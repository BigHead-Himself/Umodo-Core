//! "Launch or Activate": the window of a program or of a folder comes to the front, or the program is started.

use crate::autos::place;
use crate::core::Core;
use crate::menus::front::plain_name;
use crate::sys::Window;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// How long a program may take until its window is there.
const WAIT: Duration = Duration::from_secs(20);

fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}

/// How many folders deeper it lies: 0 is the folder itself.
fn below(p: &Path, top: &Path) -> Option<usize> {
    p.ancestors().position(|a| same(a, top))
}

/// The first path in a text, if there is such a file or folder: `"C:\notes.txt"`, `file:///home/…`, `src/main.rs:12`.
pub fn path_in(text: &str) -> Option<PathBuf> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = line.trim_matches(['"', '\'', '`', '<', '>', ' ']);
    if line.len() > 32_000 {
        return None;
    }
    let mut p = match line.strip_prefix("file://") {
        Some(u) => decode(u.strip_prefix('/').filter(|r| r.as_bytes().get(1) == Some(&b':')).unwrap_or(u)),
        None => line.to_string(),
    };
    if cfg!(windows) {
        p = p.replace('/', "\\");
    }
    // A place in a file, or the end of a sentence.
    let mut bare = p.as_str();
    while let Some((a, n)) = bare.rsplit_once(':').filter(|x| !x.1.is_empty() && x.1.bytes().all(|b| b.is_ascii_digit())) {
        let _ = n;
        bare = a;
    }
    let short = p.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']']);
    // Windows doesn't mind a dot at the end of a name, and finds the file without it.
    [if p.ends_with('.') { short } else { p.as_str() }, bare, short].into_iter().map(PathBuf::from).find(|p| p.is_absolute() && p.exists())
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The window of this program that people used last, whose title has these words in it.
pub fn window_of(l: Vec<Window>, program: &str, title: &str) -> Option<Window> {
    let name = |p: &str| plain_name(p.rsplit(['/', '\\']).next().unwrap_or(p));
    let (want, title) = (name(program), title.to_lowercase());
    l.into_iter().find(|w| name(&w.app) == want && (title.is_empty() || w.title.to_lowercase().contains(&title)))
}

impl Core {
    pub(crate) fn launch(&self, with: &Map<String, Value>) -> Result<(), String> {
        let text = |k: &str| with.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let on = |k: &str| with.get(k).and_then(Value::as_bool).unwrap_or(false);
        let (program, title, how) = (text("program"), text("title"), text("size"));
        let copied = on("clipboard").then(|| self.sys.clip()).flatten().and_then(|c| c.files.first().cloned().or_else(|| path_in(c.text.as_deref()?)));
        if let Some(f) = copied.as_ref().filter(|f| !f.is_dir()) {
            return self.sys.show(f);
        }
        if program.is_empty() && copied.is_none() {
            return Err("It doesn't say which program".into());
        }
        let folder = copied.clone().or_else(|| Some(place(self, &program)).filter(|p| (p.is_absolute() && program.contains(['/', '\\', '~'])) && p.is_dir()));
        let inside = on("inside") && copied.is_none();
        let find = || match &folder {
            Some(f) => self.sys.folders().into_iter().filter_map(|(id, p)| Some((below(&p, f).filter(|n| *n == 0 || inside)?, id))).min().map(|x| x.1),
            None => window_of(self.sys.windows(), &program, &title).map(|w| w.id),
        };
        if let Some(id) = find() {
            return self.sys.focus(id);
        }
        match &folder {
            Some(f) => self.sys.open(&f.to_string_lossy())?,
            None => self.sys.start(&program, &text("arguments"), on("admin"))?,
        }
        let (since, mark) = (Instant::now(), self.stop.load(Ordering::Relaxed));
        while since.elapsed() < WAIT && self.stop.load(Ordering::Relaxed) == mark {
            std::thread::sleep(Duration::from_millis(100));
            if let Some(id) = find() {
                self.sys.focus(id)?;
                if !how.is_empty() && how != "keep" {
                    self.sys.arrange(id, &how)?;
                }
                return Ok(());
            }
        }
        // It runs, but nobody knows its window: a program without one, or a file that another program opens.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_in_texts() {
        let here = std::env::current_dir().unwrap().join("Cargo.toml");
        let s = here.to_string_lossy().into_owned();
        for t in [s.clone(), format!("\n  \"{s}\"\nmore"), format!("{s}:12:3"), format!("<{s}>"), format!("{s}."), format!("file:///{}", s.trim_start_matches('/').replace('\\', "/").replace(' ', "%20"))] {
            assert_eq!(path_in(&t).as_deref(), Some(here.as_path()), "{t}");
        }
        assert_eq!(path_in("Cargo.toml"), None, "only whole paths count");
        assert_eq!(path_in("no path at all"), None);
    }

    #[test]
    fn windows_by_program_and_title() {
        let w = |id, app: &str, title: &str| Window { id, app: app.into(), title: title.into(), ..Default::default() };
        let l = vec![w(1, "Code.exe", "main.rs"), w(2, "Obsidian.exe", "Recipes - Obsidian"), w(3, "Obsidian.exe", "Notes - Work - Obsidian")];
        let id = |p: &str, t: &str| window_of(l.clone(), p, t).map(|w| w.id);
        assert_eq!(id(r"C:\Program Files\Obsidian\Obsidian.exe", ""), Some(2));
        assert_eq!(id("obsidian", "work"), Some(3));
        assert_eq!(id("chrome.exe", ""), None);
    }

    #[test]
    fn folders_inside_of_folders() {
        let p = |s: &str| PathBuf::from(if cfg!(windows) { format!("C:{}", s.replace('/', "\\")) } else { s.into() });
        assert_eq!(below(&p("/work/umodo/src"), &p("/work")), Some(2));
        assert_eq!(below(&p("/work"), &p("/work/")), Some(0));
        assert_eq!(below(&p("/workshop"), &p("/work")), None);
    }
}
