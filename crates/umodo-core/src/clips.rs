//! The clipboard's history: what was copied, with the program it came from. And how Umodo uses the clipboard itself, without leaving
//! anything there.

use crate::core::Core;
use crate::home::Home;
use crate::sys::{Clip, strokes};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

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
    pub mark: AtomicU64,
    /// The number of what was on the clipboard when somebody looked last. Whoever uses the clipboard for Umodo itself holds this
    /// meanwhile, and looks at the end: then nobody takes it for something that was copied by hand.
    seen: Mutex<Option<u64>>,
    lent: Mutex<Option<Lent>>,
}

/// The clipboard holds something that is being pasted.
struct Lent {
    /// What comes back, and when.
    before: Option<Clip>,
    at: Instant,
    /// The number of what is there meanwhile.
    n: u64,
}

/// Programs take a moment to read what they are to paste.
const PASTES: Duration = Duration::from_millis(500);

impl Clips {
    pub fn open(h: &Home) -> Clips {
        let folder = h.local("cache").join("clipboard");
        let _ = std::fs::create_dir_all(&folder);
        let all = std::fs::read_to_string(folder.join("history.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        Clips { folder, all: RwLock::new(all), most: AtomicUsize::new(200), ..Default::default() }
    }

    pub fn path(&self, e: &Entry) -> PathBuf {
        self.folder.join(&e.picture)
    }

    /// Newest first.
    pub fn add(&self, c: &Clip, from: &str, at: i64) {
        if c.is_empty() || c.secret {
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
impl Core {
    /// Takes what somebody has copied since the last time into the history.
    pub fn look_at_clipboard(&self) {
        self.look(&mut self.clips.seen.lock().unwrap());
    }

    fn look(&self, seen: &mut Option<u64>) {
        let now = self.sys.copied();
        if seen.replace(now).is_some_and(|b| b != now) && self.settings.get("umodo", "clipboard-history") != json!(false) && let Some(x) = self.sys.clip() {
            let from = self.sys.front().map_or(String::new(), |w| w.app);
            self.clips.add(&x, &from, self.now().at);
        }
    }

    /// Puts something on the clipboard that nobody has copied. Gives its number.
    fn put(&self, seen: &mut Option<u64>, c: &Clip) -> Result<u64, String> {
        let (was, since) = (self.sys.copied(), Instant::now());
        self.sys.copy(c)?;
        // Some desktops say it a moment later.
        while self.sys.copied() == was && since.elapsed() < Duration::from_millis(300) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let n = self.sys.copied();
        *seen = Some(n);
        Ok(n)
    }

    pub(crate) fn copy_for_itself(&self, c: &Clip) -> Result<(), String> {
        let mut seen = self.clips.seen.lock().unwrap();
        self.look(&mut seen);
        self.put(&mut seen, c).map(drop)
    }

    /// The program in front pastes what is on the clipboard.
    pub(crate) fn press_paste(&self) -> Result<(), String> {
        // Whoever watches the clipboard has it open for a moment.
        std::thread::sleep(Duration::from_millis(40));
        self.sys.keys(&strokes(&*self.sys, "Ctrl+V")?);
        Ok(())
    }

    /// Pastes something where the caret is, and no history of the clipboard gets it. What was copied before comes back a moment later,
    /// unless something else was copied meanwhile.
    pub fn paste(self: &Arc<Self>, c: Clip) -> Result<(), String> {
        {
            let mut seen = self.clips.seen.lock().unwrap();
            self.look(&mut seen);
            let mut lent = self.clips.lent.lock().unwrap();
            // If the last one is still there, what comes back is what was there before it.
            if lent.as_ref().is_none_or(|l| l.n != self.sys.copied()) {
                *lent = Some(Lent { before: self.sys.whole_clip(), at: Instant::now(), n: 0 });
            }
            let n = self.put(&mut seen, &Clip { secret: true, ..c });
            if let Some(l) = &mut *lent {
                // If that didn't work, whoever is waiting for it puts the last one back.
                (l.n, l.at) = (n.clone().unwrap_or(l.n), Instant::now() + PASTES);
            }
            n?;
        }
        self.press_paste()?;
        let core = self.clone();
        std::thread::spawn(move || core.give_back());
        Ok(())
    }

    fn give_back(&self) {
        let left = || self.clips.lent.lock().unwrap().as_ref().map(|l| l.at.saturating_duration_since(Instant::now()));
        while let Some(t) = left().filter(|t| !t.is_zero()) {
            std::thread::sleep(t);
        }
        let mut seen = self.clips.seen.lock().unwrap();
        if let Some(l) = self.clips.lent.lock().unwrap().take() && l.n == self.sys.copied() {
            let _ = self.put(&mut seen, &Clip { secret: true, ..l.before.unwrap_or_default() });
        }
    }

    /// The text that is selected in the program in front: copied, and the clipboard put back.
    pub fn selection(&self) -> String {
        let mut seen = self.clips.seen.lock().unwrap();
        self.look(&mut seen);
        let Ok(k) = strokes(&*self.sys, "Ctrl+C") else { return String::new() };
        let (before, n, since) = (self.sys.whole_clip(), self.sys.copied(), Instant::now());
        self.sys.keys(&k);
        while self.sys.copied() == n && since.elapsed() < Duration::from_millis(400) {
            std::thread::sleep(Duration::from_millis(5));
        }
        if self.sys.copied() == n {
            return String::new();
        }
        let s = self.sys.clip().and_then(|c| c.text).unwrap_or_default();
        match before.filter(|b| !b.is_empty()) {
            Some(b) => _ = self.put(&mut seen, &Clip { secret: true, ..b }),
            None => *seen = Some(self.sys.copied()),
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::Sys;
    use bindcore::Code;
    use umodo_formats::types::run::Does;

    /// A clipboard, a program in front in which something can be selected, and what that was given.
    #[derive(Default)]
    struct Board {
        clip: Mutex<Clip>,
        n: AtomicU64,
        selected: Mutex<String>,
        given: Mutex<Vec<String>>,
    }

    impl Sys for Board {
        fn clip(&self) -> Option<Clip> {
            Some(Clip { raw: vec![], ..self.clip.lock().unwrap().clone() })
        }
        fn whole_clip(&self) -> Option<Clip> {
            Some(self.clip.lock().unwrap().clone())
        }
        fn copy(&self, c: &Clip) -> Result<(), String> {
            *self.clip.lock().unwrap() = c.clone();
            self.n.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        fn copied(&self) -> u64 {
            self.n.load(Ordering::Relaxed)
        }
        fn keys(&self, l: &[(Code, bool)]) {
            let selected = self.selected.lock().unwrap().clone();
            if l.contains(&(Code(b'V' as u16), true)) {
                let c = self.clip().unwrap();
                self.given.lock().unwrap().push(format!("{}{}", c.text.unwrap_or_default(), if c.secret { "" } else { " (for everybody)" }));
            } else if l.contains(&(Code(b'C' as u16), true)) && !selected.is_empty() {
                self.copy(&Clip::text(selected)).unwrap();
            }
        }
        fn types(&self, text: &str, line: &[(Code, bool)]) {
            let line: Vec<String> = line.iter().filter(|k| k.1).map(|k| k.0.name()).collect();
            self.given.lock().unwrap().push(text.replace("\r\n", "\n").replace('\n', &format!(" [{}] ", line.join("+"))));
        }
    }

    fn doo(name: &str, with: serde_json::Value) -> Does {
        serde_json::from_value(json!({ "doo": name, "with": with })).unwrap()
    }

    #[test]
    fn texts_go_where_the_caret_is_and_the_clipboard_stays_as_it_was() {
        let root = std::env::temp_dir().join(format!("umodo-clips-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("umodo.json"), "{\"umodo\":\"main/1\"}").unwrap();
        let sys = Arc::new(Board::default());
        let core = Core::open(Home::open(&root).unwrap(), sys.clone(), vec![]);
        let given = || std::mem::take(&mut *sys.given.lock().unwrap());
        let now = || sys.clip.lock().unwrap().clone();
        let past = || core.clips.all.read().unwrap().iter().map(|e| e.text.clone()).collect::<Vec<_>>();
        let over = || {
            let since = Instant::now();
            while core.clips.lent.lock().unwrap().is_some() {
                assert!(since.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(core.clips.seen.lock().unwrap());
        };
        let none = Default::default();
        core.look_at_clipboard();

        // Somebody copies something that is there in several forms, and a moment later two texts are pasted.
        let mine = Clip { raw: vec![(13, vec![1, 2]), (0xC0FE, vec![3])], ..Clip::text("mine") };
        sys.copy(&mine).unwrap();
        core.run_now(&doo("umodo:paste", json!({ "text": "one\ntwo" })), &none).unwrap();
        core.run_now(&doo("umodo:paste", json!({ "text": "three" })), &none).unwrap();
        assert_eq!(given(), ["one\ntwo", "three"]);
        assert_eq!(now().text.as_deref(), Some("three"), "the program may need a moment to read it");
        over();
        assert_eq!((now().text, now().raw), (mine.text.clone(), mine.raw.clone()));
        core.look_at_clipboard();
        assert_eq!(past(), ["mine"]);

        // Something else is copied before it comes back: that stays.
        core.run_now(&doo("umodo:paste", json!({ "text": "four" })), &none).unwrap();
        sys.copy(&Clip::text("new")).unwrap();
        over();
        core.look_at_clipboard();
        assert_eq!((now().text.as_deref(), past()), (Some("new"), vec!["new".into(), "mine".into()]));

        // What is selected is read and changed by way of the clipboard, too.
        *sys.selected.lock().unwrap() = "a word".into();
        assert_eq!(core.selection(), "a word");
        assert_eq!(now().text.as_deref(), Some("new"));
        given();
        core.run_now(&doo("umodo:change-text", json!({ "how": "upper" })), &none).unwrap();
        assert_eq!(given(), ["A WORD"]);
        over();
        core.look_at_clipboard();
        assert_eq!((now().text.as_deref(), past().len()), (Some("new"), 2));

        // Without the clipboard. A new line doesn't send what is there so far.
        core.run_now(&doo("umodo:send-text", json!({ "text": "Hi,\r\nbye" })), &none).unwrap();
        core.run_now(&doo("umodo:send-text", json!({ "text": "a\nb", "new-line": "Alt+Enter" })), &none).unwrap();
        core.run_now(&serde_json::from_value(json!({ "types": "a\nb" })).unwrap(), &none).unwrap();
        assert_eq!(given(), [format!("Hi, [{}+Enter] bye", Code::SHIFT.name()), format!("a [{}+Enter] b", Code::ALT.name()), "a [Enter] b".into()]);
        let _ = std::fs::remove_dir_all(root);
    }
}
