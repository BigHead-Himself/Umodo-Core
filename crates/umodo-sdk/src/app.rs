//! What an app is to Umodo, and what it can ask for.

use crate::manifest::Manifest;
use crate::say::*;
use egui::{Rect, Response, Ui, pos2};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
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

/// The part of an area that is to be drawn.
pub struct View<'a> {
    pub area: Area,
    pub kind: &'a str,
    pub part: &'a Part,
    /// It has the keyboard.
    pub focus: bool,
    /// How much of its first row belongs to the icons in the corners, at the left and at the right.
    pub room: [f32; 2],
    /// A section of a panel at the top or at the bottom: it has width to spare, and little height.
    pub flat: bool,
}

impl View<'_> {
    /// The section that is meant, or "" for the main part. One that there can be several of has a number behind its name
    /// from the second on: "mini~2".
    pub fn section(&self) -> &str {
        if let Part::Section(s) = self.part { s } else { "" }
    }
    pub fn is_main(&self) -> bool {
        *self.part == Part::Main
    }

    /// The first row of a part that goes up to the top of its area: between the icons in the corners.
    pub fn first_row<R>(&self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        let [l, r] = self.room;
        let all = ui.available_rect_before_wrap();
        let at = Rect::from_min_max(pos2(all.min.x + l, all.min.y), pos2((all.max.x - r).max(all.min.x + l), all.max.y));
        let mut one = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Min)));
        // What doesn't fit goes on beyond the icons at its end. The wheel, or a finger, brings it.
        let key = one.scope_id().with(("first-row", self.section()));
        let was: f32 = one.data(|d| d.get_temp(key)).unwrap_or(0.0);
        let (out, wide) = if was > at.width() + 0.5 || metalcore::fingers::are_used(one.ctx()) {
            one.style_mut().always_scroll_the_only_direction = true;
            let o = egui::ScrollArea::horizontal().id_salt("first-row").auto_shrink([false, true]).show(&mut one, |ui| ui.horizontal(f).inner);
            (o.inner, o.content_size.x)
        } else {
            let o = f(&mut one);
            (o, one.min_rect().width())
        };
        // What is drawn once more anyway, since something in it has another width now, says it then.
        if (wide - was).abs() > 0.5 && !one.ctx().will_discard() {
            one.data_mut(|d| d.insert_temp(key, wide));
            if (wide > at.width() + 0.5) != (was > at.width() + 0.5) {
                one.ctx().request_discard("a first row that didn't fit, or does now");
            }
        }
        let used = one.min_rect();
        // As wide as all of it, so that what comes below isn't moved in.
        ui.advance_cursor_after_rect(Rect::from_min_max(pos2(all.min.x, used.min.y), pos2(used.max.x.max(all.min.x), used.max.y)));
        out
    }
}

/// An app.
pub trait App {
    fn manifest(&self) -> Manifest;
    /// Before anything else.
    fn start(&mut self, _cx: &mut Cx) {}
    /// An inner area was opened. `state` is what `save` gave for it once, or null.
    fn open(&mut self, _cx: &mut Cx, _area: Area, _kind: &str, _state: &Value) {}
    fn close(&mut self, _cx: &mut Cx, _area: Area) {}
    fn save(&self, _area: Area) -> Value {
        Value::Null
    }
    /// Once per frame, before the views.
    fn tick(&mut self, _cx: &mut Cx) {}
    /// Draws a part of an area.
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View);
    /// Once per frame, after the views.
    fn drawn(&mut self, _cx: &mut Cx) {}
    /// Runs a command. False: it isn't one of its own.
    fn run(&mut self, _cx: &mut Cx, _r: &Run) -> bool {
        false
    }
    fn event(&mut self, _cx: &mut Cx, _name: &str, _with: &Value) {}
    /// An area follows another one from now on, or something else is chosen in that one. Only for kinds of areas that say what
    /// they take (`AreaKind::takes`).
    fn follow(&mut self, _cx: &mut Cx, _area: Area, _what: &Follow) {}
    /// What it does while nobody looks: reminders, and the contexts that hold wherever somebody is (`cx.context`), which
    /// the core then knows. It is called when the app has started, after an event or a command, after `cx.beat()`, and once
    /// the seconds have passed that it gave the last time.
    fn beat(&mut self, _cx: &mut Cx) -> Option<f64> {
        None
    }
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
pub struct Teller(pub(crate) Option<Sender<ToApp>>);

impl Teller {
    pub fn tell(&self, name: &str, with: Value) {
        if let Some(t) = &self.0 {
            let _ = t.send(ToApp::Event { name: name.into(), with });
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
    /// The areas that this frame shows something of.
    pub shown: BTreeSet<Area>,
    pub(crate) says: Vec<Say>,
    tips: TipsBar,
    pub(crate) contexts: BTreeSet<String>,
    /// How the panels of areas are, as far as that was asked for.
    pub(crate) arranged: std::collections::HashMap<Area, Value>,
    /// `App::beat` is to be called now.
    pub(crate) due: bool,
    now: Option<Now>,
    name: String,
}

impl Cx {
    pub fn new(name: &str, services: Arc<dyn Services>, waker: Waker) -> Cx {
        Cx { hello: Hello::default(), services, waker, teller: Teller(None), drag: None, shown: Default::default(), says: vec![], tips: Default::default(), contexts: Default::default(), arranged: Default::default(), due: false, now: None, name: name.into() }
    }

    pub(crate) fn greet(&mut self, h: Hello) {
        self.now = h.now.as_deref().map(Now::fixed);
        self.hello = h;
    }

    /// The time to go by. Pictures of the same data are the same on any day if everything asks for it here.
    pub fn now(&self) -> Now {
        self.now.clone().unwrap_or_else(Now::here)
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

    /// If this is being dragged, the mouse carries `load` from now on, also into other apps.
    pub fn drag(&mut self, r: &Response, load: impl FnOnce() -> Load) {
        if r.drag_started_by(egui::PointerButton::Primary) {
            let l = load();
            self.drag = Some(l.clone());
            self.say(Say::Drag(l));
        }
    }

    /// What is carried over this now, if it is of one of these kinds.
    pub fn over(&self, r: &Response, kinds: &[&str]) -> Option<&Load> {
        let l = self.drag.as_ref()?;
        let at = r.ctx.input(|i| i.pointer.latest_pos())?;
        (kinds.contains(&l.kind.as_str()) && r.interact_rect.contains(at)).then_some(l)
    }

    /// What was let go over this just now.
    pub fn dropped(&self, r: &Response, kinds: &[&str]) -> Option<Load> {
        let l = self.over(r, kinds)?;
        r.ctx.input(|i| i.pointer.primary_released()).then(|| l.clone())
    }
}
