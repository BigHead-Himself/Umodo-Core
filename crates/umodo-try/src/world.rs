//! What the tests of the apps share: the made-up world, with windows that nobody sees.

use crate::{Make, One};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use umodo_core::sys::Sys;
use umodo_core::{Core, Home, desk, services};
use umodo_host::{Args, Hello, How};
use umodo_shell::quiet::Quiet;

/// A system without windows, whose trash is really empty.
pub struct Bare;

impl Sys for Bare {
    fn trash(&self, p: &Path) -> Result<(), String> {
        assert!(p.starts_with(std::env::temp_dir()), "{} isn't part of the test", p.display());
        if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }.map_err(|e| e.to_string())
    }
}

pub struct World {
    pub home: std::path::PathBuf,
    pub core: Arc<Core>,
    apps: Vec<One>,
}

impl World {
    /// A home of its own, with a core.
    pub fn new(name: &str) -> World {
        World::with(name, vec![])
    }

    /// The same with main apps, which aren't in the core's program.
    pub fn with(name: &str, more: Vec<Make>) -> World {
        World::on(name, Arc::new(Bare), more)
    }

    /// The same with another system below it.
    pub fn on(name: &str, sys: Arc<dyn Sys>, more: Vec<Make>) -> World {
        let apps = One::all(more);
        let home = std::env::temp_dir().join(format!("umodo-{name}-test-{}", std::process::id()));
        umodo_demo::make(&home).unwrap();
        // Tests are never heard.
        mediacore::mute();
        let core = Core::open(Home::open(&home).unwrap(), sys, apps.iter().map(One::manifest).collect()).share();
        // What the index knows is there from the start on, as it is a moment after Umodo has started.
        for _ in 0..1000 {
            if core.index().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        World { home, core, apps }
    }

    pub fn window(&self, app: &str, kind: &str, state: serde_json::Value) -> Quiet {
        let hello = Hello { folder: self.home.to_string_lossy().into_owned(), own: self.home.join("local/apps").to_string_lossy().into_owned(), look: services::look(&self.core), now: self.core.stands_at(), ..Default::default() };
        let mut q = Quiet::new(1400.0, 900.0, hello, Arc::new(desk::Of(self.core.clone())));
        for (m, make) in self.core.apps.read().unwrap().iter().zip(&self.apps) {
            make.add(&mut q, Arc::new(services::For(self.core.clone(), m.name.clone())));
        }
        let wants = q.wants.clone();
        self.core.listen(move |f| wants.lock().unwrap().push(f));
        q.shell.open_window(app);
        q.frame();
        let from = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().and_then(|i| i.tabs.first().map(|t| t.area)));
        q.shell.open(app, kind, How::Here, from, state);
        rest(&mut q);
        q
    }

    /// Asks a service of the core, as an app does.
    pub fn call(&self, who: &str, what: &str, with: serde_json::Value) -> serde_json::Value {
        services::call(&self.core, who, what, with).unwrap_or_else(|e| panic!("{what}: {e}"))
    }

    /// Opens the door for helpers and for add-ons in other programs. The file that names it. It leads to the first core of this
    /// program, so a test that needs it has a file of its own.
    pub fn door(&self) -> std::path::PathBuf {
        umodo_core::bridges::listen(&self.core).unwrap();
        self.home.join("local/settings/bridges.json")
    }

    /// The contexts that the core knows of now and that begin like this: "calendar:".
    pub fn held(&self, begin: &str) -> Vec<String> {
        self.core.world.read().unwrap().said.iter().filter(|c| c.starts_with(begin)).cloned().collect()
    }

    /// A second goes by, in which the core looks after the apps that nobody uses. Those that it ends don't stay a moment longer.
    pub fn second(&self, q: &mut Quiet) {
        self.core.whiles.stays.lock().unwrap().get_or_insert(Duration::ZERO);
        self.core.look_after_apps();
        rest(q);
    }

    /// All windows are closed, and one with the launcher is there in their place.
    pub fn away(&self, q: &mut Quiet) {
        let all: Vec<_> = q.shell.windows.iter().map(|w| w.id).collect();
        q.shell.open_window("launcher");
        q.newest(900.0, 600.0);
        all.into_iter().for_each(|w| q.shell.close_window(w));
        rest(q);
    }

    /// It is another time of the day: "14:35". Apps that run already don't notice.
    pub fn clock(&self, q: &mut Quiet, at: &str) {
        self.core.stand_still(&format!("2026-11-18T{at}"));
        q.shell.apps.hello.now = self.core.stands_at();
    }

    /// Seconds go by until an app isn't there any more: nobody uses it, and it isn't busy.
    pub fn ends(&self, q: &mut Quiet, app: &str) {
        for _ in 0..40 {
            if !q.shell.apps.running.contains_key(app) {
                return;
            }
            self.second(q);
        }
        panic!("{app} never ended");
    }

    pub fn file(&self, p: &str) -> String {
        std::fs::read_to_string(self.home.join("your-stuff").join(p)).unwrap_or_else(|e| panic!("{p}: {e}"))
    }
}

/// What is read in threads is there a little later.
pub fn rest(q: &mut Quiet) {
    settle(q);
    if let Some(s) = clash(q) {
        panic!("{s}");
    }
}

pub(crate) fn settle(q: &mut Quiet) {
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(8));
        q.settle();
    }
}

/// Where a button with this icon is: the highest one, and of those in a row the first.
pub fn icon(q: &Quiet, name: &str) -> egui::Rect {
    let c = metalcore::icons::find(name).unwrap_or_else(|| panic!("there is no icon {name:?}"));
    let l = q.stage.texts.iter().filter(|t| t.0.contains(c)).map(|t| t.1);
    l.min_by(|a, b| (a.center().y.round(), a.min.x).partial_cmp(&(b.center().y.round(), b.min.x)).unwrap()).unwrap_or_else(|| panic!("the icon {name:?} can't be seen"))
}

/// Two parts with the same ID: what is written in one field would go into both.
pub fn clash(q: &Quiet) -> Option<String> {
    let (what, at) = q.stage.texts.iter().find(|t| t.0.contains("use of widget ID"))?;
    let near: Vec<&str> = q.stage.texts.iter().filter(|t| t.1.expand2(egui::vec2(260.0, 26.0)).intersects(*at) && !t.0.contains("widget ID")).map(|t| t.0.as_str()).collect();
    Some(format!("two parts have the same ID ({}), near {near:?}", what.trim()))
}

pub fn run(q: &mut Quiet, app: &str, c: &str, with: serde_json::Value) {
    q.shell.run(app, c, Args(with), None);
    rest(q);
}

/// An app is told that something has happened.
pub fn tell(q: &mut Quiet, app: &str, name: &str, with: serde_json::Value) {
    q.shell.apps.say(app, umodo_host::ToApp::Event { name: name.into(), with });
}

/// A picture of the window for whoever wants to see one: in the folder that UMODO_SHOTS names, if it names any.
pub fn shot(q: &Quiet, name: &str) {
    if let Ok(d) = std::env::var("UMODO_SHOTS") {
        q.save(&format!("{d}/{name}.png"));
    }
}

/// Writes the smallest picture there is, with one dot.
pub fn dot(at: &Path) {
    const DOT: &[u8] = b"\x89PNG\x0d\x0a\x1a\x0a\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\x0dIDATx\x9cc\xf8\xdf\xe0\xf0\x1f\0\x07\0\x02\xbf+\xd7\xc7\xe2\0\0\0\0IEND\xaeB`\x82";
    std::fs::create_dir_all(at.parent().unwrap()).and_then(|_| std::fs::write(at, DOT)).unwrap();
}

/// Waits for what other threads do.
pub fn until(q: &mut Quiet, what: &str, f: impl Fn(&Quiet) -> bool) {
    let start = std::time::Instant::now();
    while !f(q) {
        assert!(start.elapsed() < Duration::from_secs(8), "there is {:?}\nnever came true: {what}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
        rest(q);
    }
}

pub fn look(p: &Path, f: &mut dyn FnMut(&Path)) {
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        if e.path().is_dir() { look(&e.path(), f) } else { f(&e.path()) }
    }
}
