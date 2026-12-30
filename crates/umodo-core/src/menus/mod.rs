//! Menus: `.umenu` files, and showing them in front of all programs.

pub mod draw;
pub mod front;

use crate::core::Core;
use crate::home::{Home, files};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, RwLock};
use umodo_formats::doc::File;
use umodo_formats::types::menu::Menu;

#[derive(Clone, Debug)]
pub struct MenuFile {
    /// Its file's name without the ending.
    pub name: String,
    pub path: PathBuf,
    pub at: String,
    pub title: String,
    pub icon: String,
    pub from: String,
    pub doc: Arc<Menu>,
    pub trouble: Option<String>,
}

/// Where a hotkey of a menu holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Holds {
    /// Wherever the mouse is.
    Anywhere,
    /// While it is over one of these slots: the window of the menu, and the slot's path.
    Over(Vec<Slot>),
}

pub type Slot = (isize, String);

/// The hotkeys of all menus that are open.
#[derive(Clone, Debug, Default)]
pub struct MenuKeys {
    pub table: Arc<bindcore::Table>,
    /// For each of them.
    pub at: Vec<Holds>,
}

impl MenuKeys {
    /// Whether one of them holds while the mouse is over this slot.
    pub fn holds(&self, n: usize, over: Option<&Slot>) -> bool {
        match self.at.get(n) {
            Some(Holds::Anywhere) => true,
            Some(Holds::Over(l)) => over.is_some_and(|o| l.contains(o)),
            None => false,
        }
    }

    /// Whether it is kept from other programs. Keys that belong to items are never typed into what is behind the menu, even
    /// if the mouse is just beside the item: they do nothing then.
    pub fn takes(&self, n: usize, over: Option<&Slot>) -> bool {
        self.holds(n, over) || n < self.at.len() && self.table.all.get(n).and_then(|b| b.key).is_some_and(|k| !k.is_mouse())
    }
}

/// What the thread that shows menus is asked to do.
pub enum Ask {
    Show { name: String, with: Map<String, Value> },
    /// The last menu that is open goes.
    Close,
    /// The mouse was pressed beside all menus.
    Outside,
    /// A key that one of them takes.
    Key(bindcore::Code),
    /// A hotkey of theirs was pressed, with the mouse over a slot.
    Hotkey { keys: Arc<MenuKeys>, n: usize, phase: bindcore::Phase, over: Option<Slot> },
    /// An automenu found something else, a setting changed.
    Again,
    End,
}

#[derive(Default)]
pub struct Menus {
    pub all: RwLock<Vec<MenuFile>>,
    ask: Mutex<Option<(Sender<Ask>, Box<dyn Fn() + Send>)>>,
    pub mark: AtomicU64,
    /// Names of the menus that are open.
    pub open: RwLock<Vec<String>>,
    /// The keys that they take.
    pub taken: RwLock<Vec<bindcore::Code>>,
    /// Their own hotkeys, how often these have changed, and the slot that the mouse is over.
    pub keys: RwLock<Arc<MenuKeys>>,
    pub keys_mark: AtomicU64,
    pub over: RwLock<Option<Slot>>,
    pub shift: std::sync::atomic::AtomicBool,
}

impl Menus {
    pub fn load(&self, h: &Home) {
        let mut l: Vec<MenuFile> = vec![];
        for (root, from) in h.all("menus") {
            for p in files(&root, &["umenu"], &[]) {
                let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                if l.iter().any(|m| m.name == name) {
                    continue;
                }
                let at = p.parent().and_then(|x| x.strip_prefix(&root).ok()).map_or(String::new(), |x| x.to_string_lossy().replace('\\', "/"));
                l.push(match File::<Menu>::load(&p) {
                    Ok(f) => MenuFile { title: f.data.head.title.clone().unwrap_or(metalcore::theme::pretty(&name)), icon: f.data.head.icon.clone().unwrap_or("square-menu".into()), name, path: p, at, from: from.clone(), doc: Arc::new(f.data), trouble: None },
                    Err(e) => MenuFile { title: name.clone(), icon: "circle-alert".into(), name, path: p, at, from: from.clone(), doc: Default::default(), trouble: Some(e.to_string()) },
                });
            }
        }
        *self.all.write().unwrap() = l;
        self.mark.fetch_add(1, Ordering::Relaxed);
        self.ask(Ask::Again);
    }

    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    /// By its name, its file's name or its path.
    pub fn get(&self, name: &str) -> Option<MenuFile> {
        let l = self.all.read().unwrap();
        let n = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let n = n.strip_suffix(".umenu").unwrap_or(n);
        l.iter().find(|m| m.path == Path::new(name)).or_else(|| l.iter().find(|m| m.name.eq_ignore_ascii_case(n))).cloned()
    }

    pub fn title(&self, name: &str) -> String {
        self.get(name).map_or_else(|| metalcore::theme::pretty(name.trim_end_matches(".umenu")), |m| m.title)
    }

    pub fn save(&self, core: &Core, name: &str, doc: &Menu) -> Result<PathBuf, String> {
        let p = self.get(name).filter(|m| m.from.is_empty()).map_or_else(|| core.home.assets("menus").join(format!("{name}.umenu")), |m| m.path);
        let mut f = File::<Menu>::load(&p).unwrap_or_else(|_| File::new(doc.clone()));
        f.data = doc.clone();
        f.save(&p)?;
        self.load(&core.home);
        Ok(p)
    }

    /// Who shows them.
    pub fn listen(&self, to: Sender<Ask>, wake: impl Fn() + Send + 'static) {
        *self.ask.lock().unwrap() = Some((to, Box::new(wake)));
    }

    pub fn ask(&self, a: Ask) {
        if let Some((to, wake)) = &*self.ask.lock().unwrap() {
            let _ = to.send(a);
            wake();
        }
    }
}

/// Shows a menu at the mouse, or where its file says.
pub fn show(core: &Core, name: &str, with: Map<String, Value>) {
    core.menus.ask(Ask::Show { name: name.into(), with });
}
