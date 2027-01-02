//! Everything that is behind the apps, in one place, and what runs whatever a hotkey, a menu or a trigger names.

use crate::autos::Autos;
use crate::bridges::Bridges;
use crate::clips::Clips;
use crate::doos::Doos;
use crate::home::Home;
use crate::keys::HotKeys;
use crate::log::Log;
use crate::menus::Menus;
use crate::packages::Packages;
use crate::settings::Settings;
use crate::sys::{Clip, ENTER, Sys, strokes};
use crate::triggers::Triggers;
use bindcore::World;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use umodo_formats::doc::File;
use umodo_formats::time::Now;
use umodo_formats::types::doo::Doos as Group;
use umodo_formats::types::run::{Call, Does, Input};
use umodo_formats::value::Kind;
use umodo_host::{Args, How, Manifest};
use umodo_shell::Shell;

/// A service of another crate, by the word before the dot: "track.add".
pub type More = Arc<dyn Fn(&Arc<Core>, &str, &str, Value) -> Result<Value, String> + Send + Sync>;

type Bell = Box<dyn Fn(Box<dyn FnOnce(&mut Shell) + Send>) + Send>;

pub struct Core {
    pub home: Home,
    pub sys: Arc<dyn Sys>,
    pub settings: Settings,
    pub doos: Doos,
    pub keys: HotKeys,
    pub menus: Menus,
    pub autos: Autos,
    pub triggers: Triggers,
    pub clips: Clips,
    pub packages: Packages,
    pub bridges: Bridges,
    pub helpers: crate::helpers::Helpers,
    pub log: Log,
    pub counts: crate::counts::Counts,
    pub uses: crate::uses::Uses,
    pub undo: crate::undo::Undo,
    pub index: crate::index::Index,
    /// What is done for apps that don't run.
    pub whiles: crate::meanwhile::Whiles,
    pub(crate) brings: crate::brings::Brings,
    pub tracks: trakore::Tracks,
    pub recorder_of_tracks: crate::tracks::Recorder,
    /// For fields that set a hotkey.
    pub recorder: crate::keys::Recorder,
    /// Keys are caught before any window gets them.
    pub hooked: AtomicBool,
    pub apps: RwLock<Vec<Arc<Manifest>>>,
    pub world: RwLock<World>,
    /// Which programs said which contexts: "excel" -> "excel:in-cell".
    pub said: RwLock<BTreeMap<String, Vec<String>>>,
    pub more: RwLock<Vec<(String, More)>>,
    /// Names of the apps that have areas in a window.
    pub opened: RwLock<Vec<String>>,
    front: Mutex<Option<Bell>>,
    /// Demo installations stand still in time.
    clock: RwLock<Option<(String, Now)>>,
    /// One of Umodo's windows has the keyboard.
    pub in_front: AtomicBool,
    /// What a click on the last message of the system opens.
    reminded: Mutex<String>,
    /// What somebody dictates into a field, as the app that hears it says.
    pub dictation: Mutex<Value>,
    /// Runs end once this counts up.
    pub(crate) stop: AtomicI64,
    pub quiet: AtomicBool,
    /// Until when, if not until somebody ends it.
    pub quiet_until: AtomicI64,
    /// Whoever runs the program starts it once more after it has ended.
    pub again: AtomicBool,
    /// The version that is started then, if somebody has chosen one.
    pub next: RwLock<Option<String>>,
    /// The versions of each app that are beside each other, and of Umodo itself ("").
    pub versions: RwLock<BTreeMap<String, crate::versions::Versions>>,
    /// How everything was drawn last.
    light: AtomicBool,
    still: AtomicBool,
    /// A theme that is tried on everything while it is being built.
    pub trying: RwLock<Option<String>>,
    /// What apps that somebody is making wrote: when, which one, whether it went wrong, text.
    pub apps_said: RwLock<Vec<(i64, String, bool, String)>>,
}

static CORE: OnceLock<Arc<Core>> = OnceLock::new();

/// The one core of this program. Apps that run in its process ask it directly.
pub fn core() -> &'static Arc<Core> {
    CORE.get().expect("the core was opened")
}

pub fn has_core() -> bool {
    CORE.get().is_some()
}

/// A doo that Umodo has built in.
pub struct Built {
    pub name: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub about: &'static str,
    /// Name, title, type and usual value of each input.
    pub inputs: &'static [(&'static str, &'static str, &'static str, &'static str)],
}

pub const BUILT: &[Built] = &[
    Built { name: "show", title: "Show Umodo", icon: "app-window", about: "Brings Umodo's window to the front, or opens one.", inputs: &[] },
    Built { name: "launcher", title: "Launcher", icon: "rocket", about: "Opens the Launcher as a pop-up.", inputs: &[] },
    Built { name: "palette", title: "Search everything", icon: "search", about: "Commands, apps, files and settings in one search.", inputs: &[] },
    Built { name: "new-window", title: "New window", icon: "app-window", about: "A new window of Umodo.", inputs: &[] },
    Built { name: "open-app", title: "Open an app", icon: "layout-grid", about: "Opens an app of Umodo, or brings the window that has it to the front.", inputs: &[("app", "App", "text", ""), ("area", "Area", "text", ""), ("how", "How", "text", "best")] },
    Built { name: "open", title: "Open", icon: "external-link", about: "Opens a file, a folder, a program or a page.", inputs: &[("path", "What", "file", ""), ("admin", "As the administrator", "yes-no", "")] },
    Built { name: "launch-or-activate", title: "Launch or Activate", icon: "rocket", about: "Brings the window of a program or of a folder to the front, or starts the program if it has none.", inputs: &[("program", "Program or folder", "file", ""), ("title", "Its title has", "text", ""), ("arguments", "Started with", "text", ""), ("size", "Once started", "choice:keep,maximize,middle,left,right", "keep"), ("inside", "Folders inside it count too", "yes-no", ""), ("clipboard", "First a path on the clipboard", "yes-no", ""), ("admin", "As the administrator", "yes-no", "")] },
    Built { name: "show-in-folder", title: "Show in its folder", icon: "folder-search", about: "Shows a file where it is on disk.", inputs: &[("path", "File", "file", "")] },
    Built { name: "focus-window", title: "Go to a window", icon: "picture-in-picture-2", about: "Brings a window to the front.", inputs: &[("window", "Window", "text", "")] },
    Built { name: "close-window", title: "Close a window", icon: "x", about: "Closes a window, the one in front if none is named.", inputs: &[("window", "Window", "text", "")] },
    Built { name: "arrange-window", title: "Arrange a window", icon: "maximize", about: "Minimizes, maximizes or restores a window, or keeps it on top.", inputs: &[("window", "Window", "text", ""), ("how", "How", "choice:minimize,maximize,restore,top,left,right,up,down,up-left,up-right,down-left,down-right,left-third,middle-third,right-third,left-two-thirds,right-two-thirds,middle", "maximize"), ("activate", "And goes to it", "yes-no", "")] },
    Built { name: "send", title: "Press keys", icon: "keyboard", about: "Presses keys, as if by hand: Ctrl+A Ctrl+C.", inputs: &[("keys", "Keys", "text", "")] },
    Built { name: "type", title: "Type a text", icon: "type", about: "Types a text where the caret is.", inputs: &[("text", "Text", "text", "")] },
    Built { name: "send-text", title: "Send a text", icon: "message-square-text", about: "Types a text of one or several lines where the caret is, without the clipboard. In a chat, a new line doesn't send it.", inputs: &[("text", "Text", "lines", ""), ("new-line", "Keys for a new line", "text", "Shift+Enter")] },
    Built { name: "paste", title: "Paste a text", icon: "clipboard-type", about: "Pastes a text of one or several lines where the caret is. What was copied before stays on the clipboard.", inputs: &[("text", "Text", "lines", "")] },
    Built { name: "copy", title: "Copy a text", icon: "copy", about: "Puts a text on the clipboard.", inputs: &[("text", "Text", "text", "")] },
    Built { name: "change-text", title: "Change a text", icon: "case-sensitive", about: "Rewrites a text, or what is selected: capitals, order of lines, spaces.", inputs: &[("how", "How", "choice:upper,lower,title,sentence,trim,sort,reverse,unique,join,number", "title"), ("text", "Text", "text", "")] },
    Built { name: "paste-clip", title: "Paste from the history", icon: "clipboard-paste", about: "Pastes something that was copied before.", inputs: &[("clip", "Which", "text", "")] },
    Built { name: "menu", title: "Show a menu", icon: "square-menu", about: "Shows a menu at the mouse.", inputs: &[("menu", "Menu", "text", "")] },
    Built { name: "if", title: "If", icon: "split", about: "Runs one thing if a formula holds, and another if it doesn't.", inputs: &[("is", "Formula", "text", ""), ("then", "Then", "text", ""), ("else", "Else", "text", "")] },
    Built { name: "set", title: "Set a variable", icon: "variable", about: "Keeps a value that hotkeys, menus and doos can ask for.", inputs: &[("variable", "Variable", "text", ""), ("value", "Value", "text", "")] },
    Built { name: "toggle", title: "Switch a variable", icon: "toggle-left", about: "On if it was off, and off if it was on.", inputs: &[("variable", "Variable", "text", "")] },
    Built { name: "wait", title: "Wait", icon: "hourglass", about: "Waits before the next thing runs.", inputs: &[("time", "How long", "duration", "500ms")] },
    Built { name: "notify", title: "Show a message", icon: "message-square", about: "Shows a line in the corner.", inputs: &[("text", "Text", "text", "")] },
    Built { name: "setting", title: "Change a setting", icon: "settings-2", about: "Changes a setting of Umodo or of an app.", inputs: &[("app", "App", "text", "umodo"), ("name", "Setting", "text", ""), ("value", "Value", "text", "")] },
    Built { name: "light-dark", title: "Light or dark", icon: "sun-moon", about: "Switches between the light and the dark look.", inputs: &[] },
    Built { name: "silence", title: "Silence triggers", icon: "bell-off", about: "No trigger runs until this is run again, or for a while.", inputs: &[("time", "How long", "duration", "")] },
    Built { name: "trigger", title: "Run a trigger", icon: "zap", about: "Does what a trigger does, as if it had just happened.", inputs: &[("trigger", "Trigger", "text", "")] },
    Built { name: "stop", title: "Stop all doos", icon: "octagon-x", about: "Ends every doo that is running.", inputs: &[] },
    Built { name: "settings", title: "Settings", icon: "settings", about: "The settings of an app.", inputs: &[("app", "App", "text", "")] },
    Built { name: "restart", title: "Restart Umodo", icon: "refresh-cw", about: "Closes Umodo and opens it again as it was.", inputs: &[] },
    Built { name: "quit", title: "Quit Umodo", icon: "power", about: "Ends Umodo with everything that belongs to it.", inputs: &[] },
];

pub fn built_input(i: &(&str, &str, &str, &str)) -> Input {
    let (kind, choices) = i.2.split_once(':').unwrap_or((i.2, ""));
    let mut v = if kind == "lines" { json!({"input": i.0, "title": i.1, "lines": 4}) } else { json!({"input": i.0, "title": i.1, "type": kind}) };
    if !i.3.is_empty() {
        v["default"] = json!(i.3);
    }
    if !choices.is_empty() {
        v["choices"] = json!(choices.split(',').collect::<Vec<_>>());
    }
    serde_json::from_value(v).unwrap_or_default()
}

impl Core {
    /// Opens the main folder and everything in it.
    pub fn open(home: Home, sys: Arc<dyn Sys>, apps: Vec<Manifest>) -> Arc<Core> {
        let c = Core {
            settings: Settings::open(&home),
            clips: Clips::open(&home),
            log: Log::open(&home),
            counts: crate::counts::Counts::open(&home),
            uses: Default::default(),
            undo: Default::default(),
            index: Default::default(),
            whiles: Default::default(),
            brings: Default::default(),
            tracks: trakore::Tracks::open(home.stuff().join("tracks"), &home.device()),
            recorder_of_tracks: Default::default(),
            recorder: Default::default(),
            hooked: AtomicBool::new(false),
            sys,
            doos: Default::default(),
            keys: Default::default(),
            menus: Default::default(),
            autos: Default::default(),
            triggers: Default::default(),
            packages: Default::default(),
            bridges: Default::default(),
            helpers: Default::default(),
            apps: RwLock::new(vec![]),
            world: Default::default(),
            said: Default::default(),
            more: Default::default(),
            opened: Default::default(),
            front: Mutex::new(None),
            clock: Default::default(),
            in_front: AtomicBool::new(false),
            reminded: Default::default(),
            dictation: Default::default(),
            stop: AtomicI64::new(0),
            quiet: AtomicBool::new(false),
            quiet_until: AtomicI64::new(0),
            again: AtomicBool::new(false),
            next: Default::default(),
            versions: Default::default(),
            light: AtomicBool::new(false),
            still: AtomicBool::new(false),
            apps_said: Default::default(),
            trying: Default::default(),
            home,
        };
        c.settings.define("umodo", "Umodo", crate::services::settings());
        c.settings.define("trakore", "Tracking", crate::tracks::settings());
        c.track_rules();
        c.serve("track", Arc::new(crate::tracks::serve));
        c.serve("item", Arc::new(crate::items::serve));
        if let Err(e) = c.home.choose(&c.kept_packages()) {
            eprintln!("umodo.json: {e}");
        }
        let mut apps = apps;
        apps.extend(c.installed().iter().filter(|i| i.kind == "app" && !i.off).filter_map(Core::app_of).filter(|m| !apps.iter().any(|a| a.name == m.name)).collect::<Vec<_>>());
        for m in &apps {
            c.settings.define(&m.name, &m.title, m.settings.clone());
        }
        *c.apps.write().unwrap() = apps.into_iter().map(Arc::new).collect();
        c.know_types(&[]);
        c.stand_still(&c.settings.text("umodo", "stands-at"));
        c.world.write().unwrap().device = c.home.device_name();
        if let Ok(s) = std::fs::read_to_string(c.home.local("settings").join("variables.json")) && let Ok(Value::Object(m)) = serde_json::from_str(&s) {
            c.world.write().unwrap().variables = m.into_iter().collect();
        }
        c.packages.fetch(&c);
        c.look_at_packages();
        c.bridges.load(&c);
        c.first_shortcuts();
        c.reload();
        let c = Arc::new(c);
        let weak = Arc::downgrade(&c);
        c.settings.on_change(move |app, name, by| {
            if let Some(c) = weak.upgrade() {
                c.follow(app, name, by);
            }
        });
        c
    }

    /// A setting was changed, wherever that was: what depends on it changes at once.
    fn follow(self: &Arc<Core>, app: &str, name: &str, by: &str) {
        match (app, name) {
            ("umodo", "theme" | "themes-for" | "mode" | "light-hours" | "tips" | "keys-in-buttons" | "movements") => self.look_again(),
            ("umodo", "zoom") => {
                let z = self.settings.get(app, name).as_f64().unwrap_or(100.0) as f32 / 100.0;
                self.window(move |s| s.zoom = z);
            }
            ("umodo", "doos-without") => self.reload(),
            ("umodo", "clipboard-most") => self.clips.most.store(self.settings.get(app, name).as_f64().unwrap_or(200.0) as usize, Ordering::Relaxed),
            ("umodo", "in-programs" | "start-with-system") => crate::os::entries::follow(self, name),
            ("umodo", "stands-at") => self.stand_still(&self.settings.text(app, name)),
            ("explorer", "folders" | "without" | "loose-disks" | "far-disks" | "look-inside") => self.index_again(),
            _ => {}
        }
        // An app knows what it has changed itself.
        if by != format!("app:{app}") {
            self.heard_setting(app);
        }
        self.wake_apps();
    }

    /// The folder that App Runner shows has the system's own programs in it at first, and Umodo.
    fn first_shortcuts(&self) {
        let to = self.home.assets("shortcuts");
        if to.exists() || std::fs::create_dir_all(&to).is_err() {
            return;
        }
        self.sys.shortcuts(&to);
        #[cfg(windows)]
        if let Some(me) = Some(self.home.root.join("Umodo.exe")).filter(|p| p.is_file()).or(std::env::current_exe().ok()) {
            let _ = crate::os::shell::link(&to.join("Umodo.lnk"), &me, "");
        }
    }

    /// Makes it the one that [`core`] gives.
    pub fn share(self: Arc<Core>) -> Arc<Core> {
        CORE.get_or_init(|| self).clone()
    }

    /// Ends what it has started: menus, bridges, doos that still run.
    pub fn end(&self) {
        self.stop_all();
        self.menus.ask(crate::menus::Ask::End);
        self.track_no_more();
        self.bridges.end();
        self.helpers.end();
        self.counts.keep();
        self.settings.calm(true);
        self.index.close();
        self.leave_apps();
    }

    /// Reads doos, hotkeys, menus, automenus and triggers again.
    pub fn reload(&self) {
        let without: Vec<String> = self.settings.text("umodo", "doos-without").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        self.doos.load(&self.home, &without);
        self.menus.load(&self.home);
        self.autos.load(&self.home);
        self.triggers.load(&self.home);
        self.reload_keys();
    }

    pub fn reload_keys(&self) {
        let sys = self.sys.clone();
        self.keys.load(&self.home, &self.apps.read().unwrap(), &move |c| sys.layout(c));
        #[cfg(windows)]
        crate::os::win::again();
        self.window(|s| s.new_hotkeys());
    }

    pub fn now(&self) -> Now {
        self.clock.read().unwrap().as_ref().map_or_else(Now::here, |c| c.1.clone())
    }

    /// Stands still at a moment, for demonstrations: "2026-11-18T14:30". Anything else: goes with the clock.
    pub fn stand_still(&self, at: &str) {
        let ok = umodo_formats::time::Time::read(at.trim()).is_some();
        let now = ok.then(|| Now::fixed(at.trim()));
        umodo_formats::time::stand_still(now.clone());
        *self.clock.write().unwrap() = now.map(|n| (at.trim().to_string(), n));
    }

    /// The moment it stands still at, if it does.
    pub fn stands_at(&self) -> Option<String> {
        self.clock.read().unwrap().as_ref().map(|c| c.0.clone())
    }

    /// Where requests to the windows go.
    pub fn listen(&self, f: impl Fn(Box<dyn FnOnce(&mut Shell) + Send>) + Send + 'static) {
        *self.front.lock().unwrap() = Some(Box::new(f));
    }

    pub fn window(&self, f: impl FnOnce(&mut Shell) + Send + 'static) {
        if let Some(b) = &*self.front.lock().unwrap() {
            b(Box::new(f));
        }
    }

    pub fn toast(&self, icon: &str, text: impl Into<String>) {
        let (i, t) = (icon.to_string(), text.into());
        self.window(move |s| s.toast(&i, t, None));
    }

    /// Something that shouldn't be missed: a line in Umodo's window if somebody is there, else a message of the system.
    pub fn remind(&self, icon: &str, title: &str, text: &str) {
        self.remind_of(icon, title, text, "");
    }

    /// The same, and a click on it opens a file or a page.
    pub fn remind_of(&self, icon: &str, title: &str, text: &str, open: &str) {
        if self.in_front.load(Ordering::Relaxed) || !self.message_of(title, text, open) {
            let line = if text.is_empty() { title.to_string() } else { format!("{title}, {text}") };
            if open.is_empty() {
                return self.toast(icon, line);
            }
            let (i, b) = (icon.to_string(), vec![("Open".to_string(), String::new(), "open".to_string(), umodo_host::Args(json!({"path": open})))]);
            self.window(move |s| s.ask(&i, line, b));
        }
    }

    /// A message of the system. A click on it brings Umodo's window to the front. False: there are none.
    pub(crate) fn message(&self, title: &str, text: &str) -> bool {
        self.message_of(title, text, "")
    }

    fn message_of(&self, title: &str, text: &str, open: &str) -> bool {
        *self.reminded.lock().unwrap() = open.into();
        self.settings.is_on("umodo", "messages") && self.sys.notify(title, text)
    }

    /// Somebody has clicked on the message of the system.
    pub(crate) fn clicked_message(self: &Arc<Self>) {
        let open = std::mem::take(&mut *self.reminded.lock().unwrap());
        if open.is_empty() || self.open_any(&open).is_err() {
            let _ = crate::services::call(self, "", "front", Value::Null);
        }
    }

    /// Asks something on a toast, with buttons that run commands of apps. Without a window, the system says it.
    pub fn ask_toast(&self, icon: &str, text: &str, buttons: Vec<(&str, &str, &str, Value)>) {
        if self.opened.read().unwrap().is_empty() {
            self.sys.notify("Umodo", text);
        }
        let (i, t) = (icon.to_string(), text.to_string());
        let b = buttons.into_iter().map(|b| (b.0.to_string(), b.1.to_string(), b.2.to_string(), umodo_host::Args(b.3))).collect();
        self.window(move |s| s.ask(&i, t, b));
    }

    /// Something that apps show has changed without them: they look again.
    pub fn wake_apps(&self) {
        self.window(|s| s.apps.nudge());
    }

    pub fn open_apps(&self) -> Vec<String> {
        self.opened.read().unwrap().clone()
    }

    /// Answers for calls that begin with a word: "track.add".
    pub fn serve(&self, word: &str, f: More) {
        let mut l = self.more.write().unwrap();
        l.retain(|x| x.0 != word);
        l.push((word.into(), f));
    }

    /// What an app says about itself.
    pub fn app(&self, name: &str) -> Option<Arc<Manifest>> {
        self.apps.read().unwrap().iter().find(|m| m.name == name).cloned()
    }

    /// One thing of what it says, such as its title.
    pub fn of<R>(&self, name: &str, f: impl FnOnce(&Manifest) -> R) -> Option<R> {
        self.apps.read().unwrap().iter().find(|m| m.name == name).map(|m| f(m))
    }

    // ----- contexts -------------------------------------------------------------------------------------------------

    /// A program says which contexts hold in it now.
    pub fn say(&self, who: &str, contexts: Vec<String>) {
        let mut s = self.said.write().unwrap();
        if s.get(who).map_or(contexts.is_empty(), |c| *c == contexts) {
            return;
        }
        if contexts.is_empty() { s.remove(who); } else { s.insert(who.into(), contexts); }
        let all = s.values().flatten().cloned().collect();
        drop(s);
        self.world.write().unwrap().said = all;
        self.triggers.look(self);
    }

    /// All contexts there are, with their titles: those of apps and those of bridges.
    pub fn contexts(&self) -> Vec<(String, String, String)> {
        let mut l: Vec<(String, String, String)> = self.apps.read().unwrap().iter().flat_map(|m| m.contexts.iter().map(|c| (c.name.clone(), c.title.clone(), c.about.clone()))).collect();
        l.extend(self.bridges.contexts());
        l
    }

    pub fn holds(&self, c: &[umodo_formats::types::run::Context]) -> bool {
        let w = self.world.read().unwrap();
        let now = self.now();
        c.iter().all(|c| w.holds(c, &now))
    }

    // ----- running --------------------------------------------------------------------------------------------------

    /// Runs it in a thread of its own, and says so when it goes wrong.
    pub fn run(self: &Arc<Self>, does: &Does, with: Map<String, Value>) {
        let (c, d) = (self.clone(), does.clone());
        std::thread::spawn(move || {
            if let Err(e) = c.run_now(&d, &with) {
                c.went_wrong(&d, &e);
            }
        });
    }

    /// The same for what hotkeys do: what is typed or shown is done when this returns, so that it is in order with what is typed by
    /// hand. Everything else may take its time.
    pub fn run_in_order(self: &Arc<Self>, does: &Does, with: Map<String, Value>) {
        if !does.is_typed() {
            self.run(does, with);
        } else if let Err(e) = self.run_now(does, &with) {
            self.went_wrong(does, &e);
        }
    }

    pub(crate) fn went_wrong(&self, does: &Does, e: &str) {
        if e != "stopped" {
            self.toast("circle-alert", format!("{}: {}", self.say_does(does), e.lines().next().unwrap_or("")));
        }
    }

    pub fn stop_all(&self) {
        self.stop.fetch_add(1, Ordering::Relaxed);
    }

    pub fn run_now(self: &Arc<Self>, does: &Does, with: &Map<String, Value>) -> Result<Map<String, Value>, String> {
        self.go(does, with, 0)
    }

    fn go(self: &Arc<Self>, does: &Does, with: &Map<String, Value>, depth: usize) -> Result<Map<String, Value>, String> {
        if depth > 40 {
            return Err("It calls itself again and again".into());
        }
        match does {
            Does::Several(l) => {
                let mut all = with.clone();
                for d in l {
                    all.extend(self.go(d, &all, depth + 1)?);
                }
                Ok(all)
            }
            Does::Doo(n) => self.doo(n, with.clone(), depth),
            Does::With(c) => self.call(c, with, depth),
        }
    }

    /// "{selection}" and "=2*size" with what is known.
    pub fn filled(&self, v: &Value, with: &Map<String, Value>) -> Value {
        match v {
            Value::String(s) if s.starts_with('=') => self.formula(&s[1..], with).unwrap_or(Value::Null),
            Value::String(s) if s.contains('{') => {
                let whole = s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).filter(|s| !s.contains(['{', '}']));
                if let Some(v) = whole.and_then(|k| with.get(k)) {
                    return v.clone();
                }
                let mut m = with.clone();
                if s.contains("{clipboard}") && let Some(t) = self.sys.clip().and_then(|c| c.text) {
                    m.insert("clipboard".into(), json!(t));
                }
                if s.contains("{selection}") && !m.contains_key("selection") {
                    m.insert("selection".into(), json!(self.selection()));
                }
                for (k, v) in &self.world.read().unwrap().variables {
                    m.entry(k.clone()).or_insert_with(|| v.clone());
                }
                json!(metalcore::files::fill(s, &m))
            }
            Value::Array(l) => Value::Array(l.iter().map(|v| self.filled(v, with)).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), self.filled(v, with))).collect()),
            v => v.clone(),
        }
    }

    pub fn formula(&self, f: &str, with: &Map<String, Value>) -> Result<Value, String> {
        let f = umodo_formats::formula::parse(f.trim_start_matches('=')).map_err(|e| format!("{e:?}"))?;
        let w = self.world.read().unwrap();
        let get = |p: &umodo_formats::infos::InfoPath| -> Vec<umodo_formats::value::Value> {
            let k = p.to_string();
            with.get(&k).or_else(|| w.variables.get(&k)).or_else(|| w.selected.get(&k)).map(|j| umodo_formats::value::Value::read(j, None)).into_iter().collect()
        };
        Ok(f.run(&get, &self.now()).value().map_or(Value::Null, |v| v.write()))
    }

    /// All that a call knows: what its own values say, and what was known before.
    pub(crate) fn given(&self, c: &Call, with: &Map<String, Value>) -> Map<String, Value> {
        let own = c.with.iter().map(|(k, v)| (k.clone(), self.filled(v, with)));
        with.clone().into_iter().chain(own).collect()
    }

    fn call(self: &Arc<Self>, c: &Call, with: &Map<String, Value>, depth: usize) -> Result<Map<String, Value>, String> {
        let all = self.given(c, with);
        let text = |s: &str| self.filled(&json!(s), &all).as_str().unwrap_or("").to_string();
        if let Some(n) = &c.doo {
            return self.doo(n, all, depth);
        }
        if let Some(n) = &c.doos {
            return self.group(n, all, depth);
        }
        if let Some(m) = &c.menu {
            crate::menus::show(self, &text(m), all.clone());
        }
        if let Some(k) = &c.send {
            self.sys.keys(&strokes(&*self.sys, &text(k))?);
        }
        if let Some(t) = &c.types {
            self.sys.types(&text(t), &ENTER);
        }
        if let Some(p) = &c.open {
            self.open_any(&text(p))?;
        }
        if let Some(s) = &c.seek {
            let s = text(s);
            self.window(move |sh| { sh.open("explorer", "contents", How::Best, None, json!({"seek": s})); });
        }
        if let Some(w) = &c.workspace && let crate::launcher::To::Work { what, name } = crate::launcher::work_at(&text(w)) {
            self.window(move |sh| sh.run("umodo", "load-workspace", Args(json!({"what": what, "name": name})), None));
        }
        Ok(Map::new())
    }

    /// Opens a file in the app of Umodo that is for it, and otherwise with the system.
    pub fn open_any(&self, path: &str) -> Result<(), String> {
        if let Some((app, area)) = self.app_for(Path::new(path)) {
            let (a, k, p) = (app.to_string(), area.to_string(), path.to_string());
            self.window(move |s| { s.open(&a, &k, How::Best, None, json!({"path": p})); });
            return Ok(());
        }
        self.sys.open(path)
    }

    /// The app and the area that show a file.
    pub fn app_for(&self, p: &Path) -> Option<(&'static str, &'static str)> {
        if p.is_dir() {
            let idex = p.join("_.stak").exists() || p.join("_.boxy").exists() || p.join("_space").exists();
            return Some(if idex { ("idex", "page") } else { ("explorer", "contents") });
        }
        let ends = p.extension()?.to_str()?.to_ascii_lowercase();
        let of = match ends.as_str() {
            "stak" | "boxy" | "md" => ("idex", "page"),
            "ican" => ("idex", "canvas"),
            "draw" => ("drawdoo", "board"),
            "umenu" => ("menus", "editor"),
            "udoo" | "udoos" => ("doos", "code"),
            "ulook" => ("themes", "build"),
            "ukeys" => ("hotkeys", "explore"),
            "uwhen" => ("triggers", "explore"),
            "seek" => ("explorer", "contents"),
            _ => return None,
        };
        self.app(of.0).is_some().then_some(of)
    }

    fn doo(self: &Arc<Self>, name: &str, with: Map<String, Value>, depth: usize) -> Result<Map<String, Value>, String> {
        let name = name.trim();
        if let Some(e) = name.rsplit_once('.').map(|x| x.1) {
            let c = |c: Call| self.call(&c, &with, depth + 1);
            match e {
                "umenu" => return c(Call { menu: Some(name.into()), ..Default::default() }),
                "udoos" => return self.group(name, with, depth),
                "seek" => return c(Call { seek: Some(name.into()), ..Default::default() }),
                "uwork" => return c(Call { workspace: Some(name.into()), ..Default::default() }),
                _ => {}
            }
        }
        if let Some((who, what)) = name.split_once(':').filter(|x| x.0.len() > 1) {
            if who == "umodo" {
                return self.built(what, with, depth);
            }
            if self.of(who, |m| m.commands.iter().any(|c| c.name == what)).unwrap_or(false) {
                let (w, c) = (who.to_string(), what.to_string());
                self.window(move |s| s.run(&w, &c, Args(Value::Object(with)), None));
                return Ok(Map::new());
            }
            if self.bridges.has(who) {
                return self.bridges.run(who, what, with);
            }
        }
        let d = self.doos.get(name).ok_or_else(|| format!("there is no doo \"{name}\""))?;
        if d.path.extension().is_some_and(|e| e == "udoos") {
            return self.group(name, with, depth);
        }
        let mark = self.stop.load(Ordering::Relaxed);
        let id = self.log.begin(&d.name, "doo", self.now().at);
        let r = d.run(&with, &|| self.stop.load(Ordering::Relaxed) != mark);
        self.log.end(id, r.as_ref().map(|r| (r.took, r.said.clone())).map_err(|e| e.clone()));
        r.map(|r| r.out)
    }

    /// Runs one doo with values, and says all that came of it.
    pub fn try_doo(self: &Arc<Self>, name: &str, with: &Map<String, Value>, stop: &dyn Fn() -> bool) -> Result<crate::doos::Ran, String> {
        let since = Instant::now();
        let file = self.doos.get(name).filter(|d| d.path.extension().is_none_or(|e| e != "udoos"));
        let Some(d) = file else {
            return self.run_now(&Does::Doo(name.into()), with).map(|out| crate::doos::Ran { out, said: String::new(), took: since.elapsed() });
        };
        let id = self.log.begin(&d.name, "doo", self.now().at);
        let mut w = Map::new();
        for (k, v) in with {
            w.insert(k.clone(), self.filled(v, with));
        }
        let r = d.run(&w, stop);
        self.log.end(id, r.as_ref().map(|r| (r.took, r.said.clone())).map_err(|e| e.clone()));
        r
    }

    /// Runs the nodes of a group, each once all that is wired to it has run.
    fn group(self: &Arc<Self>, name: &str, with: Map<String, Value>, depth: usize) -> Result<Map<String, Value>, String> {
        let d = self.doos.get(name).ok_or_else(|| format!("there is no group \"{name}\""))?;
        let g = File::<Group>::load(&d.path).map_err(|e| format!("{e:?}"))?.data;
        let start = Instant::now();
        let id = self.log.begin(&d.name, "group", self.now().at);
        let r = self.nodes(&g, d.with_usual(&with), depth);
        self.log.end(id, r.as_ref().map(|_| (start.elapsed(), String::new())).map_err(|e| e.clone()));
        r
    }

    fn nodes(self: &Arc<Self>, g: &Group, with: Map<String, Value>, depth: usize) -> Result<Map<String, Value>, String> {
        let mut got: BTreeMap<String, Map<String, Value>> = [("in".to_string(), with)].into();
        let mut left: Vec<_> = g.nodes.good().filter(|n| !n.off).cloned().collect();
        let end = |s: &str| s.split_once('.').map_or((s.to_string(), String::new()), |(a, b)| (a.to_string(), b.to_string()));
        while !left.is_empty() {
            let ready = left.iter().position(|n| g.wires.good().filter(|w| end(&w.to).0 == n.node).all(|w| got.contains_key(&end(&w.from).0) || !left.iter().any(|l| l.node == end(&w.from).0)));
            let n = left.remove(ready.ok_or("Its wires go round in a circle")?);
            let mut all: Map<String, Value> = Map::new();
            for (k, v) in &n.with {
                all.insert(k.clone(), self.filled(v, &got["in"]));
            }
            let mut wired = HashSet::new();
            for w in g.wires.good().filter(|w| end(&w.to).0 == n.node) {
                let (from, out) = end(&w.from);
                let v = got.get(&from).and_then(|m| if out.is_empty() { m.values().next().cloned() } else { m.get(&out).cloned() });
                if let Some(v) = v {
                    let to = end(&w.to).1;
                    // Several wires into one input bring a list.
                    match all.get_mut(&to).filter(|_| wired.contains(&to)) {
                        Some(Value::Array(l)) => l.push(v),
                        Some(x) => *x = json!([x.take(), v]),
                        None => { all.insert(to.clone(), v); }
                    }
                    wired.insert(to);
                }
            }
            // What is wired to an input for text comes in as one, also a number.
            if let Some(Does::Doo(d)) = &n.does && let Some(d) = self.doos.get(d) {
                for i in d.inputs.iter().filter(|i| wired.contains(&i.input) && i.value.r#type.unwrap_or(Kind::Text) == Kind::Text && i.value.choices.is_empty()) {
                    if let Some(v) = all.get_mut(&i.input).filter(|v| v.is_number() || v.is_boolean()) {
                        *v = json!(metalcore::files::say_value(v));
                    }
                }
            }
            let out = match &n.does {
                Some(d) => self.go(d, &all, depth + 1).map_err(|e| format!("{}: {e}", n.title.as_deref().unwrap_or(&n.node)))?,
                None => all,
            };
            got.insert(n.node.clone(), out);
        }
        let mut out = Map::new();
        for w in g.wires.good().filter(|w| end(&w.to).0 == "out") {
            let (from, o) = end(&w.from);
            if let Some(v) = got.get(&from).and_then(|m| if o.is_empty() { m.values().next() } else { m.get(&o) }) {
                out.insert(end(&w.to).1, v.clone());
            }
        }
        Ok(out)
    }

    fn built(self: &Arc<Self>, what: &str, with: Map<String, Value>, depth: usize) -> Result<Map<String, Value>, String> {
        let text = |k: &str| with.get(k).map_or(String::new(), |v| v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, str::to_string));
        let window = || {
            let w = text("window");
            if let Ok(id) = w.parse::<i64>() {
                return Ok(id);
            }
            let all = self.sys.windows();
            all.iter().find(|x| w.is_empty() || x.app.to_lowercase().trim_end_matches(".exe") == w.to_lowercase().trim_end_matches(".exe") || x.title.to_lowercase().contains(&w.to_lowercase())).map(|x| x.id).ok_or(format!("no window is called \"{w}\""))
        };
        let shell = |command: &'static str| {
            let a = Args(Value::Object(with.clone()));
            // Not `run`: that gives back to the core what the shell can't do, and it would go round in a circle.
            self.window(move |s| { s.does(command, &a, None); });
        };
        match what {
            "show" => drop(crate::services::call(self, "", "front", Value::Null)?),
            "launcher" => self.window(|s| { s.open("launcher", "main", How::Window, None, Value::Null); }),
            "palette" => shell("palette"),
            "new-window" => shell("new-window"),
            "open-app" => {
                let (app, area, how) = (text("app"), text("area"), text("how"));
                self.window(move |s| { s.open_or_focus(&app, &area, &how); });
            }
            "open" if with.get("admin").is_some_and(|v| *v == json!(true)) => self.sys.start(&text("path"), "", true)?,
            "open" => self.open_any(&text("path"))?,
            "launch-or-activate" => self.launch(&with)?,
            "show-in-folder" => self.sys.show(Path::new(&text("path")))?,
            "focus-window" => self.sys.focus(window()?)?,
            "close-window" => self.sys.close(window()?)?,
            "arrange-window" => {
                let w = window()?;
                if with.get("activate") == Some(&json!(true)) {
                    self.sys.focus(w)?;
                }
                self.sys.arrange(w, &text("how"))?
            }
            "send" => self.sys.keys(&strokes(&*self.sys, &text("keys"))?),
            "type" => self.sys.types(&text("text"), &ENTER),
            "send-text" => {
                let line = Some(text("new-line")).filter(|l| !l.is_empty()).unwrap_or("Shift+Enter".into());
                self.sys.types(&text("text"), &strokes(&*self.sys, &line)?);
            }
            "paste" => self.paste(Clip::text(text("text")))?,
            "copy" => self.sys.copy(&Clip::text(text("text")))?,
            "change-text" => {
                let (own, how) = (text("text"), text("how"));
                let t = if own.is_empty() { self.selection() } else { own.clone() };
                let new = changed_text(&t, if how.is_empty() { "title" } else { &how });
                if own.is_empty() && !t.is_empty() {
                    // It goes where the selection is.
                    self.paste(Clip::text(new.clone()))?;
                }
                return Ok([("text".to_string(), json!(new))].into_iter().collect());
            }
            "paste-clip" => {
                let c = self.clips.get(&text("clip")).ok_or("It isn't in the history any more")?;
                self.copy_for_itself(&c)?;
                self.press_paste()?;
            }
            "menu" => crate::menus::show(self, &text("menu"), with),
            "if" => {
                let yes = self.formula(&text("is"), &with)?;
                let yes = !matches!(yes, Value::Null | Value::Bool(false)) && yes != json!(0);
                let to = with.get(if yes { "then" } else { "else" }).cloned().unwrap_or(Value::Null);
                let to: Does = serde_json::from_value(to).unwrap_or_default();
                if to != Does::default() {
                    return self.go(&to, &with, depth + 1);
                }
            }
            "set" | "toggle" => {
                let n = text("variable");
                let mut w = self.world.write().unwrap();
                let v = if what == "set" { with.get("value").cloned().unwrap_or(Value::Null) } else { json!(!w.variables.get(&n).and_then(Value::as_bool).unwrap_or(false)) };
                w.variables.insert(n, v);
                let all = Value::Object(w.variables.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
                drop(w);
                let _ = std::fs::write(self.home.local("settings").join("variables.json"), all.to_string());
                self.triggers.look(self);
            }
            "wait" => {
                let t = umodo_formats::time::read_duration(&text("time")).map_or(500_000, |d| d.0);
                let (since, mark) = (Instant::now(), self.stop.load(Ordering::Relaxed));
                while since.elapsed() < Duration::from_micros(t.max(0) as u64) {
                    if self.stop.load(Ordering::Relaxed) != mark {
                        return Err("stopped".into());
                    }
                    std::thread::sleep(Duration::from_millis(10).min(Duration::from_micros(t.max(0) as u64)));
                }
            }
            "notify" => {
                self.remind("message-square", "Umodo", &text("text"));
            }
            "setting" => {
                let v = with.get("value").cloned().filter(|v| !v.is_null());
                self.settings.set_by(&text("app"), &text("name"), v, "doo")?;
            }
            "light-dark" => {
                let l = self.settings.text("umodo", "mode") != "light";
                self.settings.set_by("umodo", "mode", Some(json!(if l { "light" } else { "dark" })), "doo")?;
            }
            "silence" => {
                let q = !self.quiet.load(Ordering::Relaxed);
                self.silence(q, umodo_formats::time::read_duration(&text("time")).map(|d| d.0));
                self.toast(if q { "bell-off" } else { "bell" }, if q { "Triggers are silent" } else { "Triggers run again" });
            }
            "trigger" => {
                let t = self.triggers.get(&text("trigger")).ok_or("There is no such trigger")?;
                return self.try_trigger(&t, with);
            }
            "stop" => self.stop_all(),
            "settings" => {
                let a = text("app");
                self.window(move |s| { s.open("settings", "main", How::Best, None, json!({"app": a})); });
            }
            "restart" => {
                self.again.store(true, Ordering::Relaxed);
                shell("quit");
            }
            "quit" => shell("quit"),
            // What the windows can do by themselves.
            o => shell(&umodo_shell::commands::command(o).ok_or_else(|| format!("Umodo has no doo \"{o}\""))?.name),
        }
        Ok(Map::new())
    }

    /// Ends an app, and starts it again with what is set now. "umodo" is Umodo as a whole, which opens as it was.
    pub fn start_again(self: &Arc<Core>, app: &str) {
        if app == "umodo" {
            self.run(&Does::Doo("umodo:restart".into()), Map::new());
            return;
        }
        self.settings.started(app);
        let a = app.to_string();
        self.window(move |s| s.start_again(&a));
    }

    /// The look may have changed: theme, light or dark, size.
    pub fn look_again(&self) {
        let l = crate::services::look(self);
        self.say("themes", if l.light { vec![] } else { vec!["themes:dark".into()] });
        self.light.store(l.light, Ordering::Relaxed);
        self.still.store(l.still, Ordering::Relaxed);
        self.window(move |s| s.look(l));
    }

    /// Nothing moves by itself, as it was known last.
    pub fn is_still(&self) -> bool {
        self.still.load(Ordering::Relaxed)
    }

    /// It may have become evening, or the system changed its mind.
    pub fn mind_the_look(&self) {
        let light = ["system", "time"].contains(&self.settings.text("umodo", "mode").as_str()) && crate::services::is_light(self) != self.light.load(Ordering::Relaxed);
        if light || crate::services::is_still(self) != self.still.load(Ordering::Relaxed) {
            self.look_again();
        }
    }

    // ----- how things are called for people --------------------------------------------------------------------------

    /// "Resize picture", "Press Ctrl+C", "Open notes.txt".
    pub fn say_does(&self, d: &Does) -> String {
        match d {
            Does::Several(l) => l.first().map_or(String::new(), |f| if l.len() > 1 { format!("{} and {} more", self.say_does(f), l.len() - 1) } else { self.say_does(f) }),
            Does::Doo(n) => self.say_doo(n).0,
            Does::With(c) => {
                let base = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_string();
                if let Some(n) = c.doo.as_ref().or(c.doos.as_ref()) { self.say_doo(n).0 }
                else if let Some(m) = &c.menu { format!("Show {}", self.menus.title(m)) }
                else if let Some(k) = &c.send { format!("Press {k}") }
                else if let Some(k) = &c.types { format!("Type \"{}\"", k.chars().take(40).collect::<String>()) }
                else if let Some(k) = &c.open { format!("Open {}", base(k)) }
                else if let Some(k) = &c.seek { format!("Find {}", base(k).trim_end_matches(".seek")) }
                else if let Some(k) = &c.workspace { format!("Workspace {}", base(k).trim_end_matches(".uwork")) }
                else { String::new() }
            }
        }
    }

    /// The title and the icon of a doo by its name.
    pub fn say_doo(&self, n: &str) -> (String, String) {
        if let Some((who, what)) = n.split_once(':') {
            if who == "umodo" && let Some(b) = BUILT.iter().find(|b| b.name == what) {
                return (b.title.into(), b.icon.into());
            }
            if who == "umodo" && let Some(c) = umodo_shell::commands::command(what) {
                return (c.title.clone(), c.icon.clone());
            }
            if let Some(m) = self.app(who) && let Some(c) = m.commands.iter().find(|c| c.name == what) {
                return (c.title.clone(), if c.icon.is_empty() { m.icon.clone() } else { c.icon.clone() });
            }
            if let Some(x) = self.bridges.say(who, what) {
                return x;
            }
        }
        if let Some(d) = self.doos.get(n) {
            return (d.title, d.icon);
        }
        let stem = n.rsplit(['/', '\\', ':']).next().unwrap_or(n);
        (metalcore::theme::pretty(stem.rsplit_once('.').map_or(stem, |x| x.0)), "circle-help".into())
    }

    /// The inputs of a doo by its name.
    pub fn inputs(&self, n: &str) -> Vec<Input> {
        if let Some(b) = n.strip_prefix("umodo:").and_then(|n| BUILT.iter().find(|b| b.name == n)) {
            return b.inputs.iter().map(built_input).collect();
        }
        if let Some((who, what)) = n.split_once(':') && self.bridges.has(who) {
            return self.bridges.inputs(who, what);
        }
        self.doos.get(n).map(|d| d.inputs).unwrap_or_default()
    }
}

/// A text with other capitals, or its lines in another order.
pub fn changed_text(t: &str, how: &str) -> String {
    let first = |w: &str| { let mut c = w.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) };
    let lines = || t.lines().map(str::to_string).collect::<Vec<_>>();
    let end = if t.ends_with('\n') { "\n" } else { "" };
    let join = |l: Vec<String>| l.join("\n") + end;
    match how {
        "upper" => t.to_uppercase(),
        "lower" => t.to_lowercase(),
        "title" => {
            // Short words stay small, except the first one.
            const SMALL: &[&str] = &["a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "at", "by", "for", "with", "from", "as", "is"];
            let mut n = 0;
            t.split_inclusive(char::is_whitespace).map(|w| {
                let bare = w.trim();
                if !bare.is_empty() { n += 1; }
                let low = w.to_lowercase();
                if n > 1 && SMALL.contains(&low.trim()) { low } else if bare.chars().skip(1).any(char::is_uppercase) && bare.chars().any(char::is_lowercase) { w.into() } else { first(&low) }
            }).collect()
        }
        "sentence" => {
            let mut begins = true;
            t.to_lowercase().chars().map(|c| {
                if begins && c.is_alphabetic() {
                    begins = false;
                    return c.to_uppercase().collect::<String>();
                }
                if ".!?\n".contains(c) { begins = true; }
                c.to_string()
            }).collect()
        }
        "trim" => join(lines().iter().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect()),
        "sort" => { let mut l = lines(); l.sort_by(|a, b| umodo_formats::query::natural(a, b)); join(l) }
        "reverse" => join(lines().into_iter().rev().collect()),
        "unique" => { let mut seen = std::collections::BTreeSet::new(); join(lines().into_iter().filter(|l| seen.insert(l.clone())).collect()) }
        "join" => lines().iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "),
        "number" => join(lines().iter().enumerate().map(|(i, l)| format!("{}. {l}", i + 1)).collect()),
        _ => t.into(),
    }
}

#[cfg(test)]
mod text {
    #[test]
    fn changes() {
        let c = super::changed_text;
        assert_eq!(c("a field GUIDE to the quiet places", "title"), "A Field Guide to the Quiet Places");
        assert_eq!(c("one. two? THREE", "sentence"), "One. Two? Three");
        assert_eq!(c("b10\nb9\na\n", "sort"), "a\nb9\nb10\n");
        assert_eq!(c("a\nb\na", "unique"), "a\nb");
        assert_eq!(c("x\ny", "number"), "1. x\n2. y");
        assert_eq!(c("  x \n\n y", "join"), "x y");
    }
}
