//! What an app can reach while it runs, and what it is told to do.

use crate::explore::Wanted;
use crate::say::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use umodo_formats::time::Now;

/// What comes with a command.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Args(#[serde(with = "crate::json_text")] pub Value);

impl Args {
    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        self.0.get(key).and_then(Value::as_f64)
    }
    pub fn get(&self, key: &str) -> &Value {
        self.0.get(key).unwrap_or(&Value::Null)
    }
}

impl From<Value> for Args {
    fn from(v: Value) -> Args {
        Args(v)
    }
}

/// A command that is to be run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub command: String,
    pub args: Args,
    /// The area it is about: the one under the mouse, or the one with the keyboard.
    pub area: Option<Area>,
}

/// The core's services, wherever the app runs. A call answers quickly; what takes long says so later with an event.
pub trait Services: Send + Sync {
    fn call(&self, what: &str, with: Value) -> Result<Value, String>;
}

/// For tests: there are none.
pub struct NoServices;

impl Services for NoServices {
    fn call(&self, what: &str, _: Value) -> Result<Value, String> {
        Err(format!("There is no \"{what}\" here"))
    }
}

/// Tells the shell that there is something new to draw. For threads that work in the background.
#[derive(Clone)]
pub struct Waker(pub Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub fn wake(&self) {
        (self.0)()
    }
}

/// Tells an app something from a thread of its own that works in the background. It comes as an event (`App::event`), also
/// while nothing of the app is shown.
#[derive(Clone)]
pub struct Teller(pub Option<Arc<dyn Fn(&str, Value) + Send + Sync>>);

impl Teller {
    pub fn tell(&self, name: &str, with: Value) {
        if let Some(t) = &self.0 {
            t(name, with);
        }
    }
}

/// What an app can reach while it runs.
pub struct Cx {
    pub hello: Hello,
    pub services: Arc<dyn Services>,
    pub waker: Waker,
    pub teller: Teller,
    /// What the mouse carries now.
    pub drag: Option<Load>,
    /// Another program has carried it here, and lets it go now.
    pub let_go: bool,
    /// The areas that this frame shows something of.
    pub shown: BTreeSet<Area>,
    /// The window that this frame is of.
    pub window: Win,
    #[doc(hidden)]
    pub says: Vec<Say>,
    /// What is said about areas with results.
    #[doc(hidden)]
    pub wire: Arc<Mutex<crate::explore::Wire>>,
    tips: TipsBar,
    #[doc(hidden)]
    pub contexts: BTreeSet<String>,
    /// How the panels of areas are, as far as that was asked for.
    #[doc(hidden)]
    pub arranged: std::collections::HashMap<Area, Value>,
    /// `App::beat` is to be called now.
    #[doc(hidden)]
    pub due: bool,
    /// The things of the app that somebody looks for now, in the Explorer, in a note, or in an area of the app.
    pub wanted: Vec<Wanted>,
    now: Option<Now>,
    began: std::time::Instant,
    name: String,
}

impl Cx {
    pub fn new(name: &str, services: Arc<dyn Services>, waker: Waker) -> Cx {
        Cx { hello: Hello::default(), services, waker, teller: Teller(None), drag: None, let_go: false, shown: Default::default(), window: 0, says: vec![], wire: Default::default(), tips: Default::default(), contexts: Default::default(), arranged: Default::default(), due: false, wanted: vec![], now: None, began: std::time::Instant::now(), name: name.into() }
    }

    #[doc(hidden)]
    pub fn greet(&mut self, h: Hello) {
        self.now = h.now.as_deref().map(Now::fixed);
        self.hello = h;
    }

    /// The time to go by. Pictures of the same data are the same on any day if everything asks for it here.
    pub fn now(&self) -> Now {
        self.now.clone().unwrap_or_else(Now::here)
    }

    /// The same moment for clocks that run: where the time stands still, it goes on from there as long as the app runs.
    pub fn clock(&self) -> i64 {
        self.now.as_ref().map_or_else(|| Now::here().at, |n| n.at + self.began.elapsed().as_micros() as i64)
    }

    pub fn say(&mut self, s: Say) {
        self.says.push(s);
    }

    /// What is chosen in an area now, for those that follow it, the active thing first: to be said whenever it changes.
    pub fn chosen(&mut self, area: Area, what: Vec<Chosen>) {
        self.say(Say::Chosen { area, what });
    }

    /// What the tips bar shows now, in place of the hotkeys. It can be called with every picture: only what is new is said.
    pub fn tips_bar(&mut self, t: TipsBar) {
        if self.tips != t {
            self.tips = t.clone();
            self.say(Say::TipsBar(t));
        }
    }

    /// The main folder.
    pub fn folder(&self) -> &Path {
        Path::new(&self.hello.folder)
    }

    /// A folder of the app's own, for what isn't the user's: caches, indexes.
    pub fn own(&self) -> PathBuf {
        PathBuf::from(&self.hello.own)
    }

    /// Asks a service of the core.
    pub fn call(&self, what: &str, with: Value) -> Result<Value, String> {
        self.services.call(what, with)
    }

    /// Opens an area of this app.
    pub fn open(&mut self, kind: &str, how: How, from: Option<Area>, state: Value) {
        self.say(Say::Open { app: String::new(), kind: kind.into(), how, from, state });
    }

    /// Opens something in another app.
    pub fn open_in(&mut self, app: &str, kind: &str, how: How, from: Option<Area>, state: Value) {
        self.say(Say::Open { app: app.into(), kind: kind.into(), how, from, state });
    }

    /// Opens a file in the app that is for it.
    pub fn open_file(&mut self, path: &str, how: How, from: Option<Area>) {
        self.say(Say::Run { app: String::new(), command: "open-file".into(), args: json!({ "path": path, "how": how, "from": from }).into() });
    }

    pub fn title(&mut self, area: Area, title: impl Into<String>, icon: &str) {
        self.say(Say::Title { area, title: title.into(), icon: icon.into() });
    }

    pub fn toast(&mut self, icon: &str, text: impl Into<String>) {
        self.say(Say::Toast { icon: icon.into(), text: text.into(), undo: None });
    }

    /// Something that shouldn't be missed: a line in Umodo's window if somebody is there, else a message of the system.
    pub fn remind(&mut self, icon: &str, title: &str, text: &str) {
        if self.call("remind", json!({ "icon": icon, "title": title, "text": text })).is_err() {
            self.toast(icon, if text.is_empty() { title.to_string() } else { format!("{title}, {text}") });
        }
    }

    /// Something has changed that `App::beat` goes by: it is called right after this.
    pub fn beat(&mut self) {
        self.due = true;
    }

    /// Whether somebody looks for things of this type now: then the app keeps them up to date (see `App::bring`).
    pub fn is_wanted(&self, kind: &str) -> bool {
        self.wanted.iter().any(|w| w.kind == kind)
    }

    /// Puts a text on the clipboard.
    pub fn copy(&mut self, text: impl Into<String>) {
        self.say(Say::Copy(text.into()));
    }

    /// A line about what was done, with a way back: a command of this app.
    pub fn undo_toast(&mut self, icon: &str, text: impl Into<String>, command: &str, args: Value) {
        self.say(Say::Toast { icon: icon.into(), text: text.into(), undo: Some((command.into(), args.into())) });
    }

    /// Says that a context holds in this frame.
    pub fn context(&mut self, name: &str) {
        self.contexts.insert(if name.contains(':') { name.into() } else { format!("{}:{name}", self.name) });
    }

    /// Shows one of the sections in a small window over the middle of the area, or closes that window.
    pub fn fly(&mut self, area: Area, section: &str, size: [f32; 2]) {
        self.say(Say::Fly { area, name: section.into(), size });
    }

    /// Asks how the panels of an area are. The answer is an event "arrangement" with `area` and `ui`, and [`Cx::arranged`] has it.
    pub fn arrangement(&mut self, area: Area) {
        self.arranged.remove(&area);
        self.say(Say::Arrange { area, to: Value::Null });
    }

    /// How the panels of an area are, once: after somebody has asked for it.
    pub fn arranged(&mut self, area: Area) -> Option<Value> {
        self.arranged.remove(&area)
    }

    /// The panels of an area are as `arrangement` said once.
    pub fn arrange(&mut self, area: Area, ui: Value) {
        self.say(Say::Arrange { area, to: ui });
    }

    /// Hotkeys that somebody gave to things of the app: the keys, the command and what it is given. They work while the
    /// context `when` holds. Keys that end in " twice" are pressed twice. All of them, each time that one changes.
    pub fn hotkeys(&mut self, when: &str, all: Vec<(String, String, Args)>) {
        self.say(Say::Hotkeys { when: when.into(), all });
    }

    /// Runs a command of another app, or of the shell ("").
    pub fn run(&mut self, app: &str, command: &str, args: Value) {
        self.say(Say::Run { app: app.into(), command: command.into(), args: args.into() });
    }

    /// The area has to be saved again.
    pub fn changed(&mut self, area: Area) {
        self.say(Say::Changed(area));
    }
}
