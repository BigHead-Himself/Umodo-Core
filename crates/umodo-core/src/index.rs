//! Umodex behind the core: all files of this computer, and what is known about them and about other things. It is opened
//! when somebody searches for the first time. The lists of all files are large: when nobody has needed them for a while, they
//! leave memory until somebody does, and only what is known about things stays.

use crate::core::Core;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use umodex::{News, Setup, Umodex};
use umodo_formats::types::info::Act;

/// So long the lists of files stay in memory after somebody has needed them.
const STAYS: Duration = Duration::from_secs(600);

/// Lists that aren't in memory are there again after some tenths of a second. So long somebody waits for them who can't ask again.
const SOON: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Index {
    one: RwLock<Option<Arc<Umodex>>>,
    begun: AtomicBool,
    mark: AtomicU64,
    trouble: RwLock<String>,
    /// When somebody needed files last.
    used: Mutex<Option<Instant>>,
    /// Its lists are being read again.
    wakes: AtomicBool,
    /// Somebody looks whether they can leave memory.
    leaves: AtomicBool,
    /// An app has asked for things that weren't there yet, and wants to hear when they are.
    awaited: AtomicBool,
    /// For tests: how long the lists stay, instead of what is usual.
    pub stays: Mutex<Option<Duration>>,
}

impl Index {
    /// Another number when something was said about things, or a disk came or went.
    pub fn mark(&self) -> u64 {
        self.mark.load(Relaxed)
    }

    /// It, if somebody has needed it since Umodo runs. Its lists of files may be out of memory.
    pub fn if_open(&self) -> Option<Arc<Umodex>> {
        self.one.read().unwrap().clone()
    }

    /// Somebody has asked for things in vain: all apps are told when they are there.
    pub(crate) fn is_awaited(&self) {
        self.awaited.store(true, Relaxed);
    }

    fn is_used(&self) {
        *self.used.lock().unwrap() = Some(Instant::now());
    }

    fn is_unused(&self) -> bool {
        let most = self.stays.lock().unwrap().unwrap_or(STAYS);
        self.used.lock().unwrap().is_none_or(|t| t.elapsed() >= most)
    }

    /// Bytes of memory that its lists of files take.
    pub fn memory(&self) -> u64 {
        self.one.read().unwrap().as_ref().map_or(0, |x| x.files().memory())
    }

    /// Why there is no index.
    pub fn trouble(&self) -> String {
        self.trouble.read().unwrap().clone()
    }

    /// Closes it, after what it knows is written down. While it reads the disks for the first time, that would take as long as
    /// the reading: nobody waits for that, and it begins anew the next time.
    pub fn close(&self) {
        if let Some(one) = self.one.write().unwrap().take() {
            let (tell, done) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                drop(one);
                let _ = tell.send(());
            });
            let _ = done.recv_timeout(std::time::Duration::from_secs(4));
        }
        self.begun.store(false, Relaxed);
        self.mark.fetch_add(1, Relaxed);
    }
}

/// `{umodo}/files` is below the main folder.
fn place(root: &Path, s: &str) -> String {
    let s = s.trim().replace('\\', "/");
    match s.strip_prefix("{umodo}") {
        Some(r) => format!("{}{r}", root.to_string_lossy().replace('\\', "/").trim_end_matches('/')),
        None => s,
    }
}

impl Core {
    fn index_setup(&self) -> Setup {
        let text = |n: &str| self.settings.text("explorer", n);
        let list = |n: &str| text(n).split([';', '\n']).map(|s| place(&self.home.root, s)).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        let roots = list("folders");
        let files = seekore::seeker::Setup {
            dir: Some(self.home.local("cache").join("index")),
            loose: self.settings.is_on("explorer", "loose-disks"),
            far: self.settings.is_on("explorer", "far-disks"),
            options: seekore::scan::Options { skip: list("without"), ..Default::default() },
            roots: roots.clone(),
        };
        // Music, pictures, films and notes say more about themselves than their names do. On a whole disk, only those in
        // the user's own folder are read.
        let what = "<@note | @audio | @image | @video>";
        let inside = match (self.settings.is_on("explorer", "look-inside"), std::env::home_dir()) {
            (false, _) => vec![],
            (_, Some(h)) if roots.is_empty() => {
                let h = h.to_string_lossy().replace('\\', "/");
                vec![format!("{what} in:\"{h}\" !in:\"{h}/AppData\" !in:\"{h}/.cache\"")]
            }
            _ => vec![what.to_string()],
        };
        Setup { logs: self.home.stuff().join("umodex"), device: self.home.device(), files, umodo: Some(self.home.root.clone()), inside }
    }

    /// Its settings have changed: if it was open, it is opened anew with them.
    pub(crate) fn index_again(self: &Arc<Core>) {
        if self.index.begun.load(Relaxed) {
            let c = self.clone();
            std::thread::spawn(move || {
                c.index.close();
                c.index();
            });
        }
    }

    /// The index, for whoever needs files. None until it is open, which begins when this is asked for the first time, and for a
    /// moment after nobody has needed files for a while. Then there is a new [`Index::mark`].
    pub fn index(self: &Arc<Core>) -> Option<Arc<Umodex>> {
        self.index.is_used();
        let u = self.items()?;
        if !u.is_resting() {
            return Some(u);
        }
        if !self.index.wakes.swap(true, Relaxed) {
            let c = self.clone();
            std::thread::spawn(move || {
                // All who show something are told of it, as of any other news.
                u.wake(Duration::from_secs(20));
                c.index.wakes.store(false, Relaxed);
            });
        }
        None
    }

    /// The same, for whoever can't ask again and waits a little.
    pub fn index_soon(self: &Arc<Core>) -> Option<Arc<Umodex>> {
        self.soon(|c| c.index())
    }

    pub(crate) fn soon<T>(self: &Arc<Core>, f: impl Fn(&Arc<Core>) -> Option<T>) -> Option<T> {
        let start = Instant::now();
        loop {
            let x = f(self);
            if x.is_some() || start.elapsed() > SOON || !self.index.trouble.read().unwrap().is_empty() {
                return x;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Once a second: when nobody has needed files for a while, and nobody looks at some, their lists leave memory.
    pub fn look_after_index(self: &Arc<Core>) {
        let Some(u) = self.index.if_open().filter(|u| !u.is_resting()) else { return };
        if u.is_used() || self.settings.is_on("explorer", "lists-stay") {
            return self.index.is_used();
        }
        if !self.index.is_unused() || self.index.leaves.swap(true, Relaxed) {
            return;
        }
        let c = self.clone();
        std::thread::spawn(move || {
            // What nobody has written down yet comes first, which can take a moment.
            u.settle();
            let rests = {
                // Nobody gets hold of it meanwhile, and who already has needs it.
                let one = c.index.one.write().unwrap();
                one.as_ref().is_some_and(|x| Arc::ptr_eq(x, &u)) && Arc::strong_count(&u) == 2 && c.index.is_unused() && u.rest()
            };
            if !rests && c.index.stays.lock().unwrap().is_none() {
                // It has something to do: files to look into, or what was moved.
                std::thread::sleep(Duration::from_secs(10));
            }
            c.index.leaves.store(false, Relaxed);
        });
    }

    /// The index, for whoever only asks for what is known about things. The lists of files may be out of memory: who searches for
    /// files needs [`Core::index`].
    pub fn items(self: &Arc<Core>) -> Option<Arc<Umodex>> {
        if !self.index.begun.swap(true, Relaxed) {
            let c = self.clone();
            std::thread::spawn(move || {
                let weak = Arc::downgrade(&c);
                let tell = move |n: &News| {
                    if let Some(c) = weak.upgrade() {
                        if matches!(n, News::Wanted) {
                            return c.see_wanted();
                        }
                        c.index.mark.fetch_add(1, Relaxed);
                        let items = matches!(n, News::Items(_));
                        if items {
                            c.whiles.heard_things();
                        }
                        if c.index.awaited.swap(false, Relaxed) || items {
                            c.window(|s| s.apps.say_all(&umodo_host::ToApp::Event { name: "items".into(), with: Value::Null }));
                        }
                        c.wake_apps();
                    }
                };
                match Umodex::open(c.index_setup(), tell) {
                    Ok(u) => {
                        c.say_types(&u);
                        *c.index.trouble.write().unwrap() = String::new();
                        *c.index.one.write().unwrap() = Some(Arc::new(u));
                    }
                    Err(e) => *c.index.trouble.write().unwrap() = e,
                }
                c.index.mark.fetch_add(1, Relaxed);
                c.window(|s| s.apps.say_all(&umodo_host::ToApp::Event { name: "items".into(), with: Value::Null }));
                c.wake_apps();
            });
        }
        self.index.one.read().unwrap().clone()
    }

    /// Says something about files (by their paths) or other things (by their IDs): `None` takes the info away.
    pub fn say_about(self: &Arc<Core>, what: &[String], info: &str, v: Option<Value>) -> Result<(), String> {
        let u = self.index_soon().ok_or("The disks are still being read")?;
        let (ids, paths): (Vec<&String>, Vec<&String>) = what.iter().partition(|w| umodex::id(w).is_some());
        let mut acts: Vec<Act> = ids.iter().map(|i| Act { item: Some(i.to_string()), ..Default::default() }).collect();
        for a in u.about_all(&paths.iter().map(|p| (p.as_str(), "")).collect::<Vec<_>>()) {
            acts.push(a?);
        }
        for a in &mut acts {
            match &v {
                Some(v) => a.set.put(info, v.clone()),
                None => a.drop.put(info, true),
            }
        }
        u.say(acts).map(|_| ())
    }
}

/// `C:/Work/a.txt` as the folder and the name.
pub fn split(path: &str) -> (&str, &str) {
    let p = path.trim_end_matches('/');
    p.rsplit_once('/').unwrap_or(("", p))
}

pub fn path(p: &str) -> PathBuf {
    // "C:" alone is not the disk.
    if p.ends_with(':') { PathBuf::from(format!("{p}/")) } else { PathBuf::from(p) }
}
