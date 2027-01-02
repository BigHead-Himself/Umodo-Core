//! Umodex behind the core: all files of this computer, and what is known about them and about other things. It is opened
//! when somebody searches for the first time.

use crate::core::Core;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, RwLock};
use umodex::{News, Setup, Umodex};
use umodo_formats::types::info::Act;

#[derive(Default)]
pub struct Index {
    one: RwLock<Option<Arc<Umodex>>>,
    begun: AtomicBool,
    mark: AtomicU64,
    trouble: RwLock<String>,
}

impl Index {
    /// Another number when something was said about things, or a disk came or went.
    pub fn mark(&self) -> u64 {
        self.mark.load(Relaxed)
    }

    /// It, if somebody has needed it since Umodo runs.
    pub fn if_open(&self) -> Option<Arc<Umodex>> {
        self.one.read().unwrap().clone()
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

    /// The index. None until it is open, which begins when this is asked for the first time.
    pub fn index(self: &Arc<Core>) -> Option<Arc<Umodex>> {
        if !self.index.begun.swap(true, Relaxed) {
            let c = self.clone();
            std::thread::spawn(move || {
                let weak = Arc::downgrade(&c);
                let tell = move |n: &News| {
                    if let Some(c) = weak.upgrade() {
                        c.index.mark.fetch_add(1, Relaxed);
                        if let News::Items(_) = n {
                            c.whiles.heard_things();
                            c.window(|s| s.apps.say_all(&umodo_host::ToApp::Event { name: "items".into(), with: Value::Null }));
                        }
                        c.wake_apps();
                    }
                };
                match Umodex::open(c.index_setup(), tell) {
                    Ok(u) => {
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
        let u = self.index().ok_or("The disks are still being read")?;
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
